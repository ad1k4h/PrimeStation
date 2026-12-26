#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

//! Zero-Injection Real-Time Game FPS & Frametime Tracker (Windows ETW DXGI / D3D9 / DxgKrnl).
//!
//! Uses official Windows Event Tracing (`advapi32.dll` `StartTraceW` / `EnableTraceEx2` /
//! `OpenTraceW` / `ProcessTrace`) — the exact anti-cheat-safe kernel mechanism used by
//! Intel PresentMon, NVIDIA FrameView, and Xbox Game Bar — with ZERO DLL injection!
//!
//! Only runs while the Diagnostic Overlay is enabled & FPS display is active (0% CPU when off).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Copy, Default)]
pub struct FpsSnapshot {
    pub fps: Option<u32>,
    pub frametime_ms: Option<f32>,
    pub min_fps: Option<u32>,
    pub avg_fps: Option<u32>,
    pub max_fps: Option<u32>,
}

/// Rolling present-timestamp ring buffer computing exact live FPS, frametime (ms),
/// and 10-second rolling min/avg/max FPS cleanly across any frame rate (15–1000+ FPS).
pub struct FpsRingBuffer {
    presents_us: VecDeque<u64>,
    fps_history: VecDeque<(u64, u32)>, // (timestamp_us, instantaneous_fps)
}

impl FpsRingBuffer {
    pub fn new() -> Self {
        Self {
            presents_us: VecDeque::with_capacity(512),
            fps_history: VecDeque::with_capacity(64),
        }
    }

