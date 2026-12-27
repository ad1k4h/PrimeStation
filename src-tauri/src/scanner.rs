use crate::models::{ExcludedGame, Game, GameSource, ScanSummary};
use chrono::Utc;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

static RE_STEAM_KV: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#""([^"]+)"\s+"([^"]*)""#).unwrap());
static RE_VERSION: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?:^|[\s._-])v\d+(?:[\s._]\d+)*(?:$|[\s._-])").unwrap());
static RE_RELEASE_TAGS: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)(\b(build[\s._-]?\d+|repack|fitgirl|dodi|elamigos|codex|rune|empress|flt|tenoke|plaza|skidrow|cpy|gog|portable|multi\d*|win64|win32|x64|x86|shipping|rwdi|dx11|dx12|vulkan|retail|deluxe|ultimate|goty|complete|definitive|director'?s?\s*cut|edition|crackfix|update|dlc)\b|\[[^\]]*\]|\([^\)]*\))",
    )
    .unwrap()
});
static RE_SPACES: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());

const IGNORED_EXE_SUBSTRINGS: &[&str] = &[
    "unins",
    "uninstall",
    "setup",
    "install",
    "redist",
    "vcredist",
    "vc_redist",
    "dxsetup",
    "directx",
    "dotnet",
    "physx",
    "openal",
    "crashreport",
    "crashhandler",
    "crashpad",
    "unitycrashhandler",
    "unrealcefsubprocess",
    "cefsubprocess",
    "webview2",
    "easyanticheat",
    "battleye",
    "beservice",
    "eac_",
    "ue4prereq",
    "ueprereq",
    "prereq",
    "quicksfv",
    "hashcheck",
    "md5",
    "sfv",
    "updater",
    "patcher",
    "bugsplat",
    "bsreport",
    "dump",
    "helper",
    "diagnostic",
    "benchmark_helper",
    "supporttool",
    "activation",
    "cleanup",
    "vanguard",
    "socialclub",
    "rockstarservice",
    "ubisoftconnectinstaller",
    "epicwebhelper",
    "eosoverlay",
    "steamservice",
    "goggalaxy",
    "7z",
    "rar",
    "node.exe",
    "python",
    "ffmpeg",
    "ffprobe",
    "transmission-daemon",
    "primestation",
];

const IGNORED_STEAM_NAMES: &[&str] = &[
    "steamworks common redistributables",
    "proton ",
    "steam linux runtime",
    "steamvr",
    "wallpaper engine",
    "soundtrack",
    "dedicated server",
    "sdk",
];

