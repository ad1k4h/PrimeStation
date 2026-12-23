use crate::dualsense::DualSenseCommand;
use crate::logger;
use crate::models::{IsoMountInfo, RunningGameInfo};
use crate::AppState;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
#[cfg(target_os = "windows")]
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

static RUNNING_INSTALLER_PID: AtomicU32 = AtomicU32::new(0);

pub fn stop_running_installer(app: &AppHandle) -> Result<(), String> {
    let pid = RUNNING_INSTALLER_PID.swap(0, Ordering::SeqCst);
    logger::info("iso", &format!("stop_running_installer pid={}", pid));
    if let Some(st) = app.try_state::<AppState>() {
        st.dualsense.send(DualSenseCommand::SetDesktopMouseMode(false));
    }
    if pid > 0 {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .creation_flags(CREATE_NO_WINDOW)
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

/// Mounts an .iso image using native Windows PowerShell Mount-DiskImage (with multi-tier drive letter
/// polling + filesystem diff + CD-ROM WMI fallback), detects installer executables, and returns mount info.
pub fn mount_and_inspect_iso(iso_path: &str) -> Result<IsoMountInfo, String> {
    let path = Path::new(iso_path);
    if !path.exists() {
        let msg = format!("ISO file not found: {}", iso_path);
        logger::error("iso", &msg);
        return Err(msg);
    }

    logger::info("iso", &format!("Mounting ISO: {}", iso_path));
    let mount_root = mount_iso_os(iso_path)?;
    let installers = find_iso_installers(&mount_root);
    logger::info(
        "iso",
        &format!(
            "Mounted ISO cleanly at {} ({} installer candidates found)",
            mount_root.display(),
            installers.len()
        ),
    );

    Ok(IsoMountInfo {
        iso_path: iso_path.to_string(),
        mount_path: mount_root.to_string_lossy().to_string(),
        installers,
    })
}

pub fn unmount_iso(iso_path: &str) -> Result<(), String> {
    logger::info("iso", &format!("Unmounting ISO: {}", iso_path));
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let ps = r#"$p = [System.IO.Path]::GetFullPath($env:PRIME_ISO_PATH); Dismount-DiskImage -ImagePath $p -ErrorAction Stop"#;
        let out = Command::new("powershell")
            .env("PRIME_ISO_PATH", iso_path)
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            logger::warn("iso", &format!("Dismount-DiskImage warning: {}", err));
            return Err(err);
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

/// Launches an installer executable (e.g. E:\setup.exe), drops Always-on-Top, activates native
/// DualSense Desktop Controller-Mouse Mode so the user can point & click inside setup.exe with ZERO mouse,
/// and notifies PrimeStation via "iso-installer-finished" once setup exits!
pub fn launch_iso_installer(
    app: &AppHandle,
    installer_path: &str,
    iso_path: &str,
) -> Result<(), String> {
    let exe = Path::new(installer_path);
    if !exe.exists() {
        return Err(format!("Installer not found: {}", installer_path));
    }

    logger::info("iso", &format!("Launching ISO installer: {}", installer_path));

    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(false);
        let _ = win.set_cursor_visible(true);
    }

    // Activate Native OS Controller-Mouse Mode on DualSense so the user can navigate setup.exe with controller!
    if let Some(st) = app.try_state::<AppState>() {
        st.dualsense.send(DualSenseCommand::SetDesktopMouseMode(true));
    }

    #[cfg(target_os = "windows")]
    let child = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let work_dir = exe
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let ps = r#"
$exe = $env:PRIME_INSTALLER_PATH
$wd = $env:PRIME_INSTALLER_DIR
if ($wd -and (Test-Path -LiteralPath $wd)) {
  Start-Process -FilePath $exe -WorkingDirectory $wd -Wait
} else {
  Start-Process -FilePath $exe -Wait
}
"#;
        Command::new("powershell")
            .env("PRIME_INSTALLER_PATH", installer_path)
            .env("PRIME_INSTALLER_DIR", work_dir)
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| {
                if let Some(st) = app.try_state::<AppState>() {
                    st.dualsense
                        .send(DualSenseCommand::SetDesktopMouseMode(false));
                }
                format!("Failed to start installer: {}", e)
            })?
    };

    #[cfg(not(target_os = "windows"))]
    let child = {
        Command::new(exe).spawn().map_err(|e| {
            if let Some(st) = app.try_state::<AppState>() {
                st.dualsense
                    .send(DualSenseCommand::SetDesktopMouseMode(false));
            }
            format!("Failed to launch installer: {}", e)
        })?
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
        logger::info("iso", &format!("ISO installer '{}' exited", installer_name));
        if let Some(st) = app_clone.try_state::<AppState>() {
            st.dualsense
                .send(DualSenseCommand::SetDesktopMouseMode(false));
        }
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

#[cfg(target_os = "windows")]
fn snapshot_windows_drives() -> HashSet<char> {
    let mut set = HashSet::new();
    for letter in b'A'..=b'Z' {
        let ch = letter as char;
        if Path::new(&format!("{}:\\", ch)).exists() {
            set.insert(ch);
        }
    }
    set
}

#[allow(dead_code)]
fn extract_drive_letter(raw: &str) -> Option<char> {
    for line in raw.lines() {
        let trimmed = line.trim();
        let mut chars = trimmed.chars();
        if let Some(first) = chars.next() {
            if first.is_ascii_alphabetic() {
                let rest = chars.as_str().trim();
                if rest.is_empty() || rest == ":" || rest == ":\\" || rest == ":/" {
                    return Some(first.to_ascii_uppercase());
                }
            }
        }
    }
    None
}

fn mount_iso_os(iso_path: &str) -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let before_drives = snapshot_windows_drives();

        // Pass path strictly via env var ($env:PRIME_ISO_PATH) so brackets [ ], apostrophes,
        // spaces, and Unicode characters NEVER break PowerShell parsing!
        // Re-query Get-DiskImage inside a 9-second retry loop (never rely on stale -PassThru object!).
        let ps = r#"
$ErrorActionPreference = 'Stop'
$p = [System.IO.Path]::GetFullPath($env:PRIME_ISO_PATH)
$img = Get-DiskImage -ImagePath $p -ErrorAction SilentlyContinue
if (-not $img -or -not $img.Attached) {
  try {
    Mount-DiskImage -ImagePath $p -StorageType ISO -Access ReadOnly -ErrorAction Stop | Out-Null
  } catch {
    Mount-DiskImage -ImagePath $p -ErrorAction Stop | Out-Null
  }
}
for ($i = 0; $i -lt 36; $i++) {
  $vol = Get-DiskImage -ImagePath $p -ErrorAction SilentlyContinue | Get-Volume -ErrorAction SilentlyContinue | Where-Object { $_.DriveLetter } | Select-Object -First 1
  if ($vol -and $vol.DriveLetter) {
    Write-Output $vol.DriveLetter
    exit 0
  }
  $cd = Get-CimInstance Win32_CDROMDrive -ErrorAction SilentlyContinue | Where-Object { $_.MediaLoaded -and $_.Drive } | Select-Object -Last 1
  if ($cd -and $cd.Drive -and $i -ge 8) {
    Write-Output ($cd.Drive.TrimEnd(':'))
    exit 0
  }
  Start-Sleep -Milliseconds 250
}
"#;
        let out = Command::new("powershell")
            .env("PRIME_ISO_PATH", iso_path)
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;

        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();

        if let Some(letter) = extract_drive_letter(&stdout) {
            let root = PathBuf::from(format!("{}:\\", letter));
            if root.exists() {
                logger::info("iso", &format!("PowerShell detected mounted drive {}:\\", letter));
                return Ok(root);
            }
        }

        // Fallback Tier 2: Direct Rust filesystem diff of A:\..Z:\ (works even when Win11 WMI Get-Volume returns empty!)
        for _ in 0..12 {
            let after = snapshot_windows_drives();
            if let Some(&new_letter) = after.difference(&before_drives).next() {
                let root = PathBuf::from(format!("{}:\\", new_letter));
                logger::info(
                    "iso",
                    &format!("Drive diff detected newly mounted ISO drive {}:\\", new_letter),
                );
                return Ok(root);
            }
            thread::sleep(Duration::from_millis(250));
        }

        // Fallback Tier 3: Check any currently loaded optical drive (e.g. if ISO was already mounted before!)
        let cd_ps = r#"Get-CimInstance Win32_CDROMDrive -ErrorAction SilentlyContinue | Where-Object { $_.MediaLoaded -and $_.Drive } | Select-Object -ExpandProperty Drive"#;
        if let Ok(cd_out) = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", cd_ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let cd_txt = String::from_utf8_lossy(&cd_out.stdout);
            if let Some(letter) = extract_drive_letter(&cd_txt) {
                let root = PathBuf::from(format!("{}:\\", letter));
                if root.exists() {
                    logger::info("iso", &format!("Win32_CDROMDrive fallback detected {}:\\", letter));
                    return Ok(root);
                }
            }
        }

        let err_msg = if !stderr.is_empty() {
            format!("Failed to mount ISO: {}", stderr)
        } else {
            "Mounted ISO did not return a drive letter (try unmounting other ISOs or checking if the file is locked by PrimeTorrent).".to_string()
        };
        logger::error("iso", &err_msg);
        Err(err_msg)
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
    let mut seen: HashSet<String> = HashSet::new();

    let mut scan_dir = |dir: &Path, depth: u8| {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut subdirs = Vec::new();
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
                    // Skip obvious redist/uninstaller helpers in subdirs
                    if name.contains("unins") || name.contains("dxsetup") || name.contains("vcredist") {
                        continue;
                    }
                    let s = p.to_string_lossy().to_string();
                    if !seen.insert(s.clone()) {
                        continue;
                    }
                    if name.contains("setup")
                        || name.contains("install")
                        || name.contains("autorun")
                    {
                        preferred.push(s);
                    } else {
                        others.push(s);
                    }
                }
            } else if p.is_dir() && depth == 0 {
                subdirs.push(p);
            }
        }
        if depth == 0 {
            for sub in subdirs.into_iter().take(12) {
                if let Ok(sub_entries) = fs::read_dir(&sub) {
                    for e in sub_entries.flatten() {
                        let p = e.path();
                        if p.is_file() {
                            let ext = p
                                .extension()
                                .and_then(|ex| ex.to_str())
                                .unwrap_or("")
                                .to_lowercase();
                            if ext == "exe" || ext == "msi" {
                                let name = p
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("")
                                    .to_lowercase();
                                if name.contains("setup") || name.contains("install") {
                                    let s = p.to_string_lossy().to_string();
                                    if seen.insert(s.clone()) {
                                        preferred.push(s);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };

    scan_dir(mount_root, 0);
    preferred.extend(others);
    preferred
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_windows_drive_letters_cleanly() {
        assert_eq!(extract_drive_letter("E\r\n"), Some('E'));
        assert_eq!(extract_drive_letter("  f:\\  "), Some('F'));
        assert_eq!(extract_drive_letter("G:"), Some('G'));
        assert_eq!(extract_drive_letter("error message here"), None);
    }
}
