//! Per-game Automatic Virtual Controller Input Translation (ViGEmBus).
//!
//! Enables seamless living-room controller compatibility across PC games on Windows:
//! - **Xbox-only games (`controller_support == "xbox"`)**: translates physical DualSense /
//!   DualSense Edge / DUALSHOCK 4 input at 500Hz into a kernel-level virtual wired **Xbox 360
//!   (XInput)** controller (with realtime rumble passthrough back to the physical Sony pad!).
//! - **DualShock / DualSense-only games (`controller_support == "playstation"`)**: translates
//!   physical Xbox Wireless Adapter / Bluetooth / USB input at 500Hz into a kernel-level virtual
//!   wired **DUALSHOCK 4** controller!
//! - **Both (`controller_support == "both"`)**: native pass-through with zero virtual overhead.
//!
//! Loopback Protection:
//! - Records the exact XInput user index of any spawned virtual Xbox 360 controller so PrimeStation's
//!   own XInput scanner NEVER reads or displays its own virtual pad.
//! - Signals when a virtual wired DUALSHOCK 4 (`054C:05C4`) is attached so PrimeStation's Sony HID
//!   scanner NEVER opens its own virtual DS4.

use crate::models::VirtualControllerDriverStatus;
use std::sync::atomic::{AtomicU8, Ordering};
use tauri::AppHandle;

#[cfg(target_os = "windows")]
use std::sync::{Arc, Mutex};
#[cfg(target_os = "windows")]
use tauri::Emitter;

#[cfg(target_os = "windows")]
const VIGEMBUS_DOWNLOAD_URL: &str =
    "https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe";

/// Live atomic translation mode indicator (`0 = none`, `1 = ps_to_xbox`, `2 = xbox_to_ps`).
static ACTIVE_TRANSLATION_MODE: AtomicU8 = AtomicU8::new(0);

pub fn current_active_mode() -> TranslationMode {
    TranslationMode::from_code(ACTIVE_TRANSLATION_MODE.load(Ordering::Relaxed))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationMode {
    None,
    PlayStationToXbox,
    XboxToPlayStation,
}

impl TranslationMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::PlayStationToXbox => "ps_to_xbox",
            Self::XboxToPlayStation => "xbox_to_ps",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "ps_to_xbox" | "playstation_to_xbox" | "xbox" => Self::PlayStationToXbox,
            "xbox_to_ps" | "xbox_to_playstation" | "playstation" => Self::XboxToPlayStation,
            _ => Self::None,
        }
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn to_code(self) -> u8 {
        match self {
            Self::None => 0,
            Self::PlayStationToXbox => 1,
            Self::XboxToPlayStation => 2,
        }
    }

    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::PlayStationToXbox,
            2 => Self::XboxToPlayStation,
            _ => Self::None,
        }
    }

    pub fn target_display_name(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::PlayStationToXbox => Some("Virtual Xbox 360 Controller (XInput)"),
            Self::XboxToPlayStation => Some("Virtual DUALSHOCK 4 Controller"),
        }
    }
}

/// Pure decision matrix determining whether a launched game needs virtual controller translation.
///
/// - If global translation is disabled OR game supports `"both"`, returns `TranslationMode::None`.
/// - If game is `"xbox"` (Xbox-only) AND `allow_ps_to_xbox` AND a Sony controller is connected,
///   returns `TranslationMode::PlayStationToXbox`.
/// - If game is `"playstation"` (DualShock/DualSense-only) AND `allow_xbox_to_ps` AND an Xbox
///   controller is connected, returns `TranslationMode::XboxToPlayStation`.
pub fn resolve_translation_mode(
    game_controller_support: &str,
    global_enabled: bool,
    allow_ps_to_xbox: bool,
    allow_xbox_to_ps: bool,
    has_sony_controller: bool,
    has_xbox_controller: bool,
) -> TranslationMode {
    if !global_enabled {
        return TranslationMode::None;
    }
    match game_controller_support.trim().to_ascii_lowercase().as_str() {
        "xbox" => {
            if allow_ps_to_xbox && has_sony_controller {
                TranslationMode::PlayStationToXbox
            } else {
                TranslationMode::None
            }
        }
        "playstation" => {
            if allow_xbox_to_ps && has_xbox_controller {
                TranslationMode::XboxToPlayStation
            } else {
                TranslationMode::None
            }
        }
        _ => TranslationMode::None,
    }
}