pub fn clean_game_title(raw: &str) -> String {
    let mut s = raw
        .trim()
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .trim_end_matches(".app")
        .to_string();

    // Strip semantic version tokens and scene/engine tags BEFORE CamelCase splitting (so FitGirl/Win64 match!)
    s = RE_VERSION.replace_all(&s, " ").to_string();
    s = s.replace(['_', '.'], " ");
    s = RE_RELEASE_TAGS.replace_all(&s, " ").to_string();
    s = s.replace(['-', '–', '—'], " ");

    // Insert space in CamelCase like "GhostOfTsushima" -> "Ghost Of Tsushima"
    let mut camel_fixed = String::with_capacity(s.len() + 8);
    let chars: Vec<char> = s.chars().collect();
    for i in 0..chars.len() {
        let c = chars[i];
        if i > 0
            && c.is_uppercase()
            && chars[i - 1].is_lowercase()
            && !camel_fixed.ends_with(' ')
        {
            camel_fixed.push(' ');
        }
        camel_fixed.push(c);
    }
    s = RE_SPACES.replace_all(&camel_fixed, " ").trim().to_string();

    if s.is_empty() {
        return raw
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE")
            .trim()
            .to_string();
    }

    // Nice title-case if string is all lowercase
    if s.chars().all(|c| !c.is_uppercase()) {
        s = s
            .split_whitespace()
            .map(|word| {
                let mut ch = word.chars();
                match ch.next() {
                    Some(first) => first.to_uppercase().collect::<String>() + ch.as_str(),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
    }

    s
}

fn is_ignored_exe(path: &Path) -> bool {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    if file_name.is_empty() {
        return true;
    }
    let full_lower = path.to_string_lossy().to_lowercase();
    if full_lower.contains("_commonredist")
        || full_lower.contains("\\redist\\")
        || full_lower.contains("/redist/")
        || full_lower.contains("node_modules")
        || full_lower.contains("\\windows\\")
    {
        return true;
    }
    IGNORED_EXE_SUBSTRINGS
        .iter()
        .any(|needle| file_name.contains(needle))
}

pub fn make_game_entry(
    title: String,
    source: GameSource,
    external_id: Option<String>,
    executable_path: Option<String>,
    install_dir: Option<String>,
    launch_uri: Option<String>,
) -> Game {
    let sort_title = title.to_lowercase();
    Game {
        id: Uuid::new_v4().to_string(),
        title,
        sort_title,
        source,
        external_id,
        executable_path,
        install_dir,
        launch_uri,
        launch_args: String::new(),
        run_as_admin: false,
        cover_path: None,
        hero_path: None,
        logo_path: None,
        tile_path: None,
        install_size_bytes: None,
        screenshots: Vec::new(),
        videos: Vec::new(),
        description_en: String::new(),
        description_hu: String::new(),
        short_description_en: String::new(),
        short_description_hu: String::new(),
        developer: String::new(),
        publisher: String::new(),
        release_date: String::new(),
        genres: Vec::new(),
        metacritic: None,
        accent_color: "#0070d1".to_string(),
        playtime_minutes: 0,
        last_played: None,
        added_at: Utc::now().to_rfc3339(),
        favorite: false,
        hidden: false,
        metadata_fetched: false,
        metadata_uncertain: false,
        controller_support: "both".to_string(),
        perf_history: Vec::new(),
        detected_tech: Vec::new(),
        graphics_api: None,
    }
}

pub fn is_game_excluded(candidate: &Game, excluded: &[ExcludedGame]) -> bool {
    excluded.iter().any(|ex| {
        if let (Some(a), Some(b)) = (&ex.external_id, &candidate.external_id) {
            if ex.source == candidate.source && a == b {
                return true;
            }
        }
        if let (Some(a), Some(b)) = (&ex.executable_path, &candidate.executable_path) {
            if normalize_path_key(a) == normalize_path_key(b) {
                return true;
            }
        }
        if let (Some(a), Some(b)) = (&ex.install_dir, &candidate.install_dir) {
            if normalize_path_key(a) == normalize_path_key(b) {
                return true;
            }
        }
        ex.source == candidate.source && ex.title.to_lowercase() == candidate.sort_title
    })
}

/// Returns true if the volume/drive root of `path` is currently mounted & reachable.
/// Protects games installed on an temporarily unplugged external USB SSD while STILL removing
/// uninstalled games on every mounted drive (`C:\`, `D:\`, `E:\`, `F:\`, `/`, etc.)!
fn path_volume_is_mounted(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let root = format!("{}:\\", (bytes[0] as char).to_ascii_uppercase());
        return Path::new(&root).exists();
    }
    if s.starts_with('/') {
        return Path::new("/").exists();
    }
    true
}

/// Checks whether a game entry's local executable / install folder still exists on disk.
pub fn game_still_installed_on_disk(game: &Game) -> bool {
    if let Some(ref exe) = game.executable_path {
        let trimmed = exe.trim();
        if !trimmed.is_empty() {
            let p = Path::new(trimmed);
            if path_volume_is_mounted(p) {
                return p.exists();
            }
            return true;
        }
    }
    if let Some(ref dir) = game.install_dir {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            let p = Path::new(trimmed);
            if path_volume_is_mounted(p) {
                return p.exists();
            }
            return true;
        }
    }
    // Protocol-only store entries (no local path) are kept unless removed by store scan
    true
}

/// Removes any games from `games` whose `.exe` (or install directory) was deleted/uninstalled from disk.
/// Returns the number of pruned ghost entries.
pub fn prune_missing_games(games: &mut Vec<Game>) -> usize {
    let before = games.len();
    games.retain(|g| {
        let keep = game_still_installed_on_disk(g);
        if !keep {
            crate::logger::info(
                "scanner",
                &format!(
                    "Auto-removed uninstalled/deleted game '{}' (missing: {:?})",
                    g.title,
                    g.executable_path.as_deref().or(g.install_dir.as_deref())
                ),
            );
        }
        keep
    });
    before.saturating_sub(games.len())
}

pub fn scan_all_games(
    existing: &mut Vec<Game>,
    custom_folders: &[String],
    excluded: &[ExcludedGame],
) -> ScanSummary {
    // 0. Immediately prune any previously saved games whose .exe / folder was deleted from disk!
    prune_missing_games(existing);

    let mut discovered: Vec<Game> = Vec::new();

    // 1. Steam
    discovered.extend(scan_steam());
    // 2. Epic Games
    discovered.extend(scan_epic());
    // 3. GOG Galaxy
    discovered.extend(scan_gog());
    // 4. Xbox / Game Pass
    discovered.extend(scan_xbox());
    // 5. Ubisoft & EA
    discovered.extend(scan_ubisoft_and_ea());

    // Build set of already-claimed install dirs so standalone scanner doesn't duplicate Steam/Epic games
    let mut known_dirs: HashSet<String> = HashSet::new();
    for g in existing.iter().chain(discovered.iter()) {
        if let Some(dir) = &g.install_dir {
            known_dirs.insert(normalize_path_key(dir));
        }
        if let Some(exe) = &g.executable_path {
            known_dirs.insert(normalize_path_key(exe));
        }
    }

    // 6. Standalone / Platform-Independent / Cracked / Retro Folders
    for folder in custom_folders {
        let path = PathBuf::from(folder);
        if path.exists() && path.is_dir() {
            discovered.extend(scan_standalone_folder(&path, &known_dirs));
        }
    }

    // Merge into existing library cleanly without duplicates, deleted/ghost entries, excluded games, or losing user edits/playtime
    let mut newly_added = 0usize;
    for candidate in discovered {
        if is_game_excluded(&candidate, excluded) {
            continue;
        }
        // Never re-import a leftover Steam .acf / registry ghost whose executable or folder no longer exists!
        if !game_still_installed_on_disk(&candidate) {
            continue;
        }
        let already_exists = existing.iter().any(|g| {
            if let (Some(a), Some(b)) = (&g.external_id, &candidate.external_id) {
                if g.source == candidate.source && a == b {
                    return true;
                }
            }
            if let (Some(a), Some(b)) = (&g.executable_path, &candidate.executable_path) {
                if normalize_path_key(a) == normalize_path_key(b) {
                    return true;
                }
            }
            if let (Some(a), Some(b)) = (&g.install_dir, &candidate.install_dir) {
                if normalize_path_key(a) == normalize_path_key(b) {
                    return true;
                }
            }
            g.sort_title == candidate.sort_title && g.source == candidate.source
        });

        if !already_exists {
            existing.push(candidate);
            newly_added += 1;
        }
    }

    // Sort: favorites first, then most recently played, then alphabetical
    existing.sort_by(|a, b| {
        b.favorite
            .cmp(&a.favorite)
            .then_with(|| b.last_played.cmp(&a.last_played))
            .then_with(|| a.sort_title.cmp(&b.sort_title))
    });

    ScanSummary {
        total_games: existing.iter().filter(|g| !g.hidden).count(),
        newly_added,
        steam_count: existing
            .iter()
            .filter(|g| g.source == GameSource::Steam && !g.hidden)
            .count(),
        epic_count: existing
            .iter()
            .filter(|g| g.source == GameSource::Epic && !g.hidden)
            .count(),
        gog_count: existing
            .iter()
            .filter(|g| g.source == GameSource::Gog && !g.hidden)
            .count(),
        xbox_count: existing
            .iter()
            .filter(|g| g.source == GameSource::Xbox && !g.hidden)
            .count(),
        standalone_count: existing
            .iter()
            .filter(|g| g.source == GameSource::Standalone && !g.hidden)
            .count(),
    }
}

#[allow(dead_code)]
pub fn scan_single_folder_into(existing: &mut Vec<Game>, folder: &Path) -> Vec<Game> {
    let mut known_dirs: HashSet<String> = HashSet::new();
    for g in existing.iter() {
        if let Some(dir) = &g.install_dir {
            known_dirs.insert(normalize_path_key(dir));
        }
        if let Some(exe) = &g.executable_path {
            known_dirs.insert(normalize_path_key(exe));
        }
    }
    let found = scan_standalone_folder(folder, &known_dirs);
    let mut added = Vec::new();
    for item in found {
        let dup = existing.iter().any(|g| {
            g.executable_path
                .as_ref()
                .map(|p| normalize_path_key(p))
                == item
                    .executable_path
                    .as_ref()
                    .map(|p| normalize_path_key(p))
        });
        if !dup {
            added.push(item.clone());
            existing.push(item);
        }
    }
    added
}

pub fn create_game_from_executable(exe_path: &Path, custom_title: Option<String>) -> Game {
    let install_dir = exe_path
        .parent()
        .map(|p| p.to_string_lossy().to_string());
    let inferred = infer_title_from_exe(exe_path);
    let title = custom_title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(inferred);

    make_game_entry(
        title,
        GameSource::Standalone,
        None,
        Some(exe_path.to_string_lossy().to_string()),
        install_dir,
        None,
    )
}

fn normalize_path_key(p: &str) -> String {
    p.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn infer_title_from_exe(exe_path: &Path) -> String {
    let stem = exe_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown Game");
    let stem_lower = stem.to_lowercase();

    // If exe has a generic name (game.exe, launcher.exe, start.exe, *-Win64-Shipping.exe), inspect parent directory
    let generic_names = [
        "game",
        "launcher",
        "start",
        "play",
        "client",
        "main",
        "app",
        "bin",
    ];
    let is_shipping = stem_lower.ends_with("-win64-shipping");

    if is_shipping {
        let stripped = stem
            .trim_end_matches("-Win64-Shipping")
            .trim_end_matches("-win64-shipping");
        let cleaned = clean_game_title(stripped);
        if cleaned.len() >= 3 {
            return cleaned;
        }
    }

    if generic_names.contains(&stem_lower.as_str()) || stem.len() <= 3 {
        if let Some(parent) = exe_path.parent() {
            let parent_name = parent.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(
                parent_name.to_lowercase().as_str(),
                "bin" | "binaries" | "win64" | "win32" | "x64" | "release"
            ) {
                if let Some(grandparent) = parent.parent().and_then(|p| p.parent()) {
                    if let Some(gp_name) = grandparent.file_name().and_then(|n| n.to_str()) {
                        return clean_game_title(gp_name);
                    }
                }
            }
            if !parent_name.is_empty() {
                return clean_game_title(parent_name);
            }
        }
    }

    clean_game_title(stem)
}

// =========================================================================
// 1. STEAM SCANNER
// =========================================================================
fn find_steam_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        if let Ok(hkcu) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
            if let Ok(p) = hkcu.get_value::<String, _>("SteamPath") {
                roots.push(PathBuf::from(p));
            }
        }
        if let Ok(hklm) =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\WOW6432Node\\Valve\\Steam")
        {
            if let Ok(p) = hklm.get_value::<String, _>("InstallPath") {
                roots.push(PathBuf::from(p));
            }
        }
        for fallback in [
            "C:\\Program Files (x86)\\Steam",
            "C:\\Program Files\\Steam",
            "D:\\Steam",
            "E:\\Steam",
        ] {
            let pb = PathBuf::from(fallback);
            if pb.exists() {
                roots.push(pb);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            let mac_steam = home.join("Library/Application Support/Steam");
            if mac_steam.exists() {
                roots.push(mac_steam);
            }
        }
    }

    // Parse libraryfolders.vdf to discover secondary Steam libraries on other drives
    let mut all_libraries: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for root in roots {
        let key = normalize_path_key(&root.to_string_lossy());
        if seen.insert(key) {
            all_libraries.push(root.clone());
        }
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(content) = fs::read_to_string(&vdf_path) {
            for cap in RE_STEAM_KV.captures_iter(&content) {
                if cap[1].eq_ignore_ascii_case("path") {
                    let lib_path = PathBuf::from(cap[2].replace("\\\\", "\\"));
                    let k = normalize_path_key(&lib_path.to_string_lossy());
                    if lib_path.exists() && seen.insert(k) {
                        all_libraries.push(lib_path);
                    }
                }
            }
        }
    }

    all_libraries
}

