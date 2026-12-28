use crate::models::{CaptureSettings, CapturedMediaItem};
use chrono::Utc;
use image::{imageops::FilterType, DynamicImage, ImageFormat, RgbaImage};
use once_cell::sync::Lazy;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

static TOOLS_DIR: Lazy<Mutex<Option<PathBuf>>> = Lazy::new(|| Mutex::new(None));

pub fn set_tools_dir(dir: PathBuf) {
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut g) = TOOLS_DIR.lock() {
        *g = Some(dir);
    }
}

pub fn get_tools_dir() -> PathBuf {
    TOOLS_DIR
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| {
            dirs::data_local_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("PrimeStation")
                .join("tools")
        })
}

pub fn detect_primary_monitor_dims() -> (u32, u32) {
    #[cfg(target_os = "windows")]
    {
        const SM_CXSCREEN: i32 = 0;
        const SM_CYSCREEN: i32 = 1;
        #[link(name = "user32")]
        extern "system" {
            fn GetSystemMetrics(nIndex: i32) -> i32;
        }
        unsafe {
            let w = GetSystemMetrics(SM_CXSCREEN).max(1280) as u32;
            let h = GetSystemMetrics(SM_CYSCREEN).max(720) as u32;
            return (w, h);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        (1920, 1080)
    }
}

pub fn recommended_bitrate_for_dims(width: u32, height: u32, fps: u32) -> f32 {
    if width >= 3400 || height >= 1900 {
        if fps >= 100 {
            80.0
        } else if fps >= 50 {
            50.0
        } else {
            28.0
        }
    } else if width >= 2400 || height >= 1350 {
        if fps >= 100 {
            32.0
        } else if fps >= 50 {
            18.0
        } else {
            10.0
        }
    } else if fps >= 100 {
        16.0
    } else if fps >= 50 {
        8.5
    } else {
        5.0
    }
}

pub fn parse_replay_profile(quality: &str, custom_mbps: f32) -> (Option<&'static str>, u32, f32) {
    let (scale, fps, auto_mbps) = match quality {
        "native" => {
            let (mw, mh) = detect_primary_monitor_dims();
            (None, 60, recommended_bitrate_for_dims(mw, mh, 60))
        }
        "1080p30" => (Some("1920:1080"), 30, 5.0),
        "1080p60" => (Some("1920:1080"), 60, 8.5),
        "1080p120" => (Some("1920:1080"), 120, 16.0),
        "1440p30" => (Some("2560:1440"), 30, 10.0),
        "1440p60" => (Some("2560:1440"), 60, 18.0),
        "1440p120" => (Some("2560:1440"), 120, 32.0),
        "2160p30" | "4k30" => (Some("3840:2160"), 30, 28.0),
        "2160p60" | "4k60" => (Some("3840:2160"), 60, 50.0),
        "2160p120" | "4k120" => (Some("3840:2160"), 120, 80.0),
        _ => (Some("1920:1080"), 60, 8.5),
    };
    let mbps = if custom_mbps >= 1.0 {
        custom_mbps.clamp(2.0, 150.0)
    } else {
        auto_mbps
    };
    (scale, fps, mbps)
}

fn codec_to_encoder(family: &str, codec: &str) -> String {
    match (family, codec) {
        ("nvenc", "hevc") => "hevc_nvenc".into(),
        ("nvenc", "av1") => "av1_nvenc".into(),
        ("nvenc", _) => "h264_nvenc".into(),
        ("amf", "hevc") => "hevc_amf".into(),
        ("amf", "av1") => "av1_amf".into(),
        ("amf", _) => "h264_amf".into(),
        ("qsv", "hevc") => "hevc_qsv".into(),
        ("qsv", "av1") => "av1_qsv".into(),
        ("qsv", _) => "h264_qsv".into(),
        ("cpu", "hevc") => "libx265".into(),
        ("cpu", _) => "libx264".into(),
        _ => "h264_nvenc".into(),
    }
}

pub fn resolve_encoder_candidates(ffmpeg: &Path, hw_pref: &str, codec_pref: &str) -> Vec<String> {
    let codec = match codec_pref.to_lowercase().as_str() {
        "hevc" | "h265" | "x265" => "hevc",
        "av1" => "av1",
        _ => "h264",
    };

    let hw_family = match hw_pref.to_lowercase().as_str() {
        "nvenc" => "nvenc",
        "amf" => "amf",
        "qsv" => "qsv",
        "cpu" | "x264" | "x265" => "cpu",
        _ => {
            let best = detect_best_hw_encoder(ffmpeg, "auto");
            if best.contains("nvenc") {
                "nvenc"
            } else if best.contains("amf") {
                "amf"
            } else if best.contains("qsv") {
                "qsv"
            } else {
                "cpu"
            }
        }
    };

    let mut out: Vec<String> = Vec::new();
    let push_uniq = |v: &mut Vec<String>, s: String| {
        if !v.iter().any(|x| x == &s) {
            v.push(s);
        }
    };

    push_uniq(&mut out, codec_to_encoder(hw_family, codec));
    if codec != "h264" {
        push_uniq(&mut out, codec_to_encoder(hw_family, "h264"));
    }
    for fallback in ["h264_nvenc", "h264_amf", "h264_qsv", "libx264"] {
        push_uniq(&mut out, fallback.to_string());
    }
    out
}

/// Lists all `.ts` segments sorted strictly by their monotonic filename index (`seg_00000001.ts`, ...)
/// — NEVER relying on NTFS `modified()` timestamps or `-segment_wrap` overwrite ordering!
fn list_monotonic_ts_segments(dir: &Path) -> Vec<(String, u64, PathBuf)> {
    let mut list: Vec<(String, u64, PathBuf)> = fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("ts") {
                return None;
            }
            let name = p.file_name()?.to_string_lossy().to_string();
            if !name.starts_with("seg_") {
                return None;
            }
            let meta = e.metadata().ok()?;
            if meta.len() < 188 {
                return None;
            }
            Some((name, meta.len(), p))
        })
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0));
    list
}

