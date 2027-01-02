use crate::models::{
    ConnectedControllerInfo, ControllerStatus, DualSenseStickEvent, DualSenseTouchEvent,
};
use hidapi::{HidApi, HidDevice};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ControllerTakeoverEvent {
    slot: u8,
    mode: String,
    controller_name: String,
    glyph_family: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ControllerHoldProgressEvent {
    active: bool,
    kind: String, // "mouse_mode" | "takeover"
    title: String,
    subtitle: String,
    percent: u8,
}

fn emit_hold_progress(
    app: &AppHandle,
    active: bool,
    kind: &str,
    title: String,
    subtitle: String,
    percent: u8,
) {
    let _ = app.emit(
        "controller-hold-progress",
        ControllerHoldProgressEvent {
            active,
            kind: kind.to_string(),
            title,
            subtitle,
            percent,
        },
    );
}

fn clear_hold_progress(app: &AppHandle) {
    emit_hold_progress(app, false, "", String::new(), String::new(), 0);
}

const TAKEOVER_HOLD_MS: u64 = 3000;
const XBOX_GREEN_HEX: &str = "#22c55e";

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

/// Sends a clean, safe hardware `Escape` keypress to the currently focused game window so single-player
/// games open their native Pause menu right before PrimeStation lifts the transparent In-Game Overlay.
pub fn tap_escape_to_pause_game() {
    win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_ESCAPE);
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
    /// Sets Player 2's distinct lightbar color (default: #e11d48 Crimson Red).
    SetP2Lightbar(u8, u8, u8),
    /// Selects which controller slot(s) control the PrimeStation UI: `"both"` | `"p1"` | `"p2"`.
    SetPrimaryControllerMode(String),
    TriggerHaptic { left: u8, right: u8, duration_ms: u64 },
    SetAdaptiveTriggers(bool),
    /// Controls the physical orange Microphone Mute LED on DualSense / DualSense Edge controllers.
    SetMicMutedLed(bool),
    /// Sets the DualSense / DualShock internal speaker volume (0–100%, default 50%).
    SetSpeakerVolume(u8),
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
    /// Activates or stops per-game virtual controller input translation (DualSense/DS4 <-> Xbox 360/DS4 via ViGEmBus).
    SetGameTranslation {
        mode: String,
        rumble_passthrough: bool,
        game_title: String,
    },
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ControllerTranslationEvent {
    mode: String,
    game_title: String,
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

/// Native Windows XInput (`xinput1_4.dll` -> `xinput1_3.dll`) backend supporting:
/// - **Microsoft Xbox Wireless Adapter for Windows** (2.4 GHz proprietary dongle, up to 4 pads + live battery)
/// - **Xbox One S / Series X|S over Bluetooth** (+ live battery via XInput & `DEVPKEY_Bluetooth_Battery`)
/// - **Xbox One / Series X|S / Xbox 360 over USB Cable** (wired detection + rumble)
/// Zero external crates; dynamically loaded via `LoadLibraryW` + `GetProcAddress`.
#[cfg(target_os = "windows")]
mod win32_xinput {
    use once_cell::sync::OnceCell;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    type HMODULE = *mut c_void;
    type FARPROC = *const c_void;

    #[repr(C)]
    #[derive(Default, Copy, Clone, Debug)]
    pub struct XinputGamepad {
        pub w_buttons: u16,
        pub b_left_trigger: u8,
        pub b_right_trigger: u8,
        pub s_thumb_lx: i16,
        pub s_thumb_ly: i16,
        pub s_thumb_rx: i16,
        pub s_thumb_ry: i16,
    }

    #[repr(C)]
    #[derive(Default, Copy, Clone, Debug)]
    pub struct XinputState {
        pub dw_packet_number: u32,
        pub gamepad: XinputGamepad,
    }

    #[repr(C)]
    #[derive(Default, Copy, Clone, Debug)]
    pub struct XinputVibration {
        pub w_left_motor_speed: u16,
        pub w_right_motor_speed: u16,
    }

    #[repr(C)]
    #[derive(Default, Copy, Clone, Debug)]
    pub struct XinputBatteryInformation {
        pub battery_type: u8,
        pub battery_level: u8,
    }

    const _: () = assert!(std::mem::size_of::<XinputGamepad>() == 12);
    const _: () = assert!(std::mem::size_of::<XinputState>() == 16);
    const _: () = assert!(std::mem::size_of::<XinputVibration>() == 4);
    const _: () = assert!(std::mem::size_of::<XinputBatteryInformation>() == 2);

    type FnXInputGetState = unsafe extern "system" fn(u32, *mut XinputState) -> u32;
    type FnXInputSetState = unsafe extern "system" fn(u32, *const XinputVibration) -> u32;
    type FnXInputGetBatteryInformation =
        unsafe extern "system" fn(u32, u8, *mut XinputBatteryInformation) -> u32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(lpLibFileName: *const u16) -> HMODULE;
        fn GetProcAddress(hModule: HMODULE, lpProcName: *const u8) -> FARPROC;
    }

    struct XInputApi {
        get_state: FnXInputGetState,
        set_state: Option<FnXInputSetState>,
        get_battery: Option<FnXInputGetBatteryInformation>,
    }

    unsafe impl Send for XInputApi {}
    unsafe impl Sync for XInputApi {}

    static XINPUT_API: OnceCell<Option<XInputApi>> = OnceCell::new();

    fn load_api() -> Option<&'static XInputApi> {
        XINPUT_API
            .get_or_init(|| unsafe {
                for dll in ["xinput1_4.dll\0", "xinput1_3.dll\0"] {
                    let wide: Vec<u16> = dll.encode_utf16().collect();
                    let hmod = LoadLibraryW(wide.as_ptr());
                    if hmod.is_null() {
                        continue;
                    }
                    // Ordinal 100 (`XInputGetStateEx`) returns exact same XINPUT_STATE layout
                    // WITH bit 0x0400 (Xbox Guide Button) unmasked! Fallback cleanly to XInputGetState.
                    let p_get_ex = GetProcAddress(hmod, 100usize as *const u8);
                    let p_get = if !p_get_ex.is_null() {
                        p_get_ex
                    } else {
                        GetProcAddress(hmod, b"XInputGetState\0".as_ptr())
                    };
                    if p_get.is_null() {
                        continue;
                    }
                    let p_set = GetProcAddress(hmod, b"XInputSetState\0".as_ptr());
                    let p_bat = GetProcAddress(hmod, b"XInputGetBatteryInformation\0".as_ptr());
                    return Some(XInputApi {
                        get_state: std::mem::transmute(p_get),
                        set_state: if p_set.is_null() {
                            None
                        } else {
                            Some(std::mem::transmute(p_set))
                        },
                        get_battery: if p_bat.is_null() {
                            None
                        } else {
                            Some(std::mem::transmute(p_bat))
                        },
                    });
                }
                None
            })
            .as_ref()
    }

    pub fn get_state(user_index: u32) -> Option<XinputState> {
        let api = load_api()?;
        let mut st = XinputState::default();
        let rc = unsafe { (api.get_state)(user_index, &mut st) };
        if rc == 0 {
            Some(st)
        } else {
            None
        }
    }

    pub fn set_vibration(user_index: u32, left: u8, right: u8) {
        if let Some(api) = load_api() {
            if let Some(f) = api.set_state {
                let vib = XinputVibration {
                    w_left_motor_speed: (left as u16) * 257,
                    w_right_motor_speed: (right as u16) * 257,
                };
                unsafe {
                    let _ = f(user_index, &vib);
                }
            }
        }
    }

    pub fn get_battery(user_index: u32) -> Option<XinputBatteryInformation> {
        let api = load_api()?;
        let f = api.get_battery?;
        let mut info = XinputBatteryInformation::default();
        // 0 = BATTERY_DEVTYPE_GAMEPAD
        let rc = unsafe { f(user_index, 0, &mut info) };
        if rc == 0 {
            Some(info)
        } else {
            None
        }
    }

    #[derive(Debug, Clone, Default)]
    pub struct XboxTransportInfo {
        pub adapter_present: bool,
        pub bt_xbox_present: bool,
        pub bt_exact_battery: Option<u8>,
    }

    /// Lightweight non-blocking background detector that identifies Microsoft Xbox Wireless Adapter
    /// vs Bluetooth Xbox controllers (and reads exact 1% `DEVPKEY_Bluetooth_Battery` when over BT)
    /// without EVER blocking the 500Hz HID / XInput polling thread!
    pub struct XboxTransportProbe {
        info: Arc<Mutex<XboxTransportInfo>>,
        want_poll: Arc<AtomicBool>,
    }

    impl XboxTransportProbe {
        pub fn new() -> Self {
            let info = Arc::new(Mutex::new(XboxTransportInfo::default()));
            let want_poll = Arc::new(AtomicBool::new(false));
            let info_c = Arc::clone(&info);
            let want_c = Arc::clone(&want_poll);
            let _ = thread::Builder::new()
                .name("primestation-xbox-transport".into())
                .spawn(move || loop {
                    if !want_c.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_millis(1200));
                        continue;
                    }
                    if let Some(sample) = query_windows_xbox_transport() {
                        if let Ok(mut lock) = info_c.lock() {
                            *lock = sample;
                        }
                    }
                    for _ in 0..12 {
                        if !want_c.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(500));
                    }
                });
            Self { info, want_poll }
        }

        pub fn set_active(&self, active: bool) {
            self.want_poll.store(active, Ordering::Relaxed);
        }

        pub fn snapshot(&self) -> XboxTransportInfo {
            self.info.lock().map(|g| g.clone()).unwrap_or_default()
        }
    }

    fn query_windows_xbox_transport() -> Option<XboxTransportInfo> {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$adapter = $false
$btXbox = $false
$btBat = $null
$devs = Get-PnpDevice -Status OK
foreach ($d in $devs) {
  $fn = [string]$d.FriendlyName
  $id = [string]$d.InstanceId
  if ($fn -match 'Xbox Wireless Adapter|Xbox ACC|XBOXACC' -or $id -match 'VID_045E&PID_(02E6|02FE|02F0|0719)') {
    $adapter = $true
  }
  if (($fn -match 'Xbox' -and ($id -match 'BTHLE|BTHENUM')) -or ($id -match 'BTHLE.*045E|BTHENUM.*045E')) {
    $isConn = $false
    try {
      $cp = Get-PnpDeviceProperty -InstanceId $id -KeyName '{83DA6326-97A6-4088-9453-A1923F573B29} 15'
      if ($cp -and $cp.Data -eq $true) { $isConn = $true }
    } catch {}
    if ($isConn) {
      $btXbox = $true
      if ($btBat -eq $null) {
        try {
          $bp = Get-PnpDeviceProperty -InstanceId $id -KeyName '{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2'
          if ($bp -and $bp.Data -ne $null) { $btBat = [int]$bp.Data }
        } catch {}
      }
    }
  }
}
[PSCustomObject]@{ adapter = $adapter; bt = $btXbox; bat = $btBat } | ConvertTo-Json -Compress
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);
        let raw = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(5))?;
        let v = serde_json::from_str::<serde_json::Value>(raw.trim()).ok()?;
        Some(XboxTransportInfo {
            adapter_present: v.get("adapter").and_then(|x| x.as_bool()).unwrap_or(false),
            bt_xbox_present: v.get("bt").and_then(|x| x.as_bool()).unwrap_or(false),
            bt_exact_battery: v
                .get("bat")
                .and_then(|x| x.as_u64())
                .filter(|&b| b <= 100)
                .map(|b| b as u8),
        })
    }
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
mod win32_xinput {
    #[derive(Default, Copy, Clone, Debug)]
    pub struct XinputGamepad {
        pub w_buttons: u16,
        pub b_left_trigger: u8,
        pub b_right_trigger: u8,
        pub s_thumb_lx: i16,
        pub s_thumb_ly: i16,
        pub s_thumb_rx: i16,
        pub s_thumb_ry: i16,
    }

    #[derive(Default, Copy, Clone, Debug)]
    pub struct XinputState {
        pub dw_packet_number: u32,
        pub gamepad: XinputGamepad,
    }

    #[derive(Default, Copy, Clone, Debug)]
    pub struct XinputBatteryInformation {
        pub battery_type: u8,
        pub battery_level: u8,
    }

    #[derive(Debug, Clone, Default)]
    pub struct XboxTransportInfo {
        pub adapter_present: bool,
        pub bt_xbox_present: bool,
        pub bt_exact_battery: Option<u8>,
    }

    pub struct XboxTransportProbe;
    impl XboxTransportProbe {
        pub fn new() -> Self {
            Self
        }
        pub fn set_active(&self, _active: bool) {}
        pub fn snapshot(&self) -> XboxTransportInfo {
            XboxTransportInfo::default()
        }
    }

    pub fn get_state(_user_index: u32) -> Option<XinputState> {
        None
    }
    pub fn set_vibration(_user_index: u32, _left: u8, _right: u8) {}
    pub fn get_battery(_user_index: u32) -> Option<XinputBatteryInformation> {
        None
    }
}

#[derive(Debug, Clone, Copy)]
struct ParsedXinputState {
    buttons: ButtonSnapshot,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    raw_lx: f32,
    raw_ly: f32,
    raw_rx: f32,
    raw_ry: f32,
    l2: f32,
    r2: f32,
    l2_raw: u8,
    r2_raw: u8,
    view_menu_held: bool,
}

/// Pure, unit-tested XInput gamepad state parser.
/// Maps Xbox controls cleanly onto PrimeStation's canonical console actions AND inverts Y axes
/// (XInput is +Y UP, whereas HID/UI navigation & desktop mouse are +Y DOWN!).
fn parse_xinput_gamepad(gp: win32_xinput::XinputGamepad) -> ParsedXinputState {
    let w = gp.w_buttons;
    let buttons = ButtonSnapshot {
        dpad_up: (w & 0x0001) != 0,
        dpad_down: (w & 0x0002) != 0,
        dpad_left: (w & 0x0004) != 0,
        dpad_right: (w & 0x0008) != 0,
        options: (w & 0x0010) != 0,  // Menu / Start
        create: (w & 0x0020) != 0,   // View / Back
        l3: (w & 0x0040) != 0,       // LS click
        r3: (w & 0x0080) != 0,       // RS click
        l1: (w & 0x0100) != 0,       // LB
        r1: (w & 0x0200) != 0,       // RB
        ps: (w & 0x0400) != 0,       // Xbox Guide button (via XInputGetStateEx ordinal 100)
        cross: (w & 0x1000) != 0,    // A -> Confirm
        circle: (w & 0x2000) != 0,   // B -> Back
        square: (w & 0x4000) != 0,   // X -> Secondary
        triangle: (w & 0x8000) != 0, // Y -> Magnet / Enter
        l2: gp.b_left_trigger >= 130,
        r2: gp.b_right_trigger >= 130,
        touchpad: false,
        mute: false,
    };

    let raw_lx = (gp.s_thumb_lx as f32 / 32767.0).clamp(-1.0, 1.0);
    // CRITICAL: XInput +Y is UP; invert to +Y DOWN to match HID & screen coordinates!
    let raw_ly = -(gp.s_thumb_ly as f32 / 32767.0).clamp(-1.0, 1.0);
    let raw_rx = (gp.s_thumb_rx as f32 / 32767.0).clamp(-1.0, 1.0);
    let raw_ry = -(gp.s_thumb_ry as f32 / 32767.0).clamp(-1.0, 1.0);

    let lx = if raw_lx.abs() < 0.24 { 0.0 } else { raw_lx };
    let ly = if raw_ly.abs() < 0.24 { 0.0 } else { raw_ly };
    let r_mag = (raw_rx * raw_rx + raw_ry * raw_ry).sqrt();
    let (rx, ry) = if r_mag < 0.34 {
        (0.0, 0.0)
    } else {
        (
            if raw_rx.abs() < 0.24 { 0.0 } else { raw_rx },
            if raw_ry.abs() < 0.24 { 0.0 } else { raw_ry },
        )
    };
    let l2 = if gp.b_left_trigger > 38 {
        gp.b_left_trigger as f32 / 255.0
    } else {
        0.0
    };
    let r2 = if gp.b_right_trigger > 38 {
        gp.b_right_trigger as f32 / 255.0
    } else {
        0.0
    };

    ParsedXinputState {
        buttons,
        lx,
        ly,
        rx,
        ry,
        raw_lx,
        raw_ly,
        raw_rx,
        raw_ry,
        l2,
        r2,
        l2_raw: gp.b_left_trigger,
        r2_raw: gp.b_right_trigger,
        view_menu_held: buttons.create && buttons.options,
    }
}

