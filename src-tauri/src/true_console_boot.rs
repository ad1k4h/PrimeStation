//! Brick-Proof Windows 10/11 True Console Boot (Shell Replacement) Helper.
//!
//! WHY A SHELL WRAPPER IS REQUIRED ON WINDOWS 10/11:
//! PrimeStation's exe manifest requests Administrator privileges (`requireAdministrator`) so
//! hardware Ryzen/Intel sensors & Controller-Mouse over installers always work. However, Windows
//! `userinit.exe` runs UNELEVATED and cannot directly launch a `requireAdministrator` `.exe` from
//! `Winlogon\Shell` (failing with ERROR_ELEVATION_REQUIRED 740 and falling back to `explorer.exe`).
//!
//! SOLUTION (100% brick-proof, ZERO Explorer desktop flash, ZERO UAC prompt):
//! 1. Registers an elevated Scheduled Task (`PrimeStationConsoleBoot`, `/RL HIGHEST`).
//! 2. Writes a tiny silent `%LOCALAPPDATA%\PrimeStation\console_shell.vbs` wrapper launched via
//!    `wscript.exe //B` from `Winlogon\Shell` (runs unelevated cleanly!).
//! 3. At Windows logon, `console_shell.vbs` verifies `PrimeStation.exe` exists (if uninstalled,
//!    immediately starts `explorer.exe` so the PC can NEVER be locked out!), otherwise runs
//!    `schtasks.exe /Run /TN "PrimeStationConsoleBoot"` silently — booting straight into
//!    fullscreen PrimeStation WITHOUT ever loading `explorer.exe` Desktop or Taskbar!

#[cfg(target_os = "windows")]
const CONSOLE_TASK_NAME: &str = "PrimeStationConsoleBoot";

#[cfg(target_os = "windows")]
fn console_shell_vbs_path() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("PrimeStation")
        .join("console_shell.vbs")
}

/// Applies or removes Windows 10/11 True Console Boot cleanly.
pub fn set_true_console_boot(enabled: bool) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE};
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let (hkcu_winlogon, _) = hkcu
            .create_subkey(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon")
            .map_err(|e| format!("HKCU Winlogon access failed: {e}"))?;

        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let exe_str = exe.to_string_lossy().to_string();

            // 1. Register elevated Scheduled Task so PrimeStation boots as Admin with ZERO UAC prompt!
            let tr = format!("\"{}\" --console-boot", exe_str);
            let st = std::process::Command::new("schtasks")
                .args([
                    "/Create",
                    "/TN",
                    CONSOLE_TASK_NAME,
                    "/TR",
                    &tr,
                    "/SC",
                    "ONCE",
                    "/SD",
                    "01/01/2099",
                    "/ST",
                    "00:00",
                    "/RL",
                    "HIGHEST",
                    "/F",
                ])
                .creation_flags(0x0800_0000)
                .status()
                .map_err(|e| format!("Failed to register elevated boot task: {e}"))?;
            if !st.success() {
                return Err("Admin privileges are required to register True Console Boot task.".into());
            }

            // 2. Write brick-proof silent VBScript shell wrapper (if PrimeStation.exe is ever removed,
            //    automatically falls back to `explorer.exe` so Windows desktop always opens safely!)
            let vbs_path = console_shell_vbs_path();
            if let Some(parent) = vbs_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let escaped_exe = exe_str.replace('"', "\"\"");
            let vbs_content = format!(
                "Set fso = CreateObject(\"Scripting.FileSystemObject\")\r\n\
                 Set sh = CreateObject(\"WScript.Shell\")\r\n\
                 If Not fso.FileExists(\"{}\") Then\r\n\
                   sh.Run \"explorer.exe\", 1, False\r\n\
                 Else\r\n\
                   rc = sh.Run(\"schtasks.exe /Run /TN \"\"{}\"\"\", 0, True)\r\n\
                   If rc <> 0 Then sh.Run \"explorer.exe\", 1, False\r\n\
                 End If\r\n",
                escaped_exe, CONSOLE_TASK_NAME
            );
            std::fs::write(&vbs_path, vbs_content)
                .map_err(|e| format!("Failed to write console_shell.vbs: {e}"))?;

            let shell_cmd = format!("wscript.exe //B \"{}\"", vbs_path.to_string_lossy());

            // 3. Configure BOTH HKLM Winlogon\Shell AND per-user HKCU Winlogon\Shell so Windows 11
            //    skips explorer.exe completely at logon and boots straight into PrimeStation!
            let (hklm_winlogon, _) = hklm
                .create_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon")
                .map_err(|e| format!("Admin rights required for Winlogon Shell: {e}"))?;
            hklm_winlogon
                .set_value("Shell", &shell_cmd)
                .map_err(|e| format!("Failed to set HKLM Winlogon Shell: {e}"))?;
            let _ = hkcu_winlogon.set_value("Shell", &shell_cmd);

            // Disable duplicate HKCU\Run autostart so Windows doesn't try to double-launch
            if let Ok(run_key) = hkcu.open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                KEY_WRITE,
            ) {
                let _ = run_key.delete_value("PrimeStation");
            }

            crate::logger::info(
                "console_boot",
                &format!("Enabled True Console Boot (Shell={})", shell_cmd),
            );
            Ok(true)
        } else {
            // Restore standard Windows Explorer shell cleanly across HKLM, HKCU, IniFileMapping & Task Scheduler!
            if let Ok(hklm_winlogon) = hklm.open_subkey_with_flags(
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon",
                KEY_WRITE,
            ) {
                let _ = hklm_winlogon.set_value("Shell", &"explorer.exe");
            }
            let _ = hkcu_winlogon.delete_value("Shell");
            if let Ok(ini_boot) = hklm.open_subkey_with_flags(
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\IniFileMapping\system.ini\boot",
                KEY_WRITE,
            ) {
                let _ = ini_boot.set_value(
                    "Shell",
                    &r"SYS:Microsoft\Windows NT\CurrentVersion\Winlogon",
                );
            }
            let _ = std::process::Command::new("schtasks")
                .args(["/Delete", "/TN", CONSOLE_TASK_NAME, "/F"])
                .creation_flags(0x0800_0000)
                .status();
            let _ = std::fs::remove_file(console_shell_vbs_path());

            crate::logger::info(
                "console_boot",
                "Disabled True Console Boot (restored Windows Explorer shell)",
            );
            Ok(false)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(enabled)
    }
}

/// Checks whether True Console Boot is actively configured in Windows Winlogon\Shell!
pub fn is_true_console_boot_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_LOCAL_MACHINE;
        use winreg::RegKey;

        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        hklm.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon")
            .and_then(|k| k.get_value::<String, _>("Shell"))
            .map(|v| {
                let l = v.to_lowercase();
                l.contains("console_shell.vbs") || l.contains("primestation")
            })
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Starts `explorer.exe` when exiting to the Windows Desktop from True Console Boot mode!
pub fn launch_windows_desktop() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .spawn()
            .map_err(|e| format!("Failed to start Windows Explorer: {e}"))?;
        crate::logger::info("console_boot", "Launched Windows Explorer desktop shell");
    }
    Ok(())
}