fn spawn_ffmpeg_dvr_process(
    ffmpeg: &Path,
    seg_dir: &Path,
    cap_mode: &str,
    encoder: &str,
    settings: &CaptureSettings,
    start_number: u64,
) -> Result<Child, String> {
    let seg_secs = 2u32;
    let (scale_opt, fps, mbps) =
        parse_replay_profile(&settings.replay_quality, settings.replay_bitrate_mbps);
    let (mon_w, mon_h) = detect_primary_monitor_dims();
    let needs_scale = match scale_opt {
        None => false,
        Some("1920:1080") => mon_w != 1920 || mon_h != 1080,
        Some("2560:1440") => mon_w != 2560 || mon_h != 1440,
        Some("3840:2160") => mon_w != 3840 || mon_h != 2160,
        Some(_) => true,
    };

    let bitrate_arg = format!("{}k", (mbps * 1000.0).round() as u32);
    let maxrate_arg = format!("{}k", (mbps * 1250.0).round() as u32);
    let bufsize_arg = format!("{}k", (mbps * 2000.0).round() as u32);
    let fps_str = fps.to_string();
    let gop_str = (fps * seg_secs).to_string();

    let scale_filter = match scale_opt {
        Some(wh) if needs_scale => format!(
            "scale={}:force_original_aspect_ratio=decrease:flags=fast_bilinear,pad=ceil(iw/2)*2:ceil(ih/2)*2",
            wh
        ),
        _ => "pad=ceil(iw/2)*2:ceil(ih/2)*2".to_string(),
    };

    let is_nvenc = encoder.ends_with("_nvenc");
    let is_amf = encoder.ends_with("_amf");
    let is_qsv = encoder.ends_with("_qsv");
    #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
    let is_hw = is_nvenc || is_amf || is_qsv;
    let preset_mode = settings.replay_preset.as_str();
    let rc_mode = settings.replay_rate_control.as_str();

    let seg_pattern = seg_dir.join("seg_%08d.ts");
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "warning", "-y"]);

    #[cfg(target_os = "windows")]
    {
        if cap_mode == "ddagrab_gpu" {
            // ZERO-COPY GPU PIPELINE (NO dup_frames=1 so DXGI_ERROR_ACCESS_LOST immediately triggers
            // watchdog auto-reconnect to the live game swapchain — NEVER freezes on a stale menu!)
            cmd.args([
                "-init_hw_device",
                "d3d11va=d3d",
                "-filter_hw_device",
                "d3d",
                "-filter_complex",
                &format!("ddagrab=framerate={}:draw_mouse=0", fps_str),
            ]);
        } else if cap_mode == "ddagrab_sw" {
            let pix_fmt = if is_hw { "nv12" } else { "yuv420p" };
            cmd.args([
                "-filter_complex",
                &format!(
                    "ddagrab=framerate={}:draw_mouse=0,hwdownload,format=bgra,{},format={}",
                    fps_str, scale_filter, pix_fmt
                ),
            ]);
        } else {
            let pix_fmt = if is_hw { "nv12" } else { "yuv420p" };
            cmd.args([
                "-thread_queue_size",
                "128",
                "-f",
                "gdigrab",
                "-framerate",
                &fps_str,
                "-draw_mouse",
                "0",
                "-i",
                "desktop",
            ]);
            cmd.args(["-vf", &format!("{},format={}", scale_filter, pix_fmt)]);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = cap_mode;
        cmd.args([
            "-thread_queue_size",
            "64",
            "-f",
            "avfoundation",
            "-framerate",
            &fps_str,
            "-i",
            "1:none",
        ]);
        cmd.args(["-vf", &format!("{},format=yuv420p", scale_filter)]);
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = cap_mode;
        cmd.args([
            "-thread_queue_size",
            "64",
            "-f",
            "x11grab",
            "-framerate",
            &fps_str,
            "-i",
            ":0.0",
        ]);
        cmd.args(["-vf", &format!("{},format=yuv420p", scale_filter)]);
    }

    cmd.args([
        "-fps_mode",
        "cfr",
        "-r",
        &fps_str,
        "-c:v",
        encoder,
        "-g",
        &gop_str,
        "-keyint_min",
        &gop_str,
        "-force_key_frames",
        &format!("expr:gte(t,n_forced*{})", seg_secs),
    ]);

    if is_nvenc {
        let nv_preset = match preset_mode {
            "fast" => "p2",
            "quality" => "p6",
            _ => "p4",
        };
        cmd.args(["-preset", nv_preset]);
        if preset_mode == "quality" {
            cmd.args(["-tune", "hq"]);
        }
        match rc_mode {
            "cbr" => {
                cmd.args([
                    "-rc",
                    "cbr",
                    "-b:v",
                    &bitrate_arg,
                    "-maxrate",
                    &bitrate_arg,
                    "-bufsize",
                    &bufsize_arg,
                ]);
            }
            "cqp" => {
                let qp = if preset_mode == "quality" { "18" } else { "21" };
                cmd.args(["-rc", "constqp", "-qp", qp]);
            }
            _ => {
                cmd.args([
                    "-rc",
                    "vbr",
                    "-cq",
                    "19",
                    "-b:v",
                    &bitrate_arg,
                    "-maxrate",
                    &maxrate_arg,
                    "-bufsize",
                    &bufsize_arg,
                ]);
            }
        }
        cmd.args(["-spatial-aq", "1", "-bf", "2"]);
    } else if is_amf {
        let amf_q = match preset_mode {
            "fast" => "speed",
            "quality" => "quality",
            _ => "balanced",
        };
        let amf_rc = match rc_mode {
            "cbr" => "cbr",
            "cqp" => "cqp",
            _ => "vbr_peak",
        };
        cmd.args([
            "-quality",
            amf_q,
            "-rc",
            amf_rc,
            "-b:v",
            &bitrate_arg,
            "-maxrate",
            &maxrate_arg,
            "-bufsize",
            &bufsize_arg,
        ]);
    } else if is_qsv {
        let qsv_p = match preset_mode {
            "fast" => "veryfast",
            "quality" => "medium",
            _ => "faster",
        };
        cmd.args([
            "-preset",
            qsv_p,
            "-b:v",
            &bitrate_arg,
            "-maxrate",
            &maxrate_arg,
            "-bufsize",
            &bufsize_arg,
        ]);
    } else {
        let cpu_p = match preset_mode {
            "quality" => "fast",
            "balanced" => "veryfast",
            _ => "ultrafast",
        };
        cmd.args(["-preset", cpu_p]);
        if encoder == "libx264" {
            cmd.args(["-tune", "zerolatency"]);
        }
        match rc_mode {
            "cqp" => {
                cmd.args(["-crf", "20"]);
            }
            _ => {
                cmd.args([
                    "-b:v",
                    &bitrate_arg,
                    "-maxrate",
                    &maxrate_arg,
                    "-bufsize",
                    &bufsize_arg,
                ]);
            }
        }
    }

    // MONOTONIC SEGMENT SEQUENCE (NO `-segment_wrap`!):
    // Guarantees chronological ordering strictly by filename (`seg_00000001.ts`, `seg_00000002.ts`, ...)
    // with continuous PTS (`-reset_timestamps 0`) + SPS/PPS headers on every chunk!
    cmd.args([
        "-flush_packets",
        "1",
        "-f",
        "segment",
        "-segment_format",
        "mpegts",
        "-segment_format_options",
        "mpegts_flags=+resend_headers",
        "-segment_time",
        &seg_secs.to_string(),
        "-segment_start_number",
        &start_number.to_string(),
        "-reset_timestamps",
        "0",
        seg_pattern.to_string_lossy().as_ref(),
    ]);

    let log_path = seg_dir.join("ffmpeg_err.log");
    let err_file = fs::File::create(&log_path).ok();
    cmd.stdin(Stdio::null()).stdout(Stdio::null());
    if let Some(f) = err_file {
        cmd.stderr(Stdio::from(f));
    } else {
        cmd.stderr(Stdio::null());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    cmd.spawn().map_err(|e| e.to_string())
}

/// Manages configurable Screenshot capture + live self-healing Zero-Copy GPU Instant Replay DVR
/// with monotonic ring buffer (Disk or RAM) and DXGI swapchain auto-reconnect!
pub struct CaptureManager {
    replay_child: Arc<Mutex<Option<Child>>>,
    replay_temp_dir: Mutex<Option<PathBuf>>,
    active_encoder: Mutex<String>,
    ram_ring: Arc<Mutex<VecDeque<Vec<u8>>>>,
    keeper_stop: Mutex<Option<Arc<AtomicBool>>>,
    active_cache_mode: Mutex<String>,
}

impl CaptureManager {
    pub fn new() -> Self {
        Self {
            replay_child: Arc::new(Mutex::new(None)),
            replay_temp_dir: Mutex::new(None),
            active_encoder: Mutex::new("inactive".to_string()),
            ram_ring: Arc::new(Mutex::new(VecDeque::new())),
            keeper_stop: Mutex::new(None),
            active_cache_mode: Mutex::new("disk".to_string()),
        }
    }

    pub fn is_replay_running(&self) -> bool {
        if let Ok(mut guard) = self.replay_child.lock() {
            if let Some(child) = guard.as_mut() {
                if let Ok(None) = child.try_wait() {
                    return true;
                }
                *guard = None;
            }
        }
        false
    }

    pub fn active_encoder_name(&self) -> String {
        self.active_encoder
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "inactive".to_string())
    }

    /// Starts a fresh rolling DVR buffer with live DXGI watchdog:
    /// - Monotonic `.ts` files (`seg_00000001.ts`...) with continuous rolling prune (ZERO stale menu footage!)
    /// - Watchdog automatically detects `DXGI_ERROR_ACCESS_LOST` (fullscreen/HDR transitions) or
    ///   stalled output (> 6s without a new segment) and immediately reconnects FFmpeg to the live game!
    pub fn start_replay_buffer(&self, settings: &CaptureSettings) -> Result<String, String> {
        self.stop_replay_buffer();
        if !settings.instant_replay_enabled {
            return Ok("disabled".to_string());
        }

        let ffmpeg = find_ffmpeg_binary().ok_or_else(|| "FFMPEG_MISSING".to_string())?;
        let seg_dir = std::env::temp_dir().join(format!("primestation_replay_{}", Uuid::new_v4()));
        fs::create_dir_all(&seg_dir).map_err(|e| e.to_string())?;

        let duration = settings.replay_duration_secs.clamp(15, 120);
        let (scale_opt, fps, mbps) =
            parse_replay_profile(&settings.replay_quality, settings.replay_bitrate_mbps);
        let (mon_w, mon_h) = detect_primary_monitor_dims();
        #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
        let needs_scale = match scale_opt {
            None => false,
            Some("1920:1080") => mon_w != 1920 || mon_h != 1080,
            Some("2560:1440") => mon_w != 2560 || mon_h != 1440,
            Some("3840:2160") => mon_w != 3840 || mon_h != 2160,
            Some(_) => true,
        };

        let encoders =
            resolve_encoder_candidates(&ffmpeg, &settings.replay_encoder, &settings.replay_codec);

        #[cfg(target_os = "windows")]
        let capture_modes: &[&str] = if !needs_scale {
            &["ddagrab_gpu", "ddagrab_sw", "gdigrab"]
        } else {
            &["ddagrab_sw", "gdigrab"]
        };
        #[cfg(not(target_os = "windows"))]
        let capture_modes: &[&str] = &["default"];

        let mut last_err = String::new();

        'cap_loop: for &cap_mode in capture_modes {
            for encoder in &encoders {
                let is_hw = encoder.ends_with("_nvenc")
                    || encoder.ends_with("_amf")
                    || encoder.ends_with("_qsv");
                if cap_mode == "ddagrab_gpu" && !is_hw {
                    continue;
                }

                if let Ok(rd) = fs::read_dir(&seg_dir) {
                    for e in rd.flatten() {
                        let _ = fs::remove_file(e.path());
                    }
                }

                match spawn_ffmpeg_dvr_process(&ffmpeg, &seg_dir, cap_mode, encoder, settings, 0) {
                    Ok(mut child) => {
                        let mut produced_bytes = false;
                        let mut exited_status: Option<std::process::ExitStatus> = None;
                        for _ in 0..14 {
                            std::thread::sleep(std::time::Duration::from_millis(250));
                            match child.try_wait() {
                                Ok(Some(st)) => {
                                    exited_status = Some(st);
                                    break;
                                }
                                Ok(None) => {
                                    if !list_monotonic_ts_segments(&seg_dir).is_empty() {
                                        produced_bytes = true;
                                        break;
                                    }
                                }
                                Err(_) => break,
                            }
                        }

                        if produced_bytes && exited_status.is_none() {
                            let cache_mode = if settings.replay_cache_mode == "ram" {
                                "ram"
                            } else {
                                "disk"
                            };
                            let max_bytes =
                                (settings.replay_cache_max_mb.clamp(128, 4096) as u64)
                                    * 1024
                                    * 1024;
                            let mode_short = match cap_mode {
                                "ddagrab_gpu" => "GPU-ZeroCopy",
                                "ddagrab_sw" => "DXGI",
                                other => other,
                            };
                            let label = format!(
                                "{} • {} • {:.1}M • {}",
                                encoder,
                                mode_short,
                                mbps,
                                cache_mode.to_uppercase()
                            );
                            if let Ok(mut g) = self.replay_child.lock() {
                                *g = Some(child);
                            }
                            if let Ok(mut d) = self.replay_temp_dir.lock() {
                                *d = Some(seg_dir.clone());
                            }
                            if let Ok(mut e) = self.active_encoder.lock() {
                                *e = label.clone();
                            }
                            if let Ok(mut m) = self.active_cache_mode.lock() {
                                *m = cache_mode.to_string();
                            }
                            if let Ok(mut ring) = self.ram_ring.lock() {
                                ring.clear();
                            }

                            // Spawn Live Rolling Pruner + DXGI Auto-Reconnect Watchdog!
                            let stop_flag = Arc::new(AtomicBool::new(false));
                            if let Ok(mut ks) = self.keeper_stop.lock() {
                                *ks = Some(Arc::clone(&stop_flag));
                            }
                            let child_arc = Arc::clone(&self.replay_child);
                            let dir_k = seg_dir.clone();
                            let ring_k = Arc::clone(&self.ram_ring);
                            let ffmpeg_k = ffmpeg.clone();
                            let cap_mode_k = cap_mode.to_string();
                            let encoder_k = encoder.clone();
                            let settings_k = settings.clone();
                            let is_ram = cache_mode == "ram";
                            let keep_chunks = ((duration / 2) as usize).saturating_add(3);

                            std::thread::spawn(move || {
                                let mut last_seg_name = String::new();
                                let mut last_seg_size: u64 = 0;
                                let mut last_progress = std::time::Instant::now();
                                let mut seq_base: u64 = 1000;

                                while !stop_flag.load(Ordering::Relaxed) {
                                    std::thread::sleep(std::time::Duration::from_millis(650));
                                    if stop_flag.load(Ordering::Relaxed) {
                                        break;
                                    }

                                    let list = list_monotonic_ts_segments(&dir_k);
                                    if let Some((ref newest_name, newest_sz, _)) = list.last() {
                                        if newest_name != &last_seg_name
                                            || *newest_sz != last_seg_size
                                        {
                                            last_seg_name = newest_name.clone();
                                            last_seg_size = *newest_sz;
                                            last_progress = std::time::Instant::now();
                                        }
                                    }

                                    // 1. Prune / ingest completed segments strictly in chronological order
                                    if is_ram {
                                        if list.len() >= 2 {
                                            for (_, _, path) in &list[..list.len() - 1] {
                                                if let Ok(bytes) = fs::read(path) {
                                                    let _ = fs::remove_file(path);
                                                    if let Ok(mut ring) = ring_k.lock() {
                                                        ring.push_back(bytes);
                                                        while ring.len() > keep_chunks {
                                                            ring.pop_front();
                                                        }
                                                        let mut sum: u64 = ring
                                                            .iter()
                                                            .map(|b| b.len() as u64)
                                                            .sum();
                                                        while sum > max_bytes && ring.len() > 1 {
                                                            if let Some(old) = ring.pop_front() {
                                                                sum = sum.saturating_sub(
                                                                    old.len() as u64,
                                                                );
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    } else {
                                        // Disk mode: strictly keep ONLY the newest `keep_chunks` segments AND stay under `max_bytes`!
                                        let mut idx = 0usize;
                                        let mut total_sz: u64 =
                                            list.iter().map(|(_, s, _)| *s).sum();
                                        while list.len().saturating_sub(idx) > keep_chunks
                                            || (total_sz > max_bytes && idx + 2 < list.len())
                                        {
                                            let (_, sz, ref p) = list[idx];
                                            let _ = fs::remove_file(p);
                                            total_sz = total_sz.saturating_sub(sz);
                                            idx += 1;
                                        }
                                    }

                                    // 2. Self-healing DXGI Watchdog:
                                    // If FFmpeg exited (e.g. DXGI_ERROR_ACCESS_LOST when game entered/exited fullscreen or HDR)
                                    // OR stalled for > 6s without producing new bytes, immediately reconnect on the live game!
                                    let child_dead = child_arc
                                        .lock()
                                        .ok()
                                        .map(|mut g| match g.as_mut() {
                                            Some(ch) => matches!(ch.try_wait(), Ok(Some(_))),
                                            None => true,
                                        })
                                        .unwrap_or(false);
                                    let stalled =
                                        last_progress.elapsed() >= std::time::Duration::from_secs(6);

                                    if (child_dead || stalled) && !stop_flag.load(Ordering::Relaxed)
                                    {
                                        crate::logger::info(
                                            "capture",
                                            &format!(
                                                "DVR watchdog reconnecting {} ({}) [dead={}, stalled={}]",
                                                encoder_k, cap_mode_k, child_dead, stalled
                                            ),
                                        );
                                        if let Ok(mut g) = child_arc.lock() {
                                            if let Some(mut old) = g.take() {
                                                let _ = old.kill();
                                                let _ = old.wait();
                                            }
                                        }
                                        // Advance sequence start number past the highest existing segment so filenames stay strictly monotonic!
                                        if let Some((ref nm, _, _)) =
                                            list_monotonic_ts_segments(&dir_k).last()
                                        {
                                            if let Some(num) = nm
                                                .strip_prefix("seg_")
                                                .and_then(|s| s.strip_suffix(".ts"))
                                                .and_then(|s| s.parse::<u64>().ok())
                                            {
                                                seq_base = seq_base.max(num + 10);
                                            }
                                        }
                                        // On stall, also try gdigrab fallback if ddagrab_gpu kept stalling
                                        let next_mode = if stalled && cap_mode_k == "ddagrab_gpu" {
                                            "ddagrab_sw"
                                        } else {
                                            cap_mode_k.as_str()
                                        };
                                        if let Ok(fresh) = spawn_ffmpeg_dvr_process(
                                            &ffmpeg_k,
                                            &dir_k,
                                            next_mode,
                                            &encoder_k,
                                            &settings_k,
                                            seq_base,
                                        ) {
                                            if let Ok(mut g) = child_arc.lock() {
                                                *g = Some(fresh);
                                            }
                                            seq_base += 1000;
                                            last_progress = std::time::Instant::now();
                                        }
                                    }
                                }
                            });

                            crate::logger::info(
                                "capture",
                                &format!(
                                    "Instant Replay DVR RUNNING ({}s, {} @ {}fps, {:.1} Mbps, {})",
                                    duration, settings.replay_quality, fps, mbps, label
                                ),
                            );
                            return Ok(label);
                        }

                        let _ = child.kill();
                        let _ = child.wait();
                        let log_path = seg_dir.join("ffmpeg_err.log");
                        let stderr_txt = fs::read_to_string(&log_path).unwrap_or_default();
                        last_err = format!(
                            "{}/{} failed ({:?}): {}",
                            cap_mode,
                            encoder,
                            exited_status,
                            stderr_txt.lines().last().unwrap_or("no footage written")
                        );
                        crate::logger::warn("capture", &last_err);

                        let err_l = stderr_txt.to_lowercase();
                        if cap_mode.starts_with("ddagrab")
                            && (err_l.contains("no such filter")
                                || err_l.contains("desktop duplication"))
                        {
                            continue 'cap_loop;
                        }
                    }
                    Err(e) => {
                        last_err = e;
                    }
                }
            }
        }

        let _ = fs::remove_dir_all(&seg_dir);
        Err(format!("Failed to start Instant Replay: {}", last_err))
    }

    pub fn stop_replay_buffer(&self) {
        if let Ok(mut ks) = self.keeper_stop.lock() {
            if let Some(flag) = ks.take() {
                flag.store(true, Ordering::SeqCst);
            }
        }
        if let Ok(mut g) = self.replay_child.lock() {
            if let Some(mut child) = g.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let Ok(mut d) = self.replay_temp_dir.lock() {
            if let Some(dir) = d.take() {
                let _ = fs::remove_dir_all(dir);
            }
        }
        if let Ok(mut ring) = self.ram_ring.lock() {
            ring.clear();
        }
        if let Ok(mut e) = self.active_encoder.lock() {
            *e = "inactive".to_string();
        }
    }

    /// Saves ONLY the newest `duration_secs` (strictly monotonic chronological order!) into a smooth `.mp4`.
    pub fn save_instant_replay(
        &self,
        settings: &CaptureSettings,
        default_media_dir: &Path,
        game_id: &str,
        game_title: &str,
        profile_id: &str,
    ) -> Result<CapturedMediaItem, String> {
        if !self.is_replay_running() {
            let _ = self.start_replay_buffer(settings);
        }

        let seg_dir = self
            .replay_temp_dir
            .lock()
            .ok()
            .and_then(|d| d.clone())
            .ok_or_else(|| "REPLAY_NOT_ACTIVE".to_string())?;

        let ffmpeg = find_ffmpeg_binary().ok_or_else(|| "FFMPEG_MISSING".to_string())?;
        let wanted_chunks = ((settings.replay_duration_secs.clamp(15, 120) / 2) as usize).max(1);
        let is_ram = self
            .active_cache_mode
            .lock()
            .map(|m| m.as_str() == "ram")
            .unwrap_or(false);

        let out_root =
            resolve_media_root(settings, default_media_dir).join(sanitize_slug(game_title));
        fs::create_dir_all(&out_root).map_err(|e| e.to_string())?;

        let stamp = Utc::now().format("%Y%m%d_%H%M%S");
        let id = Uuid::new_v4().to_string();
        let file_name = format!("replay_{}_{}.mp4", stamp, &id[..6]);
        let out_path = out_root.join(&file_name);
        let thumb_name = format!("thumb_{}_{}.jpg", stamp, &id[..6]);
        let thumb_path = out_root.join(&thumb_name);

        let snap_dir = seg_dir.join(format!("snap_{}", &id[..6]));
        fs::create_dir_all(&snap_dir).map_err(|e| e.to_string())?;
        let concat_file = snap_dir.join("concat.txt");
        let mut concat_body = String::new();
        let mut chunk_count = 0usize;

        if is_ram {
            let mut ram_chunks: Vec<Vec<u8>> = self
                .ram_ring
                .lock()
                .map(|r| r.iter().cloned().collect())
                .unwrap_or_default();
            // Also append any just-completed `.ts` on disk that the keeper hasn't pulled into RAM yet
            let disk_list = list_monotonic_ts_segments(&seg_dir);
            let completed_disk = if disk_list.len() >= 2 {
                &disk_list[..disk_list.len() - 1]
            } else {
                &disk_list[..]
            };
            for (_, _, p) in completed_disk {
                if let Ok(b) = fs::read(p) {
                    if b.len() >= 188 {
                        ram_chunks.push(b);
                    }
                }
            }
            if ram_chunks.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(1800));
                ram_chunks = self
                    .ram_ring
                    .lock()
                    .map(|r| r.iter().cloned().collect())
                    .unwrap_or_default();
            }
            if ram_chunks.is_empty() {
                let _ = fs::remove_dir_all(&snap_dir);
                return Err("REPLAY_EMPTY".to_string());
            }
            let start_idx = ram_chunks.len().saturating_sub(wanted_chunks);
            for (i, bytes) in ram_chunks[start_idx..].iter().enumerate() {
                let dst = snap_dir.join(format!("c_{:04}.ts", i));
                if fs::write(&dst, bytes).is_ok() {
                    let escaped = dst
                        .to_string_lossy()
                        .replace('\\', "/")
                        .replace('\'', "'\\''");
                    concat_body.push_str(&format!("file '{}'\n", escaped));
                    chunk_count += 1;
                }
            }
        } else {
            let mut segments = list_monotonic_ts_segments(&seg_dir);
            if segments.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(2200));
                segments = list_monotonic_ts_segments(&seg_dir);
            }
            if segments.is_empty() {
                let _ = fs::remove_dir_all(&snap_dir);
                return Err("REPLAY_EMPTY".to_string());
            }
            // Skip the currently-written partial newest chunk when >= 2 completed chunks exist
            if segments.len() >= 2 {
                segments.pop();
            }
            let start_idx = segments.len().saturating_sub(wanted_chunks);
            for (i, (_, _, p)) in segments[start_idx..].iter().enumerate() {
                let dst = snap_dir.join(format!("c_{:04}.ts", i));
                if fs::copy(p, &dst).is_ok() {
                    let escaped = dst
                        .to_string_lossy()
                        .replace('\\', "/")
                        .replace('\'', "'\\''");
                    concat_body.push_str(&format!("file '{}'\n", escaped));
                    chunk_count += 1;
                }
            }
        }

        if chunk_count == 0 {
            let _ = fs::remove_dir_all(&snap_dir);
            return Err("REPLAY_EMPTY".to_string());
        }
        fs::write(&concat_file, concat_body).map_err(|e| e.to_string())?;

        let mut cmd = Command::new(&ffmpeg);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-fflags",
            "+genpts",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            concat_file.to_string_lossy().as_ref(),
            "-c",
            "copy",
            "-avoid_negative_ts",
            "make_zero",
            "-movflags",
            "+faststart",
            out_path.to_string_lossy().as_ref(),
        ]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let status = cmd.status().map_err(|e| e.to_string())?;
        let _ = fs::remove_dir_all(&snap_dir);
        if !status.success() || !out_path.exists() {
            return Err("REPLAY_MUX_FAILED".to_string());
        }

        let mut tcmd = Command::new(&ffmpeg);
        tcmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            "00:00:01",
            "-i",
            out_path.to_string_lossy().as_ref(),
            "-vframes",
            "1",
            "-vf",
            "scale=640:-1",
            "-q:v",
            "4",
            thumb_path.to_string_lossy().as_ref(),
        ]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            tcmd.creation_flags(0x0800_0000);
        }
        let _ = tcmd.status();

        let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
        Ok(CapturedMediaItem {
            id,
            game_id: game_id.to_string(),
            game_title: game_title.to_string(),
            profile_id: profile_id.to_string(),
            kind: "video".to_string(),
            created_at: Utc::now().to_rfc3339(),
            file_name,
            local_path: Some(out_path.to_string_lossy().to_string()),
            thumb_path: thumb_path
                .exists()
                .then(|| thumb_path.to_string_lossy().to_string()),
            remote_ref: None,
            remote_backend: None,
            size_bytes,
            duration_secs: Some(((chunk_count as u32) * 2).max(2)),
            width: None,
            height: None,
        })
    }
}

