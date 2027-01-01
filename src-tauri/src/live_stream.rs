//! OBS/ShadowPlay-Grade On-Demand LAN Live Screen Streaming (Zero-Copy DXGI `ddagrab` -> GPU ASIC)
//! + Native Windows WASAPI Loopback System Audio (zero virtual cables!)
//! + Full Remote Control Bridge:
//!   - Mouse (1:1 absolute cursor + FPS Pointer Lock relative deltas + all buttons + wheel)
//!   - Keyboard (full Win32 hardware scan-code SendInput — works in desktop, PrimeStation UI & games!)
//!   - Gamepad (Browser XInput / DualSense Gamepad API -> PrimeStation UI & Windows ViGEmBus!)
//!
//! ZERO IDLE LOAD GUARANTEE:
//! - FFmpeg and WASAPI Loopback are NEVER started until a browser explicitly requests `/api/stream/live.mp4`.
//! - The exact millisecond the viewer stops or closes the browser tab, the entire FFmpeg process tree
//!   and audio loopback thread are terminated cleanly -> 0% CPU / 0% GPU usage!

use crate::models::{DualSenseButtonEvent, WebPortalSettings};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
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
    Move { x: f32, y: f32 },
    Rel { dx: i32, dy: i32 },
    Mousedown { button: u8 },
    Mouseup { button: u8 },
    Wheel { dx: i32, dy: i32 },
    Keydown { code: String },
    Keyup { code: String },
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

pub struct LiveStreamSession {
    pub child: Child,
    pub generation: u64,
    pub encoder: String,
    pub capture_mode: String,
    pub has_audio: bool,
    pub audio_stop: Arc<AtomicBool>,
}

pub struct LiveStreamManager {
    active_gen: AtomicU64,
    active_pid: Mutex<Option<u32>>,
    active_audio_stop: Mutex<Option<Arc<AtomicBool>>>,
    active_encoder: Mutex<String>,
    active_capture: Mutex<String>,
    active_has_audio: AtomicBool,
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
            active_audio_stop: Mutex::new(None),
            active_encoder: Mutex::new("inactive".to_string()),
            active_capture: Mutex::new(String::new()),
            active_has_audio: AtomicBool::new(false),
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

    /// Stops any active FFmpeg stream & WASAPI audio loopback thread immediately -> 0% CPU/GPU load!
    pub fn stop_stream(&self) {
        self.active_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut a) = self.active_audio_stop.lock() {
            if let Some(flag) = a.take() {
                flag.store(true, Ordering::SeqCst);
            }
        }
        if let Ok(mut pid_lock) = self.active_pid.lock() {
            if let Some(pid) = pid_lock.take() {
                kill_pid_tree(pid);
            }
        }
        if let Ok(mut e) = self.active_encoder.lock() {
            *e = "inactive".to_string();
        }
        if let Ok(mut c) = self.active_capture.lock() {
            c.clear();
        }
        self.active_has_audio.store(false, Ordering::Relaxed);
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

    pub fn active_info(&self) -> (String, String, bool) {
        let enc = self
            .active_encoder
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "inactive".to_string());
        let cap = self
            .active_capture
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        (enc, cap, self.active_has_audio.load(Ordering::Relaxed))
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

