use crate::models::{IsoMountInfo, RunningGameInfo};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use tauri::{AppHandle, Emitter, Manager};

static RUNNING_INSTALLER_PID: AtomicU32 = AtomicU32::new(0);

pub fn stop_running_installer(app: &AppHandle) -> Result<(), String> {
    let pid = RUNNING_INSTALLER_PID.swap(0, Ordering::SeqCst);
    if pid > 0 {
        #[cfg(target_os = "windows")]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .output();
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = Command::new("kill")
                .args(["-9", &pid.to_string()])
                .output();
        }
    }
    let _ = app.emit("iso-installer-finished", String::new());
    Ok(())
}

/// Mounts an .iso image using native Windows PowerShell Mount-DiskImage (or macOS hdiutil),
/// detects installer executables (setup.exe, install.exe, etc.), and returns mount info.
pub fn mount_and_inspect_iso(iso_path: &str) -> Result<IsoMountInfo, String> {
    let path = Path::new(iso_path);
    if !path.exists() {
        return Err(format!("ISO file not found: {}", iso_path));
    }

    let mount_root = mount_iso_os(iso_path)?;
    let installers = find_iso_installers(&mount_root);

    Ok(IsoMountInfo {
        iso_path: iso_path.to_string(),
        mount_path: mount_root.to_string_lossy().to_string(),
        installers,
    })
}

pub fn unmount_iso(iso_path: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let escaped = iso_path.replace('\'', "''");
        let ps = format!("Dismount-DiskImage -ImagePath '{}'", escaped);
        let out = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("hdiutil").args(["detach", iso_path]).output();
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        let _ = iso_path;
        Err("ISO unmounting is natively supported on Windows.".into())
    }
}

/// Launches an installer executable (e.g. E:\setup.exe), drops Always-on-Top while it runs,
/// and notifies PrimeStation via "iso-installer-finished" once setup exits so the user can
/// immediately add the newly installed game .exe to their Library!
pub fn launch_iso_installer(app: &AppHandle, installer_path: &str, iso_path: &str) -> Result<(), String> {
    let exe = Path::new(installer_path);
    if !exe.exists() {
        return Err(format!("Installer not found: {}", installer_path));
    }

    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(false);
    }

    #[cfg(target_os = "windows")]
    let child = {
        let escaped = installer_path.replace('\'', "''");
        let work_dir = exe
            .parent()
            .map(|p| format!(" -WorkingDirectory '{}'", p.to_string_lossy().replace('\'', "''")))
            .unwrap_or_default();
        let ps = format!("Start-Process -FilePath '{}'{} -Wait", escaped, work_dir);
        Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
            .spawn()
            .map_err(|e| format!("Failed to start installer: {}", e))?
    };

    #[cfg(not(target_os = "windows"))]
    let child = {
        Command::new(exe)
            .spawn()
            .map_err(|e| format!("Failed to launch installer: {}", e))?
    };

    let app_clone = app.clone();
    let iso_owned = iso_path.to_string();
    let installer_name = exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Setup")
        .to_string();

    let pid = child.id();
    RUNNING_INSTALLER_PID.store(pid, Ordering::SeqCst);

    let _ = app.emit(
        "iso-installer-started",
        RunningGameInfo {
            game_id: iso_owned.clone(),
            title: installer_name.clone(),
            pid: Some(pid),
            started_at: chrono::Utc::now().to_rfc3339(),
            phase: "running".to_string(),
        },
    );

    thread::spawn(move || {
        let mut c = child;
        let _ = c.wait();
        RUNNING_INSTALLER_PID.store(0, Ordering::SeqCst);
        let _ = app_clone.emit("iso-installer-finished", iso_owned);
        if let Some(win) = app_clone.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.show();
            if win.is_fullscreen().unwrap_or(false) {
                let _ = win.set_always_on_top(true);
            }
            let _ = win.set_focus();
        }
    });

    Ok(())
}

fn mount_iso_os(iso_path: &str) -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let escaped = iso_path.replace('\'', "''");
        let ps = format!(
            "$img = Mount-DiskImage -ImagePath '{}' -PassThru; Start-Sleep -Milliseconds 450; ($img | Get-Volume | Select-Object -ExpandProperty DriveLetter) -join ''",
            escaped
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Failed to mount ISO image".into()
            } else {
                err
            });
        }
        let letter = String::from_utf8_lossy(&out.stdout)
            .trim()
            .chars()
            .next()
            .ok_or_else(|| "Mounted ISO did not return a drive letter".to_string())?;
        Ok(PathBuf::from(format!("{}:\\", letter)))
    }

    #[cfg(target_os = "macos")]
    {
        let out = Command::new("hdiutil")
            .args(["attach", "-nobrowse", iso_path])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        for line in stdout.lines().rev() {
            if let Some(idx) = line.find("/Volumes/") {
                return Ok(PathBuf::from(line[idx..].trim()));
            }
        }
        Err("Mounted ISO volume path not detected".into())
    }

    #[cfg(target_os = "linux")]
    {
        let _ = iso_path;
        Err("Native ISO mounting is supported on Windows x64.".into())
    }
}

fn find_iso_installers(mount_root: &Path) -> Vec<String> {
    let mut preferred: Vec<String> = Vec::new();
    let mut others: Vec<String> = Vec::new();

    if let Ok(entries) = fs::read_dir(mount_root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if ext == "exe" || ext == "msi" {
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let s = p.to_string_lossy().to_string();
                    if name.contains("setup") || name.contains("install") || name.contains("autorun") {
                        preferred.push(s);
                    } else {
                        others.push(s);
                    }
                }
            }
        }
    }

    preferred.extend(others);
    preferred
}