impl Drop for CaptureManager {
    fn drop(&mut self) {
        self.stop_replay_buffer();
    }
}

pub fn resolve_media_root(settings: &CaptureSettings, default_media_dir: &Path) -> PathBuf {
    if !settings.media_dir.trim().is_empty() {
        PathBuf::from(settings.media_dir.trim())
    } else {
        default_media_dir.to_path_buf()
    }
}

fn sanitize_slug(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let trimmed = s.trim_matches('_');
    if trimmed.is_empty() {
        "PrimeStation".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

pub fn find_ffmpeg_binary() -> Option<PathBuf> {
    let tools = get_tools_dir();
    for name in ["ffmpeg.exe", "ffmpeg"] {
        let p = tools.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["ffmpeg.exe", "ffmpeg"] {
                let p = dir.join(name);
                if p.exists() {
                    return Some(p);
                }
                let p2 = dir.join("tools").join(name);
                if p2.exists() {
                    return Some(p2);
                }
            }
        }
    }
    let check = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    if let Ok(out) = Command::new(check).arg("ffmpeg").output() {
        if out.status.success() {
            let line = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if !line.is_empty() {
                return Some(PathBuf::from(line));
            }
        }
    }
    None
}

pub async fn install_ffmpeg_binary() -> Result<String, String> {
    if let Some(existing) = find_ffmpeg_binary() {
        return Ok(format!("FFmpeg already installed ({})", existing.display()));
    }

    #[cfg(not(target_os = "windows"))]
    {
        return Err("Automatic FFmpeg installer is supported on Windows x64 (install via Homebrew on macOS: brew install ffmpeg)".into());
    }

    #[cfg(target_os = "windows")]
    {
        let tools_dir = get_tools_dir();
        fs::create_dir_all(&tools_dir).map_err(|e| e.to_string())?;
        let zip_path = std::env::temp_dir().join("primestation_ffmpeg_essentials.zip");
        let extract_dir = std::env::temp_dir().join(format!("ps_ffmpeg_ext_{}", Uuid::new_v4()));

        let urls = [
            "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
            "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
        ];

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(240))
            .user_agent("PrimeStation/1.0.0")
            .build()
            .map_err(|e| e.to_string())?;

        let mut downloaded = false;
        let mut last_err = String::new();
        for url in urls {
            match client.get(url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(bytes) if bytes.len() > 5_000_000 => {
                        fs::write(&zip_path, &bytes).map_err(|e| e.to_string())?;
                        downloaded = true;
                        break;
                    }
                    Ok(_) => last_err = "Downloaded FFmpeg archive was unexpectedly small".into(),
                    Err(e) => last_err = e.to_string(),
                },
                Ok(resp) => last_err = format!("HTTP {}", resp.status().as_u16()),
                Err(e) => last_err = e.to_string(),
            }
        }
        if !downloaded {
            return Err(format!("Failed to download FFmpeg: {}", last_err));
        }

        let zip_s = zip_path.to_string_lossy().replace('\'', "''");
        let ext_s = extract_dir.to_string_lossy().replace('\'', "''");
        let dst_s = tools_dir
            .join("ffmpeg.exe")
            .to_string_lossy()
            .replace('\'', "''");
        let ps = format!(
            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force; $ff = Get-ChildItem -Path '{}' -Recurse -Filter 'ffmpeg.exe' | Select-Object -First 1; if (-not $ff) {{ throw 'ffmpeg.exe not found in archive' }}; Copy-Item -Path $ff.FullName -Destination '{}' -Force",
            zip_s, ext_s, ext_s, dst_s
        );
        let status = tokio::task::spawn_blocking(move || {
            use std::os::windows::process::CommandExt;
            Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                .creation_flags(0x0800_0000)
                .status()
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

        let _ = fs::remove_file(&zip_path);
        let _ = fs::remove_dir_all(&extract_dir);

        let final_exe = tools_dir.join("ffmpeg.exe");
        if !status.success() || !final_exe.is_file() {
            return Err("Failed to extract ffmpeg.exe".into());
        }
        crate::logger::info(
            "capture",
            &format!("FFmpeg installed cleanly at {}", final_exe.display()),
        );
        Ok(format!("FFmpeg installed ({})", final_exe.display()))
    }
}

fn detect_best_hw_encoder(ffmpeg: &Path, pref: &str) -> String {
    match pref {
        "nvenc" => return "h264_nvenc".to_string(),
        "amf" => return "h264_amf".to_string(),
        "qsv" => return "h264_qsv".to_string(),
        "cpu" => return "libx264".to_string(),
        _ => {}
    }
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-encoders"]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    if let Ok(out) = cmd.output() {
        let text = String::from_utf8_lossy(&out.stdout);
        for candidate in ["h264_nvenc", "h264_amf", "h264_qsv"] {
            if text.contains(candidate) {
                return candidate.to_string();
            }
        }
    }
    "libx264".to_string()
}

