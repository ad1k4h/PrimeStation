//! Safe per-user Windows Shell Replacement ("True Console Boot") helper.
//!
//! On Windows 10 & Windows 11, `userinit.exe` ONLY honors
//! `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Shell` when
//! `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\IniFileMapping\system.ini\boot\Shell`
//! is set to `USR:Software\Microsoft\Windows NT\CurrentVersion\Winlogon`!
//! (Other Windows accounts still fall back safely to HKLM `explorer.exe`!)

/// Applies or removes the per-user True Console Boot Windows logon shell override.
pub fn set_true_console_boot(enabled: bool) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE};
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let (hkcu_winlogon, _) = hkcu
            .create_subkey(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon")
            .map_err(|e| format!("HKCU Winlogon access failed: {e}"))?;

        if enabled {
            // 1. Enable per-user Shell override in IniFileMapping (requires Admin, which PrimeStation has!)
            let (ini_boot, _) = hklm
                .create_subkey(
                    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\IniFileMapping\system.ini\boot",
                )
                .map_err(|e| {
                    format!("Admin rights required to configure Windows IniFileMapping: {e}")
                })?;
            ini_boot
                .set_value(
                    "Shell",
                    &r"USR:Software\Microsoft\Windows NT\CurrentVersion\Winlogon",
                )
                .map_err(|e| format!("Failed to update IniFileMapping Shell: {e}"))?;

            // 2. Write this user's shell to PrimeStation.exe
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let shell_cmd = format!("\"{}\" --console-boot", exe.to_string_lossy());
            hkcu_winlogon
                .set_value("Shell", &shell_cmd)
                .map_err(|e| format!("Failed to set HKCU Winlogon Shell: {e}"))?;

            crate::logger::info(
                "console_boot",
                &format!("Enabled True Console Boot (IniFileMapping=USR, Shell={})", shell_cmd),
            );
            Ok(true)
        } else {
            // 1. Remove per-user HKCU Shell
            let _ = hkcu_winlogon.delete_value("Shell");
            let _ = hkcu
                .open_subkey_with_flags(
                    r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon",
                    KEY_WRITE,
                )
                .map(|k| k.delete_value("Shell"));

            // 2. Restore Windows default IniFileMapping -> SYS (explorer.exe)
            if let Ok(ini_boot) = hklm.open_subkey_with_flags(
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\IniFileMapping\system.ini\boot",
                KEY_WRITE,
            ) {
                let _ = ini_boot.set_value(
                    "Shell",
                    &r"SYS:Microsoft\Windows NT\CurrentVersion\Winlogon",
                );
            }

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

/// Checks whether True Console Boot is actively configured in BOTH HKCU Shell and IniFileMapping!
pub fn is_true_console_boot_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let has_hkcu = hkcu
            .open_subkey(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon")
            .and_then(|k| k.get_value::<String, _>("Shell"))
            .map(|v| v.to_lowercase().contains("primestation"))
            .unwrap_or(false);
        let has_ini = hklm
            .open_subkey(
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\IniFileMapping\system.ini\boot",
            )
            .and_then(|k| k.get_value::<String, _>("Shell"))
            .map(|v| v.to_uppercase().starts_with("USR:"))
            .unwrap_or(false);
        has_hkcu && has_ini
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
