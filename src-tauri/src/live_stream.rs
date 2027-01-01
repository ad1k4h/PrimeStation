//! Ultra-Low / Near-Zero Latency LAN Live Screen Streaming (H.264 / H.265 fMP4 via NVENC/AMF/QSV/CPU)
//! + Full Remote Control Bridge:
//!   - Mouse (1:1 absolute cursor + FPS Pointer Lock relative deltas + all buttons + wheel)
//!   - Keyboard (full Win32 hardware scan-code SendInput — works in desktop, PrimeStation UI & DirectInput games!)
//!   - Gamepad (Browser XInput / DualSense Gamepad API -> PrimeStation UI & Windows ViGEmBus!)

use crate::models::{DualSenseButtonEvent, WebPortalSettings};
use serde::Deserialize;
use std::collections::HashSet;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(target_os = "windows")]
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RemoteGamepadFrame {
    pub connected: bool,
    /// "xbox" | "dualsense" | "gamepad"
    pub kind: String,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub l2: f32,
    pub r2: f32,
    pub south: bool,
    pub east: bool,
    pub west: bool,
    pub north: bool,
    pub l1: bool,
    pub r1: bool,
    pub select: bool,
    pub start: bool,
    pub l3: bool,
    pub r3: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub home: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RemoteInputEvent {
    /// Absolute normalized desktop cursor position `[0.0 ..= 1.0]`
    Move { x: f32, y: f32 },
    /// Relative mouse delta (used for FPS Pointer Lock mode)
    Rel { dx: i32, dy: i32 },
    /// Mouse button down/up: 0=left, 1=middle, 2=right, 3=x1, 4=x2
    Mousedown { button: u8 },
    Mouseup { button: u8 },
    /// Mouse wheel scroll (pixels/notches)
    Wheel { dx: i32, dy: i32 },
    /// Keyboard event by DOM `KeyboardEvent.code` (e.g. "KeyW", "Space", "Escape", "ArrowUp")
    Keydown { code: String },
    Keyup { code: String },
    /// Safety release of all held keys & mouse buttons (sent on blur/disconnect)
    ReleaseAll,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum RemoteInputPayload {
    Batch { events: Vec<RemoteInputEvent> },
    Single(RemoteInputEvent),
}

#[derive(Default)]
struct MenuEdgeState {
    prev: RemoteGamepadFrame,
    last_stick_nav: Option<Instant>,
}

#[derive(Default)]
struct HeldInputState {
    keys: HashSet<String>,
    buttons: HashSet<u8>,
}

#[cfg(target_os = "windows")]
struct RemoteVigemHolder {
    target: vigem_client::Xbox360Wired<vigem_client::Client>,
    last_packet: Instant,
}

#[cfg(target_os = "windows")]
impl Drop for RemoteVigemHolder {
    fn drop(&mut self) {
        let _ = self.target.update(&vigem_client::XGamepad::default());
        let _ = self.target.unplug();
    }
}

pub struct LiveStreamManager {
    active_gen: AtomicU64,
    active_pid: Mutex<Option<u32>>,
    menu_edge: Mutex<MenuEdgeState>,
    held_input: Mutex<HeldInputState>,
    last_gamepad_ms: AtomicU64,
    last_gamepad_kind: Mutex<String>,
    #[cfg(target_os = "windows")]
    vigem: Arc<Mutex<Option<RemoteVigemHolder>>>,
}

impl LiveStreamManager {
    pub fn new() -> Self {
        let mgr = Self {
            active_gen: AtomicU64::new(0),
            active_pid: Mutex::new(None),
            menu_edge: Mutex::new(MenuEdgeState::default()),
            held_input: Mutex::new(HeldInputState::default()),
            last_gamepad_ms: AtomicU64::new(0),
            last_gamepad_kind: Mutex::new(String::new()),
            #[cfg(target_os = "windows")]
            vigem: Arc::new(Mutex::new(None)),
        };

        // Windows inactivity watchdog: unplug remote virtual controller after 6s of silence!
        #[cfg(target_os = "windows")]
        {
            let v_arc = Arc::clone(&mgr.vigem);
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(2));
                if let Ok(mut lock) = v_arc.lock() {
                    if let Some(ref h) = *lock {
                        if h.last_packet.elapsed() >= Duration::from_secs(6) {
                            crate::logger::info(
                                "live_stream",
                                "Remote gamepad idle — unplugging virtual Xbox 360 controller",
                            );
                            *lock = None;
                        }
                    }
                }
            });
        }

        mgr
    }

    /// Stops any active FFmpeg stream immediately and releases any remote virtual controller / held keys.
    pub fn stop_stream(&self) {
        self.active_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut pid_lock) = self.active_pid.lock() {
            if let Some(pid) = pid_lock.take() {
                kill_pid(pid);
            }
        }
        self.release_all_inputs();
        #[cfg(target_os = "windows")]
        if let Ok(mut v) = self.vigem.lock() {
            *v = None;
        }
    }

    pub fn current_generation(&self) -> u64 {
        self.active_gen.load(Ordering::SeqCst)
    }

    pub fn is_streaming(&self) -> bool {
        self.active_pid
            .lock()
            .map(|p| p.is_some())
            .unwrap_or(false)
    }

    pub fn remote_gamepad_active(&self) -> (bool, String) {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let last = self.last_gamepad_ms.load(Ordering::Relaxed);
        let active = now_ms.saturating_sub(last) < 4000;
        let kind = self
            .last_gamepad_kind
            .lock()
            .map(|k| k.clone())
            .unwrap_or_default();
        (active, kind)
    }

    /// Spawns a near-zero-latency FFmpeg per-frame fragmented-MP4 (`frag_every_frame` + `flush_packets 1`)
    /// live capture process matching `cfg`. Kills any previous stream first to protect game FPS.
    pub fn spawn_live_fmp4(
        &self,
        cfg: &WebPortalSettings,
        gpu_vendor_hint: Option<&str>,
    ) -> Result<(Child, u64), String> {
        let ffmpeg = crate::capture::find_ffmpeg_binary().ok_or_else(|| {
            "FFmpeg not installed — install FFmpeg in Settings → Capture".to_string()
        })?;

        self.stop_stream();
        let gen = self.active_gen.fetch_add(1, Ordering::SeqCst) + 1;

        let fps = cfg.stream_fps.clamp(24, 120);
        let gop = (fps / 2).clamp(15, 60);
        let bitrate_kbps = ((cfg.stream_bitrate_mbps.clamp(2.0, 50.0)) * 1000.0) as u32;
        let buf_kbps = (bitrate_kbps / 4).max(500);
        let is_hevc = cfg.stream_codec.eq_ignore_ascii_case("h265")
            || cfg.stream_codec.eq_ignore_ascii_case("hevc");
        let is_source = cfg.stream_mode.eq_ignore_ascii_case("source")
            || cfg.stream_resolution.eq_ignore_ascii_case("source");

        let scale_filter = if is_source {
            None
        } else {
            match cfg.stream_resolution.as_str() {
                "720p" => Some("scale=1280:720:flags=fast_bilinear"),
                "1440p" => Some("scale=2560:1440:flags=fast_bilinear"),
                _ => Some("scale=1920:1080:flags=fast_bilinear"),
            }
        };

        let vendor = gpu_vendor_hint.unwrap_or("").to_lowercase();
        let encoder = pick_stream_encoder(is_hevc, &vendor);

        let mut cmd = Command::new(&ffmpeg);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-probesize",
            "32",
            "-analyzeduration",
            "0",
            "-fflags",
            "+nobuffer+flush_packets",
            "-flags",
            "low_delay",
        ]);

        #[cfg(target_os = "windows")]
        {
            cmd.args([
                "-f",
                "gdigrab",
                "-framerate",
                &fps.to_string(),
                "-draw_mouse",
                "1",
                "-i",
                "desktop",
            ]);
        }
        #[cfg(target_os = "macos")]
        {
            cmd.args([
                "-f",
                "avfoundation",
                "-framerate",
                &fps.to_string(),
                "-capture_cursor",
                "1",
                "-i",
                "1:none",
            ]);
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            cmd.args([
                "-f",
                "x11grab",
                "-framerate",
                &fps.to_string(),
                "-i",
                ":0.0",
            ]);
        }

        if let Some(vf) = scale_filter {
            cmd.args(["-vf", &format!("{},format=yuv420p", vf)]);
        } else {
            cmd.args(["-vf", "format=yuv420p"]);
        }

        cmd.args(["-c:v", encoder]);
        match encoder {
            "h264_nvenc" | "hevc_nvenc" => {
                cmd.args([
                    "-preset",
                    "p1",
                    "-tune",
                    "ull",
                    "-zerolatency",
                    "1",
                    "-delay",
                    "0",
                    "-rc-lookahead",
                    "0",
                    "-spatial-aq",
                    "0",
                    "-temporal-aq",
                    "0",
                    "-rc",
                    "cbr",
                    "-b:v",
                    &format!("{}k", bitrate_kbps),
                    "-maxrate",
                    &format!("{}k", bitrate_kbps),
                    "-bufsize",
                    &format!("{}k", buf_kbps),
                ]);
                if encoder == "hevc_nvenc" {
                    cmd.args(["-tag:v", "hvc1"]);
                }
            }
            "h264_amf" | "hevc_amf" => {
                cmd.args([
                    "-usage",
                    "ultralowlatency",
                    "-rc",
                    "cbr",
                    "-b:v",
                    &format!("{}k", bitrate_kbps),
                    "-maxrate",
                    &format!("{}k", bitrate_kbps),
                    "-bufsize",
                    &format!("{}k", buf_kbps),
                ]);
                if encoder == "hevc_amf" {
                    cmd.args(["-tag:v", "hvc1"]);
                }
            }
            "h264_qsv" | "hevc_qsv" => {
                cmd.args([
                    "-preset",
                    "veryfast",
                    "-low_delay_brc",
                    "1",
                    "-async_depth",
                    "1",
                    "-b:v",
                    &format!("{}k", bitrate_kbps),
                ]);
                if encoder == "hevc_qsv" {
                    cmd.args(["-tag:v", "hvc1"]);
                }
            }
            "libx265" => {
                cmd.args([
                    "-preset",
                    "ultrafast",
                    "-tune",
                    "zerolatency",
                    "-x265-params",
                    "lookahead-slices=0:rc-lookahead=0:bframes=0",
                    "-tag:v",
                    "hvc1",
                    "-b:v",
                    &format!("{}k", bitrate_kbps),
                ]);
            }
            _ => {
                cmd.args([
                    "-preset",
                    "ultrafast",
                    "-tune",
                    "zerolatency",
                    "-profile:v",
                    "baseline",
                    "-x264-params",
                    "sliced-threads=1:rc-lookahead=0:sync-lookahead=0",
                    "-b:v",
                    &format!("{}k", bitrate_kbps),
                    "-maxrate",
                    &format!("{}k", bitrate_kbps),
                    "-bufsize",
                    &format!("{}k", buf_kbps),
                ]);
            }
        }

        // CRITICAL FOR ZERO LATENCY: `frag_every_frame` + `-flush_packets 1` flushes EVERY SINGLE
        // frame as its own micro-moof immediately to TCP instead of buffering an entire GOP!
        cmd.args([
            "-g",
            &gop.to_string(),
            "-keyint_min",
            &gop.to_string(),
            "-bf",
            "0",
            "-an",
            "-flush_packets",
            "1",
            "-f",
            "mp4",
            "-movflags",
            "frag_every_frame+empty_moov+default_base_moof+omit_tfhd_offset",
            "pipe:1",
        ]);

        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to start live stream encoder ({encoder}): {e}"))?;
        let pid = child.id();
        if let Ok(mut lock) = self.active_pid.lock() {
            *lock = Some(pid);
        }
        crate::logger::info(
            "live_stream",
            &format!(
                "Started ULL live stream: mode={} codec={} encoder={} res={} {}fps {}Mbps (pid={})",
                cfg.stream_mode,
                cfg.stream_codec,
                encoder,
                cfg.stream_resolution,
                fps,
                cfg.stream_bitrate_mbps,
                pid
            ),
        );
        Ok((child, gen))
    }

    pub fn clear_pid_if_matches(&self, pid: u32) {
        if let Ok(mut lock) = self.active_pid.lock() {
            if *lock == Some(pid) {
                *lock = None;
            }
        }
    }

    /// Processes a batch of remote Mouse & Keyboard input events from the Web Companion!
    pub fn apply_remote_inputs(&self, payload: RemoteInputPayload) {
        match payload {
            RemoteInputPayload::Batch { events } => {
                for ev in events {
                    self.apply_remote_input(ev);
                }
            }
            RemoteInputPayload::Single(ev) => self.apply_remote_input(ev),
        }
    }

    pub fn apply_remote_input(&self, ev: RemoteInputEvent) {
        match ev {
            RemoteInputEvent::Move { x, y } => {
                win_input::mouse_move_norm(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
            }
            RemoteInputEvent::Rel { dx, dy } => {
                win_input::mouse_move_rel(dx.clamp(-1500, 1500), dy.clamp(-1500, 1500));
            }
            RemoteInputEvent::Mousedown { button } => {
                if let Ok(mut h) = self.held_input.lock() {
                    h.buttons.insert(button);
                }
                win_input::mouse_button(button, true);
            }
            RemoteInputEvent::Mouseup { button } => {
                if let Ok(mut h) = self.held_input.lock() {
                    h.buttons.remove(&button);
                }
                win_input::mouse_button(button, false);
            }
            RemoteInputEvent::Wheel { dx, dy } => {
                win_input::mouse_wheel(dx, dy);
            }
            RemoteInputEvent::Keydown { code } => {
                if let Ok(mut h) = self.held_input.lock() {
                    h.keys.insert(code.clone());
                }
                win_input::key_event(&code, true);
            }
            RemoteInputEvent::Keyup { code } => {
                if let Ok(mut h) = self.held_input.lock() {
                    h.keys.remove(&code);
                }
                win_input::key_event(&code, false);
            }
            RemoteInputEvent::ReleaseAll => {
                self.release_all_inputs();
            }
        }
    }

    pub fn release_all_inputs(&self) {
        let (keys, buttons): (Vec<String>, Vec<u8>) = match self.held_input.lock() {
            Ok(mut h) => (h.keys.drain().collect(), h.buttons.drain().collect()),
            Err(_) => return,
        };
        for k in keys {
            win_input::key_event(&k, false);
        }
        for b in buttons {
            win_input::mouse_button(b, false);
        }
    }

    /// Processes an incoming 60Hz remote gamepad frame from the Web Companion browser:
    /// - When a game is running (and overlay is closed): feeds directly into a kernel-level
    ///   ViGEmBus virtual Xbox 360 controller on Windows so the remote DualSense/Xbox pad controls the game!
    /// - When PrimeStation menus or overlay are active: emits edge-triggered `dualsense-button`
    ///   events so the remote controller navigates the entire PrimeStation console UI smoothly!
    pub fn apply_remote_gamepad(
        &self,
        app: &AppHandle,
        frame: &RemoteGamepadFrame,
        in_game_locked: bool,
    ) {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        if frame.connected {
            self.last_gamepad_ms.store(now_ms, Ordering::Relaxed);
            if let Ok(mut k) = self.last_gamepad_kind.lock() {
                *k = if frame.kind.is_empty() {
                    "gamepad".to_string()
                } else {
                    frame.kind.clone()
                };
            }
        }

        #[cfg(target_os = "windows")]
        if in_game_locked {
            self.update_remote_vigem(frame);
        }

        if let Ok(mut edge) = self.menu_edge.lock() {
            let p = &edge.prev;
            let emit_btn = |name: &str| {
                let _ = app.emit(
                    "dualsense-button",
                    DualSenseButtonEvent {
                        button: name.to_string(),
                        pressed: true,
                    },
                );
            };
            if frame.home && !p.home {
                emit_btn("ps");
            }
            if !in_game_locked {
                if frame.south && !p.south { emit_btn("cross"); }
                if frame.east && !p.east { emit_btn("circle"); }
                if frame.west && !p.west { emit_btn("square"); }
                if frame.north && !p.north { emit_btn("triangle"); }
                if frame.l1 && !p.l1 { emit_btn("l1"); }
                if frame.r1 && !p.r1 { emit_btn("r1"); }
                if frame.start && !p.start { emit_btn("options"); }
                if frame.select && !p.select { emit_btn("create"); }
                if frame.up && !p.up { emit_btn("up"); }
                if frame.down && !p.down { emit_btn("down"); }
                if frame.left && !p.left { emit_btn("left"); }
                if frame.right && !p.right { emit_btn("right"); }

                let can_nav = edge
                    .last_stick_nav
                    .map(|t| t.elapsed() >= Duration::from_millis(180))
                    .unwrap_or(true);
                if can_nav {
                    if frame.ly < -0.62 {
                        emit_btn("up");
                        edge.last_stick_nav = Some(Instant::now());
                    } else if frame.ly > 0.62 {
                        emit_btn("down");
                        edge.last_stick_nav = Some(Instant::now());
                    } else if frame.lx < -0.62 {
                        emit_btn("left");
                        edge.last_stick_nav = Some(Instant::now());
                    } else if frame.lx > 0.62 {
                        emit_btn("right");
                        edge.last_stick_nav = Some(Instant::now());
                    }
                }
            }
            edge.prev = frame.clone();
        }
    }

    #[cfg(target_os = "windows")]
    fn update_remote_vigem(&self, f: &RemoteGamepadFrame) {
        let Ok(mut lock) = self.vigem.lock() else { return };
        if !f.connected {
            *lock = None;
            return;
        }
        if lock.is_none() {
            if let Ok(client) = vigem_client::Client::connect() {
                let mut target = vigem_client::Xbox360Wired::new(
                    client,
                    vigem_client::TargetId::XBOX360_WIRED,
                );
                if target.plugin().is_ok() {
                    let _ = target.wait_ready();
                    let _ = target.update(&vigem_client::XGamepad::default());
                    crate::logger::info(
                        "live_stream",
                        "Plugged in remote Web Companion virtual Xbox 360 controller",
                    );
                    *lock = Some(RemoteVigemHolder {
                        target,
                        last_packet: Instant::now(),
                    });
                }
            }
        }
        if let Some(ref mut holder) = *lock {
            holder.last_packet = Instant::now();
            let mut b: u16 = 0;
            if f.up { b |= 0x0001; }
            if f.down { b |= 0x0002; }
            if f.left { b |= 0x0004; }
            if f.right { b |= 0x0008; }
            if f.start { b |= 0x0010; }
            if f.select { b |= 0x0020; }
            if f.l3 { b |= 0x0040; }
            if f.r3 { b |= 0x0080; }
            if f.l1 { b |= 0x0100; }
            if f.r1 { b |= 0x0200; }
            if f.south { b |= 0x1000; }
            if f.east { b |= 0x2000; }
            if f.west { b |= 0x4000; }
            if f.north { b |= 0x8000; }
            let to_i16 = |v: f32, inv: bool| -> i16 {
                let c = (if inv { -v } else { v }).clamp(-1.0, 1.0);
                (c * 32767.0) as i16
            };
            let gp = vigem_client::XGamepad {
                buttons: vigem_client::XButtons(b),
                left_trigger: (f.l2.clamp(0.0, 1.0) * 255.0) as u8,
                right_trigger: (f.r2.clamp(0.0, 1.0) * 255.0) as u8,
                thumb_lx: to_i16(f.lx, false),
                thumb_ly: to_i16(f.ly, true),
                thumb_rx: to_i16(f.rx, false),
                thumb_ry: to_i16(f.ry, true),
            };
            let _ = holder.target.update(&gp);
        }
    }
}