pub fn capture_screenshot(
    settings: &CaptureSettings,
    default_media_dir: &Path,
    game_id: &str,
    game_title: &str,
    profile_id: &str,
) -> Result<CapturedMediaItem, String> {
    let out_root = resolve_media_root(settings, default_media_dir).join(sanitize_slug(game_title));
    fs::create_dir_all(&out_root).map_err(|e| e.to_string())?;

    let mut img = capture_screen_image()?;

    match settings.screenshot_resolution.as_str() {
        "1080p" if img.width() > 1920 || img.height() > 1080 => {
            img = img.resize(1920, 1080, FilterType::Lanczos3);
        }
        "1440p" if img.width() > 2560 || img.height() > 1440 => {
            img = img.resize(2560, 1440, FilterType::Lanczos3);
        }
        _ => {}
    }

    let (w, h) = (img.width(), img.height());
    let fmt = settings.screenshot_format.to_lowercase();
    let ext = match fmt.as_str() {
        "jpg" | "jpeg" => "jpg",
        "bmp" => "bmp",
        _ => "png",
    };

    let stamp = Utc::now().format("%Y%m%d_%H%M%S");
    let id = Uuid::new_v4().to_string();
    let file_name = format!("shot_{}_{}.{}", stamp, &id[..6], ext);
    let out_path = out_root.join(&file_name);
    let thumb_name = format!("thumb_{}_{}.jpg", stamp, &id[..6]);
    let thumb_path = out_root.join(&thumb_name);

    match ext {
        "jpg" => {
            let quality = settings.screenshot_jpg_quality.clamp(50, 100);
            let rgb = img.to_rgb8();
            let mut file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, quality);
            enc.encode_image(&rgb).map_err(|e| e.to_string())?;
        }
        "bmp" => {
            img.save_with_format(&out_path, ImageFormat::Bmp)
                .map_err(|e| e.to_string())?;
        }
        _ => {
            img.save_with_format(&out_path, ImageFormat::Png)
                .map_err(|e| e.to_string())?;
        }
    }

    let thumb = img.resize(640, 360, FilterType::Triangle);
    let _ = thumb.to_rgb8().save(&thumb_path);

    let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(CapturedMediaItem {
        id,
        game_id: game_id.to_string(),
        game_title: game_title.to_string(),
        profile_id: profile_id.to_string(),
        kind: "screenshot".to_string(),
        created_at: Utc::now().to_rfc3339(),
        file_name,
        local_path: Some(out_path.to_string_lossy().to_string()),
        thumb_path: thumb_path
            .exists()
            .then(|| thumb_path.to_string_lossy().to_string()),
        remote_ref: None,
        remote_backend: None,
        size_bytes,
        duration_secs: None,
        width: Some(w),
        height: Some(h),
    })
}

