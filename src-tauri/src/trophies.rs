use crate::models::{Game, GameTrophyProgress, TrophyItem};
use chrono::Utc;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Scans local achievement/trophy records for a game across Goldberg/GSE, RUNE, CODEX, EMPRESS,
/// TENOKE, FLT, and Steam local directories.
/// Note: Local trophy tracking depends on each game/emulator writing standard achievement files
/// and is explicitly documented as best-effort (not guaranteed for every game).
pub fn scan_game_trophies(game: &Game, profile_id: &str) -> Option<GameTrophyProgress> {
    let app_id = resolve_app_id(game);
    let mut best: Option<(String, Vec<TrophyItem>)> = None;

    for root in candidate_achievement_dirs(game, app_id.as_deref()) {
        // 1. Goldberg / GSE / EMPRESS `achievements.json`
        let json_path = root.join("achievements.json");
        if json_path.is_file() {
            if let Some(items) = parse_achievements_json(&json_path, "goldberg") {
                if best.as_ref().map(|(_, b)| items.len() > b.len()).unwrap_or(true) {
                    best = Some(("goldberg".to_string(), items));
                }
            }
        }

        // 2. RUNE / CODEX / TENOKE / Skidrow `achievements.ini`
        for ini_name in ["achievements.ini", "stats\\achievements.ini", "stats/achievements.ini"] {
            let ini_path = root.join(ini_name);
            if ini_path.is_file() {
                let src = detect_source_label(&ini_path);
                if let Some(items) = parse_achievements_ini(&ini_path, &src) {
                    if best.as_ref().map(|(_, b)| items.len() > b.len()).unwrap_or(true) {
                        best = Some((src, items));
                    }
                }
            }
        }
    }

    let (source, mut trophies) = best?;
    if trophies.is_empty() {
        return None;
    }

    // Assign tiers deterministically (and award Platinum automatically when 100% unlocked with >= 5 trophies!)
    let total_raw = trophies.len();
    for (idx, t) in trophies.iter_mut().enumerate() {
        if t.tier.is_empty() {
            t.tier = if idx + 1 == total_raw && total_raw >= 12 {
                "gold".to_string()
            } else if idx % 7 == 0 && total_raw >= 8 {
                "gold".to_string()
            } else if idx % 3 == 0 {
                "silver".to_string()
            } else {
                "bronze".to_string()
            };
        }
    }

    let unlocked_raw = trophies.iter().filter(|t| t.unlocked).count();
    if total_raw >= 5 && unlocked_raw == total_raw {
        trophies.insert(
            0,
            TrophyItem {
                id: "__primestation_platinum__".to_string(),
                title: format!("{} Master", game.title),
                description: "Unlocked all trophies for this game.".to_string(),
                tier: "platinum".to_string(),
                unlocked: true,
                unlocked_at: Some(Utc::now().to_rfc3339()),
                icon_url: None,
                source: source.clone(),
            },
        );
    }

    let total = trophies.len();
    let unlocked = trophies.iter().filter(|t| t.unlocked).count();
    let bronze = trophies
        .iter()
        .filter(|t| t.unlocked && t.tier == "bronze")
        .count();
    let silver = trophies
        .iter()
        .filter(|t| t.unlocked && t.tier == "silver")
        .count();
    let gold = trophies
        .iter()
        .filter(|t| t.unlocked && t.tier == "gold")
        .count();
    let platinum = trophies
        .iter()
        .filter(|t| t.unlocked && t.tier == "platinum")
        .count();

    Some(GameTrophyProgress {
        game_id: game.id.clone(),
        game_title: game.title.clone(),
        profile_id: profile_id.to_string(),
        total,
        unlocked,
        bronze,
        silver,
        gold,
        platinum,
        source,
        trophies,
        updated_at: Utc::now().to_rfc3339(),
    })
}