/// Canonical physical controller input frame used by both Sony->Xbox360 and Xbox->DS4 mappers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RawControllerInput {
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub south: bool, // PS Cross / Xbox A
    pub east: bool,  // PS Circle / Xbox B
    pub west: bool,  // PS Square / Xbox X
    pub north: bool, // PS Triangle / Xbox Y
    pub l1: bool,    // PS L1 / Xbox LB
    pub r1: bool,    // PS R1 / Xbox RB
    pub l2_digital: bool,
    pub r2_digital: bool,
    pub select: bool,   // PS Create/Share / Xbox View
    pub start: bool,    // PS Options / Xbox Menu
    pub l3: bool,       // LS click
    pub r3: bool,       // RS click
    pub touchpad: bool, // PS Touchpad click
    // Sony HID stick coordinates (0..=255, center 128, 0 = UP/LEFT, 255 = DOWN/RIGHT)
    pub lx_u8: u8,
    pub ly_u8: u8,
    pub rx_u8: u8,
    pub ry_u8: u8,
    // XInput stick coordinates (-32768..=32767, center 0, +32767 = UP/RIGHT)
    pub lx_i16: i16,
    pub ly_i16: i16,
    pub rx_i16: i16,
    pub ry_i16: i16,
    // Analog triggers (0..=255)
    pub l2: u8,
    pub r2: u8,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VirtualXbox360State {
    pub buttons_raw: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub thumb_lx: i16,
    pub thumb_ly: i16,
    pub thumb_rx: i16,
    pub thumb_ry: i16,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualDs4State {
    pub thumb_lx: u8,
    pub thumb_ly: u8,
    pub thumb_rx: u8,
    pub thumb_ry: u8,
    pub buttons: u16,
    pub special: u8,
    pub trigger_l: u8,
    pub trigger_r: u8,
}

impl Default for VirtualDs4State {
    fn default() -> Self {
        Self {
            thumb_lx: 0x80,
            thumb_ly: 0x80,
            thumb_rx: 0x80,
            thumb_ry: 0x80,
            buttons: 0x0008, // Neutral D-Pad hat
            special: 0,
            trigger_l: 0,
            trigger_r: 0,
        }
    }
}

/// Converts Sony HID stick byte (`0..=255`, `128 = center`, `0 = UP/LEFT`) to XInput `i16`
/// (`-32768..=32767`, `0 = center`, `+32767 = UP/RIGHT`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn hid_u8_to_xinput_axis(v: u8, invert_y: bool) -> i16 {
    let raw: i16 = if v == 128 {
        0
    } else if v == 0 {
        -32768
    } else if v == 255 {
        32767
    } else {
        (((v as f32 - 128.0) / 127.0) * 32767.0)
            .round()
            .clamp(-32768.0, 32767.0) as i16
    };
    if invert_y {
        if raw == -32768 {
            32767
        } else if raw == 32767 {
            -32768
        } else {
            -raw
        }
    } else {
        raw
    }
}

/// Converts XInput `i16` stick axis (`-32768..=32767`, `+32767 = UP/RIGHT`) to Sony DS4 HID byte
/// (`0..=255`, `128 = center`, `0 = UP/LEFT`, `255 = DOWN/RIGHT`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn xinput_axis_to_hid_u8(v: i16, invert_y: bool) -> u8 {
    let norm: i32 = if invert_y { -(v as i32) } else { v as i32 };
    ((norm + 32768) >> 8).clamp(0, 255) as u8
}

/// Encodes digital D-Pad booleans into the standard 4-bit Sony DS4 hat switch (`0..=8`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn dpad_to_ds4_hat(up: bool, down: bool, left: bool, right: bool) -> u16 {
    let u = up && !down;
    let d = down && !up;
    let l = left && !right;
    let r = right && !left;
    match (u, d, l, r) {
        (true, false, false, false) => 0, // North
        (true, false, false, true) => 1,  // North-East
        (false, false, false, true) => 2, // East
        (false, true, false, true) => 3,  // South-East
        (false, true, false, false) => 4, // South
        (false, true, true, false) => 5,  // South-West
        (false, false, true, false) => 6, // West
        (true, false, true, false) => 7,  // North-West
        _ => 8,                           // Neutral
    }
}

