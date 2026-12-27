#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

//! Zero-Injection Real-Time Game FPS & Frametime Tracker (Windows ETW DXGI / D3D9 / DxgKrnl).
//!
//! Uses official Windows Event Tracing (`advapi32.dll` `StartTraceW` / `EnableTraceEx2` /
//! `OpenTraceW` / `ProcessTrace`) with TRUE kernel QPC timestamps (`EVENT_HEADER.time_stamp`),
//! matching Intel PresentMon & NVIDIA FrameView accuracy with ZERO DLL injection and ZERO
//! anti-cheat risk!
//!
//! Tracks DX9, DX11, DX12, Windows 11 Flip Model / MPO (`PresentMultiplaneOverlay`), Vulkan,
//! and OpenGL across multi-process launchers (Steam / Epic / Rockstar / UE5 bootstrappers).
//! Runs ONLY while the Diagnostic Overlay is enabled & FPS display is active (0% CPU when off).

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, Default)]
pub struct FpsSnapshot {
    pub fps: Option<u32>,
    pub frametime_ms: Option<f32>,
    pub low_1_fps: Option<u32>,
    pub low_01_fps: Option<u32>,
    pub min_fps: Option<u32>,
    pub avg_fps: Option<u32>,
    pub max_fps: Option<u32>,
}

/// Completed full-session gameplay benchmark computed from ETW frame intervals on game exit.
#[derive(Debug, Clone)]
pub struct SessionBenchmarkResult {
    pub avg_fps: f32,
    pub low_1_fps: f32,
    pub low_01_fps: f32,
    pub max_fps: f32,
    pub avg_frametime_ms: f32,
    pub p99_frametime_ms: f32,
    pub smoothness_score: u8,
    pub fps_buckets: [u8; 5],
    pub total_frames: u64,
    pub sample_seconds: u64,
}

fn percentile_low_fps(intervals_us: &[u32], worst_fraction: f64) -> Option<f32> {
    if intervals_us.len() < 10 {
        return None;
    }
    let mut sorted = intervals_us.to_vec();
    // Sort DESCENDING so index 0..k are the slowest (worst) frame intervals!
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    // Standard Intel PresentMon / CapFrameX 1% & 0.1% Low FPS:
    // average of the slowest k frames (top 1% or top 0.1%, at least 1 frame)
    let k = ((sorted.len() as f64) * worst_fraction).ceil().max(1.0) as usize;
    let k = k.min(sorted.len());
    let sum_us: u64 = sorted[..k].iter().map(|&v| v as u64).sum();
    let avg_worst_us = sum_us as f64 / k as f64;
    if avg_worst_us <= 0.0 {
        return None;
    }
    let fps = (1_000_000.0 / avg_worst_us).clamp(1.0, 9999.0);
    Some(((fps * 10.0).round() as f32) / 10.0)
}

/// Rolling QPC present-timestamp ring buffer computing exact live FPS, frametime (ms),
/// true rolling 1% Low / 0.1% Low FPS, 10-second rolling min/avg/max FPS, AND a bounded
/// full-session benchmark accumulator cleanly across any frame rate (10–1000+ FPS).
///
/// Handles out-of-order multi-CPU ETW buffer flushes AND deduplicates simultaneous DXGI + DxgKrnl
/// notifications for the same rendered frame (~0.05–0.8ms apart) so FPS is NEVER double-counted!
pub struct FpsRingBuffer {
    presents_us: Vec<u64>,
    rolling_intervals_us: VecDeque<u32>,
    fps_history: VecDeque<(u64, u32)>,
    last_present_us: u64,
    // Full-session benchmark accumulator (persisted into per-game performance history!)
    session_first_us: u64,
    session_total_frames: u64,
    session_total_us: u64,
    session_intervals_us: Vec<u32>,
    session_rng_state: u64,
}

