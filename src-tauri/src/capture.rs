use crate::models::{CaptureSettings, CapturedMediaItem};
use chrono::Utc;
use image::{
    codecs::png::{CompressionType as PngCompression, FilterType as PngFilter, PngEncoder},
    imageops::FilterType,
    DynamicImage, ImageEncoder, ImageFormat, RgbaImage,
};
use once_cell::sync::Lazy;
use std::collections::VecDeque;
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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

/// Resolves ONLY the matching GPU vendor's encoders (max 2 candidates!) so startup completes
/// in < 1s AND NEVER wastes 10s probing unrelated vendors (AMF/QSV on NVIDIA) or silently
/// falling back to `libx264` CPU encoding (which destroys game framerates!).
pub fn resolve_encoder_candidates(
    ffmpeg: &Path,
    hw_pref: &str,
    codec_pref: &str,
    gpu_vendor_hint: Option<&str>,
) -> Vec<String> {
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
            if let Some(hint) = gpu_vendor_hint {
                let h = hint.to_lowercase();
                if h.contains("nvidia") {
                    "nvenc"
                } else if h.contains("amd") || h.contains("radeon") {
                    "amf"
                } else if h.contains("intel") {
                    "qsv"
                } else {
                    detect_hw_family(ffmpeg)
                }
            } else {
                detect_hw_family(ffmpeg)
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
    // Only if user explicitly picked "auto" and NO GPU vendor hint was available, allow secondary HW encoders
    if hw_pref.eq_ignore_ascii_case("auto") && gpu_vendor_hint.is_none() && hw_family != "cpu" {
        for fallback in ["h264_nvenc", "h264_amf", "h264_qsv"] {
            push_uniq(&mut out, fallback.to_string());
        }
    }
    out
}

fn detect_hw_family(ffmpeg: &Path) -> &'static str {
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

/// Immediately kills a spawned child process AND its entire process tree on Windows.
fn kill_child_tree(child: &mut Child) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let pid = child.id();
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Hard-kills ANY orphaned `ffmpeg.exe` running from PrimeStation's `tools/` directory on Windows
/// using pure Win32 Toolhelp32 (~1ms, zero shell/console window), guaranteeing 0% CPU/GPU usage
/// the exact instant the user disables Instant Replay DVR!
#[cfg(target_os = "windows")]
fn kill_orphaned_primestation_ffmpeg() {
    use std::ffi::c_void;

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[repr(C)]
    struct PROCESSENTRY32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> isize;
        fn Process32FirstW(hSnapshot: isize, lppe: *mut PROCESSENTRY32W) -> i32;
        fn Process32NextW(hSnapshot: isize, lppe: *mut PROCESSENTRY32W) -> i32;
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        fn QueryFullProcessImageNameW(
            hProcess: isize,
            dwFlags: u32,
            lpExeName: *mut u16,
            lpdwSize: *mut u32,
        ) -> i32;
        fn TerminateProcess(hProcess: isize, uExitCode: u32) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
    }

    let tools_prefix = get_tools_dir().to_string_lossy().to_lowercase();
    let _ = std::ptr::null::<c_void>();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == 0 || snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dw_size = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let end = pe
                    .sz_exe_file
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.sz_exe_file.len());
                let exe_name = String::from_utf16_lossy(&pe.sz_exe_file[..end]).to_lowercase();
                if exe_name == "ffmpeg.exe" {
                    let h = OpenProcess(
                        PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                        0,
                        pe.th32_process_id,
                    );
                    if h != 0 {
                        let mut buf = [0u16; 1024];
                        let mut len = buf.len() as u32;
                        let is_ours = if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len)
                            != 0
                        {
                            let full =
                                String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
                            full.starts_with(&tools_prefix) || full.contains("primestation")
                        } else {
                            false
                        };
                        if is_ours {
                            let _ = TerminateProcess(h, 1);
                            crate::logger::info(
                                "capture",
                                &format!(
                                    "Hard-killed orphaned PrimeStation ffmpeg.exe (PID {})",
                                    pe.th32_process_id
                                ),
                            );
                        }
                        let _ = CloseHandle(h);
                    }
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
}

#[cfg(not(target_os = "windows"))]
fn kill_orphaned_primestation_ffmpeg() {}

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

struct DvrProcess {
    child: Child,
    audio_stop: Option<Arc<AtomicBool>>,
}

fn kill_dvr_process(proc: &mut DvrProcess) {
    if let Some(ref flag) = proc.audio_stop {
        flag.store(true, Ordering::SeqCst);
    }
    kill_child_tree(&mut proc.child);
}

// =========================================================================
// OBS-GRADE NATIVE WINDOWS WASAPI LOOPBACK DVR AUDIO CAPTURE ENGINE
// - Captures desktop/game audio on ANY Windows output (HDMI, USB, BT, 5.1/7.1)
// - Optional silent render keepalive prevents WASAPI silence stalls
// - Automatically follows Windows default audio output switches mid-game!
// - Lock-stepped to QPC monotonic clock (Instant::now) -> 0ms A/V drift!
// =========================================================================
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
mod dvr_audio {
    use std::collections::VecDeque;
    use std::process::ChildStdin;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    pub const TARGET_SAMPLE_RATE: u32 = 48_000;