/// Maps physical Sony DualSense / DUALSHOCK 4 input into a standard Xbox 360 (XInput) report.
/// Intentionally keeps Xbox Guide unpressed so Windows Game Bar never interrupts PrimeStation's PS Overlay.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn map_sony_to_xbox360(input: &RawControllerInput) -> VirtualXbox360State {
    let mut b: u16 = 0;
    if input.dpad_up {
        b |= 0x0001; // UP
    }
    if input.dpad_down {
        b |= 0x0002; // DOWN
    }
    if input.dpad_left {
        b |= 0x0004; // LEFT
    }
    if input.dpad_right {
        b |= 0x0008; // RIGHT
    }
    if input.start {
        b |= 0x0010; // START (Options)
    }
    if input.select || input.touchpad {
        // Ergonomic living-room mapping: both Create/Share AND Touchpad Click act as Xbox Back/View!
        b |= 0x0020; // BACK
    }
    if input.l3 {
        b |= 0x0040; // LTHUMB
    }
    if input.r3 {
        b |= 0x0080; // RTHUMB
    }
    if input.l1 {
        b |= 0x0100; // LB
    }
    if input.r1 {
        b |= 0x0200; // RB
    }
    if input.south {
        b |= 0x1000; // A (Cross)
    }
    if input.east {
        b |= 0x2000; // B (Circle)
    }
    if input.west {
        b |= 0x4000; // X (Square)
    }
    if input.north {
        b |= 0x8000; // Y (Triangle)
    }

    VirtualXbox360State {
        buttons_raw: b,
        left_trigger: input.l2,
        right_trigger: input.r2,
        thumb_lx: hid_u8_to_xinput_axis(input.lx_u8, false),
        thumb_ly: hid_u8_to_xinput_axis(input.ly_u8, true),
        thumb_rx: hid_u8_to_xinput_axis(input.rx_u8, false),
        thumb_ry: hid_u8_to_xinput_axis(input.ry_u8, true),
    }
}

/// Maps physical Xbox (XInput) controller input into a standard Sony DUALSHOCK 4 HID report.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn map_xbox_to_ds4(input: &RawControllerInput) -> VirtualDs4State {
    let mut buttons: u16 =
        dpad_to_ds4_hat(input.dpad_up, input.dpad_down, input.dpad_left, input.dpad_right);

    if input.west {
        buttons |= 0x0010; // Square (Xbox X)
    }
    if input.south {
        buttons |= 0x0020; // Cross (Xbox A)
    }
    if input.east {
        buttons |= 0x0040; // Circle (Xbox B)
    }
    if input.north {
        buttons |= 0x0080; // Triangle (Xbox Y)
    }
    if input.l1 {
        buttons |= 0x0100; // L1 (Xbox LB)
    }
    if input.r1 {
        buttons |= 0x0200; // R1 (Xbox RB)
    }
    if input.l2_digital || input.l2 >= 30 {
        buttons |= 0x0400; // L2 digital (Xbox LT)
    }
    if input.r2_digital || input.r2 >= 30 {
        buttons |= 0x0800; // R2 digital (Xbox RT)
    }
    if input.select {
        buttons |= 0x1000; // Share (Xbox View)
    }
    if input.start {
        buttons |= 0x2000; // Options (Xbox Menu)
    }
    if input.l3 {
        buttons |= 0x4000; // L3 (Xbox LS)
    }
    if input.r3 {
        buttons |= 0x8000; // R3 (Xbox RS)
    }

    VirtualDs4State {
        thumb_lx: xinput_axis_to_hid_u8(input.lx_i16, false),
        thumb_ly: xinput_axis_to_hid_u8(input.ly_i16, true),
        thumb_rx: xinput_axis_to_hid_u8(input.rx_i16, false),
        thumb_ry: xinput_axis_to_hid_u8(input.ry_i16, true),
        buttons,
        special: 0,
        trigger_l: input.l2,
        trigger_r: input.r2,
    }
}