/// Decodes XInput `XINPUT_BATTERY_INFORMATION` + transport detection into accurate PrimeStation
/// connection type (`"usb"` | `"wireless_adapter"` | `"bluetooth"`), battery %, and charging state.
fn decode_xinput_battery(
    battery_type: u8,
    battery_level: u8,
    bt_exact_pct: Option<u8>,
    adapter_present: bool,
    bt_xbox_present: bool,
) -> (&'static str, Option<u8>, bool, &'static str) {
    // 0x01 = BATTERY_TYPE_WIRED (USB cable)
    if battery_type == 0x01 {
        return ("usb", Some(100), true, "full");
    }

    // Wireless controller (Microsoft Xbox Wireless Adapter OR Bluetooth)
    let conn_type = if adapter_present && !bt_xbox_present {
        "wireless_adapter"
    } else if bt_xbox_present && !adapter_present {
        "bluetooth"
    } else if adapter_present {
        "wireless_adapter"
    } else {
        // Default wireless transport label when connected via XInput wireless receiver
        "wireless_adapter"
    };

    // If Bluetooth reports exact 1% DEVPKEY_Bluetooth_Battery, prefer that exact reading!
    if conn_type == "bluetooth" {
        if let Some(exact) = bt_exact_pct {
            return (conn_type, Some(exact.min(100)), false, "discharging");
        }
    }

    // Standard XInput 4-step hardware gauge (works natively on Microsoft Xbox Wireless Adapter & BT!)
    // 0x02 = ALKALINE, 0x03 = NIMH rechargeable
    if battery_type == 0x02 || battery_type == 0x03 {
        let pct = match battery_level {
            0 => 5,   // BATTERY_LEVEL_EMPTY -> triggers Critical 10% alert!
            1 => 20,  // BATTERY_LEVEL_LOW   -> triggers Low 20% alert!
            2 => 60,  // BATTERY_LEVEL_MEDIUM
            _ => 100, // BATTERY_LEVEL_FULL
        };
        return (conn_type, Some(pct), false, "discharging");
    }

    // Unknown battery type (e.g. third-party XInput pad without battery telemetry)
    (conn_type, None, false, "unknown")
}