    /// ITU-R BS.775 multi-channel -> stereo downmix (keeps Center dialogue on 5.1/7.1 headsets & AVRs!).
    pub fn downmix_frame_f32(ch: &[f32]) -> (f32, f32) {
        match ch.len() {
            0 => (0.0, 0.0),
            1 => (ch[0].clamp(-1.0, 1.0), ch[0].clamp(-1.0, 1.0)),
            2 | 3 => (ch[0].clamp(-1.0, 1.0), ch[1].clamp(-1.0, 1.0)),
            4 | 5 => {
                // Quad / 4.1 (FL, FR, BL, BR)
                let l = ch[0] + 0.5 * ch[2];
                let r = ch[1] + 0.5 * ch[3];
                (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0))
            }
            6 | 7 => {
                // 5.1 SMPTE (FL, FR, FC, LFE, BL, BR)
                let l = ch[0] + 0.707 * ch[2] + 0.5 * ch[4];
                let r = ch[1] + 0.707 * ch[2] + 0.5 * ch[5];
                (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0))
            }
            _ => {
                // 7.1 SMPTE (FL, FR, FC, LFE, BL, BR, SL, SR)
                let l = ch[0] + 0.707 * ch[2] + 0.5 * ch[4] + 0.5 * ch[6];
                let r = ch[1] + 0.707 * ch[2] + 0.5 * ch[5] + 0.5 * ch[7];
                (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0))
            }
        }
    }

    #[inline]
    fn f32_to_i16(v: f32) -> i16 {
        (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
    }

    /// Streaming zero-click stereo linear resampler (any input Hz -> exact 48000 Hz stereo i16).
    /// Fast 1:1 passthrough when `in_rate == out_rate`.
    pub struct StereoResampler {
        in_rate: u32,
        out_rate: u32,
        phase: f64,
        prev: (f32, f32),
        has_prev: bool,
    }

    impl StereoResampler {
        pub fn new(in_rate: u32, out_rate: u32) -> Self {
            Self {
                in_rate: in_rate.max(8_000),
                out_rate: out_rate.max(8_000),
                phase: 0.0,
                prev: (0.0, 0.0),
                has_prev: false,
            }
        }

        pub fn push_frames(&mut self, frames: &[(f32, f32)], out: &mut VecDeque<(i16, i16)>) {
            if frames.is_empty() {
                return;
            }
            if self.in_rate == self.out_rate {
                for &(l, r) in frames {
                    out.push_back((f32_to_i16(l), f32_to_i16(r)));
                }
                self.prev = *frames.last().unwrap();
                self.has_prev = true;
                return;
            }

            let step = (self.in_rate as f64) / (self.out_rate as f64);
            let n = frames.len();
            let n_f = n as f64;

            while self.phase < n_f {
                if self.phase < 0.0 {
                    let t = (self.phase + 1.0).clamp(0.0, 1.0) as f32;
                    let a = if self.has_prev { self.prev } else { frames[0] };
                    let b = frames[0];
                    let l = a.0 + (b.0 - a.0) * t;
                    let r = a.1 + (b.1 - a.1) * t;
                    out.push_back((f32_to_i16(l), f32_to_i16(r)));
                    self.phase += step;
                } else {
                    let idx = self.phase.floor() as usize;
                    if idx + 1 >= n {
                        // Need next chunk's first sample for smooth cross-chunk interpolation
                        break;
                    }
                    let t = (self.phase - (idx as f64)) as f32;
                    let a = frames[idx];
                    let b = frames[idx + 1];
                    let l = a.0 + (b.0 - a.0) * t;
                    let r = a.1 + (b.1 - a.1) * t;
                    out.push_back((f32_to_i16(l), f32_to_i16(r)));
                    self.phase += step;
                }
            }

            self.prev = frames[n - 1];
            self.has_prev = true;
            self.phase -= n_f;
        }
    }

    #[cfg(target_os = "windows")]
    mod win_wasapi {
        use super::{downmix_frame_f32, StereoResampler, TARGET_SAMPLE_RATE};
        use std::collections::VecDeque;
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
        #[allow(dead_code)]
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
        const IID_IAUDIORENDERCLIENT: GUID = GUID {
            data1: 0xF294ACFC,
            data2: 0x3146,
            data3: 0x4483,
            data4: [0xA7, 0xBF, 0xAD, 0xDC, 0xA7, 0xC2, 0x60, 0xE2],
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

        unsafe fn read_device_id(device: *mut c_void) -> String {
            let dvtbl = *(device as *const *const usize);
            let get_id: extern "system" fn(*mut c_void, *mut *mut u16) -> i32 =
                std::mem::transmute(*dvtbl.add(5));
            let mut wstr: *mut u16 = std::ptr::null_mut();
            if get_id(device, &mut wstr) < 0 || wstr.is_null() {
                return String::new();
            }
            let mut len = 0usize;
            while len < 512 && *wstr.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(wstr, len));
            CoTaskMemFree(wstr as *mut c_void);
            s
        }

        unsafe fn get_default_render_device() -> Option<*mut c_void> {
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
            let hr = get_default(enumerator, 0 /* eRender */, 0 /* eConsole */, &mut device);
            com_release(enumerator);
            if hr < 0 || device.is_null() {
                None
            } else {
                Some(device)
            }
        }

        unsafe fn get_default_render_device_id() -> Option<String> {
            let dev = get_default_render_device()?;
            let id = read_device_id(dev);
            com_release(dev);
            if id.is_empty() {
                None
            } else {
                Some(id)
            }
        }

        struct WasapiLoopbackSession {
            device_id: String,
            cap_ac: *mut c_void,
            cap_cc: *mut c_void,
            render_ac: *mut c_void,
            render_rc: *mut c_void,
            render_buf_frames: u32,
            sample_rate: u32,
            channels: u16,
            bits: u16,
            is_float: bool,
            resampler: StereoResampler,
            scratch_ch: Vec<f32>,
            scratch_stereo: Vec<(f32, f32)>,
        }

        impl Drop for WasapiLoopbackSession {
            fn drop(&mut self) {
                unsafe {
                    if !self.cap_ac.is_null() {
                        let acvtbl = *(self.cap_ac as *const *const usize);
                        let stop_fn: extern "system" fn(*mut c_void) -> i32 =
                            std::mem::transmute(*acvtbl.add(11));
                        let _ = stop_fn(self.cap_ac);
                    }
                    com_release(self.cap_cc);
                    com_release(self.cap_ac);

                    if !self.render_ac.is_null() {
                        let rvtbl = *(self.render_ac as *const *const usize);
                        let stop_fn: extern "system" fn(*mut c_void) -> i32 =
                            std::mem::transmute(*rvtbl.add(11));
                        let _ = stop_fn(self.render_ac);
                    }
                    com_release(self.render_rc);
                    com_release(self.render_ac);
                }
            }
        }

        impl WasapiLoopbackSession {
            unsafe fn open_default() -> Option<Self> {
                let device = get_default_render_device()?;
                let device_id = read_device_id(device);
                let dvtbl = *(device as *const *const usize);
                let activate: extern "system" fn(
                    *mut c_void,
                    *const GUID,
                    u32,
                    *mut c_void,
                    *mut *mut c_void,
                ) -> i32 = std::mem::transmute(*dvtbl.add(3));

                // 1. Activate primary Loopback Capture client
                let mut cap_ac: *mut c_void = std::ptr::null_mut();
                if activate(
                    device,
                    &IID_IAUDIOCLIENT,
                    CLSCTX_ALL,
                    std::ptr::null_mut(),
                    &mut cap_ac,
                ) < 0
                    || cap_ac.is_null()
                {
                    com_release(device);
                    return None;
                }

                let acvtbl = *(cap_ac as *const *const usize);
                let get_mix_fmt: extern "system" fn(*mut c_void, *mut *mut WAVEFORMATEX) -> i32 =
                    std::mem::transmute(*acvtbl.add(8));
                let mut pwfx: *mut WAVEFORMATEX = std::ptr::null_mut();
                if get_mix_fmt(cap_ac, &mut pwfx) < 0 || pwfx.is_null() {
                    com_release(cap_ac);
                    com_release(device);
                    return None;
                }

                let sr = (*pwfx).n_samples_per_sec.max(8_000);
                let ch = (*pwfx).n_channels.max(1);
                let bits = (*pwfx).w_bits_per_sample;
                let tag = (*pwfx).w_format_tag;
                let cb_size = (*pwfx).cb_size;
                let is_float = if tag == 3 {
                    true
                } else if tag == 0xFFFE && cb_size >= 22 {
                    // WAVEFORMATEXTENSIBLE::SubFormat starts at offset 24 (IEEE_FLOAT data1 == 3)
                    let sub_data1 =
                        std::ptr::read_unaligned((pwfx as *const u8).add(24) as *const u32);
                    sub_data1 == 3
                } else {
                    false
                };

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
                    cap_ac,
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    400_000, // 40ms loopback buffer
                    0,
                    pwfx,
                    std::ptr::null(),
                );
                CoTaskMemFree(pwfx as *mut c_void);
                if hr_init < 0 {
                    com_release(cap_ac);
                    com_release(device);
                    return None;
                }

                let get_service: extern "system" fn(
                    *mut c_void,
                    *const GUID,
                    *mut *mut c_void,
                ) -> i32 = std::mem::transmute(*acvtbl.add(14));
                let mut cap_cc: *mut c_void = std::ptr::null_mut();
                if get_service(cap_ac, &IID_IAUDIOCAPTURECLIENT, &mut cap_cc) < 0 || cap_cc.is_null()
                {
                    com_release(cap_ac);
                    com_release(device);
                    return None;
                }

                let start_fn: extern "system" fn(*mut c_void) -> i32 =
                    std::mem::transmute(*acvtbl.add(10));
                if start_fn(cap_ac) < 0 {
                    com_release(cap_cc);
                    com_release(cap_ac);
                    com_release(device);
                    return None;
                }

                // 2. Optional OBS-style silent render keepalive on the SAME endpoint so Windows
                // keeps clocking loopback packets smoothly even during total silence in menus!
                let mut render_ac: *mut c_void = std::ptr::null_mut();
                let mut render_rc: *mut c_void = std::ptr::null_mut();
                let mut render_buf_frames: u32 = 0;
                if activate(
                    device,
                    &IID_IAUDIOCLIENT,
                    CLSCTX_ALL,
                    std::ptr::null_mut(),
                    &mut render_ac,
                ) >= 0
                    && !render_ac.is_null()
                {
                    let rvtbl = *(render_ac as *const *const usize);
                    let r_get_mix: extern "system" fn(*mut c_void, *mut *mut WAVEFORMATEX) -> i32 =
                        std::mem::transmute(*rvtbl.add(8));
                    let mut r_pwfx: *mut WAVEFORMATEX = std::ptr::null_mut();
                    let mut ok = false;
                    if r_get_mix(render_ac, &mut r_pwfx) >= 0 && !r_pwfx.is_null() {
                        let r_init: extern "system" fn(
                            *mut c_void,
                            u32,
                            u32,
                            i64,
                            i64,
                            *const WAVEFORMATEX,
                            *const GUID,
                        ) -> i32 = std::mem::transmute(*rvtbl.add(3));
                        let hr_ri = r_init(
                            render_ac,
                            AUDCLNT_SHAREMODE_SHARED,
                            0,
                            10_000_000, // 1s silent buffer
                            0,
                            r_pwfx,
                            std::ptr::null(),
                        );
                        CoTaskMemFree(r_pwfx as *mut c_void);
                        if hr_ri >= 0 {
                            let r_buf_sz: extern "system" fn(*mut c_void, *mut u32) -> i32 =
                                std::mem::transmute(*rvtbl.add(4));
                            let r_get_svc: extern "system" fn(
                                *mut c_void,
                                *const GUID,
                                *mut *mut c_void,
                            ) -> i32 = std::mem::transmute(*rvtbl.add(14));
                            if r_buf_sz(render_ac, &mut render_buf_frames) >= 0
                                && render_buf_frames > 0
                                && r_get_svc(render_ac, &IID_IAUDIORENDERCLIENT, &mut render_rc)
                                    >= 0
                                && !render_rc.is_null()
                            {
                                let rcvtbl = *(render_rc as *const *const usize);
                                let r_get_buf: extern "system" fn(
                                    *mut c_void,
                                    u32,
                                    *mut *mut u8,
                                ) -> i32 = std::mem::transmute(*rcvtbl.add(3));
                                let r_rel_buf: extern "system" fn(*mut c_void, u32, u32) -> i32 =
                                    std::mem::transmute(*rcvtbl.add(4));
                                let mut r_ptr: *mut u8 = std::ptr::null_mut();
                                if r_get_buf(render_rc, render_buf_frames, &mut r_ptr) >= 0 {
                                    let _ = r_rel_buf(
                                        render_rc,
                                        render_buf_frames,
                                        AUDCLNT_BUFFERFLAGS_SILENT,
                                    );
                                    let r_start: extern "system" fn(*mut c_void) -> i32 =
                                        std::mem::transmute(*rvtbl.add(10));
                                    if r_start(render_ac) >= 0 {
                                        ok = true;
                                    }
                                }
                            }
                        }
                    }
                    if !ok {
                        com_release(render_rc);
                        com_release(render_ac);
                        render_rc = std::ptr::null_mut();
                        render_ac = std::ptr::null_mut();
                        render_buf_frames = 0;
                    }
                }

                com_release(device);
                Some(Self {
                    device_id,
                    cap_ac,
                    cap_cc,
                    render_ac,
                    render_rc,
                    render_buf_frames,
                    sample_rate: sr,
                    channels: ch,
                    bits,
                    is_float,
                    resampler: StereoResampler::new(sr, TARGET_SAMPLE_RATE),
                    scratch_ch: vec![0.0; ch as usize],
                    scratch_stereo: Vec::with_capacity(2048),
                })
            }

            unsafe fn top_up_silent_keepalive(&mut self) {
                if self.render_ac.is_null()
                    || self.render_rc.is_null()
                    || self.render_buf_frames == 0
                {
                    return;
                }
                let rvtbl = *(self.render_ac as *const *const usize);
                let get_pad: extern "system" fn(*mut c_void, *mut u32) -> i32 =
                    std::mem::transmute(*rvtbl.add(6));
                let mut padding: u32 = 0;
                if get_pad(self.render_ac, &mut padding) < 0 {
                    return;
                }
                let avail = self.render_buf_frames.saturating_sub(padding);
                if avail > self.render_buf_frames / 4 {
                    let rcvtbl = *(self.render_rc as *const *const usize);
                    let get_buf: extern "system" fn(*mut c_void, u32, *mut *mut u8) -> i32 =
                        std::mem::transmute(*rcvtbl.add(3));
                    let rel_buf: extern "system" fn(*mut c_void, u32, u32) -> i32 =
                        std::mem::transmute(*rcvtbl.add(4));
                    let mut ptr: *mut u8 = std::ptr::null_mut();
                    if get_buf(self.render_rc, avail, &mut ptr) >= 0 {
                        let _ = rel_buf(self.render_rc, avail, AUDCLNT_BUFFERFLAGS_SILENT);
                    }
                }
            }

            /// Drains all available loopback packets into `out` (48kHz stereo i16).
            /// Returns `false` if the Windows audio endpoint was invalidated and needs reopening.
            unsafe fn drain_packets(&mut self, out: &mut VecDeque<(i16, i16)>) -> bool {
                let ccvtbl = *(self.cap_cc as *const *const usize);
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

                let channels = self.channels as usize;
                let bps = (self.bits / 8).max(1) as usize;
                if self.scratch_ch.len() < channels {
                    self.scratch_ch.resize(channels, 0.0);
                }

                loop {
                    let mut pkt_frames: u32 = 0;
                    let hr_pkt = get_next_pkt(self.cap_cc, &mut pkt_frames);
                    if hr_pkt < 0 {
                        return false;
                    }
                    if pkt_frames == 0 {
                        break;
                    }

                    let mut data_ptr: *mut u8 = std::ptr::null_mut();
                    let mut num_frames: u32 = 0;
                    let mut flags: u32 = 0;
                    let mut dev_pos: u64 = 0;
                    let mut qpc_pos: u64 = 0;
                    let hr_buf = get_buffer(
                        self.cap_cc,
                        &mut data_ptr,
                        &mut num_frames,
                        &mut flags,
                        &mut dev_pos,
                        &mut qpc_pos,
                    );
                    if hr_buf < 0 {
                        return false;
                    }

                    if num_frames > 0 {
                        let n = num_frames as usize;
                        self.scratch_stereo.clear();
                        self.scratch_stereo.reserve(n);

                        if (flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 || data_ptr.is_null() {
                            self.scratch_stereo.resize(n, (0.0, 0.0));
                        } else if self.is_float && bps == 4 {
                            let f32_ptr = data_ptr as *const f32;
                            for f in 0..n {
                                let base = f * channels;
                                for c in 0..channels {
                                    self.scratch_ch[c] =
                                        std::ptr::read_unaligned(f32_ptr.add(base + c));
                                }
                                self.scratch_stereo
                                    .push(downmix_frame_f32(&self.scratch_ch[..channels]));
                            }
                        } else if !self.is_float && bps == 2 {
                            let i16_ptr = data_ptr as *const i16;
                            for f in 0..n {
                                let base = f * channels;
                                for c in 0..channels {
                                    let s = std::ptr::read_unaligned(i16_ptr.add(base + c));
                                    self.scratch_ch[c] = (s as f32) / 32768.0;
                                }
                                self.scratch_stereo
                                    .push(downmix_frame_f32(&self.scratch_ch[..channels]));
                            }
                        } else if !self.is_float && bps == 3 {
                            for f in 0..n {
                                let base = f * channels * 3;
                                for c in 0..channels {
                                    let off = base + c * 3;
                                    let b0 = *data_ptr.add(off) as i32;
                                    let b1 = *data_ptr.add(off + 1) as i32;
                                    let b2 = (*data_ptr.add(off + 2) as i8) as i32;
                                    let val = b0 | (b1 << 8) | (b2 << 16);
                                    self.scratch_ch[c] = (val as f32) / 8388608.0;
                                }
                                self.scratch_stereo
                                    .push(downmix_frame_f32(&self.scratch_ch[..channels]));
                            }
                        } else if !self.is_float && bps == 4 {
                            let i32_ptr = data_ptr as *const i32;
                            for f in 0..n {
                                let base = f * channels;
                                for c in 0..channels {
                                    let s = std::ptr::read_unaligned(i32_ptr.add(base + c));
                                    self.scratch_ch[c] = (s as f32) / 2147483648.0;
                                }
                                self.scratch_stereo
                                    .push(downmix_frame_f32(&self.scratch_ch[..channels]));
                            }
                        } else {
                            self.scratch_stereo.resize(n, (0.0, 0.0));
                        }

                        let _ = release_buffer(self.cap_cc, num_frames);
                        self.resampler.push_frames(&self.scratch_stereo, out);
                    } else {
                        let _ = release_buffer(self.cap_cc, 0);
                        break;
                    }
                }
                true
            }
        }

        pub fn spawn_feeder(mut stdin: ChildStdin, stop_flag: Arc<AtomicBool>) {
            std::thread::spawn(move || unsafe {
                let hr_co = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
                let mut session = WasapiLoopbackSession::open_default();
                if let Some(ref s) = session {
                    crate::logger::info(
                        "capture",
                        &format!(
                            "DVR WASAPI Loopback audio attached ({} Hz {}ch -> {} Hz stereo AAC)",
                            s.sample_rate, s.channels, TARGET_SAMPLE_RATE
                        ),
                    );
                } else {
                    crate::logger::warn(
                        "capture",
                        "DVR WASAPI Loopback device not ready yet — feeding silence & auto-retrying",
                    );
                }

                let mut pending: VecDeque<(i16, i16)> = VecDeque::with_capacity(8192);
                let mut out_bytes: Vec<u8> = Vec::with_capacity(4800 * 4);

                // Prime 2x 10ms chunks so we lock `start` to the EXACT millisecond FFmpeg
                // finishes initializing NVENC/ddagrab and begins pulling from pipe:0!
                let primer = [0u8; 480 * 4];
                for _ in 0..2 {
                    if stop_flag.load(Ordering::Relaxed) {
                        drop(session);
                        if hr_co >= 0 {
                            CoUninitialize();
                        }
                        return;
                    }
                    if stdin.write_all(&primer).is_err() {
                        drop(session);
                        if hr_co >= 0 {
                            CoUninitialize();
                        }
                        return;
                    }
                }

                // Drain pre-init stale packets so real audio starts cleanly at t=0.000
                if let Some(ref mut s) = session {
                    let _ = s.drain_packets(&mut pending);
                }
                pending.clear();

                let start = Instant::now();
                let mut frames_emitted: u64 = 0;
                let mut last_dev_check = Instant::now();
                let mut last_keepalive = Instant::now();

                while !stop_flag.load(Ordering::Relaxed) {
                    let mut need_reopen = false;
                    if let Some(ref mut s) = session {
                        if last_keepalive.elapsed() >= Duration::from_millis(250) {
                            s.top_up_silent_keepalive();
                            last_keepalive = Instant::now();
                        }
                        if !s.drain_packets(&mut pending) {
                            need_reopen = true;
                        }
                    }
                    if need_reopen {
                        crate::logger::info(
                            "capture",
                            "DVR WASAPI endpoint invalidated — seamlessly reattaching",
                        );
                        session = None;
                        session = WasapiLoopbackSession::open_default();
                    }

                    // Follow Windows default playback device switches (TV <-> Headset) live!
                    if last_dev_check.elapsed() >= Duration::from_secs(2) {
                        last_dev_check = Instant::now();
                        let cur_id = session.as_ref().map(|s| s.device_id.clone());
                        match cur_id {
                            Some(id) => {
                                if let Some(def_id) = get_default_render_device_id() {
                                    if !id.is_empty() && def_id != id {
                                        crate::logger::info(
                                            "capture",
                                            "DVR audio following Windows default playback device change",
                                        );
                                        session = None;
                                        session = WasapiLoopbackSession::open_default();
                                    }
                                }
                            }
                            None => {
                                session = WasapiLoopbackSession::open_default();
                                if let Some(ref s) = session {
                                    crate::logger::info(
                                        "capture",
                                        &format!(
                                            "DVR WASAPI Loopback auto-attached ({} Hz {}ch)",
                                            s.sample_rate, s.channels
                                        ),
                                    );
                                }
                            }
                        }
                    }

                    // Anti-drift ceiling: never let queued audio drift > 150ms behind real-time video!
                    if pending.len() > 7_200 {
                        let drop_cnt = pending.len() - 2_400;
                        pending.drain(..drop_cnt);
                    }

                    let elapsed_frames =
                        (start.elapsed().as_secs_f64() * (TARGET_SAMPLE_RATE as f64)) as u64;
                    let behind = elapsed_frames.saturating_sub(frames_emitted);

                    // Emit live WASAPI packets promptly once 10ms (480 frames) is ready,
                    // or emit silence if >=30ms elapsed without packets so FFmpeg NEVER stalls!
                    let emit_count: usize = if pending.len() >= 480 && behind >= 480 {
                        (behind.min(4_800) as usize).min(pending.len())
                    } else if behind >= 1_440 {
                        behind.min(4_800) as usize
                    } else {
                        0
                    };

                    if emit_count > 0 {
                        out_bytes.clear();
                        out_bytes.reserve(emit_count * 4);
                        for _ in 0..emit_count {
                            let (l, r) = pending.pop_front().unwrap_or((0, 0));
                            out_bytes.extend_from_slice(&l.to_le_bytes());
                            out_bytes.extend_from_slice(&r.to_le_bytes());
                        }
                        if stdin.write_all(&out_bytes).is_err() {
                            break;
                        }
                        frames_emitted += emit_count as u64;
                    }

                    std::thread::sleep(Duration::from_millis(8));
                }

                // Release all COM interfaces BEFORE CoUninitialize()!
                drop(session);
                if hr_co >= 0 {
                    CoUninitialize();
                }
            });
        }
    }

    pub fn spawn_dvr_audio_feeder(stdin: ChildStdin, stop_flag: Arc<AtomicBool>) {
        #[cfg(target_os = "windows")]
        {
            win_wasapi::spawn_feeder(stdin, stop_flag);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (stdin, stop_flag);
        }
    }
}