fn scan_steam() -> Vec<Game> {
    let mut games = Vec::new();
    for lib in find_steam_roots() {
        let steamapps = lib.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };

            let mut kv: HashMap<String, String> = HashMap::new();
            for cap in RE_STEAM_KV.captures_iter(&content) {
                kv.entry(cap[1].to_lowercase())
                    .or_insert_with(|| cap[2].to_string());
            }

            let Some(appid) = kv.get("appid").cloned() else {
                continue;
            };
            let Some(name) = kv.get("name").cloned() else {
                continue;
            };
            let lower_name = name.to_lowercase();
            if IGNORED_STEAM_NAMES.iter().any(|ig| lower_name.contains(ig)) {
                continue;
            }

            let install_dir = kv
                .get("installdir")
                .map(|d| steamapps.join("common").join(d))
                .filter(|p| p.exists());

            let exe_path = install_dir
                .as_ref()
                .and_then(|d| pick_primary_executable(d))
                .map(|p| p.to_string_lossy().to_string());

            let launch_uri = Some(format!("steam://rungameid/{}", appid));

            games.push(make_game_entry(
                name,
                GameSource::Steam,
                Some(appid),
                exe_path,
                install_dir.map(|p| p.to_string_lossy().to_string()),
                launch_uri,
            ));
        }
    }
    games
}

