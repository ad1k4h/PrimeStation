use crate::models::{
    ConnectedControllerInfo, ControllerStatus, DualSenseStickEvent, DualSenseTouchEvent,
};
use hidapi::{HidApi, HidDevice};
use serde::Serialize;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BatteryAlertLevel {
    Low20,
    Critical10,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BatteryAlertEvent {
    level: String, // "low" | "critical"
    percent: u8,
    controller_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChargerConnectedEvent {
    percent: u8,
    controller_name: String,
}

/// Physically accurate DualSense / DualShock 4 battery calibrator that eliminates the famous
/// Sony ADC voltage-spike bug where plugging a USB charger into a controller at ~75% makes the
/// raw HID report instantly jump to 95-100% (or charge_status=0x02 Full), only to drop back to
/// 75% the moment you unplug it!
///
/// Also persists across short BT <-> USB hot-plug reconnects (<= 25s) so plugging a Bluetooth
/// DualSense into a PC USB port preserves the real resting percentage AND cleanly detects the
/// `discharging -> charging` transition for the Charger Connected alert!
#[derive(Debug, Default, Clone)]
struct BatteryCalibrator {
    last_discharging_percent: Option<u8>,
    last_discharging_at: Option<Instant>,
    charging_anchor_percent: Option<u8>,
    charging_started_at: Option<Instant>,
    last_known_percent: Option<u8>,
    last_known_charging: Option<bool>,
    last_updated_at: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CalibratedBattery {
    percent: u8,
    charging: bool,
    state_str: &'static str,
    charger_just_connected: bool,
}

impl BatteryCalibrator {
    fn reset_if_stale(&mut self, now: Instant) {
        if let Some(last) = self.last_updated_at {
            if now.saturating_duration_since(last) > Duration::from_secs(25) {
                *self = Self::default();
            }
        }
    }

    fn recent_percent(&self, now: Instant) -> Option<u8> {
        let last = self.last_updated_at?;
        if now.saturating_duration_since(last) <= Duration::from_secs(25) {
            self.last_known_percent
        } else {
            None
        }
    }

    fn update(
        &mut self,
        raw_percent: u8,
        raw_charging: bool,
        raw_full: bool,
        level_raw: u8,
        now: Instant,
    ) -> CalibratedBattery {
        let prev_charging = self.last_known_charging;
        let charger_just_connected = prev_charging == Some(false) && raw_charging;

        if !raw_charging {
            // Discharging: hardware resting voltage is accurate — adopt directly and record anchor!
            self.last_discharging_percent = Some(raw_percent);
            self.last_discharging_at = Some(now);
            self.charging_anchor_percent = None;
            self.charging_started_at = None;
            self.last_known_percent = Some(raw_percent);
            self.last_known_charging = Some(false);
            self.last_updated_at = Some(now);
            return CalibratedBattery {
                percent: raw_percent,
                charging: false,
                state_str: "discharging",
                charger_just_connected: false,
            };
        }

        // Charging / Full path:
        if self.charging_started_at.is_none() || charger_just_connected {
            self.charging_started_at = Some(now);
            // If we have a recent resting discharging baseline (<= 30 min old), anchor to it so
            // connecting 5V USB power NEVER causes an artificial instant 75% -> 100% jump!
            let anchor = self.last_discharging_at.and_then(|t| {
                if now.saturating_duration_since(t) <= Duration::from_secs(1800) {
                    self.last_discharging_percent
                } else {
                    None
                }
            });
            self.charging_anchor_percent = anchor;
        }

        let elapsed_secs = self
            .charging_started_at
            .map(|t| now.saturating_duration_since(t).as_secs())
            .unwrap_or(0);

        let (percent, state_str) = if let Some(anchor) = self.charging_anchor_percent {
            // Physically realistic DualSense Li-ion charge ceiling: ~1% per 60s (~100 min for full span).
            // Raw ADC voltage-jumps right after plugging in are clamped to this realistic envelope!
            let gained_max = (elapsed_secs / 60).min(100) as u8;
            let max_allowed = anchor.saturating_add(gained_max).min(100);
            let candidate = if raw_full && level_raw >= 9 {
                100u8
            } else {
                raw_percent.max(anchor)
            };
            let clamped = candidate.min(max_allowed).max(anchor);
            let is_truly_full =
                raw_full && level_raw >= 9 && clamped >= 100 && (anchor >= 95 || elapsed_secs >= 180);
            if is_truly_full {
                (100u8, "full")
            } else {
                (clamped.min(99), "charging")
            }
        } else {
            // Controller was already plugged in when PrimeStation started (no prior discharging anchor).
            // Still guard against DualSense firmware sending status=0x2 (Full) when level_raw < 9!
            if raw_full && level_raw >= 9 {
                (100u8, "full")
            } else {
                (raw_percent.min(99), "charging")
            }
        };

        self.last_known_percent = Some(percent);
        self.last_known_charging = Some(true);
        self.last_updated_at = Some(now);

        CalibratedBattery {
            percent,
            charging: true,
            state_str,
            charger_just_connected,
        }
    }
}

/// Stateful per-session battery alert guard:
/// - Fires `Low20` ONCE when discharging at `<= 20%` (and `> 10%`).
/// - Fires `Critical10` ONCE when discharging at `<= 10%` (also marks `warned_20` so connecting
///   at 8% only fires the critical warning, never a duplicate 20% warning).
/// - Resets cleanly when plugged in (`charging == true` or `full`) or after recovering well above
///   hysteresis (`>= 30%` for 20% alert, `>= 20%` for 10% alert) so DualSense rumble voltage dips
///   never trigger duplicate spam!
#[derive(Debug, Default, Clone, Copy)]
struct BatteryAlertTracker {
    warned_20: bool,
    warned_10: bool,
}

impl BatteryAlertTracker {
    fn check(&mut self, percent: u8, charging: bool, state_str: &str) -> Option<BatteryAlertLevel> {
        if state_str == "unknown" {
            return None;
        }
        if charging || state_str == "charging" || state_str == "full" {
            self.warned_20 = false;
            self.warned_10 = false;
            return None;
        }
        // Discharging hysteresis reset
        if percent >= 30 {
            self.warned_20 = false;
            self.warned_10 = false;
            return None;
        }
        if percent >= 21 {
            self.warned_10 = false;
            return None;
        }
        if percent <= 10 {
            if !self.warned_10 {
                self.warned_10 = true;
                self.warned_20 = true;
                return Some(BatteryAlertLevel::Critical10);
            }
            return None;
        }
        // 11..=20
        if !self.warned_20 {
            self.warned_20 = true;
            return Some(BatteryAlertLevel::Low20);
        }
        None
    }
}

static DESKTOP_MOUSE_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn is_desktop_mouse_active() -> bool {
    DESKTOP_MOUSE_ACTIVE.load(Ordering::SeqCst)
}

pub fn wake_desktop_cursor() {
    win32_desktop_mouse::wake_cursor_visible();
}

pub fn park_desktop_cursor_corner() {
    win32_desktop_mouse::park_cursor_corner();
}

pub fn unpark_desktop_cursor_if_parked() {
    win32_desktop_mouse::unpark_cursor_if_parked();
}
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DualSenseActionEvent {
    action: String,
    sent_ms: u64,
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Raises Windows OS timer resolution to 1ms while the HID thread runs so `thread::sleep(2ms)`
/// sleeps a true 2ms (500Hz realtime polling) instead of Windows' default 15.6ms (64Hz)!
struct HighResTimerGuard;

impl HighResTimerGuard {
    fn new() -> Self {
        #[cfg(target_os = "windows")]
        {
            #[link(name = "winmm")]
            extern "system" {
                fn timeBeginPeriod(u_period: u32) -> u32;
            }
            unsafe {
                let _ = timeBeginPeriod(1);
            }
        }
        Self
    }
}

impl Drop for HighResTimerGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        {
            #[link(name = "winmm")]
            extern "system" {
                fn timeEndPeriod(u_period: u32) -> u32;
            }
            unsafe {
                let _ = timeEndPeriod(1);
            }
        }
    }
}

const SONY_VID: u16 = 0x054C;
const DUALSENSE_PID: u16 = 0x0CE6;
const DUALSENSE_EDGE_PID: u16 = 0x0DF2;
const DUALSHOCK4_V1_PID: u16 = 0x05C4;
const DUALSHOCK4_V2_PID: u16 = 0x09CC;
const DUALSHOCK4_DONGLE_PID: u16 = 0x0BA0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ControllerKind {
    DualSense,
    DualSenseEdge,
    DualShock4,
}

impl ControllerKind {
    fn is_dualsense(self) -> bool {
        matches!(self, Self::DualSense | Self::DualSenseEdge)
    }

    fn type_str(self) -> &'static str {
        match self {
            Self::DualSense => "dualsense",
            Self::DualSenseEdge => "dualsense_edge",
            Self::DualShock4 => "dualshock4",
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            Self::DualSense => "DualSense Wireless Controller",
            Self::DualSenseEdge => "DualSense Edge Wireless Controller",
            Self::DualShock4 => "DUALSHOCK 4 Wireless Controller",
        }
    }
}

#[derive(Debug, Clone)]
pub enum DualSenseCommand {
    SetLightbar(u8, u8, u8),
    TriggerHaptic { left: u8, right: u8, duration_ms: u64 },
    SetAdaptiveTriggers(bool),
    SetEnabled(bool),
    /// Suppresses high-frequency UI HID IPC wakeups while playing a game (keeps PS long-press overlay working!)
    SetInGameLowPower(bool),
    /// Strict in-game input lockout: blocks ALL controller input to PrimeStation (including short PS tap)
    /// while a game runs — ONLY holding PS Button >= 500ms opens the in-game overlay!
    SetGameLocked(bool),
    /// Native Windows OS Desktop Controller-Mouse Mode (active while ISO setup.exe / installer runs!):
    /// Sticks & Touchpad move the real Windows mouse pointer; Cross/R2 = Left Click, Square/L2 = Right Click,
    /// Triangle = Enter, Circle = Escape, D-Pad = Arrow Keys, L1/R1 = Mouse Wheel!
    SetDesktopMouseMode(bool),
    /// Manual Forced Controller-Mouse Mode (toggled anytime by holding the user's configured button combo!).
    /// Independent of installer mode — stays ON until the user explicitly turns it off!
    SetForcedMouseMode(bool),
    /// Updates the customizable button combination & hold duration (ms) for Forced Controller-Mouse Mode.
    SetMouseModeShortcut { combo: Vec<String>, hold_ms: u64 },
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopMouseModePayload {
    active: bool,
    forced: bool,
}

#[cfg(target_os = "windows")]
mod win32_desktop_mouse {
    #[repr(C)]
    #[derive(Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;

    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
    const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;
    const KEYEVENTF_KEYUP: u32 = 0x0002;

    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;

    pub const VK_TAB: u8 = 0x09;
    pub const VK_RETURN: u8 = 0x0D;
    pub const VK_ESCAPE: u8 = 0x1B;
    pub const VK_LEFT: u8 = 0x25;
    pub const VK_UP: u8 = 0x26;
    pub const VK_RIGHT: u8 = 0x27;
    pub const VK_DOWN: u8 = 0x28;

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct MOUSEINPUT {
        dx: i32,
        dy: i32,
        mouse_data: u32,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct KEYBDINPUT {
        w_vk: u16,
        w_scan: u16,
        dw_flags: u32,
        time: u32,
        dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct HARDWAREINPUT {
        u_msg: u32,
        w_param_l: u16,
        w_param_h: u16,
    }

    #[repr(C)]
    union INPUT_UNION {
        mi: MOUSEINPUT,
        ki: KEYBDINPUT,
        hi: HARDWAREINPUT,
    }

    #[repr(C)]
    struct INPUT {
        r#type: u32,
        u: INPUT_UNION,
    }

    #[cfg(target_arch = "x86_64")]
    const _: () = assert!(std::mem::size_of::<INPUT>() == 40);

    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(lpPoint: *mut POINT) -> i32;
        fn SetCursorPos(x: i32, y: i32) -> i32;
        fn GetSystemMetrics(nIndex: i32) -> i32;
        fn MapVirtualKeyW(uCode: u32, uMapType: u32) -> u32;
        fn SendInput(cInputs: u32, pInputs: *const INPUT, cbSize: i32) -> u32;
    }

    fn send_mouse_input(dx: i32, dy: i32, mouse_data: u32, dw_flags: u32) -> bool {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            u: INPUT_UNION {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouse_data,
                    dw_flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) == 1 }
    }

    /// Moves the real Windows cursor smoothly via modern Win32 `SendInput` (virtual-desk absolute coords)
    /// so every elevated installer, multi-monitor desktop, WPF/Win32 dialog, and hover state responds natively!
    pub fn move_by(dx: i32, dy: i32) -> bool {
        if dx == 0 && dy == 0 {
            return true;
        }
        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt) == 0 {
                return false;
            }
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

            let nx = pt.x.saturating_add(dx).clamp(vx, vx + vw - 1);
            let ny = pt.y.saturating_add(dy).clamp(vy, vy + vh - 1);

            let (abs_x, abs_y) = super::virtual_desk_pixel_to_abs(nx, ny, vx, vy, vw, vh);

            let sent = send_mouse_input(
                abs_x,
                abs_y,
                0,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            );
            let ok = if !sent {
                SetCursorPos(nx, ny) != 0
            } else {
                true
            };
            if ok {
                crate::overlay_hud::sync_cursor_now();
            }
            ok
        }
    }

    /// Parks the idle Windows OS mouse cursor at the invisible right-edge mid-height 1px sliver
    /// `(sw - 1, sh / 2)` (via BOTH `SetCursorPos` and absolute `SendInput`):
    /// - 100% invisible (arrow hotspot is top-left, so the entire arrow falls off the right edge!)
    /// - 500+ pixels away from the bottom Windows Taskbar / Start button / Show Desktop sliver, so
    ///   parking the cursor NEVER wakes or reveals the Windows Taskbar or Start Menu!
    pub fn park_cursor_corner() {
        unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(640);
            let sh = GetSystemMetrics(SM_CYSCREEN).max(480);
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let tx = sw - 1;
            let ty = sh / 2;
            let (abs_x, abs_y) = super::virtual_desk_pixel_to_abs(tx, ty, vx, vy, vw, vh);
            let _ = send_mouse_input(
                abs_x,
                abs_y,
                0,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            );
            let _ = SetCursorPos(tx, ty);
        }
    }

    /// If the cursor was parked on the right edge or bottom-right corner, moves it cleanly to screen
    /// center right when Mouse Mode is activated so the pointer appears immediately in front of the user!
    pub fn unpark_cursor_if_parked() {
        unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(640);
            let sh = GetSystemMetrics(SM_CYSCREEN).max(480);
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt) != 0 && pt.x >= sw - 16 {
                let _ = SetCursorPos(sw / 2, sh / 2);
            }
        }
    }

    /// Forces Windows DWM & WebView2 to immediately render the hardware arrow cursor by
    /// injecting a harmless 1px back-and-forth relative `SendInput` wake-up nudge!
    pub fn wake_cursor_visible() {
        let _ = send_mouse_input(1, 0, 0, MOUSEEVENTF_MOVE);
        let _ = send_mouse_input(-1, 0, 0, MOUSEEVENTF_MOVE);
    }

    pub fn set_left_button(down: bool) {
        let _ = send_mouse_input(
            0,
            0,
            0,
            if down {
                MOUSEEVENTF_LEFTDOWN
            } else {
                MOUSEEVENTF_LEFTUP
            },
        );
    }

    pub fn set_right_button(down: bool) {
        let _ = send_mouse_input(
            0,
            0,
            0,
            if down {
                MOUSEEVENTF_RIGHTDOWN
            } else {
                MOUSEEVENTF_RIGHTUP
            },
        );
    }

    pub fn scroll_wheel(delta: i32) {
        let _ = send_mouse_input(0, 0, delta as u32, MOUSEEVENTF_WHEEL);
    }

    pub fn tap_key(vk: u8) {
        let scan = unsafe { MapVirtualKeyW(vk as u32, 0) as u16 };
        let inputs = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                u: INPUT_UNION {
                    ki: KEYBDINPUT {
                        w_vk: vk as u16,
                        w_scan: scan,
                        dw_flags: 0,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                u: INPUT_UNION {
                    ki: KEYBDINPUT {
                        w_vk: vk as u16,
                        w_scan: scan,
                        dw_flags: KEYEVENTF_KEYUP,
                        time: 0,
                        dw_extra_info: 0,
                    },
                },
            },
        ];
        unsafe {
            let _ = SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }

    /// Returns true if the current foreground window belongs to a higher-privilege (Administrator)
    /// process that Windows UIPI blocks unelevated synthetic mouse/keyboard events from reaching.
    pub fn is_foreground_window_elevated() -> bool {
        use std::ffi::c_void;
        type HANDLE = *mut c_void;
        type HWND = *mut c_void;
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const TOKEN_QUERY: u32 = 0x0008;
        const TOKEN_ELEVATION_CLASS: u32 = 20;

        #[repr(C)]
        struct TokenElevation {
            token_is_elevated: u32,
        }

        #[link(name = "user32")]
        extern "system" {
            fn GetForegroundWindow() -> HWND;
            fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut u32) -> u32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> HANDLE;
            fn CloseHandle(hObject: HANDLE) -> i32;
        }
        #[link(name = "advapi32")]
        extern "system" {
            fn OpenProcessToken(
                process_handle: HANDLE,
                desired_access: u32,
                token_handle: *mut HANDLE,
            ) -> i32;
            fn GetTokenInformation(
                token_handle: HANDLE,
                token_information_class: u32,
                token_information: *mut c_void,
                token_information_length: u32,
                return_length: *mut u32,
            ) -> i32;
        }

        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return false;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == std::process::id() {
                return false;
            }
            let proc_h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if proc_h.is_null() {
                return true;
            }
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(proc_h, TOKEN_QUERY, &mut token) == 0 {
                CloseHandle(proc_h);
                return true;
            }
            let mut elev = TokenElevation {
                token_is_elevated: 0,
            };
            let mut ret_len: u32 = 0;
            let ok = GetTokenInformation(
                token,
                TOKEN_ELEVATION_CLASS,
                &mut elev as *mut TokenElevation as *mut c_void,
                std::mem::size_of::<TokenElevation>() as u32,
                &mut ret_len,
            );
            CloseHandle(token);
            CloseHandle(proc_h);
            ok != 0 && elev.token_is_elevated != 0
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win32_desktop_mouse {
    pub const VK_TAB: u8 = 0x09;
    pub const VK_RETURN: u8 = 0x0D;
    pub const VK_ESCAPE: u8 = 0x1B;
    pub const VK_LEFT: u8 = 0x25;
    pub const VK_UP: u8 = 0x26;
    pub const VK_RIGHT: u8 = 0x27;
    pub const VK_DOWN: u8 = 0x28;
    pub fn move_by(_dx: i32, _dy: i32) -> bool {
        true
    }
    pub fn wake_cursor_visible() {}
    pub fn park_cursor_corner() {}
    pub fn unpark_cursor_if_parked() {}
    pub fn set_left_button(_down: bool) {}
    pub fn set_right_button(_down: bool) {}
    pub fn scroll_wheel(_delta: i32) {}
    pub fn tap_key(_vk: u8) {}
    pub fn is_foreground_window_elevated() -> bool {
        false
    }
}

pub struct DualSenseManager {
    pub status: Arc<Mutex<ControllerStatus>>,
    cmd_tx: Sender<DualSenseCommand>,
}

impl DualSenseManager {
    pub fn start(app: AppHandle) -> Self {
        let status = Arc::new(Mutex::new(ControllerStatus::default()));
        let status_clone = Arc::clone(&status);
        let (cmd_tx, cmd_rx) = mpsc::channel::<DualSenseCommand>();

        thread::Builder::new()
            .name("primestation-sony-hid".into())
            .spawn(move || {
                run_controller_loop(app, status_clone, cmd_rx);
            })
            .ok();

        Self { status, cmd_tx }
    }

    pub fn send(&self, cmd: DualSenseCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn get_status(&self) -> ControllerStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ButtonSnapshot {
    dpad_up: bool,
    dpad_down: bool,
    dpad_left: bool,
    dpad_right: bool,
    cross: bool,
    circle: bool,
    square: bool,
    triangle: bool,
    l1: bool,
    r1: bool,
    l2: bool,
    r2: bool,
    create: bool,
    options: bool,
    l3: bool,
    r3: bool,
    ps: bool,
    touchpad: bool,
    mute: bool,
}

fn parse_buttons(b0: u8, b1: u8, b2: u8, is_ds4: bool) -> ButtonSnapshot {
    let hat = b0 & 0x0F;
    ButtonSnapshot {
        dpad_up: matches!(hat, 0 | 1 | 7),
        dpad_right: matches!(hat, 1 | 2 | 3),
        dpad_down: matches!(hat, 3 | 4 | 5),
        dpad_left: matches!(hat, 5 | 6 | 7),
        square: (b0 & 0x10) != 0,
        cross: (b0 & 0x20) != 0,
        circle: (b0 & 0x40) != 0,
        triangle: (b0 & 0x80) != 0,
        l1: (b1 & 0x01) != 0,
        r1: (b1 & 0x02) != 0,
        l2: (b1 & 0x04) != 0,
        r2: (b1 & 0x08) != 0,
        create: (b1 & 0x10) != 0,
        options: (b1 & 0x20) != 0,
        l3: (b1 & 0x40) != 0,
        r3: (b1 & 0x80) != 0,
        ps: (b2 & 0x01) != 0,
        touchpad: (b2 & 0x02) != 0,
        mute: !is_ds4 && (b2 & 0x04) != 0,
    }
}

fn emit_action(app: &AppHandle, action: &str) {
    // If a native Windows / WebView2 modal popup (confirm / prompt / beforeunload / system dialog)
    // is currently blocking the main window, drive it directly with the controller from the HID thread!
    if crate::browser::try_dispatch_to_native_popup(action) {
        return;
    }
    let _ = app.emit(
        "dualsense-action",
        DualSenseActionEvent {
            action: action.to_string(),
            sent_ms: now_epoch_ms(),
        },
    );
}

fn emit_non_dir_presses(app: &AppHandle, prev: ButtonSnapshot, curr: ButtonSnapshot) {
    // Non-directional action buttons emit ONLY on instant physical rising edge (0ms latency).
    // Directional buttons (D-Pad + Left Stick) are handled directly in Rust's hardware repeat loop
    // so releasing a button ALWAYS stops scrolling at the exact millisecond of physical release!
    let checks: [(&str, bool, bool); 11] = [
        ("cross", prev.cross, curr.cross),
        ("circle", prev.circle, curr.circle),
        ("square", prev.square, curr.square),
        ("triangle", prev.triangle, curr.triangle),
        ("l1", prev.l1, curr.l1),
        ("r1", prev.r1, curr.r1),
        ("l2", prev.l2, curr.l2),
        ("r2", prev.r2, curr.r2),
        ("create", prev.create, curr.create),
        ("options", prev.options, curr.options),
        ("touchpad", prev.touchpad, curr.touchpad),
    ];

    for (action, old_v, new_v) in checks {
        if !old_v && new_v {
            emit_action(app, action);
        }
    }
}

fn compute_hardware_dir(
    buttons: ButtonSnapshot,
    lx: f32,
    ly: f32,
    prev_stick_dir: Option<&'static str>,
) -> (Option<&'static str>, Option<&'static str>) {
    // D-Pad has absolute priority over Left Stick
    let dpad_dir = if buttons.dpad_up && !buttons.dpad_down {
        Some("up")
    } else if buttons.dpad_down && !buttons.dpad_up {
        Some("down")
    } else if buttons.dpad_left && !buttons.dpad_right {
        Some("left")
    } else if buttons.dpad_right && !buttons.dpad_left {
        Some("right")
    } else {
        None
    };

    // Left Stick dominant-axis hysteresis (engage >= 0.58, release < 0.34)
    let abs_x = lx.abs();
    let abs_y = ly.abs();
    let mag = abs_x.max(abs_y);
    let stick_dir = if mag < 0.34 {
        None
    } else if mag >= 0.58 {
        if abs_x >= abs_y {
            Some(if lx < 0.0 { "left" } else { "right" })
        } else {
            Some(if ly < 0.0 { "up" } else { "down" })
        }
    } else {
        prev_stick_dir
    };

    (dpad_dir.or(stick_dir), stick_dir)
}

fn send_dualsense_output(
    dev: &HidDevice,
    is_bt: bool,
    rgb: (u8, u8, u8),
    rumble: (u8, u8),
    adaptive_triggers: bool,
) {
    let mut payload = [0u8; 47];
    payload[0] = 0x03 | 0x04 | 0x08;
    payload[1] = 0x04 | 0x10 | 0x20;
    payload[2] = rumble.1;
    payload[3] = rumble.0;

    if adaptive_triggers {
        payload[10] = 0x02;
        payload[11] = 0x22;
        payload[12] = 0x44;
        payload[13] = 0x60;

        payload[21] = 0x02;
        payload[22] = 0x22;
        payload[23] = 0x44;
        payload[24] = 0x60;
    } else {
        payload[10] = 0x05;
        payload[21] = 0x05;
    }

    payload[38] = 0x02;
    payload[42] = 0x00;
    payload[43] = 0x04;
    payload[44] = rgb.0;
    payload[45] = rgb.1;
    payload[46] = rgb.2;

    if !is_bt {
        let mut usb_report = [0u8; 48];
        usb_report[0] = 0x02;
        usb_report[1..48].copy_from_slice(&payload);
        let _ = dev.write(&usb_report);
    } else {
        let mut bt_report = [0u8; 78];
        bt_report[0] = 0x31;
        bt_report[1] = 0x02;
        bt_report[2..49].copy_from_slice(&payload);

        let mut hasher = crc32fast::Hasher::new();
        hasher.update(&[0xA2]);
        hasher.update(&bt_report[0..74]);
        let crc = hasher.finalize();
        bt_report[74..78].copy_from_slice(&crc.to_le_bytes());
        let _ = dev.write(&bt_report);
    }
}

fn send_ds4_output(dev: &HidDevice, is_bt: bool, rgb: (u8, u8, u8), rumble: (u8, u8)) {
    if !is_bt {
        let mut usb = [0u8; 32];
        usb[0] = 0x05;
        usb[1] = 0xFF; // enable rumble + LED + flash
        usb[4] = rumble.1; // weak/right motor
        usb[5] = rumble.0; // strong/left motor
        usb[6] = rgb.0;
        usb[7] = rgb.1;
        usb[8] = rgb.2;
        let _ = dev.write(&usb);
    } else {
        let mut bt = [0u8; 78];
        bt[0] = 0x11;
        bt[1] = 0xC0;
        bt[3] = 0x07;
        bt[6] = rumble.1;
        bt[7] = rumble.0;
        bt[8] = rgb.0;
        bt[9] = rgb.1;
        bt[10] = rgb.2;

        let mut hasher = crc32fast::Hasher::new();
        hasher.update(&[0xA2]);
        hasher.update(&bt[0..74]);
        let crc = hasher.finalize();
        bt[74..78].copy_from_slice(&crc.to_le_bytes());
        let _ = dev.write(&bt);
    }
}

fn send_output(
    dev: &HidDevice,
    kind: ControllerKind,
    is_bt: bool,
    rgb: (u8, u8, u8),
    rumble: (u8, u8),
    adaptive_triggers: bool,
) {
    if kind.is_dualsense() {
        send_dualsense_output(dev, is_bt, rgb, rumble, adaptive_triggers);
    } else {
        send_ds4_output(dev, is_bt, rgb, rumble);
    }
}

fn classify_sony_pid(pid: u16) -> Option<ControllerKind> {
    match pid {
        DUALSENSE_PID => Some(ControllerKind::DualSense),
        DUALSENSE_EDGE_PID => Some(ControllerKind::DualSenseEdge),
        DUALSHOCK4_V1_PID | DUALSHOCK4_V2_PID | DUALSHOCK4_DONGLE_PID => {
            Some(ControllerKind::DualShock4)
        }
        _ => None,
    }
}

fn open_sony_controller(api: &mut HidApi) -> Option<(HidDevice, ControllerKind, bool, String)> {
    let _ = api.refresh_devices();

    // Collect all Sony controller HID interfaces and prefer the true Gamepad interface
    // (usage_page 0x01 Generic Desktop, usage 0x05 Gamepad / 0x04 Joystick) so Windows never opens an audio/vendor sub-interface.
    let mut candidates: Vec<(&hidapi::DeviceInfo, ControllerKind, bool, u8)> = Vec::new();
    for info in api.device_list() {
        if info.vendor_id() != SONY_VID {
            continue;
        }
        let Some(kind) = classify_sony_pid(info.product_id()) else {
            continue;
        };
        let path_lower = info.path().to_string_lossy().to_lowercase();
        let is_bt = info.interface_number() == -1
            || path_lower.contains("bth")
            || path_lower.contains("00001124");
        let priority = if info.usage_page() == 0x01 && (info.usage() == 0x05 || info.usage() == 0x04)
        {
            0
        } else if info.interface_number() == 3 || info.interface_number() == -1 {
            1
        } else {
            2
        };
        candidates.push((info, kind, is_bt, priority));
    }
    candidates.sort_by_key(|c| c.3);

    for (info, kind, is_bt, _) in candidates {
        let primary_key = info
            .serial_number()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_else(|| info.path().to_string_lossy().to_lowercase());
        if let Ok(dev) = info.open_device(api) {
            // CRITICAL FOR WINDOWS BLUETOOTH REALTIME LATENCY:
            // Non-blocking mode keeps ONE overlapped ReadFile armed in the Windows HID kernel
            // WITHOUT ever calling CancelIo() (unlike hid_read_timeout(0)), delivering <2ms realtime reads!
            let _ = dev.set_blocking_mode(false);

            if is_bt {
                if kind.is_dualsense() {
                    // Reading Feature Report 0x05 switches Bluetooth DualSense into full 0x31 report mode (with battery!)
                    let mut feat = [0u8; 41];
                    feat[0] = 0x05;
                    let _ = dev.get_feature_report(&mut feat);
                } else {
                    // Reading Feature Report 0x02 switches Bluetooth DualShock 4 into full 0x11 report mode (with battery!)
                    let mut feat = [0u8; 37];
                    feat[0] = 0x02;
                    let _ = dev.get_feature_report(&mut feat);
                }
            }

            return Some((dev, kind, is_bt, primary_key));
        }
    }
    None
}

/// Enumerates all currently connected Sony HID controllers (DualSense / Edge / DualShock 4)
/// deduplicated per physical controller, placing the active primary controller at Slot #1!
fn enumerate_connected_sony_controllers(
    api: &HidApi,
    primary_key: &str,
    primary_status: &ControllerStatus,
) -> Vec<ConnectedControllerInfo> {
    let mut list: Vec<ConnectedControllerInfo> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if primary_status.connected {
        seen.insert(primary_key.to_string());
        list.push(ConnectedControllerInfo {
            id: format!("sony-{}", primary_key),
            slot: 1,
            name: primary_status.name.clone(),
            controller_type: primary_status.controller_type.clone(),
            is_dualsense: primary_status.is_dualsense,
            connection_type: primary_status.connection_type.clone(),
            battery_percent: if primary_status.battery_state == "unknown" {
                None
            } else {
                Some(primary_status.battery_percent)
            },
            charging: primary_status.charging,
            battery_state: primary_status.battery_state.clone(),
            lightbar_color: primary_status.lightbar_color.clone(),
        });
    }

    let mut next_slot: u8 = (list.len() as u8) + 1;
    for info in api.device_list() {
        if info.vendor_id() != SONY_VID {
            continue;
        }
        let Some(kind) = classify_sony_pid(info.product_id()) else {
            continue;
        };
        if !(info.usage_page() == 0x01 && (info.usage() == 0x05 || info.usage() == 0x04))
            && info.interface_number() != -1
            && info.interface_number() != 3
        {
            continue;
        }
        let key = info
            .serial_number()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_else(|| info.path().to_string_lossy().to_lowercase());
        if !seen.insert(key.clone()) {
            continue;
        }
        let path_lower = info.path().to_string_lossy().to_lowercase();
        let is_bt = info.interface_number() == -1
            || path_lower.contains("bth")
            || path_lower.contains("00001124");
        list.push(ConnectedControllerInfo {
            id: format!("sony-{}", key),
            slot: next_slot,
            name: kind.display_name().to_string(),
            controller_type: kind.type_str().to_string(),
            is_dualsense: kind.is_dualsense(),
            connection_type: if is_bt { "bluetooth" } else { "usb" }.to_string(),
            battery_percent: None,
            charging: !is_bt,
            battery_state: if is_bt { "discharging" } else { "charging" }.to_string(),
            lightbar_color: "#0070d1".to_string(),
        });
        next_slot = next_slot.saturating_add(1);
    }

    list
}

#[derive(Debug, Clone, Copy)]
struct ParsedHidReport {
    buttons: ButtonSnapshot,
    lx: u8,
    ly: u8,
    rx: u8,
    ry: u8,
    l2: u8,
    r2: u8,
    touch: Option<(u16, u16)>,
    /// `(raw_percent, charging, is_full_flag, level_raw, raw_byte)`
    battery: Option<(u8, bool, bool, u8, u8)>,
    full_bt_report: bool,
    detected_bt: bool,
}

fn decode_dualsense_battery_byte(bat: u8) -> (u8, bool, bool, u8, u8) {
    let level_raw = bat & 0x0F;
    let charge_status = (bat >> 4) & 0x0F;
    let raw_pct = (((level_raw as u16) * 10 + 5).min(100)) as u8;
    match charge_status {
        0x0 => (raw_pct, false, false, level_raw, bat),
        0x1 => (raw_pct, true, false, level_raw, bat),
        // DualSense status 0x2 means Full — only trust 100% if level_raw >= 9 (otherwise treat as charging!)
        0x2 => {
            if level_raw >= 9 {
                (100u8, true, true, level_raw, bat)
            } else {
                (raw_pct, true, false, level_raw, bat)
            }
        }
        _ => (raw_pct, false, false, level_raw, bat),
    }
}

/// Pure SDL2-compatible DualSense / DualSense Edge / DUALSHOCK 4 HID report parser.
/// Correctly handles ALL 5 Windows & macOS report layouts:
/// - DualSense USB 0x01 (64B)
/// - DualSense Bluetooth Simple 0x01 (10B, often zero-padded to 78B by Windows HID!)
/// - DualSense Bluetooth Full 0x31 (78B)
/// - DualShock 4 USB / BT Simple 0x01 (10B–64B)
/// - DualShock 4 Bluetooth Full 0x11 (78B)
fn parse_hid_report(
    kind: ControllerKind,
    is_bt: bool,
    buf: &[u8],
    n: usize,
) -> Option<ParsedHidReport> {
    if n < 10 {
        return None;
    }
    let report_id = buf[0];

    if kind.is_dualsense() {
        if report_id == 0x31 && n >= 55 {
            // DualSense Bluetooth Full Report 0x31 (offset = 1)
            let buttons = parse_buttons(buf[9], buf[10], buf[11], false);
            let touch = if n >= 39 && (buf[34] & 0x80) == 0 {
                let x = (buf[35] as u16) | (((buf[36] & 0x0F) as u16) << 8);
                let y = ((buf[36] >> 4) as u16) | ((buf[37] as u16) << 4);
                Some((x, y))
            } else {
                None
            };
            let battery = decode_dualsense_battery_byte(buf[54]);
            return Some(ParsedHidReport {
                buttons,
                lx: buf[2],
                ly: buf[3],
                rx: buf[4],
                ry: buf[5],
                l2: buf[6],
                r2: buf[7],
                touch,
                battery: Some(battery),
                full_bt_report: true,
                detected_bt: true,
            });
        } else if report_id == 0x01 && is_bt {
            // DualSense Bluetooth Simple Report 0x01 (DS4-compatible layout: buttons at buf[5..8], triggers at buf[8..10]!)
            // CRITICAL: Windows HID often pads this to 78 bytes, so checking `is_bt` prevents misreading L2/R2 as random buttons!
            let buttons = parse_buttons(buf[5], buf[6], buf[7], true);
            return Some(ParsedHidReport {
                buttons,
                lx: buf[1],
                ly: buf[2],
                rx: buf[3],
                ry: buf[4],
                l2: buf[8],
                r2: buf[9],
                touch: None,
                battery: None,
                full_bt_report: false,
                detected_bt: true,
            });
        } else if report_id == 0x01 && !is_bt && n >= 12 {
            // DualSense USB Report 0x01 (offset = 0)
            let buttons = parse_buttons(buf[8], buf[9], buf[10], false);
            let touch = if n >= 38 && (buf[33] & 0x80) == 0 {
                let x = (buf[34] as u16) | (((buf[35] & 0x0F) as u16) << 8);
                let y = ((buf[35] >> 4) as u16) | ((buf[36] as u16) << 4);
                Some((x, y))
            } else {
                None
            };
            let battery = if n >= 54 {
                Some(decode_dualsense_battery_byte(buf[53]))
            } else {
                None
            };
            return Some(ParsedHidReport {
                buttons,
                lx: buf[1],
                ly: buf[2],
                rx: buf[3],
                ry: buf[4],
                l2: buf[5],
                r2: buf[6],
                touch,
                battery,
                full_bt_report: false,
                detected_bt: false,
            });
        }
        return None;
    }

    // DUALSHOCK 4 (PS4)
    if report_id == 0x11 && n >= 34 {
        let buttons = parse_buttons(buf[7], buf[8], buf[9], true);
        let touch = if n >= 42 && (buf[37] & 0x80) == 0 {
            let x = (buf[38] as u16) | (((buf[39] & 0x0F) as u16) << 8);
            let y = ((buf[39] >> 4) as u16) | ((buf[40] as u16) << 4);
            Some((x, y))
        } else {
            None
        };
        let bat = buf[32];
        let cable_connected = (bat & 0x10) != 0;
        let level_raw = bat & 0x0F;
        let battery = if cable_connected {
            if level_raw >= 11 {
                (100u8, true, true, 10, bat)
            } else {
                ((((level_raw as u16) * 10).min(100)) as u8, true, false, level_raw, bat)
            }
        } else {
            ((((level_raw as u16) * 10 + 5).min(100)) as u8, false, false, level_raw, bat)
        };
        Some(ParsedHidReport {
            buttons,
            lx: buf[3],
            ly: buf[4],
            rx: buf[5],
            ry: buf[6],
            l2: buf[10],
            r2: buf[11],
            touch,
            battery: Some(battery),
            full_bt_report: true,
            detected_bt: true,
        })
    } else if report_id == 0x01 && n >= 10 {
        let buttons = parse_buttons(buf[5], buf[6], buf[7], true);
        let touch = if !is_bt && n >= 40 && (buf[35] & 0x80) == 0 {
            let x = (buf[36] as u16) | (((buf[37] & 0x0F) as u16) << 8);
            let y = ((buf[37] >> 4) as u16) | ((buf[38] as u16) << 4);
            Some((x, y))
        } else {
            None
        };
        let battery = if !is_bt && n >= 31 {
            let bat = buf[30];
            let cable_connected = (bat & 0x10) != 0;
            let level_raw = bat & 0x0F;
            Some(if cable_connected {
                if level_raw >= 11 {
                    (100u8, true, true, 10, bat)
                } else {
                    ((((level_raw as u16) * 10).min(100)) as u8, true, false, level_raw, bat)
                }
            } else {
                ((((level_raw as u16) * 10 + 5).min(100)) as u8, false, false, level_raw, bat)
            })
        } else {
            None
        };
        Some(ParsedHidReport {
            buttons,
            lx: buf[1],
            ly: buf[2],
            rx: buf[3],
            ry: buf[4],
            l2: buf[8],
            r2: buf[9],
            touch,
            battery,
            full_bt_report: false,
            detected_bt: is_bt,
        })
    } else {
        None
    }
}

fn run_controller_loop(
    app: AppHandle,
    status_arc: Arc<Mutex<ControllerStatus>>,
    cmd_rx: Receiver<DualSenseCommand>,
) {
    let _timer_guard = HighResTimerGuard::new();
    let mut enabled = true;
    let mut in_game_low_power = false;
    let mut game_locked = false;
    let mut installer_mouse_mode = false;
    let mut forced_mouse_mode = false;
    let mut dm_left_down = false;
    let mut dm_right_down = false;
    let mut dm_stick_x: f32 = 0.0;
    let mut dm_stick_y: f32 = 0.0;
    let mut dm_acc_x: f32 = 0.0;
    let mut dm_acc_y: f32 = 0.0;
    let mut dm_last_move = Instant::now();
    let self_elevated = crate::system::is_process_elevated();
    let mut dm_last_uipi_warn = Instant::now() - Duration::from_secs(60);
    let mut dm_last_uipi_probe = Instant::now() - Duration::from_secs(60);
    // Default Mouse Mode toggle shortcut: D-Pad Down + Touchpad + R2 (Right Trigger) held for 3.0s
    // so it NEVER accidentally conflicts with in-game Touchpad menus or maps!
    let mut mouse_combo: Vec<String> = vec![
        "dpad_down".to_string(),
        "touchpad".to_string(),
        "r2".to_string(),
    ];
    let mut mouse_hold_ms: u64 = 3000;
    let mut touchpad_held_since: Option<Instant> = None;
    let mut touchpad_long_fired = false;
    let mut touchpad_tick_stage: u8 = 0;
    let mut touchpad_osd_last_pct: u8 = 0;
    let mut lightbar_rgb: (u8, u8, u8) = (0, 112, 209);
    let mut adaptive_triggers = true;
    let mut active_rumble: Option<((u8, u8), Instant)> = None;

    let mut api = match HidApi::new() {
        Ok(api) => api,
        Err(_) => return,
    };

    // Persists across short BT <-> USB hot-plug reconnects (<= 25s) so plugging a BT DualSense
    // into a PC USB cable keeps the true resting % (no fake 100% jump!) & fires Charger Connected alert!
    let mut battery_calibrator = BatteryCalibrator::default();
    let mut battery_alerts = BatteryAlertTracker::default();

    loop {
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                DualSenseCommand::SetLightbar(r, g, b) => lightbar_rgb = (r, g, b),
                DualSenseCommand::SetAdaptiveTriggers(v) => adaptive_triggers = v,
                DualSenseCommand::SetEnabled(v) => enabled = v,
                DualSenseCommand::SetInGameLowPower(v) => in_game_low_power = v,
                DualSenseCommand::SetGameLocked(v) => game_locked = v,
                DualSenseCommand::SetDesktopMouseMode(v) => {
                    installer_mouse_mode = v;
                    if !(installer_mouse_mode || forced_mouse_mode) {
                        if dm_left_down {
                            win32_desktop_mouse::set_left_button(false);
                            dm_left_down = false;
                        }
                        if dm_right_down {
                            win32_desktop_mouse::set_right_button(false);
                            dm_right_down = false;
                        }
                    }
                }
                DualSenseCommand::SetForcedMouseMode(v) => {
                    forced_mouse_mode = v;
                    if !(installer_mouse_mode || forced_mouse_mode) {
                        if dm_left_down {
                            win32_desktop_mouse::set_left_button(false);
                            dm_left_down = false;
                        }
                        if dm_right_down {
                            win32_desktop_mouse::set_right_button(false);
                            dm_right_down = false;
                        }
                    }
                }
                DualSenseCommand::SetMouseModeShortcut { combo, hold_ms } => {
                    mouse_combo = combo;
                    mouse_hold_ms = hold_ms.clamp(500, 10_000);
                    touchpad_held_since = None;
                    touchpad_long_fired = false;
                    touchpad_tick_stage = 0;
                    touchpad_osd_last_pct = 0;
                }
                DualSenseCommand::TriggerHaptic { .. } => {}
            }
        }

        if !enabled {
            thread::sleep(Duration::from_millis(400));
            continue;
        }

        let Some((dev, kind, mut is_bt, primary_key)) = open_sony_controller(&mut api) else {
            thread::sleep(Duration::from_millis(800));
            continue;
        };

        let connect_now = Instant::now();
        battery_calibrator.reset_if_stale(connect_now);
        let carried_pct = battery_calibrator.recent_percent(connect_now);

        // Mark connected WITHOUT faking 100% battery before the first real HID battery byte arrives!
        if let Ok(mut st) = status_arc.lock() {
            st.connected = true;
            st.name = kind.display_name().to_string();
            st.controller_type = kind.type_str().to_string();
            st.is_dualsense = true;
            st.connection_type = if is_bt { "bluetooth" } else { "usb" }.to_string();
            if let Some(prev_pct) = carried_pct {
                st.battery_percent = prev_pct;
                st.charging = !is_bt;
                st.battery_state = if is_bt { "discharging" } else { "charging" }.to_string();
            } else {
                st.battery_percent = 0;
                st.charging = !is_bt;
                st.battery_state = "unknown".to_string();
            }
            st.lightbar_color = format!(
                "#{:02x}{:02x}{:02x}",
                lightbar_rgb.0, lightbar_rgb.1, lightbar_rgb.2
            );
            st.connected_controllers =
                enumerate_connected_sony_controllers(&api, &primary_key, &st);
            let _ = app.emit("dualsense-status", st.clone());
        }

        let mut bt_full_mode = !is_bt;
        let mut last_bt_wake = Instant::now() - Duration::from_secs(5);
        let mut last_output_write = Instant::now() - Duration::from_secs(2);
        let mut last_user_input = Instant::now() - Duration::from_secs(2);
        let mut pending_output = !is_bt;
        let mut urgent_haptic = false;

        let mut buf = [0u8; 128];
        let mut drain_buf = [0u8; 128];
        let mut prev_buttons = ButtonSnapshot::default();
        let mut prev_l2_raw: u8 = 0;
        let mut prev_r2_raw: u8 = 0;
        let mut active_nav_dir: Option<&'static str> = None;
        let mut prev_stick_dir: Option<&'static str> = None;
        let mut next_nav_repeat = Instant::now();
        let mut last_packet_at = Instant::now();
        let mut ps_pressed_since: Option<Instant> = None;
        let mut ps_long_fired = false;
        let mut prev_touch: Option<(u16, u16)> = None;
        let mut last_stick_emit = Instant::now();
        let mut last_touch_emit = Instant::now();
        let mut right_stick_was_active = false;
        let mut last_battery: u8 = 255;
        let mut last_state_str = String::new();
        let mut last_raw_bat_byte: u8 = 0xFF;
        let mut idle_ticks: u32 = 0;

        loop {
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    DualSenseCommand::SetLightbar(r, g, b) => {
                        if lightbar_rgb != (r, g, b) {
                            lightbar_rgb = (r, g, b);
                            pending_output = true;
                            if let Ok(mut st) = status_arc.lock() {
                                let lb_hex = format!("#{:02x}{:02x}{:02x}", r, g, b);
                                st.lightbar_color = lb_hex.clone();
                                if let Some(first) = st.connected_controllers.first_mut() {
                                    first.lightbar_color = lb_hex;
                                }
                                let _ = app.emit("dualsense-status", st.clone());
                            }
                        }
                    }
                    DualSenseCommand::TriggerHaptic {
                        left,
                        right,
                        duration_ms,
                    } => {
                        active_rumble = Some((
                            (left, right),
                            Instant::now() + Duration::from_millis(duration_ms.min(600)),
                        ));
                        pending_output = true;
                        urgent_haptic = true;
                    }
                    DualSenseCommand::SetAdaptiveTriggers(v) => {
                        if adaptive_triggers != v {
                            adaptive_triggers = v;
                            pending_output = true;
                        }
                    }
                    DualSenseCommand::SetEnabled(v) => {
                        enabled = v;
                    }
                    DualSenseCommand::SetInGameLowPower(v) => {
                        if in_game_low_power != v {
                            in_game_low_power = v;
                            if v {
                                active_nav_dir = None;
                                prev_stick_dir = None;
                                if right_stick_was_active {
                                    right_stick_was_active = false;
                                    let _ = app.emit(
                                        "dualsense-sticks",
                                        DualSenseStickEvent {
                                            lx: 0.0,
                                            ly: 0.0,
                                            rx: 0.0,
                                            ry: 0.0,
                                            l2: 0.0,
                                            r2: 0.0,
                                            sent_ms: now_epoch_ms(),
                                        },
                                    );
                                }
                            }
                        }
                    }
                    DualSenseCommand::SetGameLocked(v) => {
                        if game_locked != v {
                            game_locked = v;
                            if v {
                                active_nav_dir = None;
                                prev_stick_dir = None;
                                if right_stick_was_active {
                                    right_stick_was_active = false;
                                    let _ = app.emit(
                                        "dualsense-sticks",
                                        DualSenseStickEvent {
                                            lx: 0.0,
                                            ly: 0.0,
                                            rx: 0.0,
                                            ry: 0.0,
                                            l2: 0.0,
                                            r2: 0.0,
                                            sent_ms: now_epoch_ms(),
                                        },
                                    );
                                }
                            }
                        }
                    }
                    DualSenseCommand::SetDesktopMouseMode(v) => {
                        if installer_mouse_mode != v {
                            let prev_active = installer_mouse_mode || forced_mouse_mode;
                            installer_mouse_mode = v;
                            let active = installer_mouse_mode || forced_mouse_mode;
                            DESKTOP_MOUSE_ACTIVE.store(active, Ordering::SeqCst);
                            crate::logger::info(
                                "dualsense",
                                &format!(
                                    "Installer Controller-Mouse Mode -> {} (effective active={}, forced={})",
                                    v, active, forced_mouse_mode
                                ),
                            );
                            let _ = app.emit(
                                "desktop-mouse-mode-changed",
                                DesktopMouseModePayload {
                                    active,
                                    forced: forced_mouse_mode,
                                },
                            );
                            if active {
                                active_nav_dir = None;
                                prev_stick_dir = None;
                                dm_acc_x = 0.0;
                                dm_acc_y = 0.0;
                                dm_last_move = Instant::now();
                                win32_desktop_mouse::unpark_cursor_if_parked();
                                crate::set_main_cursor_visible(&app, true);
                                crate::overlay_hud::set_cursor_overlay(true);
                                crate::launcher::set_primestation_topmost(&app, false, false);
                                if !prev_active {
                                    show_native_mode_osd(&app, true, &mouse_combo, mouse_hold_ms);
                                }
                            } else {
                                crate::overlay_hud::set_cursor_overlay(false);
                                crate::set_main_cursor_visible(&app, false);
                                win32_desktop_mouse::park_cursor_corner();
                                if dm_left_down {
                                    win32_desktop_mouse::set_left_button(false);
                                    dm_left_down = false;
                                }
                                if dm_right_down {
                                    win32_desktop_mouse::set_right_button(false);
                                    dm_right_down = false;
                                }
                                let game_active = app
                                    .try_state::<crate::AppState>()
                                    .map(|st| st.launcher.get_running().is_some())
                                    .unwrap_or(false);
                                if !game_locked && !game_active {
                                    crate::restore_main_window_from_taskbar(&app);
                                }
                                if prev_active {
                                    show_native_mode_osd(&app, false, &mouse_combo, mouse_hold_ms);
                                }
                            }
                        }
                    }
                    DualSenseCommand::SetForcedMouseMode(v) => {
                        if forced_mouse_mode != v {
                            let prev_active = installer_mouse_mode || forced_mouse_mode;
                            forced_mouse_mode = v;
                            if !v {
                                installer_mouse_mode = false;
                            }
                            let active = installer_mouse_mode || forced_mouse_mode;
                            DESKTOP_MOUSE_ACTIVE.store(active, Ordering::SeqCst);
                            pending_output = true;
                            urgent_haptic = true;
                            let _ = app.emit(
                                "desktop-mouse-mode-changed",
                                DesktopMouseModePayload {
                                    active,
                                    forced: forced_mouse_mode,
                                },
                            );
                            if active {
                                active_nav_dir = None;
                                prev_stick_dir = None;
                                dm_acc_x = 0.0;
                                dm_acc_y = 0.0;
                                dm_last_move = Instant::now();
                                win32_desktop_mouse::unpark_cursor_if_parked();
                                crate::set_main_cursor_visible(&app, true);
                                crate::overlay_hud::set_cursor_overlay(true);
                                crate::launcher::set_primestation_topmost(&app, false, false);
                                if !prev_active {
                                    show_native_mode_osd(&app, true, &mouse_combo, mouse_hold_ms);
                                }
                            } else {
                                crate::overlay_hud::set_cursor_overlay(false);
                                crate::set_main_cursor_visible(&app, false);
                                win32_desktop_mouse::park_cursor_corner();
                                if dm_left_down {
                                    win32_desktop_mouse::set_left_button(false);
                                    dm_left_down = false;
                                }
                                if dm_right_down {
                                    win32_desktop_mouse::set_right_button(false);
                                    dm_right_down = false;
                                }
                                let game_active = app
                                    .try_state::<crate::AppState>()
                                    .map(|st| st.launcher.get_running().is_some())
                                    .unwrap_or(false);
                                if !game_locked && !game_active {
                                    crate::restore_main_window_from_taskbar(&app);
                                }
                                if prev_active {
                                    show_native_mode_osd(&app, false, &mouse_combo, mouse_hold_ms);
                                }
                            }
                        }
                    }
                    DualSenseCommand::SetMouseModeShortcut { combo, hold_ms } => {
                        mouse_combo = combo;
                        mouse_hold_ms = hold_ms.clamp(500, 10_000);
                        touchpad_held_since = None;
                        touchpad_long_fired = false;
                        touchpad_tick_stage = 0;
                        touchpad_osd_last_pct = 0;
                    }
                }
            }

            if !enabled {
                break;
            }

            if let Some((_, until)) = active_rumble {
                if Instant::now() >= until {
                    active_rumble = None;
                    pending_output = true;
                    urgent_haptic = true;
                }
            }

            // Long-press PS button detection (>= 500ms) — summons PrimeStation Bottom Overlay EVEN IN-GAME!
            if prev_buttons.ps {
                let started = ps_pressed_since.get_or_insert_with(Instant::now);
                if !ps_long_fired && started.elapsed() >= Duration::from_millis(500) {
                    ps_long_fired = true;
                    let was_mouse_active = installer_mouse_mode || forced_mouse_mode;
                    in_game_low_power = false;
                    game_locked = false;
                    installer_mouse_mode = false;
                    forced_mouse_mode = false;
                    DESKTOP_MOUSE_ACTIVE.store(false, Ordering::SeqCst);
                    crate::overlay_hud::set_cursor_overlay(false);
                    if dm_left_down {
                        win32_desktop_mouse::set_left_button(false);
                        dm_left_down = false;
                    }
                    if dm_right_down {
                        win32_desktop_mouse::set_right_button(false);
                        dm_right_down = false;
                    }
                    if was_mouse_active {
                        show_native_mode_osd(&app, false, &mouse_combo, mouse_hold_ms);
                        let _ = app.emit(
                            "desktop-mouse-mode-changed",
                            DesktopMouseModePayload {
                                active: false,
                                forced: false,
                            },
                        );
                    }
                    active_rumble = Some(((95, 95), Instant::now() + Duration::from_millis(95)));
                    pending_output = true;
                    if let Some(st) = app.try_state::<crate::AppState>() {
                        if st.launcher.get_running().is_some() {
                            st.launcher.set_overlay_active(true);
                        }
                    }
                    crate::restore_main_window_from_taskbar(&app);
                    let _ = app.emit("ps-long-overlay", true);
                }
            } else if ps_pressed_since.is_some() {
                if !ps_long_fired && !game_locked {
                    let minimized = app
                        .get_webview_window("main")
                        .and_then(|w| w.is_minimized().ok())
                        .unwrap_or(false);
                    if !minimized {
                        emit_action(&app, "ps");
                    }
                }
                ps_pressed_since = None;
                ps_long_fired = false;
            }

            // CUSTOMIZABLE HOLD COMBO -> GLOBAL FORCED CONTROLLER-MOUSE TOGGLE!
            // Default: D-Pad Down + Touchpad + R2 (Right Trigger) held for 3.0s so it NEVER collides
            // with in-game Touchpad menus, while working ANYWHERE (desktop, installers, browser, games)!
            let combo_currently_held =
                is_mouse_combo_held(&mouse_combo, prev_buttons, prev_l2_raw, prev_r2_raw);
            if combo_currently_held {
                let started = touchpad_held_since.get_or_insert_with(Instant::now);
                let held_ms = started.elapsed().as_millis() as u64;
                let progress_delay_ms = (mouse_hold_ms / 6).clamp(180, 350);
                let hold_secs = mouse_hold_ms as f32 / 1000.0;
                // Show live native Always-on-Top OSD progress bar so the user SEES the combo hold!
                if !touchpad_long_fired && held_ms >= progress_delay_ms && held_ms < mouse_hold_ms {
                    let pct = ((held_ms * 100) / mouse_hold_ms.max(1)).clamp(10, 99) as u8;
                    if pct.saturating_sub(touchpad_osd_last_pct) >= 8 || touchpad_osd_last_pct == 0 {
                        touchpad_osd_last_pct = pct;
                        let is_hu = is_app_hungarian(&app);
                        let label = format_combo_label(&mouse_combo, is_hu);
                        crate::overlay_hud::show_touchpad_hold_progress(
                            !forced_mouse_mode,
                            pct,
                            &label,
                            hold_secs,
                            is_hu,
                        );
                    }
                }
                // Evenly spaced tactile haptic countdown ticks at ~33% and ~66% of configured hold time!
                let tick1_ms = mouse_hold_ms / 3;
                let tick2_ms = (mouse_hold_ms * 2) / 3;
                if !touchpad_long_fired
                    && mouse_hold_ms >= 1200
                    && touchpad_tick_stage == 0
                    && held_ms >= tick1_ms
                {
                    touchpad_tick_stage = 1;
                    active_rumble = Some(((45, 45), Instant::now() + Duration::from_millis(35)));
                    pending_output = true;
                    urgent_haptic = true;
                } else if !touchpad_long_fired
                    && mouse_hold_ms >= 1800
                    && touchpad_tick_stage == 1
                    && held_ms >= tick2_ms
                {
                    touchpad_tick_stage = 2;
                    active_rumble = Some(((80, 80), Instant::now() + Duration::from_millis(45)));
                    pending_output = true;
                    urgent_haptic = true;
                }
                if !touchpad_long_fired && held_ms >= mouse_hold_ms {
                    touchpad_long_fired = true;
                    touchpad_tick_stage = 3;
                    touchpad_osd_last_pct = 0;
                    forced_mouse_mode = !forced_mouse_mode;
                    if !forced_mouse_mode {
                        installer_mouse_mode = false;
                    }
                    let active = forced_mouse_mode || installer_mouse_mode;
                    DESKTOP_MOUSE_ACTIVE.store(active, Ordering::SeqCst);
                    crate::logger::info(
                        "dualsense",
                        &format!(
                            "Mouse-mode combo ({:?} for {}ms) toggled FORCED Controller-Mouse Mode -> {}",
                            mouse_combo, mouse_hold_ms, forced_mouse_mode
                        ),
                    );
                    if active {
                        active_nav_dir = None;
                        prev_stick_dir = None;
                        dm_acc_x = 0.0;
                        dm_acc_y = 0.0;
                        dm_last_move = Instant::now();
                        active_rumble =
                            Some(((165, 165), Instant::now() + Duration::from_millis(200)));
                        win32_desktop_mouse::unpark_cursor_if_parked();
                        crate::set_main_cursor_visible(&app, true);
                        crate::overlay_hud::set_cursor_overlay(true);
                        // Drop Always-on-Top synchronously so PrimeStation never floats over desktop/installer windows and swallows clicks!
                        crate::launcher::set_primestation_topmost(&app, false, false);
                        show_native_mode_osd(&app, true, &mouse_combo, mouse_hold_ms);
                    } else {
                        crate::overlay_hud::set_cursor_overlay(false);
                        crate::set_main_cursor_visible(&app, false);
                        win32_desktop_mouse::park_cursor_corner();
                        if dm_left_down {
                            win32_desktop_mouse::set_left_button(false);
                            dm_left_down = false;
                        }
                        if dm_right_down {
                            win32_desktop_mouse::set_right_button(false);
                            dm_right_down = false;
                        }
                        active_rumble =
                            Some(((75, 75), Instant::now() + Duration::from_millis(90)));
                        // Returning to Controller Mode automatically brings PrimeStation back up from taskbar
                        // (unless a game is actively running)!
                        let game_active = app
                            .try_state::<crate::AppState>()
                            .map(|st| st.launcher.get_running().is_some())
                            .unwrap_or(false);
                        if !game_locked && !game_active {
                            crate::restore_main_window_from_taskbar(&app);
                        }
                        show_native_mode_osd(&app, false, &mouse_combo, mouse_hold_ms);
                    }
                    pending_output = true;
                    urgent_haptic = true;
                    let _ = app.emit(
                        "desktop-mouse-mode-changed",
                        DesktopMouseModePayload {
                            active,
                            forced: forced_mouse_mode,
                        },
                    );
                }
            } else {
                if touchpad_osd_last_pct > 0 && !touchpad_long_fired {
                    crate::overlay_hud::hide_osd();
                }
                touchpad_held_since = None;
                touchpad_long_fired = false;
                touchpad_tick_stage = 0;
                touchpad_osd_last_pct = 0;
            }

            let desktop_mouse_mode = forced_mouse_mode || installer_mouse_mode;

            // ZERO-STALL BLUETOOTH OUTPUT WRITES:
            // On Bluetooth, Windows HID WriteFile can block for 100–500ms waiting for L2CAP ACK.
            // NEVER write lightbar updates while the user is actively navigating! Wait 1200ms after input settles.
            let output_ready = if urgent_haptic {
                last_output_write.elapsed() >= Duration::from_millis(80)
            } else if is_bt {
                last_user_input.elapsed() >= Duration::from_millis(1200)
                    && last_output_write.elapsed() >= Duration::from_millis(800)
            } else {
                last_output_write.elapsed() >= Duration::from_millis(120)
            };
            if pending_output && bt_full_mode && output_ready {
                let rumble = active_rumble.map(|(m, _)| m).unwrap_or((0, 0));
                // Glowing bright Cyan lightbar whenever Forced Controller-Mouse Mode is active!
                let effective_rgb = if forced_mouse_mode {
                    (0, 229, 255)
                } else {
                    lightbar_rgb
                };
                send_output(&dev, kind, is_bt, effective_rgb, rumble, adaptive_triggers);
                pending_output = false;
                urgent_haptic = false;
                last_output_write = Instant::now();
            }

            // TRUE <2ms REALTIME NON-BLOCKING OVERLAPPED READ + COMPLETE RING-BUFFER DRAIN:
            // Drains EVERY queued HID packet (up to 2048 packets / 6ms budget) so buffered reports can NEVER
            // cause delayed or runaway scrolling after the user releases a button!
            let suppressed = in_game_low_power || game_locked || desktop_mouse_mode;
            let mut latest_n = 0usize;
            let mut read_err = false;
            let mut drained = 0usize;
            let drain_start = Instant::now();
            while drained < 2048 {
                match dev.read(&mut drain_buf) {
                    Ok(m) if m >= 10 => {
                        buf[..m].copy_from_slice(&drain_buf[..m]);
                        latest_n = m;
                        drained += 1;
                        if drained >= 32 && drain_start.elapsed() >= Duration::from_millis(6) {
                            break;
                        }
                    }
                    Ok(_) => break,
                    Err(_) => {
                        read_err = true;
                        break;
                    }
                }
            }

            if read_err {
                break;
            }

            if latest_n >= 10 {
                idle_ticks = 0;
                last_packet_at = Instant::now();

                if let Some(parsed) = parse_hid_report(kind, is_bt, &buf, latest_n) {
                    if parsed.detected_bt && !is_bt {
                        is_bt = true;
                        if let Ok(mut st) = status_arc.lock() {
                            st.connection_type = "bluetooth".to_string();
                            let _ = app.emit("dualsense-status", st.clone());
                        }
                    }
                    if parsed.full_bt_report && !bt_full_mode {
                        bt_full_mode = true;
                        pending_output = true;
                    } else if is_bt
                        && !bt_full_mode
                        && last_user_input.elapsed() >= Duration::from_millis(350)
                        && last_bt_wake.elapsed() >= Duration::from_millis(1200)
                    {
                        // Aggressively wake Bluetooth DualSense / DS4 into full 0x31 / 0x11 report mode
                        // so live hardware battery telemetry streams immediately without ever getting stuck!
                        last_bt_wake = Instant::now();
                        if kind.is_dualsense() {
                            let mut feat = [0u8; 41];
                            feat[0] = 0x05;
                            let _ = dev.get_feature_report(&mut feat);
                        } else {
                            let mut feat = [0u8; 37];
                            feat[0] = 0x02;
                            let _ = dev.get_feature_report(&mut feat);
                        }
                    }

                    let norm_left = |v: u8| -> f32 {
                        let f = (v as f32 - 127.5) / 127.5;
                        if f.abs() < 0.22 {
                            0.0
                        } else {
                            f.clamp(-1.0, 1.0)
                        }
                    };
                    // Generous 0.34 radial deadzone on Right Stick so worn DualSense stick drift NEVER self-scrolls!
                    let raw_rx = ((parsed.rx as f32 - 127.5) / 127.5).clamp(-1.0, 1.0);
                    let raw_ry = ((parsed.ry as f32 - 127.5) / 127.5).clamp(-1.0, 1.0);
                    let r_mag = (raw_rx * raw_rx + raw_ry * raw_ry).sqrt();
                    let (rx, ry) = if r_mag < 0.34 {
                        (0.0, 0.0)
                    } else {
                        (
                            if raw_rx.abs() < 0.24 { 0.0 } else { raw_rx },
                            if raw_ry.abs() < 0.24 { 0.0 } else { raw_ry },
                        )
                    };
                    let lx = norm_left(parsed.lx);
                    let ly = norm_left(parsed.ly);
                    let l2 = if parsed.l2 > 38 {
                        parsed.l2 as f32 / 255.0
                    } else {
                        0.0
                    };
                    let r2 = if parsed.r2 > 38 {
                        parsed.r2 as f32 / 255.0
                    } else {
                        0.0
                    };

                    prev_l2_raw = parsed.l2;
                    prev_r2_raw = parsed.r2;
                    let combo_held_packet =
                        is_mouse_combo_held(&mouse_combo, parsed.buttons, parsed.l2, parsed.r2);

                    // 0. NATIVE WINDOWS DESKTOP CONTROLLER-MOUSE MODE (for ISO setup.exe / Forced Mouse Mode!)
                    // Drives the real OS mouse cursor, Left/Right click, Enter/Escape/Arrows/Wheel at ~125Hz!
                    // Suppress clicks & arrow taps while the user holds the Mouse Mode exit combo so
                    // exiting via e.g. D-Pad Down + Touchpad + R2 never triggers an accidental click!
                    if desktop_mouse_mode {
                        if combo_held_packet {
                            if dm_left_down {
                                win32_desktop_mouse::set_left_button(false);
                                dm_left_down = false;
                            }
                            if dm_right_down {
                                win32_desktop_mouse::set_right_button(false);
                                dm_right_down = false;
                            }
                        } else {
                            // Left click: Cross OR R2 (supports click & drag!)
                            let want_left = parsed.buttons.cross || r2 > 0.55;
                            if want_left != dm_left_down {
                                dm_left_down = want_left;
                                win32_desktop_mouse::set_left_button(want_left);
                            }
                            // Right click: Square OR L2
                            let want_right = parsed.buttons.square || l2 > 0.55;
                            if want_right != dm_right_down {
                                dm_right_down = want_right;
                                win32_desktop_mouse::set_right_button(want_right);
                            }
                            // Rising-edge keyboard & scroll-wheel shortcuts
                            if !prev_buttons.triangle && parsed.buttons.triangle {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_RETURN);
                            }
                            if !prev_buttons.circle && parsed.buttons.circle {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_ESCAPE);
                            }
                            if !prev_buttons.options && parsed.buttons.options {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_TAB);
                            }
                            if !prev_buttons.dpad_up && parsed.buttons.dpad_up {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_UP);
                            }
                            if !prev_buttons.dpad_down && parsed.buttons.dpad_down {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_DOWN);
                            }
                            if !prev_buttons.dpad_left && parsed.buttons.dpad_left {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_LEFT);
                            }
                            if !prev_buttons.dpad_right && parsed.buttons.dpad_right {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_RIGHT);
                            }
                            if !prev_buttons.l1 && parsed.buttons.l1 {
                                win32_desktop_mouse::scroll_wheel(120);
                            }
                            if !prev_buttons.r1 && parsed.buttons.r1 {
                                win32_desktop_mouse::scroll_wheel(-120);
                            }
                        }

                        // Smooth quadratic stick-to-mouse velocity (Left OR Right stick — whichever is deflected more!)
                        let raw_lx = ((parsed.lx as f32 - 127.5) / 127.5).clamp(-1.0, 1.0);
                        let raw_ly = ((parsed.ly as f32 - 127.5) / 127.5).clamp(-1.0, 1.0);
                        let l_mag = (raw_lx * raw_lx + raw_ly * raw_ly).sqrt();
                        let (sx, sy) = if r_mag >= l_mag {
                            (raw_rx, raw_ry)
                        } else {
                            (raw_lx, raw_ly)
                        };
                        dm_stick_x = sx;
                        dm_stick_y = sy;

                        // Touchpad swipe also moves real Windows mouse cursor!
                        if let Some((tx, ty)) = parsed.touch {
                            if let Some((px, py)) = prev_touch {
                                let dx = ((tx as f32 - px as f32) * 0.85) as i32;
                                let dy = ((ty as f32 - py as f32) * 0.85) as i32;
                                if dx.abs() > 1 || dy.abs() > 1 {
                                    let moved = win32_desktop_mouse::move_by(dx, dy);
                                    if !moved
                                        && !self_elevated
                                        && dm_last_uipi_warn.elapsed() >= Duration::from_secs(20)
                                    {
                                        dm_last_uipi_warn = Instant::now();
                                        crate::logger::warn(
                                            "dualsense",
                                            "Touchpad SetCursorPos blocked by Windows UIPI (elevated foreground window)",
                                        );
                                        let _ = app.emit("desktop-mouse-uipi-blocked", true);
                                    }
                                    prev_touch = Some((tx, ty));
                                }
                            } else {
                                prev_touch = Some((tx, ty));
                            }
                        } else {
                            prev_touch = None;
                        }
                    }

                    // 1. Instant 0ms non-directional button presses (suppressed while holding Mouse Mode combo!)
                    let nav_suppressed = suppressed || combo_held_packet;
                    if parsed.buttons != prev_buttons {
                        last_user_input = Instant::now();
                        if !nav_suppressed {
                            emit_non_dir_presses(&app, prev_buttons, parsed.buttons);
                        }
                        prev_buttons = parsed.buttons;
                    }

                    // 2. Hardware-driven D-Pad + Left Stick navigation & repeat (100% in Rust!):
                    // Stops the EXACT millisecond the physical button/stick is released & emits instant stop signal!
                    if !nav_suppressed {
                        let (desired_dir, next_stick_dir) =
                            compute_hardware_dir(parsed.buttons, lx, ly, prev_stick_dir);
                        prev_stick_dir = next_stick_dir;
                        let now = Instant::now();

                        match desired_dir {
                            Some(dir) => {
                                last_user_input = now;
                                if active_nav_dir != Some(dir) {
                                    active_nav_dir = Some(dir);
                                    next_nav_repeat = now + Duration::from_millis(300);
                                    emit_action(&app, dir);
                                } else if now >= next_nav_repeat {
                                    next_nav_repeat = now + Duration::from_millis(110);
                                    emit_action(&app, dir);
                                }
                            }
                            None => {
                                if active_nav_dir.is_some() {
                                    active_nav_dir = None;
                                    let _ = app.emit("dualsense-nav-stop", true);
                                }
                            }
                        }
                    } else {
                        if active_nav_dir.is_some() {
                            active_nav_dir = None;
                            let _ = app.emit("dualsense-nav-stop", true);
                        }
                        prev_stick_dir = None;
                    }

                    // 3. Emit analog stick events ONLY for deliberate Right Stick / trigger input (20Hz cap + timestamp!)
                    if !suppressed && last_stick_emit.elapsed() >= Duration::from_millis(50) {
                        let rs_active = rx != 0.0 || ry != 0.0 || l2 > 0.0 || r2 > 0.0;
                        if rs_active {
                            last_user_input = Instant::now();
                        }
                        if rs_active || right_stick_was_active {
                            right_stick_was_active = rs_active;
                            let _ = app.emit(
                                "dualsense-sticks",
                                DualSenseStickEvent {
                                    lx: 0.0,
                                    ly: 0.0,
                                    rx,
                                    ry,
                                    l2,
                                    r2,
                                    sent_ms: now_epoch_ms(),
                                },
                            );
                            last_stick_emit = Instant::now();
                        }
                    }

                    // 4. Touchpad deltas (50Hz cap, only when actively touched)
                    if !suppressed {
                        if let Some((x, y)) = parsed.touch {
                            if let Some((px, py)) = prev_touch {
                                if last_touch_emit.elapsed() >= Duration::from_millis(20) {
                                    let dx = x as f32 - px as f32;
                                    let dy = y as f32 - py as f32;
                                    if dx.abs() > 1.5 || dy.abs() > 1.5 {
                                        last_user_input = Instant::now();
                                        let _ = app.emit(
                                            "dualsense-touch",
                                            DualSenseTouchEvent {
                                                dx,
                                                dy,
                                                active: true,
                                                clicked: parsed.buttons.touchpad,
                                            },
                                        );
                                        last_touch_emit = Instant::now();
                                        prev_touch = Some((x, y));
                                    }
                                }
                            } else {
                                prev_touch = Some((x, y));
                            }
                        } else {
                            prev_touch = None;
                        }
                    }

                    // 5. Aggressive & calibrated battery telemetry + Charger Connected + 20% Low / 10% Critical alerts!
                    if let Some((raw_pct, raw_charging, raw_full, level_raw, raw_byte)) =
                        parsed.battery
                    {
                        if raw_byte != last_raw_bat_byte {
                            last_raw_bat_byte = raw_byte;
                            crate::logger::info(
                                "dualsense",
                                &format!(
                                    "HID battery byte=0x{:02x} (status=0x{:x}, level={}, raw_pct={}%, charging={}, full={})",
                                    raw_byte,
                                    (raw_byte >> 4) & 0x0F,
                                    level_raw,
                                    raw_pct,
                                    raw_charging,
                                    raw_full
                                ),
                            );
                        }

                        let cal = battery_calibrator.update(
                            raw_pct,
                            raw_charging,
                            raw_full,
                            level_raw,
                            Instant::now(),
                        );

                        if cal.percent != last_battery || cal.state_str != last_state_str {
                            last_battery = cal.percent;
                            last_state_str = cal.state_str.to_string();
                            let controller_name = if let Ok(mut st) = status_arc.lock() {
                                st.battery_percent = cal.percent;
                                st.charging = cal.charging;
                                st.battery_state = cal.state_str.to_string();
                                let conn_type = st.connection_type.clone();
                                if let Some(first) = st.connected_controllers.first_mut() {
                                    first.battery_percent = Some(cal.percent);
                                    first.charging = cal.charging;
                                    first.battery_state = cal.state_str.to_string();
                                    first.connection_type = conn_type;
                                }
                                let _ = app.emit("dualsense-status", st.clone());
                                st.name.clone()
                            } else {
                                kind.display_name().to_string()
                            };

                            if cal.charger_just_connected {
                                let is_hu = is_app_hungarian(&app);
                                crate::logger::info(
                                    "dualsense",
                                    &format!(
                                        "Controller charger connected: '{}' at {}%",
                                        controller_name, cal.percent
                                    ),
                                );
                                crate::overlay_hud::show_charger_connected_osd(
                                    cal.percent,
                                    &controller_name,
                                    is_hu,
                                );
                                active_rumble = Some((
                                    (75, 55),
                                    Instant::now() + Duration::from_millis(90),
                                ));
                                pending_output = true;
                                urgent_haptic = true;
                                let _ = app.emit(
                                    "dualsense-charger-connected",
                                    ChargerConnectedEvent {
                                        percent: cal.percent,
                                        controller_name: controller_name.clone(),
                                    },
                                );
                            }

                            if let Some(alert) =
                                battery_alerts.check(cal.percent, cal.charging, cal.state_str)
                            {
                                let is_critical = alert == BatteryAlertLevel::Critical10;
                                let is_hu = is_app_hungarian(&app);
                                crate::logger::warn(
                                    "dualsense",
                                    &format!(
                                        "Controller battery alert: {:?} ({}% on '{}')",
                                        alert, cal.percent, controller_name
                                    ),
                                );
                                crate::overlay_hud::show_battery_osd(
                                    is_critical,
                                    cal.percent,
                                    &controller_name,
                                    is_hu,
                                );
                                active_rumble = Some((
                                    if is_critical { (190, 190) } else { (110, 85) },
                                    Instant::now()
                                        + Duration::from_millis(if is_critical { 260 } else { 130 }),
                                ));
                                pending_output = true;
                                urgent_haptic = true;
                                let _ = app.emit(
                                    "dualsense-battery-alert",
                                    BatteryAlertEvent {
                                        level: if is_critical { "critical" } else { "low" }
                                            .to_string(),
                                        percent: cal.percent,
                                        controller_name,
                                    },
                                );
                            }
                        } else if cal.charger_just_connected {
                            // Even if % stayed identical (e.g. 75% discharging -> 75% charging),
                            // still notify charger connected!
                            let is_hu = is_app_hungarian(&app);
                            let controller_name = status_arc
                                .lock()
                                .map(|st| st.name.clone())
                                .unwrap_or_else(|_| kind.display_name().to_string());
                            crate::overlay_hud::show_charger_connected_osd(
                                cal.percent,
                                &controller_name,
                                is_hu,
                            );
                            let _ = app.emit(
                                "dualsense-charger-connected",
                                ChargerConnectedEvent {
                                    percent: cal.percent,
                                    controller_name,
                                },
                            );
                        }
                    }
                }
            } else {
                // NEVER repeat blindly when hardware packets have stopped!
                // On simple BT 0x01 links that only report on change, allow brief <=90ms bridge ONLY if live,
                // otherwise clear immediately and emit dualsense-nav-stop so runaway scrolling is impossible!
                if let Some(dir) = active_nav_dir {
                    if !suppressed && !bt_full_mode && last_packet_at.elapsed() <= Duration::from_millis(90) {
                        let now = Instant::now();
                        if now >= next_nav_repeat {
                            next_nav_repeat = now + Duration::from_millis(110);
                            emit_action(&app, dir);
                        }
                    } else if last_packet_at.elapsed() > Duration::from_millis(90) {
                        active_nav_dir = None;
                        prev_stick_dir = None;
                        let _ = app.emit("dualsense-nav-stop", true);
                    }
                }

                let low_power_sleep = (in_game_low_power || game_locked) && !desktop_mouse_mode;
                idle_ticks += 1;
                // Faster (~0.9s) disconnect/switchover detection so plugging BT DualSense into PC USB
                // immediately switches to USB HID and reads live battery without a 2.5s freeze!
                let disconnect_threshold = if low_power_sleep { 80 } else { 450 };
                if idle_ticks >= disconnect_threshold {
                    let _ = api.refresh_devices();
                    let still_present = api.device_list().any(|d| {
                        d.vendor_id() == SONY_VID && classify_sony_pid(d.product_id()).is_some()
                    });
                    if !still_present {
                        break;
                    }
                    // Also proactively wake BT simple mode if silent while plugged into wall charger
                    if is_bt && !bt_full_mode && last_bt_wake.elapsed() >= Duration::from_millis(1200)
                    {
                        last_bt_wake = Instant::now();
                        if kind.is_dualsense() {
                            let mut feat = [0u8; 41];
                            feat[0] = 0x05;
                            let _ = dev.get_feature_report(&mut feat);
                        } else {
                            let mut feat = [0u8; 37];
                            feat[0] = 0x02;
                            let _ = dev.get_feature_report(&mut feat);
                        }
                    }
                    idle_ticks = 0;
                }
            }

            // Continuous 125 Hz stick-to-mouse integration (stays silky smooth even over Bluetooth simple reports!)
            if desktop_mouse_mode {
                let dt = dm_last_move.elapsed().as_secs_f32().min(0.05);
                if dt >= 0.008 {
                    dm_last_move = Instant::now();
                    let curve = |v: f32| -> f32 {
                        let a = v.abs();
                        if a <= 0.18 {
                            0.0
                        } else {
                            let n = (a - 0.18) / 0.82;
                            v.signum() * n.powf(1.65) * 980.0
                        }
                    };
                    dm_acc_x += curve(dm_stick_x) * dt;
                    dm_acc_y += curve(dm_stick_y) * dt;
                    let step_x = dm_acc_x.trunc() as i32;
                    let step_y = dm_acc_y.trunc() as i32;
                    if step_x != 0 || step_y != 0 {
                        dm_acc_x -= step_x as f32;
                        dm_acc_y -= step_y as f32;
                        let moved = win32_desktop_mouse::move_by(step_x, step_y);
                        if !self_elevated && dm_last_uipi_warn.elapsed() >= Duration::from_secs(20) {
                            let uipi_blocked = if !moved {
                                true
                            } else if dm_last_uipi_probe.elapsed() >= Duration::from_millis(1500) {
                                dm_last_uipi_probe = Instant::now();
                                win32_desktop_mouse::is_foreground_window_elevated()
                            } else {
                                false
                            };
                            if uipi_blocked {
                                dm_last_uipi_warn = Instant::now();
                                crate::logger::warn(
                                    "dualsense",
                                    "Foreground window is running as Administrator while PrimeStation is unelevated (Windows UIPI blocks synthetic mouse/clicks!)",
                                );
                                let _ = app.emit("desktop-mouse-uipi-blocked", true);
                            }
                        }
                    }
                }
            } else {
                dm_stick_x = 0.0;
                dm_stick_y = 0.0;
            }

            let low_power_sleep = (in_game_low_power || game_locked) && !desktop_mouse_mode;
            thread::sleep(Duration::from_millis(if low_power_sleep { 18 } else { 2 }));
        }

        // Clean disconnect reset (always release any held OS mouse buttons!)
        if dm_left_down {
            win32_desktop_mouse::set_left_button(false);
            dm_left_down = false;
        }
        if dm_right_down {
            win32_desktop_mouse::set_right_button(false);
            dm_right_down = false;
        }
        dm_stick_x = 0.0;
        dm_stick_y = 0.0;
        let _ = prev_buttons;
        if let Ok(mut st) = status_arc.lock() {
            *st = ControllerStatus::default();
            let _ = app.emit("dualsense-status", st.clone());
        }
        thread::sleep(Duration::from_millis(800));
    }
}

