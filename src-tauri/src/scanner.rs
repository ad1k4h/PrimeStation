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
        r"(?i)(\b(build[\s._-]?\d+|repack|fitgirl|dodi|elamigos|codex|rune|empress|flt|tenoke|plaza|skidrow|cpy|gog|portable|insaneramzes|steamrip|xatab|chovka|kaos|p2p|reloaded|hoodlum|goldberg|online[\s._-]?fix|multi\d*|win64|win32|x64|x86|shipping|rwdi|dx11|dx12|vulkan|retail|deluxe|ultimate|goty|complete|definitive|director'?s?\s*cut|edition|crackfix|update|all[\s._-]?dlcs?|dlc)\b|\[[^\]]*\]|\([^\)]*\))",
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
    "ubisoftconnect",
    "ubisoftgamelauncher",
    "upc.exe",
    "epicgameslauncher",
    "epicwebhelper",
    "eosoverlay",
    "eadesktop",
    "ealauncher",
    "eabackgroundservice",
    "link2ea",
    "easteamproxy",
    "origin.exe",
    "steam.exe",
    "steamservice",
    "steamwebhelper",
    "steamerrorreporter",
    "goggalaxy",
    "galaxyclient",
    "galaxycommunication",
    "galaxyupdater",
    "galaxyoverlay",
    "battlenet",
    "battle.net",
    "riotclient",
    "playnite",
    "xboxapp",
    "wemod",
    "vortex.exe",
    "modorganizer",
    "cheatengine",
    "ds4windows",
    "vigembus",
    "rtss",
    "afterburner",
    "hwinfo",
    "discord",
    "obs64",
    "qbittorrent",
    "utorrent",
    "7z",
    "winrar",
    "rar",
    "node.exe",
    "python",
    "ffmpeg",
    "ffprobe",
    "transmission-daemon",
    "primestation",
    "dedicatedserver",
    "dedicated_server",
    "modkit",
    "worldbuilder",
    "mapeditor",
];

/// Launcher / utility / system directories that must NEVER be scanned or imported as games.
const IGNORED_DIR_NAMES: &[&str] = &[
    "gog galaxy",
    "goggalaxy",
    "epic games launcher",
    "epicgameslauncher",
    "ubisoft game launcher",
    "ubisoft connect",
    "ea desktop",
    "electronic arts",
    "origin",
    "battle.net",
    "riot client",
    "playnite",
    "primestation",
    "vortex",
    "wemod",
    "ds4windows",
    "rivatuner statistics server",
    "msi afterburner",
    "discord",
    "obs-studio",
    "nvidia corporation",
    "amd",
    "intel",
    "windows",
    "windowsapps",
    "system32",
    "syswow64",
    "common files",
    "redist",
    "_commonredist",
    "__installer",
    "directx",
    "vcredist",
    "easyanticheat",
    "battleye",
    "shader cache",
    "shadercache",
    "compatdata",
    "workshop",
    "downloading",
    "temp",
    "logs",
    "crashdumps",
    "node_modules",
    "$recycle.bin",
    "system volume information",
    "nodvd",
    "crack",
    "cracks",
    "bonus",
    "bonus content",
    "soundtrack",
    "ost",
    "artbook",
    "wallpapers",
    "extras",
    "goodies",
    "modtools",
    "sdk",
    "devtools",
];

/// Outer multi-game library containers that HOLD multiple games (never a game title themselves!).
const LIBRARY_CONTAINER_DIR_NAMES: &[&str] = &[
    "steamlibrary",
    "steamapps",
    "common",
    "steam",
    "games",
    "pc games",
    "my games",
    "installed",
    "installed games",
    "library",
    "game library",
    "epic games",
    "gog games",
    "gog.com",
    "xboxgames",
    "xbox games",
    "ea games",
    "origin games",
    "ubisoft",
    "ubisoft games",
    "riot games",
    "downloads",
    "download",
    "torrents",
    "torrent",
    "repacks",
    "portable",
    "program files",
    "program files (x86)",
    "apps",
    "software",
    "new folder",
    "action",
    "rpg",
    "fps",
    "racing",
    "indie",
    "retro",
    "coop",
    "co-op",
    "multiplayer",
    "singleplayer",
];