/// Checks whether the signed ViGEmBus kernel driver is installed and ready on Windows.
pub fn is_vigembus_installed() -> bool {
    #[cfg(target_os = "windows")]
    {
        if vigem_client::Client::connect().is_ok() {
            return true;
        }
        std::path::Path::new(r"C:\Windows\System32\drivers\ViGEmBus.sys").exists()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn get_driver_status() -> VirtualControllerDriverStatus {
    let mode = TranslationMode::from_code(ACTIVE_TRANSLATION_MODE.load(Ordering::Relaxed));
    VirtualControllerDriverStatus {
        installed: is_vigembus_installed(),
        supported: cfg!(target_os = "windows"),
        active_mode: mode.as_str().to_string(),
        target_name: mode.target_display_name().map(|s| s.to_string()),
    }
}

/// Downloads and silently installs/updates the official signed **ViGEmBus** kernel driver on Windows
/// (`ViGEmBus_*_x64_x86_arm64.exe /qn /norestart`), streaming progress events (`vigem-download-progress`).
pub async fn install_vigembus_driver(
    app: &AppHandle,
    custom_download_url: Option<&str>,
    force_update: bool,
) -> Result<String, String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, custom_download_url, force_update);
        Err("ViGEmBus virtual controller driver is only required on Windows.".into())
    }

    #[cfg(target_os = "windows")]
    {
        use futures_util::StreamExt;
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        if !force_update && is_vigembus_installed() && vigem_client::Client::connect().is_ok() {
            let _ = app.emit("vigem-install-finished", true);
            return Ok("ViGEmBus driver is already installed and ready.".into());
        }

        let download_url = custom_download_url
            .filter(|u| u.starts_with("https://"))
            .unwrap_or(VIGEMBUS_DOWNLOAD_URL);

        let _ = app.emit("vigem-download-progress", 2u8);
        crate::logger::info(
            "translator",
            &format!("Downloading ViGEmBus installer from {}...", download_url),
        );

        let client = reqwest::Client::builder()
            .user_agent("PrimeStation/1.0")
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .map_err(|e| format!("HTTP client error: {}", e))?;

        let resp = client
            .get(download_url)
            .send()
            .await
            .map_err(|e| format!("Failed to download ViGEmBus installer: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!(
                "ViGEmBus download failed (HTTP {})",
                resp.status().as_u16()
            ));
        }

        let total_len = resp.content_length().unwrap_or(0);
        let installer_path = std::env::temp_dir().join("PrimeStation_ViGEmBus_1.22.0.exe");
        let mut file = std::fs::File::create(&installer_path)
            .map_err(|e| format!("Could not create temp installer file: {}", e))?;

        let mut downloaded: u64 = 0;
        let mut last_pct: u8 = 2;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| format!("Download interrupted: {}", e))?;
            file.write_all(&bytes)
                .map_err(|e| format!("Write failed: {}", e))?;
            downloaded += bytes.len() as u64;
            if total_len > 0 {
                let pct = ((downloaded * 90) / total_len).clamp(2, 92) as u8;
                if pct >= last_pct + 2 {
                    last_pct = pct;
                    let _ = app.emit("vigem-download-progress", pct);
                }
            }
        }
        drop(file);
        let _ = app.emit("vigem-download-progress", 95u8);

        crate::logger::info(
            "translator",
            "Running ViGEmBus silent install (/exenoui /qn /norestart)...",
        );
        let path_for_run = installer_path.clone();
        let install_res = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let elevated = crate::system::is_process_elevated();

            let run_once = || -> Result<(), String> {
                if elevated {
                    let status = Command::new(&path_for_run)
                        .args(["/exenoui", "/qn", "/norestart"])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status()
                        .map_err(|e| format!("Failed to launch ViGEmBus installer: {}", e))?;
                    let code = status.code().unwrap_or(-1);
                    // 0 = Success, 3010 = Success (reboot not required for ViGEmBus)
                    if !status.success() && code != 3010 {
                        return Err(format!("ViGEmBus installer exited with code {}", code));
                    }
                } else {
                    let escaped = path_for_run.to_string_lossy().replace('\'', "''");
                    let ps = format!(
                        "$p = Start-Process -FilePath '{}' -ArgumentList '/exenoui','/qn','/norestart' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
                        escaped
                    );
                    let status = Command::new("powershell")
                        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status()
                        .map_err(|e| format!("Failed to run elevated ViGEmBus installer: {}", e))?;
                    let code = status.code().unwrap_or(-1);
                    if !status.success() && code != 3010 {
                        return Err(format!(
                            "Elevated ViGEmBus installer exited with code {}",
                            code
                        ));
                    }
                }
                Ok(())
            };

            run_once()?;

            // Official ViGEmBus v1.22.0 release notes warn that in-place upgrades over older
            // installs (e.g. 1.21.442) may require running the setup twice. If the driver
            // disappeared or registry version did not yet reach 1.22.0, run a 2nd pass once!
            if force_update
                && (!is_vigembus_installed()
                    || !crate::drivers::is_vigembus_package_version_at_least("1.22.0"))
            {
                crate::logger::info(
                    "translator",
                    "ViGEmBus in-place upgrade pass 1 did not finalize 1.22.0; running 2nd pass...",
                );
                let _ = run_once();
            }

            // Wait briefly for Windows PnP to start the ViGEmBus kernel service
            for _ in 0..10 {
                if vigem_client::Client::connect().is_ok() {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(350));
            }
            if is_vigembus_installed() {
                Ok(())
            } else {
                Err("ViGEmBus driver did not report ready after installation.".into())
            }
        })
        .await
        .map_err(|e| e.to_string())?;

        let _ = std::fs::remove_file(&installer_path);
        let _ = app.emit("vigem-download-progress", 100u8);
        let _ = app.emit("vigem-install-finished", install_res.is_ok());
        install_res?;

        crate::logger::info("translator", "ViGEmBus v1.22.0 installed and connected successfully!");
        Ok("ViGEmBus virtual controller driver installed and ready.".into())
    }
}

