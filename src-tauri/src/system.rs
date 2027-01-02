use crate::models::{
    DriveInfo, FanReading, FsEntry, HardwareTelemetry, ProcessUsageItem, SensorReading, SystemInfo,
    TelemetryHistoryPoint,
};
use std::collections::{HashMap, VecDeque};
use std::fs;
#[cfg(target_os = "windows")]
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{
    Components, CpuRefreshKind, Disks, MemoryRefreshKind, Pid, ProcessRefreshKind,
    ProcessesToUpdate, RefreshKind, System,
};

const TELEMETRY_HISTORY_WINDOW_MS: u64 = 60 * 60 * 1000; // Full 1-hour rolling window
const TELEMETRY_HISTORY_MAX_POINTS: usize = 720; // Up to 720 samples (5s interval = 60 min)

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn push_telemetry_history_point(
    buf: &mut VecDeque<TelemetryHistoryPoint>,
    pt: TelemetryHistoryPoint,
) {
    let cutoff = pt.timestamp_ms.saturating_sub(TELEMETRY_HISTORY_WINDOW_MS);
    while let Some(front) = buf.front() {
        if front.timestamp_ms < cutoff {
            buf.pop_front();
        } else {
            break;
        }
    }
    buf.push_back(pt);
    while buf.len() > TELEMETRY_HISTORY_MAX_POINTS {
        buf.pop_front();
    }
}

#[derive(Clone, Default)]
struct CpuClockReading {
    avg_mhz: Option<u32>,
    boost_mhz: Option<u32>,
    base_mhz: Option<u32>,
    core_clocks_mhz: Vec<u32>,
    core_usages: Vec<f32>,
}

/// Computes exact 0.0..=100.0% CPU utilization from two Windows `GetSystemTimes(idle, kernel, user)`
/// snapshots (note: Windows `kernel` time ALREADY includes `idle` time per Win32 spec).
/// Immune to Windows PDH counter corruption & `sysinfo` 100%-stuck bugs on AMD Ryzen / localized OSes!
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn compute_win32_system_times_cpu_pct(
    prev: (u64, u64, u64),
    curr: (u64, u64, u64),
) -> Option<f32> {
    let d_idle = curr.0.saturating_sub(prev.0);
    let d_kernel = curr.1.saturating_sub(prev.1);
    let d_user = curr.2.saturating_sub(prev.2);
    let d_total = d_kernel.saturating_add(d_user);
    if d_total == 0 {
        return None;
    }
    let d_busy = d_total.saturating_sub(d_idle);
    let pct = ((d_busy as f64 / d_total as f64) * 100.0).clamp(0.0, 100.0);
    Some(((pct * 10.0).round() / 10.0) as f32)
}

#[cfg(target_os = "windows")]
mod win32_cpu_usage {
    use super::compute_win32_system_times_cpu_pct;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FILETIME {
        low: u32,
        high: u32,
    }

    impl FILETIME {
        #[inline]
        fn to_u64(self) -> u64 {
            ((self.high as u64) << 32) | (self.low as u64)
        }
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemTimes(
            lp_idle_time: *mut FILETIME,
            lp_kernel_time: *mut FILETIME,
            lp_user_time: *mut FILETIME,
        ) -> i32;
    }

    fn read_times() -> Option<(u64, u64, u64)> {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        if ok != 0 {
            Some((idle.to_u64(), kernel.to_u64(), user.to_u64()))
        } else {
            None
        }
    }

    pub struct WinCpuUsageMonitor {
        prev: Option<(u64, u64, u64)>,
        last_pct: f32,
    }

    impl WinCpuUsageMonitor {
        pub fn new() -> Self {
            Self {
                prev: read_times(),
                last_pct: 0.0,
            }
        }

        pub fn poll(&mut self) -> Option<f32> {
            let curr = read_times()?;
            let out = match self.prev {
                Some(prev) => {
                    if let Some(pct) = compute_win32_system_times_cpu_pct(prev, curr) {
                        self.last_pct = pct;
                        Some(pct)
                    } else {
                        Some(self.last_pct)
                    }
                }
                None => Some(self.last_pct),
            };
            self.prev = Some(curr);
            out
        }

        pub fn reset_baseline(&mut self) {
            self.prev = read_times();
        }
    }
}

