use crate::models::{DriveInfo, FsEntry, HardwareTelemetry, SensorReading, SystemInfo};
use std::fs;
#[cfg(target_os = "windows")]
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use sysinfo::{Components, CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

pub struct TelemetryMonitor {
    sys: Mutex<System>,
    components: Mutex<Components>,
    disks: Mutex<Disks>,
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

        // NVIDIA GPU live telemetry (temp, load %, VRAM) via fast nvidia-smi query
        let mut gpu_name: Option<String> = None;
        let mut gpu_usage_percent: Option<f32> = None;
        let mut gpu_vram_used_mb: Option<u64> = None;
        let mut gpu_vram_total_mb: Option<u64> = None;

        if let Some((name, temp, util, v_used, v_tot)) = query_nvidia_smi() {
            gpu_name = Some(name);
            gpu_temp_c = Some(temp);
            gpu_usage_percent = Some(util);
            gpu_vram_used_mb = Some(v_used);
            gpu_vram_total_mb = Some(v_tot);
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
            gpu_name,
            gpu_usage_percent,
            gpu_temp_c,
            gpu_vram_used_mb,
            gpu_vram_total_mb,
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

fn query_nvidia_smi() -> Option<(String, f32, f32, u64, u64)> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total",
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
    let name = parts[0].to_string();
    let temp: f32 = parts[1].parse().ok()?;
    let util: f32 = parts[2].parse().ok()?;
    let v_used: u64 = parts[3].parse().ok()?;
    let v_tot: u64 = parts[4].parse().ok()?;
    Some((name, temp, util, v_used, v_tot))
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