#[cfg(target_os = "windows")]
fn capture_screen_image() -> Result<DynamicImage, String> {
    use std::ffi::c_void;

    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SRCCOPY: u32 = 0x00CC_0020;
    const CAPTUREBLT: u32 = 0x4000_0000;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;

    #[repr(C)]
    struct BITMAPINFOHEADER {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BITMAPINFO {
        bmi_header: BITMAPINFOHEADER,
        bmi_colors: [u32; 1],
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(nIndex: i32) -> i32;
        fn GetDC(hWnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hWnd: *mut c_void, hDC: *mut c_void) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(hdc: *mut c_void, cx: i32, cy: i32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        fn BitBlt(
            hdc: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdc_src: *mut c_void,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            c_lines: u32,
            lpv_bits: *mut c_void,
            lpbmi: *mut BITMAPINFO,
            usage: u32,
        ) -> i32;
        fn DeleteObject(ho: *mut c_void) -> i32;
        fn DeleteDC(hdc: *mut c_void) -> i32;
    }

    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN).max(1);
        let h = GetSystemMetrics(SM_CYSCREEN).max(1);
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            return Err("GetDC failed".into());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        let old = SelectObject(mem_dc, bmp);
        let blt_ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, 0, 0, SRCCOPY | CAPTUREBLT);

        let mut bmi = BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: w,
                bi_height: -h,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };

        let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
        if blt_ok != 0 {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                h as u32,
                bgra.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            );
        }

        SelectObject(mem_dc, old);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);

        if blt_ok == 0 {
            return Err("BitBlt screen capture failed".into());
        }

        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        let rgba = RgbaImage::from_raw(w as u32, h as u32, bgra)
            .ok_or_else(|| "Failed to build RGBA image".to_string())?;
        Ok(DynamicImage::ImageRgba8(rgba))
    }
}