// =========================================================================
// LIVE VIRTUAL CONTROLLER BRIDGE (Windows ViGEmBus + macOS/Linux no-op stub)
// =========================================================================
#[cfg(target_os = "windows")]
enum ActiveVirtualTarget {
    Xbox360 {
        target: vigem_client::Xbox360Wired<vigem_client::Client>,
        xinput_index: Option<u32>,
        rumble_state: Arc<Mutex<(u8, u8)>>,
    },
    DualShock4 {
        target: vigem_client::DualShock4Wired<vigem_client::Client>,
    },
}

pub struct VirtualControllerBridge {
    mode: TranslationMode,
    rumble_passthrough: bool,
    #[cfg(target_os = "windows")]
    active: Option<ActiveVirtualTarget>,
}

impl Default for VirtualControllerBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualControllerBridge {
    pub fn new() -> Self {
        Self {
            mode: TranslationMode::None,
            rumble_passthrough: true,
            #[cfg(target_os = "windows")]
            active: None,
        }
    }

    pub fn mode(&self) -> TranslationMode {
        self.mode
    }

    pub fn is_active(&self) -> bool {
        self.mode != TranslationMode::None
    }

    pub fn rumble_passthrough(&self) -> bool {
        self.rumble_passthrough
    }

    /// Returns the XInput user index (0..=3) of our spawned virtual Xbox 360 controller so
    /// PrimeStation's own XInput scanner skips it completely (100% loopback protection!).
    pub fn ignored_xinput_index(&self) -> Option<u32> {
        #[cfg(target_os = "windows")]
        {
            if let Some(ActiveVirtualTarget::Xbox360 { xinput_index, .. }) = &self.active {
                return *xinput_index;
            }
        }
        None
    }

    /// Returns true while a virtual wired DUALSHOCK 4 (`054C:05C4`) is plugged in so PrimeStation's
    /// Sony HID discovery skips opening its own virtual DS4!
    pub fn suppresses_virtual_ds4(&self) -> bool {
        self.mode == TranslationMode::XboxToPlayStation
    }