// =========================================================================
// 2. EPIC GAMES SCANNER
// =========================================================================
fn scan_epic() -> Vec<Game> {
    let mut games = Vec::new();
    let manifest_dir = PathBuf::from("C:\\ProgramData\\Epic\\EpicGamesLauncher\\Data\\Manifests");
    if !manifest_dir.exists() {
        return games;
    }

    if let Ok(entries) = fs::read_dir(manifest_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("item") {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            let Some(title) = val.get("DisplayName").and_then(|v| v.as_str()) else {
                continue;
            };
            let install_loc = val
                .get("InstallLocation")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let launch_exe = val
                .get("LaunchExecutable")
                .and_then(|v| v.as_str())
                .and_then(|rel| {
                    install_loc
                        .as_ref()
                        .map(|base| PathBuf::from(base).join(rel).to_string_lossy().to_string())
                });
            let app_name = val
                .get("AppName")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let launch_uri = app_name
                .as_ref()
                .map(|n| format!("com.epicgames.launcher://apps/{}?action=launch&silent=true", n));

            games.push(make_game_entry(
                title.to_string(),
                GameSource::Epic,
                app_name,
                launch_exe,
                install_loc,
                launch_uri,
            ));
        }
    }
    games
}

// =========================================================================
// 3. GOG GALAXY SCANNER
// =========================================================================
fn scan_gog() -> Vec<Game> {
    #[allow(unused_mut)]
    let mut games = Vec::new();

    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        if let Ok(gog_root) =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\WOW6432Node\\GOG.com\\Games")
        {
            for key_name in gog_root.enum_keys().flatten() {
                if let Ok(sub) = gog_root.open_subkey(&key_name) {
                    let title: String = sub.get_value("gameName").unwrap_or_default();
                    let exe: String = sub.get_value("exe").unwrap_or_default();
                    let path: String = sub.get_value("path").unwrap_or_default();
                    if !title.is_empty() && !exe.is_empty() && Path::new(&exe).exists() {
                        games.push(make_game_entry(
                            title,
                            GameSource::Gog,
                            Some(key_name),
                            Some(exe),
                            if path.is_empty() { None } else { Some(path) },
                            None,
                        ));
                    }
                }
            }
        }
    }

    games
}