/// Diffs a freshly scanned trophy progress against a previous snapshot and returns newly unlocked items.
pub fn diff_newly_unlocked(
    previous: Option<&GameTrophyProgress>,
    current: &GameTrophyProgress,
) -> Vec<TrophyItem> {
    let prev_unlocked: HashMap<&str, bool> = previous
        .map(|p| {
            p.trophies
                .iter()
                .filter(|t| t.unlocked)
                .map(|t| (t.id.as_str(), true))
                .collect()
        })
        .unwrap_or_default();

    current
        .trophies
        .iter()
        .filter(|t| t.unlocked && !prev_unlocked.contains_key(t.id.as_str()))
        .cloned()
        .collect()
}

fn resolve_app_id(game: &Game) -> Option<String> {
    if let Some(ext) = &game.external_id {
        if ext.chars().all(|c| c.is_ascii_digit()) && !ext.is_empty() {
            return Some(ext.clone());
        }
    }
    // Check `steam_appid.txt` inside install dir or exe parent!
    let mut dirs_to_check: Vec<PathBuf> = Vec::new();
    if let Some(exe) = &game.executable_path {
        if let Some(p) = Path::new(exe).parent() {
            dirs_to_check.push(p.to_path_buf());
        }
    }
    if let Some(dir) = &game.install_dir {
        dirs_to_check.push(PathBuf::from(dir));
    }
    for d in dirs_to_check {
        for candidate in [
            d.join("steam_appid.txt"),
            d.join("steam_settings").join("steam_appid.txt"),
        ] {
            if let Ok(raw) = fs::read_to_string(&candidate) {
                let trimmed = raw.trim();
                if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()) {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

fn candidate_achievement_dirs(game: &Game, app_id: Option<&str>) -> Vec<PathBuf> {
    let mut out = Vec::new();

    if let Some(aid) = app_id {
        if let Some(roaming) = dirs::config_dir() {
            out.push(roaming.join("Goldberg SteamEmu Saves").join(aid));
            out.push(roaming.join("GSE Saves").join(aid));
            out.push(roaming.join("EMPRESS").join(aid).join("remote"));
            out.push(roaming.join("Steam").join("CODEX").join(aid));
            out.push(roaming.join("Steam").join("RUNE").join(aid));
        }
        #[cfg(target_os = "windows")]
        {
            let pub_docs = PathBuf::from(r"C:\Users\Public\Documents");
            for emu in ["RUNE", "CODEX", "OnlineFix", "EMPRESS", "TENOKE", "SKIDROW", "FLT"] {
                out.push(pub_docs.join("Steam").join(emu).join(aid));
                out.push(pub_docs.join(emu).join(aid));
            }
            if let Some(docs) = dirs::document_dir() {
                for emu in ["RUNE", "CODEX", "EMPRESS", "TENOKE"] {
                    out.push(docs.join("Steam").join(emu).join(aid));
                }
            }
        }
    }

    // Also check local `steam_settings` folder inside game directory
    if let Some(exe) = &game.executable_path {
        if let Some(p) = Path::new(exe).parent() {
            out.push(p.join("steam_settings"));
        }
    }
    if let Some(dir) = &game.install_dir {
        out.push(PathBuf::from(dir).join("steam_settings"));
    }

    out.into_iter().filter(|p| p.exists()).collect()
}

fn detect_source_label(path: &Path) -> String {
    let low = path.to_string_lossy().to_lowercase();
    for tag in ["rune", "codex", "empress", "goldberg", "tenoke", "onlinefix", "steam"] {
        if low.contains(tag) {
            return tag.to_string();
        }
    }
    "local".to_string()
}

fn prettify_achievement_id(id: &str) -> String {
    let cleaned = id
        .trim_start_matches("ACH_")
        .trim_start_matches("ACHIEVEMENT_")
        .replace(['_', '-'], " ");
    cleaned
        .split_whitespace()
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                Some(first) => first.to_uppercase().collect::<String>() + &ch.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_achievements_json(path: &Path, source: &str) -> Option<Vec<TrophyItem>> {
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let mut items = Vec::new();

    if let Some(obj) = val.as_object() {
        // Format A: Goldberg map `{ "ACH_01": { "earned": true, "earned_time": 1700000000 } }`
        for (key, entry) in obj {
            let earned = entry
                .get("earned")
                .and_then(|v| v.as_bool())
                .or_else(|| entry.get("achieved").and_then(|v| v.as_bool()))
                .unwrap_or(false);
            let ts = entry
                .get("earned_time")
                .and_then(|v| v.as_i64())
                .filter(|t| *t > 0)
                .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                .map(|dt| dt.to_rfc3339());
            let title = entry
                .get("displayName")
                .or_else(|| entry.get("name"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| prettify_achievement_id(key));
            let desc = entry
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            items.push(TrophyItem {
                id: key.clone(),
                title,
                description: desc,
                tier: String::new(),
                unlocked: earned,
                unlocked_at: ts,
                icon_url: None,
                source: source.to_string(),
            });
        }
    } else if let Some(arr) = val.as_array() {
        // Format B: Goldberg schema array `[ { "name": "ACH_1", "displayName": "...", "description": "..." } ]`
        for entry in arr {
            let Some(key) = entry.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let title = entry
                .get("displayName")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| prettify_achievement_id(key));
            let desc = entry
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let earned = entry
                .get("earned")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            items.push(TrophyItem {
                id: key.to_string(),
                title,
                description: desc,
                tier: String::new(),
                unlocked: earned,
                unlocked_at: None,
                icon_url: None,
                source: source.to_string(),
            });
        }
    }

    if items.is_empty() {
        None
    } else {
        Some(items)
    }
}

fn parse_achievements_ini(path: &Path, source: &str) -> Option<Vec<TrophyItem>> {
    let raw = fs::read_to_string(path).ok()?;
    let mut items = Vec::new();
    let mut current_section: Option<String> = None;
    let mut achieved = false;
    let mut unlock_time: Option<i64> = None;

    let flush = |sec: &mut Option<String>,
                 ach: &mut bool,
                 ut: &mut Option<i64>,
                 out: &mut Vec<TrophyItem>| {
        if let Some(id) = sec.take() {
            if id.eq_ignore_ascii_case("SteamAchievements") {
                *ach = false;
                *ut = None;
                return;
            }
            let ts = (*ut)
                .filter(|t| *t > 0)
                .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                .map(|dt| dt.to_rfc3339());
            out.push(TrophyItem {
                id: id.clone(),
                title: prettify_achievement_id(&id),
                description: String::new(),
                tier: String::new(),
                unlocked: *ach,
                unlocked_at: ts,
                icon_url: None,
                source: source.to_string(),
            });
        }
        *ach = false;
        *ut = None;
    };

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            flush(&mut current_section, &mut achieved, &mut unlock_time, &mut items);
            current_section = Some(trimmed[1..trimmed.len() - 1].trim().to_string());
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_lowercase();
            let val = v.trim();
            if key == "achieved" || key == "state" || key == "unlocked" {
                achieved = val == "1" || val.eq_ignore_ascii_case("true");
            } else if key == "unlocktime" || key == "timestamp" {
                unlock_time = val.parse::<i64>().ok();
            }
        }
    }
    flush(&mut current_section, &mut achieved, &mut unlock_time, &mut items);

    if items.is_empty() {
        None
    } else {
        Some(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_goldberg_and_rune_trophy_files() {
        let dir = std::env::temp_dir().join(format!("ps_trophy_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let json_p = dir.join("achievements.json");
        fs::write(
            &json_p,
            r#"{"ACH_FIRST_BLOOD":{"earned":true,"earned_time":1735000000},"ACH_BOSS":{"earned":false}}"#,
        )
        .unwrap();
        let g = parse_achievements_json(&json_p, "goldberg").unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g.iter().filter(|x| x.unlocked).count(), 1);

        let ini_p = dir.join("achievements.ini");
        fs::write(
            &ini_p,
            "[SteamAchievements]\nCount=1\n[ACH_STORY_END]\nAchieved=1\nUnlockTime=1735000100\n",
        )
        .unwrap();
        let r = parse_achievements_ini(&ini_p, "rune").unwrap();
        assert_eq!(r.len(), 1);
        assert!(r[0].unlocked);
        assert_eq!(r[0].title, "Story End");

        let _ = fs::remove_dir_all(&dir);
    }
}
