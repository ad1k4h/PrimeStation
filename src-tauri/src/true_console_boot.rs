//! Safe per-user Windows Shell Replacement ("True Console Boot") helper.
//!
//! Writes ONLY to `HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon\Shell`
//! (never touches system-wide HKLM!), so other Windows users and Safe Mode remain 100% untouched.
//! Also provides `launch_windows_desktop()` so the user can return to `explorer.exe` at any time.

/// Applies or removes the per-user True Console Boot Windows logon shell override.
pub fn set_true_console_boot(enabled: bool) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon")
            .map_err(|e| format!("Registry access failed: {e}"))?;

        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let shell_cmd = format!("\"{}\" --console-boot", exe.to_string_lossy());
            key.set_value("Shell", &shell_cmd)
                .map_err(|e| format!("Failed to set Winlogon Shell: {e}"))?;
            crate::logger::info("console_boot", &format!("Enabled True Console Boot: {}", shell_cmd));
            Ok(true)
        } else {
            // Removing HKCU Shell cleanly restores Windows' default HKLM `explorer.exe` shell!
            let _ = key.delete_value("Shell");
            let _ = hkcu
                .open_subkey_with_flags(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon", KEY_WRITE)
                .map(|k| k.delete_value("Shell"));
            crate::logger::info("console_boot", "Disabled True Console Boot (restored Windows Explorer shell)");
            Ok(false)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(enabled)
    }
}

/// Checks whether True Console Boot is currently active in the Windows per-user registry.
pub fn is_true_console_boot_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon") {
            if let Ok(val) = key.get_value::<String, _>("Shell") {
                return val.to_lowercase().contains("primestation");
            }
        }
        false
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