    /// Spawns an OBS/ShadowPlay-grade zero-copy DXGI `ddagrab` + hardware/CPU encoder + native
    /// Windows WASAPI Loopback audio stream ON DEMAND (strictly when a viewer requests it!).
    pub fn spawn_live_fmp4(
        &self,
        cfg: &WebPortalSettings,
        gpu_vendor_hint: Option<&str>,
    ) -> Result<LiveStreamSession, String> {
        let ffmpeg = crate::capture::find_ffmpeg_binary().ok_or_else(|| {
            "FFmpeg not installed — install FFmpeg in Settings → Capture".to_string()
        })?;

        // Always terminate any prior stream cleanly first
        self.stop_stream();
        let gen = self.active_gen.fetch_add(1, Ordering::SeqCst) + 1;

        // Resolve ordered encoder candidates using the exact proven DVR encoder resolver!
        let codec_pref = if cfg.stream_codec.eq_ignore_ascii_case("h265")
            || cfg.stream_codec.eq_ignore_ascii_case("hevc")
        {
            "hevc"
        } else {
            "h264"
        };
        let enc_pref = if cfg.stream_encoder.trim().is_empty() {
            "auto"
        } else {
            cfg.stream_encoder.as_str()
        };
        let mut encoders = crate::capture::resolve_encoder_candidates(
            &ffmpeg,
            enc_pref,
            codec_pref,
            gpu_vendor_hint,
        );
        if !encoders.iter().any(|e| e == "libx264") && enc_pref.eq_ignore_ascii_case("auto") {
            encoders.push("libx264".to_string());
        }

        let (mon_w, mon_h) = crate::capture::detect_primary_monitor_dims();
        let is_source = cfg.stream_mode.eq_ignore_ascii_case("source")
            || cfg.stream_resolution.eq_ignore_ascii_case("source");
        let target_dims: Option<(u32, u32)> = if is_source {
            None
        } else {
            match cfg.stream_resolution.as_str() {
                "720p" => Some((1280, 720)),
                "1440p" => Some((2560, 1440)),
                "2160p" | "4k" => Some((3840, 2160)),
                _ => Some((1920, 1080)),
            }
        };
        let needs_scale = match target_dims {
            None => false,
            Some((tw, th)) => tw != mon_w || th != mon_h,
        };

        // Probe Windows WASAPI loopback audio format before launching FFmpeg (0% overhead if disabled)
        let probed_audio_sr: Option<u32> = if cfg.stream_audio_enabled {
            wasapi_loopback::probe_loopback_sample_rate()
        } else {
            None
        };

        // Pass 1: try with WASAPI audio (if enabled & available); Pass 2: automatic video-only fallback!
        let audio_passes: Vec<Option<u32>> = if probed_audio_sr.is_some() {
            vec![probed_audio_sr, None]
        } else {
            vec![None]
        };

        let mut last_err = String::from("No compatible video capture/encoder pipeline found");
        let err_log_path = std::env::temp_dir().join("primestation_live_stream_ffmpeg.log");

        for audio_sample_rate in audio_passes {
            // Build candidate (encoder, cap_mode) pairs — plus a guaranteed final `libx264` + `gdigrab` safety net!
            let mut pairs: Vec<(String, &'static str)> = Vec::new();
            for encoder in &encoders {
                let is_hw = encoder.ends_with("_nvenc")
                    || encoder.ends_with("_amf")
                    || encoder.ends_with("_qsv");

                #[cfg(target_os = "windows")]
                let cap_modes: Vec<&'static str> = if is_hw {
                    if needs_scale {
                        // 100% zero-copy VRAM capture + D3D11 GPU scaler -> NV12 directly into NVENC/AMF/QSV!
                        vec!["ddagrab_gpu_scale", "ddagrab_sw", "gdigrab"]
                    } else {
                        // Native res: convert BGRA->NV12 in VRAM via D3D11 VideoProcessor first so Main-profile NVENC never rejects BGRA!
                        vec!["ddagrab_gpu_nv12", "ddagrab_gpu", "ddagrab_sw", "gdigrab"]
                    }
                } else {
                    vec!["ddagrab_sw", "gdigrab"]
                };
                #[cfg(not(target_os = "windows"))]
                let cap_modes: Vec<&'static str> = {
                    let _ = (is_hw, needs_scale);
                    vec!["native"]
                };

                for cm in cap_modes {
                    pairs.push((encoder.clone(), cm));
                }
            }

            #[cfg(target_os = "windows")]
            if !pairs.iter().any(|(e, c)| e == "libx264" && *c == "gdigrab") {
                pairs.push(("libx264".to_string(), "gdigrab"));
            }

            for (encoder, cap_mode) in pairs {
                if self.current_generation() != gen {
                    return Err("Stream cancelled".to_string());
                }
                match spawn_ffmpeg_live_candidate(
                    &ffmpeg,
                    cap_mode,
                    &encoder,
                    cfg,
                    target_dims,
                    audio_sample_rate,
                    &err_log_path,
                ) {
                    Ok(mut child) => {
                        let audio_stop = Arc::new(AtomicBool::new(false));
                        let has_audio = audio_sample_rate.is_some();

                        if let (Some(sr), Some(stdin_pipe)) =
                            (audio_sample_rate, child.stdin.take())
                        {
                            wasapi_loopback::spawn_loopback_feeder(
                                stdin_pipe,
                                sr,
                                Arc::clone(&audio_stop),
                            );
                        }

                        // 450ms liveness check so incompatible D3D11/encoder combos fall back cleanly!
                        std::thread::sleep(Duration::from_millis(450));
                        match child.try_wait() {
                            Ok(None) => {
                                let pid = child.id();
                                if let Ok(mut lock) = self.active_pid.lock() {
                                    *lock = Some(pid);
                                }
                                if let Ok(mut a) = self.active_audio_stop.lock() {
                                    *a = Some(Arc::clone(&audio_stop));
                                }
                                if let Ok(mut e) = self.active_encoder.lock() {
                                    *e = encoder.clone();
                                }
                                if let Ok(mut c) = self.active_capture.lock() {
                                    *c = cap_mode.to_string();
                                }
                                self.active_has_audio.store(has_audio, Ordering::Relaxed);
                                crate::logger::info(
                                    "live_stream",
                                    &format!(
                                        "Live stream active: capture={} encoder={} preset={} tune={} rc={} res={} {}fps {:.0}Mbps audio={} (pid={})",
                                        cap_mode,
                                        encoder,
                                        cfg.stream_preset,
                                        cfg.stream_tune,
                                        cfg.stream_rate_control,
                                        cfg.stream_resolution,
                                        cfg.stream_fps,
                                        cfg.stream_bitrate_mbps,
                                        has_audio,
                                        pid
                                    ),
                                );
                                return Ok(LiveStreamSession {
                                    child,
                                    generation: gen,
                                    encoder,
                                    capture_mode: cap_mode.to_string(),
                                    has_audio,
                                    audio_stop,
                                });
                            }
                            Ok(Some(status)) => {
                                audio_stop.store(true, Ordering::SeqCst);
                                let err_tail = std::fs::read_to_string(&err_log_path)
                                    .ok()
                                    .map(|s| {
                                        s.lines()
                                            .rev()
                                            .find(|l| !l.trim().is_empty())
                                            .unwrap_or("")
                                            .trim()
                                            .to_string()
                                    })
                                    .unwrap_or_default();
                                last_err = format!(
                                    "{} + {} (audio={}) exited ({}): {}",
                                    cap_mode, encoder, has_audio, status, err_tail
                                );
                                crate::logger::warn("live_stream", &last_err);
                            }
                            Err(e) => {
                                audio_stop.store(true, Ordering::SeqCst);
                                let _ = child.kill();
                                last_err = e.to_string();
                            }
                        }
                    }
                    Err(e) => {
                        last_err = e;
                    }
                }
            }
        }

