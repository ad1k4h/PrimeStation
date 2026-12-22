use crate::models::{DriveInfo, FsEntry, SystemInfo};
use std::fs;
#[cfg(target_os = "windows")]
use std::path::Path;
use std::path::PathBuf;
use sysinfo::{Disks, System};

pub fn get_system_info() -> SystemInfo {
    let mut sys = System::new_all();
    sys.refresh_memory();
    sys.refresh_cpu_list(sysinfo::CpuRefreshKind::everything());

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
        use std::process::Command;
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
            "sleep" => {
                Command::new("rundll32.exe")
                    .args(["powrprof.dll,SetSuspendState", "0,1,0"])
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

pub fn list_directory(path_str: Option<String>, extension_filter: Option<String>) -> Result<(String, Vec<FsEntry>), String> {
    let target: PathBuf = match path_str {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => {
            #[cfg(target_os = "windows")]
            {
                // Return Windows drive roots when empty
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
    let ext_filter = extension_filter.map(|e| e.trim_start_matches('.').to_lowercase());
    let mut list: Vec<FsEntry> = Vec::new();

    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let is_dir = p.is_dir();
        if !is_dir {
            if let Some(ref wanted) = ext_filter {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if &ext != wanted {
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
        std::process::Command::new("explorer")
            .arg(path_str)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path_str)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(path_str)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