    /// Starts (or switches to) the requested virtual controller target.
    pub fn start(
        &mut self,
        mode: TranslationMode,
        rumble_passthrough: bool,
        existing_xinput_mask: [bool; 4],
    ) -> Result<(), String> {
        self.stop();
        self.rumble_passthrough = rumble_passthrough;

        if mode == TranslationMode::None {
            return Ok(());
        }

        #[cfg(target_os = "windows")]
        {
            let client = vigem_client::Client::connect().map_err(|e| {
                format!(
                    "ViGEmBus driver unavailable ({:?}). Install ViGEmBus from Settings -> Controllers.",
                    e
                )
            })?;

            match mode {
                TranslationMode::PlayStationToXbox => {
                    let mut target =
                        vigem_client::Xbox360Wired::new(client, vigem_client::TargetId::XBOX360_WIRED);
                    target
                        .plugin()
                        .map_err(|e| format!("Failed to plug in virtual Xbox 360: {:?}", e))?;
                    target
                        .wait_ready()
                        .map_err(|e| format!("Virtual Xbox 360 not ready: {:?}", e))?;

                    // Query exact XInput slot so PrimeStation's XInput loop NEVER picks up our own virtual pad!
                    let mut xinput_idx = target.get_user_index().ok();
                    if xinput_idx.is_none() {
                        // Brief retry + fallback diff against previously connected physical XInput slots
                        std::thread::sleep(std::time::Duration::from_millis(80));
                        xinput_idx = target.get_user_index().ok().or_else(|| {
                            (0..4usize)
                                .find(|&i| !existing_xinput_mask[i])
                                .map(|i| i as u32)
                        });
                    }

                    // Register realtime game rumble notification callback (Xbox game -> physical Sony motors!)
                    let rumble_state = Arc::new(Mutex::new((0u8, 0u8)));
                    if rumble_passthrough {
                        if let Ok(req) = target.request_notification() {
                            let rs_clone = Arc::clone(&rumble_state);
                            let _ = req.spawn_thread(move |_, notif| {
                                if let Ok(mut g) = rs_clone.lock() {
                                    *g = (notif.large_motor, notif.small_motor);
                                }
                            });
                        }
                    }

                    // Initialize neutral state immediately
                    let _ = target.update(&vigem_client::XGamepad::default());

                    crate::logger::info(
                        "translator",
                        &format!(
                            "Virtual Xbox 360 Controller plugged in (XInput slot={:?}, rumble={})",
                            xinput_idx, rumble_passthrough
                        ),
                    );

                    self.active = Some(ActiveVirtualTarget::Xbox360 {
                        target,
                        xinput_index: xinput_idx,
                        rumble_state,
                    });
                    self.mode = TranslationMode::PlayStationToXbox;
                    ACTIVE_TRANSLATION_MODE.store(self.mode.to_code(), Ordering::Relaxed);
                }
                TranslationMode::XboxToPlayStation => {
                    let _ = existing_xinput_mask;
                    let mut target = vigem_client::DualShock4Wired::new(
                        client,
                        vigem_client::TargetId::DUALSHOCK4_WIRED,
                    );
                    target
                        .plugin()
                        .map_err(|e| format!("Failed to plug in virtual DUALSHOCK 4: {:?}", e))?;
                    target
                        .wait_ready()
                        .map_err(|e| format!("Virtual DUALSHOCK 4 not ready: {:?}", e))?;

                    let _ = target.update(&vigem_client::DS4Report::default());

                    crate::logger::info(
                        "translator",
                        "Virtual DUALSHOCK 4 Controller plugged in (VID 054C / PID 05C4)",
                    );

                    self.active = Some(ActiveVirtualTarget::DualShock4 { target });
                    self.mode = TranslationMode::XboxToPlayStation;
                    ACTIVE_TRANSLATION_MODE.store(self.mode.to_code(), Ordering::Relaxed);
                }
                TranslationMode::None => {}
            }
            Ok(())
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = existing_xinput_mask;
            self.mode = TranslationMode::None;
            ACTIVE_TRANSLATION_MODE.store(0, Ordering::Relaxed);
            Ok(())
        }
    }

    /// Unplugs any active virtual controller cleanly (also invoked automatically on Drop).
    pub fn stop(&mut self) {
        let was_active = self.mode != TranslationMode::None;
        #[cfg(target_os = "windows")]
        {
            if let Some(target) = self.active.take() {
                match target {
                    ActiveVirtualTarget::Xbox360 { mut target, .. } => {
                        let _ = target.update(&vigem_client::XGamepad::default());
                        let _ = target.unplug();
                    }
                    ActiveVirtualTarget::DualShock4 { mut target } => {
                        let _ = target.update(&vigem_client::DS4Report::default());
                        let _ = target.unplug();
                    }
                }
            }
        }
        self.mode = TranslationMode::None;
        ACTIVE_TRANSLATION_MODE.store(0, Ordering::Relaxed);
        if was_active {
            crate::logger::info("translator", "Virtual controller unplugged cleanly");
        }
    }

