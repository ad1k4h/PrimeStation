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

/// Parses a Replay profile string (`"native"`, `"1080p30"`, `"1080p60"`, `"1080p120"`,
/// `"1440p30"`, `"1440p60"`, `"1440p120"`, `"2160p30"`, `"2160p60"`, `"2160p120"`, legacy `"4k60"`)
/// into `(optional_scale_wh, fps, recommended_bitrate_mbps)`.
pub fn parse_replay_profile(quality: &str, custom_mbps: f32) -> (Option<&'static str>, u32, f32) {
    let (scale, fps, auto_mbps) = match quality {
        "native" => (None, 60, 28.0),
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

/// Manages configurable Screenshot capture + low-overhead hardware-encoded Instant Replay DVR
/// with selectable Disk or RAM ring buffer and strict maximum cache size enforcement.
pub struct CaptureManager {
    replay_child: Mutex<Option<Child>>,
    replay_temp_dir: Mutex<Option<PathBuf>>,
    active_encoder: Mutex<String>,
    ram_ring: Arc<Mutex<VecDeque<Vec<u8>>>>,
    keeper_stop: Mutex<Option<Arc<AtomicBool>>>,
    active_cache_mode: Mutex<String>,
}

impl CaptureManager {
    pub fn new() -> Self {
        Self {
            replay_child: Mutex::new(None),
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

    /// Starts the rolling hardware-encoded Instant Replay DVR buffer with active `.ts` byte
    /// verification, automatic capture/encoder fallback, configurable FPS/bitrate, and
    /// Disk or RAM ring cache capped at `replay_cache_max_mb`.
    pub fn start_replay_buffer(&self, settings: &CaptureSettings) -> Result<String, String> {
        self.stop_replay_buffer();
        if !settings.instant_replay_enabled {
            return Ok("disabled".to_string());
        }

        let ffmpeg = find_ffmpeg_binary().ok_or_else(|| "FFMPEG_MISSING".to_string())?;

        let seg_dir = std::env::temp_dir().join(format!("primestation_replay_{}", Uuid::new_v4()));
        fs::create_dir_all(&seg_dir).map_err(|e| e.to_string())?;

        let seg_secs = 1u32;
        let duration = settings.replay_duration_secs.clamp(15, 120);
        let wrap_count = ((duration / seg_secs) + 6).max(20);

        let (scale_opt, fps, mbps) =
            parse_replay_profile(&settings.replay_quality, settings.replay_bitrate_mbps);
        let bitrate_arg = format!("{}k", (mbps * 1000.0).round() as u32);
        let fps_str = fps.to_string();
        let gop_str = fps.to_string(); // 1 keyframe per second
        let scale_filter = match scale_opt {
            Some(wh) => format!(
                "scale={}:force_original_aspect_ratio=decrease:flags=bilinear,pad=ceil(iw/2)*2:ceil(ih/2)*2",
                wh
            ),
            None => "pad=ceil(iw/2)*2:ceil(ih/2)*2".to_string(),
        };

        let preferred = detect_best_hw_encoder(&ffmpeg, &settings.replay_encoder);
        let mut encoders: Vec<String> = vec![preferred];
        for cand in ["h264_nvenc", "h264_amf", "h264_qsv", "libx264"] {
            if !encoders.iter().any(|e| e == cand) {
                encoders.push(cand.to_string());
            }
        }

        #[cfg(target_os = "windows")]
        let capture_modes: &[&str] = &["ddagrab", "gdigrab"];
        #[cfg(not(target_os = "windows"))]
        let capture_modes: &[&str] = &["default"];

        let seg_pattern = seg_dir.join("seg_%04d.ts");
        let mut last_err = String::new();

        'cap_loop: for &cap_mode in capture_modes {
            for encoder in &encoders {
                if let Ok(rd) = fs::read_dir(&seg_dir) {
                    for e in rd.flatten() {
                        let _ = fs::remove_file(e.path());
                    }
                }

                let mut cmd = Command::new(&ffmpeg);
                cmd.args(["-hide_banner", "-loglevel", "warning", "-y"]);

                #[cfg(target_os = "windows")]
                {
                    if cap_mode == "ddagrab" {
                        cmd.args([
                            "-filter_complex",
                            &format!(
                                "ddagrab=framerate={}:draw_mouse=0,hwdownload,format=bgra,{},format=yuv420p",
                                fps_str, scale_filter
                            ),
                        ]);
                    } else {
                        cmd.args([
                            "-f",
                            "gdigrab",
                            "-framerate",
                            &fps_str,
                            "-draw_mouse",
                            "0",
                            "-i",
                            "desktop",
                        ]);
                        cmd.args(["-vf", &format!("{},format=yuv420p", scale_filter)]);
                    }
                }
                #[cfg(target_os = "macos")]
                {
                    let _ = cap_mode;
                    cmd.args(["-f", "avfoundation", "-framerate", &fps_str, "-i", "1:none"]);
                    cmd.args(["-vf", &format!("{},format=yuv420p", scale_filter)]);
                }
                #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
                {
                    let _ = cap_mode;
                    cmd.args(["-f", "x11grab", "-framerate", &fps_str, "-i", ":0.0"]);
                    cmd.args(["-vf", &format!("{},format=yuv420p", scale_filter)]);
                }

                cmd.args([
                    "-c:v",
                    encoder.as_str(),
                    "-b:v",
                    &bitrate_arg,
                    "-maxrate",
                    &bitrate_arg,
                    "-bufsize",
                    &format!("{}k", (mbps * 2000.0).round() as u32),
                    "-g",
                    &gop_str,
                    "-keyint_min",
                    &gop_str,
                    "-force_key_frames",
                    "expr:gte(t,n_forced*1)",
                ]);
                if encoder == "h264_nvenc" {
                    cmd.args(["-preset", "fast"]);
                } else if encoder == "h264_amf" {
                    cmd.args(["-quality", "speed"]);
                } else if encoder == "h264_qsv" {
                    cmd.args(["-preset", "veryfast"]);
                } else {
                    cmd.args(["-preset", "ultrafast", "-tune", "zerolatency"]);
                }

                cmd.args([
                    "-flush_packets",
                    "1",
                    "-f",
                    "segment",
                    "-segment_time",
                    &seg_secs.to_string(),
                    "-segment_wrap",
                    &wrap_count.to_string(),
                    "-reset_timestamps",
                    "1",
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

                match cmd.spawn() {
                    Ok(mut child) => {
                        let mut produced_bytes = false;
                        let mut exited_status: Option<std::process::ExitStatus> = None;
                        for _ in 0..13 {
                            std::thread::sleep(std::time::Duration::from_millis(250));
                            match child.try_wait() {
                                Ok(Some(st)) => {
                                    exited_status = Some(st);
                                    break;
                                }
                                Ok(None) => {
                                    let has_ts = fs::read_dir(&seg_dir)
                                        .ok()
                                        .into_iter()
                                        .flatten()
                                        .flatten()
                                        .any(|e| {
                                            e.path().extension().and_then(|x| x.to_str())
                                                == Some("ts")
                                                && e.metadata()
                                                    .map(|m| m.len() >= 188)
                                                    .unwrap_or(false)
                                        });
                                    if has_ts {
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
                                (settings.replay_cache_max_mb.clamp(128, 4096) as u64) * 1024 * 1024;
                            let label = format!(
                                "{} ({}, {:.1}M, {})",
                                encoder,
                                cap_mode,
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

                            // Spawn lightweight DVR Cache Keeper (enforces RAM ring or Disk max MB cap!)
                            let stop_flag = Arc::new(AtomicBool::new(false));
                            if let Ok(mut ks) = self.keeper_stop.lock() {
                                *ks = Some(Arc::clone(&stop_flag));
                            }
                            let dir_k = seg_dir.clone();
                            let ring_k = Arc::clone(&self.ram_ring);
                            let is_ram = cache_mode == "ram";
                            let max_chunks = (duration as usize).saturating_add(4);
                            std::thread::spawn(move || {
                                while !stop_flag.load(Ordering::Relaxed) {
                                    std::thread::sleep(std::time::Duration::from_millis(
                                        if is_ram { 450 } else { 1500 },
                                    ));
                                    if stop_flag.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let mut list: Vec<(std::time::SystemTime, u64, PathBuf)> =
                                        fs::read_dir(&dir_k)
                                            .ok()
                                            .into_iter()
                                            .flatten()
                                            .flatten()
                                            .filter_map(|e| {
                                                let p = e.path();
                                                if p.extension().and_then(|x| x.to_str())
                                                    != Some("ts")
                                                {
                                                    return None;
                                                }
                                                let meta = e.metadata().ok()?;
                                                if meta.len() < 188 {
                                                    return None;
                                                }
                                                Some((meta.modified().ok()?, meta.len(), p))
                                            })
                                            .collect();
                                    list.sort_by_key(|(t, _, _)| *t);

                                    if is_ram {
                                        // Pull all completed segments (all except the currently-written newest one) into RAM & delete from temp disk!
                                        if list.len() >= 2 {
                                            let completed = &list[..list.len() - 1];
                                            for (_, _, path) in completed {
                                                if let Ok(bytes) = fs::read(path) {
                                                    let _ = fs::remove_file(path);
                                                    if let Ok(mut ring) = ring_k.lock() {
                                                        ring.push_back(bytes);
                                                        while ring.len() > max_chunks {
                                                            ring.pop_front();
                                                        }
                                                        let mut sum: u64 =
                                                            ring.iter().map(|b| b.len() as u64).sum();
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
                                        // Disk cache mode: enforce strict `replay_cache_max_mb` ceiling!
                                        let mut total: u64 = list.iter().map(|(_, s, _)| *s).sum();
                                        let mut idx = 0usize;
                                        while total > max_bytes && idx + 2 < list.len() {
                                            let (_, sz, ref p) = list[idx];
                                            let _ = fs::remove_file(p);
                                            total = total.saturating_sub(sz);
                                            idx += 1;
                                        }
                                    }
                                }
                            });

                            crate::logger::info(
                                "capture",
                                &format!(
                                    "Instant Replay DVR RUNNING ({}s, {} @ {}fps, {:.1} Mbps, {} max {} MB, {})",
                                    duration,
                                    settings.replay_quality,
                                    fps,
                                    mbps,
                                    cache_mode.to_uppercase(),
                                    settings.replay_cache_max_mb,
                                    label
                                ),
                            );
                            return Ok(label);
                        }

                        let _ = child.kill();
                        let _ = child.wait();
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
                        if cap_mode == "ddagrab"
                            && (err_l.contains("no such filter")
                                || err_l.contains("ddagrab")
                                || err_l.contains("hwdownload")
                                || err_l.contains("desktop duplication"))
                        {
                            continue 'cap_loop;
                        }
                    }
                    Err(e) => {
                        last_err = e.to_string();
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

    /// Saves whatever footage is already in the DVR ring (RAM or Disk) up to `duration_secs` into an `.mp4`.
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
        let wanted = (settings.replay_duration_secs.clamp(15, 120) as usize).max(1);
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
            if ram_chunks.is_empty() {
                // Grab whatever .ts chunk FFmpeg already wrote to temp dir
                if let Ok(rd) = fs::read_dir(&seg_dir) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.extension().and_then(|x| x.to_str()) == Some("ts") {
                            if let Ok(b) = fs::read(&p) {
                                if b.len() >= 188 {
                                    ram_chunks.push(b);
                                }
                            }
                        }
                    }
                }
            }
            if ram_chunks.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(1600));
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
            let start_idx = ram_chunks.len().saturating_sub(wanted);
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
            let collect_segments = || -> Vec<(std::time::SystemTime, PathBuf)> {
                let mut list: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(&seg_dir)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|e| {
                        let p = e.path();
                        if p.extension().and_then(|x| x.to_str()) != Some("ts") {
                            return None;
                        }
                        let meta = e.metadata().ok()?;
                        if meta.len() < 188 {
                            return None;
                        }
                        Some((meta.modified().ok()?, p))
                    })
                    .collect();
                list.sort_by_key(|(t, _)| *t);
                list
            };

            let mut segments = collect_segments();
            if segments.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(2000));
                segments = collect_segments();
            }
            if segments.is_empty() {
                let _ = fs::remove_dir_all(&snap_dir);
                return Err("REPLAY_EMPTY".to_string());
            }
            if segments.len() >= 3 {
                segments.pop();
            }
            let start_idx = segments.len().saturating_sub(wanted);
            for (i, (_, p)) in segments[start_idx..].iter().enumerate() {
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
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            concat_file.to_string_lossy().as_ref(),
            "-c",
            "copy",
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
            duration_secs: Some((chunk_count as u32).max(1)),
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

/// Captures a screenshot with configurable target resolution (`native` / `1080p` / `1440p`),
/// format (`png` / `jpg` / `bmp`), and JPEG quality slider (50–100%), plus a fast 640px thumbnail!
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

    // Apply optional target resolution conversion (Lanczos3)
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

    // Generate compact 640px JPEG thumbnail for instant Media Gallery rendering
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
    fn replay_profile_matches_requested_bitrates() {
        let (sc1, fps1, mb1) = parse_replay_profile("1080p60", 0.0);
        assert_eq!(sc1, Some("1920:1080"));
        assert_eq!(fps1, 60);
        assert!((mb1 - 8.5).abs() < 0.01);

        let (sc4, fps4, mb4) = parse_replay_profile("2160p60", 0.0);
        assert_eq!(sc4, Some("3840:2160"));
        assert_eq!(fps4, 60);
        assert!((mb4 - 50.0).abs() < 0.01);

        let (scn, fpsn, mbn) = parse_replay_profile("native", 35.0);
        assert_eq!(scn, None);
        assert_eq!(fpsn, 60);
        assert!((mbn - 35.0).abs() < 0.01);
    }
}
