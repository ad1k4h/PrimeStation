use crate::models::{Game, GameTrophyProgress, TrophyItem};
use chrono::Utc;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Scans local achievement/trophy records for a game across standard local & storefront directories,
/// MERGING schema metadata (`displayName`, `description`) with unlocked progress records so
/// unlocked achievements ALWAYS win over schema-only (`earned: false`) files!
pub fn scan_game_trophies(game: &Game, profile_id: &str) -> Option<GameTrophyProgress> {
    let app_id = crate::save_vault::resolve_game_app_id(game);
    let mut merged: HashMap<String, TrophyItem> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut detected_source = "local".to_string();

    let mut merge_items = |items: Vec<TrophyItem>, src_label: &str| {
        if src_label == "steam" {
            detected_source = "steam".to_string();
        }
        for item in items {
            let key = item.id.trim().to_lowercase();
            if key.is_empty() {
                continue;
            }
            if let Some(existing) = merged.get_mut(&key) {
                // Unlocked progress ALWAYS wins over schema-only `unlocked: false`!
                if item.unlocked && !existing.unlocked {
                    existing.unlocked = true;
                }
                if existing.unlocked_at.is_none() && item.unlocked_at.is_some() {
                    existing.unlocked_at = item.unlocked_at;
                }
                // Richer human-readable title/description from schema ALWAYS wins over prettified ID!
                if existing.description.trim().is_empty() && !item.description.trim().is_empty() {
                    existing.description = item.description;
                }
                let existing_is_raw =
                    existing.title.eq_ignore_ascii_case(&prettify_achievement_id(&existing.id));
                let new_is_raw =
                    item.title.eq_ignore_ascii_case(&prettify_achievement_id(&item.id));
                if existing_is_raw && !new_is_raw && !item.title.trim().is_empty() {
                    existing.title = item.title;
                }
                if existing.icon_url.is_none() && item.icon_url.is_some() {
                    existing.icon_url = item.icon_url;
                }
            } else {
                order.push(key.clone());
                merged.insert(key, item);
            }
        }
    };

    for root in candidate_achievement_dirs(game, app_id.as_deref()) {
        let src = detect_source_label(&root);

        // 1. JSON achievement files (schema OR unlocked progress map!)
        for json_rel in [
            "achievements.json",
            "stats/achievements.json",
            "remote/achievements.json",
        ] {
            let json_path = root.join(json_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if json_path.is_file() {
                if let Some(items) = parse_achievements_json(&json_path, &src) {
                    merge_items(items, &src);
                }
            }
        }

        // 2. INI achievement files (`achievements.ini`, `user_stats.ini`, `stats.ini`, `Stats/Achievements.ini`)
        for ini_rel in [
            "achievements.ini",
            "Achievements.ini",
            "stats/achievements.ini",
            "Stats/Achievements.ini",
            "user_stats.ini",
            "stats.ini",
            "remote/achievements.ini",
        ] {
            let ini_path = root.join(ini_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if ini_path.is_file() {
                if let Some(items) = parse_achievements_ini(&ini_path, &src) {
                    merge_items(items, &src);
                }
            }
        }
    }

    let mut trophies: Vec<TrophyItem> = order
        .into_iter()
        .filter_map(|k| merged.remove(&k))
        .collect();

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
                source: detected_source.clone(),
            },
        );
    }

    // Sort unlocked first (newest unlocked first), then locked
    trophies.sort_by(|a, b| {
        b.unlocked
            .cmp(&a.unlocked)
            .then_with(|| b.unlocked_at.cmp(&a.unlocked_at))
    });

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
        source: detected_source,
        trophies,
        updated_at: Utc::now().to_rfc3339(),
    })
}

/// Diffs a freshly scanned trophy progress against a previous snapshot and returns newly unlocked items.
pub fn diff_newly_unlocked(
    previous: Option<&GameTrophyProgress>,
    current: &GameTrophyProgress,
) -> Vec<TrophyItem> {
    let prev_unlocked: HashMap<String, bool> = previous
        .map(|p| {
            p.trophies
                .iter()
                .filter(|t| t.unlocked)
                .map(|t| (t.id.to_lowercase(), true))
                .collect()
        })
        .unwrap_or_default();

    current
        .trophies
        .iter()
        .filter(|t| t.unlocked && !prev_unlocked.contains_key(&t.id.to_lowercase()))
        .cloned()
        .collect()
}

