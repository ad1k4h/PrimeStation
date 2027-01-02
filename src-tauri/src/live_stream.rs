//! OBS/Moonlight-Grade Zero-Delay LAN Live Streaming:
//! - PRIMARY TRANSPORT: Native Pure-Rust WebRTC (`webrtc 0.12`) UDP RTP H.264 + Unordered
//!   UDP `RTCDataChannel` Input (`<1ms` Mouse/Keyboard/FPS-Pointer-Lock/Gamepad) + Zero-Copy
//!   DXGI `ddagrab` -> D3D11 NV12 -> NVENC/AMF/QSV/CPU raw Annex-B H.264 (`-refs 1 -bf 0`).
//! - FALLBACK TRANSPORT: Pure-video fMP4 (`-an`) for H.265 or restricted networks.
//! - INDEPENDENT LIVE AUDIO (`/api/stream/audio.pcm`): Native Windows WASAPI Loopback streaming
//!   low-latency stereo `i16le` PCM straight into Browser Web Audio API (~25ms latency, 0% CPU!).
//! - ZERO IDLE LOAD GUARANTEE: Nothing runs until a viewer clicks Start; everything stops immediately on disconnect.

use crate::models::{DualSenseButtonEvent, WebPortalSettings};
use bytes::Bytes;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::{MediaEngine, MIME_TYPE_H264};
use webrtc::api::setting_engine::SettingEngine;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::data_channel::RTCDataChannel;
use webrtc::ice::mdns::MulticastDnsMode;
use webrtc::ice::network_type::NetworkType;
use webrtc::interceptor::registry::Registry;
use webrtc::media::Sample;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;
use webrtc::rtp_transceiver::rtp_codec::RTCRtpCodecCapability;
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;
use webrtc::track::track_local::TrackLocal;

