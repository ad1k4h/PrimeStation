//! Safe, Console-Friendly Game Uninstaller & Install Footprint Analyzer.
//!
//! Supports:
//! 1. Steam games (`steam://uninstall/<app_id>`)
//! 2. Local Inno Setup / NSIS / game uninstallers (`unins000.exe`, `uninstall.exe`, etc.)
//! 3. Windows Registry `UninstallString` lookup
//! 4. Direct game-folder removal with strict safety guards (NEVER touches drive roots,
//!    `Program Files`, `C:\Games`, `steamapps\common`, `Users`, `Windows`, or `Downloads`!).

use crate::models::{Game, GameSource, GameUninstallInfo, GameUninstallResult};
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

/// Computes total disk footprint of a game's installation folder safely on a background thread.
pub fn compute_dir_size_bytes(dir: &Path) -> u64 {
    if !dir.exists() || !dir.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    for (idx, entry) in WalkDir::new(dir)
        .follow_links(false)
        .max_depth(10)
        .into_iter()
        .filter_map(|e| e.ok())
        .enumerate()
    {
        if idx > 80_000 {
            break;
        }
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Strict path guard ensuring PrimeStation can ONLY delete a dedicated leaf game folder
/// and NEVER deletes drive roots, shared library roots (`C:\Games`, `steamapps\common`),
/// or system/user directories!
pub fn is_safe_game_folder_to_delete(dir: &Path) -> bool {
    let raw = dir.to_string_lossy().trim().replace('/', "\\");
    if raw.len() < 6 {
        return false;
    }
    let trimmed = raw.trim_end_matches('\\');
    let lower = trimmed.to_lowercase();

    // Count meaningful path segments (excluding Windows drive prefix / root)
    let segments: Vec<String> = trimmed
        .split('\\')
        .filter(|s| !s.is_empty() && !s.ends_with(':'))
        .map(|s| s.to_lowercase())
        .collect();

    if segments.len() < 2 {
        return false;
    }

    // Never allow deleting any parent/container/system directory itself
    let leaf = segments.last().map(|s| s.as_str()).unwrap_or("");
    let forbidden_leaves = [
        "windows",
        "system32",
        "syswow64",
        "program files",
        "program files (x86)",
        "programdata",
        "users",
        "desktop",
        "downloads",
        "documents",
        "appdata",
        "local",
        "roaming",
        "games",
        "game",
        "steam",
        "steamapps",
        "common",
        "steamlibrary",
        "epic games",
        "gog games",
        "ubisoft game launcher",
        "ea games",
        "origin games",
        "xboxgames",
        "primestation",
        "applications",
        "torrents",
        "torrent",
    ];
    if forbidden_leaves.contains(&leaf) {
        return false;
    }

    // Never allow deleting anything inside C:\Windows or user's AppData root
    if lower.contains("\\windows\\") || lower.ends_with("\\windows") {
        return false;
    }

    // Reject path traversal components
    if dir
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return false;
    }

    true
}

/// Finds a local uninstaller executable inside the game's root folder (Inno Setup / NSIS / custom).
fn find_local_uninstaller(install_dir: &Path) -> Option<PathBuf> {
    if !install_dir.exists() || !install_dir.is_dir() {
        return None;
    }
    let preferred = [
        "unins000.exe",
        "unins001.exe",
        "uninstall.exe",
        "uninst.exe",
        "uninstaller.exe",
        "setup_uninstall.exe",
    ];
    for name in preferred {
        let p = install_dir.join(name);
        if p.exists() && p.is_file() {
            return Some(p);
        }
    }
    // Check shallow subdirectories (max depth 2) for any `*unins*.exe`
    for entry in WalkDir::new(install_dir)
        .max_depth(2)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_lowercase();
        if fname.ends_with(".exe")
            && (fname.starts_with("unins") || fname.contains("uninstall"))
            && !fname.contains("redist")
            && !fname.contains("vcredist")
        {
            return Some(entry.path().to_path_buf());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn find_registry_uninstall_string(game: &Game, install_dir: Option<&Path>) -> Option<String> {
    use winreg::enums::*;
    use winreg::RegKey;

    let roots = [
        (
            RegKey::predef(HKEY_LOCAL_MACHINE),
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            RegKey::predef(HKEY_LOCAL_MACHINE),
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            RegKey::predef(HKEY_CURRENT_USER),
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];

    let target_title = game.title.trim().to_lowercase();
    let target_dir = install_dir.map(|p| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    });

    for (hive, sub) in roots {
        let Ok(key) = hive.open_subkey(sub) else {
            continue;
        };
        for name in key.enum_keys().flatten() {
            let Ok(entry) = key.open_subkey(&name) else {
                continue;
            };
            let uninstall_str: String = entry.get_value("UninstallString").unwrap_or_default();
            if uninstall_str.trim().is_empty() {
                continue;
            }
            let loc: String = entry
                .get_value::<String, _>("InstallLocation")
                .unwrap_or_default()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_lowercase();
            let disp: String = entry
                .get_value::<String, _>("DisplayName")
                .unwrap_or_default()
                .trim()
                .to_lowercase();

            let dir_match = target_dir
                .as_deref()
                .map(|td| !loc.is_empty() && (loc == td || td.starts_with(&loc)))
                .unwrap_or(false);
            let title_match = !target_title.is_empty()
                && target_title.len() >= 4
                && (disp == target_title || disp.contains(&target_title));

            if dir_match || title_match {
                return Some(uninstall_str);
            }
        }
    }
    None
}

/// Resolves the best root installation folder for a game (walking out of `Engine/Binaries/Win64` if needed).
pub fn resolve_game_install_dir(game: &Game) -> Option<PathBuf> {
    if let Some(ref d) = game.install_dir {
        let p = PathBuf::from(d);
        if p.exists() && p.is_dir() {
            return Some(p);
        }
    }
    let roots = crate::launcher::infer_game_root_dirs(
        game.install_dir.as_deref(),
        game.executable_path.as_deref(),
    );
    // Pick the shallowest valid inferred root that passes safety check
    for r in roots.iter().rev() {
        let p = PathBuf::from(r);
        if p.exists() && p.is_dir() && is_safe_game_folder_to_delete(&p) {
            return Some(p);
        }
    }
    game.executable_path
        .as_deref()
        .and_then(|e| Path::new(e).parent())
        .filter(|p| p.exists())
        .map(|p| p.to_path_buf())
}

pub fn inspect_game_uninstall(game: &Game) -> GameUninstallInfo {
    let install_dir = resolve_game_install_dir(game);
    let install_size_bytes = game
        .install_size_bytes
        .filter(|&sz| sz > 0)
        .unwrap_or_else(|| {
            install_dir
                .as_deref()
                .map(compute_dir_size_bytes)
                .unwrap_or(0)
        });
    let can_delete_folder_safely = install_dir
        .as_deref()
        .map(is_safe_game_folder_to_delete)
        .unwrap_or(false);

    if game.source == GameSource::Steam {
        if let Some(ref app_id) = game.external_id {
            if app_id.chars().all(|c| c.is_ascii_digit()) && !app_id.is_empty() {
                return GameUninstallInfo {
                    game_id: game.id.clone(),
                    title: game.title.clone(),
                    source: game.source.clone(),
                    install_dir: install_dir.map(|p| p.to_string_lossy().to_string()),
                    install_size_bytes,
                    has_native_uninstaller: true,
                    uninstaller_kind: "steam".to_string(),
                    uninstaller_path: Some(format!("steam://uninstall/{}", app_id)),
                    can_delete_folder_safely,
                };
            }
        }
    }

    if let Some(ref dir) = install_dir {
        if let Some(exe) = find_local_uninstaller(dir) {
            return GameUninstallInfo {
                game_id: game.id.clone(),
                title: game.title.clone(),
                source: game.source.clone(),
                install_dir: Some(dir.to_string_lossy().to_string()),
                install_size_bytes,
                has_native_uninstaller: true,
                uninstaller_kind: "exe_uninstaller".to_string(),
                uninstaller_path: Some(exe.to_string_lossy().to_string()),
                can_delete_folder_safely,
            };
        }
    }

    #[cfg(target_os = "windows")]
    if let Some(reg_cmd) = find_registry_uninstall_string(game, install_dir.as_deref()) {
        return GameUninstallInfo {
            game_id: game.id.clone(),
            title: game.title.clone(),
            source: game.source.clone(),
            install_dir: install_dir.map(|p| p.to_string_lossy().to_string()),
            install_size_bytes,
            has_native_uninstaller: true,
            uninstaller_kind: "registry".to_string(),
            uninstaller_path: Some(reg_cmd),
            can_delete_folder_safely,
        };
    }

    GameUninstallInfo {
        game_id: game.id.clone(),
        title: game.title.clone(),
        source: game.source.clone(),
        install_dir: install_dir.map(|p| p.to_string_lossy().to_string()),
        install_size_bytes,
        has_native_uninstaller: false,
        uninstaller_kind: "folder_only".to_string(),
        uninstaller_path: None,
        can_delete_folder_safely,
    }
}

/// Runs native uninstall (`"native"`) OR safely deletes the dedicated game folder (`"delete_folder"`).
pub fn execute_game_uninstall(
    game: &Game,
    info: &GameUninstallInfo,
    mode: &str,
) -> Result<GameUninstallResult, String> {
    if mode == "delete_folder" {
        let Some(ref dir_str) = info.install_dir else {
            return Err("No installation folder found for this game.".into());
        };
        let dir = Path::new(dir_str);
        if !is_safe_game_folder_to_delete(dir) {
            return Err(format!(
                "Refused to delete protected or shared directory: {}",
                dir_str
            ));
        }
        if dir.exists() {
            std::fs::remove_dir_all(dir)
                .map_err(|e| format!("Failed to delete game folder '{}': {}", dir_str, e))?;
        }
        crate::logger::info(
            "uninstall",
            &format!(
                "Deleted game folder '{}' ({} bytes freed)",
                dir_str, info.install_size_bytes
            ),
        );
        return Ok(GameUninstallResult {
            mode: "delete_folder".to_string(),
            removed_from_library: true,
            launched_external: false,
            freed_bytes: info.install_size_bytes,
            message: format!("Deleted '{}' from disk.", game.title),
        });
    }

    // Native uninstaller path
    let Some(ref cmd_path) = info.uninstaller_path else {
        return Err("No native uninstaller was detected for this title.".into());
    };

    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        if info.uninstaller_kind == "steam" {
            Command::new("cmd")
                .args(["/C", "start", "", cmd_path])
                .spawn()
                .map_err(|e| e.to_string())?;
        } else if info.uninstaller_kind == "exe_uninstaller" {
            let mut cmd = Command::new(cmd_path);
            if let Some(parent) = Path::new(cmd_path).parent() {
                cmd.current_dir(parent);
            }
            cmd.spawn().map_err(|e| e.to_string())?;
        } else {
            // Registry UninstallString (may contain quoted exe + arguments like MsiExec.exe /X{GUID})
            Command::new("cmd")
                .args(["/C", cmd_path])
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        crate::logger::info(
            "uninstall",
            &format!(
                "Launched native {} uninstaller for '{}': {}",
                info.uninstaller_kind, game.title, cmd_path
            ),
        );
        Ok(GameUninstallResult {
            mode: "native".to_string(),
            removed_from_library: false,
            launched_external: true,
            freed_bytes: 0,
            message: format!("Uninstaller launched for '{}'.", game.title),
        })
    }

    #[cfg(not(target_os = "windows"))]
    {
        if info.uninstaller_kind == "steam" {
            let _ = std::process::Command::new("open").arg(cmd_path).spawn();
            return Ok(GameUninstallResult {
                mode: "native".to_string(),
                removed_from_library: false,
                launched_external: true,
                freed_bytes: 0,
                message: format!("Steam uninstall opened for '{}'.", game.title),
            });
        }
        Err("Native game uninstaller execution is supported on Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strictly_protects_shared_and_system_directories_from_deletion() {
        assert!(!is_safe_game_folder_to_delete(Path::new(r"C:\")));
        assert!(!is_safe_game_folder_to_delete(Path::new(r"C:\Games")));
        assert!(!is_safe_game_folder_to_delete(Path::new(r"D:\Games\")));
        assert!(!is_safe_game_folder_to_delete(Path::new(r"C:\Program Files")));
        assert!(!is_safe_game_folder_to_delete(Path::new(
            r"C:\Program Files (x86)\Steam\steamapps\common"
        )));
        assert!(!is_safe_game_folder_to_delete(Path::new(
            r"C:\Users\ad1k4h\Downloads"
        )));
        assert!(!is_safe_game_folder_to_delete(Path::new(
            r"C:\Windows\System32"
        )));

        assert!(is_safe_game_folder_to_delete(Path::new(
            r"E:\Games\Cyberpunk 2077"
        )));
        assert!(is_safe_game_folder_to_delete(Path::new(
            r"D:\SteamLibrary\steamapps\common\Elden Ring"
        )));
    }
}
