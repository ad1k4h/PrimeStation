//! Safe Windows Shell Cleanup Helper (True Console Boot feature has been removed).
//!
//! Never modifies Windows `Winlogon\Shell` to replace Explorer; only restores standard
//! `explorer.exe` if a previous build left any shell override behind!

#[cfg(target_os = "windows")]
const CONSOLE_TASK_NAME: &str = "PrimeStationConsoleBoot";

#[cfg(target_os = "windows")]
fn console_shell_vbs_path() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("PrimeStation")
        .join("console_shell.vbs")
}

/// Restores default Windows `explorer.exe` shell cleanly if any legacy True Console Boot
/// registry key or scheduled task was previously created.
pub fn restore_windows_explorer_shell() {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE};
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

        if let Ok(hklm_winlogon) = hklm.open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon",
            KEY_WRITE,
        ) {
            let cur: String = hklm_winlogon.get_value("Shell").unwrap_or_default();
            if cur.to_lowercase().contains("primestation")
                || cur.to_lowercase().contains("console_shell.vbs")
            {
                let _ = hklm_winlogon.set_value("Shell", &"explorer.exe");
            }
        }
        if let Ok(hkcu_winlogon) = hkcu.open_subkey_with_flags(
            r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon",
            KEY_WRITE,
        ) {
            let _ = hkcu_winlogon.delete_value("Shell");
        }
        if let Ok(ini_boot) = hklm.open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\IniFileMapping\system.ini\boot",
            KEY_WRITE,
        ) {
            let cur: String = ini_boot.get_value("Shell").unwrap_or_default();
            if cur.to_uppercase().starts_with("USR:") {
                let _ = ini_boot.set_value(
                    "Shell",
                    &r"SYS:Microsoft\Windows NT\CurrentVersion\Winlogon",
                );
            }
        }
        let _ = std::process::Command::new("schtasks")
            .args(["/Delete", "/TN", CONSOLE_TASK_NAME, "/F"])
            .creation_flags(0x0800_0000)
            .status();
        let _ = std::fs::remove_file(console_shell_vbs_path());
    }
}

/// True Console Boot is permanently disabled; always restores standard Windows Explorer shell.
pub fn set_true_console_boot(_enabled: bool) -> Result<bool, String> {
    restore_windows_explorer_shell();
    Ok(false)
}

pub fn is_true_console_boot_enabled() -> bool {
    false
}

pub fn launch_windows_desktop() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe").spawn();
    }
    Ok(())
}