/// Internal engine / architecture / build subdirectories inside a game's installation tree.
/// Walking UP past these from any `.exe` always lands on the real Game Root folder!
const INTERNAL_ENGINE_SUBDIRS: &[&str] = &[
    "bin",
    "binaries",
    "win64",
    "win32",
    "x64",
    "x86",
    "x86_64",
    "amd64",
    "shipping",
    "retail",
    "release",
    "debug",
    "work",
    "engine",
    "game",
    "content",
    "data",
    "client",
    "app",
    "runtime",
    "system",
    "sys",
    "pc",
    "windows",
    "windowsnoeditor",
    "dx11",
    "dx12",
    "vulkan",
    "build",
    "dist",
    "exe",
    "exec",
    "program",
    "code",
    "launcher",
];

fn is_ignored_dir_name(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    if lower.is_empty() || lower.starts_with('.') || lower.starts_with('$') {
        return true;
    }
    IGNORED_DIR_NAMES.iter().any(|&ig| lower == ig)
}

fn is_library_container_name(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    LIBRARY_CONTAINER_DIR_NAMES.iter().any(|&c| lower == c)
}

fn is_internal_engine_subdir(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    if INTERNAL_ENGINE_SUBDIRS.iter().any(|&s| lower == s) {
        return true;
    }
    // Short cryptic engine workspace folders like `ph_ft`, `ph`, `dw`, `ww`, `sub` (<=5 chars with underscore or <=2 chars)
    if lower.len() <= 2 && lower.chars().all(|c| c.is_ascii_alphabetic()) {
        return true;
    }
    if lower.len() <= 6
        && lower.contains('_')
        && lower.split('_').all(|part| part.len() <= 3 && part.chars().all(|c| c.is_ascii_alphabetic()))
    {
        return true;
    }
    false
}