    /// Centers all axes & releases all buttons on the active virtual controller (used whenever
    /// PrimeStation's In-Game Overlay is open so overlay navigation never bleeds into the game!).
    pub fn send_neutral(&mut self) {
        #[cfg(target_os = "windows")]
        {
            match self.active.as_mut() {
                Some(ActiveVirtualTarget::Xbox360 { target, .. }) => {
                    let _ = target.update(&vigem_client::XGamepad::default());
                }
                Some(ActiveVirtualTarget::DualShock4 { target }) => {
                    let _ = target.update(&vigem_client::DS4Report::default());
                }
                None => {}
            }
        }
    }

    /// Submits a Sony DualSense / DUALSHOCK 4 input frame to the active virtual Xbox 360 controller.
    pub fn update_from_sony(&mut self, input: &RawControllerInput) {
        #[cfg(target_os = "windows")]
        {
            if let Some(ActiveVirtualTarget::Xbox360 { target, .. }) = self.active.as_mut() {
                let mapped = map_sony_to_xbox360(input);
                let gp = vigem_client::XGamepad {
                    buttons: vigem_client::XButtons(mapped.buttons_raw),
                    left_trigger: mapped.left_trigger,
                    right_trigger: mapped.right_trigger,
                    thumb_lx: mapped.thumb_lx,
                    thumb_ly: mapped.thumb_ly,
                    thumb_rx: mapped.thumb_rx,
                    thumb_ry: mapped.thumb_ry,
                };
                let _ = target.update(&gp);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = input;
        }
    }

    /// Submits an Xbox (XInput) input frame to the active virtual DUALSHOCK 4 controller.
    pub fn update_from_xbox(&mut self, input: &RawControllerInput) {
        #[cfg(target_os = "windows")]
        {
            if let Some(ActiveVirtualTarget::DualShock4 { target }) = self.active.as_mut() {
                let mapped = map_xbox_to_ds4(input);
                let report = vigem_client::DS4Report {
                    thumb_lx: mapped.thumb_lx,
                    thumb_ly: mapped.thumb_ly,
                    thumb_rx: mapped.thumb_rx,
                    thumb_ry: mapped.thumb_ry,
                    buttons: mapped.buttons,
                    special: mapped.special,
                    trigger_l: mapped.trigger_l,
                    trigger_r: mapped.trigger_r,
                };
                let _ = target.update(&report);
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = input;
        }
    }

    /// Reads the latest `(large_motor, small_motor)` rumble level requested by the running Xbox game
    /// so `dualsense.rs` can play it on the physical DualSense / DUALSHOCK 4!
    pub fn current_virtual_xbox_rumble(&self) -> (u8, u8) {
        if !self.rumble_passthrough {
            return (0, 0);
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(ActiveVirtualTarget::Xbox360 { rumble_state, .. }) = &self.active {
                return rumble_state.lock().map(|g| *g).unwrap_or((0, 0));
            }
        }
        (0, 0)
    }
}

impl Drop for VirtualControllerBridge {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_per_game_translation_matrix_accurately() {
        // Native ("both") games NEVER need translation regardless of connected controllers
        assert_eq!(
            resolve_translation_mode("both", true, true, true, true, true),
            TranslationMode::None
        );

        // Global master switch OFF disables all translation
        assert_eq!(
            resolve_translation_mode("xbox", false, true, true, true, false),
            TranslationMode::None
        );
        assert_eq!(
            resolve_translation_mode("playstation", false, true, true, false, true),
            TranslationMode::None
        );

        // Xbox-only game + DualSense/DS4 connected -> Virtual Xbox 360!
        assert_eq!(
            resolve_translation_mode("xbox", true, true, true, true, false),
            TranslationMode::PlayStationToXbox
        );
        // Xbox-only game + direction disabled -> None
        assert_eq!(
            resolve_translation_mode("xbox", true, false, true, true, false),
            TranslationMode::None
        );
        // Xbox-only game + only Xbox pad connected -> None (no Sony pad to translate!)
        assert_eq!(
            resolve_translation_mode("xbox", true, true, true, false, true),
            TranslationMode::None
        );

        // PlayStation-only game + Xbox controller connected -> Virtual DUALSHOCK 4!
        assert_eq!(
            resolve_translation_mode("playstation", true, true, true, false, true),
            TranslationMode::XboxToPlayStation
        );
        // PlayStation-only game + direction disabled -> None
        assert_eq!(
            resolve_translation_mode("playstation", true, true, false, false, true),
            TranslationMode::None
        );
        // PlayStation-only game + only Sony pad connected -> None
        assert_eq!(
            resolve_translation_mode("playstation", true, true, true, true, false),
            TranslationMode::None
        );
    }

    #[test]
    fn maps_sony_dualsense_to_xbox360_with_correct_axes_and_buttons() {
        let input = RawControllerInput {
            dpad_up: true,
            south: true,    // Cross -> A (0x1000)
            west: true,     // Square -> X (0x4000)
            l1: true,       // L1 -> LB (0x0100)
            start: true,    // Options -> START (0x0010)
            touchpad: true, // Touchpad click -> BACK (0x0020)
            lx_u8: 0,       // Full Left -> -32768
            ly_u8: 0,       // HID Up -> XInput +32767 (inverted Y!)
            rx_u8: 255,     // Full Right -> +32767
            ry_u8: 255,     // HID Down -> XInput -32768 (inverted Y!)
            l2: 200,
            r2: 255,
            ..Default::default()
        };

        let x = map_sony_to_xbox360(&input);
        assert_eq!(
            x.buttons_raw,
            0x0001 | 0x1000 | 0x4000 | 0x0100 | 0x0010 | 0x0020
        );
        assert_eq!(x.thumb_lx, -32768);
        assert_eq!(x.thumb_ly, 32767);
        assert_eq!(x.thumb_rx, 32767);
        assert_eq!(x.thumb_ry, -32768);
        assert_eq!(x.left_trigger, 200);
        assert_eq!(x.right_trigger, 255);

        // Centered sticks map to exact 0
        let centered = RawControllerInput {
            lx_u8: 128,
            ly_u8: 128,
            rx_u8: 128,
            ry_u8: 128,
            ..Default::default()
        };
        let xc = map_sony_to_xbox360(&centered);
        assert_eq!(xc.thumb_lx, 0);
        assert_eq!(xc.thumb_ly, 0);
        assert_eq!(xc.thumb_rx, 0);
        assert_eq!(xc.thumb_ry, 0);
    }

    #[test]
    fn maps_xbox_to_ds4_with_hat_and_inverted_y() {
        let input = RawControllerInput {
            dpad_up: true,
            dpad_right: true, // NE = hat 1
            south: true,      // A -> Cross (0x0020)
            east: true,       // B -> Circle (0x0040)
            r1: true,         // RB -> R1 (0x0200)
            select: true,     // View -> Share (0x1000)
            start: true,      // Menu -> Options (0x2000)
            lx_i16: -32768,   // Left -> 0
            ly_i16: 32767,    // XInput Up -> DS4 HID 0
            rx_i16: 0,        // Center -> 128
            ry_i16: -32768,   // XInput Down -> DS4 HID 255
            l2: 180,          // Also sets L2 digital 0x0400
            r2: 0,
            ..Default::default()
        };

        let ds4 = map_xbox_to_ds4(&input);
        assert_eq!(ds4.buttons & 0x000F, 1); // NE hat
        assert_eq!(
            ds4.buttons,
            1 | 0x0020 | 0x0040 | 0x0200 | 0x0400 | 0x1000 | 0x2000
        );
        assert_eq!(ds4.thumb_lx, 0);
        assert_eq!(ds4.thumb_ly, 0);
        assert_eq!(ds4.thumb_rx, 128);
        assert_eq!(ds4.thumb_ry, 255);
        assert_eq!(ds4.trigger_l, 180);
        assert_eq!(ds4.trigger_r, 0);

        // Neutral D-Pad maps to hat = 8
        let neutral = map_xbox_to_ds4(&RawControllerInput::default());
        assert_eq!(neutral.buttons, 0x0008);
        assert_eq!(neutral.thumb_lx, 128);
        assert_eq!(neutral.thumb_ly, 128);
    }
}