        Err(format!("Failed to start live stream: {}", last_err))
    }

    pub fn clear_pid_if_matches(&self, pid: u32) {
        if let Ok(mut lock) = self.active_pid.lock() {
            if *lock == Some(pid) {
                *lock = None;
                if let Ok(mut e) = self.active_encoder.lock() {
                    *e = "inactive".to_string();
                }
                if let Ok(mut c) = self.active_capture.lock() {
                    c.clear();
                }
                self.active_has_audio.store(false, Ordering::Relaxed);
            }
        }
    }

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

fn spawn_ffmpeg_live_candidate(
    ffmpeg: &Path,
    cap_mode: &str,
    encoder: &str,
    cfg: &WebPortalSettings,
    target_dims: Option<(u32, u32)>,
    audio_sample_rate: Option<u32>,
    err_log_path: &Path,
) -> Result<Child, String> {
    let fps = cfg.stream_fps.clamp(24, 120);
    let kf_sec = cfg.stream_keyframe_sec.clamp(1, 2);
    let gop = (fps * kf_sec).clamp(24, 240);
    let cpu_threads = cfg.stream_cpu_threads.min(16);
    let bitrate_kbps = (cfg.stream_bitrate_mbps.clamp(2.0, 80.0) * 1000.0).round() as u32;
    let maxrate_kbps = (bitrate_kbps as f32 * 1.2) as u32;
    let bufsize_kbps = bitrate_kbps.max(2000);
    let fps_str = fps.to_string();
    let gop_str = gop.to_string();
    let preset_mode = cfg.stream_preset.as_str();
    let tune_mode = cfg.stream_tune.as_str();
    let rc_mode = cfg.stream_rate_control.as_str();
    let audio_kbps = cfg.stream_audio_bitrate_kbps.clamp(96, 320);

    let is_nvenc = encoder.ends_with("_nvenc");
    let is_amf = encoder.ends_with("_amf");
    let is_qsv = encoder.ends_with("_qsv");
    let is_hevc = encoder.contains("hevc") || encoder.contains("265");
    #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
    let is_hw = is_nvenc || is_amf || is_qsv;

    let mut cmd = Command::new(ffmpeg);
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-fflags",
        "+nobuffer+genpts",
        "-flags",
        "low_delay",
    ]);

    // Optional Input #0: Native Windows WASAPI Loopback raw stereo f32le PCM on stdin (`pipe:0`)
    if let Some(sr) = audio_sample_rate {
        cmd.args([
            "-thread_queue_size",
            "256",
            "-f",
            "f32le",
            "-ar",
            &sr.to_string(),
            "-ac",
            "2",
            "-i",
            "pipe:0",
        ]);
    }

    // Video capture source — captures the ENTIRE Windows monitor (PrimeStation UI + Desktop + Games + Cursor!)
    #[cfg(target_os = "windows")]
    {
        let sw_scale = match target_dims {
            Some((tw, th)) => format!(
                "scale={}:{}:force_original_aspect_ratio=decrease:flags=fast_bilinear,pad=ceil(iw/2)*2:ceil(ih/2)*2",
                tw, th
            ),
            None => "pad=ceil(iw/2)*2:ceil(ih/2)*2".to_string(),
        };
        if cap_mode == "ddagrab_gpu_scale" {
            let (tw, th) = target_dims.unwrap_or_else(crate::capture::detect_primary_monitor_dims);
            cmd.args([
                "-filter_complex",
                &format!(
                    "ddagrab=framerate={}:draw_mouse=1:output_fmt=bgra,scale_d3d11=width={}:height={}:output_fmt=nv12[vout]",
                    fps_str, tw, th
                ),
                "-map",
                "[vout]",
            ]);
        } else if cap_mode == "ddagrab_gpu_nv12" {
            let (mw, mh) = crate::capture::detect_primary_monitor_dims();
            cmd.args([
                "-filter_complex",
                &format!(
                    "ddagrab=framerate={}:draw_mouse=1:output_fmt=bgra,scale_d3d11=width={}:height={}:output_fmt=nv12[vout]",
                    fps_str, mw, mh
                ),
                "-map",
                "[vout]",
            ]);
        } else if cap_mode == "ddagrab_gpu" {
            cmd.args([
                "-filter_complex",
                &format!(
                    "ddagrab=framerate={}:draw_mouse=1:output_fmt=bgra[vout]",
                    fps_str
                ),
                "-map",
                "[vout]",
            ]);
        } else if cap_mode == "ddagrab_sw" {
            let pix_fmt = if is_hw { "nv12" } else { "yuv420p" };
            cmd.args([
                "-filter_threads",
                "2",
                "-filter_complex",
                &format!(
                    "ddagrab=framerate={}:draw_mouse=1,hwdownload,format=bgra,{},format={}[vout]",
                    fps_str, sw_scale, pix_fmt
                ),
                "-map",
                "[vout]",
            ]);
        } else {
            let pix_fmt = if is_hw { "nv12" } else { "yuv420p" };
            let video_in_idx = if audio_sample_rate.is_some() { "1:v" } else { "0:v" };
            cmd.args([
                "-thread_queue_size",
                "64",
                "-filter_threads",
                "2",
                "-f",
                "gdigrab",
                "-framerate",
                &fps_str,
                "-draw_mouse",
                "1",
                "-i",
                "desktop",
                "-map",
                video_in_idx,
                "-vf",
                &format!("{},format={}", sw_scale, pix_fmt),
            ]);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = cap_mode;
        let sw_scale = match target_dims {
            Some((tw, th)) => format!("scale={}:{}:flags=fast_bilinear,format=yuv420p", tw, th),
            None => "format=yuv420p".to_string(),
        };
        cmd.args([
            "-f",
            "avfoundation",
            "-framerate",
            &fps_str,
            "-capture_cursor",
            "1",
            "-i",
            "1:none",
            "-vf",
            &sw_scale,
        ]);
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = cap_mode;
        let sw_scale = match target_dims {
            Some((tw, th)) => format!("scale={}:{}:flags=fast_bilinear,format=yuv420p", tw, th),
            None => "format=yuv420p".to_string(),
        };
        cmd.args([
            "-f",
            "x11grab",
            "-framerate",
            &fps_str,
            "-i",
            ":0.0",
            "-vf",
            &sw_scale,
        ]);
    }

    // Map live WASAPI audio input when available
    if audio_sample_rate.is_some() {
        cmd.args([
            "-map",
            "0:a",
            "-c:a",
            "aac",
            "-b:a",
            &format!("{}k", audio_kbps),
            "-ar",
            "48000",
            "-ac",
            "2",
        ]);
    } else {
        cmd.arg("-an");
    }

    // Video encoder profile — exact, battle-tested per-encoder presets & tunes!
    cmd.args(["-c:v", encoder, "-g", &gop_str, "-keyint_min", &gop_str, "-bf", "0"]);

    if is_nvenc {
        let nv_preset = match preset_mode {
            "p1" => "p1",
            "p2" | "fast" => "p2",
            "p3" => "p3",
            "p4" | "balanced" => "p4",
            "p5" => "p5",
            "p6" | "quality" => "p6",
            _ => "p2",
        };
        let nv_tune = match tune_mode {
            "ull" => "ull",
            "hq" => "hq",
            _ => "ll",
        };
        cmd.args([
            "-preset",
            nv_preset,
            "-tune",
            nv_tune,
            "-zerolatency",
            "1",
            "-spatial-aq",
            "0",
            "-temporal-aq",
            "0",
            "-rc-lookahead",
            "0",
            "-no-scenecut",
            "1",
        ]);
        match rc_mode {
            "cqp" => {
                let qp = if nv_preset == "p6" || nv_preset == "p5" { "20" } else { "23" };
                cmd.args(["-rc", "constqp", "-qp", qp]);
            }
            "vbr" => {
                cmd.args([
                    "-rc",
                    "vbr",
                    "-b:v",
                    &format!("{}k", bitrate_kbps),
                    "-maxrate",
                    &format!("{}k", maxrate_kbps),
                    "-bufsize",
                    &format!("{}k", bufsize_kbps),
                ]);
            }
            _ => {
                cmd.args([
                    "-rc",
                    "cbr",
                    "-b:v",
                    &format!("{}k", bitrate_kbps),
                    "-maxrate",
                    &format!("{}k", bitrate_kbps),
                    "-bufsize",
                    &format!("{}k", bufsize_kbps),
                ]);
            }
        }
        if is_hevc {
            cmd.args(["-tag:v", "hvc1"]);
        } else {
            cmd.args(["-profile:v", "main"]);
        }
    } else if is_amf {
        let amf_q = match preset_mode {
            "quality" => "quality",
            "balanced" => "balanced",
            _ => "speed",
        };
        let amf_usage = match tune_mode {
            "lowlatency" => "lowlatency",
            "transcoding" => "transcoding",
            _ => "ultralowlatency",
        };
        let amf_rc = match rc_mode {
            "cqp" => "cqp",
            "vbr" => "vbr_peak",
            _ => "cbr",
        };
        cmd.args([
            "-usage",
            amf_usage,
            "-quality",
            amf_q,
            "-rc",
            amf_rc,
            "-b:v",
            &format!("{}k", bitrate_kbps),
            "-maxrate",
            &format!("{}k", maxrate_kbps),
            "-bufsize",
            &format!("{}k", bufsize_kbps),
        ]);
        if is_hevc {
            cmd.args(["-tag:v", "hvc1"]);
        } else {
            cmd.args(["-profile:v", "main"]);
        }
    } else if is_qsv {
        let qsv_p = match preset_mode {
            "medium" | "quality" => "medium",
            "fast" => "fast",
            "faster" | "balanced" => "faster",
            _ => "veryfast",
        };
        cmd.args(["-preset", qsv_p, "-async_depth", "1"]);
        if tune_mode != "normal" {
            cmd.args(["-low_power", "1"]);
        }
        cmd.args([
            "-b:v",
            &format!("{}k", bitrate_kbps),
            "-maxrate",
            &format!("{}k", maxrate_kbps),
            "-bufsize",
            &format!("{}k", bufsize_kbps),
        ]);
        if is_hevc {
            cmd.args(["-tag:v", "hvc1"]);
        } else {
            cmd.args(["-profile:v", "main"]);
        }
    } else {
        // CPU encoder (libx264 / libx265) with REAL x264/x265 presets, tunes & configurable threads!
        let cpu_p = match preset_mode {
            "superfast" => "superfast",
            "veryfast" | "balanced" => "veryfast",
            "faster" => "faster",
            "fast" => "fast",
            "medium" | "quality" => "medium",
            _ => "ultrafast",
        };
        cmd.args(["-preset", cpu_p, "-sc_threshold", "0"]);
        if cpu_threads > 0 {
            cmd.args(["-threads", &cpu_threads.to_string()]);
        }
        if is_hevc {
            match tune_mode {
                "fastdecode" => { cmd.args(["-tune", "fastdecode"]); }
                "none" => {}
                _ => { cmd.args(["-tune", "zerolatency"]); }
            }
            cmd.args(["-tag:v", "hvc1"]);
        } else {
            match tune_mode {
                "fastdecode" => { cmd.args(["-tune", "fastdecode"]); }
                "film" => { cmd.args(["-tune", "film"]); }
                "animation" => { cmd.args(["-tune", "animation"]); }
                "none" => {}
                _ => {
                    cmd.args([
                        "-tune",
                        "zerolatency",
                        "-x264-params",
                        "sliced-threads=1:rc-lookahead=0:sync-lookahead=0",
                    ]);
                }
            }
            cmd.args(["-profile:v", "main"]);
        }
        match rc_mode {
            "cqp" => {
                let crf = match cpu_p {
                    "medium" | "fast" => "21",
                    "faster" | "veryfast" => "23",
                    _ => "25",
                };
                cmd.args(["-crf", crf]);
            }
            _ => {
                cmd.args([
                    "-b:v",
                    &format!("{}k", bitrate_kbps),
                    "-maxrate",
                    &format!("{}k", maxrate_kbps),
                    "-bufsize",
                    &format!("{}k", bufsize_kbps),
                ]);
            }
        }
    }

    // 40ms micro-fragments + bounded interleave delta so A/V muxer NEVER deadlocks!
    cmd.args([
        "-max_interleave_delta",
        "500000",
        "-muxpreload",
        "0",
        "-muxdelay",
        "0",
        "-flush_packets",
        "1",
        "-f",
        "mp4",
        "-frag_duration",
        "40000",
        "-movflags",
        "empty_moov+default_base_moof",
        "pipe:1",
    ]);

    let err_file = std::fs::File::create(err_log_path).ok();
    cmd.stdin(if audio_sample_rate.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped());
    if let Some(f) = err_file {
        cmd.stderr(Stdio::from(f));
    } else {
        cmd.stderr(Stdio::null());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }

    cmd.spawn()
        .map_err(|e| format!("Failed to spawn FFmpeg ({encoder}): {e}"))
}