// =========================================================================
// 4. XBOX / GAME PASS SCANNER
// =========================================================================
fn scan_xbox() -> Vec<Game> {
    #[allow(unused_mut)]
    let mut games = Vec::new();
    #[cfg(target_os = "windows")]
    {
        for drive in ["C", "D", "E", "F", "G"] {
            let root = PathBuf::from(format!("{}:\\XboxGames", drive));
            if !root.exists() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&root) {
                for entry in entries.flatten() {
                    let game_dir = entry.path();
                    if !game_dir.is_dir() {
                        continue;
                    }
                    let content_dir = game_dir.join("Content");
                    let search_dir = if content_dir.exists() {
                        content_dir
                    } else {
                        game_dir.clone()
                    };
                    if let Some(exe) = pick_primary_executable(&search_dir) {
                        let title = game_dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(clean_game_title)
                            .unwrap_or_else(|| infer_title_from_exe(&exe));
                        games.push(make_game_entry(
                            title,
                            GameSource::Xbox,
                            None,
                            Some(exe.to_string_lossy().to_string()),
                            Some(game_dir.to_string_lossy().to_string()),
                            None,
                        ));
                    }
                }
            }
        }
    }
    games
}

// =========================================================================
// 5. UBISOFT & EA SCANNER
// =========================================================================
fn scan_ubisoft_and_ea() -> Vec<Game> {
    #[allow(unused_mut)]
    let mut games = Vec::new();

    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        if let Ok(ubi_root) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey("SOFTWARE\\WOW6432Node\\Ubisoft\\Launcher\\Installs")
        {
            for id in ubi_root.enum_keys().flatten() {
                if let Ok(sub) = ubi_root.open_subkey(&id) {
                    if let Ok(dir) = sub.get_value::<String, _>("InstallDir") {
                        let dir_path = PathBuf::from(&dir);
                        if dir_path.exists() {
                            if let Some(exe) = pick_primary_executable(&dir_path) {
                                let title = dir_path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .map(clean_game_title)
                                    .unwrap_or_else(|| infer_title_from_exe(&exe));
                                games.push(make_game_entry(
                                    title,
                                    GameSource::Ubisoft,
                                    Some(id.clone()),
                                    Some(exe.to_string_lossy().to_string()),
                                    Some(dir),
                                    Some(format!("uplay://launch/{}/0", id)),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    games
}

// =========================================================================
// 6. SMART STANDALONE / DOWNLOADED / RETRO .EXE SCANNER
// =========================================================================
fn scan_standalone_folder(root: &Path, known_dirs: &HashSet<String>) -> Vec<Game> {
    let mut found = Vec::new();
    let Ok(top_entries) = fs::read_dir(root) else {
        return found;
    };

    for entry in top_entries.flatten() {
        let path = entry.path();
        let key = normalize_path_key(&path.to_string_lossy());
        if known_dirs.contains(&key) {
            continue;
        }

        // Direct standalone .exe sitting inside root (e.g. C:\Games\Pragmata.exe)
        if path.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if ext == "exe" && !is_ignored_exe(&path) {
                let title = infer_title_from_exe(&path);
                found.push(make_game_entry(
                    title,
                    GameSource::Standalone,
                    None,
                    Some(path.to_string_lossy().to_string()),
                    path.parent().map(|p| p.to_string_lossy().to_string()),
                    None,
                ));
            }
            continue;
        }

        // Subdirectory game folder (e.g. D:\Games\Pragmata.v1.0-RUNE\Pragmata.exe)
        if path.is_dir() {
            let folder_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if folder_name.starts_with('.') || folder_name.eq_ignore_ascii_case("steamapps") {
                continue;
            }

            if let Some(best_exe) = pick_primary_executable(&path) {
                let exe_key = normalize_path_key(&best_exe.to_string_lossy());
                if known_dirs.contains(&exe_key) {
                    continue;
                }
                let cleaned_folder = clean_game_title(folder_name);
                let title = if cleaned_folder.len() >= 2
                    && !matches!(
                        cleaned_folder.to_lowercase().as_str(),
                        "games" | "downloads" | "new folder" | "primestation"
                    ) {
                    cleaned_folder
                } else {
                    infer_title_from_exe(&best_exe)
                };

                found.push(make_game_entry(
                    title,
                    GameSource::Standalone,
                    None,
                    Some(best_exe.to_string_lossy().to_string()),
                    Some(path.to_string_lossy().to_string()),
                    None,
                ));
            }
        }
    }

    found
}

fn pick_primary_executable(game_dir: &Path) -> Option<PathBuf> {
    let dir_name_lower = game_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut candidates: Vec<(i64, PathBuf)> = Vec::new();

    for entry in WalkDir::new(game_dir).max_depth(4).into_iter().flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext != "exe" {
            continue;
        }
        if is_ignored_exe(p) {
            continue;
        }

        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        // Skip tiny stub binaries (< 150 KB) unless nothing else exists
        let mut score: i64 = (size / 65_536) as i64;

        let depth = entry.depth() as i64;
        if depth == 1 {
            score += 400; // Prefer root-level exe
        } else if depth == 2 {
            score += 120;
        }

        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        // Unreal Engine Shipping binary bonus
        if stem.ends_with("-win64-shipping") {
            score += 900;
        }
        // Matches folder name bonus
        if !dir_name_lower.is_empty()
            && (dir_name_lower.contains(&stem) || stem.contains(&dir_name_lower))
        {
            score += 650;
        }

        candidates.push((score, p.to_path_buf()));
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

    /// Optional helper for tests & artwork converter
    #[cfg(test)]
    pub fn build_manual_game_stub(id: &str, title: &str, exe: Option<String>) -> Game {
        Game {
            id: id.to_string(),
            title: title.to_string(),
            sort_title: title.to_lowercase(),
            source: GameSource::Standalone,
            external_id: None,
            executable_path: exe,
            install_dir: None,
            launch_uri: None,
            launch_args: String::new(),
            run_as_admin: false,
            cover_path: None,
            hero_path: None,
            logo_path: None,
            tile_path: None,
            install_size_bytes: None,
            screenshots: Vec::new(),
            videos: Vec::new(),
            description_en: String::new(),
            description_hu: String::new(),
            short_description_en: String::new(),
            short_description_hu: String::new(),
            developer: String::new(),
            publisher: String::new(),
            release_date: String::new(),
            genres: Vec::new(),
            metacritic: None,
            accent_color: "#0070d1".to_string(),
            playtime_minutes: 0,
            last_played: None,
            added_at: String::new(),
            favorite: false,
            hidden: false,
            metadata_fetched: false,
            metadata_uncertain: false,
            controller_support: "both".to_string(),
            perf_history: Vec::new(),
            detected_tech: Vec::new(),
            graphics_api: None,
        }
    }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_standalone_and_scene_titles() {
        assert_eq!(clean_game_title("Pragmata.exe"), "Pragmata");
        assert_eq!(clean_game_title("Pragmata.v1.0.2-RUNE"), "Pragmata");
        assert_eq!(
            clean_game_title("Cyberpunk.2077.Ultimate.Edition.Build.212.GOG"),
            "Cyberpunk 2077"
        );
        assert_eq!(clean_game_title("Elden_Ring_FitGirl_Repack"), "Elden Ring");
        assert_eq!(
            clean_game_title("GhostOfTsushima-Win64-Shipping.exe"),
            "Ghost Of Tsushima"
        );
    }

    #[test]
    fn filters_redist_and_crash_handlers() {
        assert!(is_ignored_exe(Path::new("C:\\Games\\Pragmata\\UnityCrashHandler64.exe")));
        assert!(is_ignored_exe(Path::new("C:\\Games\\Pragmata\\unins000.exe")));
        assert!(is_ignored_exe(Path::new("C:\\Games\\Pragmata\\_CommonRedist\\vcredist_x64.exe")));
        assert!(!is_ignored_exe(Path::new("C:\\Games\\Pragmata\\Pragmata.exe")));
    }

    #[test]
    fn skips_excluded_games() {
        let game = make_game_entry(
            "Wallpaper Engine".into(),
            GameSource::Steam,
            Some("431960".into()),
            Some("C:\\Games\\Wallpaper\\wallpaper64.exe".into()),
            Some("C:\\Games\\Wallpaper".into()),
            None,
        );
        let excluded = vec![ExcludedGame {
            id: "ex-1".into(),
            title: "Wallpaper Engine".into(),
            source: GameSource::Steam,
            external_id: Some("431960".into()),
            executable_path: Some("C:\\Games\\Wallpaper\\wallpaper64.exe".into()),
            install_dir: Some("C:\\Games\\Wallpaper".into()),
        }];
        assert!(is_game_excluded(&game, &excluded));
    }

    #[test]
    fn prunes_deleted_games_whose_exe_no_longer_exists() {
        let tmp_dir = std::env::temp_dir().join(format!("primestation_prune_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp_dir);
        let live_exe = tmp_dir.join("ExistingGame.exe");
        let dead_exe = tmp_dir.join("DeletedGame.exe");
        fs::write(&live_exe, b"MZ").unwrap();
        let _ = fs::remove_file(&dead_exe);

        let mut games = vec![
            make_game_entry(
                "Existing Game".into(),
                GameSource::Standalone,
                None,
                Some(live_exe.to_string_lossy().to_string()),
                Some(tmp_dir.to_string_lossy().to_string()),
                None,
            ),
            make_game_entry(
                "Deleted Game".into(),
                GameSource::Standalone,
                None,
                Some(dead_exe.to_string_lossy().to_string()),
                Some(tmp_dir.to_string_lossy().to_string()),
                None,
            ),
        ];

        let removed = prune_missing_games(&mut games);
        assert_eq!(removed, 1);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Existing Game");
        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