/// Parses a Windows PDH `\Processor Information(*)` instance name such as `"0,0"`, `"0,15"`, `"1,3"`
/// into a sortable `(group, core_index)` pair, ignoring aggregate instances like `"_Total"` or `"0,_Total"`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn parse_pdh_core_instance(name: &str) -> Option<(u32, u32)> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.contains("_Total") {
        return None;
    }
    let (g, c) = trimmed.split_once(',')?;
    Some((g.parse::<u32>().ok()?, c.parse::<u32>().ok()?))
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn scale_cpu_perf_pct_to_mhz(base_mhz: u32, perf_pct: f64) -> Option<u32> {
    if base_mhz == 0 || !perf_pct.is_finite() || perf_pct < 5.0 || perf_pct > 300.0 {
        return None;
    }
    let mhz = (base_mhz as f64 * (perf_pct / 100.0)).round() as u32;
    if (200..=9500).contains(&mhz) {
        Some(mhz)
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
mod win32_cpu_clock {
    use super::{parse_pdh_core_instance, scale_cpu_perf_pct_to_mhz, CpuClockReading};
    use std::ffi::c_void;

    type PDH_HQUERY = isize;
    type PDH_HCOUNTER = isize;
    type PDH_STATUS = i32;

    const PDH_FMT_DOUBLE: u32 = 0x0000_0200;
    const PDH_MORE_DATA: i32 = -2147481646i32; // 0x800007D2u32 as i32
    const PDH_CSTATUS_VALID_DATA: u32 = 0x0000_0000;
    const PDH_CSTATUS_NEW_DATA: u32 = 0x0000_0001;
    const PROCESSOR_INFORMATION_LEVEL: i32 = 11;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct ProcessorPowerInfo {
        number: u32,
        max_mhz: u32,
        current_mhz: u32,
        mhz_limit: u32,
        max_idle_state: u32,
        current_idle_state: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PdhFmtCounterValueDouble {
        c_status: u32,
        _pad: u32,
        double_value: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PdhFmtCounterValueItemW {
        sz_name: *const u16,
        fmt_value: PdhFmtCounterValueDouble,
    }

    const _: () = assert!(std::mem::size_of::<ProcessorPowerInfo>() == 24);
    const _: () = assert!(std::mem::size_of::<PdhFmtCounterValueDouble>() == 16);
    const _: () = assert!(std::mem::size_of::<PdhFmtCounterValueItemW>() == 24);

    #[link(name = "powrprof")]
    extern "system" {
        fn CallNtPowerInformation(
            information_level: i32,
            input_buffer: *const c_void,
            input_buffer_length: u32,
            output_buffer: *mut c_void,
            output_buffer_length: u32,
        ) -> i32;
    }

    #[link(name = "pdh")]
    extern "system" {
        fn PdhOpenQueryW(
            sz_data_source: *const u16,
            dw_user_data: usize,
            ph_query: *mut PDH_HQUERY,
        ) -> PDH_STATUS;
        fn PdhAddEnglishCounterW(
            h_query: PDH_HQUERY,
            sz_full_counter_path: *const u16,
            dw_user_data: usize,
            ph_counter: *mut PDH_HCOUNTER,
        ) -> PDH_STATUS;
        fn PdhCollectQueryData(h_query: PDH_HQUERY) -> PDH_STATUS;
        fn PdhGetFormattedCounterArrayW(
            h_counter: PDH_HCOUNTER,
            dw_format: u32,
            lpdw_buffer_size: *mut u32,
            lpdw_item_count: *mut u32,
            item_buffer: *mut PdhFmtCounterValueItemW,
        ) -> PDH_STATUS;
        fn PdhCloseQuery(h_query: PDH_HQUERY) -> PDH_STATUS;
    }

    fn query_power_info(logical_cpus: usize) -> (Option<u32>, Vec<u32>) {
        let count = logical_cpus.clamp(1, 64);
        let mut buf = vec![ProcessorPowerInfo::default(); count];
        let byte_len = (buf.len() * std::mem::size_of::<ProcessorPowerInfo>()) as u32;
        let status = unsafe {
            CallNtPowerInformation(
                PROCESSOR_INFORMATION_LEVEL,
                std::ptr::null(),
                0,
                buf.as_mut_ptr() as *mut c_void,
                byte_len,
            )
        };
        if status != 0 {
            return (None, Vec::new());
        }
        let base = buf
            .iter()
            .map(|p| p.max_mhz)
            .filter(|&m| m >= 400)
            .max();
        let currents: Vec<u32> = buf
            .iter()
            .map(|p| if p.current_mhz >= 200 { p.current_mhz } else { p.max_mhz })
            .filter(|&m| m >= 200)
            .collect();
        (base, currents)
    }

    unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while len < 128 && *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    pub struct WinCpuClockMonitor {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        usage_counter: PDH_HCOUNTER,
        base_mhz: u32,
        logical_cpus: usize,
        primed: bool,
    }

    impl WinCpuClockMonitor {
        pub fn new(logical_cpus: usize, sysinfo_freq_mhz: u32) -> Self {
            let (powr_base, _) = query_power_info(logical_cpus);
            let base_mhz = powr_base.unwrap_or(sysinfo_freq_mhz);
            let mut query: PDH_HQUERY = 0;
            let mut counter: PDH_HCOUNTER = 0;
            let mut usage_counter: PDH_HCOUNTER = 0;
            let mut primed = false;

            unsafe {
                if PdhOpenQueryW(std::ptr::null(), 0, &mut query) == 0 && query != 0 {
                    // PdhAddEnglishCounterW works identically on Hungarian, English & all Windows locales!
                    let path: Vec<u16> = "\\Processor Information(*)\\% Processor Performance\0"
                        .encode_utf16()
                        .collect();
                    let usage_path: Vec<u16> = "\\Processor Information(*)\\% Processor Time\0"
                        .encode_utf16()
                        .collect();
                    let ok_perf = PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) == 0
                        && counter != 0;
                    let _ = PdhAddEnglishCounterW(query, usage_path.as_ptr(), 0, &mut usage_counter);
                    if ok_perf || usage_counter != 0 {
                        if PdhCollectQueryData(query) == 0 {
                            primed = true;
                        }
                    } else {
                        let _ = PdhCloseQuery(query);
                        query = 0;
                        counter = 0;
                        usage_counter = 0;
                    }
                }
            }

            Self {
                query,
                counter,
                usage_counter,
                base_mhz,
                logical_cpus: logical_cpus.max(1),
                primed,
            }
        }

        pub fn poll(&mut self, fallback_base_mhz: u32) -> CpuClockReading {
            if self.base_mhz == 0 {
                let (powr_base, _) = query_power_info(self.logical_cpus);
                self.base_mhz = powr_base.unwrap_or(fallback_base_mhz);
            }
            let base = self.base_mhz;
            let mut core_usages_out: Vec<f32> = Vec::new();

            if self.query != 0 && (self.counter != 0 || self.usage_counter != 0) && base >= 400 {
                unsafe {
                    if PdhCollectQueryData(self.query) == 0 {
                        if !self.primed {
                            self.primed = true;
                        } else {
                            // Per-core CPU usage % (same PDH collect pass -> <0.03ms!)
                            if self.usage_counter != 0 {
                                let mut u_bytes: u32 = 0;
                                let mut u_items: u32 = 0;
                                let ust = PdhGetFormattedCounterArrayW(
                                    self.usage_counter,
                                    PDH_FMT_DOUBLE,
                                    &mut u_bytes,
                                    &mut u_items,
                                    std::ptr::null_mut(),
                                );
                                if (ust == PDH_MORE_DATA || ust == 0) && u_bytes >= 24 && u_items > 0 {
                                    let u64_len = (u_bytes as usize + 7) / 8;
                                    let mut u_aligned: Vec<u64> = vec![0u64; u64_len];
                                    let mut act_b = u_bytes;
                                    let mut act_i = u_items;
                                    if PdhGetFormattedCounterArrayW(
                                        self.usage_counter,
                                        PDH_FMT_DOUBLE,
                                        &mut act_b,
                                        &mut act_i,
                                        u_aligned.as_mut_ptr() as *mut PdhFmtCounterValueItemW,
                                    ) == 0
                                        && act_i > 0
                                    {
                                        let items = std::slice::from_raw_parts(
                                            u_aligned.as_ptr() as *const PdhFmtCounterValueItemW,
                                            act_i as usize,
                                        );
                                        let mut per_core_u: Vec<((u32, u32), f32)> = Vec::new();
                                        for item in items {
                                            let cs = item.fmt_value.c_status;
                                            if cs != PDH_CSTATUS_VALID_DATA && cs != PDH_CSTATUS_NEW_DATA {
                                                continue;
                                            }
                                            let val = item.fmt_value.double_value;
                                            if !val.is_finite() {
                                                continue;
                                            }
                                            let name = wide_ptr_to_string(item.sz_name);
                                            if let Some(key) = parse_pdh_core_instance(&name) {
                                                per_core_u.push((
                                                    key,
                                                    ((val.clamp(0.0, 100.0) * 10.0).round() / 10.0) as f32,
                                                ));
                                            }
                                        }
                                        per_core_u.sort_by_key(|(k, _)| *k);
                                        core_usages_out = per_core_u
                                            .into_iter()
                                            .map(|(_, v)| v)
                                            .take(32)
                                            .collect();
                                    }
                                }
                            }

                            let mut buf_bytes: u32 = 0;
                            let mut item_count: u32 = 0;
                            let st = if self.counter != 0 {
                                PdhGetFormattedCounterArrayW(
                                    self.counter,
                                    PDH_FMT_DOUBLE,
                                    &mut buf_bytes,
                                    &mut item_count,
                                    std::ptr::null_mut(),
                                )
                            } else {
                                -1
                            };
                            if (st == PDH_MORE_DATA || st == 0) && buf_bytes >= 24 && item_count > 0 {
                                // 8-byte aligned backing allocation for PDH_FMT_COUNTERVALUE_ITEM_W array + trailing strings
                                let u64_len = (buf_bytes as usize + 7) / 8;
                                let mut aligned: Vec<u64> = vec![0u64; u64_len];
                                let mut actual_bytes = buf_bytes;
                                let mut actual_items = item_count;
                                if PdhGetFormattedCounterArrayW(
                                    self.counter,
                                    PDH_FMT_DOUBLE,
                                    &mut actual_bytes,
                                    &mut actual_items,
                                    aligned.as_mut_ptr() as *mut PdhFmtCounterValueItemW,
                                ) == 0
                                    && actual_items > 0
                                {
                                    let items = std::slice::from_raw_parts(
                                        aligned.as_ptr() as *const PdhFmtCounterValueItemW,
                                        actual_items as usize,
                                    );
                                    let mut total_mhz: Option<u32> = None;
                                    let mut per_core: Vec<((u32, u32), u32)> = Vec::new();

                                    for item in items {
                                        let cs = item.fmt_value.c_status;
                                        if cs != PDH_CSTATUS_VALID_DATA && cs != PDH_CSTATUS_NEW_DATA
                                        {
                                            continue;
                                        }
                                        let Some(mhz) =
                                            scale_cpu_perf_pct_to_mhz(base, item.fmt_value.double_value)
                                        else {
                                            continue;
                                        };
                                        let name = wide_ptr_to_string(item.sz_name);
                                        if name == "_Total" {
                                            total_mhz = Some(mhz);
                                        } else if let Some(key) = parse_pdh_core_instance(&name) {
                                            per_core.push((key, mhz));
                                        }
                                    }

                                    per_core.sort_by_key(|(k, _)| *k);
                                    let core_clocks: Vec<u32> =
                                        per_core.into_iter().map(|(_, m)| m).take(32).collect();
                                    let boost_mhz = core_clocks.iter().copied().max().or(total_mhz);
                                    let avg_mhz = total_mhz.or_else(|| {
                                        if core_clocks.is_empty() {
                                            None
                                        } else {
                                            let sum: u64 =
                                                core_clocks.iter().map(|&v| v as u64).sum();
                                            Some((sum / core_clocks.len() as u64) as u32)
                                        }
                                    });
                                    if avg_mhz.is_some() || !core_clocks.is_empty() {
                                        return CpuClockReading {
                                            avg_mhz,
                                            boost_mhz,
                                            base_mhz: Some(base),
                                            core_clocks_mhz: core_clocks,
                                            core_usages: core_usages_out,
                                        };
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Fallback: PowrProf CallNtPowerInformation
            let (powr_base, currents) = query_power_info(self.logical_cpus);
            let boost_mhz = currents.iter().copied().max();
            let avg_mhz = if currents.is_empty() {
                powr_base
            } else {
                let sum: u64 = currents.iter().map(|&v| v as u64).sum();
                Some((sum / currents.len() as u64) as u32)
            };
            CpuClockReading {
                avg_mhz,
                boost_mhz,
                base_mhz: powr_base.or(if base > 0 { Some(base) } else { None }),
                core_clocks_mhz: currents.into_iter().take(32).collect(),
                core_usages: core_usages_out,
            }
        }
    }

    impl Drop for WinCpuClockMonitor {
        fn drop(&mut self) {
            if self.query != 0 {
                unsafe {
                    let _ = PdhCloseQuery(self.query);
                }
            }
        }
    }
}

/// Native dynamic `nvapi64.dll` tachometer reader (`NvAPI_GPU_GetTachReading`).
/// Takes <0.05ms with ZERO third-party software and returns exact NVIDIA GPU Fan RPM!
#[cfg(target_os = "windows")]
fn query_nvidia_fan_rpm() -> Option<u32> {
    use once_cell::sync::OnceCell;
    use std::ffi::c_void;

    type HMODULE = *mut c_void;
    type FARPROC = *const c_void;
    type NvGpuHandle = *mut c_void;
    type FnQueryInterface = unsafe extern "C" fn(u32) -> *const c_void;
    type FnInit = unsafe extern "C" fn() -> i32;
    type FnEnumGpus = unsafe extern "C" fn(*mut NvGpuHandle, *mut u32) -> i32;
    type FnGetTach = unsafe extern "C" fn(NvGpuHandle, *mut u32) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(lpLibFileName: *const u16) -> HMODULE;
        fn GetProcAddress(hModule: HMODULE, lpProcName: *const u8) -> FARPROC;
    }

    struct NvApiTach {
        gpu_handle: NvGpuHandle,
        get_tach: FnGetTach,
    }
    unsafe impl Send for NvApiTach {}
    unsafe impl Sync for NvApiTach {}

    static NVAPI_TACH: OnceCell<Option<NvApiTach>> = OnceCell::new();

    let api = NVAPI_TACH
        .get_or_init(|| unsafe {
            let wide: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
            let hmod = LoadLibraryW(wide.as_ptr());
            if hmod.is_null() {
                return None;
            }
            let p_qi = GetProcAddress(hmod, b"nvapi_QueryInterface\0".as_ptr());
            if p_qi.is_null() {
                return None;
            }
            let qi: FnQueryInterface = std::mem::transmute(p_qi);
            let p_init = qi(0x0150_E828); // NvAPI_Initialize
            let p_enum = qi(0xE5AC_921F); // NvAPI_EnumPhysicalGPUs
            let p_tach = qi(0x5F60_8315); // NvAPI_GPU_GetTachReading
            if p_init.is_null() || p_enum.is_null() || p_tach.is_null() {
                return None;
            }
            let init_fn: FnInit = std::mem::transmute(p_init);
            if init_fn() != 0 {
                return None;
            }
            let enum_fn: FnEnumGpus = std::mem::transmute(p_enum);
            let mut handles: [NvGpuHandle; 64] = [std::ptr::null_mut(); 64];
            let mut count: u32 = 0;
            if enum_fn(handles.as_mut_ptr(), &mut count) != 0 || count == 0 || handles[0].is_null()
            {
                return None;
            }
            Some(NvApiTach {
                gpu_handle: handles[0],
                get_tach: std::mem::transmute(p_tach),
            })
        })
        .as_ref()?;

    let mut rpm: u32 = 0;
    let rc = unsafe { (api.get_tach)(api.gpu_handle, &mut rpm) };
    if rc == 0 && rpm <= 15_000 {
        Some(rpm)
    } else {
        None
    }
}

#[cfg(not(target_os = "windows"))]
fn query_nvidia_fan_rpm() -> Option<u32> {
    None
}

/// Ultra-fast (<0.08ms) native in-process `nvml.dll` GPU telemetry reader for Windows NVIDIA cards.
/// Zero external `nvidia-smi.exe` process spawns -> ZERO DX12/Vulkan frame-time stutters even when
/// the live in-game Diagnostic Overlay refreshes at 2–4 Hz!
#[cfg(target_os = "windows")]
fn query_nvml_fast() -> Option<DynamicGpuSample> {
    use once_cell::sync::OnceCell;
    use std::ffi::c_void;

    type HMODULE = *mut c_void;
    type FARPROC = *const c_void;
    type NvmlDevice = *mut c_void;
    type FnInit = unsafe extern "C" fn() -> u32;
    type FnGetHandle = unsafe extern "C" fn(u32, *mut NvmlDevice) -> u32;
    type FnGetName = unsafe extern "C" fn(NvmlDevice, *mut u8, u32) -> u32;
    type FnGetDriver = unsafe extern "C" fn(*mut u8, u32) -> u32;
    type FnGetTemp = unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> u32;
    type FnGetUtil = unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> u32;
    type FnGetMem = unsafe extern "C" fn(NvmlDevice, *mut NvmlMemory) -> u32;
    type FnGetClock = unsafe extern "C" fn(NvmlDevice, u32, *mut u32) -> u32;
    type FnGetPower = unsafe extern "C" fn(NvmlDevice, *mut u32) -> u32;
    type FnGetFan = unsafe extern "C" fn(NvmlDevice, *mut u32) -> u32;

    #[repr(C)]
    #[derive(Default)]
    struct NvmlUtilization {
        gpu: u32,
        memory: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct NvmlMemory {
        total: u64,
        free: u64,
        used: u64,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(lpLibFileName: *const u16) -> HMODULE;
        fn GetProcAddress(hModule: HMODULE, lpProcName: *const u8) -> FARPROC;
    }

    struct NvmlApi {
        device: NvmlDevice,
        name: Option<String>,
        driver: Option<String>,
        get_temp: Option<FnGetTemp>,
        get_util: Option<FnGetUtil>,
        get_mem: Option<FnGetMem>,
        get_clock: Option<FnGetClock>,
        get_power: Option<FnGetPower>,
        get_fan: Option<FnGetFan>,
    }
    unsafe impl Send for NvmlApi {}
    unsafe impl Sync for NvmlApi {}

    static NVML: OnceCell<Option<NvmlApi>> = OnceCell::new();

    let api = NVML
        .get_or_init(|| unsafe {
            let paths = [
                "nvml.dll\0",
                "C:\\Windows\\System32\\nvml.dll\0",
                "C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll\0",
            ];
            let mut hmod: HMODULE = std::ptr::null_mut();
            for p in paths {
                let w: Vec<u16> = p.encode_utf16().collect();
                hmod = LoadLibraryW(w.as_ptr());
                if !hmod.is_null() {
                    break;
                }
            }
            if hmod.is_null() {
                return None;
            }
            let sym = |name: &[u8]| GetProcAddress(hmod, name.as_ptr());
            let p_init = sym(b"nvmlInit_v2\0");
            let p_handle = sym(b"nvmlDeviceGetHandleByIndex_v2\0");
            if p_init.is_null() || p_handle.is_null() {
                return None;
            }
            let init_fn: FnInit = std::mem::transmute(p_init);
            if init_fn() != 0 {
                return None;
            }
            let handle_fn: FnGetHandle = std::mem::transmute(p_handle);
            let mut dev: NvmlDevice = std::ptr::null_mut();
            if handle_fn(0, &mut dev) != 0 || dev.is_null() {
                return None;
            }

            let name = {
                let p = sym(b"nvmlDeviceGetName\0");
                if !p.is_null() {
                    let f: FnGetName = std::mem::transmute(p);
                    let mut buf = [0u8; 96];
                    if f(dev, buf.as_mut_ptr(), buf.len() as u32) == 0 {
                        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                        let s = String::from_utf8_lossy(&buf[..end]).trim().to_string();
                        if s.is_empty() { None } else { Some(s) }
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            let driver = {
                let p = sym(b"nvmlSystemGetDriverVersion\0");
                if !p.is_null() {
                    let f: FnGetDriver = std::mem::transmute(p);
                    let mut buf = [0u8; 64];
                    if f(buf.as_mut_ptr(), buf.len() as u32) == 0 {
                        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                        let s = String::from_utf8_lossy(&buf[..end]).trim().to_string();
                        if s.is_empty() { None } else { Some(s) }
                    } else {
                        None
                    }
                } else {
                    None
                }
            };

            let opt_fn = |p: FARPROC| if p.is_null() { None } else { Some(p) };
            Some(NvmlApi {
                device: dev,
                name,
                driver,
                get_temp: opt_fn(sym(b"nvmlDeviceGetTemperature\0")).map(|p| std::mem::transmute(p)),
                get_util: opt_fn(sym(b"nvmlDeviceGetUtilizationRates\0")).map(|p| std::mem::transmute(p)),
                get_mem: opt_fn(sym(b"nvmlDeviceGetMemoryInfo\0")).map(|p| std::mem::transmute(p)),
                get_clock: opt_fn(sym(b"nvmlDeviceGetClockInfo\0")).map(|p| std::mem::transmute(p)),
                get_power: opt_fn(sym(b"nvmlDeviceGetPowerUsage\0")).map(|p| std::mem::transmute(p)),
                get_fan: opt_fn(sym(b"nvmlDeviceGetFanSpeed\0")).map(|p| std::mem::transmute(p)),
            })
        })
        .as_ref()?;

    unsafe {
        let mut temp_c = None;
        if let Some(f) = api.get_temp {
            let mut t: u32 = 0;
            if f(api.device, 0, &mut t) == 0 && t > 0 && t < 130 {
                temp_c = Some(t as f32);
            }
        }
        let mut usage_percent = None;
        if let Some(f) = api.get_util {
            let mut u = NvmlUtilization::default();
            if f(api.device, &mut u) == 0 && u.gpu <= 100 {
                usage_percent = Some(u.gpu as f32);
            }
        }
        let (mut vram_used_mb, mut vram_total_mb) = (None, None);
        if let Some(f) = api.get_mem {
            let mut m = NvmlMemory::default();
            if f(api.device, &mut m) == 0 && m.total > 0 {
                vram_used_mb = Some(m.used / (1024 * 1024));
                vram_total_mb = Some(m.total / (1024 * 1024));
            }
        }
        let (mut clock_mhz, mut mem_clock_mhz) = (None, None);
        if let Some(f) = api.get_clock {
            let mut gc: u32 = 0;
            if f(api.device, 0, &mut gc) == 0 && gc > 0 {
                clock_mhz = Some(gc);
            }
            let mut mc: u32 = 0;
            if f(api.device, 2, &mut mc) == 0 && mc > 0 {
                mem_clock_mhz = Some(mc);
            }
        }
        let mut power_w = None;
        if let Some(f) = api.get_power {
            let mut mw: u32 = 0;
            if f(api.device, &mut mw) == 0 && mw > 0 {
                power_w = Some((mw as f32 / 100.0).round() / 10.0);
            }
        }
        let mut fan_percent = None;
        if let Some(f) = api.get_fan {
            let mut fp: u32 = 0;
            if f(api.device, &mut fp) == 0 && fp <= 100 {
                fan_percent = Some(fp);
            }
        }
        Some(DynamicGpuSample {
            vendor: Some("NVIDIA".to_string()),
            name: api.name.clone(),
            temp_c,
            usage_percent,
            vram_used_mb,
            vram_total_mb,
            clock_mhz,
            mem_clock_mhz,
            power_w,
            fan_percent,
            driver: api.driver.clone(),
        })
    }
}

#[cfg(not(target_os = "windows"))]
fn query_nvml_fast() -> Option<DynamicGpuSample> {
    None
}

/// Parses a Windows WDDM GPU PerfCounter instance name such as
/// `"pid_14208_luid_0x00000000_0x00010D4C_phys_0_eng_0_engtype_3D"` into its PID (`14208`).
#[allow(dead_code)]
pub fn parse_wddm_gpu_instance_pid(instance_name: &str) -> Option<u32> {
    let lower = instance_name.to_lowercase();
    let idx = lower.find("pid_")?;
    let digits: String = lower[idx + 4..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok().filter(|&p| p > 0)
}

/// Returns true if a Windows/OS kernel process must NEVER be terminated from PrimeStation's Process Manager.
pub fn is_protected_system_process(pid: u32, name: &str) -> bool {
    if pid <= 4 || pid == std::process::id() {
        return true;
    }
    let l = name.trim().to_lowercase();
    matches!(
        l.as_str(),
        "system"
            | "system idle process"
            | "idle"
            | "registry"
            | "memory compression"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "winlogon.exe"
            | "services.exe"
            | "lsass.exe"
            | "lsm.exe"
            | "dwm.exe"
            | "fontdrvhost.exe"
            | "kernel_task"
            | "launchd"
    )
}

#[cfg(target_os = "windows")]
fn query_windows_per_process_gpu_vram() -> HashMap<u32, (Option<f32>, Option<u64>)> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let mut map: HashMap<u32, (Option<f32>, Option<u64>)> = HashMap::new();

    // Universal Windows WDDM Perf Counters (NVIDIA + AMD Radeon + Intel Arc!)
    let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$vram = @{}
$gpu = @{}
$mc = (Get-Counter '\GPU Process Memory(*)\Dedicated Usage').CounterSamples
foreach ($s in $mc) {
  if ($s.InstanceName -match 'pid_(\d+)_' -and $s.CookedValue -gt 1048576) {
    $p = [string]$matches[1]
    $mb = [int64][math]::Round($s.CookedValue / 1MB)
    if ($vram.ContainsKey($p)) { $vram[$p] = [int64]$vram[$p] + $mb } else { $vram[$p] = $mb }
  }
}
$ec = (Get-Counter '\GPU Engine(*)\Utilization Percentage').CounterSamples
foreach ($s in $ec) {
  if ($s.InstanceName -match 'pid_(\d+)_' -and $s.CookedValue -gt 0.2) {
    $p = [string]$matches[1]
    $v = [double]$s.CookedValue
    if ($gpu.ContainsKey($p)) { $gpu[$p] = [double]$gpu[$p] + $v } else { $gpu[$p] = $v }
  }
}
$pids = ($vram.Keys + $gpu.Keys) | Select-Object -Unique
$out = foreach ($p in $pids) {
  [PSCustomObject]@{
    pid = [int]$p
    gpu = if ($gpu.ContainsKey($p)) { [math]::Min(100, [math]::Round($gpu[$p], 1)) } else { $null }
    vram = if ($vram.ContainsKey($p)) { [int64]$vram[$p] } else { $null }
  }
}
if ($out) { $out | ConvertTo-Json -Compress }
"#;
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
        .creation_flags(CREATE_NO_WINDOW);
    if let Some(raw) = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(4)) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw.trim()) {
            let rows: Vec<&serde_json::Value> = match &v {
                serde_json::Value::Array(a) => a.iter().collect(),
                serde_json::Value::Object(_) => vec![&v],
                _ => Vec::new(),
            };
            for r in rows {
                if let Some(pid) = r.get("pid").and_then(|x| x.as_u64()).map(|x| x as u32) {
                    let g = r.get("gpu").and_then(|x| x.as_f64()).map(|x| x as f32);
                    let m = r.get("vram").and_then(|x| x.as_u64());
                    map.insert(pid, (g, m));
                }
            }
        }
    }

    // Supplement with nvidia-smi per-process VRAM if WDDM returned empty (e.g. compute/CUDA workloads)
    if map.is_empty() {
        let mut nv = Command::new("nvidia-smi");
        nv.args([
            "--query-compute-apps=pid,used_memory",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW);
        if let Some(txt) = crate::cache::run_command_with_timeout(nv, Duration::from_secs(2)) {
            for line in txt.lines() {
                let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                if parts.len() >= 2 {
                    if let (Ok(pid), Ok(mb)) = (parts[0].parse::<u32>(), parts[1].parse::<u64>()) {
                        map.insert(pid, (None, Some(mb)));
                    }
                }
            }
        }
    }

    map
}

#[cfg(not(target_os = "windows"))]
fn query_windows_per_process_gpu_vram() -> HashMap<u32, (Option<f32>, Option<u64>)> {
    HashMap::new()
}

/// Samples active processes across a crisp 280ms delta and returns top 30 CPU / GPU / VRAM / RAM consumers.
pub fn get_running_processes(sort_by: Option<&str>) -> Vec<ProcessUsageItem> {
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
            .with_processes(ProcessRefreshKind::nothing().with_cpu().with_memory()),
    );
    let logical_cpus = sys.cpus().len().max(1) as f32;
    let self_pid = std::process::id();

    // First sample + short delta (simultaneously run Windows WDDM GPU/VRAM query in parallel thread!)
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    let gpu_handle = thread::spawn(query_windows_per_process_gpu_vram);
    thread::sleep(Duration::from_millis(280));
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    let gpu_map = gpu_handle.join().unwrap_or_default();

    let mut list: Vec<ProcessUsageItem> = Vec::new();
    for (pid, proc_info) in sys.processes() {
        let pid_u32 = pid.as_u32();
        let name = proc_info.name().to_string_lossy().to_string();
        if name.is_empty() || name.eq_ignore_ascii_case("System Idle Process") || pid_u32 == 0 {
            continue;
        }
        // Normalize CPU % to 0..100% total system CPU (matching Windows Task Manager!)
        let cpu_pct = ((proc_info.cpu_usage() / logical_cpus) * 10.0).round() / 10.0;
        let cpu_pct = cpu_pct.clamp(0.0, 100.0);
        let mem_mb = proc_info.memory() / (1024 * 1024);
        let (gpu_pct, vram_mb) = gpu_map.get(&pid_u32).copied().unwrap_or((None, None));

        if cpu_pct < 0.1 && mem_mb < 15 && gpu_pct.is_none() && vram_mb.is_none() {
            continue;
        }

        list.push(ProcessUsageItem {
            pid: pid_u32,
            is_self: pid_u32 == self_pid,
            is_system: is_protected_system_process(pid_u32, &name),
            name,
            cpu_percent: cpu_pct,
            memory_mb: mem_mb,
            gpu_percent: gpu_pct,
            vram_mb,
        });
    }

    match sort_by.unwrap_or("cpu") {
        "gpu" => list.sort_by(|a, b| {
            b.gpu_percent
                .unwrap_or(-1.0)
                .partial_cmp(&a.gpu_percent.unwrap_or(-1.0))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.vram_mb.unwrap_or(0).cmp(&a.vram_mb.unwrap_or(0)))
                .then_with(|| {
                    b.cpu_percent
                        .partial_cmp(&a.cpu_percent)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        }),
        "vram" => list.sort_by(|a, b| {
            b.vram_mb
                .unwrap_or(0)
                .cmp(&a.vram_mb.unwrap_or(0))
                .then_with(|| {
                    b.gpu_percent
                        .unwrap_or(-1.0)
                        .partial_cmp(&a.gpu_percent.unwrap_or(-1.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| b.memory_mb.cmp(&a.memory_mb))
        }),
        "ram" => list.sort_by(|a, b| b.memory_mb.cmp(&a.memory_mb)),
        _ => list.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.memory_mb.cmp(&a.memory_mb))
        }),
    }

    list.truncate(30);
    list
}

/// Safely terminates a user/background process by PID (protecting Windows kernel processes & PrimeStation itself).
pub fn kill_process_by_pid(pid: u32) -> Result<String, String> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
        true,
        ProcessRefreshKind::nothing(),
    );
    let name = sys
        .process(Pid::from_u32(pid))
        .map(|p| p.name().to_string_lossy().to_string())
        .unwrap_or_else(|| format!("PID {}", pid));

    if is_protected_system_process(pid, &name) {
        return Err(format!(
            "Cannot terminate protected system process '{}' (PID {}).",
            name, pid
        ));
    }

    crate::logger::info(
        "system",
        &format!("Terminating process '{}' (PID {}) via System Monitor", name, pid),
    );

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let status = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| format!("Failed to invoke taskkill: {}", e))?;
        if status.success() {
            return Ok(name);
        }
        // Fallback: sysinfo kill
        if let Some(p) = sys.process(Pid::from_u32(pid)) {
            if p.kill() {
                return Ok(name);
            }
        }
        Err(format!("Could not terminate '{}' (PID {}).", name, pid))
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Some(p) = sys.process(Pid::from_u32(pid)) {
            if p.kill() {
                return Ok(name);
            }
        }
        Err(format!("Could not terminate '{}' (PID {}).", name, pid))
    }
}

#[derive(Clone, Default)]
struct StaticGpuInfo {
    vendor: Option<String>,
    name: Option<String>,
    vram_total_mb: Option<u64>,
    driver: Option<String>,
}

#[derive(Default, Clone)]
struct DynamicGpuSample {
    vendor: Option<String>,
    name: Option<String>,
    temp_c: Option<f32>,
    usage_percent: Option<f32>,
    vram_used_mb: Option<u64>,
    vram_total_mb: Option<u64>,
    clock_mhz: Option<u32>,
    mem_clock_mhz: Option<u32>,
    power_w: Option<f32>,
    fan_percent: Option<u32>,
    driver: Option<String>,
}

/// Zero-stall asynchronous background hardware telemetry monitor.
/// Polls CPU, RAM, sensors, disks, and NVIDIA/AMD/Metal GPU metrics on a dedicated background OS thread
/// so `snapshot()` returns the latest cached reading in <5 microseconds with ZERO main-thread freeze!
pub struct TelemetryMonitor {
    cached: Arc<Mutex<HardwareTelemetry>>,
    history: Arc<Mutex<VecDeque<TelemetryHistoryPoint>>>,
    paused: Arc<AtomicBool>,
    diagnostic_hud_active: Arc<AtomicBool>,
    diagnostic_refresh_ms: Arc<AtomicU32>,
    web_companion_until_secs: Arc<AtomicU64>,
    reprobe: Arc<AtomicBool>,
    lifetime_uptime_seconds: Arc<AtomicU64>,
    lifetime_playtime_minutes: Arc<AtomicU64>,
    session_start: Instant,
    base_lifetime_uptime: u64,
}

const RECENT_TELEMETRY_WINDOW_MS: u64 = 5 * 60 * 1000;
const RECENT_TELEMETRY_MAX_POINTS: usize = 300;
const RECENT_TELEMETRY_FILE: &str = "telemetry_recent_5m.json";

fn load_recent_telemetry_history(
    base_dir: &std::path::Path,
    now_ms: u64,
) -> VecDeque<TelemetryHistoryPoint> {
    let path = base_dir.join(RECENT_TELEMETRY_FILE);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return VecDeque::with_capacity(256);
    };
    let Ok(mut pts) = serde_json::from_str::<Vec<TelemetryHistoryPoint>>(&raw) else {
        return VecDeque::with_capacity(256);
    };
    pts.retain(|p| {
        p.timestamp_ms <= now_ms.saturating_add(5_000)
            && now_ms.saturating_sub(p.timestamp_ms) <= RECENT_TELEMETRY_WINDOW_MS
    });
    pts.sort_by_key(|p| p.timestamp_ms);
    if pts.len() > RECENT_TELEMETRY_MAX_POINTS {
        let drop_n = pts.len() - RECENT_TELEMETRY_MAX_POINTS;
        pts.drain(0..drop_n);
    }
    let mut deque = VecDeque::with_capacity(pts.len().max(256));
    deque.extend(pts);
    deque
}

fn save_recent_telemetry_history(
    base_dir: &std::path::Path,
    buf: &VecDeque<TelemetryHistoryPoint>,
    now_ms: u64,
) {
    let recent: Vec<&TelemetryHistoryPoint> = buf
        .iter()
        .filter(|p| {
            p.timestamp_ms <= now_ms.saturating_add(5_000)
                && now_ms.saturating_sub(p.timestamp_ms) <= RECENT_TELEMETRY_WINDOW_MS
        })
        .collect();
    let tail: &[&TelemetryHistoryPoint] = if recent.len() > RECENT_TELEMETRY_MAX_POINTS {
        &recent[recent.len() - RECENT_TELEMETRY_MAX_POINTS..]
    } else {
        &recent[..]
    };
    if let Ok(json) = serde_json::to_vec(tail) {
        let _ = std::fs::create_dir_all(base_dir);
        let final_path = base_dir.join(RECENT_TELEMETRY_FILE);
        let tmp_path = base_dir.join(format!("{}.tmp", RECENT_TELEMETRY_FILE));
        if std::fs::write(&tmp_path, json).is_ok() {
            if std::fs::rename(&tmp_path, &final_path).is_err() {
                let _ = std::fs::copy(&tmp_path, &final_path);
                let _ = std::fs::remove_file(&tmp_path);
            }
        }
    }
}

impl TelemetryMonitor {
    pub fn new(
        base_dir: PathBuf,
        initial_lifetime_uptime_secs: u64,
        initial_lifetime_playtime_mins: u64,
    ) -> Self {
        let cached = Arc::new(Mutex::new(HardwareTelemetry::default()));
        let initial_history = load_recent_telemetry_history(&base_dir, now_unix_ms());
        let history = Arc::new(Mutex::new(initial_history));
        let paused = Arc::new(AtomicBool::new(false));
        let diagnostic_hud_active = Arc::new(AtomicBool::new(false));
        let diagnostic_refresh_ms = Arc::new(AtomicU32::new(500));
        let web_companion_until_secs = Arc::new(AtomicU64::new(0));
        let reprobe = Arc::new(AtomicBool::new(false));
        let lifetime_uptime_seconds = Arc::new(AtomicU64::new(initial_lifetime_uptime_secs));
        let lifetime_playtime_minutes = Arc::new(AtomicU64::new(initial_lifetime_playtime_mins));
        let session_start = Instant::now();
        let dir_for_recent_hist = base_dir.clone();

        // Lightweight persistent lifetime-uptime accumulator (flushes stats.json once per 60s!)
        {
            let uptime_arc = Arc::clone(&lifetime_uptime_seconds);
            let playtime_arc = Arc::clone(&lifetime_playtime_minutes);
            let dir_for_stats = base_dir;
            let start_ts = session_start;
            thread::Builder::new()
                .name("primestation-stats".into())
                .spawn(move || {
                    let st = crate::storage::Storage::new(dir_for_stats);
                    loop {
                        thread::sleep(Duration::from_secs(60));
                        let total_up = initial_lifetime_uptime_secs
                            .saturating_add(start_ts.elapsed().as_secs());
                        uptime_arc.store(total_up, Ordering::Relaxed);
                        let stats = crate::models::LifetimeStats {
                            total_uptime_seconds: total_up,
                            total_playtime_minutes: playtime_arc.load(Ordering::Relaxed),
                        };
                        let _ = st.save_lifetime_stats(&stats);
                    }
                })
                .ok();
        }

        let cached_bg = Arc::clone(&cached);
        let history_bg = Arc::clone(&history);
        let paused_bg = Arc::clone(&paused);
        let hud_active_bg = Arc::clone(&diagnostic_hud_active);
        let hud_refresh_bg = Arc::clone(&diagnostic_refresh_ms);
        let web_lease_bg = Arc::clone(&web_companion_until_secs);
        let reprobe_bg = Arc::clone(&reprobe);
        let uptime_bg = Arc::clone(&lifetime_uptime_seconds);
        let playtime_bg = Arc::clone(&lifetime_playtime_minutes);
        let session_start_bg = session_start;

        thread::Builder::new()
            .name("primestation-telemetry".into())
            .spawn(move || {
                let mut sys = System::new_with_specifics(
                    RefreshKind::nothing()
                        .with_cpu(CpuRefreshKind::everything())
                        .with_memory(MemoryRefreshKind::everything()),
                );
                sys.refresh_cpu_usage();
                let cpu_brand = sys
                    .cpus()
                    .first()
                    .map(|c| c.brand().trim().to_string())
                    .unwrap_or_default();
                let logical_cpus = sys.cpus().len().max(1);
                let init_freq_mhz = sys
                    .cpus()
                    .first()
                    .map(|c| c.frequency() as u32)
                    .unwrap_or(0);
                #[cfg(target_os = "windows")]
                let mut win_cpu_clock =
                    win32_cpu_clock::WinCpuClockMonitor::new(logical_cpus, init_freq_mhz);
                #[cfg(target_os = "windows")]
                let mut win_cpu_usage = win32_cpu_usage::WinCpuUsageMonitor::new();
                #[cfg(not(target_os = "windows"))]
                let _ = (logical_cpus, init_freq_mhz);
                let mut win_sensors = crate::sensors::WindowsSensorEngine::new(cpu_brand);
                #[cfg(target_os = "windows")]
                let is_elevated = is_process_elevated();
                let mut pawnio_installed = crate::sensors::is_pawnio_installed();
                let mut last_pawnio_check = Instant::now();
                let mut components = Components::new_with_refreshed_list();
                let mut disks = Disks::new_with_refreshed_list();
                let mut static_gpu: Option<StaticGpuInfo> = None;
                let mut last_disk_refresh = Instant::now() - Duration::from_secs(60);
                let mut last_gpu_sample: Option<DynamicGpuSample> = None;
                let mut last_gpu_poll = Instant::now() - Duration::from_secs(60);
                let mut last_history_push = Instant::now() - Duration::from_secs(60);
                let mut last_history_flush = Instant::now();
                let mut last_proc_poll = Instant::now() - Duration::from_secs(60);
                let mut cached_top_cpu: Option<ProcessUsageItem> = None;
                let mut cached_top_gpu: Option<ProcessUsageItem> = None;
                let mut cached_disk_free = 0.0f64;
                let mut cached_disk_total = 0.0f64;
                let mut was_paused = false;

                // Small warmup tick so first CPU delta is valid without blocking app startup
                thread::sleep(Duration::from_millis(250));

                loop {
                    let is_in_game_paused = paused_bg.load(Ordering::Relaxed);
                    let hud_live = hud_active_bg.load(Ordering::Relaxed);
                    let web_live = web_lease_bg.load(Ordering::Relaxed) >= (now_unix_ms() / 1000);
                    let live_observer = hud_live || web_live;
                    // STRICT ZERO-RESOURCE IN-GAME HIBERNATION:
                    // While a game is running (`paused == true`) AND neither Diagnostic HUD nor Web Companion
                    // is watching, sleep completely!
                    // When HUD or Web Companion IS active during gameplay, run ONLY ultra-light in-process
                    // native reads (<0.2ms: GetSystemTimes + PDH + NVML/NVAPI + shared-memory sensors — ZERO process spawns!).
                    if is_in_game_paused && !live_observer {
                        was_paused = true;
                        thread::sleep(Duration::from_secs(2));
                        continue;
                    }
                    if was_paused {
                        was_paused = false;
                        #[cfg(target_os = "windows")]
                        win_cpu_usage.reset_baseline();
                        #[cfg(not(target_os = "windows"))]
                        sys.refresh_cpu_usage();
                        thread::sleep(Duration::from_millis(220));
                    }

                    let fast_hud_only = is_in_game_paused && live_observer;

                    if reprobe_bg.swap(false, Ordering::SeqCst) {
                        pawnio_installed = crate::sensors::is_pawnio_installed();
                        last_pawnio_check = Instant::now();
                        win_sensors.force_reprobe();
                    } else if !fast_hud_only
                        && !pawnio_installed
                        && last_pawnio_check.elapsed() >= Duration::from_secs(20)
                    {
                        pawnio_installed = crate::sensors::is_pawnio_installed();
                        last_pawnio_check = Instant::now();
                    }

                    sys.refresh_memory();
                    #[cfg(target_os = "windows")]
                    let cpu_usage = match win_cpu_usage.poll() {
                        Some(pct) => pct,
                        None => {
                            sys.refresh_cpu_usage();
                            (sys.global_cpu_usage() * 10.0).round() / 10.0
                        }
                    };
                    #[cfg(not(target_os = "windows"))]
                    let cpu_usage = {
                        sys.refresh_cpu_specifics(
                            CpuRefreshKind::nothing().with_cpu_usage().with_frequency(),
                        );
                        (sys.global_cpu_usage() * 10.0).round() / 10.0
                    };

                    #[cfg(target_os = "windows")]
                    let cpu_clocks = {
                        let fb = sys.cpus().first().map(|c| c.frequency() as u32).unwrap_or(0);
                        win_cpu_clock.poll(fb)
                    };
                    #[cfg(not(target_os = "windows"))]
                    let cpu_clocks = {
                        let cores: Vec<u32> = sys
                            .cpus()
                            .iter()
                            .map(|c| c.frequency() as u32)
                            .filter(|&f| f > 0)
                            .take(32)
                            .collect();
                        let core_usages: Vec<f32> = sys
                            .cpus()
                            .iter()
                            .map(|c| (c.cpu_usage() * 10.0).round() / 10.0)
                            .take(32)
                            .collect();
                        let boost_mhz = cores.iter().copied().max();
                        let avg_mhz = if cores.is_empty() {
                            None
                        } else {
                            let sum: u64 = cores.iter().map(|&v| v as u64).sum();
                            Some((sum / cores.len() as u64) as u32)
                        };
                        CpuClockReading {
                            avg_mhz,
                            boost_mhz,
                            base_mhz: avg_mhz,
                            core_clocks_mhz: cores,
                            core_usages,
                        }
                    };
                    let total = sys.total_memory() as f64;
                    let used = sys.used_memory() as f64;
                    let ram_total_gb = ((total / (1024.0 * 1024.0 * 1024.0)) * 10.0).round() / 10.0;
                    let ram_used_gb = ((used / (1024.0 * 1024.0 * 1024.0)) * 10.0).round() / 10.0;
                    let ram_percent = if total > 0.0 {
                        ((used / total) * 1000.0).round() as f32 / 10.0
                    } else {
                        0.0
                    };

                    let mut cpu_temp_c: Option<f32> = None;
                    let mut cpu_temp_source: Option<String> = None;
                    let mut gpu_temp_c: Option<f32> = None;
                    let mut sensors: Vec<SensorReading> = Vec::new();
                    let mut fans: Vec<FanReading> = Vec::new();

                    // Priority 1 (Windows): 6-tier native AMD Ryzen 5800X3D / Intel CPU sensor engine
                    // (PawnIO direct SMU/MSR -> HWiNFO64 -> Afterburner -> CoreTemp -> AIDA64 -> LHM/OHM/ACPI WMI)
                    if let Some(ws) = win_sensors.poll() {
                        if let Some(t) = ws.cpu_temp_c {
                            cpu_temp_c = Some(t);
                            cpu_temp_source = ws.source.clone();
                        }
                        if let Some(gt) = ws.gpu_temp_c {
                            gpu_temp_c = Some(gt);
                        }
                        for s in ws.extra_sensors {
                            sensors.push(s);
                        }
                        for f in ws.fans {
                            if !fans.iter().any(|e| e.label.eq_ignore_ascii_case(&f.label)) {
                                fans.push(f);
                            }
                        }
                    }

                    if !fast_hud_only && (!is_in_game_paused || cpu_temp_c.is_none()) {
                        components.refresh(true);
                        let mut best_sysinfo_cpu: Option<(u32, f32)> = None;
                        for c in components.list() {
                            if let Some(temp) = c.temperature() {
                                if !temp.is_finite() || temp <= 0.0 || temp > 130.0 {
                                    continue;
                                }
                                let label = c.label().to_string();
                                let lower = label.to_lowercase();
                                let rounded = (temp * 10.0).round() / 10.0;
                                if !sensors.iter().any(|s| s.label.eq_ignore_ascii_case(&label)) {
                                    sensors.push(SensorReading {
                                        label: label.clone(),
                                        temp_c: rounded,
                                    });
                                }

                                if cpu_temp_c.is_none() {
                                    let sc = crate::sensors::score_cpu_temp_label(&label);
                                    if sc > 0
                                        && best_sysinfo_cpu.map(|(bs, _)| sc > bs).unwrap_or(true)
                                    {
                                        best_sysinfo_cpu = Some((sc, rounded));
                                    } else if sc == 0
                                        && (lower.contains("soc") || lower.contains("pcore"))
                                        && best_sysinfo_cpu.is_none()
                                    {
                                        best_sysinfo_cpu = Some((40, rounded));
                                    }
                                }
                                if gpu_temp_c.is_none() && lower.contains("gpu") {
                                    gpu_temp_c = Some(rounded);
                                }
                            }
                        }
                        if cpu_temp_c.is_none() {
                            if let Some((_, t)) = best_sysinfo_cpu {
                                cpu_temp_c = Some(t);
                                cpu_temp_source = Some("Hardware Sensors".to_string());
                            } else if !cfg!(target_os = "windows") {
                                if let Some(first) = sensors.first() {
                                    cpu_temp_c = Some(first.temp_c);
                                    cpu_temp_source = Some("Hardware Sensors".to_string());
                                }
                            }
                        }
                    }

                    #[cfg(target_os = "windows")]
                    let cpu_sensor_hint = if cpu_temp_c.is_some() {
                        None
                    } else if !pawnio_installed {
                        Some("install_pawnio".to_string())
                    } else if !is_elevated {
                        Some("need_admin".to_string())
                    } else {
                        None
                    };
                    #[cfg(not(target_os = "windows"))]
                    let cpu_sensor_hint: Option<String> = None;

                    if !fast_hud_only && static_gpu.is_none() {
                        static_gpu = Some(detect_static_gpu_info());
                    }
                    let static_info = static_gpu.clone().unwrap_or_default();

                    // Priority 1: Native in-process <0.08ms NVML (ZERO process spawns, ZERO DX12 stutters!)
                    if let Some(nvml) = query_nvml_fast() {
                        last_gpu_sample = Some(nvml);
                        last_gpu_poll = Instant::now();
                    } else if !fast_hud_only {
                        let gpu_poll_interval = Duration::from_millis(3500);
                        if last_gpu_poll.elapsed() >= gpu_poll_interval {
                            if let Some(nv) = query_nvidia_smi() {
                                last_gpu_sample = Some(nv);
                                last_gpu_poll = Instant::now();
                            } else if last_gpu_poll.elapsed() >= Duration::from_secs(7) {
                                if let Some(amd) = query_amd_or_windows_gpu() {
                                    last_gpu_sample = Some(amd);
                                }
                                last_gpu_poll = Instant::now();
                            }
                        }
                    }

                    let mut gpu = DynamicGpuSample {
                        vendor: static_info.vendor,
                        name: static_info.name,
                        vram_total_mb: static_info.vram_total_mb,
                        driver: static_info.driver,
                        temp_c: gpu_temp_c,
                        ..Default::default()
                    };

                    if let Some(ref sample) = last_gpu_sample {
                        gpu.vendor = sample.vendor.clone().or(gpu.vendor);
                        gpu.name = sample.name.clone().or(gpu.name);
                        gpu.temp_c = sample.temp_c.or(gpu.temp_c);
                        gpu.usage_percent = sample.usage_percent.or(gpu.usage_percent);
                        gpu.vram_used_mb = sample.vram_used_mb.or(gpu.vram_used_mb);
                        gpu.vram_total_mb = sample.vram_total_mb.or(gpu.vram_total_mb);
                        gpu.clock_mhz = sample.clock_mhz.or(gpu.clock_mhz);
                        gpu.mem_clock_mhz = sample.mem_clock_mhz.or(gpu.mem_clock_mhz);
                        gpu.power_w = sample.power_w.or(gpu.power_w);
                        gpu.fan_percent = sample.fan_percent.or(gpu.fan_percent);
                        gpu.driver = sample.driver.clone().or(gpu.driver);
                    }

                    // Disk capacity rarely changes; refresh every 15s (skipped while in-game / fast HUD mode)
                    if !fast_hud_only && !is_in_game_paused && last_disk_refresh.elapsed() >= Duration::from_secs(15) {
                        disks.refresh(true);
                        let mut d_free = 0.0;
                        let mut d_total = 0.0;
                        for d in disks.list() {
                            let tot = d.total_space() as f64 / (1024.0 * 1024.0 * 1024.0);
                            if tot < 10.0 {
                                continue;
                            }
                            let mount = d.mount_point().to_string_lossy();
                            if mount == "/" || mount.eq_ignore_ascii_case("C:\\") || d_total == 0.0 {
                                d_total = (tot * 10.0).round() / 10.0;
                                d_free =
                                    ((d.available_space() as f64 / (1024.0 * 1024.0 * 1024.0)) * 10.0)
                                        .round()
                                        / 10.0;
                                if mount == "/" || mount.eq_ignore_ascii_case("C:\\") {
                                    break;
                                }
                            }
                        }
                        cached_disk_free = d_free;
                        cached_disk_total = d_total;
                        last_disk_refresh = Instant::now();
                    }

                    // Native NVAPI GPU Fan Tachometer RPM (<0.05ms, zero external tools!) + GPU Fan % merge
                    let nv_fan_rpm = query_nvidia_fan_rpm();
                    let mut gpu_fan_rpm: Option<u32> = nv_fan_rpm;
                    if let Some(rpm) = nv_fan_rpm {
                        if let Some(existing) = fans
                            .iter_mut()
                            .find(|f| f.label.to_lowercase().contains("gpu"))
                        {
                            if existing.rpm == 0 {
                                existing.rpm = rpm;
                            }
                            existing.percent = existing.percent.or(gpu.fan_percent);
                        } else {
                            fans.insert(
                                0,
                                FanReading {
                                    label: "GPU Fan".to_string(),
                                    rpm,
                                    percent: gpu.fan_percent,
                                },
                            );
                        }
                    } else if let Some(existing) = fans
                        .iter_mut()
                        .find(|f| f.label.to_lowercase().contains("gpu"))
                    {
                        gpu_fan_rpm = Some(existing.rpm);
                        existing.percent = existing.percent.or(gpu.fan_percent);
                    } else if let Some(pct) = gpu.fan_percent {
                        fans.push(FanReading {
                            label: "GPU Fan".to_string(),
                            rpm: 0,
                            percent: Some(pct),
                        });
                    }

                    let cpu_fan_rpm = fans
                        .iter()
                        .find(|f| {
                            let l = f.label.to_lowercase();
                            (l.contains("cpu") || l.contains("aio") || l.contains("pump")) && f.rpm > 0
                        })
                        .or_else(|| {
                            fans.iter()
                                .find(|f| !f.label.to_lowercase().contains("gpu") && f.rpm > 0)
                        })
                        .map(|f| f.rpm);

                    // Lightweight Top CPU & Top GPU/VRAM process summary every ~6s (skipped while in-game!)
                    if !fast_hud_only && !is_in_game_paused && last_proc_poll.elapsed() >= Duration::from_secs(6) {
                        last_proc_poll = Instant::now();
                        sys.refresh_processes_specifics(
                            ProcessesToUpdate::All,
                            true,
                            ProcessRefreshKind::nothing().with_cpu().with_memory(),
                        );
                        let n_cpus = sys.cpus().len().max(1) as f32;
                        let self_pid = std::process::id();
                        let mut best_cpu: Option<ProcessUsageItem> = None;
                        for (pid, p) in sys.processes() {
                            let pid_u = pid.as_u32();
                            let pname = p.name().to_string_lossy().to_string();
                            if pid_u == 0
                                || pname.is_empty()
                                || pname.eq_ignore_ascii_case("System Idle Process")
                            {
                                continue;
                            }
                            let cp = ((p.cpu_usage() / n_cpus) * 10.0).round() / 10.0;
                            let cp = cp.clamp(0.0, 100.0);
                            if best_cpu
                                .as_ref()
                                .map(|cur| cp > cur.cpu_percent)
                                .unwrap_or(true)
                            {
                                best_cpu = Some(ProcessUsageItem {
                                    pid: pid_u,
                                    is_self: pid_u == self_pid,
                                    is_system: is_protected_system_process(pid_u, &pname),
                                    name: pname,
                                    cpu_percent: cp,
                                    memory_mb: p.memory() / (1024 * 1024),
                                    gpu_percent: None,
                                    vram_mb: None,
                                });
                            }
                        }
                        cached_top_cpu = best_cpu.filter(|p| p.cpu_percent >= 2.0);

                        // Also capture top GPU/VRAM consumer on Windows via lightweight WDDM lookup
                        let gpu_map = query_windows_per_process_gpu_vram();
                        let mut best_gpu: Option<ProcessUsageItem> = None;
                        for (pid_u, (gp, vm)) in gpu_map {
                            if let Some(p) = sys.process(Pid::from_u32(pid_u)) {
                                let pname = p.name().to_string_lossy().to_string();
                                let score = gp.unwrap_or(0.0) * 100.0 + (vm.unwrap_or(0) as f32) * 0.1;
                                let prev_score = best_gpu
                                    .as_ref()
                                    .map(|b| {
                                        b.gpu_percent.unwrap_or(0.0) * 100.0
                                            + (b.vram_mb.unwrap_or(0) as f32) * 0.1
                                    })
                                    .unwrap_or(-1.0);
                                if score > prev_score {
                                    best_gpu = Some(ProcessUsageItem {
                                        pid: pid_u,
                                        is_self: pid_u == self_pid,
                                        is_system: is_protected_system_process(pid_u, &pname),
                                        name: pname,
                                        cpu_percent: ((p.cpu_usage() / n_cpus) * 10.0).round() / 10.0,
                                        memory_mb: p.memory() / (1024 * 1024),
                                        gpu_percent: gp,
                                        vram_mb: vm,
                                    });
                                }
                            }
                        }
                        cached_top_gpu = best_gpu;
                    }

                    let snap = HardwareTelemetry {
                        cpu_usage_percent: cpu_usage,
                        cpu_temp_c,
                        cpu_temp_source,
                        cpu_clock_mhz: cpu_clocks.avg_mhz,
                        cpu_boost_clock_mhz: cpu_clocks.boost_mhz,
                        cpu_base_clock_mhz: cpu_clocks.base_mhz,
                        cpu_core_clocks_mhz: cpu_clocks.core_clocks_mhz,
                        cpu_core_usages: cpu_clocks.core_usages,
                        pawnio_installed,
                        cpu_sensor_hint,
                        gpu_vendor: gpu.vendor,
                        gpu_name: gpu.name,
                        gpu_usage_percent: gpu.usage_percent,
                        gpu_temp_c: gpu.temp_c,
                        gpu_vram_used_mb: gpu.vram_used_mb,
                        gpu_vram_total_mb: gpu.vram_total_mb,
                        gpu_clock_mhz: gpu.clock_mhz,
                        gpu_mem_clock_mhz: gpu.mem_clock_mhz,
                        gpu_power_w: gpu.power_w,
                        gpu_fan_percent: gpu.fan_percent,
                        gpu_fan_rpm,
                        gpu_driver: gpu.driver,
                        ram_used_gb,
                        ram_total_gb,
                        ram_percent,
                        disk_free_gb: cached_disk_free,
                        disk_total_gb: cached_disk_total,
                        uptime_seconds: System::uptime(),
                        lifetime_uptime_seconds: {
                            let v = initial_lifetime_uptime_secs
                                .saturating_add(session_start_bg.elapsed().as_secs());
                            uptime_bg.store(v, Ordering::Relaxed);
                            v
                        },
                        lifetime_playtime_minutes: playtime_bg.load(Ordering::Relaxed),
                        sensors: sensors.into_iter().take(8).collect(),
                        fans: fans.into_iter().take(8).collect(),
                        top_cpu_process: cached_top_cpu.clone(),
                        top_gpu_process: cached_top_gpu.clone(),
                    };

                    // Record into 1-hour rolling history buffer (every 1s when Web Companion is live!)
                    let min_history_gap = if web_live {
                        Duration::from_secs(1)
                    } else if is_in_game_paused {
                        Duration::from_secs(15)
                    } else {
                        Duration::from_secs(5)
                    };
                    if last_history_push.elapsed() >= min_history_gap {
                        last_history_push = Instant::now();
                        let point = TelemetryHistoryPoint {
                            timestamp_ms: now_unix_ms(),
                            cpu_temp_c: snap.cpu_temp_c,
                            gpu_temp_c: snap.gpu_temp_c,
                            cpu_usage_percent: snap.cpu_usage_percent,
                            gpu_usage_percent: snap.gpu_usage_percent,
                            ram_percent: snap.ram_percent,
                            cpu_clock_mhz: snap.cpu_boost_clock_mhz.or(snap.cpu_clock_mhz),
                            gpu_clock_mhz: snap.gpu_clock_mhz,
                            gpu_mem_clock_mhz: snap.gpu_mem_clock_mhz,
                            gpu_vram_used_mb: snap.gpu_vram_used_mb,
                            gpu_power_w: snap.gpu_power_w,
                            gpu_fan_rpm: snap.gpu_fan_rpm,
                            cpu_fan_rpm,
                            gpu_fan_percent: snap.gpu_fan_percent,
                        };
                        if let Ok(mut hlock) = history_bg.lock() {
                            push_telemetry_history_point(&mut hlock, point);
                            if last_history_flush.elapsed() >= Duration::from_secs(15) {
                                last_history_flush = Instant::now();
                                save_recent_telemetry_history(
                                    &dir_for_recent_hist,
                                    &hlock,
                                    now_unix_ms(),
                                );
                            }
                        }
                    }

                    if let Ok(mut lock) = cached_bg.lock() {
                        *lock = snap;
                    }

                    let sleep_ms = if hud_live {
                        hud_refresh_bg.load(Ordering::Relaxed).clamp(250, 2000) as u64
                    } else if web_live {
                        900
                    } else if is_in_game_paused {
                        2000
                    } else {
                        2500
                    };
                    thread::sleep(Duration::from_millis(sleep_ms));
                }
            })
            .ok();

        Self {
            cached,
            history,
            paused,
            diagnostic_hud_active,
            diagnostic_refresh_ms,
            web_companion_until_secs,
            reprobe,
            lifetime_uptime_seconds,
            lifetime_playtime_minutes,
            session_start,
            base_lifetime_uptime: initial_lifetime_uptime_secs,
        }
    }

    /// Extends a 12-second fast-poll lease while the LAN Web Companion is actively viewing
    /// real-time telemetry charts (even during gameplay with on-screen HUD disabled).
    pub fn touch_web_companion_lease(&self) {
        let until = (now_unix_ms() / 1000).saturating_add(12);
        self.web_companion_until_secs.store(until, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn set_diagnostic_hud(&self, active: bool, refresh_ms: u32) {
        self.diagnostic_refresh_ms
            .store(refresh_ms.clamp(250, 2000), Ordering::Relaxed);
        self.diagnostic_hud_active.store(active, Ordering::Relaxed);
    }

    pub fn force_sensor_reprobe(&self) {
        self.reprobe.store(true, Ordering::SeqCst);
    }

    pub fn record_playtime_added(&self, base_dir: &PathBuf, added_minutes: u64, games_total_minutes: u64) {
        let prev = self.lifetime_playtime_minutes.load(Ordering::Relaxed);
        let next = prev.saturating_add(added_minutes).max(games_total_minutes);
        self.lifetime_playtime_minutes.store(next, Ordering::Relaxed);
        let total_up = self
            .base_lifetime_uptime
            .saturating_add(self.session_start.elapsed().as_secs());
        self.lifetime_uptime_seconds.store(total_up, Ordering::Relaxed);
        let st = crate::storage::Storage::new(base_dir.clone());
        let _ = st.save_lifetime_stats(&crate::models::LifetimeStats {
            total_uptime_seconds: total_up,
            total_playtime_minutes: next,
        });
    }

    pub fn persist_lifetime_stats_now(&self, base_dir: &PathBuf) {
        let total_up = self
            .base_lifetime_uptime
            .saturating_add(self.session_start.elapsed().as_secs());
        self.lifetime_uptime_seconds.store(total_up, Ordering::Relaxed);
        let st = crate::storage::Storage::new(base_dir.clone());
        let _ = st.save_lifetime_stats(&crate::models::LifetimeStats {
            total_uptime_seconds: total_up,
            total_playtime_minutes: self.lifetime_playtime_minutes.load(Ordering::Relaxed),
        });
    }

    pub fn snapshot(&self) -> HardwareTelemetry {
        let mut snap = self.cached.lock().map(|g| g.clone()).unwrap_or_default();
        snap.lifetime_uptime_seconds = self
            .base_lifetime_uptime
            .saturating_add(self.session_start.elapsed().as_secs());
        snap.lifetime_playtime_minutes = self.lifetime_playtime_minutes.load(Ordering::Relaxed);
        snap
    }

    pub fn persist_recent_history_now(&self, base_dir: &std::path::Path) {
        if let Ok(h) = self.history.lock() {
            save_recent_telemetry_history(base_dir, &h, now_unix_ms());
        }
    }

    pub fn history_snapshot(&self) -> Vec<TelemetryHistoryPoint> {
        self.history
            .lock()
            .map(|h| h.iter().cloned().collect())
            .unwrap_or_default()
    }
}

fn classify_gpu_vendor(name: &str) -> String {
    let l = name.to_lowercase();
    if l.contains("nvidia") || l.contains("geforce") || l.contains("rtx") || l.contains("gtx") {
        "NVIDIA".to_string()
    } else if l.contains("amd") || l.contains("radeon") || l.contains("rx ") {
        "AMD Radeon".to_string()
    } else if l.contains("intel") || l.contains("arc") {
        "Intel".to_string()
    } else if l.contains("apple") || l.contains("metal") {
        "Apple Metal".to_string()
    } else {
        "GPU".to_string()
    }
}

fn detect_static_gpu_info() -> StaticGpuInfo {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let ps = r#"
$gpus = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { $_.Name -notmatch 'Basic Display|Virtual|Parsec|Remote' }
$best = $gpus | Sort-Object { if ($_.Name -match 'NVIDIA|GeForce|Radeon|RX ') { 2 } elseif ($_.Name -match 'Intel.*Arc') { 1 } else { 0 } } -Descending | Select-Object -First 1
if ($best) {
  $vramMb = [math]::Round([double]$best.AdapterRAM / 1MB)
  try {
    $reg = Get-ItemProperty 'HKLM:\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -ErrorAction SilentlyContinue | Where-Object { $_.'DriverDesc' -eq $best.Name -and $_.'HardwareInformation.qwMemorySize' } | Select-Object -First 1
    if ($reg -and $reg.'HardwareInformation.qwMemorySize') {
      $qw = [math]::Round([double]$reg.'HardwareInformation.qwMemorySize' / 1MB)
      if ($qw -gt $vramMb) { $vramMb = $qw }
    }
  } catch {}
  [PSCustomObject]@{ name = $best.Name; driver = $best.DriverVersion; vramMb = $vramMb } | ConvertTo-Json -Compress
}
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);
        if let Some(txt) = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(6)) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt.trim()) {
                let name = v.get("name").and_then(|x| x.as_str()).map(|s| s.trim().to_string());
                let vendor = name.as_deref().map(classify_gpu_vendor);
                let driver = v.get("driver").and_then(|x| x.as_str()).map(|s| s.trim().to_string());
                let vram_total_mb = v.get("vramMb").and_then(|x| x.as_u64()).filter(|&n| n > 0);
                return StaticGpuInfo {
                    vendor,
                    name,
                    vram_total_mb,
                    driver,
                };
            }
        }
        StaticGpuInfo::default()
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("system_profiler")
            .args(["SPDisplaysDataType", "-json"])
            .output()
        {
            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                if let Some(gpu) = v
                    .get("SPDisplaysDataType")
                    .and_then(|x| x.as_array())
                    .and_then(|a| a.first())
                {
                    let model = gpu
                        .get("sppci_model")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Apple GPU")
                        .to_string();
                    let cores = gpu
                        .get("sppci_cores")
                        .and_then(|x| x.as_str())
                        .map(|c| format!(" ({}-Core)", c))
                        .unwrap_or_default();
                    let metal = gpu
                        .get("spdisplays_mtlgpufamilysupport")
                        .and_then(|x| x.as_str())
                        .map(|m| m.replace("spdisplays_", "").replace('_', " ").to_uppercase());
                    let full_name = format!("{}{}", model, cores);
                    let vendor = classify_gpu_vendor(&model);
                    return StaticGpuInfo {
                        vendor: Some(vendor),
                        name: Some(full_name),
                        vram_total_mb: None,
                        driver: metal.or_else(|| Some("Metal".to_string())),
                    };
                }
            }
        }
        StaticGpuInfo::default()
    }

    #[cfg(target_os = "linux")]
    {
        StaticGpuInfo::default()
    }
}

fn query_nvidia_smi() -> Option<DynamicGpuSample> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total,clocks.current.graphics,power.draw,fan.speed,driver_version",
        "--format=csv,noheader,nounits",
    ]);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let text = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(4))?;
    let line = text.lines().next()?.trim();
    let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
    if parts.len() < 5 {
        return None;
    }
    let parse_f32 = |i: usize| parts.get(i).and_then(|s| s.parse::<f32>().ok());
    let parse_u64 = |i: usize| parts.get(i).and_then(|s| s.parse::<u64>().ok());
    let parse_u32 = |i: usize| parts.get(i).and_then(|s| s.parse::<u32>().ok());

    Some(DynamicGpuSample {
        vendor: Some("NVIDIA".to_string()),
        name: Some(parts[0].to_string()),
        temp_c: parse_f32(1),
        usage_percent: parse_f32(2),
        vram_used_mb: parse_u64(3),
        vram_total_mb: parse_u64(4),
        clock_mhz: parse_u32(5),
        mem_clock_mhz: None,
        power_w: parse_f32(6).map(|w| (w * 10.0).round() / 10.0),
        fan_percent: parse_u32(7),
        driver: parts.get(8).filter(|s| !s.is_empty()).map(|s| s.to_string()),
    })
}