impl FpsRingBuffer {
    pub fn new() -> Self {
        Self {
            presents_us: Vec::with_capacity(256),
            rolling_intervals_us: VecDeque::with_capacity(1200),
            fps_history: VecDeque::with_capacity(64),
            last_present_us: 0,
            session_first_us: 0,
            session_total_frames: 0,
            session_total_us: 0,
            session_intervals_us: Vec::with_capacity(4096),
            session_rng_state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    fn record_interval_us(&mut self, ts_us: u64, dt_us: u64) {
        // Ignore sub-1ms duplicates (>1000 FPS) and multi-second loading-screen stalls (>500ms / <2 FPS)
        if dt_us < 1_000 || dt_us > 500_000 {
            return;
        }
        let dt32 = dt_us as u32;

        // 1. Rolling 1200-frame buffer for live HUD 1% Low & 0.1% Low
        if self.rolling_intervals_us.len() >= 1200 {
            self.rolling_intervals_us.pop_front();
        }
        self.rolling_intervals_us.push_back(dt32);

        // 2. Full-session benchmark accumulator (skips initial 5s intro/loading warmup!)
        if self.session_first_us == 0 {
            self.session_first_us = ts_us;
            return;
        }
        if ts_us.saturating_sub(self.session_first_us) < 5_000_000 {
            return;
        }
        self.session_total_frames += 1;
        self.session_total_us += dt_us;

        const MAX_SESSION_SAMPLES: usize = 16_384;
        if self.session_intervals_us.len() < MAX_SESSION_SAMPLES {
            self.session_intervals_us.push(dt32);
        } else {
            // Fast deterministic reservoir sampling (Algorithm R) so hours-long sessions stay exact in <64KB!
            self.session_rng_state = self
                .session_rng_state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let idx = (self.session_rng_state % self.session_total_frames) as usize;
            if idx < MAX_SESSION_SAMPLES {
                self.session_intervals_us[idx] = dt32;
            }
        }
    }

    /// Inserts a kernel QPC timestamp (microseconds) in sorted order while deduplicating
    /// duplicate provider hits for the same frame (within 1.0ms, i.e. >1000 FPS).
    pub fn push_present_us(&mut self, ts_us: u64) {
        if ts_us == 0 {
            return;
        }

        // Fast path: chronological arrival (common case)
        if let Some(&back) = self.presents_us.last() {
            if ts_us >= back {
                let dt = ts_us.saturating_sub(back);
                // Deduplicate same-frame DXGI + DxgKrnl firing within 1000 us (1.0 ms)
                if dt < 1_000 {
                    return;
                }
                self.presents_us.push(ts_us);
                self.record_interval_us(ts_us, dt);
            } else {
                // Out-of-order arrival from another CPU's ETW buffer -> binary-search insert + dedup!
                match self.presents_us.binary_search(&ts_us) {
                    Ok(_) => return,
                    Err(pos) => {
                        if pos > 0 && ts_us.saturating_sub(self.presents_us[pos - 1]) < 1_000 {
                            return;
                        }
                        if pos < self.presents_us.len()
                            && self.presents_us[pos].saturating_sub(ts_us) < 1_000
                        {
                            return;
                        }
                        self.presents_us.insert(pos, ts_us);
                    }
                }
            }
        } else {
            self.presents_us.push(ts_us);
            if self.session_first_us == 0 {
                self.session_first_us = ts_us;
            }
        }

        if ts_us > self.last_present_us {
            self.last_present_us = ts_us;
        }

        // Keep last 1.6s of frame timestamps (gives smooth 1.0s measurement even with 1s ETW flush)
        let cutoff = self.last_present_us.saturating_sub(1_600_000);
        if self.presents_us.len() > 8 && self.presents_us[0] < cutoff {
            let drop_n = self.presents_us.partition_point(|&t| t < cutoff);
            if drop_n > 0 {
                self.presents_us.drain(0..drop_n);
            }
        }
        if self.presents_us.len() > 2048 {
            let excess = self.presents_us.len() - 2048;
            self.presents_us.drain(0..excess);
        }
    }

    pub fn clear(&mut self) {
        self.presents_us.clear();
        self.rolling_intervals_us.clear();
        self.fps_history.clear();
        self.last_present_us = 0;
    }

    pub fn clear_all(&mut self) {
        self.clear();
        self.session_first_us = 0;
        self.session_total_frames = 0;
        self.session_total_us = 0;
        self.session_intervals_us.clear();
    }

    pub fn session_frame_count(&self) -> u64 {
        self.session_total_frames
    }

    pub fn finish_session_benchmark(&self) -> Option<SessionBenchmarkResult> {
        if self.session_total_frames < 120 || self.session_total_us < 6_000_000 {
            return None;
        }
        let sample_seconds = (self.session_total_us / 1_000_000).max(1);
        let avg_fps_raw = (self.session_total_frames as f64) * 1_000_000.0
            / (self.session_total_us as f64);
        let avg_fps = ((avg_fps_raw.clamp(1.0, 9999.0) * 10.0).round() as f32) / 10.0;
        let low_1 = percentile_low_fps(&self.session_intervals_us, 0.01)
            .unwrap_or(avg_fps)
            .min(avg_fps);
        let low_01 = percentile_low_fps(&self.session_intervals_us, 0.001)
            .unwrap_or(low_1)
            .min(low_1);

        // Compute Peak FPS (98th percentile fastest steady frames), Frametimes, Smoothness & Distribution!
        let mut asc = self.session_intervals_us.clone();
        asc.sort_unstable();
        let fast_idx = ((asc.len() as f64) * 0.02).floor() as usize;
        let fast_us = asc.get(fast_idx).copied().unwrap_or(16_667).max(1_000);
        let max_fps = (((1_000_000.0 / fast_us as f64).clamp(avg_fps as f64, 9999.0) * 10.0)
            .round() as f32)
            / 10.0;

        let avg_frametime_ms = ((1000.0 / avg_fps.max(1.0)) * 10.0).round() / 10.0;
        let p99_frametime_ms = ((1000.0 / low_1.max(1.0)) * 10.0).round() / 10.0;

        let median_us = asc.get(asc.len() / 2).copied().unwrap_or(16_667).max(1_000);
        let stutter_thresh = (median_us as u64).saturating_mul(2).max(25_000);
        let smooth_frames = asc
            .iter()
            .filter(|&&us| (us as u64) <= stutter_thresh)
            .count();
        let pacing_ratio = (smooth_frames as f64) / (asc.len().max(1) as f64);
        let low_ratio = (low_1 as f64 / avg_fps.max(1.0) as f64).clamp(0.0, 1.0);
        let smoothness_score = ((pacing_ratio * 0.55 + low_ratio * 0.45) * 100.0)
            .round()
            .clamp(1.0, 100.0) as u8;

        let mut counts = [0u64; 5];
        for &us in &asc {
            let f = 1_000_000.0 / (us.max(1) as f64);
            if f < 30.0 {
                counts[0] += 1;
            } else if f < 60.0 {
                counts[1] += 1;
            } else if f < 90.0 {
                counts[2] += 1;
            } else if f < 120.0 {
                counts[3] += 1;
            } else {
                counts[4] += 1;
            }
        }
        let n_tot = asc.len().max(1) as f64;
        let fps_buckets = [
            ((counts[0] as f64 / n_tot) * 100.0).round() as u8,
            ((counts[1] as f64 / n_tot) * 100.0).round() as u8,
            ((counts[2] as f64 / n_tot) * 100.0).round() as u8,
            ((counts[3] as f64 / n_tot) * 100.0).round() as u8,
            ((counts[4] as f64 / n_tot) * 100.0).round() as u8,
        ];

        Some(SessionBenchmarkResult {
            avg_fps,
            low_1_fps: low_1,
            low_01_fps: low_01,
            max_fps,
            avg_frametime_ms,
            p99_frametime_ms,
            smoothness_score,
            fps_buckets,
            total_frames: self.session_total_frames,
            sample_seconds,
        })
    }

    pub fn is_fresh(&self, now_us: u64) -> bool {
        self.last_present_us > 0
            && now_us.saturating_sub(self.last_present_us) <= 2_500_000
            && self.presents_us.len() >= 2
    }

    pub fn frame_count(&self) -> usize {
        self.presents_us.len()
    }

    pub fn compute(&mut self, now_us: u64) -> FpsSnapshot {
        // Stale guard: allow 2.5s slack so ETW 1s flush latency NEVER flickers to "—"
        let Some(&last_ts) = self.presents_us.last() else {
            return FpsSnapshot::default();
        };
        if now_us.saturating_sub(last_ts) > 2_500_000 {
            self.clear();
            return FpsSnapshot::default();
        }

        // Measure over the trailing 1.0s relative to `last_ts` (immune to ETW buffer delivery lag!)
        let win_start = last_ts.saturating_sub(1_000_000);
        let start_idx = self.presents_us.partition_point(|&t| t < win_start);
        let slice = &self.presents_us[start_idx..];
        if slice.len() < 2 {
            return FpsSnapshot::default();
        }

        let span_us = last_ts.saturating_sub(slice[0]);
        if span_us < 16_000 {
            return FpsSnapshot::default();
        }

        let intervals = (slice.len() - 1) as f64;
        let fps_f = (intervals * 1_000_000.0 / span_us as f64).clamp(1.0, 9999.0);
        let fps = fps_f.round() as u32;
        let frametime_ms = ((1000.0 / fps_f) * 10.0).round() as f32 / 10.0;

        let should_push_hist = self
            .fps_history
            .back()
            .map(|(t, _)| last_ts.saturating_sub(*t) >= 200_000)
            .unwrap_or(true);
        if should_push_hist {
            self.fps_history.push_back((last_ts, fps));
            let hist_cutoff = last_ts.saturating_sub(10_000_000);
            while let Some(&(t, _)) = self.fps_history.front() {
                if t < hist_cutoff {
                    self.fps_history.pop_front();
                } else {
                    break;
                }
            }
        }

        let mut min_v = fps;
        let mut max_v = fps;
        let mut sum_v = 0u64;
        let n = self.fps_history.len().max(1);
        for &(_, v) in &self.fps_history {
            if v < min_v {
                min_v = v;
            }
            if v > max_v {
                max_v = v;
            }
            sum_v += v as u64;
        }
        let avg_v = if self.fps_history.is_empty() {
            fps
        } else {
            (sum_v / n as u64) as u32
        };

        let rolling_slice: Vec<u32> = self.rolling_intervals_us.iter().copied().collect();
        let low_1 = percentile_low_fps(&rolling_slice, 0.01)
            .map(|v| (v.round() as u32).min(fps));
        let low_01 = percentile_low_fps(&rolling_slice, 0.001)
            .map(|v| (v.round() as u32).min(low_1.unwrap_or(fps)));

        FpsSnapshot {
            fps: Some(fps),
            frametime_ms: Some(frametime_ms),
            low_1_fps: low_1,
            low_01_fps: low_01,
            min_fps: Some(min_v),
            avg_fps: Some(avg_v),
            max_fps: Some(max_v),
        }
    }
}

/// Tracks per-PID present streams so multi-process launchers (Steam / Epic / Rockstar / UE5)
/// ALWAYS report live FPS cleanly for the actual foreground rendering game window!
pub struct MultiPidFpsTracker {
    by_pid: HashMap<u32, FpsRingBuffer>,
    last_prune_us: u64,
}

impl MultiPidFpsTracker {
    pub fn new() -> Self {
        Self {
            by_pid: HashMap::with_capacity(16),
            last_prune_us: 0,
        }
    }

    pub fn push_pid_present(&mut self, pid: u32, ts_us: u64) {
        if pid == 0 || ts_us == 0 {
            return;
        }
        self.by_pid
            .entry(pid)
            .or_insert_with(FpsRingBuffer::new)
            .push_present_us(ts_us);

        // Periodically drop stale PIDs that have zero session benchmark data
        if ts_us.saturating_sub(self.last_prune_us) >= 5_000_000 {
            self.last_prune_us = ts_us;
            self.by_pid
                .retain(|_, r| r.is_fresh(ts_us) || r.session_frame_count() >= 120);
        }
    }

    pub fn clear(&mut self) {
        self.by_pid.clear();
        self.last_prune_us = 0;
    }

    pub fn reset_sessions(&mut self) {
        for r in self.by_pid.values_mut() {
            r.clear_all();
        }
        self.by_pid.clear();
        self.last_prune_us = 0;
    }

    /// Extracts the primary game's completed full-session benchmark (Avg FPS, 1% Low, 0.1% Low)
    /// across all tracked non-self rendering PIDs, picking the PID with the most rendered frames!
    pub fn finish_best_session(&mut self, self_pid: u32) -> Option<SessionBenchmarkResult> {
        let best = self
            .by_pid
            .iter()
            .filter(|(&pid, _)| pid != 0 && pid != self_pid)
            .max_by_key(|(_, r)| r.session_frame_count())
            .and_then(|(_, r)| r.finish_session_benchmark());
        self.reset_sessions();
        best
    }

    /// Priority order:
    /// 1. Current foreground window PID (`fg_pid`, when != self_pid) -> 100% accurate for ALL games!
    /// 2. Tracked launched game PID (`target_pid`, when Overlay is temporarily focused on top!)
    /// 3. Most active non-self rendering process in the last 2.5s (handles launcher stubs seamlessly!)
    pub fn snapshot(
        &mut self,
        now_us: u64,
        fg_pid: u32,
        target_pid: u32,
        self_pid: u32,
    ) -> FpsSnapshot {
        // 1. Prefer foreground rendering window (unless it's PrimeStation itself)
        if fg_pid != 0 && fg_pid != self_pid {
            if let Some(ring) = self.by_pid.get_mut(&fg_pid) {
                let snap = ring.compute(now_us);
                if snap.fps.is_some() {
                    return snap;
                }
            }
        }

        // 2. Fallback to tracked launched game PID
        if target_pid != 0 && target_pid != self_pid {
            if let Some(ring) = self.by_pid.get_mut(&target_pid) {
                let snap = ring.compute(now_us);
                if snap.fps.is_some() {
                    return snap;
                }
            }
        }

        // 3. Fallback to highest-activity fresh rendering process (e.g. UE5 child process while Overlay is open)
        let mut best_pid: Option<u32> = None;
        let mut best_frames: usize = 0;
        for (&pid, ring) in &self.by_pid {
            if pid == self_pid || pid == 0 {
                continue;
            }
            if ring.is_fresh(now_us) {
                let fc = ring.frame_count();
                if fc > best_frames {
                    best_frames = fc;
                    best_pid = Some(pid);
                }
            }
        }
        if let Some(pid) = best_pid {
            if let Some(ring) = self.by_pid.get_mut(&pid) {
                return ring.compute(now_us);
            }
        }

        FpsSnapshot::default()
    }
}

pub struct FpsTracker {
    active: Arc<AtomicBool>,
    target_pid: Arc<AtomicU32>,
    fg_pid: Arc<AtomicU32>,
    streams: Arc<Mutex<MultiPidFpsTracker>>,
}

impl FpsTracker {
    pub fn new() -> Self {
        let active = Arc::new(AtomicBool::new(false));
        let target_pid = Arc::new(AtomicU32::new(0));
        let fg_pid = Arc::new(AtomicU32::new(0));
        let streams = Arc::new(Mutex::new(MultiPidFpsTracker::new()));

        #[cfg(target_os = "windows")]
        {
            let active_bg = Arc::clone(&active);
            let fg_bg = Arc::clone(&fg_pid);
            let streams_bg = Arc::clone(&streams);
            std::thread::Builder::new()
                .name("primestation-etw-fps".into())
                .spawn(move || {
                    win32_etw::run_etw_fps_supervisor(active_bg, fg_bg, streams_bg);
                })
                .ok();
        }

        Self {
            active,
            target_pid,
            fg_pid,
            streams,
        }
    }

    pub fn set_active(&self, active: bool) {
        let prev = self.active.swap(active, Ordering::SeqCst);
        if !active && prev {
            if let Ok(mut s) = self.streams.lock() {
                s.clear();
            }
        }
    }

    pub fn set_target_pid(&self, pid: u32) {
        self.target_pid.store(pid, Ordering::Relaxed);
    }

    pub fn begin_game_session(&self) {
        if let Ok(mut s) = self.streams.lock() {
            s.reset_sessions();
        }
        self.active.store(true, Ordering::SeqCst);
    }

    pub fn finish_game_session(&self) -> Option<SessionBenchmarkResult> {
        let self_pid = std::process::id();
        self.streams
            .lock()
            .ok()
            .and_then(|mut s| s.finish_best_session(self_pid))
    }

    pub fn snapshot(&self) -> FpsSnapshot {
        if !self.active.load(Ordering::Relaxed) {
            return FpsSnapshot::default();
        }
        #[cfg(target_os = "windows")]
        let now_us = win32_etw::now_qpc_us();
        #[cfg(not(target_os = "windows"))]
        let now_us = 0u64;

        let fg = self.fg_pid.load(Ordering::Relaxed);
        let tgt = self.target_pid.load(Ordering::Relaxed);
        let self_pid = std::process::id();

        if let Ok(mut s) = self.streams.lock() {
            s.snapshot(now_us, fg, tgt, self_pid)
        } else {
            FpsSnapshot::default()
        }
    }
}

#[cfg(target_os = "windows")]
mod win32_etw {
    use super::MultiPidFpsTracker;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    type TRACEHANDLE = u64;
    const INVALID_PROCESSTRACE_HANDLE: TRACEHANDLE = u64::MAX;
    const WNODE_FLAG_TRACED_GUID: u32 = 0x0002_0000;
    const EVENT_TRACE_REAL_TIME_MODE: u32 = 0x0000_0100;
    const PROCESS_TRACE_MODE_REAL_TIME: u32 = 0x0000_0100;
    const PROCESS_TRACE_MODE_EVENT_RECORD: u32 = 0x1000_0000;
    const EVENT_TRACE_CONTROL_STOP: u32 = 1;
    const EVENT_CONTROL_CODE_ENABLE_PROVIDER: u32 = 1;
    const TRACE_LEVEL_INFORMATION: u8 = 4;
    const TRACE_LEVEL_VERBOSE: u8 = 5;

    static QPC_FREQ: AtomicU64 = AtomicU64::new(10_000_000);

    #[repr(C)]
    #[derive(Clone, Copy, Default, PartialEq, Eq)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // Microsoft-Windows-DXGI {CA11C036-0102-4A2D-A6AD-F03CFED5D3C9}
    const DXGI_GUID: GUID = GUID {
        data1: 0xCA11_C036,
        data2: 0x0102,
        data3: 0x4A2D,
        data4: [0xA6, 0xAD, 0xF0, 0x3C, 0xFE, 0xD5, 0xD3, 0xC9],
    };

    // Microsoft-Windows-D3D9 {783ACA0A-790E-4D7F-8451-AA850511C6B9}
    const D3D9_GUID: GUID = GUID {
        data1: 0x783A_CA0A,
        data2: 0x790E,
        data3: 0x4D7F,
        data4: [0x84, 0x51, 0xAA, 0x85, 0x05, 0x11, 0xC6, 0xB9],
    };

    // Microsoft-Windows-DxgKrnl {802EC45A-1E99-4B83-9920-87C98277BA9D}
    const DXGKRNL_GUID: GUID = GUID {
        data1: 0x802E_C45A,
        data2: 0x1E99,
        data3: 0x4B83,
        data4: [0x99, 0x20, 0x87, 0xC9, 0x82, 0x77, 0xBA, 0x9D],
    };

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct WNODE_HEADER {
        buffer_size: u32,
        provider_id: u32,
        historical_context: u64,
        time_stamp: i64,
        guid: GUID,
        client_context: u32,
        flags: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct EVENT_TRACE_PROPERTIES {
        wnode: WNODE_HEADER,
        buffer_size: u32,
        minimum_buffers: u32,
        maximum_buffers: u32,
        maximum_file_size: u32,
        log_file_mode: u32,
        flush_timer: u32,
        enable_flags: u32,
        age_limit: i32,
        number_of_buffers: u32,
        free_buffers: u32,
        events_lost: u32,
        buffers_written: u32,
        log_buffers_lost: u32,
        real_time_buffers_lost: u32,
        logger_thread_id: isize,
        log_file_name_offset: u32,
        logger_name_offset: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct EVENT_DESCRIPTOR {
        id: u16,
        version: u8,
        channel: u8,
        level: u8,
        opcode: u8,
        task: u16,
        keyword: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct EVENT_HEADER {
        size: u16,
        header_type: u16,
        flags: u16,
        event_property: u16,
        thread_id: u32,
        process_id: u32,
        time_stamp: i64,
        provider_id: GUID,
        event_descriptor: EVENT_DESCRIPTOR,
        kernel_time: u32,
        user_time: u32,
        activity_id: GUID,
    }

    #[repr(C)]
    struct EVENT_RECORD {
        event_header: EVENT_HEADER,
        buffer_context: [u8; 4], // ETW_BUFFER_CONTEXT (4 bytes: u16 + u16)
        extended_data_count: u16,
        user_data_length: u16,
        extended_data: *mut c_void,
        user_data: *mut c_void,
        user_context: *mut c_void,
    }

    #[repr(C)]
    struct EVENT_TRACE_LOGFILEW {
        log_file_name: *mut u16,
        logger_name: *mut u16,
        current_time: i64,
        buffers_read: u32,
        process_trace_mode: u32,
        current_event: [u64; 11], // EVENT_TRACE (88 bytes, align 8 on x64)
        logfile_header: [u64; 35], // TRACE_LOGFILE_HEADER (280 bytes, align 8 on x64)
        buffer_callback: Option<unsafe extern "system" fn(*mut c_void) -> u32>,
        buffer_size: u32,
        filled: u32,
        events_lost: u32,
        event_record_callback: Option<unsafe extern "system" fn(*mut EVENT_RECORD)>,
        is_kernel_trace: u32,
        context: *mut c_void,
    }

    const _: () = assert!(std::mem::size_of::<WNODE_HEADER>() == 48);
    const _: () = assert!(std::mem::size_of::<EVENT_TRACE_PROPERTIES>() == 120);
    const _: () = assert!(std::mem::size_of::<EVENT_HEADER>() == 80);
    const _: () = assert!(std::mem::size_of::<EVENT_RECORD>() == 112);
    const _: () = assert!(std::mem::size_of::<EVENT_TRACE_LOGFILEW>() == 448);

    #[link(name = "kernel32")]
    extern "system" {
        fn QueryPerformanceCounter(lp_performance_count: *mut i64) -> i32;
        fn QueryPerformanceFrequency(lp_frequency: *mut i64) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn StartTraceW(
            trace_handle: *mut TRACEHANDLE,
            instance_name: *const u16,
            properties: *mut EVENT_TRACE_PROPERTIES,
        ) -> u32;
        fn ControlTraceW(
            trace_handle: TRACEHANDLE,
            instance_name: *const u16,
            properties: *mut EVENT_TRACE_PROPERTIES,
            control_code: u32,
        ) -> u32;
        fn EnableTraceEx2(
            trace_handle: TRACEHANDLE,
            provider_id: *const GUID,
            control_code: u32,
            level: u8,
            match_any_keyword: u64,
            match_all_keyword: u64,
            timeout: u32,
            enable_parameters: *const c_void,
        ) -> u32;
        fn OpenTraceW(logfile: *mut EVENT_TRACE_LOGFILEW) -> TRACEHANDLE;
        fn ProcessTrace(
            handle_array: *const TRACEHANDLE,
            handle_count: u32,
            start_time: *const c_void,
            end_time: *const c_void,
        ) -> u32;
        fn CloseTrace(trace_handle: TRACEHANDLE) -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
    }

    #[inline]
    fn qpc_ticks_to_us(ticks: i64, freq: u64) -> u64 {
        if ticks <= 0 || freq == 0 {
            return 0;
        }
        ((ticks as u128).saturating_mul(1_000_000) / (freq as u128)) as u64
    }

    pub fn now_qpc_us() -> u64 {
        let mut ticks: i64 = 0;
        unsafe {
            QueryPerformanceCounter(&mut ticks);
        }
        let freq = QPC_FREQ.load(Ordering::Relaxed).max(1);
        qpc_ticks_to_us(ticks, freq)
    }

    struct CallbackCtx {
        active: Arc<AtomicBool>,
        self_pid: u32,
        qpc_freq: u64,
        logged_first: AtomicBool,
        streams: Arc<Mutex<MultiPidFpsTracker>>,
    }

    unsafe extern "system" fn on_etw_buffer(_buf: *mut c_void) -> u32 {
        1 // Continue processing until CloseTrace / ControlTrace(STOP)
    }

    unsafe extern "system" fn on_etw_event(record: *mut EVENT_RECORD) {
        if record.is_null() {
            return;
        }
        let rec = &*record;
        if rec.user_context.is_null() {
            return;
        }
        let ctx = &*(rec.user_context as *const CallbackCtx);
        if !ctx.active.load(Ordering::Relaxed) {
            return;
        }

        let pid = rec.event_header.process_id;
        if pid == 0 || pid == ctx.self_pid {
            return;
        }

        let prov = rec.event_header.provider_id;
        let eid = rec.event_header.event_descriptor.id;
        let opcode = rec.event_header.event_descriptor.opcode;

        // PresentMon-standard DX9 / DX11 / DX12 / Flip-Model MPO / Vulkan / OpenGL present event IDs:
        // - DXGI: 42 (Present_Start), 45 (Present1_Start), 55 (PresentMultiplaneOverlay_Start), 64 (Present_Start alt)
        // - D3D9: 1 (Present_Start)
        // - DxgKrnl: 184 (Present), 171 opcode 1 (PresentHistory_Start — catches Vulkan/OpenGL/DX12!), 168 (Flip)
        let is_present = (prov == DXGI_GUID && matches!(eid, 42 | 45 | 55 | 64))
            || (prov == D3D9_GUID && eid == 1)
            || (prov == DXGKRNL_GUID && (eid == 184 || (eid == 171 && opcode == 1) || eid == 168));

        if !is_present {
            return;
        }

        // CRITICAL: Use the kernel's EXACT QPC timestamp from `EVENT_HEADER.time_stamp`
        // (NOT wall-clock delivery time — ETW flushes buffers in batches!)
        let ts_us = qpc_ticks_to_us(rec.event_header.time_stamp, ctx.qpc_freq);
        if ts_us == 0 {
            return;
        }

        if !ctx.logged_first.swap(true, Ordering::Relaxed) {
            let pname = if prov == DXGI_GUID {
                "DXGI"
            } else if prov == D3D9_GUID {
                "D3D9"
            } else {
                "DxgKrnl"
            };
            crate::logger::info(
                "fps",
                &format!(
                    "ETW live frame stream locked! first event: {} id={} pid={}",
                    pname, eid, pid
                ),
            );
        }

        if let Ok(mut s) = ctx.streams.try_lock() {
            s.push_pid_present(pid, ts_us);
        }
    }

    fn alloc_properties_buf(session_name_w: &[u16]) -> Vec<u64> {
        let name_bytes = session_name_w.len() * 2;
        let prop_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
        let total = prop_size + name_bytes + 64;
        let words = (total + 7) / 8;
        let mut buf = vec![0u64; words];
        unsafe {
            let props = &mut *(buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
            props.wnode.buffer_size = (words * 8) as u32;
            props.wnode.flags = WNODE_FLAG_TRACED_GUID;
            props.wnode.client_context = 1; // QPC high-resolution clock!
            props.buffer_size = 64; // 64 KB buffers
            props.minimum_buffers = 4;
            props.maximum_buffers = 16;
            props.flush_timer = 1; // 1s real-time flush
            props.log_file_mode = EVENT_TRACE_REAL_TIME_MODE;
            props.logger_name_offset = prop_size as u32;
        }
        buf
    }

    fn stop_existing_session(session_name_w: &[u16]) {
        let mut buf = alloc_properties_buf(session_name_w);
        unsafe {
            let props = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
            let _ = ControlTraceW(0, session_name_w.as_ptr(), props, EVENT_TRACE_CONTROL_STOP);
        }
    }

    pub fn run_etw_fps_supervisor(
        active: Arc<AtomicBool>,
        fg_pid: Arc<AtomicU32>,
        streams: Arc<Mutex<MultiPidFpsTracker>>,
    ) {
        let mut freq_i64: i64 = 10_000_000;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut freq_i64);
        }
        let qpc_freq = (freq_i64.max(1)) as u64;
        QPC_FREQ.store(qpc_freq, Ordering::Relaxed);

        let session_name_w: Vec<u16> = "PrimeStationFpsEtw\0".encode_utf16().collect();

        loop {
            while !active.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(450));
            }

            stop_existing_session(&session_name_w);

            let mut props_buf = alloc_properties_buf(&session_name_w);
            let mut session_handle: TRACEHANDLE = 0;
            let start_rc = unsafe {
                StartTraceW(
                    &mut session_handle,
                    session_name_w.as_ptr(),
                    props_buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
                )
            };
            if start_rc != 0 || session_handle == 0 {
                crate::logger::warn(
                    "fps",
                    &format!(
                        "ETW StartTraceW returned error {} (FPS requires Administrator)",
                        start_rc
                    ),
                );
                for _ in 0..16 {
                    if !active.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                continue;
            }

            unsafe {
                // Enable DXGI at VERBOSE + all keywords so DX11, DX12 & Windows 11 MPO Present events fire!
                let rc_dxgi = EnableTraceEx2(
                    session_handle,
                    &DXGI_GUID,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    TRACE_LEVEL_VERBOSE,
                    u64::MAX,
                    0,
                    0,
                    std::ptr::null(),
                );
                let rc_d3d9 = EnableTraceEx2(
                    session_handle,
                    &D3D9_GUID,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    TRACE_LEVEL_VERBOSE,
                    u64::MAX,
                    0,
                    0,
                    std::ptr::null(),
                );
                // DxgKrnl Base(0x1) | Performance(0x40) | PresentHistory(0x80) catches Vulkan/OpenGL/DX12 flips!
                let rc_dxg = EnableTraceEx2(
                    session_handle,
                    &DXGKRNL_GUID,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    TRACE_LEVEL_INFORMATION,
                    0x0000_00C1,
                    0,
                    0,
                    std::ptr::null(),
                );
                crate::logger::info(
                    "fps",
                    &format!(
                        "ETW providers enabled: DXGI={} D3D9={} DxgKrnl={} (qpc_freq={})",
                        rc_dxgi, rc_d3d9, rc_dxg, qpc_freq
                    ),
                );
            }

            let ctx = Box::new(CallbackCtx {
                active: Arc::clone(&active),
                self_pid: std::process::id(),
                qpc_freq,
                logged_first: AtomicBool::new(false),
                streams: Arc::clone(&streams),
            });
            let ctx_ptr = Box::into_raw(ctx);

            let mut logger_name_mut = session_name_w.clone();
            let mut logfile: EVENT_TRACE_LOGFILEW = unsafe { std::mem::zeroed() };
            logfile.logger_name = logger_name_mut.as_mut_ptr();
            logfile.process_trace_mode =
                PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            logfile.buffer_callback = Some(on_etw_buffer);
            logfile.event_record_callback = Some(on_etw_event);
            logfile.context = ctx_ptr as *mut c_void;

            let consumer_handle = unsafe { OpenTraceW(&mut logfile) };
            if consumer_handle == INVALID_PROCESSTRACE_HANDLE || consumer_handle == 0 {
                crate::logger::warn("fps", "ETW OpenTraceW failed to open live consumer handle");
                stop_existing_session(&session_name_w);
                unsafe {
                    drop(Box::from_raw(ctx_ptr));
                }
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }

            let stop_flag = Arc::new(AtomicBool::new(false));
            let stop_flag_w = Arc::clone(&stop_flag);
            let active_w = Arc::clone(&active);
            let fg_w = Arc::clone(&fg_pid);
            let name_w = session_name_w.clone();
            let watcher = std::thread::spawn(move || {
                while !stop_flag_w.load(Ordering::Relaxed) {
                    if !active_w.load(Ordering::Relaxed) {
                        stop_existing_session(&name_w);
                        break;
                    }
                    unsafe {
                        let fg = GetForegroundWindow();
                        let mut p: u32 = 0;
                        if fg != 0 {
                            GetWindowThreadProcessId(fg, &mut p);
                        }
                        fg_w.store(p, Ordering::Relaxed);
                    }
                    std::thread::sleep(Duration::from_millis(300));
                }
            });

            crate::logger::info("fps", "ETW real-time DXGI/D3D9/DxgKrnl FPS session started");
            unsafe {
                let handles = [consumer_handle];
                let rc = ProcessTrace(handles.as_ptr(), 1, std::ptr::null(), std::ptr::null());
                let _ = CloseTrace(consumer_handle);
                if rc != 0 {
                    crate::logger::warn("fps", &format!("ETW ProcessTrace exited with code {}", rc));
                }
            }
            stop_flag.store(true, Ordering::Relaxed);
            stop_existing_session(&session_name_w);
            let _ = watcher.join();
            unsafe {
                drop(Box::from_raw(ctx_ptr));
            }
            crate::logger::info("fps", "ETW FPS session stopped cleanly");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_accurate_fps_frametime_and_min_avg_max() {
        let mut ring = FpsRingBuffer::new();
        // Simulate steady 120 FPS (8333 us per frame) arriving WITH out-of-order CPU flushes
        // AND duplicate DXGI + DxgKrnl notifications 350us apart for the same frame!
        let mut t = 10_000_000u64;
        for i in 0..121 {
            ring.push_present_us(t);
            ring.push_present_us(t + 350); // duplicate provider hit for same frame -> MUST dedup!
            if i % 10 == 5 {
                // Out-of-order late arrival from another core
                ring.push_present_us(t - 8333 + 120);
            }
            t += 8333;
        }
        // Even 900ms later (ETW 1s flush lag), FPS must still report crisp 120 FPS + 1% & 0.1% Lows!
        let snap = ring.compute(t + 900_000);
        assert!(snap.fps.unwrap() >= 119 && snap.fps.unwrap() <= 121);
        assert!(snap.low_1_fps.unwrap() >= 118 && snap.low_1_fps.unwrap() <= 121);
        assert!(snap.low_01_fps.unwrap() >= 118 && snap.low_01_fps.unwrap() <= 121);
        let ft = snap.frametime_ms.unwrap();
        assert!(ft >= 8.2 && ft <= 8.5);
        assert_eq!(snap.min_fps, snap.fps);
        assert_eq!(snap.max_fps, snap.fps);

        // Stale timestamps (>2.5s old) automatically clear cleanly
        let stale = ring.compute(t + 3_000_000);
        assert!(stale.fps.is_none());
    }

    #[test]
    fn computes_session_benchmark_with_1_percent_and_01_percent_stutter_lows() {
        let mut ring = FpsRingBuffer::new();
        let mut t = 1_000_000u64;
        // 5s warmup at 100 FPS (skipped by the 5s session warmup guard)
        for _ in 0..500 {
            ring.push_present_us(t);
            t += 10_000;
        }
        // 10s gameplay (1000 frames): 990 frames at 10ms (100 FPS) + 9 frames at 25ms (40 FPS) + 1 hitch at 50ms (20 FPS)
        for i in 0..1000 {
            ring.push_present_us(t);
            let dt = if i == 500 {
                50_000
            } else if i % 100 == 50 {
                25_000
            } else {
                10_000
            };
            t += dt;
        }
        let bench = ring.finish_session_benchmark().expect("benchmark must exist");
        assert!(bench.avg_fps >= 95.0 && bench.avg_fps <= 101.0);
        assert!(bench.low_1_fps >= 30.0 && bench.low_1_fps <= 45.0);
        assert!(bench.low_01_fps >= 18.0 && bench.low_01_fps <= 28.0);
        assert!(bench.low_01_fps <= bench.low_1_fps);
        assert!(bench.sample_seconds >= 9);
    }

    #[test]
    fn multi_pid_tracker_prefers_foreground_game_over_launcher_stub_pid() {
        let mut multi = MultiPidFpsTracker::new();
        let mut t = 5_000_000u64;
        // Real game window (PID 8888) renders at 60 FPS while launcher stub (PID 7777) has 0 presents
        for _ in 0..61 {
            multi.push_pid_present(8888, t);
            t += 16_667;
        }
        let snap = multi.snapshot(t + 200_000, 8888, 7777, 1000);
        assert!(snap.fps.unwrap() >= 59 && snap.fps.unwrap() <= 61);

        // Even when PrimeStation Overlay is temporarily foreground (fg_pid == self_pid == 1000),
        // fallback picks the live rendering game process (PID 8888)!
        let snap_overlay = multi.snapshot(t + 300_000, 1000, 7777, 1000);
        assert!(snap_overlay.fps.unwrap() >= 59 && snap_overlay.fps.unwrap() <= 61);
    }
}