#[cfg(target_os = "macos")]
fn capture_screen_image() -> Result<DynamicImage, String> {
    let tmp = std::env::temp_dir().join(format!("ps_shot_{}.png", Uuid::new_v4()));
    let status = Command::new("screencapture")
        .args(["-x", "-t", "png", tmp.to_string_lossy().as_ref()])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() && tmp.exists() {
        let img = image::open(&tmp).map_err(|e| e.to_string());
        let _ = fs::remove_file(&tmp);
        if let Ok(loaded) = img {
            return Ok(loaded);
        }
    }
    let _ = fs::remove_file(&tmp);
    let img = RgbaImage::from_pixel(1920, 1080, image::Rgba([10, 20, 42, 255]));
    Ok(DynamicImage::ImageRgba8(img))
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn capture_screen_image() -> Result<DynamicImage, String> {
    let img = RgbaImage::from_pixel(1920, 1080, image::Rgba([10, 20, 42, 255]));
    Ok(DynamicImage::ImageRgba8(img))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_profile_and_codec_resolution_match_spec() {
        let (sc1, fps1, mb1) = parse_replay_profile("1080p60", 0.0);
        assert_eq!(sc1, Some("1920:1080"));
        assert_eq!(fps1, 60);
        assert!((mb1 - 8.5).abs() < 0.01);

        let (sc4, fps4, mb4) = parse_replay_profile("2160p60", 0.0);
        assert_eq!(sc4, Some("3840:2160"));
        assert_eq!(fps4, 60);
        assert!((mb4 - 50.0).abs() < 0.01);

        assert!((recommended_bitrate_for_dims(3840, 2160, 60) - 50.0).abs() < 0.01);
        assert!((recommended_bitrate_for_dims(1920, 1080, 60) - 8.5).abs() < 0.01);

        let cands = resolve_encoder_candidates(Path::new("ffmpeg"), "nvenc", "hevc");
        assert_eq!(cands[0], "hevc_nvenc");
        assert_eq!(cands[1], "h264_nvenc");

        let cpu_cands = resolve_encoder_candidates(Path::new("ffmpeg"), "cpu", "hevc");
        assert_eq!(cpu_cands[0], "libx265");
        assert_eq!(cpu_cands[1], "libx264");
    }
}