fn query_amd_or_windows_gpu() -> Option<DynamicGpuSample> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        // Native Windows WDDM GPU Engine Utilization + Dedicated VRAM + optional LibreHardwareMonitor/OHM temp
        // Works out-of-the-box for AMD Radeon RX, Intel Arc, and any WDDM GPU!
        let ps = r#"
$util = $null; $vramUsed = $null; $temp = $null; $clock = $null; $power = $null; $fan = $null
try {
  $u = (Get-Counter '\GPU Engine(*engtype_3D)\Utilization Percentage' -ErrorAction SilentlyContinue).CounterSamples | Measure-Object -Property CookedValue -Sum
  if ($u -and $u.Sum -ne $null) { $util = [math]::Min(100, [math]::Round($u.Sum, 1)) }
} catch {}
try {
  $m = (Get-Counter '\GPU Adapter Memory(*)\Dedicated Usage' -ErrorAction SilentlyContinue).CounterSamples | Measure-Object -Property CookedValue -Maximum
  if ($m -and $m.Maximum -gt 0) { $vramUsed = [math]::Round($m.Maximum / 1MB) }
} catch {}
foreach ($ns in @('root\LibreHardwareMonitor', 'root\OpenHardwareMonitor')) {
  if ($temp -ne $null) { break }
  try {
    $sens = Get-CimInstance -Namespace $ns -ClassName Sensor -ErrorAction SilentlyContinue | Where-Object { $_.Identifier -match 'gpu' }
    foreach ($s in $sens) {
      if ($s.SensorType -eq 'Temperature' -and $s.Name -match 'Core|Edge|Hot Spot' -and $temp -eq $null) { $temp = [math]::Round($s.Value, 1) }
      if ($s.SensorType -eq 'Clock' -and $s.Name -match 'Core' -and $clock -eq $null) { $clock = [int][math]::Round($s.Value) }
      if ($s.SensorType -eq 'Power' -and $power -eq $null) { $power = [math]::Round($s.Value, 1) }
      if ($s.SensorType -eq 'Control' -and $s.Name -match 'Fan' -and $fan -eq $null) { $fan = [int][math]::Round($s.Value) }
    }
  } catch {}
}
[PSCustomObject]@{ util = $util; vramUsed = $vramUsed; temp = $temp; clock = $clock; power = $power; fan = $fan } | ConvertTo-Json -Compress
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);
        let txt = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(6))?;
        let v = serde_json::from_str::<serde_json::Value>(txt.trim()).ok()?;
        Some(DynamicGpuSample {
            usage_percent: v.get("util").and_then(|x| x.as_f64()).map(|n| n as f32),
            vram_used_mb: v.get("vramUsed").and_then(|x| x.as_u64()),
            temp_c: v.get("temp").and_then(|x| x.as_f64()).map(|n| n as f32),
            clock_mhz: v.get("clock").and_then(|x| x.as_u64()).map(|n| n as u32),
            power_w: v.get("power").and_then(|x| x.as_f64()).map(|n| n as f32),
            fan_percent: v.get("fan").and_then(|x| x.as_u64()).map(|n| n as u32),
            ..Default::default()
        })
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