    pub fn push_present_us(&mut self, ts_us: u64) {
        if let Some(&last) = self.presents_us.back() {
            // Ignore duplicate sub-0.2ms present notifications (e.g. DXGI + DxgKrnl firing together)
            if ts_us <= last.saturating_add(250) {
                return;
            }
        }
        self.presents_us.push_back(ts_us);
        // Keep last 1.2s of frame timestamps
        let cutoff = ts_us.saturating_sub(1_200_000);
        while let Some(&front) = self.presents_us.front() {
            if front < cutoff {
                self.presents_us.pop_front();
            } else {
                break;
            }
        }
        while self.presents_us.len() > 2048 {
            self.presents_us.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.presents_us.clear();
        self.fps_history.clear();
    }

    pub fn compute(&mut self, now_us: u64) -> FpsSnapshot {
        // Stale guard: if no frames arrived for >1.5s, report None
        let Some(&last_ts) = self.presents_us.back() else {
            return FpsSnapshot::default();
        };
        if now_us.saturating_sub(last_ts) > 1_500_000 {
            self.presents_us.clear();
            self.fps_history.clear();
            return FpsSnapshot::default();
        }

        // Count frames inside the trailing 1.0s window
        let win_start = now_us.saturating_sub(1_000_000);
        let mut first_in_win: Option<u64> = None;
        let mut count_in_win: usize = 0;
        for &ts in self.presents_us.iter() {
            if ts >= win_start {
                if first_in_win.is_none() {
                    first_in_win = Some(ts);
                }
                count_in_win += 1;
            }
        }

        if count_in_win < 2 {
            return FpsSnapshot::default();
        }
        let span_us = last_ts.saturating_sub(first_in_win.unwrap_or(last_ts));
        if span_us < 20_000 {
            return FpsSnapshot::default();
        }

        let intervals = (count_in_win - 1) as f64;
        let fps_f = (intervals * 1_000_000.0 / span_us as f64).clamp(1.0, 9999.0);
        let fps = fps_f.round() as u32;
        let frametime_ms = ((1000.0 / fps_f) * 10.0).round() as f32 / 10.0;

        // Record into 10-second rolling min/avg/max history (at most 1 entry per 200ms)
        let should_push_hist = self
            .fps_history
            .back()
            .map(|(t, _)| now_us.saturating_sub(*t) >= 200_000)
            .unwrap_or(true);
        if should_push_hist {
            self.fps_history.push_back((now_us, fps));
            let hist_cutoff = now_us.saturating_sub(10_000_000);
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

        FpsSnapshot {
            fps: Some(fps),
            frametime_ms: Some(frametime_ms),
            min_fps: Some(min_v),
            avg_fps: Some(avg_v),
            max_fps: Some(max_v),
        }
    }
}

pub struct FpsTracker {
    active: Arc<AtomicBool>,
    target_pid: Arc<AtomicU32>,
    ring: Arc<Mutex<FpsRingBuffer>>,
    epoch: Instant,
}

impl FpsTracker {
    pub fn new() -> Self {
        let active = Arc::new(AtomicBool::new(false));
        let target_pid = Arc::new(AtomicU32::new(0));
        let ring = Arc::new(Mutex::new(FpsRingBuffer::new()));
        let epoch = Instant::now();

        #[cfg(target_os = "windows")]
        {
            let active_bg = Arc::clone(&active);
            let target_bg = Arc::clone(&target_pid);
            let ring_bg = Arc::clone(&ring);
            let epoch_bg = epoch;
            std::thread::Builder::new()
                .name("primestation-etw-fps".into())
                .spawn(move || {
                    win32_etw::run_etw_fps_supervisor(active_bg, target_bg, ring_bg, epoch_bg);
                })
                .ok();
        }

        Self {
            active,
            target_pid,
            ring,
            epoch,
        }
    }

    pub fn set_active(&self, active: bool) {
        let prev = self.active.swap(active, Ordering::SeqCst);
        if !active && prev {
            if let Ok(mut r) = self.ring.lock() {
                r.clear();
            }
        }
    }

    pub fn set_target_pid(&self, pid: u32) {
        let prev = self.target_pid.swap(pid, Ordering::Relaxed);
        if prev != pid {
            if let Ok(mut r) = self.ring.lock() {
                r.clear();
            }
        }
    }

    #[allow(dead_code)]
    pub fn snapshot(&self) -> FpsSnapshot {
        if !self.active.load(Ordering::Relaxed) {
            return FpsSnapshot::default();
        }
        let now_us = self.epoch.elapsed().as_micros() as u64;
        if let Ok(mut r) = self.ring.lock() {
            r.compute(now_us)
        } else {
            FpsSnapshot::default()
        }
    }
}

#[cfg(target_os = "windows")]
mod win32_etw {
    use super::FpsRingBuffer;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    type TRACEHANDLE = u64;
    const INVALID_PROCESSTRACE_HANDLE: TRACEHANDLE = u64::MAX;
    const WNODE_FLAG_TRACED_GUID: u32 = 0x0002_0000;
    const EVENT_TRACE_REAL_TIME_MODE: u32 = 0x0000_0100;
    const PROCESS_TRACE_MODE_REAL_TIME: u32 = 0x0000_0100;
    const PROCESS_TRACE_MODE_EVENT_RECORD: u32 = 0x1000_0000;
    const EVENT_TRACE_CONTROL_STOP: u32 = 1;
    const EVENT_CONTROL_CODE_ENABLE_PROVIDER: u32 = 1;
    const TRACE_LEVEL_INFORMATION: u8 = 4;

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

    struct CallbackCtx {
        active: Arc<AtomicBool>,
        target_pid: Arc<AtomicU32>,
        fg_pid: Arc<AtomicU32>,
        self_pid: u32,
        ring: Arc<Mutex<FpsRingBuffer>>,
        epoch: Instant,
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

        let desired = ctx.target_pid.load(Ordering::Relaxed);
        let match_pid = if desired != 0 {
            desired
        } else {
            ctx.fg_pid.load(Ordering::Relaxed)
        };
        if match_pid != 0 && pid != match_pid {
            return;
        }

        let prov = rec.event_header.provider_id;
        let eid = rec.event_header.event_descriptor.id;
        let opcode = rec.event_header.event_descriptor.opcode;

        // DXGI Present_Start (42) / Present1_Start (45), D3D9 Present_Start (1), or DxgKrnl Present (184 / opcode 1)
        let is_present = (prov == DXGI_GUID && (eid == 42 || eid == 45))
            || (prov == D3D9_GUID && eid == 1)
            || (prov == DXGKRNL_GUID && (eid == 184 || (eid == 171 && opcode == 1)));

        if !is_present {
            return;
        }

        let ts_us = ctx.epoch.elapsed().as_micros() as u64;
        if let Ok(mut r) = ctx.ring.try_lock() {
            r.push_present_us(ts_us);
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
            props.wnode.client_context = 1; // QPC clock
            props.buffer_size = 64; // 64 KB buffers (tiny memory footprint)
            props.minimum_buffers = 2;
            props.maximum_buffers = 8;
            props.flush_timer = 1; // 1s max flush latency (real-time)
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
        target_pid: Arc<AtomicU32>,
        ring: Arc<Mutex<FpsRingBuffer>>,
        epoch: Instant,
    ) {
        let session_name_w: Vec<u16> = "PrimeStationFpsEtw\0".encode_utf16().collect();
        let fg_pid = Arc::new(AtomicU32::new(0));

        loop {
            while !active.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(450));
            }

            // Clean up any stale session from a previous crash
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
                    &format!("ETW StartTraceW returned {} (FPS requires Administrator)", start_rc),
                );
                // Back off so we never spin if non-elevated
                for _ in 0..20 {
                    if !active.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                continue;
            }

            unsafe {
                // Enable DXGI Present events (low volume: ~60-240 events/sec!)
                let _ = EnableTraceEx2(
                    session_handle,
                    &DXGI_GUID,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    TRACE_LEVEL_INFORMATION,
                    0,
                    0,
                    0,
                    std::ptr::null(),
                );
                let _ = EnableTraceEx2(
                    session_handle,
                    &D3D9_GUID,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    TRACE_LEVEL_INFORMATION,
                    0,
                    0,
                    0,
                    std::ptr::null(),
                );
                // DxgKrnl PresentHistory keyword (0x80) catches Vulkan/OpenGL presents too
                let _ = EnableTraceEx2(
                    session_handle,
                    &DXGKRNL_GUID,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    TRACE_LEVEL_INFORMATION,
                    0x80,
                    0,
                    0,
                    std::ptr::null(),
                );
            }

            let ctx = Box::new(CallbackCtx {
                active: Arc::clone(&active),
                target_pid: Arc::clone(&target_pid),
                fg_pid: Arc::clone(&fg_pid),
                self_pid: std::process::id(),
                ring: Arc::clone(&ring),
                epoch,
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
                stop_existing_session(&session_name_w);
                unsafe {
                    drop(Box::from_raw(ctx_ptr));
                }
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }

            // Spawn watcher thread that stops the ETW session immediately when `active` flips false
            // AND refreshes the foreground window PID every 400ms (for games launched without a tracked PID)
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
                    std::thread::sleep(Duration::from_millis(400));
                }
            });

            crate::logger::info("fps", "ETW real-time DXGI/D3D9/DxgKrnl FPS session started");
            unsafe {
                let handles = [consumer_handle];
                let _ = ProcessTrace(handles.as_ptr(), 1, std::ptr::null(), std::ptr::null());
                let _ = CloseTrace(consumer_handle);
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
        // Simulate steady 120 FPS (8333 us per frame) for 1 second
        let mut t = 1_000_000u64;
        for _ in 0..121 {
            ring.push_present_us(t);
            t += 8333;
        }
        let snap = ring.compute(t);
        assert!(snap.fps.unwrap() >= 119 && snap.fps.unwrap() <= 121);
        let ft = snap.frametime_ms.unwrap();
        assert!(ft >= 8.2 && ft <= 8.5);
        assert_eq!(snap.min_fps, snap.fps);
        assert_eq!(snap.max_fps, snap.fps);

        // Stale timestamps (>1.5s old) automatically clear cleanly
        let stale = ring.compute(t + 2_000_000);
        assert!(stale.fps.is_none());
    }
}