fn is_app_hungarian(app: &AppHandle) -> bool {
    app.try_state::<crate::AppState>()
        .and_then(|st| st.settings.lock().ok().map(|s| s.language == "hu"))
        .unwrap_or(false)
}

/// Evaluates whether EVERY button in the user's configured Mouse Mode shortcut combo is
/// currently held simultaneously. Accepts both digital trigger bits and analog trigger pull >= 130.
fn is_mouse_combo_held(combo: &[String], buttons: ButtonSnapshot, l2_raw: u8, r2_raw: u8) -> bool {
    if combo.is_empty() {
        return false;
    }
    combo.iter().all(|tok| match tok.as_str() {
        "dpad_down" => buttons.dpad_down,
        "dpad_up" => buttons.dpad_up,
        "dpad_left" => buttons.dpad_left,
        "dpad_right" => buttons.dpad_right,
        "touchpad" => buttons.touchpad,
        "r2" => buttons.r2 || r2_raw >= 130,
        "l2" => buttons.l2 || l2_raw >= 130,
        "l1" => buttons.l1,
        "r1" => buttons.r1,
        "l3" => buttons.l3,
        "r3" => buttons.r3,
        "options" => buttons.options,
        "create" => buttons.create,
        "cross" => buttons.cross,
        "circle" => buttons.circle,
        "square" => buttons.square,
        "triangle" => buttons.triangle,
        _ => false,
    })
}