fn kill_pid_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .output();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
    }
}

// =========================================================================
// NATIVE WINDOWS WASAPI LOOPBACK AUDIO CAPTURE (ZERO VIRTUAL AUDIO CABLES!)
// =========================================================================
#[cfg(target_os = "windows")]
mod wasapi_loopback {
    use std::ffi::c_void;
    use std::io::Write;
    use std::process::ChildStdin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    #[repr(C)]
    #[derive(Copy, Clone, PartialEq, Eq)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct WAVEFORMATEX {
        w_format_tag: u16,
        n_channels: u16,
        n_samples_per_sec: u32,
        n_avg_bytes_per_sec: u32,
        n_block_align: u16,
        w_bits_per_sample: u16,
        cb_size: u16,
    }

    const CLSCTX_ALL: u32 = 23;
    const COINIT_MULTITHREADED: u32 = 0x0;
    const AUDCLNT_SHAREMODE_SHARED: u32 = 0;
    const AUDCLNT_STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
    const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 0x2;

    const CLSID_MMDEVICEENUMERATOR: GUID = GUID {
        data1: 0xBCDE0395,
        data2: 0xE52F,
        data3: 0x467C,
        data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    };
    const IID_IMMDEVICEENUMERATOR: GUID = GUID {
        data1: 0xA95664D2,
        data2: 0x9614,
        data3: 0x4F35,
        data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
    };
    const IID_IAUDIOCLIENT: GUID = GUID {
        data1: 0x1CB9AD4C,
        data2: 0xDBFA,
        data3: 0x4C32,
        data4: [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2],
    };
    const IID_IAUDIOCAPTURECLIENT: GUID = GUID {
        data1: 0xC8ADBD64,
        data2: 0xE71E,
        data3: 0x48A0,
        data4: [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17],
    };

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const GUID,
            pUnkOuter: *mut c_void,
            dwClsContext: u32,
            riid: *const GUID,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn CoTaskMemFree(pv: *mut c_void);
    }

    unsafe fn com_release(ptr: *mut c_void) {
        if ptr.is_null() {
            return;
        }
        let vtbl = *(ptr as *const *const usize);
        let release: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
        release(ptr);
    }

    unsafe fn open_default_loopback() -> Option<(
        *mut c_void,
        *mut c_void,
        u32,
        u16,
        u16,
        bool,
    )> {
        let mut enumerator: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(
            &CLSID_MMDEVICEENUMERATOR,
            std::ptr::null_mut(),
            CLSCTX_ALL,
            &IID_IMMDEVICEENUMERATOR,
            &mut enumerator,
        ) < 0
            || enumerator.is_null()
        {
            return None;
        }

        // IMMDeviceEnumerator::GetDefaultAudioEndpoint (vtable index 4): eRender=0, eConsole=0
        let evtbl = *(enumerator as *const *const usize);
        let get_default: extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(*evtbl.add(4));
        let mut device: *mut c_void = std::ptr::null_mut();
        let hr_dev = get_default(enumerator, 0, 0, &mut device);
        com_release(enumerator);
        if hr_dev < 0 || device.is_null() {
            return None;
        }

        // IMMDevice::Activate (vtable index 3)
        let dvtbl = *(device as *const *const usize);
        let activate: extern "system" fn(
            *mut c_void,
            *const GUID,
            u32,
            *mut c_void,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(*dvtbl.add(3));
        let mut audio_client: *mut c_void = std::ptr::null_mut();
        let hr_ac = activate(
            device,
            &IID_IAUDIOCLIENT,
            CLSCTX_ALL,
            std::ptr::null_mut(),
            &mut audio_client,
        );
        com_release(device);
        if hr_ac < 0 || audio_client.is_null() {
            return None;
        }

        // IAudioClient::GetMixFormat (vtable index 8)
        let acvtbl = *(audio_client as *const *const usize);
        let get_mix_fmt: extern "system" fn(*mut c_void, *mut *mut WAVEFORMATEX) -> i32 =
            std::mem::transmute(*acvtbl.add(8));
        let mut pwfx: *mut WAVEFORMATEX = std::ptr::null_mut();
        if get_mix_fmt(audio_client, &mut pwfx) < 0 || pwfx.is_null() {
            com_release(audio_client);
            return None;
        }

        let sr = (*pwfx).n_samples_per_sec;
        let ch = (*pwfx).n_channels.max(1);
        let bits = (*pwfx).w_bits_per_sample;
        let tag = (*pwfx).w_format_tag;
        let is_float = tag == 3 || (tag == 0xFFFE && bits == 32);

        // IAudioClient::Initialize (vtable index 3): 40ms shared-mode loopback buffer
        let initialize: extern "system" fn(
            *mut c_void,
            u32,
            u32,
            i64,
            i64,
            *const WAVEFORMATEX,
            *const GUID,
        ) -> i32 = std::mem::transmute(*acvtbl.add(3));
        let hr_init = initialize(
            audio_client,
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            400_000, // 40ms in 100ns units
            0,
            pwfx,
            std::ptr::null(),
        );
        CoTaskMemFree(pwfx as *mut c_void);
        if hr_init < 0 {
            com_release(audio_client);
            return None;
        }

        // IAudioClient::GetService (vtable index 14) -> IAudioCaptureClient
        let get_service: extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
            std::mem::transmute(*acvtbl.add(14));
        let mut cap_client: *mut c_void = std::ptr::null_mut();
        if get_service(audio_client, &IID_IAUDIOCAPTURECLIENT, &mut cap_client) < 0
            || cap_client.is_null()
        {
            com_release(audio_client);
            return None;
        }

        // IAudioClient::Start (vtable index 10)
        let start_fn: extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(*acvtbl.add(10));
        if start_fn(audio_client) < 0 {
            com_release(cap_client);
            com_release(audio_client);
            return None;
        }

        Some((audio_client, cap_client, sr, ch, bits, is_float))
    }

    pub fn probe_loopback_sample_rate() -> Option<u32> {
        unsafe {
            let hr_co = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
            let res = open_default_loopback();
            let sr = if let Some((ac, cc, sr, _ch, _bits, _flt)) = res {
                let acvtbl = *(ac as *const *const usize);
                let stop_fn: extern "system" fn(*mut c_void) -> i32 =
                    std::mem::transmute(*acvtbl.add(11));
                let _ = stop_fn(ac);
                com_release(cc);
                com_release(ac);
                Some(sr)
            } else {
                None
            };
            if hr_co >= 0 {
                CoUninitialize();
            }
            sr
        }
    }

    pub fn spawn_loopback_feeder(
        mut pipe: ChildStdin,
        expected_sr: u32,
        stop_flag: Arc<AtomicBool>,
    ) {
        std::thread::spawn(move || unsafe {
            let hr_co = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
            let opened = open_default_loopback();
            let Some((ac, cc, sr, ch, bits, is_float)) = opened else {
                // Fallback steady silence if device vanished between probe & start
                let chunk_frames = (expected_sr / 100).max(1) as usize;
                let zeros = vec![0u8; chunk_frames * 8];
                while !stop_flag.load(Ordering::Relaxed) {
                    if pipe.write_all(&zeros).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                if hr_co >= 0 {
                    CoUninitialize();
                }
                return;
            };

            let ccvtbl = *(cc as *const *const usize);
            let get_buffer: extern "system" fn(
                *mut c_void,
                *mut *mut u8,
                *mut u32,
                *mut u32,
                *mut u64,
                *mut u64,
            ) -> i32 = std::mem::transmute(*ccvtbl.add(3));
            let release_buffer: extern "system" fn(*mut c_void, u32) -> i32 =
                std::mem::transmute(*ccvtbl.add(4));
            let get_next_pkt: extern "system" fn(*mut c_void, *mut u32) -> i32 =
                std::mem::transmute(*ccvtbl.add(5));

            let channels = ch as usize;
            let bytes_per_sample = (bits / 8).max(1) as usize;
            let mut out_buf: Vec<u8> = Vec::with_capacity(16_384);
            let start_t = Instant::now();
            let mut frames_written: u64 = 0;

            while !stop_flag.load(Ordering::Relaxed) {
                let mut got_real = false;
                loop {
                    let mut pkt_frames: u32 = 0;
                    if get_next_pkt(cc, &mut pkt_frames) < 0 || pkt_frames == 0 {
                        break;
                    }
                    let mut data_ptr: *mut u8 = std::ptr::null_mut();
                    let mut num_frames: u32 = 0;
                    let mut flags: u32 = 0;
                    let mut dev_pos: u64 = 0;
                    let mut qpc_pos: u64 = 0;
                    if get_buffer(
                        cc,
                        &mut data_ptr,
                        &mut num_frames,
                        &mut flags,
                        &mut dev_pos,
                        &mut qpc_pos,
                    ) < 0
                    {
                        break;
                    }
                    if num_frames > 0 {
                        got_real = true;
                        out_buf.clear();
                        let n = num_frames as usize;
                        if (flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 || data_ptr.is_null() {
                            out_buf.resize(n * 8, 0u8);
                        } else if is_float && bytes_per_sample == 4 {
                            let src = std::slice::from_raw_parts(
                                data_ptr as *const f32,
                                n * channels,
                            );
                            if channels == 2 {
                                let raw = std::slice::from_raw_parts(data_ptr, n * 8);
                                out_buf.extend_from_slice(raw);
                            } else {
                                for f in 0..n {
                                    let l = src[f * channels];
                                    let r = if channels >= 2 { src[f * channels + 1] } else { l };
                                    out_buf.extend_from_slice(&l.to_le_bytes());
                                    out_buf.extend_from_slice(&r.to_le_bytes());
                                }
                            }
                        } else if bytes_per_sample == 2 {
                            let src = std::slice::from_raw_parts(
                                data_ptr as *const i16,
                                n * channels,
                            );
                            for f in 0..n {
                                let l = (src[f * channels] as f32) / 32768.0;
                                let r = if channels >= 2 {
                                    (src[f * channels + 1] as f32) / 32768.0
                                } else {
                                    l
                                };
                                out_buf.extend_from_slice(&l.to_le_bytes());
                                out_buf.extend_from_slice(&r.to_le_bytes());
                            }
                        } else {
                            out_buf.resize(n * 8, 0u8);
                        }
                        let _ = release_buffer(cc, num_frames);
                        if pipe.write_all(&out_buf).is_err() {
                            stop_flag.store(true, Ordering::SeqCst);
                            break;
                        }
                        frames_written += num_frames as u64;
                    } else {
                        let _ = release_buffer(cc, 0);
                        break;
                    }
                }

                // Steady wall-clock pacing & anti-drift anchor so FFmpeg's A/V muxer NEVER stalls
                // or drifts even when Windows desktop audio transitions between sound and silence!
                let expected_now =
                    ((start_t.elapsed().as_secs_f64() * sr as f64) as u64).saturating_add(sr as u64 / 50);
                if !got_real && !stop_flag.load(Ordering::Relaxed) {
                    if expected_now > frames_written {
                        let gap = expected_now - frames_written;
                        // Cap burst to 40ms per tick; if audio stalled long, re-anchor cleanly
                        let missing = gap.min(sr as u64 / 25) as usize;
                        if missing > 0 {
                            out_buf.clear();
                            out_buf.resize(missing * 8, 0u8);
                            if pipe.write_all(&out_buf).is_err() {
                                break;
                            }
                            frames_written += missing as u64;
                        }
                        if gap > (sr as u64 / 10) {
                            frames_written = expected_now;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(8));
                } else {
                    if frames_written > expected_now.saturating_add(sr as u64 / 10) {
                        frames_written = expected_now;
                    }
                    std::thread::sleep(Duration::from_millis(4));
                }
            }

            let acvtbl = *(ac as *const *const usize);
            let stop_fn: extern "system" fn(*mut c_void) -> i32 =
                std::mem::transmute(*acvtbl.add(11));
            let _ = stop_fn(ac);
            com_release(cc);
            com_release(ac);
            if hr_co >= 0 {
                CoUninitialize();
            }
        });
    }
}

#[cfg(not(target_os = "windows"))]
mod wasapi_loopback {
    use std::process::ChildStdin;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    pub fn probe_loopback_sample_rate() -> Option<u32> {
        None
    }

    pub fn spawn_loopback_feeder(
        _pipe: ChildStdin,
        _expected_sr: u32,
        _stop_flag: Arc<AtomicBool>,
    ) {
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
            send_mi(
                ax,
                ay,
                0,
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            );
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
            let delta = (-dy).clamp(-600, 600);
            send_mi(0, 0, delta as u32, MOUSEEVENTF_WHEEL);
        }
        if dx != 0 {
            let delta = dx.clamp(-600, 600);
            send_mi(0, 0, delta as u32, MOUSEEVENTF_HWHEEL);
        }
    }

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