fn is_banned_game_title(title: &str) -> bool {
    let lower = title.trim().to_lowercase();
    if lower.len() < 2 {
        return true;
    }
    is_ignored_dir_name(&lower)
        || is_library_container_name(&lower)
        || is_internal_engine_subdir(&lower)
        || lower.contains("gog galaxy")
        || lower.contains("epic games launcher")
        || lower.contains("ubisoft connect")
        || lower.contains("ea desktop")
        || lower.contains("steamworks")
}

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
        tile_crop: None,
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
        exe_candidates: Vec::new(),
        exe_uncertain: false,
        exe_confirmed: false,
        hltb: None,
        custom_save_dir: None,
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

    // Older standalone entries: check once whether their launcher pick is ambiguous
    evaluate_legacy_exe_confidence(existing);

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

    let mut game = make_game_entry(
        title,
        GameSource::Standalone,
        None,
        Some(exe_path.to_string_lossy().to_string()),
        install_dir,
        None,
    );
    // The user explicitly picked this exe by hand — never ask again.
    game.exe_confirmed = true;
    game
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
        // Also probe secondary drive SteamLibrary roots even if missing from libraryfolders.vdf
        for drive in ['C', 'D', 'E', 'F', 'G', 'H'] {
            for rel in ["SteamLibrary", "Games\\SteamLibrary", "Steam"] {
                let pb = PathBuf::from(format!("{}:\\{}", drive, rel));
                if pb.join("steamapps").exists() {
                    roots.push(pb);
                }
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
                    if !title.is_empty()
                        && !is_banned_game_title(&title)
                        && !exe.is_empty()
                        && !is_ignored_exe(Path::new(&exe))
                        && Path::new(&exe).exists()
                    {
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
// 6. GENERAL-PURPOSE BOTTOM-UP EXE-FIRST MULTI-LIBRARY GAME SCANNER
// =========================================================================
// Handles EVERY real-world PC & torrent folder layout automatically without hardcoding:
// - Deep engine trees (`D:\Games\Dying Light The Beast\ph_ft\work\bin\x64\DyingLightGame_TheBeast_x64_rwdi.exe`)
// - Unreal Engine (`...\Dead by Daylight\DeadByDaylight\Binaries\Win64\*-Win64-Shipping.exe`)
// - Arbitrary nested archives (`E:\MyArchive\Favorites\CyberGame\Binaries\Win64\CyberGame.exe`)
// - Double-nested repacks (`E:\Torrents\Forza.Horizon.6-SteamRIP\ForzaHorizon6\ForzaHorizon6.exe`)
// - Generic exe names (`E:\Torrents\Hollow.Knight.Silksong-RUNE\game\bin\win64\start.exe`)
// - Direct standalone `.exe` in scan root (`C:\Games\Pragmata.exe`)

fn path_is_within_known_dir(path: &Path, known_dirs: &HashSet<String>) -> bool {
    let key = normalize_path_key(&path.to_string_lossy());
    if known_dirs.contains(&key) {
        return true;
    }
    for anc in path.ancestors().skip(1) {
        let ak = normalize_path_key(&anc.to_string_lossy());
        if known_dirs.contains(&ak) {
            return true;
        }
    }
    false
}

/// Measures token overlap between a folder name and an executable filename so the resolver
/// pinpoints the true Game Root even across deep arbitrary engine folders (`ph_ft/work/bin/x64`).
fn folder_exe_match_score(folder_name: &str, exe_tokens: &[String], exe_compact: &str) -> i32 {
    let f_tokens = normalize_alnum_tokens(folder_name);
    if f_tokens.is_empty() || exe_tokens.is_empty() {
        return 0;
    }
    let f_compact: String = f_tokens.concat();
    if f_compact.len() >= 3 && exe_compact.len() >= 3 {
        if f_compact == exe_compact {
            return 100;
        }
        if exe_compact.contains(&f_compact) || f_compact.contains(exe_compact) {
            return 75;
        }
    }
    let mut matched = 0i32;
    for ft in &f_tokens {
        if ft == "the" || ft == "of" || ft == "and" || ft == "game" {
            continue;
        }
        if exe_tokens.iter().any(|et| {
            et == ft
                || (ft.len() >= 4 && et.contains(ft.as_str()))
                || (et.len() >= 4 && ft.contains(et.as_str()))
        }) {
            matched += 1;
        }
    }
    matched * 28
}

/// Resolves the true Game Root folder for any discovered `.exe` under `scan_root`.
fn resolve_game_root_for_exe(scan_root: &Path, exe_path: &Path) -> Option<PathBuf> {
    let rel = exe_path.strip_prefix(scan_root).ok()?;
    let rel_dirs: Vec<String> = rel
        .parent()
        .map(|p| {
            p.components()
                .filter_map(|c| c.as_os_str().to_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    // Direct standalone `.exe` directly inside `scan_root` (e.g. `C:\Games\Pragmata.exe`)
    if rel_dirs.is_empty() {
        return None;
    }

    // Build concrete PathBuf for each directory level strictly below `scan_root`
    let mut dir_paths: Vec<PathBuf> = Vec::with_capacity(rel_dirs.len());
    let mut cur = scan_root.to_path_buf();
    for seg in &rel_dirs {
        cur = cur.join(seg);
        dir_paths.push(cur.clone());
    }

    // Step A: Skip leading outer multi-game library containers (`SteamLibrary/steamapps/common/...`)
    let mut start_idx = 0usize;
    while start_idx < rel_dirs.len() && is_library_container_name(&rel_dirs[start_idx]) {
        start_idx += 1;
    }
    if start_idx >= rel_dirs.len() {
        return None;
    }

    let exe_stem = exe_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let exe_tokens = normalize_alnum_tokens(exe_stem);
    let exe_compact: String = exe_tokens.concat();

    // Step B: Score every non-container, non-engine ancestor folder for name overlap with the exe.
    // Prefer the OUTERMOST strong match so double-nested folders like
    // `Dead by Daylight/DeadByDaylight/Binaries/Win64/...` or
    // `Forza.Horizon.6-SteamRIP/ForzaHorizon6/ForzaHorizon6.exe` resolve cleanly to the outer game root!
    let mut best_match_idx: Option<usize> = None;
    let mut best_match_score: i32 = 0;
    for i in start_idx..rel_dirs.len() {
        let name = &rel_dirs[i];
        if is_library_container_name(name) || is_internal_engine_subdir(name) {
            continue;
        }
        let sc = folder_exe_match_score(name, &exe_tokens, &exe_compact);
        if sc >= 28 && sc > best_match_score {
            best_match_score = sc;
            best_match_idx = Some(i);
            // If the outermost matching folder already matches strongly, prefer it over deeper duplicates!
            if sc >= 56 {
                break;
            }
        }
    }
    if let Some(idx) = best_match_idx {
        return Some(dir_paths[idx].clone());
    }

    // Step C: Generic exe name (e.g. `start.exe` / `game.exe` / `main.exe`) with no name overlap:
    // Walk UP from the exe's parent past ALL internal engine/arch subdirs (`bin`, `x64`, `work`, `ph_ft`, `game`)
    // and pick the remaining folder!
    let mut end_idx = rel_dirs.len();
    while end_idx > start_idx + 1 {
        let candidate = &rel_dirs[end_idx - 1];
        if is_internal_engine_subdir(candidate) || is_library_container_name(candidate) {
            end_idx -= 1;
        } else {
            break;
        }
    }
    let chosen_idx = (end_idx - 1).max(start_idx);
    Some(dir_paths[chosen_idx].clone())
}

fn score_exe_for_game_root(game_root: &Path, exe_path: &Path, size_bytes: u64, has_anticheat: bool) -> i64 {
    let dir_name = game_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let dir_tokens = normalize_alnum_tokens(dir_name);
    let dir_compact: String = dir_tokens.concat();

    let depth = exe_path
        .strip_prefix(game_root)
        .map(|r| r.components().count() as i64)
        .unwrap_or(5);

    // Binary size bonus capped so main binaries beat tiny stubs without overpowering exact name match
    let mut score: i64 = ((size_bytes / 65_536) as i64).min(1200);
    if size_bytes < 120_000 {
        score -= 240;
    }

    if depth == 1 {
        score += 480;
    } else if depth == 2 {
        score += 220;
    } else if depth == 3 {
        score += 110;
    }

    let stem = exe_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let stem_tokens = normalize_alnum_tokens(&stem);
    let stem_compact: String = stem_tokens.concat();

    if stem.ends_with("-win64-shipping") || stem.ends_with("_win64_shipping") {
        score += if has_anticheat { 420 } else { 920 };
    }
    if stem.ends_with("_x64_rwdi") || stem.ends_with("_x64") || stem.ends_with("win64") {
        score += 360;
    }

    let name_overlap = folder_exe_match_score(dir_name, &stem_tokens, &stem_compact) as i64;
    score += name_overlap * 12;

    if !dir_compact.is_empty() && stem_compact == dir_compact {
        score += 450;
    }

    for bad in [
        "launcher",
        "config",
        "settings",
        "benchmark",
        "server",
        "editor",
        "tool",
        "mod",
        "report",
        "console",
        "viewer",
    ] {
        if stem.contains(bad) {
            score -= 520;
        }
    }

    score
}

fn scan_standalone_folder(root: &Path, known_dirs: &HashSet<String>) -> Vec<Game> {
    let mut found = Vec::new();
    let mut direct_exes: Vec<PathBuf> = Vec::new();
    // Group all candidate executables by their resolved Game Root directory!
    let mut grouped: HashMap<PathBuf, Vec<(PathBuf, u64)>> = HashMap::new();

    let walker = WalkDir::new(root)
        .max_depth(7)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().is_dir() {
                let name = entry.file_name().to_str().unwrap_or("");
                if is_ignored_dir_name(name) {
                    return false;
                }
                let p_key = normalize_path_key(&entry.path().to_string_lossy());
                if known_dirs.contains(&p_key) {
                    return false;
                }
            }
            true
        });

    for entry in walker.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext != "exe" || is_ignored_exe(p) {
            continue;
        }
        if path_is_within_known_dir(p, known_dirs) {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);

        match resolve_game_root_for_exe(root, p) {
            Some(game_root) => {
                grouped.entry(game_root).or_default().push((p.to_path_buf(), size));
            }
            None => {
                // Direct standalone `.exe` in scan root
                direct_exes.push(p.to_path_buf());
            }
        }
    }

    // 1. Add direct root-level standalone executables (e.g. `C:\Games\Pragmata.exe`)
    for exe in direct_exes {
        let title = infer_title_from_exe(&exe);
        if is_banned_game_title(&title) {
            continue;
        }
        found.push(make_game_entry(
            title,
            GameSource::Standalone,
            None,
            Some(exe.to_string_lossy().to_string()),
            exe.parent().map(|p| p.to_string_lossy().to_string()),
            None,
        ));
    }

    // 2. Collapse nested game roots if a resolved root is strictly inside another resolved root
    //    that already covers the same game (e.g. an inner subfolder with an unrelated tool exe).
    let mut roots: Vec<PathBuf> = grouped.keys().cloned().collect();
    roots.sort_by_key(|p| p.components().count());
    let mut merged: HashMap<PathBuf, Vec<(PathBuf, u64)>> = HashMap::new();
    for r in roots {
        let Some(exes) = grouped.remove(&r) else {
            continue;
        };
        if let Some(parent_root) = merged
            .keys()
            .find(|existing| r.starts_with(existing) && r != **existing)
            .cloned()
        {
            merged.entry(parent_root).or_default().extend(exes);
        } else {
            merged.insert(r, exes);
        }
    }

    // 3. Pick the single winning launch `.exe` for each resolved Game Root!
    for (game_root, exes) in merged {
        let has_anticheat =
            game_root.join("EasyAntiCheat").exists() || game_root.join("BattlEye").exists();
        let mut scored: Vec<(i64, PathBuf)> = exes
            .into_iter()
            .map(|(p, sz)| (score_exe_for_game_root(&game_root, &p, sz, has_anticheat), p))
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        let uncertain = is_exe_choice_uncertain(&scored);
        let candidates: Vec<String> = scored
            .iter()
            .take(MAX_EXE_CANDIDATES)
            .map(|(_, p)| p.to_string_lossy().to_string())
            .collect();
        let Some((_, best_exe)) = scored.into_iter().next() else {
            continue;
        };

        let folder_name = game_root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let cleaned_folder = clean_game_title(folder_name);
        let title = if !is_banned_game_title(&cleaned_folder) {
            cleaned_folder
        } else {
            infer_title_from_exe(&best_exe)
        };
        if is_banned_game_title(&title) {
            continue;
        }

        let mut entry = make_game_entry(
            title,
            GameSource::Standalone,
            None,
            Some(best_exe.to_string_lossy().to_string()),
            Some(game_root.to_string_lossy().to_string()),
            None,
        );
        entry.exe_uncertain = uncertain;
        entry.exe_candidates = candidates;
        found.push(entry);
    }

    found
}

const MAX_EXE_CANDIDATES: usize = 10;
/// Score gap below which two plausible launchers are considered a coin flip.
const EXE_CONFIDENCE_MARGIN: i64 = 260;

/// Decide whether the top-ranked launch exe is a confident pick or the user should choose.
/// `scored` must be sorted best-first.
pub fn is_exe_choice_uncertain(scored: &[(i64, PathBuf)]) -> bool {
    let Some((best, best_path)) = scored.first() else {
        return false;
    };
    let Some((second, second_path)) = scored.get(1) else {
        return false;
    };
    // Same binary name in two places (e.g. a backup copy) is not a real ambiguity.
    let stem = |p: &PathBuf| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase()
    };
    if stem(best_path) == stem(second_path) {
        return false;
    }
    // A strongly penalised runner-up (launcher/config/tool/tiny stub) is not a real alternative.
    if *second < 0 {
        return false;
    }
    best - second < EXE_CONFIDENCE_MARGIN
}

/// All plausible launch executables inside a game folder, ranked best-first: `(score, path, size)`.
pub fn list_exe_candidates(game_dir: &Path) -> Vec<(i64, PathBuf, u64)> {
    let has_anticheat = game_dir.join("EasyAntiCheat").exists()
        || game_dir.join("BattlEye").exists();

    let mut candidates: Vec<(i64, PathBuf, u64)> = Vec::new();

    let walker = WalkDir::new(game_dir)
        .max_depth(6)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            if entry.file_type().is_dir() {
                let dn = entry.file_name().to_str().unwrap_or("");
                return !is_ignored_dir_name(dn);
            }
            true
        });

    for entry in walker.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext != "exe" || is_ignored_exe(p) {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let score = score_exe_for_game_root(game_dir, p, size, has_anticheat);
        candidates.push((score, p.to_path_buf(), size));
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates
}

/// Evaluate launcher confidence for previously imported standalone games that were never
/// checked (older library entries). Runs once per game: afterwards `exe_candidates` is non-empty.
fn evaluate_legacy_exe_confidence(existing: &mut [Game]) {
    for g in existing.iter_mut() {
        if g.source != GameSource::Standalone
            || g.exe_confirmed
            || g.hidden
            || !g.exe_candidates.is_empty()
        {
            continue;
        }
        let Some(dir) = g.install_dir.clone() else {
            continue;
        };
        let dir_path = PathBuf::from(&dir);
        if !dir_path.is_dir() {
            continue;
        }
        let ranked = list_exe_candidates(&dir_path);
        let scored: Vec<(i64, PathBuf)> =
            ranked.iter().map(|(s, p, _)| (*s, p.clone())).collect();
        g.exe_candidates = ranked
            .iter()
            .take(MAX_EXE_CANDIDATES)
            .map(|(_, p, _)| p.to_string_lossy().to_string())
            .collect();
        if g.exe_candidates.is_empty() {
            if let Some(exe) = &g.executable_path {
                g.exe_candidates.push(exe.clone());
            }
        }
        g.exe_uncertain = is_exe_choice_uncertain(&scored);
    }
}

fn normalize_alnum_tokens(s: &str) -> Vec<String> {
    clean_game_title(s)
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|tok| tok.len() >= 2)
        .map(|tok| tok.to_string())
        .collect()
}