/// Pure takeover keystroke check: **D-Pad Up + L2 + R2** (DualSense / DUALSHOCK 4) or
/// **D-Pad Up + LT + RT** (Xbox) held together for 3 seconds lets ANY connected controller
/// immediately take over primary UI control!
fn is_takeover_combo_held(buttons: ButtonSnapshot, l2_raw: u8, r2_raw: u8) -> bool {
    buttons.dpad_up && (buttons.l2 || l2_raw >= 130) && (buttons.r2 || r2_raw >= 130)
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

const MAX_SONY_SLOTS: usize = 4;

/// Returns whether a verified controller in `slot_num` (1-indexed: P1=1, P2=2, P3=3, P4=4) is allowed
/// to drive the PrimeStation UI under `mode` (`"both"` | `"p1"` | `"p2"` | `"p3"` | `"p4"`).
/// Safety fallback: if a specific slot is selected while fewer controllers are connected, P1 retains
/// UI control so the living-room console can never deadlock without a keyboard/mouse!
pub fn slot_controls_ui(slot_num: u8, mode: &str, total_verified: usize) -> bool {
    match mode {
        "p1" => slot_num == 1,
        "p2" => {
            if total_verified >= 2 {
                slot_num == 2
            } else {
                slot_num == 1
            }
        }
        "p3" => {
            if total_verified >= 3 {
                slot_num == 3
            } else {
                slot_num == 1
            }
        }
        "p4" => {
            if total_verified >= 4 {
                slot_num == 4
            } else {
                slot_num == 1
            }
        }
        _ => true,
    }
}

/// Distinct per-player lightbar colors so P1 & P2 controllers are immediately distinguishable:
/// - P1: configured primary lightbar color (default PS5 Cobalt Blue `#0070d1`)
/// - P2: configured P2 lightbar color (default Crimson Red `#e11d48`)
/// - P3: Emerald `#10b981`
/// - P4: Violet `#a855f7`
pub fn player_slot_lightbar_rgb(
    slot_num: u8,
    p1_rgb: (u8, u8, u8),
    p2_rgb: (u8, u8, u8),
) -> (u8, u8, u8) {
    match slot_num {
        1 => p1_rgb,
        2 => p2_rgb,
        3 => (16, 185, 129),
        _ => (168, 85, 247),
    }
}

fn dualsense_player_led_mask(slot_num: u8) -> u8 {
    match slot_num {
        1 => 0x04, // 1 center dot (P1)
        2 => 0x0A, // 2 dots (P2)
        3 => 0x15, // 3 dots (P3)
        _ => 0x1B, // 4 dots (P4)
    }
}

fn dualsense_speaker_hw_gain(vol_pct: u8) -> u8 {
    let v = vol_pct.min(100);
    if v == 0 {
        0x00 // Hardware mute
    } else {
        // Real DualSense internal speaker amplifier curve (0x28..0x64):
        // 25% -> 0x37 (quiet), 50% -> 0x46 (comfortable), 100% -> 0x64 (max)
        (0x28u16 + ((v as u16) * 60) / 100).min(0x64) as u8
    }
}

/// Lightweight speaker-volume-only HID report (`valid_flag0 = 0x20`, zero rumble/trigger/LED
/// writes!) so PrimeStation can keep DualSense / DUALSHOCK 4 speakers quieted or muted even while
/// games like GTA V / FiveM try to blast the controller speaker back to 100%!
fn send_speaker_volume_only(dev: &HidDevice, kind: ControllerKind, is_bt: bool, speaker_volume: u8) {
    let vol_pct = speaker_volume.min(100);
    if kind.is_dualsense() {
        let mut payload = [0u8; 47];
        payload[0] = if !is_bt || vol_pct == 0 { 0x20 | 0x80 } else { 0x20 };
        payload[5] = dualsense_speaker_hw_gain(vol_pct);
        payload[7] = if vol_pct == 0 { 0x00 } else { 0x20 };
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
    } else {
        let ds4_vol = ((vol_pct as u16 * 255) / 100).min(255) as u8;
        if !is_bt {
            let mut usb = [0u8; 32];
            usb[0] = 0x05;
            usb[1] = 0x40; // volume_speaker flag only (does not disturb game rumble/LED!)
            usb[21] = ds4_vol;
            let _ = dev.write(&usb);
        } else {
            let mut bt = [0u8; 78];
            bt[0] = 0x11;
            bt[1] = 0xC0;
            bt[3] = 0x40; // volume_speaker flag only
            bt[23] = ds4_vol;
            let mut hasher = crc32fast::Hasher::new();
            hasher.update(&[0xA2]);
            hasher.update(&bt[0..74]);
            let crc = hasher.finalize();
            bt[74..78].copy_from_slice(&crc.to_le_bytes());
            let _ = dev.write(&bt);
        }
    }
}

fn send_dualsense_output(
    dev: &HidDevice,
    is_bt: bool,
    rgb: (u8, u8, u8),
    rumble: (u8, u8),
    release_triggers: bool,
    mic_muted_led: bool,
    speaker_volume: u8,
    player_slot: u8,
) {
    let mut payload = [0u8; 47];
    let vol_pct = speaker_volume.min(100);
    // NEVER stiffen L2/R2 triggers! Only clear trigger resistance (`0x05` Off) when explicitly
    // requested on connect, and omit `0x04 | 0x08` otherwise so games have 100% native control.
    let trig_bits: u8 = if release_triggers { 0x04 | 0x08 } else { 0x00 };
    payload[0] = if !is_bt || vol_pct == 0 {
        0x03 | trig_bits | 0x20 | 0x80
    } else {
        0x03 | trig_bits | 0x20
    };
    payload[5] = dualsense_speaker_hw_gain(vol_pct);
    payload[7] = if vol_pct == 0 { 0x00 } else { 0x20 };
    // Bit 0x01 = Mic Mute LED, 0x04 = Lightbar, 0x10 = Player LEDs, 0x20 = Brightness
    payload[1] = 0x01 | 0x04 | 0x10 | 0x20;
    payload[2] = rumble.1;
    payload[3] = rumble.0;
    // Physical orange Mute button LED: 0x01 = Solid Orange (Mic Muted), 0x00 = Off (Mic Live)
    payload[8] = if mic_muted_led { 0x01 } else { 0x00 };

    if release_triggers {
        payload[10] = 0x05; // Right trigger Off / Free
        payload[21] = 0x05; // Left trigger Off / Free
    }

    payload[38] = 0x02;
    payload[42] = 0x00;
    payload[43] = dualsense_player_led_mask(player_slot);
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

fn send_ds4_output(
    dev: &HidDevice,
    is_bt: bool,
    rgb: (u8, u8, u8),
    rumble: (u8, u8),
    speaker_volume: u8,
) {
    let ds4_vol = ((speaker_volume.min(100) as u16 * 255) / 100).min(255) as u8;
    if !is_bt {
        let mut usb = [0u8; 32];
        usb[0] = 0x05;
        usb[1] = 0x07 | 0x40; // rumble + LED + flash + hardware speaker volume
        usb[4] = rumble.1; // weak/right motor
        usb[5] = rumble.0; // strong/left motor
        usb[6] = rgb.0;
        usb[7] = rgb.1;
        usb[8] = rgb.2;
        usb[21] = ds4_vol;
        let _ = dev.write(&usb);
    } else {
        let mut bt = [0u8; 78];
        bt[0] = 0x11;
        bt[1] = 0xC0;
        bt[3] = 0x07 | 0x40; // rumble + LED + flash + hardware speaker volume
        bt[6] = rumble.1;
        bt[7] = rumble.0;
        bt[8] = rgb.0;
        bt[9] = rgb.1;
        bt[10] = rgb.2;
        bt[23] = ds4_vol;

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
    release_triggers: bool,
    mic_muted_led: bool,
    speaker_volume: u8,
    player_slot: u8,
) {
    if kind.is_dualsense() {
        send_dualsense_output(
            dev,
            is_bt,
            rgb,
            rumble,
            release_triggers,
            mic_muted_led,
            speaker_volume,
            player_slot,
        );
    } else {
        send_ds4_output(dev, is_bt, rgb, rumble, speaker_volume);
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

/// Issues Sony's Bluetooth calibration Feature Report (`0x05` for DualSense/Edge, `0x02` for DUALSHOCK 4).
/// Serves TWO critical roles simultaneously:
/// 1. Switches Bluetooth DualSense / DUALSHOCK 4 into full `0x31` / `0x11` report mode (unlocking live battery % + LED control!).
/// 2. Acts as an over-the-air Bluetooth radio liveness probe on Windows: paired-but-powered-off controllers
///    fail `HidD_GetFeature` immediately so ghost controllers are NEVER shown on the Dashboard!
fn probe_sony_bt_feature(dev: &HidDevice, kind: ControllerKind) -> bool {
    // CRITICAL WINDOWS HID FIX: Windows `HidD_GetFeature` requires buffer length >=
    // `Capabilities.FeatureReportByteLength` (64–78 bytes on DualSense/DS4 Bluetooth!).
    // Using `[0u8; 78]` prevents `ERROR_INSUFFICIENT_BUFFER (122)` on Intel/Realtek BT stacks!
    let report_ids: &[u8] = if kind.is_dualsense() {
        &[0x05, 0x09, 0x20]
    } else {
        &[0x02, 0x04]
    };
    for &rid in report_ids {
        let mut feat = [0u8; 78];
        feat[0] = rid;
        if dev.get_feature_report(&mut feat).is_ok() {
            return true;
        }
    }
    false
}

struct ControllerSlot {
    dev: HidDevice,
    kind: ControllerKind,
    is_bt: bool,
    device_key: String,
    verified_alive: bool,
    opened_at: Instant,
    last_packet_at: Instant,
    last_probe_at: Instant,
    bt_full_mode: bool,
    last_bt_wake: Instant,
    last_output_write: Instant,
    last_user_input: Instant,
    pending_output: bool,
    urgent_haptic: bool,
    active_rumble: Option<((u8, u8), Instant)>,
    prev_buttons: ButtonSnapshot,
    prev_l2_raw: u8,
    prev_r2_raw: u8,
    active_nav_dir: Option<&'static str>,
    prev_stick_dir: Option<&'static str>,
    next_nav_repeat: Instant,
    ps_pressed_since: Option<Instant>,
    ps_long_fired: bool,
    #[allow(dead_code)]
    create_pressed_since: Option<Instant>,
    #[allow(dead_code)]
    create_long_fired: bool,
    combo_held_since: Option<Instant>,
    combo_long_fired: bool,
    combo_tick_stage: u8,
    combo_osd_last_pct: u8,
    takeover_held_since: Option<Instant>,
    takeover_fired: bool,
    takeover_tick_stage: u8,
    takeover_osd_last_pct: u8,
    prev_touch: Option<(u16, u16)>,
    last_stick_emit: Instant,
    last_touch_emit: Instant,
    right_stick_was_active: bool,
    dm_want_left: bool,
    dm_want_right: bool,
    dm_stick_x: f32,
    dm_stick_y: f32,
    battery_percent: u8,
    charging: bool,
    battery_state: String,
    last_raw_bat_byte: u8,
    remote_source: Option<String>,
}

fn discover_new_sony_controllers(
    api: &mut HidApi,
    open_keys: &HashSet<String>,
    probe_backoff: &mut HashMap<String, Instant>,
    calibrators: &mut HashMap<String, BatteryCalibrator>,
    suppress_virtual_ds4: bool,
) -> Vec<ControllerSlot> {
    if open_keys.len() >= MAX_SONY_SLOTS {
        return Vec::new();
    }
    let _ = api.refresh_devices();
    let now = Instant::now();
    probe_backoff.retain(|_, until| *until > now);

    // Collect all Sony controller HID interfaces; sort deterministically so DualSense/Edge claims P1
    // before DUALSHOCK 4 when both boot simultaneously, and prefer the true Gamepad usage interface!
    let mut candidates: Vec<(&hidapi::DeviceInfo, ControllerKind, bool, String, u8, u8)> =
        Vec::new();
    for info in api.device_list() {
        if info.vendor_id() != SONY_VID {
            continue;
        }
        let kind = match classify_sony_pid(info.product_id()) {
            Some(k) => k,
            None => {
                // Forward-compatible fallback for newer Sony DualSense/DS4 hardware revisions
                let prod = info.product_string().unwrap_or_default().to_lowercase();
                if prod.contains("dualsense") {
                    ControllerKind::DualSense
                } else if prod.contains("dualshock") || prod.contains("wireless controller") {
                    ControllerKind::DualShock4
                } else {
                    continue;
                }
            }
        };
        let path_lower = info.path().to_string_lossy().to_lowercase();
        let is_bt = info.interface_number() == -1
            || path_lower.contains("bth")
            || path_lower.contains("00001124");
        // LOOPBACK PROTECTION: Never open our own ViGEmBus virtual wired DUALSHOCK 4 (054C:05C4)!
        if suppress_virtual_ds4 && !is_bt && info.product_id() == DUALSHOCK4_V1_PID {
            continue;
        }
        let serial_or_path = info
            .serial_number()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_else(|| path_lower.clone());
        let device_key = format!("{:04x}:{}", info.product_id(), serial_or_path);
        if open_keys.contains(&device_key) || probe_backoff.contains_key(&device_key) {
            continue;
        }
        let kind_rank = if kind.is_dualsense() { 0 } else { 1 };
        let priority =
            if info.usage_page() == 0x01 && (info.usage() == 0x05 || info.usage() == 0x04) {
                0
            } else if info.interface_number() == 3 || info.interface_number() == -1 {
                1
            } else {
                2
            };
        candidates.push((info, kind, is_bt, device_key, kind_rank, priority));
    }
    candidates.sort_by_key(|c| (c.4, c.5));

    let mut newly_opened: Vec<ControllerSlot> = Vec::new();
    let mut seen_this_pass: HashSet<String> = HashSet::new();

    for (info, kind, is_bt, device_key, _, _) in candidates {
        if open_keys.len() + newly_opened.len() >= MAX_SONY_SLOTS {
            break;
        }
        if seen_this_pass.contains(&device_key) {
            continue;
        }
        let Ok(dev) = info.open_device(api) else {
            continue;
        };
        // Mark key seen ONLY AFTER `open_device` succeeds so secondary HID collections are tried if #1 fails!
        seen_this_pass.insert(device_key.clone());

        let (verified_alive, bt_full_mode) = if is_bt {
            let feat_ok = probe_sony_bt_feature(&dev, kind);
            if feat_ok {
                let _ = dev.set_blocking_mode(false);
                (true, true)
            } else {
                // Aggressive BT probe: do a quick 14ms blocking read before switching non-blocking —
                // any powered-on DualSense/DS4 streaming 0x01/0x31/0x11 packets verifies immediately!
                let mut quick_buf = [0u8; 128];
                let got_pkt = dev.read_timeout(&mut quick_buf, 14).unwrap_or(0) >= 10;
                let _ = dev.set_blocking_mode(false);
                (got_pkt, false)
            }
        } else {
            let _ = dev.set_blocking_mode(false);
            (true, true)
        };

        let cal = calibrators.entry(device_key.clone()).or_default();
        cal.reset_if_stale(now);
        let carried_pct = cal.recent_percent(now);
        let (init_pct, init_chg, init_state) = if let Some(prev_pct) = carried_pct {
            (
                prev_pct,
                !is_bt,
                if is_bt { "discharging" } else { "charging" }.to_string(),
            )
        } else {
            (0, !is_bt, "unknown".to_string())
        };

        newly_opened.push(ControllerSlot {
            dev,
            kind,
            is_bt,
            device_key,
            verified_alive,
            opened_at: now,
            last_packet_at: now,
            last_probe_at: now,
            bt_full_mode,
            last_bt_wake: now,
            last_output_write: now - Duration::from_secs(2),
            last_user_input: now - Duration::from_secs(2),
            pending_output: verified_alive,
            urgent_haptic: false,
            active_rumble: None,
            prev_buttons: ButtonSnapshot::default(),
            prev_l2_raw: 0,
            prev_r2_raw: 0,
            active_nav_dir: None,
            prev_stick_dir: None,
            next_nav_repeat: now,
            ps_pressed_since: None,
            ps_long_fired: false,
            create_pressed_since: None,
            create_long_fired: false,
            combo_held_since: None,
            combo_long_fired: false,
            combo_tick_stage: 0,
            combo_osd_last_pct: 0,
            takeover_held_since: None,
            takeover_fired: false,
            takeover_tick_stage: 0,
            takeover_osd_last_pct: 0,
            prev_touch: None,
            last_stick_emit: now,
            last_touch_emit: now,
            right_stick_was_active: false,
            dm_want_left: false,
            dm_want_right: false,
            dm_stick_x: 0.0,
            dm_stick_y: 0.0,
            battery_percent: init_pct,
            charging: init_chg,
            battery_state: init_state,
            last_raw_bat_byte: 0xFF,
            remote_source: if !is_bt
                && kind == ControllerKind::DualShock4
                && crate::appletv_stream::is_appletv_session_active()
            {
                Some("appletv".to_string())
            } else {
                None
            },
        });
    }

    newly_opened
}

fn classify_wired_remote_source(
    conn_type: &str,
    existing_has_web: bool,
    web_active: bool,
    appletv_active: bool,
) -> Option<String> {
    if conn_type != "usb" {
        return None;
    }
    if web_active && !existing_has_web {
        return Some("web".to_string());
    }
    if appletv_active {
        return Some("appletv".to_string());
    }
    None
}

struct XInputSlot {
    xinput_index: u32,
    connected_at: Instant,
    connection_type: String, // "usb" | "wireless_adapter" | "bluetooth"
    remote_source: Option<String>, // "appletv" | "web" | None
    battery_percent: Option<u8>,
    charging: bool,
    battery_state: String,
    last_battery_poll: Instant,
    prev_buttons: ButtonSnapshot,
    prev_l2_raw: u8,
    prev_r2_raw: u8,
    active_nav_dir: Option<&'static str>,
    prev_stick_dir: Option<&'static str>,
    next_nav_repeat: Instant,
    ps_pressed_since: Option<Instant>,
    ps_long_fired: bool,
    #[allow(dead_code)]
    create_pressed_since: Option<Instant>,
    #[allow(dead_code)]
    create_long_fired: bool,
    combo_held_since: Option<Instant>,
    combo_long_fired: bool,
    combo_tick_stage: u8,
    combo_osd_last_pct: u8,
    takeover_held_since: Option<Instant>,
    takeover_fired: bool,
    takeover_tick_stage: u8,
    takeover_osd_last_pct: u8,
    last_stick_emit: Instant,
    right_stick_was_active: bool,
    dm_want_left: bool,
    dm_want_right: bool,
    dm_stick_x: f32,
    dm_stick_y: f32,
    active_rumble: Option<((u8, u8), Instant)>,
    rumble_applied: (u8, u8),
    last_translated_packet: Option<u32>,
}

impl XInputSlot {
    fn new(
        xinput_index: u32,
        conn_type: &str,
        remote_source: Option<String>,
        bat_pct: Option<u8>,
        charging: bool,
        bat_state: &str,
    ) -> Self {
        let now = Instant::now();
        Self {
            xinput_index,
            connected_at: now,
            connection_type: conn_type.to_string(),
            remote_source,
            battery_percent: bat_pct,
            charging,
            battery_state: bat_state.to_string(),
            last_battery_poll: now,
            prev_buttons: ButtonSnapshot::default(),
            prev_l2_raw: 0,
            prev_r2_raw: 0,
            active_nav_dir: None,
            prev_stick_dir: None,
            next_nav_repeat: now,
            ps_pressed_since: None,
            ps_long_fired: false,
            create_pressed_since: None,
            create_long_fired: false,
            combo_held_since: None,
            combo_long_fired: false,
            combo_tick_stage: 0,
            combo_osd_last_pct: 0,
            takeover_held_since: None,
            takeover_fired: false,
            takeover_tick_stage: 0,
            takeover_osd_last_pct: 0,
            last_stick_emit: now,
            right_stick_was_active: false,
            dm_want_left: false,
            dm_want_right: false,
            dm_stick_x: 0.0,
            dm_stick_y: 0.0,
            active_rumble: None,
            rumble_applied: (0, 0),
            last_translated_packet: None,
        }
    }

    fn display_name(&self) -> String {
        match self.remote_source.as_deref() {
            Some("appletv") => "Apple TV Controller".to_string(),
            Some("web") => "Web Controller".to_string(),
            _ => {
                if self.connection_type == "usb" {
                    "Xbox Controller (USB)".to_string()
                } else {
                    "Xbox Wireless Controller".to_string()
                }
            }
        }
    }
}

fn publish_controller_status(
    app: &AppHandle,
    status_arc: &Arc<Mutex<ControllerStatus>>,
    slots: &[ControllerSlot],
    xinput_slots: &[Option<XInputSlot>; 4],
    primary_mode: &str,
    active_input_family: &str,
    p1_rgb: (u8, u8, u8),
    p2_rgb: (u8, u8, u8),
) {
    let mut list: Vec<ConnectedControllerInfo> = Vec::new();
    let mut next_slot: u8 = 1;
    for slot in slots.iter().filter(|s| s.verified_alive) {
        let rgb = player_slot_lightbar_rgb(next_slot, p1_rgb, p2_rgb);
        let lb_hex = format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2);
        list.push(ConnectedControllerInfo {
            id: format!("sony-{}", slot.device_key),
            slot: next_slot,
            name: slot.kind.display_name().to_string(),
            controller_type: slot.kind.type_str().to_string(),
            is_dualsense: slot.kind.is_dualsense(),
            connection_type: if slot.is_bt { "bluetooth" } else { "usb" }.to_string(),
            remote_source: slot.remote_source.clone(),
            battery_percent: if slot.battery_state == "unknown" {
                None
            } else {
                Some(slot.battery_percent)
            },
            charging: slot.charging,
            battery_state: slot.battery_state.clone(),
            lightbar_color: lb_hex,
        });
        next_slot = next_slot.saturating_add(1);
    }

    for xs in xinput_slots.iter().flatten() {
        list.push(ConnectedControllerInfo {
            id: format!("xbox-xinput-{}", xs.xinput_index),
            slot: next_slot,
            name: xs.display_name(),
            controller_type: "xbox".to_string(),
            is_dualsense: false,
            connection_type: xs.connection_type.clone(),
            remote_source: xs.remote_source.clone(),
            battery_percent: xs.battery_percent,
            charging: xs.charging,
            battery_state: xs.battery_state.clone(),
            lightbar_color: XBOX_GREEN_HEX.to_string(),
        });
        next_slot = next_slot.saturating_add(1);
    }

    let active_tx_mode = crate::translator::current_active_mode();
    let next_status = if list.is_empty() {
        ControllerStatus {
            translation_active: active_tx_mode != crate::translator::TranslationMode::None,
            translation_mode: active_tx_mode.as_str().to_string(),
            ..ControllerStatus::default()
        }
    } else {
        let primary_idx = match primary_mode {
            "p2" if list.len() >= 2 => 1,
            "p3" if list.len() >= 3 => 2,
            "p4" if list.len() >= 4 => 3,
            _ => 0,
        };
        let p = &list[primary_idx];
        ControllerStatus {
            connected: true,
            name: p.name.clone(),
            controller_type: p.controller_type.clone(),
            // Signals to frontend controllerBus that native Rust controller engine owns connected pads!
            is_dualsense: true,
            connection_type: p.connection_type.clone(),
            remote_source: p.remote_source.clone(),
            battery_percent: p.battery_percent.unwrap_or(0),
            charging: p.charging,
            battery_state: p.battery_state.clone(),
            lightbar_color: p.lightbar_color.clone(),
            input_glyphs: active_input_family.to_string(),
            connected_controllers: list,
            translation_active: active_tx_mode != crate::translator::TranslationMode::None,
            translation_mode: active_tx_mode.as_str().to_string(),
        }
    };

    if let Ok(mut st) = status_arc.lock() {
        *st = next_status.clone();
    }
    let _ = app.emit("dualsense-status", next_status);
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
    let mut dm_acc_x: f32 = 0.0;
    let mut dm_acc_y: f32 = 0.0;
    let mut dm_last_move = Instant::now();
    let self_elevated = crate::system::is_process_elevated();
    let mut dm_last_uipi_warn = Instant::now() - Duration::from_secs(60);
    let mut dm_last_uipi_probe = Instant::now() - Duration::from_secs(60);
    // Default Mouse Mode toggle shortcut: D-Pad Down + Touchpad (View on Xbox) + R2 (RT) held for 3.0s
    let mut mouse_combo: Vec<String> = vec![
        "dpad_down".to_string(),
        "touchpad".to_string(),
        "r2".to_string(),
    ];
    let mut mouse_hold_ms: u64 = 3000;
    let mut lightbar_rgb: (u8, u8, u8) = (0, 112, 209); // P1 default Cobalt Blue
    let mut p2_lightbar_rgb: (u8, u8, u8) = (225, 29, 72); // P2 default Crimson Red (#e11d48)
    let mut primary_controller_mode = "both".to_string(); // "both" | "p1" | "p2" | "p3" | "p4"
    let mut active_input_family: &'static str = "playstation"; // "playstation" | "xbox"
    let mut mic_muted_led = false;
    let mut speaker_volume: u8 = 50;

    let mut api = match HidApi::new() {
        Ok(api) => api,
        Err(_) => return,
    };

    // Up to 4 simultaneous Sony HID controllers (DualSense / DualSense Edge / DUALSHOCK 4)
    let mut slots: Vec<ControllerSlot> = Vec::new();
    // Up to 4 simultaneous Windows XInput Xbox controllers (Wireless Adapter / Bluetooth / USB)
    let mut xinput_slots: [Option<XInputSlot>; 4] = [None, None, None, None];
    let xbox_probe = win32_xinput::XboxTransportProbe::new();
    // Per-game Virtual Controller Translation Bridge (DualSense/DS4 <-> Virtual Xbox 360 / DS4 via ViGEmBus)
    let mut translator = crate::translator::VirtualControllerBridge::new();
    let mut last_virtual_rumble: (u8, u8) = (0, 0);
    let mut last_virtual_rumble_write = Instant::now() - Duration::from_secs(1);
    // Per-controller battery calibration & alert trackers (persist across 25s BT <-> USB hot-plug!)
    let mut calibrators: HashMap<String, BatteryCalibrator> = HashMap::new();
    let mut alert_trackers: HashMap<String, BatteryAlertTracker> = HashMap::new();
    // Cooldown map for paired-but-powered-off BT HID paths so they never burn CPU or show as ghosts!
    let mut probe_backoff: HashMap<String, Instant> = HashMap::new();
    let mut last_discovery = Instant::now() - Duration::from_secs(5);
    let mut last_xinput_scan = Instant::now() - Duration::from_secs(5);
    let mut last_status_heartbeat = Instant::now();
    let mut buf = [0u8; 128];
    let mut drain_buf = [0u8; 128];

    let switch_glyphs = |app: &AppHandle,
                         active_family: &mut &'static str,
                         next: &'static str,
                         dirty: &mut bool| {
        if *active_family != next {
            *active_family = next;
            let _ = app.emit("controller-glyph-family", next);
            *dirty = true;
        }
    };

    loop {
        let mut status_dirty = false;

        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                DualSenseCommand::SetLightbar(r, g, b) => {
                    if lightbar_rgb != (r, g, b) {
                        lightbar_rgb = (r, g, b);
                        if let Some(first) = slots.iter_mut().find(|s| s.verified_alive) {
                            first.pending_output = true;
                        }
                        status_dirty = true;
                    }
                }
                DualSenseCommand::SetP2Lightbar(r, g, b) => {
                    if p2_lightbar_rgb != (r, g, b) {
                        p2_lightbar_rgb = (r, g, b);
                        if let Some(second) = slots.iter_mut().filter(|s| s.verified_alive).nth(1) {
                            second.pending_output = true;
                        }
                        status_dirty = true;
                    }
                }
                DualSenseCommand::SetPrimaryControllerMode(mode) => {
                    let norm = match mode.to_lowercase().as_str() {
                        "p1" => "p1".to_string(),
                        "p2" => "p2".to_string(),
                        "p3" => "p3".to_string(),
                        "p4" => "p4".to_string(),
                        _ => "both".to_string(),
                    };
                    if primary_controller_mode != norm {
                        primary_controller_mode = norm;
                        for s in &mut slots {
                            if s.active_nav_dir.is_some() {
                                s.active_nav_dir = None;
                                let _ = app.emit("dualsense-nav-stop", true);
                            }
                            s.prev_stick_dir = None;
                            s.dm_want_left = false;
                            s.dm_want_right = false;
                            s.dm_stick_x = 0.0;
                            s.dm_stick_y = 0.0;
                        }
                        for xs in xinput_slots.iter_mut().flatten() {
                            if xs.active_nav_dir.is_some() {
                                xs.active_nav_dir = None;
                                let _ = app.emit("dualsense-nav-stop", true);
                            }
                            xs.prev_stick_dir = None;
                            xs.dm_want_left = false;
                            xs.dm_want_right = false;
                            xs.dm_stick_x = 0.0;
                            xs.dm_stick_y = 0.0;
                        }
                        status_dirty = true;
                    }
                }
                DualSenseCommand::TriggerHaptic {
                    left,
                    right,
                    duration_ms,
                } => {
                    let until = Instant::now() + Duration::from_millis(duration_ms.min(600));
                    let sony_v = slots.iter().filter(|s| s.verified_alive).count();
                    let xbox_v = xinput_slots.iter().filter(|s| s.is_some()).count();
                    let total_v = sony_v + xbox_v;
                    let mut v_idx: u8 = 0;
                    for s in &mut slots {
                        if !s.verified_alive {
                            continue;
                        }
                        v_idx += 1;
                        if slot_controls_ui(v_idx, &primary_controller_mode, total_v) {
                            s.active_rumble = Some(((left, right), until));
                            s.pending_output = true;
                            s.urgent_haptic = true;
                        }
                    }
                    for xs in xinput_slots.iter_mut().flatten() {
                        v_idx += 1;
                        if slot_controls_ui(v_idx, &primary_controller_mode, total_v) {
                            xs.active_rumble = Some(((left, right), until));
                        }
                    }
                }
                DualSenseCommand::SetAdaptiveTriggers(_v) => {
                    // Adaptive triggers are left completely free/native for games!
                }
                DualSenseCommand::SetMicMutedLed(muted) => {
                    mic_muted_led = muted;
                    for s in &mut slots {
                        if s.verified_alive && s.kind.is_dualsense() {
                            s.pending_output = true;
                            s.urgent_haptic = true;
                        }
                    }
                }
                DualSenseCommand::SetSpeakerVolume(v) => {
                    let clamped = v.min(100);
                    speaker_volume = clamped;
                    for s in &mut slots {
                        if s.verified_alive {
                            s.pending_output = true;
                            s.urgent_haptic = true;
                        }
                    }
                    std::thread::spawn(move || {
                        let _ = crate::connectivity::set_controller_speaker_volume_os(clamped);
                    });
                }
                DualSenseCommand::SetEnabled(v) => {
                    enabled = v;
                    if !enabled {
                        translator.stop();
                        last_virtual_rumble = (0, 0);
                        let had_any = !slots.is_empty() || xinput_slots.iter().any(|s| s.is_some());
                        slots.clear();
                        for xs in xinput_slots.iter_mut() {
                            if let Some(slot) = xs.take() {
                                win32_xinput::set_vibration(slot.xinput_index, 0, 0);
                            }
                        }
                        xbox_probe.set_active(false);
                        if dm_left_down {
                            win32_desktop_mouse::set_left_button(false);
                            dm_left_down = false;
                        }
                        if dm_right_down {
                            win32_desktop_mouse::set_right_button(false);
                            dm_right_down = false;
                        }
                        if had_any {
                            status_dirty = true;
                        }
                    }
                }
                DualSenseCommand::SetInGameLowPower(v) => {
                    if in_game_low_power != v {
                        in_game_low_power = v;
                        if v {
                            for s in &mut slots {
                                s.active_nav_dir = None;
                                s.prev_stick_dir = None;
                                if s.right_stick_was_active {
                                    s.right_stick_was_active = false;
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
                            for xs in xinput_slots.iter_mut().flatten() {
                                xs.active_nav_dir = None;
                                xs.prev_stick_dir = None;
                                if xs.right_stick_was_active {
                                    xs.right_stick_was_active = false;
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
                }
                DualSenseCommand::SetGameLocked(v) => {
                    if game_locked != v {
                        game_locked = v;
                        if !v && translator.is_active() {
                            // User opened PrimeStation's In-Game Overlay: center the virtual controller
                            // immediately so overlay navigation never bleeds into the paused game!
                            translator.send_neutral();
                            if last_virtual_rumble != (0, 0) {
                                last_virtual_rumble = (0, 0);
                                for s in &mut slots {
                                    if s.verified_alive {
                                        s.pending_output = true;
                                        s.urgent_haptic = true;
                                    }
                                }
                            }
                        }
                        if v {
                            for s in &mut slots {
                                s.active_nav_dir = None;
                                s.prev_stick_dir = None;
                                if s.right_stick_was_active {
                                    s.right_stick_was_active = false;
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
                            for xs in xinput_slots.iter_mut().flatten() {
                                xs.active_nav_dir = None;
                                xs.prev_stick_dir = None;
                                if xs.right_stick_was_active {
                                    xs.right_stick_was_active = false;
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
                }
                DualSenseCommand::SetDesktopMouseMode(v) => {
                    let changed = if !v {
                        installer_mouse_mode || forced_mouse_mode
                    } else {
                        !installer_mouse_mode
                    };
                    if changed {
                        installer_mouse_mode = v;
                        if !v {
                            forced_mouse_mode = false;
                        }
                        let active = installer_mouse_mode || forced_mouse_mode;
                        DESKTOP_MOUSE_ACTIVE.store(active, Ordering::SeqCst);
                        for s in &mut slots {
                            if s.verified_alive {
                                s.pending_output = true;
                            }
                        }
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
                            for s in &mut slots {
                                s.active_nav_dir = None;
                                s.prev_stick_dir = None;
                            }
                            for xs in xinput_slots.iter_mut().flatten() {
                                xs.active_nav_dir = None;
                                xs.prev_stick_dir = None;
                            }
                            dm_acc_x = 0.0;
                            dm_acc_y = 0.0;
                            dm_last_move = Instant::now();
                            win32_desktop_mouse::unpark_cursor_if_parked();
                            crate::set_main_cursor_visible(&app, true);
                            crate::overlay_hud::set_cursor_overlay(true);
                            crate::launcher::set_primestation_topmost(&app, false, false);
                        } else {
                            crate::overlay_hud::set_cursor_overlay(false);
                            crate::set_main_cursor_visible(&app, false);
                            win32_desktop_mouse::park_cursor_corner();
                            for s in &mut slots {
                                s.dm_want_left = false;
                                s.dm_want_right = false;
                                s.dm_stick_x = 0.0;
                                s.dm_stick_y = 0.0;
                            }
                            for xs in xinput_slots.iter_mut().flatten() {
                                xs.dm_want_left = false;
                                xs.dm_want_right = false;
                                xs.dm_stick_x = 0.0;
                                xs.dm_stick_y = 0.0;
                            }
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
                        }
                    }
                }
                DualSenseCommand::SetForcedMouseMode(v) => {
                    if forced_mouse_mode != v {
                        forced_mouse_mode = v;
                        if !v {
                            installer_mouse_mode = false;
                        }
                        let active = installer_mouse_mode || forced_mouse_mode;
                        DESKTOP_MOUSE_ACTIVE.store(active, Ordering::SeqCst);
                        for s in &mut slots {
                            if s.verified_alive {
                                s.pending_output = true;
                                s.urgent_haptic = true;
                            }
                        }
                        let _ = app.emit(
                            "desktop-mouse-mode-changed",
                            DesktopMouseModePayload {
                                active,
                                forced: forced_mouse_mode,
                            },
                        );
                        if active {
                            for s in &mut slots {
                                s.active_nav_dir = None;
                                s.prev_stick_dir = None;
                            }
                            for xs in xinput_slots.iter_mut().flatten() {
                                xs.active_nav_dir = None;
                                xs.prev_stick_dir = None;
                            }
                            dm_acc_x = 0.0;
                            dm_acc_y = 0.0;
                            dm_last_move = Instant::now();
                            win32_desktop_mouse::unpark_cursor_if_parked();
                            crate::set_main_cursor_visible(&app, true);
                            crate::overlay_hud::set_cursor_overlay(true);
                            crate::launcher::set_primestation_topmost(&app, false, false);
                        } else {
                            crate::overlay_hud::set_cursor_overlay(false);
                            crate::set_main_cursor_visible(&app, false);
                            win32_desktop_mouse::park_cursor_corner();
                            for s in &mut slots {
                                s.dm_want_left = false;
                                s.dm_want_right = false;
                                s.dm_stick_x = 0.0;
                                s.dm_stick_y = 0.0;
                            }
                            for xs in xinput_slots.iter_mut().flatten() {
                                xs.dm_want_left = false;
                                xs.dm_want_right = false;
                                xs.dm_stick_x = 0.0;
                                xs.dm_stick_y = 0.0;
                            }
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
                        }
                    }
                }
                DualSenseCommand::SetMouseModeShortcut { combo, hold_ms } => {
                    mouse_combo = combo;
                    mouse_hold_ms = hold_ms.clamp(500, 10_000);
                    for s in &mut slots {
                        s.combo_held_since = None;
                        s.combo_long_fired = false;
                        s.combo_tick_stage = 0;
                        s.combo_osd_last_pct = 0;
                    }
                    for xs in xinput_slots.iter_mut().flatten() {
                        xs.combo_held_since = None;
                        xs.combo_long_fired = false;
                        xs.combo_tick_stage = 0;
                        xs.combo_osd_last_pct = 0;
                    }
                }
                DualSenseCommand::SetGameTranslation {
                    mode,
                    rumble_passthrough,
                    game_title,
                } => {
                    let target_mode = crate::translator::TranslationMode::from_str(&mode);
                    let existing_xinput_mask = [
                        xinput_slots[0].is_some(),
                        xinput_slots[1].is_some(),
                        xinput_slots[2].is_some(),
                        xinput_slots[3].is_some(),
                    ];
                    last_virtual_rumble = (0, 0);
                    for xs in xinput_slots.iter_mut().flatten() {
                        xs.last_translated_packet = None;
                    }
                    match translator.start(target_mode, rumble_passthrough, existing_xinput_mask) {
                        Ok(()) => {
                            if target_mode != crate::translator::TranslationMode::None {
                                if let Some(virt_xi) = translator.ignored_xinput_index() {
                                    if (virt_xi as usize) < 4 && xinput_slots[virt_xi as usize].is_some() {
                                        xinput_slots[virt_xi as usize] = None;
                                        status_dirty = true;
                                    }
                                }
                                let _ = app.emit(
                                    "controller-translation-changed",
                                    ControllerTranslationEvent {
                                        mode: target_mode.as_str().to_string(),
                                        game_title,
                                    },
                                );
                            } else {
                                for s in &mut slots {
                                    if s.verified_alive {
                                        s.pending_output = true;
                                    }
                                }
                                let _ = app.emit(
                                    "controller-translation-changed",
                                    ControllerTranslationEvent {
                                        mode: "none".to_string(),
                                        game_title: String::new(),
                                    },
                                );
                            }
                        }
                        Err(err) => {
                            crate::logger::warn(
                                "translator",
                                &format!("Failed to start virtual controller translation: {}", err),
                            );
                            if !crate::translator::is_vigembus_installed() {
                                let _ = app.emit("vigembus-missing", game_title);
                            } else {
                                let _ = app.emit("controller-translation-error", err);
                            }
                        }
                    }
                }
            }
        }

        if !enabled {
            if status_dirty {
                publish_controller_status(
                    &app,
                    &status_arc,
                    &slots,
                    &xinput_slots,
                    &primary_controller_mode,
                    active_input_family,
                    lightbar_rgb,
                    p2_lightbar_rgb,
                );
            }
            thread::sleep(Duration::from_millis(350));
            continue;
        }

        // Aggressive multi-controller Sony HID hot-plug discovery (350ms when empty!)
        let any_connected_now = !slots.is_empty() || xinput_slots.iter().any(|s| s.is_some());
        let discovery_interval = if !any_connected_now {
            Duration::from_millis(350)
        } else if in_game_low_power || game_locked {
            Duration::from_millis(4000)
        } else {
            Duration::from_millis(900)
        };
        if slots.len() < MAX_SONY_SLOTS && last_discovery.elapsed() >= discovery_interval {
            last_discovery = Instant::now();
            let open_keys: HashSet<String> = slots.iter().map(|s| s.device_key.clone()).collect();
            let newly_opened = discover_new_sony_controllers(
                &mut api,
                &open_keys,
                &mut probe_backoff,
                &mut calibrators,
                translator.suppresses_virtual_ds4(),
            );
            for slot in newly_opened {
                if slot.verified_alive {
                    crate::logger::info(
                        "dualsense",
                        &format!(
                            "Sony controller connected: {} ({}) [key={}]",
                            slot.kind.display_name(),
                            if slot.is_bt { "bluetooth" } else { "usb" },
                            slot.device_key
                        ),
                    );
                    status_dirty = true;
                    let vol_to_apply = speaker_volume;
                    std::thread::spawn(move || {
                        let _ = crate::connectivity::set_controller_speaker_volume_os(vol_to_apply);
                    });
                }
                slots.push(slot);
            }
        }

        // Windows Native XInput Xbox Controller Discovery (Microsoft Wireless Adapter / Bluetooth / USB)
        // Scan unconnected XInput slots every ~700ms (connected slots are polled EVERY 2ms below!).
        // LOOPBACK GUARD: Always skip the XInput user index owned by our own virtual Xbox 360 controller!
        let ignored_xinput_idx = translator.ignored_xinput_index();
        let scan_unconnected_xinput = last_xinput_scan.elapsed() >= Duration::from_millis(700);
        if scan_unconnected_xinput {
            last_xinput_scan = Instant::now();
            let x_transport = xbox_probe.snapshot();
            for xi in 0..4usize {
                if ignored_xinput_idx == Some(xi as u32) {
                    continue;
                }
                if xinput_slots[xi].is_none() {
                    if win32_xinput::get_state(xi as u32).is_some() {
                        let (conn_type, bat_pct, chg, bat_state) =
                            if let Some(bi) = win32_xinput::get_battery(xi as u32) {
                                decode_xinput_battery(
                                    bi.battery_type,
                                    bi.battery_level,
                                    x_transport.bt_exact_battery,
                                    x_transport.adapter_present,
                                    x_transport.bt_xbox_present,
                                )
                            } else {
                                ("wireless_adapter", None, false, "unknown")
                            };
                        let has_web_slot = xinput_slots
                            .iter()
                            .flatten()
                            .any(|x| x.remote_source.as_deref() == Some("web"));
                        let remote_src = classify_wired_remote_source(
                            conn_type,
                            has_web_slot,
                            crate::live_stream::is_web_remote_gamepad_plugged(),
                            crate::appletv_stream::is_appletv_session_active(),
                        );
                        let slot = XInputSlot::new(
                            xi as u32,
                            conn_type,
                            remote_src.clone(),
                            bat_pct,
                            chg,
                            bat_state,
                        );
                        crate::logger::info(
                            "xbox",
                            &format!(
                                "Xbox controller connected on XInput #{} ({}, remote={:?}, battery={:?}%)",
                                xi, conn_type, remote_src, bat_pct
                            ),
                        );
                        xinput_slots[xi] = Some(slot);
                        status_dirty = true;
                    }
                }
            }
        }

        let sony_verified_count = slots.iter().filter(|s| s.verified_alive).count();
        let xbox_connected_count = xinput_slots.iter().filter(|s| s.is_some()).count();
        let any_wireless_xbox = xinput_slots
            .iter()
            .flatten()
            .any(|xs| xs.connection_type != "usb");
        xbox_probe.set_active(any_wireless_xbox);

        // Auto-align glyph family if ONLY one controller family is connected
        if sony_verified_count == 0 && xbox_connected_count > 0 {
            switch_glyphs(&app, &mut active_input_family, "xbox", &mut status_dirty);
        } else if sony_verified_count > 0 && xbox_connected_count == 0 {
            switch_glyphs(
                &app,
                &mut active_input_family,
                "playstation",
                &mut status_dirty,
            );
        }

        if slots.is_empty() && xbox_connected_count == 0 {
            if dm_left_down {
                win32_desktop_mouse::set_left_button(false);
                dm_left_down = false;
            }
            if dm_right_down {
                win32_desktop_mouse::set_right_button(false);
                dm_right_down = false;
            }
            if status_dirty {
                publish_controller_status(
                    &app,
                    &status_arc,
                    &slots,
                    &xinput_slots,
                    &primary_controller_mode,
                    active_input_family,
                    lightbar_rgb,
                    p2_lightbar_rgb,
                );
            }
            thread::sleep(Duration::from_millis(160));
            continue;
        }

        let total_verified = sony_verified_count + xbox_connected_count;
        let mut dead_indices: Vec<usize> = Vec::new();
        let mut verified_counter: u8 = 0;
        let mut pending_takeover: Option<(u8, String, &'static str)> = None;

        // Designate exactly ONE physical Sony slot for PS->Xbox translation (prefers the active UI-controlling Sony slot)
        let ps_translation_source_idx: Option<usize> =
            if translator.mode() == crate::translator::TranslationMode::PlayStationToXbox {
                let mut ui_preferred = None;
                let mut first_verified = None;
                let mut v_c: u8 = 0;
                for (i, s) in slots.iter().enumerate() {
                    if !s.verified_alive {
                        continue;
                    }
                    v_c += 1;
                    if first_verified.is_none() {
                        first_verified = Some(i);
                    }
                    if ui_preferred.is_none()
                        && slot_controls_ui(v_c, &primary_controller_mode, total_verified)
                    {
                        ui_preferred = Some(i);
                    }
                }
                ui_preferred.or(first_verified)
            } else {
                None
            };

        // Designate exactly ONE physical Xbox slot for Xbox->DS4 translation (prefers active UI-controlling Xbox slot)
        let xbox_translation_source_xi: Option<usize> =
            if translator.mode() == crate::translator::TranslationMode::XboxToPlayStation {
                let mut ui_preferred = None;
                let mut first_connected = None;
                let mut v_c: u8 = sony_verified_count as u8;
                for (xi, opt) in xinput_slots.iter().enumerate() {
                    if opt.is_none() || ignored_xinput_idx == Some(xi as u32) {
                        continue;
                    }
                    v_c += 1;
                    if first_connected.is_none() {
                        first_connected = Some(xi);
                    }
                    if ui_preferred.is_none()
                        && slot_controls_ui(v_c, &primary_controller_mode, total_verified)
                    {
                        ui_preferred = Some(xi);
                    }
                }
                ui_preferred.or(first_connected)
            } else {
                None
            };

        // =====================================================================
        // PART A: SONY HID CONTROLLERS (DualSense / DualSense Edge / DUALSHOCK 4)
        // =====================================================================
        for idx in 0..slots.len() {
            let slot_num = if slots[idx].verified_alive {
                verified_counter += 1;
                verified_counter
            } else {
                0
            };
            let controls_ui = slot_num > 0
                && slot_controls_ui(slot_num, &primary_controller_mode, total_verified);

            // 1. Expire per-slot rumble pulse
            if let Some((_, until)) = slots[idx].active_rumble {
                if Instant::now() >= until {
                    slots[idx].active_rumble = None;
                    slots[idx].pending_output = true;
                    slots[idx].urgent_haptic = true;
                }
            }

            // 1b. UNIVERSAL 3-SECOND TAKEOVER KEYSTROKE (D-Pad Up + L2 + R2)
            // Runs on EVERY verified Sony controller — EVEN when it does NOT currently control the UI!
            if slot_num > 0 {
                let takeover_held = is_takeover_combo_held(
                    slots[idx].prev_buttons,
                    slots[idx].prev_l2_raw,
                    slots[idx].prev_r2_raw,
                );
                if takeover_held {
                    let started = *slots[idx]
                        .takeover_held_since
                        .get_or_insert_with(Instant::now);
                    let held_ms = started.elapsed().as_millis() as u64;
                    if !slots[idx].takeover_fired && held_ms >= 300 && held_ms < TAKEOVER_HOLD_MS {
                        let pct = ((held_ms * 100) / TAKEOVER_HOLD_MS).clamp(10, 99) as u8;
                        if pct.saturating_sub(slots[idx].takeover_osd_last_pct) >= 8
                            || slots[idx].takeover_osd_last_pct == 0
                        {
                            slots[idx].takeover_osd_last_pct = pct;
                            let is_hu = is_app_hungarian(&app);
                            emit_hold_progress(
                                &app,
                                true,
                                "takeover",
                                if is_hu {
                                    format!("Irányítás átvétele (P{})...", slot_num)
                                } else {
                                    format!("Taking UI Control (P{})...", slot_num)
                                },
                                format!(
                                    "{} • {}",
                                    slots[idx].kind.display_name(),
                                    if is_hu {
                                        "D-Pad Fel + L2 + R2 (3 mp)"
                                    } else {
                                        "D-Pad Up + L2 + R2 (3s)"
                                    }
                                ),
                                pct,
                            );
                        }
                    }
                    if !slots[idx].takeover_fired
                        && slots[idx].takeover_tick_stage == 0
                        && held_ms >= 1000
                    {
                        slots[idx].takeover_tick_stage = 1;
                        slots[idx].active_rumble =
                            Some(((50, 50), Instant::now() + Duration::from_millis(35)));
                        slots[idx].pending_output = true;
                        slots[idx].urgent_haptic = true;
                    } else if !slots[idx].takeover_fired
                        && slots[idx].takeover_tick_stage == 1
                        && held_ms >= 2000
                    {
                        slots[idx].takeover_tick_stage = 2;
                        slots[idx].active_rumble =
                            Some(((95, 95), Instant::now() + Duration::from_millis(45)));
                        slots[idx].pending_output = true;
                        slots[idx].urgent_haptic = true;
                    }
                    if !slots[idx].takeover_fired && held_ms >= TAKEOVER_HOLD_MS {
                        slots[idx].takeover_fired = true;
                        slots[idx].takeover_tick_stage = 3;
                        slots[idx].takeover_osd_last_pct = 0;
                        clear_hold_progress(&app);
                        slots[idx].active_rumble =
                            Some(((180, 180), Instant::now() + Duration::from_millis(220)));
                        slots[idx].pending_output = true;
                        slots[idx].urgent_haptic = true;
                        pending_takeover = Some((
                            slot_num,
                            slots[idx].kind.display_name().to_string(),
                            "playstation",
                        ));
                    }
                } else {
                    if slots[idx].takeover_osd_last_pct > 0 && !slots[idx].takeover_fired {
                        clear_hold_progress(&app);
                    }
                    slots[idx].takeover_held_since = None;
                    slots[idx].takeover_fired = false;
                    slots[idx].takeover_tick_stage = 0;
                    slots[idx].takeover_osd_last_pct = 0;
                }
            }

            // 2. Long-press PS button & customizable Mouse Mode hold combo (for UI-controlling verified slots)
            if controls_ui {
                if slots[idx].prev_buttons.ps {
                    let started = *slots[idx].ps_pressed_since.get_or_insert_with(Instant::now);
                    if !slots[idx].ps_long_fired && started.elapsed() >= Duration::from_millis(500)
                    {
                        slots[idx].ps_long_fired = true;
                        switch_glyphs(
                            &app,
                            &mut active_input_family,
                            "playstation",
                            &mut status_dirty,
                        );
                        let was_mouse_active = installer_mouse_mode || forced_mouse_mode;
                        in_game_low_power = false;
                        game_locked = false;
                        if translator.is_active() {
                            translator.send_neutral();
                            last_virtual_rumble = (0, 0);
                        }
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
                            let _ = app.emit(
                                "desktop-mouse-mode-changed",
                                DesktopMouseModePayload {
                                    active: false,
                                    forced: false,
                                },
                            );
                        }
                        slots[idx].active_rumble =
                            Some(((95, 95), Instant::now() + Duration::from_millis(95)));
                        slots[idx].pending_output = true;
                        slots[idx].urgent_haptic = true;
                        if let Some(st) = app.try_state::<crate::AppState>() {
                            // Summon In-Game Overlay BOTH when PrimeStation is tracking a game AND whenever
                            // any external fullscreen game (e.g. GOG Galaxy -> Cyberpunk 2077) is in foreground!
                            if st.launcher.get_running().is_some()
                                || !crate::launcher::is_primestation_foreground()
                            {
                                crate::summon_in_game_overlay(&app);
                            } else {
                                crate::restore_main_window_from_taskbar(&app);
                                let _ = app.emit("ps-long-overlay", true);
                            }
                        } else {
                            crate::restore_main_window_from_taskbar(&app);
                            let _ = app.emit("ps-long-overlay", true);
                        }
                    }
                } else if slots[idx].ps_pressed_since.is_some() {
                    if !slots[idx].ps_long_fired {
                        if game_locked {
                            // Short-pressing PS right after a Trophy unlock jumps straight into the Trophy List modal!
                            if let Some(trophy_gid) = crate::toast_osd::recent_trophy_game_id(15) {
                                crate::toast_osd::clear_recent_trophy_unlock();
                                switch_glyphs(
                                    &app,
                                    &mut active_input_family,
                                    "playstation",
                                    &mut status_dirty,
                                );
                                in_game_low_power = false;
                                game_locked = false;
                                if translator.is_active() {
                                    translator.send_neutral();
                                    last_virtual_rumble = (0, 0);
                                }
                                slots[idx].active_rumble =
                                    Some(((70, 70), Instant::now() + Duration::from_millis(65)));
                                slots[idx].pending_output = true;
                                slots[idx].urgent_haptic = true;
                                crate::summon_in_game_trophy_modal(&app, &trophy_gid);
                            }
                        } else {
                            let minimized = app
                                .get_webview_window("main")
                                .and_then(|w| w.is_minimized().ok())
                                .unwrap_or(false);
                            if !minimized {
                                switch_glyphs(
                                    &app,
                                    &mut active_input_family,
                                    "playstation",
                                    &mut status_dirty,
                                );
                                emit_action(&app, "ps");
                            }
                        }
                    }
                    slots[idx].ps_pressed_since = None;
                    slots[idx].ps_long_fired = false;
                }

                // Share / Create Button In-Game Capture:
                // - Short press (< 800ms) while in-game -> 4K Screenshot
                // - Long press (>= 800ms) while in-game -> Save Instant Replay (last 30–60s)
                if game_locked {
                    if slots[idx].prev_buttons.create && !slots[idx].prev_buttons.options {
                        let started = *slots[idx].create_pressed_since.get_or_insert_with(Instant::now);
                        if !slots[idx].create_long_fired
                            && started.elapsed() >= Duration::from_millis(800)
                        {
                            slots[idx].create_long_fired = true;
                            slots[idx].active_rumble =
                                Some(((110, 70), Instant::now() + Duration::from_millis(120)));
                            slots[idx].pending_output = true;
                            slots[idx].urgent_haptic = true;
                            crate::trigger_in_game_replay(&app);
                        }
                    } else if slots[idx].create_pressed_since.is_some() {
                        if !slots[idx].create_long_fired {
                            slots[idx].active_rumble =
                                Some(((60, 60), Instant::now() + Duration::from_millis(55)));
                            slots[idx].pending_output = true;
                            slots[idx].urgent_haptic = true;
                            crate::trigger_in_game_screenshot(&app);
                        }
                        slots[idx].create_pressed_since = None;
                        slots[idx].create_long_fired = false;
                    }
                } else {
                    slots[idx].create_pressed_since = None;
                    slots[idx].create_long_fired = false;
                }

                // Customizable Hold Combo -> Global Forced Controller-Mouse Toggle
                let combo_currently_held = is_mouse_combo_held(
                    &mouse_combo,
                    slots[idx].prev_buttons,
                    slots[idx].prev_l2_raw,
                    slots[idx].prev_r2_raw,
                    false,
                );
                if combo_currently_held {
                    let started = *slots[idx]
                        .combo_held_since
                        .get_or_insert_with(Instant::now);
                    let held_ms = started.elapsed().as_millis() as u64;
                    let progress_delay_ms = (mouse_hold_ms / 6).clamp(180, 350);
                    let hold_secs = mouse_hold_ms as f32 / 1000.0;
                    if !slots[idx].combo_long_fired
                        && held_ms >= progress_delay_ms
                        && held_ms < mouse_hold_ms
                    {
                        let pct = ((held_ms * 100) / mouse_hold_ms.max(1)).clamp(10, 99) as u8;
                        if pct.saturating_sub(slots[idx].combo_osd_last_pct) >= 8
                            || slots[idx].combo_osd_last_pct == 0
                        {
                            slots[idx].combo_osd_last_pct = pct;
                            let is_hu = is_app_hungarian(&app);
                            let label = format_combo_label(&mouse_combo, false, is_hu);
                            let secs_str = if (hold_secs.fract()).abs() < 0.05 {
                                format!("{}", hold_secs.round() as u32)
                            } else {
                                format!("{:.1}", hold_secs)
                            };
                            let entering = !forced_mouse_mode;
                            emit_hold_progress(
                                &app,
                                true,
                                "mouse_mode",
                                match (entering, is_hu) {
                                    (true, true) => "Egér mód aktiválása...".to_string(),
                                    (true, false) => "Activating Mouse Mode...".to_string(),
                                    (false, true) => "Vissza kontroller módba...".to_string(),
                                    (false, false) => "Returning to Controller Mode...".to_string(),
                                },
                                if is_hu {
                                    format!("Tartsd lenyomva: {} ({} mp)", label, secs_str)
                                } else {
                                    format!("Keep holding: {} ({}s)", label, secs_str)
                                },
                                pct,
                            );
                        }
                    }
                    let tick1_ms = mouse_hold_ms / 3;
                    let tick2_ms = (mouse_hold_ms * 2) / 3;
                    if !slots[idx].combo_long_fired
                        && mouse_hold_ms >= 1200
                        && slots[idx].combo_tick_stage == 0
                        && held_ms >= tick1_ms
                    {
                        slots[idx].combo_tick_stage = 1;
                        slots[idx].active_rumble =
                            Some(((45, 45), Instant::now() + Duration::from_millis(35)));
                        slots[idx].pending_output = true;
                        slots[idx].urgent_haptic = true;
                    } else if !slots[idx].combo_long_fired
                        && mouse_hold_ms >= 1800
                        && slots[idx].combo_tick_stage == 1
                        && held_ms >= tick2_ms
                    {
                        slots[idx].combo_tick_stage = 2;
                        slots[idx].active_rumble =
                            Some(((80, 80), Instant::now() + Duration::from_millis(45)));
                        slots[idx].pending_output = true;
                        slots[idx].urgent_haptic = true;
                    }
                    if !slots[idx].combo_long_fired && held_ms >= mouse_hold_ms {
                        slots[idx].combo_long_fired = true;
                        slots[idx].combo_tick_stage = 3;
                        slots[idx].combo_osd_last_pct = 0;
                        clear_hold_progress(&app);
                        switch_glyphs(
                            &app,
                            &mut active_input_family,
                            "playstation",
                            &mut status_dirty,
                        );
                        forced_mouse_mode = !forced_mouse_mode;
                        if !forced_mouse_mode {
                            installer_mouse_mode = false;
                        }
                        let active = forced_mouse_mode || installer_mouse_mode;
                        DESKTOP_MOUSE_ACTIVE.store(active, Ordering::SeqCst);
                        crate::logger::info(
                            "dualsense",
                            &format!(
                                "P{} mouse-mode combo ({:?} for {}ms) toggled FORCED Controller-Mouse Mode -> {}",
                                slot_num, mouse_combo, mouse_hold_ms, forced_mouse_mode
                            ),
                        );
                        if active {
                            dm_acc_x = 0.0;
                            dm_acc_y = 0.0;
                            dm_last_move = Instant::now();
                            slots[idx].active_rumble =
                                Some(((165, 165), Instant::now() + Duration::from_millis(200)));
                            win32_desktop_mouse::unpark_cursor_if_parked();
                            crate::set_main_cursor_visible(&app, true);
                            crate::overlay_hud::set_cursor_overlay(true);
                            crate::launcher::set_primestation_topmost(&app, false, false);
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
                            slots[idx].active_rumble =
                                Some(((75, 75), Instant::now() + Duration::from_millis(90)));
                            let game_active = app
                                .try_state::<crate::AppState>()
                                .map(|st| st.launcher.get_running().is_some())
                                .unwrap_or(false);
                            if !game_locked && !game_active {
                                crate::restore_main_window_from_taskbar(&app);
                            }
                        }
                        slots[idx].pending_output = true;
                        slots[idx].urgent_haptic = true;
                        let _ = app.emit(
                            "desktop-mouse-mode-changed",
                            DesktopMouseModePayload {
                                active,
                                forced: forced_mouse_mode,
                            },
                        );
                    }
                } else {
                    if slots[idx].combo_osd_last_pct > 0 && !slots[idx].combo_long_fired {
                        clear_hold_progress(&app);
                    }
                    slots[idx].combo_held_since = None;
                    slots[idx].combo_long_fired = false;
                    slots[idx].combo_tick_stage = 0;
                    slots[idx].combo_osd_last_pct = 0;
                }
            }

            let desktop_mouse_mode = forced_mouse_mode || installer_mouse_mode;

            // 3. Zero-stall per-player LED, haptic & hardware speaker volume write
            if slots[idx].verified_alive && slots[idx].pending_output && slots[idx].bt_full_mode {
                let output_ready = if slots[idx].urgent_haptic {
                    slots[idx].last_output_write.elapsed() >= Duration::from_millis(80)
                } else if slots[idx].is_bt {
                    slots[idx].last_user_input.elapsed() >= Duration::from_millis(900)
                        && slots[idx].last_output_write.elapsed() >= Duration::from_millis(700)
                } else {
                    slots[idx].last_output_write.elapsed() >= Duration::from_millis(120)
                };
                if output_ready {
                    let rumble = slots[idx].active_rumble.map(|(m, _)| m).unwrap_or((0, 0));
                    let slot_rgb = player_slot_lightbar_rgb(slot_num, lightbar_rgb, p2_lightbar_rgb);
                    let effective_rgb = if forced_mouse_mode && controls_ui {
                        (0, 229, 255)
                    } else {
                        slot_rgb
                    };
                    send_output(
                        &slots[idx].dev,
                        slots[idx].kind,
                        slots[idx].is_bt,
                        effective_rgb,
                        rumble,
                        !game_locked,
                        mic_muted_led,
                        speaker_volume,
                        slot_num,
                    );
                    slots[idx].pending_output = false;
                    slots[idx].urgent_haptic = false;
                    slots[idx].last_output_write = Instant::now();
                }
            } else if slots[idx].verified_alive
                && game_locked
                && speaker_volume < 100
                && slots[idx].last_output_write.elapsed() >= Duration::from_millis(2400)
            {
                // IN-GAME HARDWARE SPEAKER VOLUME ENFORCER:
                // Games like GTA V / FiveM / PlayStation PC ports aggressively reset the controller
                // speaker back to 100% (0x64) mid-game. Sending a speaker-only HID report every 2.4s
                // keeps your DualSense/DS4 quieted or muted WITHOUT touching gameplay rumble/triggers!
                send_speaker_volume_only(
                    &slots[idx].dev,
                    slots[idx].kind,
                    slots[idx].is_bt,
                    speaker_volume,
                );
                slots[idx].last_output_write = Instant::now();
            }

            // 4. Realtime non-blocking HID packet drain (<2ms overlapped I/O, zero queued drift!)
            let mut latest_n = 0usize;
            let mut read_err = false;
            let mut drained = 0usize;
            let drain_start = Instant::now();
            while drained < 2048 {
                match slots[idx].dev.read(&mut drain_buf) {
                    Ok(m) if m >= 10 => {
                        buf[..m].copy_from_slice(&drain_buf[..m]);
                        latest_n = m;
                        drained += 1;
                        if drained >= 32 && drain_start.elapsed() >= Duration::from_millis(4) {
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
                dead_indices.push(idx);
                continue;
            }

            let suppressed = in_game_low_power || game_locked || desktop_mouse_mode;

            if latest_n >= 10 {
                slots[idx].last_packet_at = Instant::now();

                if !slots[idx].verified_alive {
                    slots[idx].verified_alive = true;
                    slots[idx].pending_output = true;
                    status_dirty = true;
                    crate::logger::info(
                        "dualsense",
                        &format!(
                            "Sony BT controller verified live by input packet: {} [key={}]",
                            slots[idx].kind.display_name(),
                            slots[idx].device_key
                        ),
                    );
                }

                if let Some(parsed) =
                    parse_hid_report(slots[idx].kind, slots[idx].is_bt, &buf, latest_n)
                {
                    if parsed.detected_bt && !slots[idx].is_bt {
                        slots[idx].is_bt = true;
                        status_dirty = true;
                    }
                    if parsed.full_bt_report && !slots[idx].bt_full_mode {
                        slots[idx].bt_full_mode = true;
                        slots[idx].pending_output = true;
                    } else if slots[idx].is_bt
                        && !slots[idx].bt_full_mode
                        && slots[idx].last_user_input.elapsed() >= Duration::from_millis(350)
                        && slots[idx].last_bt_wake.elapsed() >= Duration::from_millis(1200)
                    {
                        slots[idx].last_bt_wake = Instant::now();
                        if probe_sony_bt_feature(&slots[idx].dev, slots[idx].kind) {
                            slots[idx].bt_full_mode = true;
                            slots[idx].pending_output = true;
                        }
                    }

                    // Battery telemetry runs for EVERY verified Sony controller (DualSense AND DUALSHOCK 4!)
                    if let Some((raw_pct, raw_charging, raw_full, level_raw, raw_byte)) =
                        parsed.battery
                    {
                        if raw_byte != slots[idx].last_raw_bat_byte {
                            slots[idx].last_raw_bat_byte = raw_byte;
                            crate::logger::info(
                                "dualsense",
                                &format!(
                                    "[{}] HID battery byte=0x{:02x} (level={}, raw_pct={}%, charging={}, full={})",
                                    slots[idx].kind.display_name(),
                                    raw_byte,
                                    level_raw,
                                    raw_pct,
                                    raw_charging,
                                    raw_full
                                ),
                            );
                        }

                        let cal_entry = calibrators
                            .entry(slots[idx].device_key.clone())
                            .or_default();
                        let cal = cal_entry.update(
                            raw_pct,
                            raw_charging,
                            raw_full,
                            level_raw,
                            Instant::now(),
                        );

                        let changed = cal.percent != slots[idx].battery_percent
                            || cal.state_str != slots[idx].battery_state
                            || cal.charging != slots[idx].charging;
                        if changed {
                            slots[idx].battery_percent = cal.percent;
                            slots[idx].charging = cal.charging;
                            slots[idx].battery_state = cal.state_str.to_string();
                            status_dirty = true;
                        }

                        let controller_name = slots[idx].kind.display_name().to_string();
                        if cal.charger_just_connected {
                            slots[idx].active_rumble =
                                Some(((75, 55), Instant::now() + Duration::from_millis(90)));
                            slots[idx].pending_output = true;
                            slots[idx].urgent_haptic = true;
                            let _ = app.emit(
                                "dualsense-charger-connected",
                                ChargerConnectedEvent {
                                    percent: cal.percent,
                                    controller_name: controller_name.clone(),
                                },
                            );
                        }

                        let alert_tracker = alert_trackers
                            .entry(slots[idx].device_key.clone())
                            .or_default();
                        if let Some(alert) =
                            alert_tracker.check(cal.percent, cal.charging, cal.state_str)
                        {
                            let is_critical = alert == BatteryAlertLevel::Critical10;
                            slots[idx].active_rumble = Some((
                                if is_critical { (190, 190) } else { (110, 85) },
                                Instant::now()
                                    + Duration::from_millis(if is_critical { 260 } else { 130 }),
                            ));
                            slots[idx].pending_output = true;
                            slots[idx].urgent_haptic = true;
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
                    }

                    slots[idx].prev_l2_raw = parsed.l2;
                    slots[idx].prev_r2_raw = parsed.r2;

                    // LIVE 500Hz VIRTUAL XBOX 360 TRANSLATION (DualSense / DUALSHOCK 4 -> XInput)
                    // Runs in-game while PrimeStation UI is locked so Xbox-only games receive instant zero-latency XInput!
                    if ps_translation_source_idx == Some(idx)
                        && game_locked
                        && !desktop_mouse_mode
                    {
                        let raw_in = crate::translator::RawControllerInput {
                            dpad_up: parsed.buttons.dpad_up,
                            dpad_down: parsed.buttons.dpad_down,
                            dpad_left: parsed.buttons.dpad_left,
                            dpad_right: parsed.buttons.dpad_right,
                            south: parsed.buttons.cross,
                            east: parsed.buttons.circle,
                            west: parsed.buttons.square,
                            north: parsed.buttons.triangle,
                            l1: parsed.buttons.l1,
                            r1: parsed.buttons.r1,
                            l2_digital: parsed.buttons.l2,
                            r2_digital: parsed.buttons.r2,
                            select: parsed.buttons.create,
                            start: parsed.buttons.options,
                            l3: parsed.buttons.l3,
                            r3: parsed.buttons.r3,
                            touchpad: parsed.buttons.touchpad,
                            lx_u8: parsed.lx,
                            ly_u8: parsed.ly,
                            rx_u8: parsed.rx,
                            ry_u8: parsed.ry,
                            l2: parsed.l2,
                            r2: parsed.r2,
                            ..Default::default()
                        };
                        translator.update_from_sony(&raw_in);
                    }

                    // Physical DualSense / DualSense Edge Mute Button -> Global Windows / Discord Mic Mute + Orange LED!
                    if slots[idx].kind.is_dualsense()
                        && parsed.buttons.mute
                        && !slots[idx].prev_buttons.mute
                    {
                        let app_mic = app.clone();
                        std::thread::spawn(move || {
                            crate::toggle_system_mic_from_controller(&app_mic);
                        });
                    }

                    if !controls_ui {
                        slots[idx].prev_buttons = parsed.buttons;
                        slots[idx].dm_want_left = false;
                        slots[idx].dm_want_right = false;
                        slots[idx].dm_stick_x = 0.0;
                        slots[idx].dm_stick_y = 0.0;
                        if slots[idx].active_nav_dir.is_some() {
                            slots[idx].active_nav_dir = None;
                            let _ = app.emit("dualsense-nav-stop", true);
                        }
                        slots[idx].prev_stick_dir = None;
                        continue;
                    }

                    let norm_left = |v: u8| -> f32 {
                        let f = (v as f32 - 127.5) / 127.5;
                        if f.abs() < 0.22 {
                            0.0
                        } else {
                            f.clamp(-1.0, 1.0)
                        }
                    };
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

                    let combo_held_packet = is_mouse_combo_held(
                        &mouse_combo,
                        parsed.buttons,
                        parsed.l2,
                        parsed.r2,
                        false,
                    ) || is_takeover_combo_held(parsed.buttons, parsed.l2, parsed.r2);

                    // A. Native Windows Desktop Controller-Mouse Mode
                    if desktop_mouse_mode {
                        if combo_held_packet {
                            slots[idx].dm_want_left = false;
                            slots[idx].dm_want_right = false;
                        } else {
                            slots[idx].dm_want_left = parsed.buttons.cross || r2 > 0.55;
                            slots[idx].dm_want_right = parsed.buttons.square || l2 > 0.55;
                            let prev_b = slots[idx].prev_buttons;
                            if !prev_b.triangle && parsed.buttons.triangle {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_RETURN);
                            }
                            if !prev_b.circle && parsed.buttons.circle {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_ESCAPE);
                            }
                            if !prev_b.options && parsed.buttons.options {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_TAB);
                            }
                            if !prev_b.dpad_up && parsed.buttons.dpad_up {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_UP);
                            }
                            if !prev_b.dpad_down && parsed.buttons.dpad_down {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_DOWN);
                            }
                            if !prev_b.dpad_left && parsed.buttons.dpad_left {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_LEFT);
                            }
                            if !prev_b.dpad_right && parsed.buttons.dpad_right {
                                win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_RIGHT);
                            }
                            if !prev_b.l1 && parsed.buttons.l1 {
                                win32_desktop_mouse::scroll_wheel(120);
                            }
                            if !prev_b.r1 && parsed.buttons.r1 {
                                win32_desktop_mouse::scroll_wheel(-120);
                            }
                        }

                        let raw_lx = ((parsed.lx as f32 - 127.5) / 127.5).clamp(-1.0, 1.0);
                        let raw_ly = ((parsed.ly as f32 - 127.5) / 127.5).clamp(-1.0, 1.0);
                        let l_mag = (raw_lx * raw_lx + raw_ly * raw_ly).sqrt();
                        let (sx, sy) = if r_mag >= l_mag {
                            (raw_rx, raw_ry)
                        } else {
                            (raw_lx, raw_ly)
                        };
                        slots[idx].dm_stick_x = sx;
                        slots[idx].dm_stick_y = sy;

                        if let Some((tx, ty)) = parsed.touch {
                            if let Some((px, py)) = slots[idx].prev_touch {
                                let dx = ((tx as f32 - px as f32) * 0.85) as i32;
                                let dy = ((ty as f32 - py as f32) * 0.85) as i32;
                                if dx.abs() > 1 || dy.abs() > 1 {
                                    let moved = win32_desktop_mouse::move_by(dx, dy);
                                    if !moved
                                        && !self_elevated
                                        && dm_last_uipi_warn.elapsed() >= Duration::from_secs(20)
                                    {
                                        dm_last_uipi_warn = Instant::now();
                                        let _ = app.emit("desktop-mouse-uipi-blocked", true);
                                    }
                                    slots[idx].prev_touch = Some((tx, ty));
                                }
                            } else {
                                slots[idx].prev_touch = Some((tx, ty));
                            }
                        } else {
                            slots[idx].prev_touch = None;
                        }
                    } else {
                        slots[idx].dm_want_left = false;
                        slots[idx].dm_want_right = false;
                        slots[idx].dm_stick_x = 0.0;
                        slots[idx].dm_stick_y = 0.0;
                    }

                    // B. Instant 0ms non-directional button presses
                    let nav_suppressed = suppressed || combo_held_packet;
                    if parsed.buttons != slots[idx].prev_buttons {
                        slots[idx].last_user_input = Instant::now();
                        switch_glyphs(
                            &app,
                            &mut active_input_family,
                            "playstation",
                            &mut status_dirty,
                        );
                        if !nav_suppressed {
                            emit_non_dir_presses(&app, slots[idx].prev_buttons, parsed.buttons);
                        }
                        slots[idx].prev_buttons = parsed.buttons;
                    }

                    // C. Hardware-driven D-Pad + Left Stick navigation
                    if !nav_suppressed {
                        let (desired_dir, next_stick_dir) = compute_hardware_dir(
                            parsed.buttons,
                            lx,
                            ly,
                            slots[idx].prev_stick_dir,
                        );
                        slots[idx].prev_stick_dir = next_stick_dir;
                        let now = Instant::now();

                        match desired_dir {
                            Some(dir) => {
                                slots[idx].last_user_input = now;
                                switch_glyphs(
                                    &app,
                                    &mut active_input_family,
                                    "playstation",
                                    &mut status_dirty,
                                );
                                if slots[idx].active_nav_dir != Some(dir) {
                                    slots[idx].active_nav_dir = Some(dir);
                                    slots[idx].next_nav_repeat = now + Duration::from_millis(300);
                                    emit_action(&app, dir);
                                } else if now >= slots[idx].next_nav_repeat {
                                    slots[idx].next_nav_repeat = now + Duration::from_millis(110);
                                    emit_action(&app, dir);
                                }
                            }
                            None => {
                                if slots[idx].active_nav_dir.is_some() {
                                    slots[idx].active_nav_dir = None;
                                    let _ = app.emit("dualsense-nav-stop", true);
                                }
                            }
                        }
                    } else {
                        if slots[idx].active_nav_dir.is_some() {
                            slots[idx].active_nav_dir = None;
                            let _ = app.emit("dualsense-nav-stop", true);
                        }
                        slots[idx].prev_stick_dir = None;
                    }

                    // D. Right Stick / trigger events (20Hz cap)
                    if !suppressed && slots[idx].last_stick_emit.elapsed() >= Duration::from_millis(50)
                    {
                        let rs_active = rx != 0.0 || ry != 0.0 || l2 > 0.0 || r2 > 0.0;
                        if rs_active {
                            slots[idx].last_user_input = Instant::now();
                            switch_glyphs(
                                &app,
                                &mut active_input_family,
                                "playstation",
                                &mut status_dirty,
                            );
                        }
                        if rs_active || slots[idx].right_stick_was_active {
                            slots[idx].right_stick_was_active = rs_active;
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
                            slots[idx].last_stick_emit = Instant::now();
                        }
                    }

                    // E. Touchpad deltas (50Hz cap)
                    if !suppressed {
                        if let Some((x, y)) = parsed.touch {
                            if let Some((px, py)) = slots[idx].prev_touch {
                                if slots[idx].last_touch_emit.elapsed() >= Duration::from_millis(20)
                                {
                                    let dx = x as f32 - px as f32;
                                    let dy = y as f32 - py as f32;
                                    if dx.abs() > 1.5 || dy.abs() > 1.5 {
                                        slots[idx].last_user_input = Instant::now();
                                        let _ = app.emit(
                                            "dualsense-touch",
                                            DualSenseTouchEvent {
                                                dx,
                                                dy,
                                                active: true,
                                                clicked: parsed.buttons.touchpad,
                                            },
                                        );
                                        slots[idx].last_touch_emit = Instant::now();
                                        slots[idx].prev_touch = Some((x, y));
                                    }
                                }
                            } else {
                                slots[idx].prev_touch = Some((x, y));
                            }
                        } else {
                            slots[idx].prev_touch = None;
                        }
                    }
                }
            } else {
                // No HID packet received this tick
                if let Some(dir) = slots[idx].active_nav_dir {
                    if !suppressed
                        && controls_ui
                        && !slots[idx].bt_full_mode
                        && slots[idx].last_packet_at.elapsed() <= Duration::from_millis(90)
                    {
                        let now = Instant::now();
                        if now >= slots[idx].next_nav_repeat {
                            slots[idx].next_nav_repeat = now + Duration::from_millis(110);
                            emit_action(&app, dir);
                        }
                    } else if slots[idx].last_packet_at.elapsed() > Duration::from_millis(90) {
                        slots[idx].active_nav_dir = None;
                        slots[idx].prev_stick_dir = None;
                        let _ = app.emit("dualsense-nav-stop", true);
                    }
                }

                // STRICT ZERO-GHOST LIVENESS CHECK (never drops a live idle BT controller!)
                if !slots[idx].verified_alive
                    && slots[idx].opened_at.elapsed() >= Duration::from_millis(4500)
                {
                    dead_indices.push(idx);
                    continue;
                }

                if slots[idx].verified_alive
                    && slots[idx].is_bt
                    && slots[idx].last_packet_at.elapsed() >= Duration::from_millis(3500)
                    && slots[idx].last_probe_at.elapsed() >= Duration::from_millis(2200)
                {
                    slots[idx].last_probe_at = Instant::now();
                    let radio_alive = probe_sony_bt_feature(&slots[idx].dev, slots[idx].kind);
                    if !radio_alive {
                        // Retry once briefly before declaring BT powered-off
                        let retry_ok = probe_sony_bt_feature(&slots[idx].dev, slots[idx].kind);
                        if !retry_ok {
                            dead_indices.push(idx);
                            continue;
                        }
                    }
                }

                if slots[idx].verified_alive
                    && !slots[idx].is_bt
                    && slots[idx].last_packet_at.elapsed() >= Duration::from_millis(2500)
                    && slots[idx].last_probe_at.elapsed() >= Duration::from_millis(2000)
                {
                    slots[idx].last_probe_at = Instant::now();
                    let _ = api.refresh_devices();
                    let key_check = slots[idx].device_key.clone();
                    let still_present = api.device_list().any(|d| {
                        if d.vendor_id() != SONY_VID || classify_sony_pid(d.product_id()).is_none()
                        {
                            return false;
                        }
                        let sp = d
                            .serial_number()
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| s.trim().to_lowercase())
                            .unwrap_or_else(|| d.path().to_string_lossy().to_lowercase());
                        format!("{:04x}:{}", d.product_id(), sp) == key_check
                    });
                    if !still_present {
                        dead_indices.push(idx);
                        continue;
                    }
                }
            }

            // LIVE VIRTUAL XBOX 360 RUMBLE PASSTHROUGH -> PHYSICAL DUALSENSE / DUALSHOCK 4
            if ps_translation_source_idx == Some(idx)
                && game_locked
                && !desktop_mouse_mode
                && slots[idx].verified_alive
                && slots[idx].bt_full_mode
                && translator.rumble_passthrough()
            {
                let v_rumble = translator.current_virtual_xbox_rumble();
                if v_rumble != last_virtual_rumble
                    && (v_rumble == (0, 0)
                        || last_virtual_rumble_write.elapsed() >= Duration::from_millis(35))
                {
                    last_virtual_rumble = v_rumble;
                    last_virtual_rumble_write = Instant::now();
                    let slot_rgb =
                        player_slot_lightbar_rgb(slot_num, lightbar_rgb, p2_lightbar_rgb);
                    send_output(
                        &slots[idx].dev,
                        slots[idx].kind,
                        slots[idx].is_bt,
                        slot_rgb,
                        v_rumble,
                        false,
                        mic_muted_led,
                        speaker_volume,
                        slot_num,
                    );
                    slots[idx].last_output_write = Instant::now();
                }
            }
        }

        // =====================================================================
        // PART B: WINDOWS NATIVE XINPUT XBOX CONTROLLERS
        // (Microsoft Xbox Wireless Adapter / Bluetooth / USB Cable)
        // =====================================================================
        let x_transport = xbox_probe.snapshot();
        for xi in 0..4usize {
            if ignored_xinput_idx == Some(xi as u32) {
                if xinput_slots[xi].is_some() {
                    xinput_slots[xi] = None;
                    status_dirty = true;
                }
                continue;
            }
            let Some(ref mut xs) = xinput_slots[xi] else {
                continue;
            };
            verified_counter += 1;
            let slot_num = verified_counter;
            let controls_ui = slot_controls_ui(slot_num, &primary_controller_mode, total_verified);

            // Poll live XInput state (returns None immediately the instant controller powers off -> ZERO ghosts!)
            let Some(raw_state) = win32_xinput::get_state(xi as u32) else {
                crate::logger::info("xbox", &format!("Xbox controller on XInput #{} disconnected", xi));
                win32_xinput::set_vibration(xi as u32, 0, 0);
                if xs.active_nav_dir.is_some() {
                    let _ = app.emit("dualsense-nav-stop", true);
                }
                xinput_slots[xi] = None;
                status_dirty = true;
                continue;
            };

            // Sync Xbox rumble motor state
            let desired_rumble = if let Some((m, until)) = xs.active_rumble {
                if Instant::now() >= until {
                    xs.active_rumble = None;
                    (0, 0)
                } else {
                    m
                }
            } else {
                (0, 0)
            };
            if desired_rumble != xs.rumble_applied {
                win32_xinput::set_vibration(xi as u32, desired_rumble.0, desired_rumble.1);
                xs.rumble_applied = desired_rumble;
            }

            // Refresh real-time Xbox battery telemetry & late-bound remote source every 1.5s
            if xs.last_battery_poll.elapsed() >= Duration::from_millis(1500) {
                xs.last_battery_poll = Instant::now();
                // Sync remote source tag cleanly (handles 1.2s /serverinfo poll lag on Apple TV connect
                // and clears tag cleanly if the remote host stops)
                let web_plugged = crate::live_stream::is_web_remote_gamepad_plugged();
                let atv_active = crate::appletv_stream::is_appletv_session_active();
                let atv_running = crate::appletv_stream::is_appletv_host_running();
                if xs.remote_source.is_none()
                    && xs.connection_type == "usb"
                    && xs.connected_at.elapsed() <= Duration::from_secs(10)
                {
                    if web_plugged {
                        xs.remote_source = Some("web".to_string());
                        status_dirty = true;
                    } else if atv_active {
                        xs.remote_source = Some("appletv".to_string());
                        status_dirty = true;
                    }
                } else if xs.remote_source.as_deref() == Some("web") && !web_plugged {
                    xs.remote_source = None;
                    status_dirty = true;
                } else if xs.remote_source.as_deref() == Some("appletv") && !atv_running {
                    xs.remote_source = None;
                    status_dirty = true;
                }
                if let Some(bi) = win32_xinput::get_battery(xi as u32) {
                    let (conn_type, bat_pct, chg, bat_state) = decode_xinput_battery(
                        bi.battery_type,
                        bi.battery_level,
                        x_transport.bt_exact_battery,
                        x_transport.adapter_present,
                        x_transport.bt_xbox_present,
                    );
                    let was_charging = xs.charging;
                    if xs.connection_type != conn_type
                        || xs.battery_percent != bat_pct
                        || xs.charging != chg
                        || xs.battery_state != bat_state
                    {
                        xs.connection_type = conn_type.to_string();
                        xs.battery_percent = bat_pct;
                        xs.charging = chg;
                        xs.battery_state = bat_state.to_string();
                        status_dirty = true;
                    }
                    let ctrl_name = xs.display_name();
                    if !was_charging && chg {
                        let pct = bat_pct.unwrap_or(100);
                        xs.active_rumble =
                            Some(((75, 55), Instant::now() + Duration::from_millis(90)));
                        let _ = app.emit(
                            "dualsense-charger-connected",
                            ChargerConnectedEvent {
                                percent: pct,
                                controller_name: ctrl_name.clone(),
                            },
                        );
                    }
                    if let Some(pct) = bat_pct {
                        let tracker = alert_trackers
                            .entry(format!("xbox-xinput-{}", xi))
                            .or_default();
                        if let Some(alert) = tracker.check(pct, chg, bat_state) {
                            let is_critical = alert == BatteryAlertLevel::Critical10;
                            xs.active_rumble = Some((
                                if is_critical { (190, 190) } else { (110, 85) },
                                Instant::now()
                                    + Duration::from_millis(if is_critical { 260 } else { 130 }),
                            ));
                            let _ = app.emit(
                                "dualsense-battery-alert",
                                BatteryAlertEvent {
                                    level: if is_critical { "critical" } else { "low" }
                                        .to_string(),
                                    percent: pct,
                                    controller_name: ctrl_name,
                                },
                            );
                        }
                    }
                }
            }

            let parsed = parse_xinput_gamepad(raw_state.gamepad);
            xs.prev_l2_raw = parsed.l2_raw;
            xs.prev_r2_raw = parsed.r2_raw;

            // LIVE 500Hz VIRTUAL DUALSHOCK 4 TRANSLATION (Xbox -> Virtual DUALSHOCK 4)
            // Runs in-game while PrimeStation UI is locked so PlayStation-only games receive crisp DS4 HID reports!
            if xbox_translation_source_xi == Some(xi) && game_locked && !(forced_mouse_mode || installer_mouse_mode) {
                if xs.last_translated_packet != Some(raw_state.dw_packet_number) {
                    xs.last_translated_packet = Some(raw_state.dw_packet_number);
                    let raw_in = crate::translator::RawControllerInput {
                        dpad_up: parsed.buttons.dpad_up,
                        dpad_down: parsed.buttons.dpad_down,
                        dpad_left: parsed.buttons.dpad_left,
                        dpad_right: parsed.buttons.dpad_right,
                        south: parsed.buttons.cross,
                        east: parsed.buttons.circle,
                        west: parsed.buttons.square,
                        north: parsed.buttons.triangle,
                        l1: parsed.buttons.l1,
                        r1: parsed.buttons.r1,
                        l2_digital: parsed.buttons.l2,
                        r2_digital: parsed.buttons.r2,
                        select: parsed.buttons.create,
                        start: parsed.buttons.options,
                        l3: parsed.buttons.l3,
                        r3: parsed.buttons.r3,
                        touchpad: false,
                        lx_i16: raw_state.gamepad.s_thumb_lx,
                        ly_i16: raw_state.gamepad.s_thumb_ly,
                        rx_i16: raw_state.gamepad.s_thumb_rx,
                        ry_i16: raw_state.gamepad.s_thumb_ry,
                        l2: parsed.l2_raw,
                        r2: parsed.r2_raw,
                        ..Default::default()
                    };
                    translator.update_from_xbox(&raw_in);
                }
            }

            // 1. UNIVERSAL 3-SECOND TAKEOVER KEYSTROKE (D-Pad Up + LT + RT) — works even when !controls_ui!
            let takeover_held =
                is_takeover_combo_held(parsed.buttons, parsed.l2_raw, parsed.r2_raw);
            if takeover_held {
                let started = *xs.takeover_held_since.get_or_insert_with(Instant::now);
                let held_ms = started.elapsed().as_millis() as u64;
                if !xs.takeover_fired && held_ms >= 300 && held_ms < TAKEOVER_HOLD_MS {
                    let pct = ((held_ms * 100) / TAKEOVER_HOLD_MS).clamp(10, 99) as u8;
                    if pct.saturating_sub(xs.takeover_osd_last_pct) >= 8
                        || xs.takeover_osd_last_pct == 0
                    {
                        xs.takeover_osd_last_pct = pct;
                        let is_hu = is_app_hungarian(&app);
                        emit_hold_progress(
                            &app,
                            true,
                            "takeover",
                            if is_hu {
                                format!("Irányítás átvétele (P{})...", slot_num)
                            } else {
                                format!("Taking UI Control (P{})...", slot_num)
                            },
                            format!(
                                "{} • {}",
                                xs.display_name(),
                                if is_hu {
                                    "D-Pad Fel + LT + RT (3 mp)"
                                } else {
                                    "D-Pad Up + LT + RT (3s)"
                                }
                            ),
                            pct,
                        );
                    }
                }
                if !xs.takeover_fired && xs.takeover_tick_stage == 0 && held_ms >= 1000 {
                    xs.takeover_tick_stage = 1;
                    xs.active_rumble = Some(((50, 50), Instant::now() + Duration::from_millis(35)));
                } else if !xs.takeover_fired && xs.takeover_tick_stage == 1 && held_ms >= 2000 {
                    xs.takeover_tick_stage = 2;
                    xs.active_rumble = Some(((95, 95), Instant::now() + Duration::from_millis(45)));
                }
                if !xs.takeover_fired && held_ms >= TAKEOVER_HOLD_MS {
                    xs.takeover_fired = true;
                    xs.takeover_tick_stage = 3;
                    xs.takeover_osd_last_pct = 0;
                    clear_hold_progress(&app);
                    xs.active_rumble =
                        Some(((180, 180), Instant::now() + Duration::from_millis(220)));
                    pending_takeover = Some((slot_num, xs.display_name(), "xbox"));
                }
            } else {
                if xs.takeover_osd_last_pct > 0 && !xs.takeover_fired {
                    clear_hold_progress(&app);
                }
                xs.takeover_held_since = None;
                xs.takeover_fired = false;
                xs.takeover_tick_stage = 0;
                xs.takeover_osd_last_pct = 0;
            }

            if !controls_ui {
                xs.prev_buttons = parsed.buttons;
                xs.dm_want_left = false;
                xs.dm_want_right = false;
                xs.dm_stick_x = 0.0;
                xs.dm_stick_y = 0.0;
                if xs.active_nav_dir.is_some() {
                    xs.active_nav_dir = None;
                    let _ = app.emit("dualsense-nav-stop", true);
                }
                xs.prev_stick_dir = None;
                continue;
            }

            // 2. Xbox Guide button OR View + Menu held >= 500ms -> Control Center / In-Game Overlay!
            let guide_held = parsed.buttons.ps || parsed.view_menu_held;
            if guide_held {
                let started = *xs.ps_pressed_since.get_or_insert_with(Instant::now);
                if !xs.ps_long_fired && started.elapsed() >= Duration::from_millis(500) {
                    xs.ps_long_fired = true;
                    switch_glyphs(&app, &mut active_input_family, "xbox", &mut status_dirty);
                    let was_mouse_active = installer_mouse_mode || forced_mouse_mode;
                    in_game_low_power = false;
                    game_locked = false;
                    if translator.is_active() {
                        translator.send_neutral();
                    }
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
                        let _ = app.emit(
                            "desktop-mouse-mode-changed",
                            DesktopMouseModePayload {
                                active: false,
                                forced: false,
                            },
                        );
                    }
                    xs.active_rumble = Some(((95, 95), Instant::now() + Duration::from_millis(95)));
                    if let Some(st) = app.try_state::<crate::AppState>() {
                        if st.launcher.get_running().is_some()
                            || !crate::launcher::is_primestation_foreground()
                        {
                            crate::summon_in_game_overlay(&app);
                        } else {
                            crate::restore_main_window_from_taskbar(&app);
                            let _ = app.emit("ps-long-overlay", true);
                        }
                    } else {
                        crate::restore_main_window_from_taskbar(&app);
                        let _ = app.emit("ps-long-overlay", true);
                    }
                }
            } else if xs.ps_pressed_since.is_some() {
                if !xs.ps_long_fired {
                    if game_locked {
                        if let Some(trophy_gid) = crate::toast_osd::recent_trophy_game_id(15) {
                            crate::toast_osd::clear_recent_trophy_unlock();
                            switch_glyphs(&app, &mut active_input_family, "xbox", &mut status_dirty);
                            in_game_low_power = false;
                            game_locked = false;
                            if translator.is_active() {
                                translator.send_neutral();
                            }
                            xs.active_rumble =
                                Some(((70, 70), Instant::now() + Duration::from_millis(65)));
                            crate::summon_in_game_trophy_modal(&app, &trophy_gid);
                        }
                    } else {
                        let minimized = app
                            .get_webview_window("main")
                            .and_then(|w| w.is_minimized().ok())
                            .unwrap_or(false);
                        if !minimized {
                            switch_glyphs(&app, &mut active_input_family, "xbox", &mut status_dirty);
                            emit_action(&app, "ps");
                        }
                    }
                }
                xs.ps_pressed_since = None;
                xs.ps_long_fired = false;
            }

            // 3. Customizable Mouse Mode Combo on Xbox (Touchpad maps automatically to View!)
            let combo_held = is_mouse_combo_held(
                &mouse_combo,
                parsed.buttons,
                parsed.l2_raw,
                parsed.r2_raw,
                true,
            );
            if combo_held {
                let started = *xs.combo_held_since.get_or_insert_with(Instant::now);
                let held_ms = started.elapsed().as_millis() as u64;
                let progress_delay_ms = (mouse_hold_ms / 6).clamp(180, 350);
                let hold_secs = mouse_hold_ms as f32 / 1000.0;
                if !xs.combo_long_fired && held_ms >= progress_delay_ms && held_ms < mouse_hold_ms {
                    let pct = ((held_ms * 100) / mouse_hold_ms.max(1)).clamp(10, 99) as u8;
                    if pct.saturating_sub(xs.combo_osd_last_pct) >= 8 || xs.combo_osd_last_pct == 0 {
                        xs.combo_osd_last_pct = pct;
                        let is_hu = is_app_hungarian(&app);
                        let label = format_combo_label(&mouse_combo, true, is_hu);
                        let secs_str = if (hold_secs.fract()).abs() < 0.05 {
                            format!("{}", hold_secs.round() as u32)
                        } else {
                            format!("{:.1}", hold_secs)
                        };
                        let entering = !forced_mouse_mode;
                        emit_hold_progress(
                            &app,
                            true,
                            "mouse_mode",
                            match (entering, is_hu) {
                                (true, true) => "Egér mód aktiválása...".to_string(),
                                (true, false) => "Activating Mouse Mode...".to_string(),
                                (false, true) => "Vissza kontroller módba...".to_string(),
                                (false, false) => "Returning to Controller Mode...".to_string(),
                            },
                            if is_hu {
                                format!("Tartsd lenyomva: {} ({} mp)", label, secs_str)
                            } else {
                                format!("Keep holding: {} ({}s)", label, secs_str)
                            },
                            pct,
                        );
                    }
                }
                let tick1_ms = mouse_hold_ms / 3;
                let tick2_ms = (mouse_hold_ms * 2) / 3;
                if !xs.combo_long_fired
                    && mouse_hold_ms >= 1200
                    && xs.combo_tick_stage == 0
                    && held_ms >= tick1_ms
                {
                    xs.combo_tick_stage = 1;
                    xs.active_rumble = Some(((45, 45), Instant::now() + Duration::from_millis(35)));
                } else if !xs.combo_long_fired
                    && mouse_hold_ms >= 1800
                    && xs.combo_tick_stage == 1
                    && held_ms >= tick2_ms
                {
                    xs.combo_tick_stage = 2;
                    xs.active_rumble = Some(((80, 80), Instant::now() + Duration::from_millis(45)));
                }
                if !xs.combo_long_fired && held_ms >= mouse_hold_ms {
                    xs.combo_long_fired = true;
                    xs.combo_tick_stage = 3;
                    xs.combo_osd_last_pct = 0;
                    clear_hold_progress(&app);
                    switch_glyphs(&app, &mut active_input_family, "xbox", &mut status_dirty);
                    forced_mouse_mode = !forced_mouse_mode;
                    if !forced_mouse_mode {
                        installer_mouse_mode = false;
                    }
                    let active = forced_mouse_mode || installer_mouse_mode;
                    DESKTOP_MOUSE_ACTIVE.store(active, Ordering::SeqCst);
                    if active {
                        dm_acc_x = 0.0;
                        dm_acc_y = 0.0;
                        dm_last_move = Instant::now();
                        xs.active_rumble =
                            Some(((165, 165), Instant::now() + Duration::from_millis(200)));
                        win32_desktop_mouse::unpark_cursor_if_parked();
                        crate::set_main_cursor_visible(&app, true);
                        crate::overlay_hud::set_cursor_overlay(true);
                        crate::launcher::set_primestation_topmost(&app, false, false);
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
                        xs.active_rumble =
                            Some(((75, 75), Instant::now() + Duration::from_millis(90)));
                        let game_active = app
                            .try_state::<crate::AppState>()
                            .map(|st| st.launcher.get_running().is_some())
                            .unwrap_or(false);
                        if !game_locked && !game_active {
                            crate::restore_main_window_from_taskbar(&app);
                        }
                    }
                    let _ = app.emit(
                        "desktop-mouse-mode-changed",
                        DesktopMouseModePayload {
                            active,
                            forced: forced_mouse_mode,
                        },
                    );
                }
            } else {
                if xs.combo_osd_last_pct > 0 && !xs.combo_long_fired {
                    clear_hold_progress(&app);
                }
                xs.combo_held_since = None;
                xs.combo_long_fired = false;
                xs.combo_tick_stage = 0;
                xs.combo_osd_last_pct = 0;
            }

            let desktop_mouse_mode = forced_mouse_mode || installer_mouse_mode;
            let suppressed = in_game_low_power || game_locked || desktop_mouse_mode;
            let combo_or_takeover = combo_held || takeover_held;

            // 4. Desktop Mouse Mode on Xbox
            if desktop_mouse_mode {
                if combo_or_takeover {
                    xs.dm_want_left = false;
                    xs.dm_want_right = false;
                } else {
                    xs.dm_want_left = parsed.buttons.cross || parsed.r2 > 0.55;
                    xs.dm_want_right = parsed.buttons.square || parsed.l2 > 0.55;
                    let prev_b = xs.prev_buttons;
                    if !prev_b.triangle && parsed.buttons.triangle {
                        win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_RETURN);
                    }
                    if !prev_b.circle && parsed.buttons.circle {
                        win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_ESCAPE);
                    }
                    if !prev_b.options && parsed.buttons.options {
                        win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_TAB);
                    }
                    if !prev_b.dpad_up && parsed.buttons.dpad_up {
                        win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_UP);
                    }
                    if !prev_b.dpad_down && parsed.buttons.dpad_down {
                        win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_DOWN);
                    }
                    if !prev_b.dpad_left && parsed.buttons.dpad_left {
                        win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_LEFT);
                    }
                    if !prev_b.dpad_right && parsed.buttons.dpad_right {
                        win32_desktop_mouse::tap_key(win32_desktop_mouse::VK_RIGHT);
                    }
                    if !prev_b.l1 && parsed.buttons.l1 {
                        win32_desktop_mouse::scroll_wheel(120);
                    }
                    if !prev_b.r1 && parsed.buttons.r1 {
                        win32_desktop_mouse::scroll_wheel(-120);
                    }
                }
                let l_mag = (parsed.raw_lx * parsed.raw_lx + parsed.raw_ly * parsed.raw_ly).sqrt();
                let r_mag = (parsed.raw_rx * parsed.raw_rx + parsed.raw_ry * parsed.raw_ry).sqrt();
                let (sx, sy) = if r_mag >= l_mag {
                    (parsed.raw_rx, parsed.raw_ry)
                } else {
                    (parsed.raw_lx, parsed.raw_ly)
                };
                xs.dm_stick_x = sx;
                xs.dm_stick_y = sy;
            } else {
                xs.dm_want_left = false;
                xs.dm_want_right = false;
                xs.dm_stick_x = 0.0;
                xs.dm_stick_y = 0.0;
            }

            // 5. Instant 0ms rising-edge buttons + dynamic switch to Xbox glyphs!
            let nav_suppressed = suppressed || combo_or_takeover || parsed.view_menu_held;
            if parsed.buttons != xs.prev_buttons {
                switch_glyphs(&app, &mut active_input_family, "xbox", &mut status_dirty);
                if !nav_suppressed {
                    emit_non_dir_presses(&app, xs.prev_buttons, parsed.buttons);
                }
                xs.prev_buttons = parsed.buttons;
            }

            // 6. Hardware D-Pad + Left Stick navigation
            if !nav_suppressed {
                let (desired_dir, next_stick_dir) =
                    compute_hardware_dir(parsed.buttons, parsed.lx, parsed.ly, xs.prev_stick_dir);
                xs.prev_stick_dir = next_stick_dir;
                let now = Instant::now();
                match desired_dir {
                    Some(dir) => {
                        switch_glyphs(&app, &mut active_input_family, "xbox", &mut status_dirty);
                        if xs.active_nav_dir != Some(dir) {
                            xs.active_nav_dir = Some(dir);
                            xs.next_nav_repeat = now + Duration::from_millis(300);
                            emit_action(&app, dir);
                        } else if now >= xs.next_nav_repeat {
                            xs.next_nav_repeat = now + Duration::from_millis(110);
                            emit_action(&app, dir);
                        }
                    }
                    None => {
                        if xs.active_nav_dir.is_some() {
                            xs.active_nav_dir = None;
                            let _ = app.emit("dualsense-nav-stop", true);
                        }
                    }
                }
            } else {
                if xs.active_nav_dir.is_some() {
                    xs.active_nav_dir = None;
                    let _ = app.emit("dualsense-nav-stop", true);
                }
                xs.prev_stick_dir = None;
            }

            // 7. Right Stick / trigger events (20Hz cap)
            if !suppressed && xs.last_stick_emit.elapsed() >= Duration::from_millis(50) {
                let rs_active =
                    parsed.rx != 0.0 || parsed.ry != 0.0 || parsed.l2 > 0.0 || parsed.r2 > 0.0;
                if rs_active {
                    switch_glyphs(&app, &mut active_input_family, "xbox", &mut status_dirty);
                }
                if rs_active || xs.right_stick_was_active {
                    xs.right_stick_was_active = rs_active;
                    let _ = app.emit(
                        "dualsense-sticks",
                        DualSenseStickEvent {
                            lx: 0.0,
                            ly: 0.0,
                            rx: parsed.rx,
                            ry: parsed.ry,
                            l2: parsed.l2,
                            r2: parsed.r2,
                            sent_ms: now_epoch_ms(),
                        },
                    );
                    xs.last_stick_emit = Instant::now();
                }
            }
        }

        // Apply 3-second Controller Takeover immediately if triggered by ANY Sony or Xbox controller!
        if let Some((slot_num, ctrl_name, family)) = pending_takeover {
            let new_mode = format!("p{}", slot_num);
            primary_controller_mode = new_mode.clone();
            switch_glyphs(&app, &mut active_input_family, family, &mut status_dirty);
            // Clear nav/mouse state across all controllers so the new controller takes over cleanly
            for s in &mut slots {
                s.active_nav_dir = None;
                s.prev_stick_dir = None;
                s.dm_want_left = false;
                s.dm_want_right = false;
                s.dm_stick_x = 0.0;
                s.dm_stick_y = 0.0;
            }
            for xs in xinput_slots.iter_mut().flatten() {
                xs.active_nav_dir = None;
                xs.prev_stick_dir = None;
                xs.dm_want_left = false;
                xs.dm_want_right = false;
                xs.dm_stick_x = 0.0;
                xs.dm_stick_y = 0.0;
            }
            let _ = app.emit("dualsense-nav-stop", true);

            // Exit Mouse Mode if active so the taking-over controller immediately drives console UI
            if forced_mouse_mode || installer_mouse_mode {
                forced_mouse_mode = false;
                installer_mouse_mode = false;
                DESKTOP_MOUSE_ACTIVE.store(false, Ordering::SeqCst);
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
                let _ = app.emit(
                    "desktop-mouse-mode-changed",
                    DesktopMouseModePayload {
                        active: false,
                        forced: false,
                    },
                );
            }
            crate::logger::info(
                "dualsense",
                &format!(
                    "Controller Takeover (D-Pad Up + L2/R2 3s): P{} '{}' now primary ({})",
                    slot_num, ctrl_name, family
                ),
            );
            let _ = app.emit(
                "controller-takeover",
                ControllerTakeoverEvent {
                    slot: slot_num,
                    mode: new_mode,
                    controller_name: ctrl_name,
                    glyph_family: family.to_string(),
                },
            );
            status_dirty = true;
        }

        // Remove dead/powered-off Sony slots immediately & re-sync remaining players' LED colors!
        if !dead_indices.is_empty() {
            let now = Instant::now();
            dead_indices.sort_unstable();
            dead_indices.dedup();
            for &idx in dead_indices.iter().rev() {
                let removed = slots.remove(idx);
                if removed.is_bt {
                    probe_backoff
                        .insert(removed.device_key.clone(), now + Duration::from_millis(700));
                }
                if removed.verified_alive {
                    crate::logger::info(
                        "dualsense",
                        &format!(
                            "Sony controller powered off / disconnected: {} [key={}]",
                            removed.kind.display_name(),
                            removed.device_key
                        ),
                    );
                    status_dirty = true;
                }
            }
            if status_dirty {
                for s in &mut slots {
                    if s.verified_alive {
                        s.pending_output = true;
                    }
                }
            }
        }

        if status_dirty || (total_verified > 0 && last_status_heartbeat.elapsed() >= Duration::from_secs(3)) {
            last_status_heartbeat = Instant::now();
            publish_controller_status(
                &app,
                &status_arc,
                &slots,
                &xinput_slots,
                &primary_controller_mode,
                active_input_family,
                lightbar_rgb,
                p2_lightbar_rgb,
            );
        }

        // Aggregate Mouse Mode clicks & strongest stick deflection across ALL UI-controlling Sony & Xbox slots!
        let desktop_mouse_mode = forced_mouse_mode || installer_mouse_mode;
        if desktop_mouse_mode {
            let total_v = slots.iter().filter(|s| s.verified_alive).count()
                + xinput_slots.iter().filter(|s| s.is_some()).count();
            let mut want_left = false;
            let mut want_right = false;
            let mut best_sx: f32 = 0.0;
            let mut best_sy: f32 = 0.0;
            let mut best_mag_sq: f32 = 0.0;
            let mut v_idx: u8 = 0;
            for s in &slots {
                if !s.verified_alive {
                    continue;
                }
                v_idx += 1;
                if !slot_controls_ui(v_idx, &primary_controller_mode, total_v) {
                    continue;
                }
                if s.dm_want_left {
                    want_left = true;
                }
                if s.dm_want_right {
                    want_right = true;
                }
                let mag_sq = s.dm_stick_x * s.dm_stick_x + s.dm_stick_y * s.dm_stick_y;
                if mag_sq > best_mag_sq {
                    best_mag_sq = mag_sq;
                    best_sx = s.dm_stick_x;
                    best_sy = s.dm_stick_y;
                }
            }
            for xs in xinput_slots.iter().flatten() {
                v_idx += 1;
                if !slot_controls_ui(v_idx, &primary_controller_mode, total_v) {
                    continue;
                }
                if xs.dm_want_left {
                    want_left = true;
                }
                if xs.dm_want_right {
                    want_right = true;
                }
                let mag_sq = xs.dm_stick_x * xs.dm_stick_x + xs.dm_stick_y * xs.dm_stick_y;
                if mag_sq > best_mag_sq {
                    best_mag_sq = mag_sq;
                    best_sx = xs.dm_stick_x;
                    best_sy = xs.dm_stick_y;
                }
            }
            if want_left != dm_left_down {
                dm_left_down = want_left;
                win32_desktop_mouse::set_left_button(want_left);
            }
            if want_right != dm_right_down {
                dm_right_down = want_right;
                win32_desktop_mouse::set_right_button(want_right);
            }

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
                dm_acc_x += curve(best_sx) * dt;
                dm_acc_y += curve(best_sy) * dt;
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
            if dm_left_down {
                win32_desktop_mouse::set_left_button(false);
                dm_left_down = false;
            }
            if dm_right_down {
                win32_desktop_mouse::set_right_button(false);
                dm_right_down = false;
            }
        }

        // Keep true 500Hz (2ms) polling while Virtual Controller Translation is active in-game!
        // When idle in-game with no translation active, sleep 30ms (~33Hz) for near-0% CPU while
        // still detecting 500ms PS/Guide long-presses to summon the In-Game Overlay instantaneously.
        let translation_active = translator.is_active();
        let low_power_sleep =
            (in_game_low_power || game_locked) && !desktop_mouse_mode && !translation_active;
        thread::sleep(Duration::from_millis(if low_power_sleep { 30 } else { 2 }));
    }
}

fn is_app_hungarian(app: &AppHandle) -> bool {
    app.try_state::<crate::AppState>()
        .and_then(|st| st.settings.lock().ok().map(|s| s.language == "hu"))
        .unwrap_or(false)
}

/// Evaluates whether EVERY button in the user's configured Mouse Mode shortcut combo is
/// currently held simultaneously. Accepts both digital trigger bits and analog trigger pull >= 130.
/// On Xbox controllers (`is_xbox == true`), `"touchpad"` automatically maps to the `View` (`create`) button!
fn is_mouse_combo_held(
    combo: &[String],
    buttons: ButtonSnapshot,
    l2_raw: u8,
    r2_raw: u8,
    is_xbox: bool,
) -> bool {
    if combo.is_empty() {
        return false;
    }
    combo.iter().all(|tok| match tok.as_str() {
        "dpad_down" => buttons.dpad_down,
        "dpad_up" => buttons.dpad_up,
        "dpad_left" => buttons.dpad_left,
        "dpad_right" => buttons.dpad_right,
        "touchpad" => buttons.touchpad || (is_xbox && buttons.create),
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

fn format_combo_label(combo: &[String], is_xbox: bool, is_hu: bool) -> String {
    if combo.is_empty() {
        return if is_hu {
            "Kikapcsolva".to_string()
        } else {
            "Disabled".to_string()
        };
    }
    combo
        .iter()
        .map(|tok| match (tok.as_str(), is_xbox, is_hu) {
            ("dpad_down", _, true) => "D-Pad Le",
            ("dpad_down", _, false) => "D-Pad Down",
            ("dpad_up", _, true) => "D-Pad Fel",
            ("dpad_up", _, false) => "D-Pad Up",
            ("dpad_left", _, true) => "D-Pad Bal",
            ("dpad_left", _, false) => "D-Pad Left",
            ("dpad_right", _, true) => "D-Pad Jobb",
            ("dpad_right", _, false) => "D-Pad Right",
            ("touchpad", true, _) => "View",
            ("touchpad", false, _) => "Touchpad",
            ("r2", true, _) => "RT",
            ("r2", false, _) => "R2",
            ("l2", true, _) => "LT",
            ("l2", false, _) => "L2",
            ("l1", true, _) => "LB",
            ("l1", false, _) => "L1",
            ("r1", true, _) => "RB",
            ("r1", false, _) => "R1",
            ("l3", true, _) => "LS",
            ("l3", false, _) => "L3",
            ("r3", true, _) => "RS",
            ("r3", false, _) => "R3",
            ("options", true, _) => "Menu",
            ("options", false, _) => "Options",
            ("create", true, _) => "View",
            ("create", false, _) => "Create",
            ("cross", true, _) => "A",
            ("cross", false, _) => "✕",
            ("circle", true, _) => "B",
            ("circle", false, _) => "○",
            ("square", true, _) => "X",
            ("square", false, _) => "□",
            ("triangle", true, _) => "Y",
            ("triangle", false, _) => "△",
            (other, _, _) => other,
        })
        .collect::<Vec<_>>()
        .join(" + ")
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
        assert!(!is_mouse_combo_held(&default_combo, b, 0, 0, false));

        // D-Pad Down + Touchpad without R2 must NOT trigger
        b.dpad_down = true;
        assert!(!is_mouse_combo_held(&default_combo, b, 0, 40, false));

        // Pulling R2 analog trigger (>= 130) alongside D-Pad Down + Touchpad triggers cleanly!
        assert!(is_mouse_combo_held(&default_combo, b, 0, 180, false));

        // Digital R2 bit also triggers
        b.r2 = true;
        assert!(is_mouse_combo_held(&default_combo, b, 0, 0, false));

        // On Xbox, View (create) automatically satisfies "touchpad" in the Mouse Mode combo!
        let mut xb = ButtonSnapshot::default();
        xb.dpad_down = true;
        xb.create = true;
        assert!(is_mouse_combo_held(&default_combo, xb, 0, 200, true));
        assert!(!is_mouse_combo_held(&default_combo, xb, 0, 200, false));

        // Empty combo disables the shortcut safely
        assert!(!is_mouse_combo_held(&[], b, 255, 255, false));

        assert_eq!(
            format_combo_label(&default_combo, false, true),
            "D-Pad Le + Touchpad + R2"
        );
        assert_eq!(
            format_combo_label(&default_combo, false, false),
            "D-Pad Down + Touchpad + R2"
        );
        assert_eq!(
            format_combo_label(&default_combo, true, true),
            "D-Pad Le + View + RT"
        );
        assert_eq!(
            format_combo_label(&default_combo, true, false),
            "D-Pad Down + View + RT"
        );
    }

    #[test]
    fn xinput_xbox_parsing_battery_and_takeover_keystroke() {
        // Verify Xbox buttons + Guide (0x0400) + Y-axis inversion (+32767 UP -> -1.0 -> "up")!
        let gp = win32_xinput::XinputGamepad {
            w_buttons: 0x1000 | 0x0100 | 0x0400 | 0x0001, // A + LB + Guide + D-Pad Up
            b_left_trigger: 210,
            b_right_trigger: 220,
            s_thumb_lx: 0,
            s_thumb_ly: 32767, // Full UP on XInput!
            s_thumb_rx: 0,
            s_thumb_ry: -32768, // Full DOWN on XInput!
        };
        let parsed = parse_xinput_gamepad(gp);
        assert!(parsed.buttons.cross); // A -> cross
        assert!(parsed.buttons.l1);    // LB -> l1
        assert!(parsed.buttons.ps);    // Guide -> ps
        assert!(parsed.buttons.dpad_up);
        assert!(parsed.buttons.l2);
        assert!(parsed.buttons.r2);
        assert!(parsed.ly < -0.95, "XInput +Y UP must invert to negative UI Y");
        assert!(parsed.ry > 0.95, "XInput -Y DOWN must invert to positive UI Y");

        let (dir_up, _) = compute_hardware_dir(ButtonSnapshot::default(), 0.0, parsed.ly, None);
        assert_eq!(dir_up, Some("up"));

        // Takeover keystroke: D-Pad Up + LT + RT -> true!
        assert!(is_takeover_combo_held(parsed.buttons, parsed.l2_raw, parsed.r2_raw));
        // Without D-Pad Up -> false!
        let mut no_up = parsed.buttons;
        no_up.dpad_up = false;
        assert!(!is_takeover_combo_held(no_up, parsed.l2_raw, parsed.r2_raw));

        // Xbox Wireless Adapter battery levels (ALKALINE / NIMH)
        assert_eq!(
            decode_xinput_battery(0x02, 3, None, true, false),
            ("wireless_adapter", Some(100), false, "discharging")
        );
        assert_eq!(
            decode_xinput_battery(0x03, 2, None, true, false),
            ("wireless_adapter", Some(60), false, "discharging")
        );
        assert_eq!(
            decode_xinput_battery(0x02, 1, None, true, false),
            ("wireless_adapter", Some(20), false, "discharging")
        );
        assert_eq!(
            decode_xinput_battery(0x02, 0, None, true, false),
            ("wireless_adapter", Some(5), false, "discharging")
        );
        // USB Wired Xbox controller
        assert_eq!(
            decode_xinput_battery(0x01, 3, None, true, false),
            ("usb", Some(100), true, "full")
        );
        // Bluetooth Xbox controller with exact DEVPKEY_Bluetooth_Battery reading (73%)
        assert_eq!(
            decode_xinput_battery(0x02, 2, Some(73), false, true),
            ("bluetooth", Some(73), false, "discharging")
        );
    }

    #[test]
    fn multi_controller_primary_mode_and_distinct_player_colors() {
        // Both mode: P1 and P2 both control the UI
        assert!(slot_controls_ui(1, "both", 2));
        assert!(slot_controls_ui(2, "both", 2));

        // P1-only mode: only slot 1 controls the UI
        assert!(slot_controls_ui(1, "p1", 2));
        assert!(!slot_controls_ui(2, "p1", 2));

        // P2-only mode: slot 2 controls UI when 2+ controllers are connected;
        // falls back safely to slot 1 if P2 disconnects so console never deadlocks!
        assert!(!slot_controls_ui(1, "p2", 2));
        assert!(slot_controls_ui(2, "p2", 2));
        assert!(slot_controls_ui(1, "p2", 1));

        // Distinct P1 (Blue) vs P2 (Crimson Red) vs P3 (Emerald) vs P4 (Violet) colors!
        let p1 = (0, 112, 209);
        let p2 = (225, 29, 72);
        assert_eq!(player_slot_lightbar_rgb(1, p1, p2), p1);
        assert_eq!(player_slot_lightbar_rgb(2, p1, p2), p2);
        assert_ne!(
            player_slot_lightbar_rgb(1, p1, p2),
            player_slot_lightbar_rgb(2, p1, p2)
        );
        assert_eq!(player_slot_lightbar_rgb(3, p1, p2), (16, 185, 129));
        assert_eq!(player_slot_lightbar_rgb(4, p1, p2), (168, 85, 247));
    }

    #[test]
    fn parses_dualshock4_bt_0x11_battery_and_buttons() {
        let mut ds4 = [0u8; 78];
        ds4[0] = 0x11;
        ds4[3] = 128; // lx
        ds4[4] = 128; // ly
        ds4[5] = 128; // rx
        ds4[6] = 128; // ry
        ds4[7] = 0x20 | 0x02; // Cross (0x20) + D-Pad Right (hat=2)
        ds4[8] = 0x20; // Options
        ds4[9] = 0x01; // PS button
        ds4[32] = 0x06; // On battery (bit 4 = 0), level 6 -> 65%

        let p = parse_hid_report(ControllerKind::DualShock4, true, &ds4, 78)
            .expect("should parse DS4 BT 0x11");
        assert!(p.buttons.cross);
        assert!(p.buttons.dpad_right);
        assert!(p.buttons.options);
        assert!(p.buttons.ps);
        assert!(p.full_bt_report);
        assert_eq!(p.battery, Some((65, false, false, 6, 0x06)));

        // Charging via USB cable (bit 4 = 1), level 8 -> 80% charging
        ds4[32] = 0x18;
        let p_chg = parse_hid_report(ControllerKind::DualShock4, true, &ds4, 78).unwrap();
        assert_eq!(p_chg.battery, Some((80, true, false, 8, 0x18)));
    }
}