pub fn get_system_info() -> SystemInfo {
    let mut sys = System::new_all();
    sys.refresh_memory();
    sys.refresh_cpu_list(CpuRefreshKind::everything());

    let cpu_brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_else(|| "Unknown CPU".to_string());

    let total_memory_gb = sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
    let used_memory_gb = sys.used_memory() as f64 / (1024.0 * 1024.0 * 1024.0);

    let disks = Disks::new_with_refreshed_list();
    let mut drives: Vec<DriveInfo> = Vec::new();
    for d in disks.list() {
        let total = d.total_space() as f64 / (1024.0 * 1024.0 * 1024.0);
        if total < 1.0 {
            continue;
        }
        let avail = d.available_space() as f64 / (1024.0 * 1024.0 * 1024.0);
        let mount = d.mount_point().to_string_lossy().to_string();
        if mount.starts_with("/System/Volumes") && mount != "/" {
            continue;
        }
        let name = d.name().to_string_lossy().to_string();
        drives.push(DriveInfo {
            name: if name.is_empty() { mount.clone() } else { name },
            mount_point: mount,
            available_gb: (avail * 10.0).round() / 10.0,
            total_gb: (total * 10.0).round() / 10.0,
        });
    }

    let (display_width, display_height) = detect_primary_display_resolution();

    SystemInfo {
        os_name: System::name().unwrap_or_else(|| std::env::consts::OS.to_string()),
        os_version: System::os_version().unwrap_or_default(),
        hostname: System::host_name().unwrap_or_else(|| "PrimeStation".to_string()),
        cpu_brand,
        total_memory_gb: (total_memory_gb * 10.0).round() / 10.0,
        used_memory_gb: (used_memory_gb * 10.0).round() / 10.0,
        drives,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        build_number: env!("PRIMESTATION_BUILD_NUMBER").parse().unwrap_or(0),
        build_sha: env!("PRIMESTATION_BUILD_SHA").to_string(),
        platform: std::env::consts::OS.to_string(),
        is_elevated: is_process_elevated(),
        display_width,
        display_height,
    }
}

