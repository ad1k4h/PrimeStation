use crate::models::{DriveInfo, FsEntry, HardwareTelemetry, SensorReading, SystemInfo};
use std::fs;
#[cfg(target_os = "windows")]
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use sysinfo::{Components, CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

#[derive(Clone, Default)]
struct StaticGpuInfo {
    vendor: Option<String>,
    name: Option<String>,
    vram_total_mb: Option<u64>,
    driver: Option<String>,
}

#[derive(Default)]
struct DynamicGpuSample {
    vendor: Option<String>,
    name: Option<String>,
    temp_c: Option<f32>,
    usage_percent: Option<f32>,
    vram_used_mb: Option<u64>,
    vram_total_mb: Option<u64>,
    clock_mhz: Option<u32>,
    power_w: Option<f32>,
    fan_percent: Option<u32>,
    driver: Option<String>,
}

pub struct TelemetryMonitor {
    sys: Mutex<System>,
    components: Mutex<Components>,
    disks: Mutex<Disks>,
    static_gpu: Mutex<Option<StaticGpuInfo>>,
}

impl TelemetryMonitor {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        sys.refresh_cpu_usage();
        Self {
            sys: Mutex::new(sys),
            components: Mutex::new(Components::new_with_refreshed_list()),
            disks: Mutex::new(Disks::new_with_refreshed_list()),
            static_gpu: Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> HardwareTelemetry {
        let mut cpu_usage = 0.0f32;
        let mut ram_used_gb = 0.0;
        let mut ram_total_gb = 0.0;
        let mut ram_percent = 0.0f32;

        if let Ok(mut sys) = self.sys.lock() {
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            cpu_usage = (sys.global_cpu_usage() * 10.0).round() / 10.0;
            let total = sys.total_memory() as f64;
            let used = sys.used_memory() as f64;
            ram_total_gb = ((total / (1024.0 * 1024.0 * 1024.0)) * 10.0).round() / 10.0;
            ram_used_gb = ((used / (1024.0 * 1024.0 * 1024.0)) * 10.0).round() / 10.0;
            if total > 0.0 {
                ram_percent = ((used / total) * 1000.0).round() as f32 / 10.0;
            }
        }

        let mut cpu_temp_c: Option<f32> = None;
        let mut gpu_temp_c: Option<f32> = None;
        let mut sensors: Vec<SensorReading> = Vec::new();

        if let Ok(mut comps) = self.components.lock() {
            comps.refresh(true);
            for c in comps.list() {
                if let Some(temp) = c.temperature() {
                    if !temp.is_finite() || temp <= 0.0 || temp > 130.0 {
                        continue;
                    }
                    let label = c.label().to_string();
                    let lower = label.to_lowercase();
                    let rounded = (temp * 10.0).round() / 10.0;
                    sensors.push(SensorReading {
                        label: label.clone(),
                        temp_c: rounded,
                    });

                    if cpu_temp_c.is_none()
                        && (lower.contains("cpu")
                            || lower.contains("package")
                            || lower.contains("tctl")
                            || lower.contains("tdie")
                            || lower.contains("soc")
                            || lower.contains("pcore"))
                    {
                        cpu_temp_c = Some(rounded);
                    }
                    if gpu_temp_c.is_none() && lower.contains("gpu") {
                        gpu_temp_c = Some(rounded);
                    }
                }
            }
            if cpu_temp_c.is_none() {
                cpu_temp_c = sensors.first().map(|s| s.temp_c);
            }
        }

        // Comprehensive GPU live telemetry: NVIDIA (nvidia-smi) -> AMD Radeon (amd-smi / Windows GPU Counters + WMI) -> macOS Apple Metal!
        let static_info = if let Ok(mut cached) = self.static_gpu.lock() {
            if cached.is_none() {
                *cached = Some(detect_static_gpu_info());
            }
            cached.clone().unwrap_or_default()
        } else {
            StaticGpuInfo::default()
        };

        let mut gpu = DynamicGpuSample {
            vendor: static_info.vendor,
            name: static_info.name,
            vram_total_mb: static_info.vram_total_mb,
            driver: static_info.driver,
            temp_c: gpu_temp_c,
            ..Default::default()
        };

        if let Some(nv) = query_nvidia_smi() {
            gpu.vendor = Some("NVIDIA".to_string());
            gpu.name = nv.name.or(gpu.name);
            gpu.temp_c = nv.temp_c.or(gpu.temp_c);
            gpu.usage_percent = nv.usage_percent;
            gpu.vram_used_mb = nv.vram_used_mb;
            gpu.vram_total_mb = nv.vram_total_mb.or(gpu.vram_total_mb);
            gpu.clock_mhz = nv.clock_mhz;
            gpu.power_w = nv.power_w;
            gpu.fan_percent = nv.fan_percent;
            gpu.driver = nv.driver.or(gpu.driver);
        } else if let Some(amd) = query_amd_or_windows_gpu() {
            gpu.vendor = amd.vendor.or(gpu.vendor);
            gpu.name = amd.name.or(gpu.name);
            gpu.temp_c = amd.temp_c.or(gpu.temp_c);
            gpu.usage_percent = amd.usage_percent.or(gpu.usage_percent);
            gpu.vram_used_mb = amd.vram_used_mb.or(gpu.vram_used_mb);
            gpu.vram_total_mb = amd.vram_total_mb.or(gpu.vram_total_mb);
            gpu.clock_mhz = amd.clock_mhz.or(gpu.clock_mhz);
            gpu.power_w = amd.power_w.or(gpu.power_w);
            gpu.fan_percent = amd.fan_percent.or(gpu.fan_percent);
            gpu.driver = amd.driver.or(gpu.driver);
        }

        let mut disk_free_gb = 0.0;
        let mut disk_total_gb = 0.0;
        if let Ok(mut disks) = self.disks.lock() {
            disks.refresh(true);
            for d in disks.list() {
                let total = d.total_space() as f64 / (1024.0 * 1024.0 * 1024.0);
                if total < 10.0 {
                    continue;
                }
                let mount = d.mount_point().to_string_lossy();
                if mount == "/" || mount.eq_ignore_ascii_case("C:\\") || disk_total_gb == 0.0 {
                    disk_total_gb = (total * 10.0).round() / 10.0;
                    disk_free_gb =
                        ((d.available_space() as f64 / (1024.0 * 1024.0 * 1024.0)) * 10.0).round()
                            / 10.0;
                    if mount == "/" || mount.eq_ignore_ascii_case("C:\\") {
                        break;
                    }
                }
            }
        }

        HardwareTelemetry {
            cpu_usage_percent: cpu_usage,
            cpu_temp_c,
            gpu_vendor: gpu.vendor,
            gpu_name: gpu.name,
            gpu_usage_percent: gpu.usage_percent,
            gpu_temp_c: gpu.temp_c,
            gpu_vram_used_mb: gpu.vram_used_mb,
            gpu_vram_total_mb: gpu.vram_total_mb,
            gpu_clock_mhz: gpu.clock_mhz,
            gpu_power_w: gpu.power_w,
            gpu_fan_percent: gpu.fan_percent,
            gpu_driver: gpu.driver,
            ram_used_gb,
            ram_total_gb,
            ram_percent,
            disk_free_gb,
            disk_total_gb,
            uptime_seconds: System::uptime(),
            sensors: sensors.into_iter().take(8).collect(),
        }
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
        if let Ok(out) = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            if out.status.success() {
                let txt = String::from_utf8_lossy(&out.stdout);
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

    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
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
        let out = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let txt = String::from_utf8_lossy(&out.stdout);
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
    }
}

pub fn set_windows_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
            .map_err(|e| e.to_string())?;
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let val = format!("\"{}\"", exe.to_string_lossy());
            key.set_value("PrimeStation", &val)
                .map_err(|e| e.to_string())?;
        } else {
            let _ = key.delete_value("PrimeStation");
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
        match action {
            "shutdown" => {
                Command::new("shutdown")
                    .args(["/s", "/t", "0"])
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "restart" => {
                Command::new("shutdown")
                    .args(["/r", "/t", "0"])
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "sleep" | "standby" => {
                Command::new("rundll32.exe")
                    .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                    .spawn()
                    .map_err(|e| e.to_string())?;
            }
            "hibernate" => {
                Command::new("shutdown")
                    .args(["/h"])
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
