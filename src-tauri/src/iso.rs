use crate::dualsense::DualSenseCommand;
use crate::logger;
use crate::models::{IsoMountInfo, RunningGameInfo};
use crate::AppState;
use once_cell::sync::Lazy;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager};

static RUNNING_INSTALLER_PID: AtomicU32 = AtomicU32::new(0);
static LAST_MOUNTED_ISO: Lazy<Mutex<Option<String>>> = Lazy::new(|| Mutex::new(None));

pub fn get_last_mounted_iso() -> Option<String> {
    LAST_MOUNTED_ISO.lock().ok().and_then(|g| g.clone())
}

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
            let mut pids = HashSet::new();
            pids.insert(pid);
            crate::launcher::win32_dialogs::dismiss_all_game_error_dialogs(&[], &pids, "", "");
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
    if let Ok(mut g) = LAST_MOUNTED_ISO.lock() {
        *g = Some(iso_path.to_string());
    }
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
    if let Ok(mut g) = LAST_MOUNTED_ISO.lock() {
        if g.as_deref()
            .map(|p| p.eq_ignore_ascii_case(iso_path))
            .unwrap_or(false)
        {
            *g = None;
        }
    }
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

/// Automatically detects and dismounts ANY currently mounted `.iso` images matching `iso_paths`
/// or located inside any of `folder_prefixes`. Returns the list of dismounted ISO paths.
/// Called automatically before deleting a torrent (and its files) so Windows never blocks deletion!
pub fn unmount_isos_for_paths(iso_paths: &[PathBuf], folder_prefixes: &[PathBuf]) -> Vec<String> {
    let mut candidates: Vec<String> = iso_paths
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    if let Some(last) = get_last_mounted_iso() {
        let last_l = last.to_lowercase();
        let matches_candidate = candidates.iter().any(|c| c.to_lowercase() == last_l)
            || folder_prefixes.iter().any(|f| {
                let fl = f.to_string_lossy().to_lowercase();
                !fl.is_empty() && last_l.starts_with(&fl)
            });
        if matches_candidate && !candidates.iter().any(|c| c.eq_ignore_ascii_case(&last)) {
            candidates.push(last);
        }
    }

    let folders: Vec<String> = folder_prefixes
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .collect();

    if candidates.is_empty() && folders.is_empty() {
        return Vec::new();
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$isoList = @()
if ($env:PRIME_ISO_PATHS) {
  $isoList = $env:PRIME_ISO_PATHS -split "`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' }
}
$folderList = @()
if ($env:PRIME_ISO_FOLDERS) {
  $folderList = $env:PRIME_ISO_FOLDERS -split "`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' } | ForEach-Object {
    try { [System.IO.Path]::GetFullPath($_).TrimEnd('\') + '\' } catch { $_ }
  }
}
$dismounted = New-Object System.Collections.Generic.List[string]
$seen = New-Object System.Collections.Generic.HashSet[string] ([System.StringComparer]::OrdinalIgnoreCase)

foreach ($raw in $isoList) {
  try {
    $full = [System.IO.Path]::GetFullPath($raw)
    if (-not $seen.Add($full)) { continue }
    $img = Get-DiskImage -ImagePath $full -ErrorAction SilentlyContinue
    if ($img -and $img.Attached) {
      Dismount-DiskImage -ImagePath $full -ErrorAction SilentlyContinue | Out-Null
      $dismounted.Add($full)
    }
  } catch {}
}

# Also inspect ALL currently attached Windows virtual disk images in case paths differed slightly (8.3 / slash / subfolder)
try {
  $attached = Get-CimInstance -Namespace root\Microsoft\Windows\Storage -ClassName MSFT_DiskImage -ErrorAction SilentlyContinue | Where-Object { $_.Attached -eq $true -and $_.ImagePath }
  foreach ($a in $attached) {
    $ap = [string]$a.ImagePath
    $apFull = try { [System.IO.Path]::GetFullPath($ap) } catch { $ap }
    $hit = $false
    foreach ($raw in $isoList) {
      try {
        if ([System.IO.Path]::GetFullPath($raw).Equals($apFull, [System.StringComparison]::OrdinalIgnoreCase)) { $hit = $true; break }
      } catch {}
    }
    if (-not $hit) {
      foreach ($dir in $folderList) {
        if ($apFull.StartsWith($dir, [System.StringComparison]::OrdinalIgnoreCase)) { $hit = $true; break }
      }
    }
    if ($hit) {
      Dismount-DiskImage -ImagePath $apFull -ErrorAction SilentlyContinue | Out-Null
      if (-not $dismounted.Contains($apFull)) { $dismounted.Add($apFull) }
    }
  }
} catch {}

if ($dismounted.Count -gt 0) {
  $dismounted -join "`n"
}
"#;
        let mut cmd = Command::new("powershell");
        cmd.env("PRIME_ISO_PATHS", candidates.join("\n"))
            .env("PRIME_ISO_FOLDERS", folders.join("\n"))
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);

        let mut unmounted = Vec::new();
        if let Some(out) = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(12)) {
            for line in out.lines() {
                let l = line.trim();
                if !l.is_empty() {
                    unmounted.push(l.to_string());
                }
            }
        }
        if !unmounted.is_empty() {
            logger::info(
                "iso",
                &format!(
                    "Auto-unmounted {} ISO(s) before torrent deletion: {:?}",
                    unmounted.len(),
                    unmounted
                ),
            );
            if let Ok(mut g) = LAST_MOUNTED_ISO.lock() {
                if let Some(ref cur) = *g {
                    if unmounted.iter().any(|u| u.eq_ignore_ascii_case(cur)) {
                        *g = None;
                    }
                }
            }
            // Give Windows kernel vhdmp/cdrom driver a brief moment to release file handles cleanly
            thread::sleep(Duration::from_millis(350));
        }
        unmounted
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut unmounted = Vec::new();
        for c in &candidates {
            if c.to_lowercase().ends_with(".iso") && Path::new(c).exists() {
                #[cfg(target_os = "macos")]
                {
                    let _ = Command::new("hdiutil").args(["detach", c]).output();
                }
                unmounted.push(c.clone());
            }
        }
        unmounted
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

    crate::launcher::set_primestation_topmost(app, false, false);
    crate::set_main_cursor_visible(app, true);

    // Snapshot running PIDs BEFORE launch so we can keep tracking Inno Setup / self-extractor
    // child processes (e.g. `setup.tmp` in %TEMP%\is-XXXX.tmp) even if parent `setup.exe` exits early!
    let before_pids: HashSet<u32> = {
        let mut sys = System::new();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        sys.processes().keys().map(|p| p.as_u32()).collect()
    };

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

        // CRITICAL FIX FOR INNO SETUP / FITGIRL / RUNE / INSTALLSHIELD INSTALLERS:
        // Many setup.exe bootstrappers unpack `setup.tmp` into %TEMP%\is-XXXX.tmp\ and exit in 2–5s,
        // while Windows' background `msiexec.exe /V` daemon stays alive headless for 10+ minutes!
        // Only keep tracking child installer processes that are genuine Inno Setup / setup children
        // AND actually still have a visible window (on Windows) after the initial 4s unpack grace,
        // so closing setup.exe ALWAYS switches back to Controller Mode within ~2 seconds!
        let mut sys = System::new();
        let mut tracked_installer_pids: HashSet<u32> = HashSet::new();
        let wait_started = Instant::now();
        let mut empty_polls = 0u32;

        loop {
            if RUNNING_INSTALLER_PID.load(Ordering::SeqCst) == 0 {
                break;
            }
            thread::sleep(Duration::from_millis(800));
            sys.refresh_processes(ProcessesToUpdate::All, true);

            let mut live_pids: HashSet<u32> = HashSet::new();
            for (pid_obj, proc_) in sys.processes() {
                let p_u32 = pid_obj.as_u32();
                if before_pids.contains(&p_u32) {
                    continue;
                }
                if tracked_installer_pids.contains(&p_u32) {
                    live_pids.insert(p_u32);
                    continue;
                }
                let pname = proc_.name().to_string_lossy().to_lowercase();
                let exe_s = proc_
                    .exe()
                    .map(|p| p.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                let parent_tracked = proc_
                    .parent()
                    .map(|pp| tracked_installer_pids.contains(&pp.as_u32()))
                    .unwrap_or(false);
                // Match genuine installer children (never headless Windows msiexec service unless it has a visible window!)
                let is_installer_child = parent_tracked
                    || pname.contains("setup")
                    || pname.contains("install")
                    || exe_s.contains("\\is-")
                    || exe_s.contains("setup.tmp");
                if is_installer_child {
                    tracked_installer_pids.insert(p_u32);
                    live_pids.insert(p_u32);
                    logger::info(
                        "iso",
                        &format!(
                            "Tracking child installer process PID={} ({}) — keeping Controller-Mouse active",
                            p_u32, pname
                        ),
                    );
                }
            }

            // Prune exited PIDs and verify a visible installer UI window is still open after 4s grace
            tracked_installer_pids.retain(|p| live_pids.contains(p));

            #[cfg(target_os = "windows")]
            let any_visible_live = if live_pids.is_empty() {
                false
            } else if wait_started.elapsed() < Duration::from_secs(4) {
                true
            } else {
                crate::launcher::win32_focus::find_visible_window_for_pids(&live_pids, 160, 100)
                    .is_some()
            };
            #[cfg(not(target_os = "windows"))]
            let any_visible_live = !live_pids.is_empty();

            if any_visible_live {
                empty_polls = 0;
            } else {
                empty_polls += 1;
                if empty_polls >= 2 && wait_started.elapsed() >= Duration::from_secs(2) {
                    break;
                }
            }
        }

        RUNNING_INSTALLER_PID.store(0, Ordering::SeqCst);
        logger::info(
            "iso",
            &format!(
                "ISO installer '{}' exited — automatically returning to Controller Mode",
                installer_name
            ),
        );
        if let Some(st) = app_clone.try_state::<AppState>() {
            st.dualsense
                .send(DualSenseCommand::SetDesktopMouseMode(false));
        }
        let _ = app_clone.emit("iso-installer-finished", iso_owned);
        let game_active = app_clone
            .try_state::<AppState>()
            .map(|st| st.launcher.get_running().is_some())
            .unwrap_or(false);
        if !game_active {
            crate::restore_main_window_from_taskbar(&app_clone);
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

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RmFileTime {
    low_date_time: u32,
    high_date_time: u32,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RmUniqueProcess {
    dw_process_id: u32,
    process_start_time: RmFileTime,
}

#[allow(dead_code)]
#[repr(C)]
#[derive(Clone, Copy)]
struct RmProcessInfo {
    process: RmUniqueProcess,
    str_app_name: [u16; 256],
    str_service_short_name: [u16; 64],
    application_type: i32,
    app_status: u32,
    ts_session_id: u32,
    b_restartable: i32,
}

impl Default for RmProcessInfo {
    fn default() -> Self {
        Self {
            process: RmUniqueProcess::default(),
            str_app_name: [0u16; 256],
            str_service_short_name: [0u16; 64],
            application_type: 0,
            app_status: 0,
            ts_session_id: 0,
            b_restartable: 0,
        }
    }
}

#[cfg(target_os = "windows")]
mod win32_unlock {
    use super::RmProcessInfo;
    use crate::logger;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const ERROR_MORE_DATA: u32 = 234;

    type HMODULE = *mut c_void;
    type FARPROC = *const c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(lpLibFileName: *const u8) -> HMODULE;
        fn GetProcAddress(hModule: HMODULE, lpProcName: *const u8) -> FARPROC;
        fn FreeLibrary(hLibModule: HMODULE) -> i32;
    }

    type FnRmStartSession = unsafe extern "system" fn(*mut u32, u32, *mut u16) -> u32;
    type FnRmRegisterResources = unsafe extern "system" fn(
        u32,
        u32,
        *const *const u16,
        u32,
        *const c_void,
        u32,
        *const *const u16,
    ) -> u32;
    type FnRmGetList =
        unsafe extern "system" fn(u32, *mut u32, *mut u32, *mut RmProcessInfo, *mut u32) -> u32;
    type FnRmEndSession = unsafe extern "system" fn(u32) -> u32;

    fn is_protected_system_app(name_lower: &str) -> bool {
        [
            "explorer",
            "system",
            "svchost",
            "csrss",
            "lsass",
            "wininit",
            "winlogon",
            "dwm",
            "smss",
            "services",
            "msmpeng",
            "defender",
            "antimalware",
            "primestation",
        ]
        .iter()
        .any(|p| name_lower.contains(p))
    }

    /// Uses Windows Restart Manager (`rstrtmgr.dll`) dynamically to find EVERY external process
    /// currently holding a file lock on `iso_path` and terminates non-system lockers cleanly!
    pub fn terminate_external_file_lockers(iso_path: &str) -> usize {
        let mut killed = 0usize;
        unsafe {
            let hmod = LoadLibraryA(b"rstrtmgr.dll\0".as_ptr());
            if hmod.is_null() {
                return 0;
            }
            let p_start = GetProcAddress(hmod, b"RmStartSession\0".as_ptr());
            let p_reg = GetProcAddress(hmod, b"RmRegisterResources\0".as_ptr());
            let p_list = GetProcAddress(hmod, b"RmGetList\0".as_ptr());
            let p_end = GetProcAddress(hmod, b"RmEndSession\0".as_ptr());

            if p_start.is_null() || p_reg.is_null() || p_list.is_null() || p_end.is_null() {
                FreeLibrary(hmod);
                return 0;
            }

            let rm_start: FnRmStartSession = std::mem::transmute(p_start);
            let rm_reg: FnRmRegisterResources = std::mem::transmute(p_reg);
            let rm_list: FnRmGetList = std::mem::transmute(p_list);
            let rm_end: FnRmEndSession = std::mem::transmute(p_end);

            let mut session: u32 = 0;
            let mut key_buf = [0u16; 64];
            if rm_start(&mut session, 0, key_buf.as_mut_ptr()) == 0 {
                let wide_path: Vec<u16> = Path::new(iso_path)
                    .as_os_str()
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                let ptrs = [wide_path.as_ptr()];
                if rm_reg(session, 1, ptrs.as_ptr(), 0, std::ptr::null(), 0, std::ptr::null()) == 0
                {
                    let mut needed: u32 = 0;
                    let mut count: u32 = 0;
                    let mut reason: u32 = 0;
                    let r1 = rm_list(
                        session,
                        &mut needed,
                        &mut count,
                        std::ptr::null_mut(),
                        &mut reason,
                    );
                    if r1 == ERROR_MORE_DATA && needed > 0 {
                        let mut infos = vec![RmProcessInfo::default(); needed as usize];
                        count = needed;
                        let r2 = rm_list(
                            session,
                            &mut needed,
                            &mut count,
                            infos.as_mut_ptr(),
                            &mut reason,
                        );
                        if r2 == 0 {
                            let self_pid = std::process::id();
                            for info in infos.iter().take(count as usize) {
                                let pid = info.process.dw_process_id;
                                let name_end = info
                                    .str_app_name
                                    .iter()
                                    .position(|&c| c == 0)
                                    .unwrap_or(info.str_app_name.len());
                                let app_name =
                                    String::from_utf16_lossy(&info.str_app_name[..name_end]);
                                let lower = app_name.to_lowercase();
                                if pid <= 4 || pid == self_pid || is_protected_system_app(&lower) {
                                    logger::info(
                                        "iso",
                                        &format!(
                                            "RestartManager saw protected/self locker PID={} ({}) — skipping",
                                            pid, app_name
                                        ),
                                    );
                                    continue;
                                }
                                logger::warn(
                                    "iso",
                                    &format!(
                                        "Breaking external ISO file lock: terminating PID={} ({})",
                                        pid, app_name
                                    ),
                                );
                                let _ = Command::new("taskkill")
                                    .args(["/PID", &pid.to_string(), "/F"])
                                    .creation_flags(CREATE_NO_WINDOW)
                                    .output();
                                killed += 1;
                            }
                        }
                    }
                }
                let _ = rm_end(session);
            }
            FreeLibrary(hmod);
        }
        killed
    }

    /// Dismounts any stale mount, kills external processes locking the ISO via Restart Manager,
    /// and clears NTFS sparse flag (if set by a torrent client) so Mount-DiskImage succeeds cleanly!
    pub fn force_release_iso_locks(iso_path: &str) {
        logger::info("iso", &format!("force_release_iso_locks for {}", iso_path));
        // 1. Clear any stale virtual disk attachment on this ISO
        let _ = Command::new("powershell")
            .env("PRIME_ISO_PATH", iso_path)
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "$p=[System.IO.Path]::GetFullPath($env:PRIME_ISO_PATH); Dismount-DiskImage -ImagePath $p -ErrorAction SilentlyContinue | Out-Null",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        // 2. Kill external non-system processes locking the .iso file
        let _ = terminate_external_file_lockers(iso_path);

        // 3. Clear NTFS sparse flag if torrent client marked the ISO sparse (prevents VDS mount error!)
        let _ = Command::new("fsutil")
            .args(["sparse", "setflag", iso_path, "0"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
}

fn mount_iso_os(iso_path: &str) -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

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

        let mut last_stderr = String::new();

        for attempt in 1..=3 {
            let before_drives = snapshot_windows_drives();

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
                    logger::info(
                        "iso",
                        &format!(
                            "PowerShell detected mounted drive {}:\\ (attempt {})",
                            letter, attempt
                        ),
                    );
                    return Ok(root);
                }
            }

            // Fallback Tier 2: Direct Rust filesystem diff of A:\..Z:\ (works even when Win11 WMI Get-Volume returns empty!)
            if out.status.success() {
                for _ in 0..10 {
                    let after = snapshot_windows_drives();
                    if let Some(&new_letter) = after.difference(&before_drives).next() {
                        let root = PathBuf::from(format!("{}:\\", new_letter));
                        logger::info(
                            "iso",
                            &format!(
                                "Drive diff detected newly mounted ISO drive {}:\\ (attempt {})",
                                new_letter, attempt
                            ),
                        );
                        return Ok(root);
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            }

            last_stderr = stderr.clone();
            logger::warn(
                "iso",
                &format!(
                    "ISO mount attempt {} did not complete cleanly (err='{}') — forcing lock release & retry",
                    attempt, last_stderr
                ),
            );

            if attempt < 3 {
                win32_unlock::force_release_iso_locks(iso_path);
                thread::sleep(Duration::from_millis(550 * attempt as u64));
            }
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

        let err_msg = if !last_stderr.is_empty() {
            format!("Failed to mount ISO: {}", last_stderr)
        } else {
            "Mounted ISO did not return a drive letter.".to_string()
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
        // Verify exact Win32 RestartManager RM_PROCESS_INFO ABI size (668 bytes)
        assert_eq!(std::mem::size_of::<RmProcessInfo>(), 668);
    }
}