fn candidate_achievement_dirs(game: &Game, app_id: Option<&str>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if p.is_dir() && !out.contains(&p) {
            out.push(p);
        }
    };

    // 1. User custom save dir (if set) & its parent
    if let Some(ref custom) = game.custom_save_dir {
        let p = PathBuf::from(custom.trim());
        push_unique(p.clone());
        if let Some(par) = p.parent() {
            push_unique(par.to_path_buf());
        }
    }

    // 2. AppID-keyed local directories across AppData & Public Documents
    if let Some(aid) = app_id {
        if let Some(roaming) = dirs::config_dir() {
            push_unique(roaming.join("Goldberg SteamEmu Saves").join(aid));
            push_unique(roaming.join("GSE Saves").join(aid));
            push_unique(roaming.join("EMPRESS").join(aid));
            push_unique(roaming.join("EMPRESS").join(aid).join("remote"));
            push_unique(roaming.join("Steam").join("CODEX").join(aid));
            push_unique(roaming.join("Steam").join("RUNE").join(aid));
            push_unique(roaming.join("SmartSteamEmu").join(aid));
        }
        if let Some(local) = dirs::data_local_dir() {
            push_unique(local.join("SKIDROW").join(aid));
        }
        #[cfg(target_os = "windows")]
        {
            let pub_docs = PathBuf::from(r"C:\Users\Public\Documents");
            for sub in ["RUNE", "CODEX", "OnlineFix", "EMPRESS", "TENOKE", "SKIDROW", "FLT"] {
                push_unique(pub_docs.join("Steam").join(sub).join(aid));
                push_unique(pub_docs.join(sub).join(aid));
            }
            if let Some(docs) = dirs::document_dir() {
                for sub in ["RUNE", "CODEX", "EMPRESS", "TENOKE"] {
                    push_unique(docs.join("Steam").join(sub).join(aid));
                }
            }
        }
    }

    // 3. Deep scan inside game install folder & exe folder (up to depth 5) for `steam_settings` & `SteamData`!
    let mut game_roots: Vec<PathBuf> = Vec::new();
    if let Some(ref exe) = game.executable_path {
        if let Some(p) = Path::new(exe).parent() {
            game_roots.push(p.to_path_buf());
        }
    }
    if let Some(ref dir) = game.install_dir {
        let p = PathBuf::from(dir);
        if !game_roots.contains(&p) {
            game_roots.push(p);
        }
    }
    for root in game_roots {
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&root).max_depth(5).into_iter().flatten() {
            if !entry.file_type().is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name == "steam_settings" || name == "steamdata" {
                push_unique(entry.path().to_path_buf());
            }
        }
    }

    out
}

fn detect_source_label(path: &Path) -> String {
    let low = path.to_string_lossy().to_lowercase();
    if low.contains("steamapps") || low.contains("userdata") {
        return "steam".to_string();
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
        // Format A: Progress map `{ "ACH_01": { "earned": true, "earned_time": 1700000000 } }`
        for (key, entry) in obj {
            let earned = entry
                .get("earned")
                .and_then(|v| v.as_bool())
                .or_else(|| entry.get("achieved").and_then(|v| v.as_bool()))
                .or_else(|| entry.get("earned").and_then(|v| v.as_i64()).map(|n| n != 0))
                .unwrap_or(false);
            let ts = entry
                .get("earned_time")
                .or_else(|| entry.get("unlock_time"))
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
        // Format B: Schema array `[ { "name": "ACH_1", "displayName": "...", "description": "..." } ]`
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

    let is_meta_section = |sec: &str| {
        matches!(
            sec.to_lowercase().as_str(),
            "steamachievements" | "achievements" | "stats" | "steamstats" | "general" | "settings"
        )
    };

    let flush = |sec: &mut Option<String>,
                 ach: &mut bool,
                 ut: &mut Option<i64>,
                 out: &mut Vec<TrophyItem>| {
        if let Some(id) = sec.take() {
            if is_meta_section(&id) {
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
            let key_raw = k.trim();
            let key = key_raw.to_lowercase();
            let val = v.trim();
            let in_flat_ach_section = current_section
                .as_deref()
                .map(|s| s.eq_ignore_ascii_case("achievements"))
                .unwrap_or(false);
            if in_flat_ach_section {
                if key == "count" {
                    continue;
                }
                // Format: `[ACHIEVEMENTS]\nACH_01=1` or `ACH_01=true` or `ACH_01=1735000000`
                let is_unlocked = val == "1"
                    || val.eq_ignore_ascii_case("true")
                    || val.parse::<i64>().map(|n| n > 0).unwrap_or(false);
                let ts = val
                    .parse::<i64>()
                    .ok()
                    .filter(|&n| n > 1_000_000_000)
                    .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                    .map(|dt| dt.to_rfc3339());
                items.push(TrophyItem {
                    id: key_raw.to_string(),
                    title: prettify_achievement_id(key_raw),
                    description: String::new(),
                    tier: String::new(),
                    unlocked: is_unlocked,
                    unlocked_at: ts,
                    icon_url: None,
                    source: source.to_string(),
                });
            } else if key == "achieved" || key == "state" || key == "unlocked" || key == "earned" {
                achieved = val == "1" || val.eq_ignore_ascii_case("true");
            } else if key == "unlocktime" || key == "timestamp" || key == "earned_time" {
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
    fn parses_local_json_and_ini_trophy_files() {
        let dir = std::env::temp_dir().join(format!("ps_trophy_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let json_p = dir.join("achievements.json");
        fs::write(
            &json_p,
            r#"{"ACH_FIRST_BLOOD":{"earned":true,"earned_time":1735000000},"ACH_BOSS":{"earned":false}}"#,
        )
        .unwrap();
        let g = parse_achievements_json(&json_p, "local").unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g.iter().filter(|x| x.unlocked).count(), 1);

        let ini_p = dir.join("achievements.ini");
        fs::write(
            &ini_p,
            "[SteamAchievements]\nCount=1\n[ACH_STORY_END]\nAchieved=1\nUnlockTime=1735000100\n",
        )
        .unwrap();
        let r = parse_achievements_ini(&ini_p, "local").unwrap();
        assert_eq!(r.len(), 1);
        assert!(r[0].unlocked);
        assert_eq!(r[0].title, "Story End");

        let flat_ini = dir.join("user_stats.ini");
        fs::write(&flat_ini, "[ACHIEVEMENTS]\nACH_FAST_RUN=1\nACH_HIDDEN=0\n").unwrap();
        let f = parse_achievements_ini(&flat_ini, "local").unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!(f.iter().filter(|x| x.unlocked).count(), 1);

        let _ = fs::remove_dir_all(&dir);
    }
}