fn pick_stream_encoder(is_hevc: bool, vendor_low: &str) -> &'static str {
    #[cfg(target_os = "windows")]
    {
        if vendor_low.contains("nvidia") {
            return if is_hevc { "hevc_nvenc" } else { "h264_nvenc" };
        }
        if vendor_low.contains("amd") || vendor_low.contains("radeon") {
            return if is_hevc { "hevc_amf" } else { "h264_amf" };
        }
        if vendor_low.contains("intel") {
            return if is_hevc { "hevc_qsv" } else { "h264_qsv" };
        }
    }
    let _ = vendor_low;
    if is_hevc { "libx265" } else { "libx264" }
}

fn kill_pid(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .output();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
    }
}

// =========================================================================
// WINDOWS WIN32 HARDWARE-SCANCODE KEYBOARD + MOUSE SENDINPUT ENGINE
// =========================================================================
#[cfg(target_os = "windows")]
mod win_input {
    const INPUT_MOUSE: u32 = 0;
    const INPUT_KEYBOARD: u32 = 1;

    const MOUSEEVENTF_MOVE: u32 = 0x0001;
    const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    const MOUSEEVENTF_XDOWN: u32 = 0x0080;
    const MOUSEEVENTF_XUP: u32 = 0x0100;
    const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    const MOUSEEVENTF_HWHEEL: u32 = 0x1000;
    const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
    const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;