fn format_combo_label(combo: &[String], is_hu: bool) -> String {
    if combo.is_empty() {
        return if is_hu {
            "Kikapcsolva".to_string()
        } else {
            "Disabled".to_string()
        };
    }
    combo
        .iter()
        .map(|tok| match (tok.as_str(), is_hu) {
            ("dpad_down", true) => "D-Pad Le",
            ("dpad_down", false) => "D-Pad Down",
            ("dpad_up", true) => "D-Pad Fel",
            ("dpad_up", false) => "D-Pad Up",
            ("dpad_left", true) => "D-Pad Bal",
            ("dpad_left", false) => "D-Pad Left",
            ("dpad_right", true) => "D-Pad Jobb",
            ("dpad_right", false) => "D-Pad Right",
            ("touchpad", _) => "Touchpad",
            ("r2", _) => "R2",
            ("l2", _) => "L2",
            ("l1", _) => "L1",
            ("r1", _) => "R1",
            ("l3", _) => "L3",
            ("r3", _) => "R3",
            ("options", _) => "Options",
            ("create", _) => "Create",
            ("cross", _) => "✕",
            ("circle", _) => "○",
            ("square", _) => "□",
            ("triangle", _) => "△",
            (other, _) => other,
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Displays the native Win32 Always-on-Top Click-Through OSD Notification Pill in <5ms
/// (guaranteed visible over PrimeStation, Desktop, installers, and when minimized to taskbar!).
fn show_native_mode_osd(app: &AppHandle, mouse_mode: bool, combo: &[String], hold_ms: u64) {
    let is_hu = is_app_hungarian(app);
    let label = format_combo_label(combo, is_hu);
    crate::overlay_hud::show_mode_osd(mouse_mode, &label, hold_ms as f32 / 1000.0, is_hu);
}

/// Converts a virtual-desktop screen pixel `(nx, ny)` into the exact Win32 `SendInput`
/// `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK` center-of-pixel coordinate `[0..=65535]`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn virtual_desk_pixel_to_abs(
    nx: i32,
    ny: i32,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
) -> (i32, i32) {
    let w = vw.max(1) as i64;
    let h = vh.max(1) as i64;
    let rel_x = (nx.saturating_sub(vx) as i64).clamp(0, w - 1);
    let rel_y = (ny.saturating_sub(vy) as i64).clamp(0, h - 1);
    let abs_x = ((rel_x * 65_536 + 32_768) / w).clamp(0, 65_535) as i32;
    let abs_y = ((rel_y * 65_536 + 32_768) / h).clamp(0, 65_535) as i32;
    (abs_x, abs_y)
}

pub fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(112);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(209);
        return (r, g, b);
    }
    (0, 112, 209)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dualsense_bt_simple_0x01_padded_to_78_bytes() {
        // Windows Bluetooth HID pads simple 0x01 DualSense reports to 78 bytes!
        // Buttons are at buf[5..8], while buf[8..10] are L2/R2 analog triggers.
        let mut buf = [0u8; 78];
        buf[0] = 0x01;
        buf[1] = 128; // lx center
        buf[2] = 128; // ly center
        buf[3] = 128; // rx center
        buf[4] = 128; // ry center
        buf[5] = 0x20 | 0x04; // Cross (0x20) + D-Pad Down (hat=4)
        buf[6] = 0x20; // Options
        buf[7] = 0x01; // PS button
        buf[8] = 0xFF; // L2 analog full (must NOT be misread as buttons!)
        buf[9] = 0xFF; // R2 analog full

        let parsed = parse_hid_report(ControllerKind::DualSense, true, &buf, 78)
            .expect("should parse BT simple 0x01");
        assert!(parsed.buttons.cross);
        assert!(parsed.buttons.dpad_down);
        assert!(parsed.buttons.options);
        assert!(parsed.buttons.ps);
        assert!(!parsed.buttons.square);
        assert!(!parsed.buttons.triangle);
        assert_eq!(parsed.l2, 0xFF);
        assert_eq!(parsed.r2, 0xFF);
    }

    #[test]
    fn parses_dualsense_bt_full_0x31_and_usb_0x01() {
        let mut bt31 = [0u8; 78];
        bt31[0] = 0x31;
        bt31[2] = 128;
        bt31[3] = 128;
        bt31[9] = 0x40 | 0x00; // Circle + D-Pad Up (hat=0)
        bt31[54] = 0x17; // charging, level 7 -> 75%
        let p31 = parse_hid_report(ControllerKind::DualSense, true, &bt31, 78).unwrap();
        assert!(p31.buttons.circle);
        assert!(p31.buttons.dpad_up);
        assert!(p31.full_bt_report);
        assert_eq!(p31.battery, Some((75, true, false, 7, 0x17)));

        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[1] = 128;
        usb[2] = 128;
        usb[8] = 0x80 | 0x08; // Triangle + hat neutral (8)
        let pusb = parse_hid_report(ControllerKind::DualSense, false, &usb, 64).unwrap();
        assert!(pusb.buttons.triangle);
        assert!(!pusb.buttons.dpad_up);
        assert!(!pusb.buttons.dpad_down);
    }

    #[test]
    fn hardware_dir_stops_immediately_on_release_and_respects_hysteresis() {
        let mut right_held = ButtonSnapshot::default();
        right_held.dpad_right = true;

        let (d1, _) = compute_hardware_dir(right_held, 0.0, 0.0, None);
        assert_eq!(d1, Some("right"));

        // Instant release -> None immediately!
        let (d2, _) = compute_hardware_dir(ButtonSnapshot::default(), 0.0, 0.0, None);
        assert_eq!(d2, None);

        // Left stick hysteresis: engage at 0.65, keep at 0.45, release at 0.20
        let (s1, st1) = compute_hardware_dir(ButtonSnapshot::default(), 0.65, 0.1, None);
        assert_eq!(s1, Some("right"));
        let (s2, st2) = compute_hardware_dir(ButtonSnapshot::default(), 0.45, 0.1, st1);
        assert_eq!(s2, Some("right"));
        let (s3, st3) = compute_hardware_dir(ButtonSnapshot::default(), 0.20, 0.0, st2);
        assert_eq!(s3, None);
        assert_eq!(st3, None);
    }

    #[test]
    fn virtual_desk_abs_coords_never_stall_at_1px_on_4k_or_multimonitor() {
        // Exhaustively verify EVERY single x pixel on a 4K (3840x2160) monitor round-trips
        // through Windows' `pixel = (abs * vw) / 65536` inverse formula with ZERO 1-pixel stalls!
        for x in 0..3840 {
            let (ax, _) = virtual_desk_pixel_to_abs(x, 1080, 0, 0, 3840, 2160);
            let mapped = ((ax as i64 * 3840) / 65_536) as i32;
            assert_eq!(mapped, x, "4K pixel x={} stalled (abs={})", x, ax);
        }
        // Negative-origin multi-monitor setup (left monitor at -1920..0, primary at 0..1920)
        for x in [-1920, -1919, -1, 0, 1, 1918, 1919] {
            let (ax, _) = virtual_desk_pixel_to_abs(x, 540, -1920, 0, 3840, 1080);
            let mapped = -1920 + ((ax as i64 * 3840) / 65_536) as i32;
            assert_eq!(mapped, x);
        }
    }

    #[test]
    fn battery_alert_tracker_fires_once_at_20_and_10_and_resets_on_charge() {
        let mut tracker = BatteryAlertTracker::default();
        // Normal discharge above 20%: silent
        assert_eq!(tracker.check(65, false, "discharging"), None);
        assert_eq!(tracker.check(25, false, "discharging"), None);

        // Hits <= 20% (DualSense step 15% or exact 20%): fires Low20 ONCE!
        assert_eq!(tracker.check(20, false, "discharging"), Some(BatteryAlertLevel::Low20));
        assert_eq!(tracker.check(20, false, "discharging"), None);
        assert_eq!(tracker.check(15, false, "discharging"), None);
        // Brief voltage bounce up to 25% during rumble must NOT re-trigger Low20!
        assert_eq!(tracker.check(25, false, "discharging"), None);
        assert_eq!(tracker.check(15, false, "discharging"), None);

        // Hits <= 10% (DualSense step 5% or exact 10%): fires Critical10 ONCE!
        assert_eq!(tracker.check(10, false, "discharging"), Some(BatteryAlertLevel::Critical10));
        assert_eq!(tracker.check(10, false, "discharging"), None);
        assert_eq!(tracker.check(5, false, "discharging"), None);

        // Plugging in charger resets both alerts cleanly
        assert_eq!(tracker.check(15, true, "charging"), None);
        assert_eq!(tracker.check(20, false, "discharging"), Some(BatteryAlertLevel::Low20));
        assert_eq!(tracker.check(5, false, "discharging"), Some(BatteryAlertLevel::Critical10));

        // Connecting a nearly dead controller (5%) fires Critical10 only, never a trailing Low20
        let mut fresh = BatteryAlertTracker::default();
        assert_eq!(fresh.check(5, false, "discharging"), Some(BatteryAlertLevel::Critical10));
        assert_eq!(fresh.check(15, false, "discharging"), None);
    }

    #[test]
    fn battery_calibrator_prevents_fake_100_jump_on_charger_plug_in_and_fires_alert() {
        let mut cal = BatteryCalibrator::default();
        let t0 = Instant::now();

        // Controller running on battery at 75%
        let r0 = cal.update(75, false, false, 7, t0);
        assert_eq!(r0.percent, 75);
        assert!(!r0.charging);
        assert!(!r0.charger_just_connected);

        // User plugs in USB charger 2s later -> DualSense ADC immediately spikes to 0x2 (Full) / 100%!
        let r1 = cal.update(100, true, true, 10, t0 + Duration::from_secs(2));
        assert!(r1.charging);
        assert!(r1.charger_just_connected, "must fire Charger Connected alert!");
        assert_eq!(r1.percent, 75, "must NOT artificially jump to 100% right on plug-in!");
        assert_eq!(r1.state_str, "charging");

        // 5 seconds later: no duplicate charger alert, still anchored realistically at 75%
        let r2 = cal.update(100, true, true, 10, t0 + Duration::from_secs(7));
        assert!(!r2.charger_just_connected);
        assert_eq!(r2.percent, 75);

        // User unplugs charger 10 seconds later -> honest 75%, ZERO jump!
        let r3 = cal.update(75, false, false, 7, t0 + Duration::from_secs(12));
        assert!(!r3.charging);
        assert_eq!(r3.percent, 75);

        // Plugs back in and charges for 30 minutes -> realistically reaches 100% Full!
        let r4 = cal.update(95, true, false, 9, t0 + Duration::from_secs(20));
        assert!(r4.charger_just_connected);
        assert_eq!(r4.percent, 75);
        let r5 = cal.update(100, true, true, 10, t0 + Duration::from_secs(20 + 30 * 60));
        assert_eq!(r5.percent, 100);
        assert_eq!(r5.state_str, "full");

        // Firmware quirk: status=0x2 with level_raw=7 (75%) must NOT decode as 100%
        let (pct, chg, full, lvl, _) = decode_dualsense_battery_byte(0x27);
        assert_eq!((pct, chg, full, lvl), (75, true, false, 7));
    }

    #[test]
    fn mouse_mode_combo_requires_all_configured_buttons_including_analog_r2() {
        let default_combo = vec![
            "dpad_down".to_string(),
            "touchpad".to_string(),
            "r2".to_string(),
        ];

        // Touchpad alone must NOT trigger default combo (prevents in-game map/menu collisions!)
        let mut b = ButtonSnapshot::default();
        b.touchpad = true;
        assert!(!is_mouse_combo_held(&default_combo, b, 0, 0));

        // D-Pad Down + Touchpad without R2 must NOT trigger
        b.dpad_down = true;
        assert!(!is_mouse_combo_held(&default_combo, b, 0, 40));

        // Pulling R2 analog trigger (>= 130) alongside D-Pad Down + Touchpad triggers cleanly!
        assert!(is_mouse_combo_held(&default_combo, b, 0, 180));

        // Digital R2 bit also triggers
        b.r2 = true;
        assert!(is_mouse_combo_held(&default_combo, b, 0, 0));

        // Empty combo disables the shortcut safely
        assert!(!is_mouse_combo_held(&[], b, 255, 255));

        assert_eq!(
            format_combo_label(&default_combo, true),
            "D-Pad Le + Touchpad + R2"
        );
        assert_eq!(
            format_combo_label(&default_combo, false),
            "D-Pad Down + Touchpad + R2"
        );
    }
}