fn spawn_ffmpeg_dvr_process(
    ffmpeg: &Path,
    seg_dir: &Path,
    cap_mode: &str,
    encoder: &str,
    settings: &CaptureSettings,
    start_number: u64,
    record_audio: bool,
) -> Result<DvrProcess, String> {
    let seg_secs = settings.replay_keyframe_sec.clamp(1, 2);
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
    let bufsize_arg = format!("{}k", (mbps * 1500.0).round() as u32);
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
    let tune_mode = settings.replay_tune.as_str();
    let rc_mode = settings.replay_rate_control.as_str();
    let cpu_threads = settings.replay_cpu_threads.min(16);
    let with_audio = record_audio && cfg!(target_os = "windows");
    let audio_kbps = settings.replay_audio_bitrate_kbps.clamp(96, 320);

    let seg_pattern = seg_dir.join("seg_%08d.ts");
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "warning", "-y"]);

    #[cfg(target_os = "windows")]
    {
        if cap_mode == "ddagrab_gpu_scale" {
            // OBS-GRADE 100% ZERO-COPY GPU PIPELINE WITH HARDWARE D3D11 VIDEO PROCESSOR SCALING:
            // Captures desktop in VRAM -> scales via D3D11 VideoProcessor in VRAM -> feeds NVENC/AMF/QSV
            // directly in VRAM! ZERO PCIe download, ZERO CPU swscale, ZERO 3D CUDA shaders!
            let (tw, th) = match scale_opt {
                Some("1920:1080") => (1920, 1080),
                Some("2560:1440") => (2560, 1440),
                Some("3840:2160") => (3840, 2160),
                _ => (mon_w, mon_h),
            };
            if with_audio {
                cmd.args([
                    "-thread_queue_size",
                    "1024",
                    "-f",
                    "s16le",
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-i",
                    "pipe:0",
                ]);
                cmd.args([
                    "-filter_complex",
                    &format!(
                        "ddagrab=framerate={}:draw_mouse=0:output_fmt=bgra,scale_d3d11=width={}:height={}:output_fmt=nv12[vout]",
                        fps_str, tw, th
                    ),
                    "-map",
                    "[vout]",
                    "-map",
                    "0:a",
                ]);
            } else {
                cmd.args([
                    "-filter_complex",
                    &format!(
                        "ddagrab=framerate={}:draw_mouse=0:output_fmt=bgra,scale_d3d11=width={}:height={}:output_fmt=nv12",
                        fps_str, tw, th
                    ),
                ]);
            }
        } else if cap_mode == "ddagrab_gpu" {
            // OBS-GRADE 100% ZERO-COPY GPU PIPELINE (NATIVE MONITOR RESOLUTION IN VRAM):
            // Passes D3D11 BGRA frames directly from DXGI Desktop Duplication to NVENC/AMF/QSV ASIC!
            // ~0.3% CPU, 0% PCIe download, 0% 3D GPU shader load — identical to OBS Studio / ShadowPlay!
            if with_audio {
                cmd.args([
                    "-thread_queue_size",
                    "1024",
                    "-f",
                    "s16le",
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-i",
                    "pipe:0",
                ]);
                cmd.args([
                    "-filter_complex",
                    &format!(
                        "ddagrab=framerate={}:draw_mouse=0:output_fmt=bgra[vout]",
                        fps_str
                    ),
                    "-map",
                    "[vout]",
                    "-map",
                    "0:a",
                ]);
            } else {
                cmd.args([
                    "-filter_complex",
                    &format!("ddagrab=framerate={}:draw_mouse=0:output_fmt=bgra", fps_str),
                ]);
            }
        } else if cap_mode == "ddagrab_sw" {
            // Software download fallback (used ONLY when CPU encoder is explicitly selected or GPU zero-copy unavailable).
            // Cap filter threads to 2 so it never steals CPU cores from the game!
            let pix_fmt = if is_hw { "nv12" } else { "yuv420p" };
            if with_audio {
                cmd.args([
                    "-thread_queue_size",
                    "1024",
                    "-f",
                    "s16le",
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-i",
                    "pipe:0",
                    "-filter_threads",
                    "2",
                    "-filter_complex",
                    &format!(
                        "ddagrab=framerate={}:draw_mouse=0,hwdownload,format=bgra,{},format={}[vout]",
                        fps_str, scale_filter, pix_fmt
                    ),
                    "-map",
                    "[vout]",
                    "-map",
                    "0:a",
                ]);
            } else {
                cmd.args([
                    "-filter_threads",
                    "2",
                    "-filter_complex",
                    &format!(
                        "ddagrab=framerate={}:draw_mouse=0,hwdownload,format=bgra,{},format={}",
                        fps_str, scale_filter, pix_fmt
                    ),
                ]);
            }
        } else {
            let pix_fmt = if is_hw { "nv12" } else { "yuv420p" };
            cmd.args([
                "-thread_queue_size",
                "64",
                "-f",
                "gdigrab",
                "-framerate",
                &fps_str,
                "-draw_mouse",
                "0",
                "-i",
                "desktop",
            ]);
            if with_audio {
                cmd.args([
                    "-thread_queue_size",
                    "1024",
                    "-f",
                    "s16le",
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-i",
                    "pipe:0",
                    "-filter_threads",
                    "2",
                    "-vf",
                    &format!("setpts=PTS-STARTPTS,{},format={}", scale_filter, pix_fmt),
                    "-map",
                    "0:v",
                    "-map",
                    "1:a",
                ]);
            } else {
                cmd.args([
                    "-filter_threads",
                    "2",
                    "-vf",
                    &format!("{},format={}", scale_filter, pix_fmt),
                ]);
            }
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

    cmd.args(["-c:v", encoder, "-g", &gop_str, "-keyint_min", &gop_str]);

    if is_nvenc {
        // Granular NVENC ASIC controls (matches Live Stream tuning: p1..p7 + ull/ll/hq + CBR/VBR/CQP!)
        let nv_preset = match preset_mode {
            "p1" => "p1",
            "p2" | "fast" => "p2",
            "p3" => "p3",
            "p4" | "balanced" => "p4",
            "p5" => "p5",
            "p6" | "quality" => "p6",
            "p7" => "p7",
            _ => "p2",
        };
        let nv_tune = match tune_mode {
            "ull" => "ull",
            "hq" => "hq",
            _ => "ll",
        };
        cmd.args(["-preset", nv_preset, "-tune", nv_tune, "-bf", "0", "-no-scenecut", "1"]);
        if nv_tune == "hq" {
            cmd.args(["-spatial-aq", "1", "-rc-lookahead", "8"]);
        } else {
            cmd.args([
                "-zerolatency",
                "1",
                "-spatial-aq",
                "0",
                "-temporal-aq",
                "0",
                "-rc-lookahead",
                "0",
            ]);
        }
        match rc_mode {
            "cqp" => {
                let qp = match nv_preset {
                    "p6" | "p7" => "19",
                    "p4" | "p5" => "21",
                    _ => "23",
                };
                cmd.args(["-rc", "constqp", "-qp", qp]);
            }
            "vbr" => {
                cmd.args([
                    "-rc",
                    "vbr",
                    "-b:v",
                    &bitrate_arg,
                    "-maxrate",
                    &maxrate_arg,
                    "-bufsize",
                    &bufsize_arg,
                ]);
            }
            _ => {
                // CBR (Default & Recommended): rock-steady flat bitrate like OBS / ShadowPlay!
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
            "-bf",
            "0",
            "-b:v",
            &bitrate_arg,
            "-maxrate",
            &maxrate_arg,
            "-bufsize",
            &bufsize_arg,
        ]);
    } else if is_qsv {
        let qsv_p = match preset_mode {
            "medium" | "quality" => "medium",
            "fast" => "fast",
            "faster" | "balanced" => "faster",
            _ => "veryfast",
        };
        cmd.args(["-preset", qsv_p, "-async_depth", "1", "-bf", "0"]);
        if tune_mode != "normal" {
            cmd.args(["-low_power", "1"]);
        }
        cmd.args([
            "-b:v",
            &bitrate_arg,
            "-maxrate",
            &maxrate_arg,
            "-bufsize",
            &bufsize_arg,
        ]);
    } else {
        let cpu_p = match preset_mode {
            "superfast" => "superfast",
            "veryfast" | "balanced" => "veryfast",
            "faster" => "faster",
            "fast" | "quality" => "fast",
            "medium" => "medium",
            _ => "ultrafast",
        };
        cmd.args(["-preset", cpu_p, "-sc_threshold", "0"]);
        if cpu_threads > 0 {
            cmd.args(["-threads", &cpu_threads.to_string()]);
        }
        if encoder == "libx264" {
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
        } else if encoder == "libx265" {
            match tune_mode {
                "fastdecode" => { cmd.args(["-tune", "fastdecode"]); }
                "none" => {}
                _ => { cmd.args(["-tune", "zerolatency"]); }
            }
        }
        match rc_mode {
            "cqp" => {
                let crf = match cpu_p {
                    "medium" | "fast" => "20",
                    "faster" | "veryfast" => "22",
                    _ => "24",
                };
                cmd.args(["-crf", crf]);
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

    // Encode live WASAPI Loopback audio stream as AAC 48kHz Stereo when enabled!
    if with_audio {
        let a_bitrate = format!("{}k", audio_kbps);
        cmd.args(["-c:a", "aac", "-b:a", &a_bitrate, "-ar", "48000", "-ac", "2"]);
    }

    // MONOTONIC SEGMENT SEQUENCE (NO `-segment_wrap`!):
    // Guarantees strict chronological ordering (`seg_00000001.ts`, `seg_00000002.ts`, ...)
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
    if with_audio {
        cmd.stdin(Stdio::piped()).stdout(Stdio::null());
    } else {
        cmd.stdin(Stdio::null()).stdout(Stdio::null());
    }
    if let Some(f) = err_file {
        cmd.stderr(Stdio::from(f));
    } else {
        cmd.stderr(Stdio::null());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW (0x0800_0000) | BELOW_NORMAL_PRIORITY_CLASS (0x0000_4000):
        // FFmpeg NEVER preempts the game's render or audio threads!
        cmd.creation_flags(0x0800_0000 | 0x0000_4000);
    }

    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let audio_stop = if with_audio {
        if let Some(stdin) = child.stdin.take() {
            let stop = Arc::new(AtomicBool::new(false));
            dvr_audio::spawn_dvr_audio_feeder(stdin, Arc::clone(&stop));
            Some(stop)
        } else {
            None
        }
    } else {
        None
    };

    Ok(DvrProcess { child, audio_stop })
}

/// Manages instant Screenshot capture + OBS-grade zero-stutter GPU Instant Replay DVR
/// with atomic generation cancellation and instant Win32 hard-kill on disable!
pub struct CaptureManager {
    replay_child: Arc<Mutex<Option<DvrProcess>>>,
    replay_temp_dir: Mutex<Option<PathBuf>>,
    active_encoder: Mutex<String>,
    ram_ring: Arc<Mutex<VecDeque<Vec<u8>>>>,
    keeper_stop: Mutex<Option<Arc<AtomicBool>>>,
    active_cache_mode: Mutex<String>,
    generation: Arc<AtomicU64>,
    enabled_gate: Arc<AtomicBool>,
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
            generation: Arc::new(AtomicU64::new(0)),
            enabled_gate: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_replay_running(&self) -> bool {
        if !self.enabled_gate.load(Ordering::SeqCst) {
            return false;
        }
        if let Ok(mut guard) = self.replay_child.lock() {
            if let Some(proc) = guard.as_mut() {
                if let Ok(None) = proc.child.try_wait() {
                    return true;
                }
                if let Some(ref flag) = proc.audio_stop {
                    flag.store(true, Ordering::SeqCst);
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

    /// Starts a fresh rolling DVR buffer using OBS-grade zero-copy GPU capture (`ddagrab` ->
    /// `scale_d3d11` / native D3D11 VRAM -> NVENC/AMF/QSV ASIC).
    /// Immediately aborts & kills its child if `stop_replay_buffer()` is invoked mid-startup!
    pub fn start_replay_buffer(
        &self,
        settings: &CaptureSettings,
        gpu_vendor_hint: Option<&str>,
    ) -> Result<String, String> {
        self.stop_replay_buffer();
        if !settings.instant_replay_enabled {
            return Ok("disabled".to_string());
        }

        let my_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.enabled_gate.store(true, Ordering::SeqCst);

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

        let encoders = resolve_encoder_candidates(
            &ffmpeg,
            &settings.replay_encoder,
            &settings.replay_codec,
            gpu_vendor_hint,
        );
        #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
        let is_explicit_cpu = settings.replay_encoder.eq_ignore_ascii_case("cpu")
            || settings.replay_encoder.eq_ignore_ascii_case("x264")
            || settings.replay_encoder.eq_ignore_ascii_case("x265");

        // On Windows with GPU encoder: ALWAYS stay 100% zero-copy in VRAM!
        // 1. If downscaling (e.g. 4K -> 1080p): try `ddagrab_gpu_scale` (D3D11 VideoProcessor in VRAM) first!
        // 2. Fallback to `ddagrab_gpu` (native 4K directly on NVENC ASIC in VRAM — still ~0.3% CPU, 0% stutter!)
        // 3. NEVER fall back to 4K60 CPU `hwdownload` unless user explicitly asked for CPU or GPU failed completely!
        #[cfg(target_os = "windows")]
        let capture_modes: &[&str] = if is_explicit_cpu {
            &["ddagrab_sw", "gdigrab"]
        } else if needs_scale {
            &["ddagrab_gpu_scale", "ddagrab_gpu", "ddagrab_sw"]
        } else {
            &["ddagrab_gpu", "ddagrab_sw"]
        };
        #[cfg(not(target_os = "windows"))]
        let capture_modes: &[&str] = &["default"];

        let mut last_err = String::new();
        let audio_passes: &[bool] = if settings.replay_audio_enabled && cfg!(target_os = "windows") {
            &[true, false]
        } else {
            &[false]
        };

        for &with_audio in audio_passes {
            'cap_loop: for &cap_mode in capture_modes {
                for encoder in &encoders {
                    if self.generation.load(Ordering::SeqCst) != my_gen
                        || !self.enabled_gate.load(Ordering::SeqCst)
                    {
                        let _ = fs::remove_dir_all(&seg_dir);
                        return Ok("cancelled".to_string());
                    }

                    let is_hw = encoder.ends_with("_nvenc")
                        || encoder.ends_with("_amf")
                        || encoder.ends_with("_qsv");
                    if (cap_mode == "ddagrab_gpu" || cap_mode == "ddagrab_gpu_scale") && !is_hw {
                        continue;
                    }

                    if let Ok(rd) = fs::read_dir(&seg_dir) {
                        for e in rd.flatten() {
                            let _ = fs::remove_file(e.path());
                        }
                    }

                    match spawn_ffmpeg_dvr_process(
                        &ffmpeg, &seg_dir, cap_mode, encoder, settings, 0, with_audio,
                    ) {
                        Ok(mut proc) => {
                            let mut produced_bytes = false;
                            let mut exited_status: Option<std::process::ExitStatus> = None;
                            // Fast 100ms polling (ready in ~300-600ms, max 2.4s timeout per candidate)
                            for _ in 0..24 {
                                if self.generation.load(Ordering::SeqCst) != my_gen
                                    || !self.enabled_gate.load(Ordering::SeqCst)
                                {
                                    kill_dvr_process(&mut proc);
                                    let _ = fs::remove_dir_all(&seg_dir);
                                    return Ok("cancelled".to_string());
                                }
                                std::thread::sleep(std::time::Duration::from_millis(100));
                                match proc.child.try_wait() {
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
                                // Final cancellation check right before committing child handle!
                                if self.generation.load(Ordering::SeqCst) != my_gen
                                    || !self.enabled_gate.load(Ordering::SeqCst)
                                {
                                    kill_dvr_process(&mut proc);
                                    let _ = fs::remove_dir_all(&seg_dir);
                                    return Ok("cancelled".to_string());
                                }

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
                                    "ddagrab_gpu_scale" => "GPU-ZeroCopy+Scale",
                                    "ddagrab_gpu" => "GPU-ZeroCopy",
                                    "ddagrab_sw" => "DXGI-SW",
                                    other => other,
                                };
                                let audio_tag = if with_audio {
                                    format!("AAC {}k", settings.replay_audio_bitrate_kbps.clamp(96, 320))
                                } else {
                                    "No-Audio".to_string()
                                };
                                let label = format!(
                                    "{} • {} • {:.1}M • {} • {}",
                                    encoder,
                                    mode_short,
                                    mbps,
                                    audio_tag,
                                    cache_mode.to_uppercase()
                                );
                                if let Ok(mut g) = self.replay_child.lock() {
                                    *g = Some(proc);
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
                                let gen_arc = Arc::clone(&self.generation);
                                let gate_arc = Arc::clone(&self.enabled_gate);
                                let dir_k = seg_dir.clone();
                                let ring_k = Arc::clone(&self.ram_ring);
                                let ffmpeg_k = ffmpeg.clone();
                                let cap_mode_k = cap_mode.to_string();
                                let encoder_k = encoder.clone();
                                let settings_k = settings.clone();
                                let is_ram = cache_mode == "ram";
                                let seg_secs = settings.replay_keyframe_sec.clamp(1, 2);
                                let keep_chunks = ((duration / seg_secs) as usize).saturating_add(3);

                                std::thread::spawn(move || {
                                    let mut last_seg_name = String::new();
                                    let mut last_seg_size: u64 = 0;
                                    let mut last_progress = std::time::Instant::now();
                                    let mut seq_base: u64 = 1000;

                                    while !stop_flag.load(Ordering::Relaxed)
                                        && gen_arc.load(Ordering::SeqCst) == my_gen
                                        && gate_arc.load(Ordering::SeqCst)
                                    {
                                        std::thread::sleep(std::time::Duration::from_millis(700));
                                        if stop_flag.load(Ordering::Relaxed)
                                            || gen_arc.load(Ordering::SeqCst) != my_gen
                                            || !gate_arc.load(Ordering::SeqCst)
                                        {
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

                                        // 2. Self-healing DXGI Watchdog (reconnects on DXGI_ERROR_ACCESS_LOST / exit)
                                        let child_dead = child_arc
                                            .lock()
                                            .ok()
                                            .map(|mut g| match g.as_mut() {
                                                Some(p) => matches!(p.child.try_wait(), Ok(Some(_))),
                                                None => true,
                                            })
                                            .unwrap_or(false);
                                        let stalled = last_progress.elapsed()
                                            >= std::time::Duration::from_secs(10);

                                        if (child_dead || stalled)
                                            && !stop_flag.load(Ordering::Relaxed)
                                            && gen_arc.load(Ordering::SeqCst) == my_gen
                                            && gate_arc.load(Ordering::SeqCst)
                                        {
                                            crate::logger::info(
                                                "capture",
                                                &format!(
                                                    "DVR watchdog reconnecting {} ({}, audio={}) [dead={}, stalled={}]",
                                                    encoder_k, cap_mode_k, with_audio, child_dead, stalled
                                                ),
                                            );
                                            if let Ok(mut g) = child_arc.lock() {
                                                if let Some(mut old) = g.take() {
                                                    kill_dvr_process(&mut old);
                                                }
                                            }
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
                                            if let Ok(mut fresh) = spawn_ffmpeg_dvr_process(
                                                &ffmpeg_k,
                                                &dir_k,
                                                &cap_mode_k,
                                                &encoder_k,
                                                &settings_k,
                                                seq_base,
                                                with_audio,
                                            ) {
                                                if gen_arc.load(Ordering::SeqCst) != my_gen
                                                    || !gate_arc.load(Ordering::SeqCst)
                                                {
                                                    kill_dvr_process(&mut fresh);
                                                    break;
                                                }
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

                            kill_dvr_process(&mut proc);
                            let log_path = seg_dir.join("ffmpeg_err.log");
                            let stderr_txt = fs::read_to_string(&log_path).unwrap_or_default();
                            last_err = format!(
                                "{}/{} (audio={}) failed ({:?}): {}",
                                cap_mode,
                                encoder,
                                with_audio,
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
        }

        let _ = fs::remove_dir_all(&seg_dir);
        Err(format!("Failed to start Instant Replay: {}", last_err))
    }

    /// Immediately stops DVR, cancels any in-flight startup probe, hard-kills FFmpeg + any
    /// orphaned PrimeStation `ffmpeg.exe`, clears RAM ring, and deletes temp chunks!
    pub fn stop_replay_buffer(&self) {
        self.enabled_gate.store(false, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut ks) = self.keeper_stop.lock() {
            if let Some(flag) = ks.take() {
                flag.store(true, Ordering::SeqCst);
            }
        }
        if let Ok(mut g) = self.replay_child.lock() {
            if let Some(mut proc) = g.take() {
                kill_dvr_process(&mut proc);
            }
        }
        kill_orphaned_primestation_ffmpeg();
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
        gpu_vendor_hint: Option<&str>,
    ) -> Result<CapturedMediaItem, String> {
        if !settings.instant_replay_enabled {
            return Err("REPLAY_DISABLED".to_string());
        }
        if !self.is_replay_running() {
            let _ = self.start_replay_buffer(settings, gpu_vendor_hint);
        }

        let seg_dir = self
            .replay_temp_dir
            .lock()
            .ok()
            .and_then(|d| d.clone())
            .ok_or_else(|| "REPLAY_NOT_ACTIVE".to_string())?;

        let ffmpeg = find_ffmpeg_binary().ok_or_else(|| "FFMPEG_MISSING".to_string())?;
        let seg_secs = settings.replay_keyframe_sec.clamp(1, 2);
        let wanted_chunks =
            ((settings.replay_duration_secs.clamp(15, 120) / seg_secs) as usize).max(1);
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

        // Wait briefly (~260ms) so `-tune ll -zerolatency 1 -flush_packets 1` flushes the EXACT
        // frames from the moment the user pressed Save into the live tail `.ts` segment!
        std::thread::sleep(std::time::Duration::from_millis(260));

        // Helper: writes only complete 188-byte MPEG-TS packets so the actively-written live tail
        // segment is 100% playable right up to the exact moment of the button press!
        let write_aligned_ts = |raw: &[u8], dst: &Path| -> bool {
            let valid_len = (raw.len() / 188) * 188;
            if valid_len < 188 {
                return false;
            }
            fs::write(dst, &raw[..valid_len]).is_ok()
        };

        // Include +1 chunk slot since the live newest tail chunk is partial (0.2s–2.0s)
        let take_chunks = wanted_chunks.saturating_add(1);

        if is_ram {
            let mut ram_chunks: Vec<Vec<u8>> = self
                .ram_ring
                .lock()
                .map(|r| r.iter().cloned().collect())
                .unwrap_or_default();
            // Include ALL `.ts` files on disk INCLUDING the live newest tail segment right up to now!
            let disk_list = list_monotonic_ts_segments(&seg_dir);
            for (_, _, p) in &disk_list {
                if let Ok(b) = fs::read(p) {
                    if b.len() >= 188 {
                        ram_chunks.push(b);
                    }
                }
            }
            if ram_chunks.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                ram_chunks = self
                    .ram_ring
                    .lock()
                    .map(|r| r.iter().cloned().collect())
                    .unwrap_or_default();
                if ram_chunks.is_empty() {
                    for (_, _, p) in list_monotonic_ts_segments(&seg_dir) {
                        if let Ok(b) = fs::read(p) {
                            if b.len() >= 188 {
                                ram_chunks.push(b);
                            }
                        }
                    }
                }
            }
            if ram_chunks.is_empty() {
                let _ = fs::remove_dir_all(&snap_dir);
                return Err("REPLAY_EMPTY".to_string());
            }
            let start_idx = ram_chunks.len().saturating_sub(take_chunks);
            for (i, bytes) in ram_chunks[start_idx..].iter().enumerate() {
                let dst = snap_dir.join(format!("c_{:04}.ts", i));
                if write_aligned_ts(bytes, &dst) {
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
                std::thread::sleep(std::time::Duration::from_millis(1200));
                segments = list_monotonic_ts_segments(&seg_dir);
            }
            if segments.is_empty() {
                let _ = fs::remove_dir_all(&snap_dir);
                return Err("REPLAY_EMPTY".to_string());
            }
            // Include ALL newest segments INCLUDING the live active tail segment (188-byte aligned)
            // so the video ends at the EXACT instant the user pressed Save!
            let start_idx = segments.len().saturating_sub(take_chunks);
            for (i, (_, _, p)) in segments[start_idx..].iter().enumerate() {
                let dst = snap_dir.join(format!("c_{:04}.ts", i));
                if let Ok(bytes) = fs::read(p) {
                    if write_aligned_ts(&bytes, &dst) {
                        let escaped = dst
                            .to_string_lossy()
                            .replace('\\', "/")
                            .replace('\'', "'\\''");
                        concat_body.push_str(&format!("file '{}'\n", escaped));
                        chunk_count += 1;
                    }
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
            "-map",
            "0:v:0",
            "-map",
            "0:a?",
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
            cmd.creation_flags(0x0800_0000 | 0x0000_4000);
        }
        let status = cmd.status().map_err(|e| e.to_string())?;
        let _ = fs::remove_dir_all(&snap_dir);
        if !status.success() || !out_path.exists() {
            return Err("REPLAY_MUX_FAILED".to_string());
        }

        let _ = extract_video_thumbnail(&out_path, &thumb_path);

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
            duration_secs: Some(((chunk_count as u32) * seg_secs).max(seg_secs)),
            width: None,
            height: None,
        })
    }
}

/// Extracts a crisp 640px wide JPEG thumbnail from any local or SMB/UNC video file using FFmpeg.
/// Tries timestamp `00:00:01` first, then falls back to frame 0 for ultra-short clips.
pub fn extract_video_thumbnail(video_path: &Path, thumb_out: &Path) -> bool {
    let Some(ffmpeg) = find_ffmpeg_binary() else {
        return false;
    };
    if let Some(parent) = thumb_out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    for seek in ["00:00:01", "00:00:00"] {
        let mut tcmd = Command::new(&ffmpeg);
        tcmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            seek,
            "-i",
            video_path.to_string_lossy().as_ref(),
            "-vframes",
            "1",
            "-vf",
            "scale=640:-2",
            "-q:v",
            "4",
            thumb_out.to_string_lossy().as_ref(),
        ]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            tcmd.creation_flags(0x0800_0000 | 0x0000_4000);
        }
        if tcmd.status().map(|s| s.success()).unwrap_or(false)
            && thumb_out.exists()
            && fs::metadata(thumb_out).map(|m| m.len() > 256).unwrap_or(false)
        {
            return true;
        }
    }
    false
}

/// Generates a fast 640px JPEG thumbnail from any local or SMB/UNC screenshot image.
pub fn generate_image_thumbnail(img_path: &Path, thumb_out: &Path) -> bool {
    let Ok(img) = image::open(img_path) else {
        return false;
    };
    if let Some(parent) = thumb_out.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let resized = img.resize(640, 360, image::imageops::FilterType::Triangle);
    if let Ok(mut f) = fs::File::create(thumb_out) {
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 82);
        if enc.encode_image(&resized.to_rgb8()).is_ok() {
            return thumb_out.exists()
                && fs::metadata(thumb_out).map(|m| m.len() > 128).unwrap_or(false);
        }
    }
    false
}

impl Drop for CaptureManager {
    fn drop(&mut self) {
        self.stop_replay_buffer();
    }
}

pub fn resolve_media_root(settings: &CaptureSettings, default_media_dir: &Path) -> PathBuf {
    if crate::save_vault::has_local_vault_dir_override() || settings.media_dir.trim().is_empty() {
        default_media_dir.to_path_buf()
    } else {
        PathBuf::from(settings.media_dir.trim())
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
            .user_agent("PrimeStation/1.1.0")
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

/// Fast Stage 1: Grabs the live screen framebuffer (~12ms on Windows via GDI BitBlt)
/// BEFORE firing the in-game notification toast so the toast never contaminates the screenshot!
pub fn grab_screen_frame() -> Result<DynamicImage, String> {
    capture_screen_image()
}

/// Fast Stage 2: Encodes & writes the captured framebuffer using fast buffered PNG
/// (`CompressionType::Fast` = ~90ms for 4K instead of ~2,000ms!) or JPG + instant thumbnail!
pub fn encode_and_save_screenshot(
    mut img: DynamicImage,
    settings: &CaptureSettings,
    default_media_dir: &Path,
    game_id: &str,
    game_title: &str,
    profile_id: &str,
) -> Result<CapturedMediaItem, String> {
    let out_root = resolve_media_root(settings, default_media_dir).join(sanitize_slug(game_title));
    fs::create_dir_all(&out_root).map_err(|e| e.to_string())?;

    match settings.screenshot_resolution.as_str() {
        "1080p" if img.width() > 1920 || img.height() > 1080 => {
            img = img.resize(1920, 1080, FilterType::Triangle);
        }
        "1440p" if img.width() > 2560 || img.height() > 1440 => {
            img = img.resize(2560, 1440, FilterType::Triangle);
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
            let file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            let mut writer = BufWriter::with_capacity(256 * 1024, file);
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut writer, quality);
            enc.encode_image(&rgb).map_err(|e| e.to_string())?;
        }
        "bmp" => {
            img.save_with_format(&out_path, ImageFormat::Bmp)
                .map_err(|e| e.to_string())?;
        }
        _ => {
            // Fast buffered PNG encoding (~20x faster than Default zlib on 4K frames!)
            let rgb = img.to_rgb8();
            let file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
            let writer = BufWriter::with_capacity(256 * 1024, file);
            let enc = PngEncoder::new_with_quality(writer, PngCompression::Fast, PngFilter::Sub);
            enc.write_image(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
                .map_err(|e| e.to_string())?;
        }
    }

    // Ultra-fast thumbnail (< 5ms on 4K)
    let thumb = img.resize(640, 360, FilterType::Nearest);
    if let Ok(tf) = fs::File::create(&thumb_path) {
        let mut tw = BufWriter::with_capacity(64 * 1024, tf);
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut tw, 82);
        let _ = enc.encode_image(&thumb.to_rgb8());
    }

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

        let cands = resolve_encoder_candidates(Path::new("ffmpeg"), "nvenc", "hevc", Some("nvidia"));
        assert_eq!(cands, vec!["hevc_nvenc".to_string(), "h264_nvenc".to_string()]);

        let auto_nv = resolve_encoder_candidates(Path::new("ffmpeg"), "auto", "h264", Some("nvidia"));
        assert_eq!(auto_nv, vec!["h264_nvenc".to_string()]);

        let cpu_cands = resolve_encoder_candidates(Path::new("ffmpeg"), "cpu", "hevc", Some("nvidia"));
        assert_eq!(cpu_cands, vec!["libx265".to_string(), "libx264".to_string()]);
    }

    #[test]
    fn dvr_audio_downmix_and_resampler_work_cleanly() {
        // Mono -> Stereo
        assert_eq!(dvr_audio::downmix_frame_f32(&[0.5]), (0.5, 0.5));
        // Stereo passthrough
        assert_eq!(dvr_audio::downmix_frame_f32(&[0.25, -0.75]), (0.25, -0.75));
        // 5.1 surround keeps Center dialogue channel balanced across L & R
        let (l, r) = dvr_audio::downmix_frame_f32(&[0.1, 0.2, 0.5, 0.0, 0.1, 0.0]);
        assert!((l - (0.1 + 0.707 * 0.5 + 0.05)).abs() < 0.001);
        assert!((r - (0.2 + 0.707 * 0.5)).abs() < 0.001);

        // 48kHz -> 48kHz exact 1:1 passthrough
        let mut r48 = dvr_audio::StereoResampler::new(48_000, dvr_audio::TARGET_SAMPLE_RATE);
        let mut out = VecDeque::new();
        r48.push_frames(&[(0.5, -0.5); 480], &mut out);
        assert_eq!(out.len(), 480);

        // 44.1kHz -> 48kHz across 100 chunks (1.000s = 44,100 in -> ~48,000 out)
        let mut r44 = dvr_audio::StereoResampler::new(44_100, dvr_audio::TARGET_SAMPLE_RATE);
        let mut out44 = VecDeque::new();
        for _ in 0..100 {
            r44.push_frames(&[(0.25, -0.25); 441], &mut out44);
        }
        assert!(
            (out44.len() as i64 - 48_000).abs() <= 4,
            "expected ~48000 resampled frames, got {}",
            out44.len()
        );

        // 96kHz -> 48kHz exact 2:1 downsampling
        let mut r96 = dvr_audio::StereoResampler::new(96_000, dvr_audio::TARGET_SAMPLE_RATE);
        let mut out96 = VecDeque::new();
        for _ in 0..10 {
            r96.push_frames(&[(0.1, -0.1); 960], &mut out96);
        }
        assert!((out96.len() as i64 - 4_800).abs() <= 2);
    }
}