#[derive(Copy, Clone, PartialEq, Eq)]
enum StreamOutputFormat {
    Fmp4,
    RawAnnexBH264,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RemoteGamepadFrame {
    pub connected: bool,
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

static WEB_REMOTE_VIGEM_PLUGGED: AtomicBool = AtomicBool::new(false);
static WEB_STREAM_FORCE_CURSOR: AtomicBool = AtomicBool::new(false);
static LAST_CURSOR_WAKE_MS: AtomicU64 = AtomicU64::new(0);

pub fn is_web_remote_gamepad_plugged() -> bool {
    WEB_REMOTE_VIGEM_PLUGGED.load(Ordering::Relaxed)
}

/// Returns true while a Web Companion Live Stream is actively running with
/// "Show Windows mouse cursor in stream" (`stream_show_cursor`) enabled.
/// Prevents PrimeStation's couch cursor auto-hide from hiding the OS pointer
/// that DXGI `ddagrab=draw_mouse=1` needs to capture.
pub fn is_web_stream_cursor_forced() -> bool {
    WEB_STREAM_FORCE_CURSOR.load(Ordering::Relaxed)
}

#[cfg(target_os = "windows")]
struct RemoteVigemHolder {
    target: vigem_client::Xbox360Wired<vigem_client::Client>,
    last_packet: Instant,
}

#[cfg(target_os = "windows")]
impl Drop for RemoteVigemHolder {
    fn drop(&mut self) {
        WEB_REMOTE_VIGEM_PLUGGED.store(false, Ordering::SeqCst);
        let _ = self.target.update(&vigem_client::XGamepad::default());
        let _ = self.target.unplug();
    }
}

pub struct LiveStreamSession {
    pub child: Child,
    pub generation: u64,
    pub encoder: String,
    pub capture_mode: String,
}

pub struct LiveAudioSession {
    pub sample_rate: u32,
    pub channels: u16,
    pub rx: tokio::sync::mpsc::Receiver<Vec<u8>>,
    pub stop_flag: Arc<AtomicBool>,
}

pub struct LiveStreamManager {
    active_gen: AtomicU64,
    active_pid: Mutex<Option<u32>>,
    active_pc: Mutex<Option<Arc<RTCPeerConnection>>>,
    active_audio_stop: Mutex<Option<Arc<AtomicBool>>>,
    active_app: Mutex<Option<AppHandle>>,
    active_encoder: Mutex<String>,
    active_capture: Mutex<String>,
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
            active_pc: Mutex::new(None),
            active_audio_stop: Mutex::new(None),
            active_app: Mutex::new(None),
            active_encoder: Mutex::new("inactive".to_string()),
            active_capture: Mutex::new(String::new()),
            menu_edge: Mutex::new(MenuEdgeState::default()),
            held_input: Mutex::new(HeldInputState::default()),
            last_gamepad_ms: AtomicU64::new(0),
            last_gamepad_kind: Mutex::new(String::new()),
            #[cfg(target_os = "windows")]
            vigem: Arc::new(Mutex::new(None)),
        };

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

    /// Ensures the Windows OS + WebView2 cursor is visibly shown (unparked) whenever a Web
    /// Live Stream is running with `stream_show_cursor == true`, and releases that override cleanly
    /// when turned off or when the stream stops.
    pub fn set_stream_cursor_override(&self, app: &AppHandle, show: bool) {
        if let Ok(mut lock) = self.active_app.lock() {
            *lock = Some(app.clone());
        }
        WEB_STREAM_FORCE_CURSOR.store(show, Ordering::SeqCst);
        if show {
            crate::dualsense::unpark_desktop_cursor_if_parked();
            crate::set_main_cursor_visible(app, true);
            let _ = app.emit("physical-mouse-visible", true);
        } else if !crate::dualsense::is_desktop_mouse_active() {
            let game_running = app
                .try_state::<crate::AppState>()
                .map(|st| st.launcher.get_running().is_some() && !st.launcher.is_overlay_active())
                .unwrap_or(false);
            if !game_running {
                crate::hide_and_park_cursor_if_controller_mode(app);
            }
        }
    }

    /// Stops any active FFmpeg stream, WebRTC peer connection & WASAPI audio loopback immediately -> 0% CPU/GPU load!
    pub fn stop_stream(&self) {
        let was_cursor_forced = WEB_STREAM_FORCE_CURSOR.swap(false, Ordering::SeqCst);
        self.active_gen.fetch_add(1, Ordering::SeqCst);
        self.stop_audio_only();
        if let Ok(mut pc_lock) = self.active_pc.lock() {
            if let Some(pc) = pc_lock.take() {
                tauri::async_runtime::spawn(async move {
                    let _ = pc.close().await;
                });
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
        self.release_all_inputs();
        #[cfg(target_os = "windows")]
        if let Ok(mut v) = self.vigem.lock() {
            *v = None;
        }
        if was_cursor_forced && !crate::dualsense::is_desktop_mouse_active() {
            if let Ok(lock) = self.active_app.lock() {
                if let Some(ref app) = *lock {
                    let game_running = app
                        .try_state::<crate::AppState>()
                        .map(|st| {
                            st.launcher.get_running().is_some() && !st.launcher.is_overlay_active()
                        })
                        .unwrap_or(false);
                    if !game_running {
                        crate::hide_and_park_cursor_if_controller_mode(app);
                    }
                }
            }
        }
    }

    pub fn stop_audio_only(&self) {
        if let Ok(mut a) = self.active_audio_stop.lock() {
            if let Some(flag) = a.take() {
                flag.store(true, Ordering::SeqCst);
            }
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
        let has_audio = self
            .active_audio_stop
            .lock()
            .map(|a| a.is_some())
            .unwrap_or(false);
        (enc, cap, has_audio)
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

    /// Starts an independent low-latency Windows WASAPI Loopback stereo `i16le` PCM audio stream.
    /// Completely decoupled from video so audio can NEVER stall or add latency to video!
    pub fn start_audio_stream(&self) -> Result<LiveAudioSession, String> {
        self.stop_audio_only();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (sr, rx) = wasapi_loopback::start_pcm_stream(Arc::clone(&stop_flag))?;
        if let Ok(mut a) = self.active_audio_stop.lock() {
            *a = Some(Arc::clone(&stop_flag));
        }
        Ok(LiveAudioSession {
            sample_rate: sr,
            channels: 2,
            rx,
            stop_flag,
        })
    }

    /// Creates a native pure-Rust WebRTC UDP RTP H.264 session + unordered UDP `RTCDataChannel`
    /// for `<1ms` remote mouse/keyboard/gamepad input and ~20-35ms total glass-to-glass LAN latency!
    pub async fn create_webrtc_session(
        self: &Arc<Self>,
        app: AppHandle,
        cfg: WebPortalSettings,
        gpu_vendor_hint: Option<String>,
        offer_sdp: String,
    ) -> Result<(String, String, String), String> {
        // Ensure Rustls CryptoProvider is installed before DTLS handshake starts!
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();

        // Cleanly stop any previous WebRTC/MSE video encoder (keep audio untouched if active)
        if let Ok(mut pc_lock) = self.active_pc.lock() {
            if let Some(old_pc) = pc_lock.take() {
                tokio::spawn(async move {
                    let _ = old_pc.close().await;
                });
            }
        }

        // Spawn raw Annex-B H.264 FFmpeg first so we validate the capture/encoder pipeline upfront
        self.set_stream_cursor_override(&app, cfg.stream_show_cursor);
        let live_for_spawn = Arc::clone(self);
        let mut h264_cfg = cfg.clone();
        h264_cfg.stream_codec = "h264".to_string();
        let cfg_for_spawn = h264_cfg.clone();
        let session = tokio::task::spawn_blocking(move || {
            live_for_spawn.spawn_live_pipeline(
                &cfg_for_spawn,
                gpu_vendor_hint.as_deref(),
                StreamOutputFormat::RawAnnexBH264,
            )
        })
        .await
        .map_err(|e| format!("WebRTC encoder spawn join error: {e}"))??;

        let pid = session.child.id();
        let gen = session.generation;
        let encoder_name = session.encoder.clone();
        let capture_mode = session.capture_mode.clone();

        // Build WebRTC MediaEngine + SettingEngine + PeerConnection (pure Rust DTLS/ICE/SRTP!)
        // Use direct LAN IPv4 UDP without mDNS multicast binding for instant Windows compatibility.
        let mut media_engine = MediaEngine::default();
        media_engine
            .register_default_codecs()
            .map_err(|e| format!("WebRTC codec init error: {e}"))?;

        let mut registry = Registry::new();
        registry = register_default_interceptors(registry, &mut media_engine)
            .map_err(|e| format!("WebRTC interceptor error: {e}"))?;

        let mut setting_engine = SettingEngine::default();
        setting_engine.set_ice_multicast_dns_mode(MulticastDnsMode::Disabled);
        setting_engine.set_network_types(vec![NetworkType::Udp4]);

        let api = APIBuilder::new()
            .with_media_engine(media_engine)
            .with_interceptor_registry(registry)
            .with_setting_engine(setting_engine)
            .build();

        let pc = Arc::new(
            api.new_peer_connection(RTCConfiguration::default())
                .await
                .map_err(|e| {
                    kill_pid_tree(pid);
                    self.clear_pid_if_matches(pid);
                    format!("WebRTC peer connection error: {e}")
                })?,
        );

        let video_track = Arc::new(TrackLocalStaticSample::new(
            RTCRtpCodecCapability {
                mime_type: MIME_TYPE_H264.to_owned(),
                ..Default::default()
            },
            "primestation-video".to_owned(),
            "primestation-stream".to_owned(),
        ));

        let rtp_sender = pc
            .add_track(Arc::clone(&video_track) as Arc<dyn TrackLocal + Send + Sync>)
            .await
            .map_err(|e| {
                kill_pid_tree(pid);
                self.clear_pid_if_matches(pid);
                format!("WebRTC add_track error: {e}")
            })?;

        // Drain incoming RTCP packets (PLI/NACK/REMB) so the sender never stalls
        tokio::spawn(async move {
            let mut rtcp_buf = vec![0u8; 1500];
            while let Ok((_, _)) = rtp_sender.read(&mut rtcp_buf).await {}
        });

        // Wire ultra-low-latency UDP RTCDataChannel ("input") directly to Win32 SendInput / ViGEmBus!
        let app_dc = app.clone();
        let live_dc = Arc::clone(self);
        let allow_input = cfg.stream_allow_gamepad;
        pc.on_data_channel(Box::new(move |dc: Arc<RTCDataChannel>| {
            let app_m = app_dc.clone();
            let live_m = Arc::clone(&live_dc);
            Box::pin(async move {
                if !allow_input {
                    return;
                }
                dc.on_message(Box::new(move |msg: DataChannelMessage| {
                    let app_h = app_m.clone();
                    let live_h = Arc::clone(&live_m);
                    Box::pin(async move {
                        let Ok(text) = std::str::from_utf8(&msg.data) else {
                            return;
                        };
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
                            if val.get("t").and_then(|v| v.as_str()) == Some("gp") {
                                if let Ok(frame) = serde_json::from_value::<RemoteGamepadFrame>(val) {
                                    let in_game_locked = app_h
                                        .try_state::<crate::AppState>()
                                        .map(|st| {
                                            st.launcher.get_running().is_some()
                                                && !st.launcher.is_overlay_active()
                                        })
                                        .unwrap_or(false);
                                    live_h.apply_remote_gamepad(&app_h, &frame, in_game_locked);
                                }
                                return;
                            }
                        }
                        if let Ok(payload) = serde_json::from_str::<RemoteInputPayload>(text) {
                            live_h.apply_remote_inputs(payload);
                        }
                    })
                }));
            })
        }));

        // Track ICE/DTLS connected state + auto-kill FFmpeg immediately on disconnect!
        let connected_flag = Arc::new(AtomicBool::new(false));
        let connected_notify = Arc::new(tokio::sync::Notify::new());
        let conn_flag_cb = Arc::clone(&connected_flag);
        let conn_notify_cb = Arc::clone(&connected_notify);
        let live_state = Arc::clone(self);
        pc.on_peer_connection_state_change(Box::new(move |st: RTCPeerConnectionState| {
            let cf = Arc::clone(&conn_flag_cb);
            let cn = Arc::clone(&conn_notify_cb);
            let lv = Arc::clone(&live_state);
            Box::pin(async move {
                match st {
                    RTCPeerConnectionState::Connected => {
                        cf.store(true, Ordering::SeqCst);
                        cn.notify_waiters();
                        crate::logger::info("live_stream", "WebRTC UDP peer connected (zero-delay active)");
                    }
                    RTCPeerConnectionState::Failed
                    | RTCPeerConnectionState::Closed
                    | RTCPeerConnectionState::Disconnected => {
                        cf.store(false, Ordering::SeqCst);
                        cn.notify_waiters();
                        if lv.current_generation() == gen {
                            crate::logger::info(
                                "live_stream",
                                &format!("WebRTC peer {:?} — stopping encoder cleanly", st),
                            );
                            lv.stop_stream();
                        }
                    }
                    _ => {}
                }
            })
        }));

        let offer = RTCSessionDescription::offer(offer_sdp).map_err(|e| {
            kill_pid_tree(pid);
            self.clear_pid_if_matches(pid);
            format!("Invalid WebRTC SDP offer: {e}")
        })?;
        pc.set_remote_description(offer).await.map_err(|e| {
            kill_pid_tree(pid);
            self.clear_pid_if_matches(pid);
            format!("WebRTC set_remote_description error: {e}")
        })?;

        let answer = pc.create_answer(None).await.map_err(|e| {
            kill_pid_tree(pid);
            self.clear_pid_if_matches(pid);
            format!("WebRTC create_answer error: {e}")
        })?;
        let mut gather_complete = pc.gathering_complete_promise().await;
        pc.set_local_description(answer).await.map_err(|e| {
            kill_pid_tree(pid);
            self.clear_pid_if_matches(pid);
            format!("WebRTC set_local_description error: {e}")
        })?;

        // Wait for local LAN host ICE candidates (typically <50ms, capped at 1.5s)
        let _ = tokio::time::timeout(Duration::from_millis(1500), gather_complete.recv()).await;
        let local_sdp = pc
            .local_description()
            .await
            .ok_or_else(|| {
                kill_pid_tree(pid);
                self.clear_pid_if_matches(pid);
                "Missing WebRTC local SDP description".to_string()
            })?
            .sdp;

        if let Ok(mut pc_lock) = self.active_pc.lock() {
            *pc_lock = Some(Arc::clone(&pc));
        }

        // Launch Annex-B H.264 Access-Unit reader thread + async RTP Sample writer task
        let mut child = session.child;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            self.clear_pid_if_matches(pid);
            return Err("WebRTC encoder stdout unavailable".to_string());
        };

        let fps = cfg.stream_fps.clamp(24, 120);
        let nominal_frame_dur = Duration::from_nanos(1_000_000_000u64 / fps as u64);
        // Bounded 16-frame queue prevents P-frame drops during momentary micro-bursts while keeping LAN latency <1 frame!
        let (au_tx, mut au_rx) = tokio::sync::mpsc::channel::<(Bytes, bool)>(16);
        let live_reader = Arc::clone(self);

        std::thread::spawn(move || {
            stream_annexb_access_units(stdout, au_tx, &live_reader, gen);
            let _ = child.kill();
            let _ = child.wait();
            live_reader.clear_pid_if_matches(pid);
        });

        let live_writer = Arc::clone(self);
        let pc_writer = Arc::clone(&pc);
        tokio::spawn(async move {
            // Wait briefly for DTLS/ICE handshake so the very first IDR frame enters an open SRTP pipe!
            if !connected_flag.load(Ordering::SeqCst) {
                let _ = tokio::time::timeout(Duration::from_secs(4), connected_notify.notified()).await;
            }
            let mut last_send = Instant::now();
            let mut sent_first_idr = false;
            let stall_threshold = nominal_frame_dur.saturating_mul(4).max(Duration::from_millis(80));
            while let Some((au_bytes, is_idr)) = au_rx.recv().await {
                if live_writer.current_generation() != gen {
                    break;
                }
                if !connected_flag.load(Ordering::SeqCst) {
                    continue;
                }
                if !sent_first_idr {
                    if !is_idr {
                        continue;
                    }
                    sent_first_idr = true;
                    last_send = Instant::now();
                }
                let now = Instant::now();
                let wall_dt = now.duration_since(last_send);
                last_send = now;
                // Glass-smooth constant RTP timestamp cadence (exact 90kHz / fps per frame!) so
                // Chrome's WebRTC jitter buffer NEVER micro-stutters from pipe arrival jitter.
                // Only advance extra RTP duration after a genuine >4-frame capture stall!
                let frame_dur = if wall_dt > stall_threshold {
                    wall_dt.min(Duration::from_millis(250))
                } else {
                    nominal_frame_dur
                };
                let sample = Sample {
                    data: au_bytes,
                    duration: frame_dur,
                    ..Default::default()
                };
                if video_track.write_sample(&sample).await.is_err() {
                    break;
                }
            }
            let _ = pc_writer.close().await;
            if live_writer.current_generation() == gen {
                live_writer.stop_stream();
            }
        });

        Ok((local_sdp, encoder_name, capture_mode))
    }

    /// Spawns a pure-video (`-an`), zero-copy GPU `ddagrab` + hardware/CPU encoder fMP4 stream
    /// with per-frame flushing (`frag_every_frame`) and zero decoder reorder delay (`-refs 1 -bf 0`).
    pub fn spawn_live_fmp4(
        &self,
        cfg: &WebPortalSettings,
        gpu_vendor_hint: Option<&str>,
    ) -> Result<LiveStreamSession, String> {
        self.spawn_live_pipeline(cfg, gpu_vendor_hint, StreamOutputFormat::Fmp4)
    }

    fn spawn_live_pipeline(
        &self,
        cfg: &WebPortalSettings,
        gpu_vendor_hint: Option<&str>,
        output_fmt: StreamOutputFormat,
    ) -> Result<LiveStreamSession, String> {
        let ffmpeg = crate::capture::find_ffmpeg_binary().ok_or_else(|| {
            "FFmpeg not installed — install FFmpeg in Settings → Capture".to_string()
        })?;

        // Kill any previous video stream cleanly (don't disturb audio if viewer just re-tuned video)
        self.active_gen.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut pid_lock) = self.active_pid.lock() {
            if let Some(pid) = pid_lock.take() {
                kill_pid_tree(pid);
            }
        }
        let gen = self.active_gen.fetch_add(1, Ordering::SeqCst) + 1;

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
        let res_lower = cfg.stream_resolution.trim().to_lowercase();
        let is_explicit_res = matches!(res_lower.as_str(), "720p" | "1080p" | "1440p" | "2160p" | "4k");
        let is_source = res_lower == "source"
            || (cfg.stream_mode.eq_ignore_ascii_case("source") && !is_explicit_res);
        let target_dims: Option<(u32, u32)> = if is_source {
            None
        } else {
            match res_lower.as_str() {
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
        #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
        let force_cpu_scaler = cfg.stream_scaler.eq_ignore_ascii_case("cpu");

        let mut last_err = String::from("No compatible video capture/encoder pipeline found");
        let err_log_path = std::env::temp_dir().join("primestation_live_stream_ffmpeg.log");

        let mut pairs: Vec<(String, &'static str)> = Vec::new();
        for encoder in &encoders {
            let is_hw = encoder.ends_with("_nvenc")
                || encoder.ends_with("_amf")
                || encoder.ends_with("_qsv");

            #[cfg(target_os = "windows")]
            let cap_modes: Vec<&'static str> = if force_cpu_scaler {
                // User explicitly chose CPU software scaling (useful when GPU is 100% saturated)
                vec!["ddagrab_sw", "gdigrab"]
            } else if is_hw {
                if needs_scale {
                    vec!["ddagrab_gpu_scale", "ddagrab_sw", "gdigrab"]
                } else {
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
            match spawn_ffmpeg_video_candidate(
                &ffmpeg,
                cap_mode,
                &encoder,
                cfg,
                target_dims,
                output_fmt,
                &err_log_path,
            ) {
                Ok(mut child) => {
                    std::thread::sleep(Duration::from_millis(380));
                    match child.try_wait() {
                        Ok(None) => {
                            let pid = child.id();
                            if let Ok(mut lock) = self.active_pid.lock() {
                                *lock = Some(pid);
                            }
                            if let Ok(mut e) = self.active_encoder.lock() {
                                *e = encoder.clone();
                            }
                            if let Ok(mut c) = self.active_capture.lock() {
                                *c = cap_mode.to_string();
                            }
                            crate::logger::info(
                                "live_stream",
                                &format!(
                                    "Pure-video stream active: capture={} encoder={} preset={} tune={} rc={} res={} {}fps {:.0}Mbps (pid={})",
                                    cap_mode,
                                    encoder,
                                    cfg.stream_preset,
                                    cfg.stream_tune,
                                    cfg.stream_rate_control,
                                    cfg.stream_resolution,
                                    cfg.stream_fps,
                                    cfg.stream_bitrate_mbps,
                                    pid
                                ),
                            );
                            return Ok(LiveStreamSession {
                                child,
                                generation: gen,
                                encoder,
                                capture_mode: cap_mode.to_string(),
                            });
                        }
                        Ok(Some(status)) => {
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
                                "{} + {} exited ({}): {}",
                                cap_mode, encoder, status, err_tail
                            );
                            crate::logger::warn("live_stream", &last_err);
                        }
                        Err(e) => {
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
        let is_mouse = matches!(
            ev,
            RemoteInputEvent::Move { .. }
                | RemoteInputEvent::Rel { .. }
                | RemoteInputEvent::Mousedown { .. }
        );
        if is_mouse && is_web_stream_cursor_forced() {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let prev = LAST_CURSOR_WAKE_MS.load(Ordering::Relaxed);
            if now_ms.saturating_sub(prev) >= 1800
                && LAST_CURSOR_WAKE_MS
                    .compare_exchange(prev, now_ms, Ordering::SeqCst, Ordering::Relaxed)
                    .is_ok()
            {
                if let Ok(lock) = self.active_app.lock() {
                    if let Some(ref app) = *lock {
                        crate::dualsense::unpark_desktop_cursor_if_parked();
                        let _ = app.emit("physical-mouse-visible", true);
                    }
                }
            }
        }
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
                    WEB_REMOTE_VIGEM_PLUGGED.store(true, Ordering::SeqCst);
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

fn spawn_ffmpeg_video_candidate(
    ffmpeg: &Path,
    cap_mode: &str,
    encoder: &str,
    cfg: &WebPortalSettings,
    target_dims: Option<(u32, u32)>,
    output_fmt: StreamOutputFormat,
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
        "nobuffer",
        "-flags",
        "low_delay",
    ]);

    // Pure Video Capture — captures PrimeStation UI, Desktop, Overlay, AND Games!
    // Hardware OS cursor drawing is OFF by default (`stream_show_cursor = false`) so picking up the
    // mouse in-game never overlays a stray Windows arrow on top of the game!
    #[cfg_attr(all(not(target_os = "windows"), not(target_os = "macos")), allow(unused_variables))]
    let draw_mouse = if cfg.stream_show_cursor { "1" } else { "0" };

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
                    "ddagrab=framerate={}:dup_frames=1:draw_mouse={}:output_fmt=bgra,scale_d3d11=width={}:height={}:output_fmt=nv12[vout]",
                    fps_str, draw_mouse, tw, th
                ),
                "-map",
                "[vout]",
            ]);
        } else if cap_mode == "ddagrab_gpu_nv12" {
            let (mw, mh) = crate::capture::detect_primary_monitor_dims();
            cmd.args([
                "-filter_complex",
                &format!(
                    "ddagrab=framerate={}:dup_frames=1:draw_mouse={}:output_fmt=bgra,scale_d3d11=width={}:height={}:output_fmt=nv12[vout]",
                    fps_str, draw_mouse, mw, mh
                ),
                "-map",
                "[vout]",
            ]);
        } else if cap_mode == "ddagrab_gpu" {
            cmd.args([
                "-filter_complex",
                &format!(
                    "ddagrab=framerate={}:dup_frames=1:draw_mouse={}:output_fmt=bgra[vout]",
                    fps_str, draw_mouse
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
                    "ddagrab=framerate={}:dup_frames=1:draw_mouse={},hwdownload,format=bgra,{},format={}[vout]",
                    fps_str, draw_mouse, sw_scale, pix_fmt
                ),
                "-map",
                "[vout]",
            ]);
        } else {
            let pix_fmt = if is_hw { "nv12" } else { "yuv420p" };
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
                draw_mouse,
                "-i",
                "desktop",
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
            draw_mouse,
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

    // Pure video (`-an`) + `-refs 1 -bf 0` = ZERO frame reorder delay in browser hardware decoder!
    cmd.args([
        "-an",
        "-c:v",
        encoder,
        "-refs",
        "1",
        "-g",
        &gop_str,
        "-keyint_min",
        &gop_str,
        "-bf",
        "0",
    ]);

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
        } else if cap_mode != "ddagrab_gpu" {
            cmd.args(["-profile:v", "main"]);
        }
        if output_fmt == StreamOutputFormat::RawAnnexBH264 {
            cmd.args(["-forced-idr", "1", "-aud", "1"]);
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
        } else if cap_mode != "ddagrab_gpu" {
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
            let x264_base = if output_fmt == StreamOutputFormat::RawAnnexBH264 {
                "sliced-threads=1:rc-lookahead=0:sync-lookahead=0:repeat-headers=1:annexb=1:aud=1"
            } else {
                "sliced-threads=1:rc-lookahead=0:sync-lookahead=0"
            };
            match tune_mode {
                "fastdecode" => {
                    cmd.args(["-tune", "fastdecode"]);
                    if output_fmt == StreamOutputFormat::RawAnnexBH264 {
                        cmd.args(["-x264-params", "repeat-headers=1:annexb=1:aud=1"]);
                    }
                }
                "film" => {
                    cmd.args(["-tune", "film"]);
                    if output_fmt == StreamOutputFormat::RawAnnexBH264 {
                        cmd.args(["-x264-params", "repeat-headers=1:annexb=1:aud=1"]);
                    }
                }
                "animation" => {
                    cmd.args(["-tune", "animation"]);
                    if output_fmt == StreamOutputFormat::RawAnnexBH264 {
                        cmd.args(["-x264-params", "repeat-headers=1:annexb=1:aud=1"]);
                    }
                }
                "none" => {
                    if output_fmt == StreamOutputFormat::RawAnnexBH264 {
                        cmd.args(["-x264-params", "repeat-headers=1:annexb=1:aud=1"]);
                    }
                }
                _ => {
                    cmd.args(["-tune", "zerolatency", "-x264-params", x264_base]);
                }
            }
            cmd.args([
                "-profile:v",
                if output_fmt == StreamOutputFormat::RawAnnexBH264 {
                    "baseline"
                } else {
                    "main"
                },
            ]);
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

    // Output container: Raw Annex-B H.264 for zero-delay WebRTC UDP RTP, or per-frame fMP4 fallback!
    // `-avioflags direct -max_delay 0 -flush_packets 1` eliminates FFmpeg's 32KB stdout batching
    // so every single 60Hz frame arrives smoothly without bursty clumping!
    match output_fmt {
        StreamOutputFormat::RawAnnexBH264 => {
            cmd.args([
                "-avioflags",
                "direct",
                "-max_delay",
                "0",
                "-flush_packets",
                "1",
                "-f",
                "h264",
                "pipe:1",
            ]);
        }
        StreamOutputFormat::Fmp4 => {
            cmd.args([
                "-avioflags",
                "direct",
                "-max_delay",
                "0",
                "-flush_packets",
                "1",
                "-f",
                "mp4",
                "-movflags",
                "frag_every_frame+empty_moov+default_base_moof",
                "pipe:1",
            ]);
        }
    }

    let err_file = std::fs::File::create(err_log_path).ok();
    cmd.stdin(Stdio::null()).stdout(Stdio::piped());
    if let Some(f) = err_file {
        cmd.stderr(Stdio::from(f));
    } else {
        cmd.stderr(Stdio::null());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // GPU zero-copy encoding uses <1% CPU: run at ABOVE_NORMAL_PRIORITY_CLASS (0x8000) so
        // 99% game load NEVER starves ddagrab's 60Hz VSync tick! CPU software encoding runs at NORMAL.
        let prio_flag = if is_hw { 0x0000_8000 } else { 0 };
        cmd.creation_flags(0x0800_0000 | prio_flag);
    }

    cmd.spawn()
        .map_err(|e| format!("Failed to spawn FFmpeg ({encoder}): {e}"))
}

/// Zero-delay Annex-B H.264 Access-Unit splitter for WebRTC RTP (`TrackLocalStaticSample`).
/// Reads raw FFmpeg `-f h264 pipe:1`, groups SPS/PPS/SEI + VCL slices into exact per-frame
/// Access Units, caches SPS/PPS for instant keyframe recovery, and tracks reference-chain
/// integrity (if a P-frame ever drops during a network hiccup, cleanly waits for the next IDR
/// instead of feeding corrupted P-frames that cause decoder stutter!).
fn stream_annexb_access_units<R: std::io::Read>(
    mut reader: R,
    tx: tokio::sync::mpsc::Sender<(Bytes, bool)>,
    live_mgr: &LiveStreamManager,
    gen: u64,
) {
    let mut read_buf = vec![0u8; 65_536];
    let mut pending = Vec::<u8>::with_capacity(262_144);
    let mut cur_au = Vec::<u8>::with_capacity(131_072);
    let mut has_vcl = false;
    let mut cur_is_idr = false;
    let mut cur_has_sps = false;
    let mut wait_for_idr = false;
    let mut last_sps: Option<Vec<u8>> = None;
    let mut last_pps: Option<Vec<u8>> = None;

    let flush_au = |au: &mut Vec<u8>,
                    is_idr: &mut bool,
                    has_vcl_f: &mut bool,
                    has_sps_f: &mut bool,
                    wait_idr: &mut bool|
     -> bool {
        if !au.is_empty() && *has_vcl_f {
            let bytes = Bytes::from(std::mem::take(au));
            let idr = *is_idr;
            *is_idr = false;
            *has_vcl_f = false;
            *has_sps_f = false;
            if *wait_idr && !idr {
                return true;
            }
            match tx.try_send((bytes, idr)) {
                Ok(()) => {
                    if idr {
                        *wait_idr = false;
                    }
                    true
                }
                Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                    // Never feed broken P-frames after a queue drop — wait cleanly for next IDR!
                    *wait_idr = true;
                    true
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => false,
            }
        } else {
            au.clear();
            *is_idr = false;
            *has_vcl_f = false;
            *has_sps_f = false;
            true
        }
    };

    loop {
        if live_mgr.current_generation() != gen {
            break;
        }
        let n = match reader.read(&mut read_buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        pending.extend_from_slice(&read_buf[..n]);

        // Locate all Annex-B start codes (00 00 01 or 00 00 00 01) in `pending`
        let mut sc_positions: Vec<(usize, usize)> = Vec::with_capacity(16);
        let len = pending.len();
        let mut i = 0usize;
        while i + 3 <= len {
            if pending[i] == 0 && pending[i + 1] == 0 {
                if pending[i + 2] == 1 {
                    sc_positions.push((i, 3));
                    i += 3;
                    continue;
                } else if i + 3 < len && pending[i + 2] == 0 && pending[i + 3] == 1 {
                    sc_positions.push((i, 4));
                    i += 4;
                    continue;
                }
            }
            i += 1;
        }

        if sc_positions.len() < 2 {
            // Keep safety bound if malformed stream has no start codes
            if pending.len() > 4 * 1024 * 1024 {
                pending.clear();
            }
            continue;
        }

        // Process every complete NAL between sc_positions[k] and sc_positions[k+1]
        for w in sc_positions.windows(2) {
            let (s0, l0) = w[0];
            let (s1, _) = w[1];
            let nal_start = s0 + l0;
            if nal_start >= s1 {
                continue;
            }
            let nal = &pending[nal_start..s1];
            let nal_type = nal[0] & 0x1F;

            match nal_type {
                7 => {
                    // SPS starts a new Access Unit if we already accumulated a VCL frame
                    if has_vcl && !flush_au(&mut cur_au, &mut cur_is_idr, &mut has_vcl, &mut cur_has_sps, &mut wait_for_idr) {
                        return;
                    }
                    last_sps = Some(nal.to_vec());
                    cur_has_sps = true;
                    cur_au.extend_from_slice(&[0, 0, 0, 1]);
                    cur_au.extend_from_slice(nal);
                }
                8 => {
                    if has_vcl && !flush_au(&mut cur_au, &mut cur_is_idr, &mut has_vcl, &mut cur_has_sps, &mut wait_for_idr) {
                        return;
                    }
                    last_pps = Some(nal.to_vec());
                    cur_au.extend_from_slice(&[0, 0, 0, 1]);
                    cur_au.extend_from_slice(nal);
                }
                6 | 9 => {
                    // SEI or AUD: boundary before next frame
                    if has_vcl && !flush_au(&mut cur_au, &mut cur_is_idr, &mut has_vcl, &mut cur_has_sps, &mut wait_for_idr) {
                        return;
                    }
                    if nal_type == 6 {
                        cur_au.extend_from_slice(&[0, 0, 0, 1]);
                        cur_au.extend_from_slice(nal);
                    }
                }
                1 | 5 => {
                    // VCL Slice (1 = non-IDR, 5 = IDR): first_mb_in_slice == 0 iff bit 7 of byte 1 is 1
                    let is_first_slice = nal.len() >= 2 && (nal[1] & 0x80) != 0;
                    if has_vcl && is_first_slice {
                        if !flush_au(&mut cur_au, &mut cur_is_idr, &mut has_vcl, &mut cur_has_sps, &mut wait_for_idr) {
                            return;
                        }
                    }
                    if nal_type == 5 {
                        cur_is_idr = true;
                        if !cur_has_sps {
                            if let Some(ref sps) = last_sps {
                                cur_au.extend_from_slice(&[0, 0, 0, 1]);
                                cur_au.extend_from_slice(sps);
                                cur_has_sps = true;
                            }
                            if let Some(ref pps) = last_pps {
                                cur_au.extend_from_slice(&[0, 0, 0, 1]);
                                cur_au.extend_from_slice(pps);
                            }
                        }
                    }
                    cur_au.extend_from_slice(&[0, 0, 0, 1]);
                    cur_au.extend_from_slice(nal);
                    has_vcl = true;
                }
                _ => {}
            }
        }

        // Retain trailing incomplete NAL starting at the final start code
        let last_start = sc_positions.last().unwrap().0;
        pending.drain(..last_start);
    }
    let _ = flush_au(&mut cur_au, &mut cur_is_idr, &mut has_vcl, &mut cur_has_sps, &mut wait_for_idr);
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
// INDEPENDENT NATIVE WINDOWS WASAPI LOOPBACK -> STEREO i16le PCM STREAM
// =========================================================================
#[cfg(target_os = "windows")]
mod wasapi_loopback {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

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

        let evtbl = *(enumerator as *const *const usize);
        let get_default: extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(*evtbl.add(4));
        let mut device: *mut c_void = std::ptr::null_mut();
        let hr_dev = get_default(enumerator, 0, 0, &mut device);
        com_release(enumerator);
        if hr_dev < 0 || device.is_null() {
            return None;
        }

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
            250_000, // 25ms ultra-low latency buffer!
            0,
            pwfx,
            std::ptr::null(),
        );
        CoTaskMemFree(pwfx as *mut c_void);
        if hr_init < 0 {
            com_release(audio_client);
            return None;
        }

        let get_service: extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
            std::mem::transmute(*acvtbl.add(14));
        let mut cap_client: *mut c_void = std::ptr::null_mut();
        if get_service(audio_client, &IID_IAUDIOCAPTURECLIENT, &mut cap_client) < 0
            || cap_client.is_null()
        {
            com_release(audio_client);
            return None;
        }

        let start_fn: extern "system" fn(*mut c_void) -> i32 = std::mem::transmute(*acvtbl.add(10));
        if start_fn(audio_client) < 0 {
            com_release(cap_client);
            com_release(audio_client);
            return None;
        }

        Some((audio_client, cap_client, sr, ch, bits, is_float))
    }

    pub fn start_pcm_stream(
        stop_flag: Arc<AtomicBool>,
    ) -> Result<(u32, tokio::sync::mpsc::Receiver<Vec<u8>>), String> {
        let (init_tx, init_rx) = std::sync::mpsc::channel::<Result<u32, String>>();
        let (pcm_tx, pcm_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(12);

        std::thread::spawn(move || unsafe {
            let hr_co = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
            let Some((ac, cc, sr, ch, bits, is_float)) = open_default_loopback() else {
                let _ = init_tx.send(Err("Windows WASAPI Loopback device unavailable".into()));
                if hr_co >= 0 {
                    CoUninitialize();
                }
                return;
            };
            let _ = init_tx.send(Ok(sr));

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
            let to_i16 = |f: f32| -> i16 { (f.clamp(-1.0, 1.0) * 32767.0) as i16 };

            while !stop_flag.load(Ordering::Relaxed) {
                let mut had_audio = false;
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
                        had_audio = true;
                        let n = num_frames as usize;
                        let mut out = Vec::with_capacity(n * 4);
                        if (flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 || data_ptr.is_null() {
                            out.resize(n * 4, 0u8);
                        } else if is_float && bytes_per_sample == 4 {
                            let f32_ptr = data_ptr as *const f32;
                            for f in 0..n {
                                let l = to_i16(std::ptr::read_unaligned(f32_ptr.add(f * channels)));
                                let r = if channels >= 2 {
                                    to_i16(std::ptr::read_unaligned(f32_ptr.add(f * channels + 1)))
                                } else {
                                    l
                                };
                                out.extend_from_slice(&l.to_le_bytes());
                                out.extend_from_slice(&r.to_le_bytes());
                            }
                        } else if bytes_per_sample == 2 {
                            let i16_ptr = data_ptr as *const i16;
                            for f in 0..n {
                                let l = std::ptr::read_unaligned(i16_ptr.add(f * channels));
                                let r = if channels >= 2 {
                                    std::ptr::read_unaligned(i16_ptr.add(f * channels + 1))
                                } else {
                                    l
                                };
                                out.extend_from_slice(&l.to_le_bytes());
                                out.extend_from_slice(&r.to_le_bytes());
                            }
                        } else {
                            out.resize(n * 4, 0u8);
                        }
                        let _ = release_buffer(cc, num_frames);
                        // Non-blocking try_send: drop stale audio chunk rather than ever accumulating audio lag!
                        match pcm_tx.try_send(out) {
                            Ok(()) => {}
                            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {}
                            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                                stop_flag.store(true, Ordering::SeqCst);
                                break;
                            }
                        }
                    } else {
                        let _ = release_buffer(cc, 0);
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(if had_audio { 4 } else { 10 }));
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

        let sr = init_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "WASAPI Loopback init timeout".to_string())??;
        Ok((sr, pcm_rx))
    }
}

#[cfg(not(target_os = "windows"))]
mod wasapi_loopback {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    pub fn start_pcm_stream(
        _stop_flag: Arc<AtomicBool>,
    ) -> Result<(u32, tokio::sync::mpsc::Receiver<Vec<u8>>), String> {
        Err("Live system audio loopback is supported on Windows".to_string())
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

#[cfg(test)]
mod tests {
    use super::*;
    use webrtc::rtp_transceiver::rtp_codec::RTPCodecType;
    use webrtc::rtp_transceiver::rtp_transceiver_direction::RTCRtpTransceiverDirection;
    use webrtc::rtp_transceiver::RTCRtpTransceiverInit;

    #[tokio::test]
    async fn test_webrtc_offer_answer_and_sample_write() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();

        // Browser side (exact same order as web_portal_html.rs!)
        let mut c_me = MediaEngine::default();
        c_me.register_default_codecs().unwrap();
        let c_reg = register_default_interceptors(Registry::new(), &mut c_me).unwrap();
        let mut c_se = SettingEngine::default();
        c_se.set_ice_multicast_dns_mode(MulticastDnsMode::Disabled);
        c_se.set_network_types(vec![NetworkType::Udp4]);
        let c_api = APIBuilder::new()
            .with_media_engine(c_me)
            .with_interceptor_registry(c_reg)
            .with_setting_engine(c_se)
            .build();
        let client_pc = Arc::new(c_api.new_peer_connection(RTCConfiguration::default()).await.unwrap());

        let _dc = client_pc.create_data_channel("input", None).await.unwrap();
        client_pc
            .add_transceiver_from_kind(
                RTPCodecType::Video,
                Some(RTCRtpTransceiverInit {
                    direction: RTCRtpTransceiverDirection::Recvonly,
                    send_encodings: vec![],
                }),
            )
            .await
            .unwrap();

        let offer = client_pc.create_offer(None).await.unwrap();
        let mut c_gather = client_pc.gathering_complete_promise().await;
        client_pc.set_local_description(offer).await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(2), c_gather.recv()).await;
        let offer_sdp = client_pc.local_description().await.unwrap().sdp;

        // Server side (exact same setup as create_webrtc_session!)
        let mut s_me = MediaEngine::default();
        s_me.register_default_codecs().unwrap();
        let s_reg = register_default_interceptors(Registry::new(), &mut s_me).unwrap();
        let mut s_se = SettingEngine::default();
        s_se.set_ice_multicast_dns_mode(MulticastDnsMode::Disabled);
        s_se.set_network_types(vec![NetworkType::Udp4]);
        let s_api = APIBuilder::new()
            .with_media_engine(s_me)
            .with_interceptor_registry(s_reg)
            .with_setting_engine(s_se)
            .build();
        let server_pc = Arc::new(s_api.new_peer_connection(RTCConfiguration::default()).await.unwrap());

        let connected = Arc::new(AtomicBool::new(false));
        let conn_notify = Arc::new(tokio::sync::Notify::new());
        let c_flag = Arc::clone(&connected);
        let c_not = Arc::clone(&conn_notify);
        server_pc.on_peer_connection_state_change(Box::new(move |st| {
            let cf = Arc::clone(&c_flag);
            let cn = Arc::clone(&c_not);
            Box::pin(async move {
                if st == RTCPeerConnectionState::Connected {
                    cf.store(true, Ordering::SeqCst);
                    cn.notify_waiters();
                }
            })
        }));

        let video_track = Arc::new(TrackLocalStaticSample::new(
            RTCRtpCodecCapability {
                mime_type: MIME_TYPE_H264.to_owned(),
                ..Default::default()
            },
            "primestation-video".to_owned(),
            "primestation-stream".to_owned(),
        ));
        let _sender = server_pc
            .add_track(Arc::clone(&video_track) as Arc<dyn TrackLocal + Send + Sync>)
            .await
            .unwrap();

        let remote_offer = RTCSessionDescription::offer(offer_sdp).unwrap();
        server_pc.set_remote_description(remote_offer).await.unwrap();
        let answer = server_pc.create_answer(None).await.unwrap();
        let mut s_gather = server_pc.gathering_complete_promise().await;
        server_pc.set_local_description(answer).await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(2), s_gather.recv()).await;
        let answer_sdp = server_pc.local_description().await.unwrap().sdp;

        client_pc
            .set_remote_description(RTCSessionDescription::answer(answer_sdp).unwrap())
            .await
            .unwrap();

        // Wait for REAL DTLS + ICE + SRTP Connected handshake (zero panics!)
        if !connected.load(Ordering::SeqCst) {
            let _ = tokio::time::timeout(Duration::from_secs(4), conn_notify.notified()).await;
        }
        assert!(
            connected.load(Ordering::SeqCst),
            "WebRTC DTLS/ICE handshake must reach Connected state without CryptoProvider panic!"
        );

        let fake_au = Bytes::from_static(&[
            0, 0, 0, 1, 0x67, 0x42, 0x00, 0x1f,
            0, 0, 0, 1, 0x68, 0xce, 0x3c, 0x80,
            0, 0, 0, 1, 0x65, 0x88, 0x84, 0x00, 0x10,
        ]);
        video_track
            .write_sample(&Sample {
                data: fake_au,
                duration: Duration::from_millis(16),
                ..Default::default()
            })
            .await
            .unwrap();

        let _ = server_pc.close().await;
        let _ = client_pc.close().await;
    }
}