/// Detects the primary display's TRUE native physical pixel resolution (e.g. `3840x2160` on a 4K TV,
/// ignoring Windows 150%/200% DPI scaling!).
pub fn detect_primary_display_resolution() -> (u32, u32) {
    #[cfg(target_os = "windows")]
    {
        const ENUM_CURRENT_SETTINGS: u32 = u32::MAX;
        #[repr(C)]
        struct DEVMODEW {
            dm_device_name: [u16; 32],
            dm_spec_version: u16,
            dm_driver_version: u16,
            dm_size: u16,
            dm_driver_extra: u16,
            dm_fields: u32,
            _union1: [u8; 16],
            dm_color: i16,
            dm_duplex: i16,
            dm_y_resolution: i16,
            dm_tt_option: i16,
            dm_collate: i16,
            dm_form_name: [u16; 32],
            dm_log_pixels: u16,
            dm_bits_per_pel: u32,
            dm_pels_width: u32,
            dm_pels_height: u32,
            dm_display_flags: u32,
            dm_display_frequency: u32,
            dm_icm_method: u32,
            dm_icm_intent: u32,
            dm_media_type: u32,
            dm_dither_type: u32,
            dm_reserved1: u32,
            dm_reserved2: u32,
            dm_panning_width: u32,
            dm_panning_height: u32,
        }
        const _: () = assert!(std::mem::size_of::<DEVMODEW>() == 220);

        #[link(name = "user32")]
        extern "system" {
            fn EnumDisplaySettingsW(
                lpszDeviceName: *const u16,
                iModeNum: u32,
                lpDevMode: *mut DEVMODEW,
            ) -> i32;
            fn GetSystemMetrics(nIndex: i32) -> i32;
        }

        unsafe {
            let mut dm: DEVMODEW = std::mem::zeroed();
            dm.dm_size = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut dm) != 0
                && dm.dm_pels_width >= 640
                && dm.dm_pels_height >= 480
            {
                return (dm.dm_pels_width, dm.dm_pels_height);
            }
            let w = GetSystemMetrics(0).max(1920) as u32;
            let h = GetSystemMetrics(1).max(1080) as u32;
            return (w, h);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        (2560, 1440)
    }
}