fn pick_primary_executable(game_dir: &Path) -> Option<PathBuf> {
    list_exe_candidates(game_dir).into_iter().next().map(|(_, p, _)| p)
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
            tile_crop: None,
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
            exe_candidates: Vec::new(),
            exe_uncertain: false,
            exe_confirmed: false,
            hltb: None,
            custom_save_dir: None,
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

    #[test]
    fn unwraps_nested_containers_and_skips_gog_galaxy_launcher() {
        let root = std::env::temp_dir().join(format!("primestation_hier_{}", Uuid::new_v4()));
        // 1. Nested SteamLibrary/steamapps/common/Dead by Daylight/DeadByDaylight.exe
        let dbd_dir = root.join("SteamLibrary").join("steamapps").join("common").join("Dead by Daylight");
        fs::create_dir_all(dbd_dir.join("DeadByDaylight").join("Binaries").join("Win64")).unwrap();
        fs::create_dir_all(dbd_dir.join("EasyAntiCheat")).unwrap();
        fs::write(dbd_dir.join("DeadByDaylight.exe"), vec![0u8; 300_000]).unwrap();
        fs::write(
            dbd_dir.join("DeadByDaylight").join("Binaries").join("Win64").join("DeadByDaylight-Win64-Shipping.exe"),
            vec![0u8; 800_000],
        ).unwrap();

        // 2. GOG Galaxy client — MUST NEVER be imported as a game!
        let gog_dir = root.join("GOG Galaxy");
        fs::create_dir_all(&gog_dir).unwrap();
        fs::write(gog_dir.join("GalaxyClient.exe"), vec![0u8; 600_000]).unwrap();

        // 3. Arbitrary user container folder: MyArchive/Favorites/CyberGame/Binaries/Win64/CyberGame-Win64-Shipping.exe
        let custom_dir = root.join("MyArchive").join("Favorites").join("CyberGame");
        fs::create_dir_all(custom_dir.join("Binaries").join("Win64")).unwrap();
        fs::write(
            custom_dir.join("Binaries").join("Win64").join("CyberGame-Win64-Shipping.exe"),
            vec![0u8; 900_000],
        ).unwrap();

        // 4. Deep Techland / Torrent layout: `Dying Light The Beast/ph_ft/work/bin/x64/DyingLightGame_TheBeast_x64_rwdi.exe`
        let dltb_dir = root.join("Dying Light The Beast");
        let dltb_bin = dltb_dir.join("ph_ft").join("work").join("bin").join("x64");
        fs::create_dir_all(&dltb_bin).unwrap();
        let dltb_exe = dltb_bin.join("DyingLightGame_TheBeast_x64_rwdi.exe");
        fs::write(&dltb_exe, vec![0u8; 1_200_000]).unwrap();
        // Extra crash / bonus exe inside NoDVD that must NOT hijack the title or duplicate the game
        fs::create_dir_all(dltb_dir.join("NoDVD").join("RUNE")).unwrap();
        fs::write(dltb_dir.join("NoDVD").join("RUNE").join("DyingLightGame_TheBeast_x64_rwdi.exe"), vec![0u8; 500_000]).unwrap();

        // 5. Generic exe name inside torrent repack (`Torrents/Hollow.Knight.Silksong.v1.0-RUNE/game/bin/win64/start.exe`)
        let hk_dir = root.join("Torrents").join("Hollow.Knight.Silksong.v1.0-RUNE");
        fs::create_dir_all(hk_dir.join("game").join("bin").join("win64")).unwrap();
        fs::write(hk_dir.join("game").join("bin").join("win64").join("start.exe"), vec![0u8; 700_000]).unwrap();

        // 6. Double-nested repack (`Torrents/Forza.Horizon.6.Deluxe.Edition.SteamRIP/ForzaHorizon6/ForzaHorizon6.exe`)
        let fh_dir = root.join("Torrents").join("Forza.Horizon.6.Deluxe.Edition.SteamRIP").join("ForzaHorizon6");
        fs::create_dir_all(&fh_dir).unwrap();
        fs::write(fh_dir.join("ForzaHorizon6.exe"), vec![0u8; 1_100_000]).unwrap();

        let found = scan_standalone_folder(&root, &HashSet::new());
        let titles: Vec<String> = found.iter().map(|g| g.title.clone()).collect();
        assert!(titles.iter().any(|t| t == "Dead by Daylight"), "expected Dead by Daylight, got {:?}", titles);
        assert!(titles.iter().any(|t| t == "Cyber Game"), "expected Cyber Game, got {:?}", titles);
        assert!(titles.iter().any(|t| t == "Dying Light The Beast"), "expected Dying Light The Beast, got {:?}", titles);
        assert!(titles.iter().any(|t| t == "Hollow Knight Silksong"), "expected Hollow Knight Silksong, got {:?}", titles);
        assert!(titles.iter().any(|t| t == "Forza Horizon 6"), "expected Forza Horizon 6, got {:?}", titles);
        assert!(!titles.iter().any(|t| t.to_lowercase().contains("common")), "must never import Common: {:?}", titles);
        assert!(!titles.iter().any(|t| t.to_lowercase().contains("galaxy")), "must never import GOG Galaxy: {:?}", titles);
        assert!(!titles.iter().any(|t| t.to_lowercase().contains("ph_ft")), "must never import ph_ft: {:?}", titles);
        assert_eq!(found.len(), 5, "expected exact 5 unique games, got {:?}", titles);

        // Verify Dying Light: The Beast picked the exact deep x64 rwdi exe!
        let dltb = found.iter().find(|g| g.title == "Dying Light The Beast").unwrap();
        assert_eq!(dltb.executable_path.as_deref(), Some(dltb_exe.to_string_lossy().as_ref()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn flags_ambiguous_launchers_but_not_clear_winners() {
        let root = std::env::temp_dir().join(format!("primestation_amb_{}", Uuid::new_v4()));
        // Two unrelated, similarly sized binaries at the same depth = the user should pick
        let amb = root.join("Some Torrent Game");
        fs::create_dir_all(&amb).unwrap();
        fs::write(amb.join("alpha.exe"), vec![0u8; 900_000]).unwrap();
        fs::write(amb.join("bravo.exe"), vec![0u8; 880_000]).unwrap();
        // Clear winner: exe named after the folder + a launcher that is penalised
        let clear = root.join("Clear Game");
        fs::create_dir_all(&clear).unwrap();
        fs::write(clear.join("ClearGame.exe"), vec![0u8; 900_000]).unwrap();
        fs::write(clear.join("ClearGameLauncher.exe"), vec![0u8; 400_000]).unwrap();

        let found = scan_standalone_folder(&root, &HashSet::new());
        let a = found.iter().find(|g| g.title == "Some Torrent Game").expect("ambiguous game");
        assert!(a.exe_uncertain, "two equal exes must be flagged uncertain");
        assert_eq!(a.exe_candidates.len(), 2);
        let c = found.iter().find(|g| g.title == "Clear Game").expect("clear game");
        assert!(!c.exe_uncertain, "named exe vs launcher must be a confident pick");
        assert!(c.executable_path.as_deref().unwrap().ends_with("ClearGame.exe"));
        let _ = fs::remove_dir_all(&root);
    }
}