    const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_SCANCODE: u32 = 0x0008;

    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;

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
        fn GetSystemMetrics(nIndex: i32) -> i32;
        fn MapVirtualKeyW(uCode: u32, uMapType: u32) -> u32;
        fn SendInput(cInputs: u32, pInputs: *const INPUT, cbSize: i32) -> u32;
    }

    fn send_mi(dx: i32, dy: i32, mouse_data: u32, dw_flags: u32) {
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
        unsafe {
            let _ = SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn mouse_move_norm(nx: f32, ny: f32) {
        unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(1);
            let sh = GetSystemMetrics(SM_CYSCREEN).max(1);
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(sw);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(sh);
            let px = (nx * (sw - 1) as f32).round() as i32;
            let py = (ny * (sh - 1) as f32).round() as i32;
            let (ax, ay) = crate::dualsense::virtual_desk_pixel_to_abs(px, py, vx, vy, vw, vh);
            send_mi(ax, ay, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK);
        }
    }

    pub fn mouse_move_rel(dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        send_mi(dx, dy, 0, MOUSEEVENTF_MOVE);
    }

    pub fn mouse_button(btn: u8, down: bool) {
        let (flags, data) = match (btn, down) {
            (0, true) => (MOUSEEVENTF_LEFTDOWN, 0),
            (0, false) => (MOUSEEVENTF_LEFTUP, 0),
            (1, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            (1, false) => (MOUSEEVENTF_MIDDLEUP, 0),
            (2, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
            (2, false) => (MOUSEEVENTF_RIGHTUP, 0),
            (3, true) => (MOUSEEVENTF_XDOWN, 1),
            (3, false) => (MOUSEEVENTF_XUP, 1),
            (4, true) => (MOUSEEVENTF_XDOWN, 2),
            (4, false) => (MOUSEEVENTF_XUP, 2),
            _ => return,
        };
        send_mi(0, 0, data, flags);
    }

    pub fn mouse_wheel(dx: i32, dy: i32) {
        if dy != 0 {
            // Browser deltaY > 0 scrolls DOWN; Win32 positive WHEEL_DELTA scrolls UP
            let delta = (-dy).clamp(-600, 600);
            send_mi(0, 0, delta as u32, MOUSEEVENTF_WHEEL);
        }
        if dx != 0 {
            let delta = dx.clamp(-600, 600);
            send_mi(0, 0, delta as u32, MOUSEEVENTF_HWHEEL);
        }
    }

    /// Maps browser `KeyboardEvent.code` -> `(Win32 VK, is_extended)`
    fn dom_code_to_vk(code: &str) -> Option<(u16, bool)> {
        let b = code.as_bytes();
        if b.len() == 4 && code.starts_with("Key") {
            let c = b[3];
            if c.is_ascii_uppercase() {
                return Some((c as u16, false));
            }
        }
        if b.len() == 6 && code.starts_with("Digit") {
            let c = b[5];
            if c.is_ascii_digit() {
                return Some((c as u16, false));
            }
        }
        match code {
            "Backspace" => Some((0x08, false)),
            "Tab" => Some((0x09, false)),
            "Enter" => Some((0x0D, false)),
            "NumpadEnter" => Some((0x0D, true)),
            "ShiftLeft" => Some((0xA0, false)),
            "ShiftRight" => Some((0xA1, true)),
            "ControlLeft" => Some((0xA2, false)),
            "ControlRight" => Some((0xA3, true)),
            "AltLeft" => Some((0xA4, false)),
            "AltRight" => Some((0xA5, true)),
            "Pause" => Some((0x13, false)),
            "CapsLock" => Some((0x14, false)),
            "Escape" => Some((0x1B, false)),
            "Space" => Some((0x20, false)),
            "PageUp" => Some((0x21, true)),
            "PageDown" => Some((0x22, true)),
            "End" => Some((0x23, true)),
            "Home" => Some((0x24, true)),
            "ArrowLeft" => Some((0x25, true)),
            "ArrowUp" => Some((0x26, true)),
            "ArrowRight" => Some((0x27, true)),
            "ArrowDown" => Some((0x28, true)),
            "PrintScreen" => Some((0x2C, true)),
            "Insert" => Some((0x2D, true)),
            "Delete" => Some((0x2E, true)),
            "MetaLeft" => Some((0x5B, true)),
            "MetaRight" => Some((0x5C, true)),
            "ContextMenu" => Some((0x5D, true)),
            "Numpad0" => Some((0x60, false)),
            "Numpad1" => Some((0x61, false)),
            "Numpad2" => Some((0x62, false)),
            "Numpad3" => Some((0x63, false)),
            "Numpad4" => Some((0x64, false)),
            "Numpad5" => Some((0x65, false)),
            "Numpad6" => Some((0x66, false)),
            "Numpad7" => Some((0x67, false)),
            "Numpad8" => Some((0x68, false)),
            "Numpad9" => Some((0x69, false)),
            "NumpadMultiply" => Some((0x6A, false)),
            "NumpadAdd" => Some((0x6B, false)),
            "NumpadSubtract" => Some((0x6D, false)),
            "NumpadDecimal" => Some((0x6E, false)),
            "NumpadDivide" => Some((0x6F, true)),
            "F1" => Some((0x70, false)),
            "F2" => Some((0x71, false)),
            "F3" => Some((0x72, false)),
            "F4" => Some((0x73, false)),
            "F5" => Some((0x74, false)),
            "F6" => Some((0x75, false)),
            "F7" => Some((0x76, false)),
            "F8" => Some((0x77, false)),
            "F9" => Some((0x78, false)),
            "F10" => Some((0x79, false)),
            "F11" => Some((0x7A, false)),
            "F12" => Some((0x7B, false)),
            "NumLock" => Some((0x90, true)),
            "ScrollLock" => Some((0x91, false)),
            "Semicolon" => Some((0xBA, false)),
            "Equal" => Some((0xBB, false)),
            "Comma" => Some((0xBC, false)),
            "Minus" => Some((0xBD, false)),
            "Period" => Some((0xBE, false)),
            "Slash" => Some((0xBF, false)),
            "Backquote" => Some((0xC0, false)),
            "BracketLeft" => Some((0xDB, false)),
            "Backslash" => Some((0xDC, false)),
            "BracketRight" => Some((0xDD, false)),
            "Quote" => Some((0xDE, false)),
            "IntlBackslash" => Some((0xE2, false)),
            _ => None,
        }
    }

    pub fn key_event(code: &str, down: bool) {
        let Some((vk, extended)) = dom_code_to_vk(code) else { return };
        let scan = unsafe { MapVirtualKeyW(vk as u32, 0) as u16 };
        let mut flags = if scan != 0 { KEYEVENTF_SCANCODE } else { 0 };
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if !down {
            flags |= KEYEVENTF_KEYUP;
        }
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            u: INPUT_UNION {
                ki: KEYBDINPUT {
                    w_vk: if scan != 0 { 0 } else { vk },
                    w_scan: scan,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        };
        unsafe {
            let _ = SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_input {
    pub fn mouse_move_norm(_nx: f32, _ny: f32) {}
    pub fn mouse_move_rel(_dx: i32, _dy: i32) {}
    pub fn mouse_button(_btn: u8, _down: bool) {}
    pub fn mouse_wheel(_dx: i32, _dy: i32) {}
    pub fn key_event(_code: &str, _down: bool) {}
}