/// Checks whether PrimeStation is currently running with Windows Administrator (High Integrity) privileges.
/// Admin privileges allow DualSense Controller-Mouse Mode to interact seamlessly with elevated UAC `setup.exe` installers!
pub fn is_process_elevated() -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        type HANDLE = *mut c_void;
        type BOOL = i32;
        const TOKEN_QUERY: u32 = 0x0008;
        const TOKEN_ELEVATION_CLASS: u32 = 20;

        #[repr(C)]
        struct TokenElevation {
            token_is_elevated: u32,
        }

        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> HANDLE;
            fn CloseHandle(hObject: HANDLE) -> BOOL;
        }
        #[link(name = "advapi32")]
        extern "system" {
            fn OpenProcessToken(
                process_handle: HANDLE,
                desired_access: u32,
                token_handle: *mut HANDLE,
            ) -> BOOL;
            fn GetTokenInformation(
                token_handle: HANDLE,
                token_information_class: u32,
                token_information: *mut c_void,
                token_information_length: u32,
                return_length: *mut u32,
            ) -> BOOL;
        }

        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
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
            ok != 0 && elev.token_is_elevated != 0
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Relaunches PrimeStation via the standard Windows UAC elevation prompt (`Start-Process -Verb RunAs`).
pub fn restart_as_administrator() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_str = exe.to_string_lossy().to_string();
        let ps = r#"Start-Process -FilePath $env:PRIME_SELF_EXE -Verb RunAs"#;
        let status = Command::new("powershell")
            .env("PRIME_SELF_EXE", &exe_str)
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("UAC elevation was cancelled or failed.".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Administrator elevation is only applicable on Windows.".into())
    }
}

pub fn set_windows_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use winreg::enums::*;
        use winreg::RegKey;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let run_key = hkcu
            .create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
            .ok()
            .map(|(k, _)| k);

        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let exe_quoted = format!("\"{}\"", exe.to_string_lossy());

            // Because PrimeStation's manifest specifies `requireAdministrator`, Windows silently skips
            // HKCU\...\Run entries at logon. Use standard Windows Task Scheduler (`/SC ONLOGON /RL HIGHEST`)
            // so PrimeStation starts automatically as Administrator at logon!
            let task_ok = Command::new("schtasks")
                .args([
                    "/Create",
                    "/TN",
                    "PrimeStation",
                    "/TR",
                    &exe_quoted,
                    "/SC",
                    "ONLOGON",
                    "/RL",
                    "HIGHEST",
                    "/F",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);

            if task_ok {
                if let Some(key) = run_key {
                    let _ = key.delete_value("PrimeStation");
                }
            } else if let Some(key) = run_key {
                key.set_value("PrimeStation", &exe_quoted)
                    .map_err(|e| e.to_string())?;
            }
        } else {
            let _ = Command::new("schtasks")
                .args(["/Delete", "/TN", "PrimeStation", "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            if let Some(key) = run_key {
                let _ = key.delete_value("PrimeStation");
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
    }
    Ok(())
}

pub fn system_power_action(action: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let shutdown_exe = std::env::var("SystemRoot")
            .map(|r| format!("{}\\System32\\shutdown.exe", r))
            .unwrap_or_else(|_| "shutdown.exe".to_string());
        match action {
            "shutdown" => {
                // /f forces shutdown cleanly so fullscreen Always-on-Top WebView2 can NEVER block Windows shutdown!
                Command::new(&shutdown_exe)
                    .args(["/s", "/f", "/t", "0"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "restart" => {
                Command::new(&shutdown_exe)
                    .args(["/r", "/f", "/t", "0"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "sleep" | "standby" => {
                let rundll = std::env::var("SystemRoot")
                    .map(|r| format!("{}\\System32\\rundll32.exe", r))
                    .unwrap_or_else(|_| "rundll32.exe".to_string());
                Command::new(&rundll)
                    .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "hibernate" => {
                Command::new(&shutdown_exe)
                    .args(["/h"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            _ => return Err(format!("Unknown power action: {}", action)),
        }
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err(format!(
            "System power action '{}' is available on Windows consoles.",
            action
        ))
    }
}

pub fn list_directory(
    path_str: Option<String>,
    extension_filter: Option<String>,
) -> Result<(String, Vec<FsEntry>), String> {
    let target: PathBuf = match path_str {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => {
            #[cfg(target_os = "windows")]
            {
                let mut roots = Vec::new();
                for letter in b'A'..=b'Z' {
                    let drv = format!("{}:\\", letter as char);
                    if Path::new(&drv).exists() {
                        roots.push(FsEntry {
                            name: format!("Local Disk ({}:)", letter as char),
                            path: drv,
                            is_dir: true,
                            size: 0,
                        });
                    }
                }
                return Ok((String::new(), roots));
            }
            #[cfg(not(target_os = "windows"))]
            {
                dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
            }
        }
    };

    let entries = fs::read_dir(&target).map_err(|e| e.to_string())?;
    // Supports comma-separated filters like "jpg,jpeg,png,webp"
    let allowed_exts: Option<Vec<String>> = extension_filter.map(|raw| {
        raw.split(',')
            .map(|e| e.trim().trim_start_matches('.').to_lowercase())
            .filter(|e| !e.is_empty())
            .collect()
    });

    let mut list: Vec<FsEntry> = Vec::new();

    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let is_dir = p.is_dir();
        if !is_dir {
            if let Some(ref exts) = allowed_exts {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if !exts.contains(&ext) {
                    continue;
                }
            }
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        list.push(FsEntry {
            name,
            path: p.to_string_lossy().to_string(),
            is_dir,
            size,
        });
    }

    list.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok((target.to_string_lossy().to_string(), list))
}

pub fn reveal_in_file_manager(path_str: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(path_str)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path_str)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(path_str)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Drops PrimeStation's OS process priority and trims working-set RAM while a game runs on Windows,
/// ensuring zero CPU/scheduler contention or frame-pacing micro-stutters.
pub fn set_process_low_priority(low: bool) {
    #[cfg(target_os = "windows")]
    {
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        const NORMAL_PRIORITY_CLASS: u32 = 0x0000_0020;

        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn SetPriorityClass(h_process: isize, dw_priority_class: u32) -> i32;
            fn SetProcessWorkingSetSize(
                h_process: isize,
                dw_minimum_working_set_size: usize,
                dw_maximum_working_set_size: usize,
            ) -> i32;
        }

        unsafe {
            let proc = GetCurrentProcess();
            let class = if low {
                BELOW_NORMAL_PRIORITY_CLASS
            } else {
                NORMAL_PRIORITY_CLASS
            };
            let _ = SetPriorityClass(proc, class);
            if low {
                // Passing -1, -1 (usize::MAX) asks Windows kernel to gently trim unused pages from RAM
                let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = low;
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DualSenseAccessoriesStatus {
    pub installed: bool,
    pub exe_path: Option<String>,
}

#[allow(dead_code)]
pub const PS_ACCESSORIES_INSTALLER_URL: &str =
    "https://fwupdater.dl.playstation.net/fwupdater/PlayStationAccessoriesInstaller.exe";

/// Detects whether Sony's official **PlayStation Accessories** Windows app (for DualSense firmware updates)
/// is already installed on this PC.
/// Handles Sony's real trademarked naming (`PlayStation®Accessories`, `Accessories.exe`, Start Menu `.lnk`,
/// 64-bit & 32-bit Uninstall Registry, and MSIX/AppX packages)!
pub fn get_dualsense_accessories_status() -> DualSenseAccessoriesStatus {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use winreg::enums::*;
        use winreg::RegKey;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let is_ps_accessories_name = |s: &str| -> bool {
            let l = s
                .to_lowercase()
                .replace('®', " ")
                .replace('™', " ")
                .replace("(r)", " ");
            (l.contains("playstation") && l.contains("accessories"))
                || l.contains("dualsense")
                || l.contains("fwupdater")
        };

        let find_exe_in_dir = |dir: &Path| -> Option<PathBuf> {
            if !dir.is_dir() {
                return None;
            }
            for preferred in [
                "PlayStationAccessories.exe",
                "PlayStation Accessories.exe",
                "Accessories.exe",
                "FWUpdater.exe",
            ] {
                let p = dir.join(preferred);
                if p.exists() {
                    return Some(p);
                }
            }
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file() {
                        let n = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_lowercase();
                        if n.ends_with(".exe")
                            && !n.contains("unins")
                            && !n.contains("crash")
                            && !n.contains("setup")
                            && !n.contains("update")
                        {
                            return Some(p);
                        }
                    }
                }
            }
            None
        };

        // 1. Direct scan of Program Files / Program Files (x86) / LocalAppData (including trademarked folder names!)
        for env_key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(env_key) {
                let root = PathBuf::from(&base);
                let search_parents = [
                    root.clone(),
                    root.join("Sony"),
                    root.join("Sony Interactive Entertainment"),
                    root.join("Programs"),
                ];
                for parent in search_parents {
                    if let Ok(entries) = fs::read_dir(&parent) {
                        for entry in entries.flatten() {
                            let p = entry.path();
                            if !p.is_dir() {
                                continue;
                            }
                            let dir_name = p
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("");
                            if is_ps_accessories_name(dir_name) {
                                if let Some(exe) = find_exe_in_dir(&p) {
                                    crate::logger::info(
                                        "dualsense",
                                        &format!("Detected PlayStation Accessories at {}", exe.display()),
                                    );
                                    return DualSenseAccessoriesStatus {
                                        installed: true,
                                        exe_path: Some(exe.to_string_lossy().to_string()),
                                    };
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2. Scan Windows Uninstall Registry (both 64-bit & 32-bit views + HKCU)
        let mut reg_installed_no_exe = false;
        for (hive, sub, flags) in [
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | KEY_WOW64_64KEY,
            ),
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | KEY_WOW64_32KEY,
            ),
            (
                HKEY_CURRENT_USER,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ,
            ),
        ] {
            let root = RegKey::predef(hive);
            if let Ok(uninstall) = root.open_subkey_with_flags(sub, flags) {
                for key_name in uninstall.enum_keys().flatten() {
                    if let Ok(entry) = uninstall.open_subkey_with_flags(&key_name, flags) {
                        let name: String = entry.get_value("DisplayName").unwrap_or_default();
                        if !is_ps_accessories_name(&name) {
                            continue;
                        }
                        reg_installed_no_exe = true;
                        let loc: String = entry.get_value("InstallLocation").unwrap_or_default();
                        if !loc.trim().is_empty() {
                            if let Some(exe) = find_exe_in_dir(Path::new(loc.trim().trim_matches('"'))) {
                                crate::logger::info(
                                    "dualsense",
                                    &format!("Detected PlayStation Accessories via Uninstall registry: {}", exe.display()),
                                );
                                return DualSenseAccessoriesStatus {
                                    installed: true,
                                    exe_path: Some(exe.to_string_lossy().to_string()),
                                };
                            }
                        }
                        let icon: String = entry.get_value("DisplayIcon").unwrap_or_default();
                        let clean_icon = icon.split(',').next().unwrap_or("").trim().trim_matches('"');
                        if clean_icon.to_lowercase().ends_with(".exe") && Path::new(clean_icon).exists() {
                            return DualSenseAccessoriesStatus {
                                installed: true,
                                exe_path: Some(clean_icon.to_string()),
                            };
                        }
                    }
                }
            }
        }

        // 3. Scan Windows Start Menu Shortcuts (.lnk) + resolve target + AppX fallback
        let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$roots = @(
  (Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'),
  (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs')
)
$wsh = New-Object -ComObject WScript.Shell
foreach ($r in $roots) {
  if (-not (Test-Path $r)) { continue }
  $lnks = Get-ChildItem -Path $r -Recurse -Filter '*.lnk' -ErrorAction SilentlyContinue
  foreach ($l in $lnks) {
    $norm = ($l.BaseName -replace '[^\w\s]', ' ')
    if (($norm -match 'PlayStation' -and $norm -match 'Accessories') -or $norm -match 'DualSense') {
      try {
        $t = $wsh.CreateShortcut($l.FullName).TargetPath
        if ($t -and (Test-Path $t)) { Write-Output $t; exit 0 }
      } catch {}
      Write-Output $l.FullName; exit 0
    }
  }
}
$appx = Get-AppxPackage -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'PlayStation.*Accessories|DualSense' } | Select-Object -First 1
if ($appx) {
  Write-Output ("APPX:" + $appx.PackageFamilyName)
}
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);
        if let Some(out) = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(5)) {
            if let Some(found) = out.lines().map(|l| l.trim()).find(|l| !l.is_empty()) {
                crate::logger::info(
                    "dualsense",
                    &format!("Detected PlayStation Accessories via Start Menu / AppX: {}", found),
                );
                return DualSenseAccessoriesStatus {
                    installed: true,
                    exe_path: Some(found.to_string()),
                };
            }
        }

        DualSenseAccessoriesStatus {
            installed: reg_installed_no_exe,
            exe_path: None,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        DualSenseAccessoriesStatus {
            installed: false,
            exe_path: None,
        }
    }
}

/// Launches **PlayStation Accessories** if installed, or downloads & runs Sony's official Windows
/// installer (`PlayStationAccessoriesInstaller.exe`) with live download progress events!
pub async fn install_or_launch_dualsense_accessories(
    app: &tauri::AppHandle,
    force_reinstall: bool,
) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        use futures_util::StreamExt;
        use std::io::Write;
        use tauri::{Emitter, Manager};

        if !force_reinstall {
            let status = get_dualsense_accessories_status();
            if let Some(exe) = status.exe_path {
                crate::logger::info("dualsense", &format!("Launching installed PlayStation Accessories: {}", exe));
                crate::launcher::set_primestation_topmost(app, false, false);
                crate::set_main_cursor_visible(app, true);
                if let Some(st) = app.try_state::<crate::AppState>() {
                    st.dualsense
                        .send(crate::dualsense::DualSenseCommand::SetDesktopMouseMode(true));
                }

                let direct_child = if exe.starts_with("APPX:") {
                    let family = exe.trim_start_matches("APPX:");
                    let _ = Command::new("explorer")
                        .arg(format!("shell:AppsFolder\\{}!App", family))
                        .spawn();
                    None
                } else if exe.to_lowercase().ends_with(".lnk") {
                    let _ = Command::new("cmd")
                        .args(["/C", "start", "", &exe])
                        .spawn()
                        .map_err(|e| format!("Failed to launch PlayStation Accessories shortcut: {}", e))?;
                    None
                } else {
                    Some(
                        Command::new(&exe)
                            .spawn()
                            .map_err(|e| format!("Failed to launch PlayStation Accessories: {}", e))?,
                    )
                };

                // Watch PlayStation Accessories until it closes, then automatically exit Mouse Mode
                // and restore PrimeStation back to fullscreen Controller Mode!
                let app_watch = app.clone();
                let exe_stem = Path::new(&exe)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("accessories")
                    .to_lowercase();
                thread::spawn(move || {
                    if let Some(mut c) = direct_child {
                        let _ = c.wait();
                    }
                    let mut sys = System::new();
                    let started = Instant::now();
                    let mut saw_proc = false;
                    let mut gone_ticks = 0u32;
                    loop {
                        thread::sleep(Duration::from_millis(900));
                        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
                        let running = sys.processes().values().any(|p| {
                            let n = p.name().to_string_lossy().to_lowercase();
                            n.contains("accessories")
                                || n.contains("fwupdater")
                                || (!exe_stem.is_empty() && n.contains(&exe_stem))
                        });
                        if running {
                            saw_proc = true;
                            gone_ticks = 0;
                        } else {
                            gone_ticks += 1;
                            if (saw_proc && gone_ticks >= 2)
                                || (!saw_proc && started.elapsed() >= Duration::from_secs(6))
                            {
                                break;
                            }
                        }
                    }
                    crate::logger::info(
                        "dualsense",
                        "PlayStation Accessories closed — returning to Controller Mode",
                    );
                    if let Some(st) = app_watch.try_state::<crate::AppState>() {
                        st.dualsense
                            .send(crate::dualsense::DualSenseCommand::SetDesktopMouseMode(false));
                    }
                    crate::restore_main_window_from_taskbar(&app_watch);
                });
                return Ok("launched".to_string());
            }
        }

        crate::logger::info(
            "dualsense",
            &format!("Downloading PlayStation Accessories from {}", PS_ACCESSORIES_INSTALLER_URL),
        );
        let _ = app.emit("accessories-download-progress", 1u8);

        let client = crate::cache::shared_http_client();
        let resp = client
            .get(PS_ACCESSORIES_INSTALLER_URL)
            .timeout(Duration::from_secs(180))
            .send()
            .await
            .map_err(|e| format!("Download failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Server returned HTTP {}", resp.status()));
        }

        let total = resp.content_length().unwrap_or(0);
        let tmp_path = std::env::temp_dir().join("PlayStationAccessoriesInstaller.exe");
        let mut file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
        let mut downloaded: u64 = 0;
        let mut last_pct: u8 = 1;
        let mut stream = resp.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            downloaded += bytes.len() as u64;
            if total > 0 {
                let pct = ((downloaded as f64 / total as f64) * 98.0).clamp(1.0, 98.0) as u8;
                if pct != last_pct {
                    last_pct = pct;
                    let _ = app.emit("accessories-download-progress", pct);
                }
            }
        }
        file.flush().map_err(|e| e.to_string())?;
        drop(file);
        let _ = app.emit("accessories-download-progress", 100u8);

        // Drop Always-on-Top synchronously & enable Controller-Mouse Mode so user can click through the Sony installer with controller!
        crate::launcher::set_primestation_topmost(app, false, false);
        crate::set_main_cursor_visible(app, true);
        if let Some(st) = app.try_state::<crate::AppState>() {
            st.dualsense
                .send(crate::dualsense::DualSenseCommand::SetDesktopMouseMode(true));
        }

        let installer_str = tmp_path.to_string_lossy().to_string();
        let app_clone = app.clone();
        thread::spawn(move || {
            let _ = Command::new(&installer_str).status();
            let _ = fs::remove_file(&installer_str);
            // If Sony's installer auto-launched PlayStation Accessories at the end, wait until it closes too!
            let mut sys = System::new();
            let mut gone = 0u32;
            loop {
                thread::sleep(Duration::from_millis(900));
                sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
                let still_open = sys.processes().values().any(|p| {
                    let n = p.name().to_string_lossy().to_lowercase();
                    n.contains("playstationaccessories") || n.contains("accessories.exe") || n.contains("fwupdater")
                });
                if still_open {
                    gone = 0;
                } else {
                    gone += 1;
                    if gone >= 2 {
                        break;
                    }
                }
            }
            if let Some(st) = app_clone.try_state::<crate::AppState>() {
                st.dualsense
                    .send(crate::dualsense::DualSenseCommand::SetDesktopMouseMode(false));
            }
            let _ = app_clone.emit("accessories-install-finished", true);
            crate::restore_main_window_from_taskbar(&app_clone);
        });

        Ok("installing".to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, force_reinstall);
        Err("PlayStation Accessories is only available on Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prunes_telemetry_history_beyond_one_hour_and_cap() {
        let mut buf: VecDeque<TelemetryHistoryPoint> = VecDeque::new();
        let base: u64 = 1_700_000_000_000;
        // Push 1 sample every 6 seconds for 70 minutes (700 samples) -> oldest 10 minutes must prune!
        for i in 0..700u64 {
            push_telemetry_history_point(
                &mut buf,
                TelemetryHistoryPoint {
                    timestamp_ms: base + i * 6_000,
                    cpu_temp_c: Some(55.0 + (i % 15) as f32),
                    gpu_temp_c: Some(62.0 + (i % 10) as f32),
                    cpu_usage_percent: 30.0,
                    gpu_usage_percent: Some(75.0),
                    ram_percent: 58.0,
                    cpu_clock_mhz: Some(4450),
                    gpu_clock_mhz: Some(2520),
                    gpu_mem_clock_mhz: Some(9501),
                    gpu_vram_used_mb: Some(6144),
                    gpu_power_w: Some(220.0),
                    gpu_fan_rpm: Some(1580),
                    cpu_fan_rpm: Some(1240),
                    gpu_fan_percent: Some(52),
                },
            );
        }
        let newest = buf.back().unwrap().timestamp_ms;
        let oldest = buf.front().unwrap().timestamp_ms;
        assert!(newest - oldest <= TELEMETRY_HISTORY_WINDOW_MS);
        assert!(buf.len() <= TELEMETRY_HISTORY_MAX_POINTS);
        assert!(buf.len() >= 595 && buf.len() <= 605);
    }

    #[test]
    fn persists_and_prunes_recent_5m_telemetry_history() {
        let dir = std::env::temp_dir().join(format!(
            "primestation_tel_5m_{}",
            now_unix_ms()
        ));
        let now = 2_000_000_000u64;
        let mut buf = VecDeque::new();
        for offset_ms in [400_000u64, 120_000u64, 5_000u64] {
            buf.push_back(TelemetryHistoryPoint {
                timestamp_ms: now - offset_ms,
                cpu_temp_c: Some(55.0),
                gpu_temp_c: Some(61.0),
                cpu_usage_percent: 24.0,
                gpu_usage_percent: Some(68.0),
                ram_percent: 44.0,
                cpu_clock_mhz: Some(4300),
                gpu_clock_mhz: Some(1920),
                gpu_mem_clock_mhz: Some(9501),
                gpu_vram_used_mb: Some(6400),
                gpu_power_w: Some(250.0),
                gpu_fan_rpm: Some(1500),
                cpu_fan_rpm: Some(1100),
                gpu_fan_percent: Some(55),
            });
        }
        save_recent_telemetry_history(&dir, &buf, now);
        let loaded = load_recent_telemetry_history(&dir, now);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].timestamp_ms, now - 120_000);
        assert_eq!(loaded[1].timestamp_ms, now - 5_000);
        assert_eq!(loaded[1].gpu_mem_clock_mhz, Some(9501));
    }

    #[test]
    fn parses_pdh_processor_instance_names_and_scales_ryzen_boost_clocks() {
        assert_eq!(parse_pdh_core_instance("_Total"), None);
        assert_eq!(parse_pdh_core_instance("0,_Total"), None);
        assert_eq!(parse_pdh_core_instance("0,0"), Some((0, 0)));
        assert_eq!(parse_pdh_core_instance("0,15"), Some((0, 15)));
        assert_eq!(parse_pdh_core_instance("1,7"), Some((1, 7)));

        // Ryzen 7 5800X3D: 3400 MHz base * 130.88% APERF/MPERF perf -> 4450 MHz boost!
        assert_eq!(scale_cpu_perf_pct_to_mhz(3400, 130.88), Some(4450));
        // Idle downclock: 3400 * 65% -> 2210 MHz
        assert_eq!(scale_cpu_perf_pct_to_mhz(3400, 65.0), Some(2210));
        // Reject bogus values
        assert_eq!(scale_cpu_perf_pct_to_mhz(0, 100.0), None);
        assert_eq!(scale_cpu_perf_pct_to_mhz(3400, f64::NAN), None);
    }

    #[test]
    fn parses_wddm_gpu_pids_and_protects_critical_system_processes() {
        assert_eq!(
            parse_wddm_gpu_instance_pid(
                "pid_14208_luid_0x00000000_0x00010D4C_phys_0_eng_0_engtype_3D"
            ),
            Some(14208)
        );
        assert_eq!(parse_wddm_gpu_instance_pid("pid_0_luid_0x0"), None);
        assert_eq!(parse_wddm_gpu_instance_pid("_Total"), None);

        assert!(is_protected_system_process(4, "System"));
        assert!(is_protected_system_process(512, "csrss.exe"));
        assert!(is_protected_system_process(900, "dwm.exe"));
        assert!(is_protected_system_process(std::process::id(), "primestation.exe"));
        assert!(!is_protected_system_process(12345, "chrome.exe"));
        assert!(!is_protected_system_process(22222, "Cyberpunk2077.exe"));
    }

    #[test]
    fn computes_exact_win32_system_times_cpu_utilization() {
        // Windows GetSystemTimes: kernel INCLUDES idle!
        // Example: 1000 ticks kernel (875 idle + 125 busy kernel) + 0 user -> 12.5% CPU!
        assert_eq!(
            compute_win32_system_times_cpu_pct((1000, 2000, 500), (1875, 3000, 500)),
            Some(12.5)
        );
        // 100% idle -> 0.0% CPU (never falsely 100%!)
        assert_eq!(
            compute_win32_system_times_cpu_pct((1000, 2000, 500), (2000, 3000, 500)),
            Some(0.0)
        );
        // Full load across kernel + user with 0 idle delta -> 100.0%
        assert_eq!(
            compute_win32_system_times_cpu_pct((1000, 2000, 500), (1000, 2400, 1100)),
            Some(100.0)
        );
        // Zero elapsed ticks -> None (keeps previous reading instead of jumping to 100%!)
        assert_eq!(
            compute_win32_system_times_cpu_pct((1000, 2000, 500), (1000, 2000, 500)),
            None
        );
    }
}
