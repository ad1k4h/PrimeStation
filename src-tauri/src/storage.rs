use crate::models::{
    AppSettings, BrowserBookmark, Game, GameHardwarePerf, HardwareChangeEvent, HardwareProfile,
    HardwareProfileHistory, LifetimeStats,
};
use chrono::Utc;
use std::fs;
use std::path::PathBuf;

pub struct Storage {
    pub base_dir: PathBuf,
    pub artwork_dir: PathBuf,
    pub transmission_config_dir: PathBuf,
}

impl Storage {
    pub fn new(app_data_dir: PathBuf) -> Self {
        let artwork_dir = app_data_dir.join("cache").join("artwork");
        let transmission_config_dir = app_data_dir.join("transmission");
        let _ = fs::create_dir_all(&app_data_dir);
        let _ = fs::create_dir_all(&artwork_dir);
        let _ = fs::create_dir_all(&transmission_config_dir);

        Self {
            base_dir: app_data_dir,
            artwork_dir,
            transmission_config_dir,
        }
    }

    fn settings_path(&self) -> PathBuf {
        self.base_dir.join("settings.json")
    }

    fn games_path(&self) -> PathBuf {
        self.base_dir.join("games.json")
    }

    fn bookmarks_path(&self) -> PathBuf {
        self.base_dir.join("bookmarks.json")
    }

    fn stats_path(&self) -> PathBuf {
        self.base_dir.join("stats.json")
    }

    fn hardware_path(&self) -> PathBuf {
        self.base_dir.join("hardware_profiles.json")
    }

    pub fn load_hardware_history(&self) -> HardwareProfileHistory {
        let path = self.hardware_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(h) = serde_json::from_str::<HardwareProfileHistory>(&raw) {
                return h;
            }
        }
        HardwareProfileHistory::default()
    }

    pub fn save_hardware_history(&self, history: &HardwareProfileHistory) -> Result<(), String> {
        let json = serde_json::to_string_pretty(history).map_err(|e| e.to_string())?;
        self.atomic_write(self.hardware_path(), &json)
    }

    pub fn load_lifetime_stats(&self) -> LifetimeStats {
        let path = self.stats_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(stats) = serde_json::from_str::<LifetimeStats>(&raw) {
                return stats;
            }
        }
        LifetimeStats::default()
    }

    pub fn save_lifetime_stats(&self, stats: &LifetimeStats) -> Result<(), String> {
        let json = serde_json::to_string_pretty(stats).map_err(|e| e.to_string())?;
        self.atomic_write(self.stats_path(), &json)
    }

    fn atomic_write(&self, target: PathBuf, content: &str) -> Result<(), String> {
        let tmp = target.with_extension("json.tmp");
        fs::write(&tmp, content).map_err(|e| e.to_string())?;
        if let Err(_) = fs::rename(&tmp, &target) {
            fs::write(&target, content).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp);
        }
        Ok(())
    }

    pub fn load_settings(&self) -> AppSettings {
        let path = self.settings_path();
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(settings) = serde_json::from_str::<AppSettings>(&raw) {
                    return settings;
                }
            }
            // File exists but couldn't be parsed cleanly: return defaults WITHOUT wiping the user's file!
            return AppSettings::default();
        }
        let defaults = AppSettings::default();
        let _ = self.save_settings(&defaults);
        defaults
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
        self.atomic_write(self.settings_path(), &json)
    }

    pub fn load_games(&self) -> Vec<Game> {
        let path = self.games_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(games) = serde_json::from_str::<Vec<Game>>(&raw) {
                return games;
            }
        }
        Vec::new()
    }

    pub fn save_games(&self, games: &[Game]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(games).map_err(|e| e.to_string())?;
        self.atomic_write(self.games_path(), &json)
    }

    pub fn load_bookmarks(&self) -> Vec<BrowserBookmark> {
        let path = self.bookmarks_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(mut bookmarks) = serde_json::from_str::<Vec<BrowserBookmark>>(&raw) {
                if !bookmarks.is_empty() {
                    // Ensure nCore.pro is always included cleanly in the user's bookmarks
                    let has_ncore = bookmarks
                        .iter()
                        .any(|b| b.id == "ncore" || b.url.to_lowercase().contains("ncore.pro"));
                    if !has_ncore {
                        bookmarks.insert(
                            0,
                            BrowserBookmark {
                                id: "ncore".into(),
                                title: "nCore".into(),
                                url: "https://ncore.pro".into(),
                                category: "media".into(),
                                accent: "#10b981".into(),
                                custom: false,
                            },
                        );
                        let _ = self.save_bookmarks(&bookmarks);
                    }
                    return bookmarks;
                }
            }
        }
        let defaults = default_bookmarks();
        let _ = self.save_bookmarks(&defaults);
        defaults
    }

    pub fn save_bookmarks(&self, bookmarks: &[BrowserBookmark]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(bookmarks).map_err(|e| e.to_string())?;
        self.atomic_write(self.bookmarks_path(), &json)
    }
}

pub fn default_bookmarks() -> Vec<BrowserBookmark> {
    vec![
        BrowserBookmark {
            id: "ncore".into(),
            title: "nCore".into(),
            url: "https://ncore.pro".into(),
            category: "media".into(),
            accent: "#10b981".into(),
            custom: false,
        },
        BrowserBookmark {
            id: "yt-tv".into(),
            title: "YouTube".into(),
            url: "https://www.youtube.com".into(),
            category: "media".into(),
            accent: "#ff0033".into(),
            custom: false,
        },
        BrowserBookmark {
            id: "twitch".into(),
            title: "Twitch".into(),
            url: "https://www.twitch.tv".into(),
            category: "media".into(),
            accent: "#9146ff".into(),
            custom: false,
        },
        BrowserBookmark {
            id: "netflix".into(),
            title: "Netflix".into(),
            url: "https://www.netflix.com".into(),
            category: "media".into(),
            accent: "#e50914".into(),
            custom: false,
        },
        BrowserBookmark {
            id: "spotify".into(),
            title: "Spotify".into(),
            url: "https://open.spotify.com".into(),
            category: "media".into(),
            accent: "#1db954".into(),
            custom: false,
        },
        BrowserBookmark {
            id: "steam-store".into(),
            title: "Steam Store".into(),
            url: "https://store.steampowered.com".into(),
            category: "gaming".into(),
            accent: "#1b9bf0".into(),
            custom: false,
        },
        BrowserBookmark {
            id: "google".into(),
            title: "Google".into(),
            url: "https://www.google.com".into(),
            category: "web".into(),
            accent: "#4285f4".into(),
            custom: false,
        },
        BrowserBookmark {
            id: "protondb".into(),
            title: "PCGamingWiki".into(),
            url: "https://www.pcgamingwiki.com".into(),
            category: "gaming".into(),
            accent: "#00b4d8".into(),
            custom: false,
        },
        BrowserBookmark {
            id: "github".into(),
            title: "PrimeStation GitHub".into(),
            url: "https://github.com/ad1k4h/PrimeStation".into(),
            category: "web".into(),
            accent: "#6e7681".into(),
            custom: false,
        },
    ]
}

fn normalize_hw_component(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_placeholder_gpu(gpu_name: &str) -> bool {
    let l = gpu_name.trim().to_lowercase();
    l.is_empty()
        || l == "unknown"
        || l.contains("microsoft basic display")
        || l.contains("microsoft basic render")
        || l.contains("standard vga")
}

pub fn make_hardware_profile_id(cpu_name: &str, gpu_name: &str) -> String {
    let key = format!(
        "{}|{}",
        normalize_hw_component(cpu_name).to_lowercase(),
        normalize_hw_component(gpu_name).to_lowercase()
    );
    format!("hw-{}", crate::cache::url_hash(&key))
}

/// Reconciles live detected CPU/GPU/RAM against saved hardware history.
/// Returns `Some(HardwareChangeEvent)` ONLY when a genuine hardware upgrade/swap (e.g. RTX 3070 Ti ->
/// RTX 3080 Ti, CPU upgrade, or RAM expansion >= 4 GB) is newly detected!
pub fn reconcile_hardware_profile(
    history: &mut HardwareProfileHistory,
    cpu_raw: &str,
    gpu_raw: &str,
    gpu_vendor: &str,
    gpu_vram_gb: f32,
    ram_gb: f32,
) -> Option<HardwareChangeEvent> {
    let cpu = normalize_hw_component(cpu_raw);
    let gpu = normalize_hw_component(gpu_raw);
    if cpu.is_empty() && gpu.is_empty() {
        return None;
    }

    let now = Utc::now().to_rfc3339();
    let new_id = make_hardware_profile_id(&cpu, &gpu);
    let new_profile = HardwareProfile {
        id: new_id.clone(),
        cpu_name: cpu.clone(),
        gpu_name: gpu.clone(),
        gpu_vendor: gpu_vendor.to_string(),
        gpu_vram_gb: (gpu_vram_gb * 10.0).round() / 10.0,
        ram_gb: (ram_gb * 10.0).round() / 10.0,
        first_seen_at: now.clone(),
        last_seen_at: now.clone(),
    };

    let Some(prev) = history.current_profile.clone() else {
        // First time ever seeing hardware — don't lock in a placeholder GPU if GPU hasn't resolved yet
        if !is_placeholder_gpu(&gpu) || !cpu.is_empty() {
            history.current_profile = Some(new_profile);
        }
        return None;
    };

    // If GPU is temporarily placeholder (e.g. brand-new GPU installed before NVIDIA/AMD driver!),
    // trigger a Hardware Changed / Driver Missing alert WITHOUT overwriting the previous real GPU baseline!
    if is_placeholder_gpu(&gpu) && !is_placeholder_gpu(&prev.gpu_name) {
        let already_flagged = history
            .latest_change
            .as_ref()
            .map(|c| c.gpu_changed && is_placeholder_gpu(&c.new_gpu))
            .unwrap_or(false);
        if !already_flagged {
            let ev = HardwareChangeEvent {
                id: format!("hwchg-{}", Utc::now().timestamp_millis()),
                detected_at: now,
                cpu_changed: false,
                gpu_changed: true,
                ram_changed: false,
                previous_cpu: prev.cpu_name.clone(),
                new_cpu: cpu,
                previous_gpu: prev.gpu_name.clone(),
                new_gpu: if gpu.is_empty() {
                    "Microsoft Basic Display Adapter (Driver Needed)".into()
                } else {
                    gpu
                },
                previous_gpu_vendor: prev.gpu_vendor.clone(),
                new_gpu_vendor: "unknown".into(),
                previous_ram_gb: prev.ram_gb,
                new_ram_gb: ram_gb,
                previous_profile_id: prev.id.clone(),
                new_profile_id: new_id,
                dismissed: false,
            };
            history.latest_change = Some(ev.clone());
            return Some(ev);
        }
        return None;
    }

    let cpu_changed = !cpu.is_empty()
        && !prev.cpu_name.is_empty()
        && !cpu.eq_ignore_ascii_case(&prev.cpu_name);
    let gpu_changed = !is_placeholder_gpu(&gpu)
        && !is_placeholder_gpu(&prev.gpu_name)
        && !gpu.eq_ignore_ascii_case(&prev.gpu_name);
    let ram_changed = prev.ram_gb >= 2.0 && ram_gb >= 2.0 && (ram_gb - prev.ram_gb).abs() >= 3.5;

    if !cpu_changed && !gpu_changed && !ram_changed {
        // Same hardware: refresh metadata (e.g. if prev had empty GPU and now real GPU resolved)
        if let Some(ref mut cur) = history.current_profile {
            if is_placeholder_gpu(&cur.gpu_name) && !is_placeholder_gpu(&gpu) {
                cur.gpu_name = gpu;
                cur.gpu_vendor = gpu_vendor.to_string();
                cur.gpu_vram_gb = (gpu_vram_gb * 10.0).round() / 10.0;
                cur.id = new_id;
            }
            cur.last_seen_at = now;
        }
        return None;
    }

    // Genuine hardware upgrade/swap detected! Archive previous profile so per-game % Gain works forever!
    if !is_placeholder_gpu(&prev.gpu_name)
        && !history.previous_profiles.iter().any(|p| p.id == prev.id)
    {
        history.previous_profiles.insert(0, prev.clone());
        history.previous_profiles.truncate(8);
    }

    history.current_profile = Some(new_profile);

    let ev = HardwareChangeEvent {
        id: format!("hwchg-{}", Utc::now().timestamp_millis()),
        detected_at: now,
        cpu_changed,
        gpu_changed,
        ram_changed,
        previous_cpu: prev.cpu_name,
        new_cpu: cpu,
        previous_gpu: prev.gpu_name,
        new_gpu: gpu,
        previous_gpu_vendor: prev.gpu_vendor,
        new_gpu_vendor: gpu_vendor.to_string(),
        previous_ram_gb: prev.ram_gb,
        new_ram_gb: (ram_gb * 10.0).round() / 10.0,
        previous_profile_id: prev.id,
        new_profile_id: new_id,
        dismissed: false,
    };
    history.latest_change = Some(ev.clone());
    Some(ev)
}

/// Merges a newly completed game session's FPS benchmark (`Avg`, `1% Low`, `0.1% Low`) into
/// `game.perf_history` weighted by sample duration for the active hardware profile!
pub fn merge_game_session_benchmark(
    game: &mut Game,
    profile: &HardwareProfile,
    avg_fps: f32,
    low_1_fps: f32,
    low_01_fps: f32,
    sample_seconds: u64,
) {
    let now = Utc::now().to_rfc3339();
    let secs = sample_seconds.max(1);
    if let Some(entry) = game
        .perf_history
        .iter_mut()
        .find(|p| p.profile_id == profile.id)
    {
        let prev_w = entry.total_seconds.max(1) as f64;
        let new_w = secs as f64;
        let tot_w = prev_w + new_w;
        entry.avg_fps = (((entry.avg_fps as f64 * prev_w + avg_fps as f64 * new_w) / tot_w) * 10.0)
            .round() as f32
            / 10.0;
        entry.low_1_fps =
            (((entry.low_1_fps as f64 * prev_w + low_1_fps as f64 * new_w) / tot_w) * 10.0).round()
                as f32
                / 10.0;
        entry.low_01_fps =
            (((entry.low_01_fps as f64 * prev_w + low_01_fps as f64 * new_w) / tot_w) * 10.0)
                .round() as f32
                / 10.0;
        entry.sessions += 1;
        entry.total_seconds += secs;
        entry.updated_at = now;
    } else {
        game.perf_history.insert(
            0,
            GameHardwarePerf {
                profile_id: profile.id.clone(),
                cpu_name: profile.cpu_name.clone(),
                gpu_name: profile.gpu_name.clone(),
                sessions: 1,
                total_seconds: secs,
                avg_fps: (avg_fps * 10.0).round() / 10.0,
                low_1_fps: (low_1_fps * 10.0).round() / 10.0,
                low_01_fps: (low_01_fps * 10.0).round() / 10.0,
                updated_at: now,
            },
        );
        game.perf_history.truncate(8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CustomNewsFeed;

    #[test]
    fn settings_roundtrip_and_atomic_persistence() {
        let dir = std::env::temp_dir().join(format!(
            "primestation_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let storage = Storage::new(dir.clone());

        let mut s = AppSettings::default();
        s.language = "hu".into();
        s.ui_sounds_enabled = false;
        s.boot_sound_enabled = false;
        s.appearance.tile_size = "large".into();
        s.appearance.ui_scale = "largest".into();
        s.appearance.clock_24h = false;
        s.appearance.enable_card_sheen = false;
        s.appearance.enable_focus_pulse = false;
        s.appearance.match_monitor_resolution = false;
        s.dualsense.vigem_activation_mode = "disabled".into();
        s.performance.game_mode_enabled = true;
        s.performance.pause_animations_in_game = true;
        s.performance.disable_blur_in_game = true;
        s.performance.pause_torrents_in_game = true;
        s.performance.eco_mode_always = true;
        s.diagnostic_overlay.enabled = true;
        s.diagnostic_overlay.mode = "detailed".into();
        s.diagnostic_overlay.discreet_layout = "vertical".into();
        s.diagnostic_overlay.show_fps_lows = true;
        s.diagnostic_overlay.position = "top_right".into();
        s.diagnostic_overlay.bg_color = "#0b1224".into();
        s.diagnostic_overlay.bg_opacity = 65;
        s.diagnostic_overlay.show_cpu_per_core = true;
        s.diagnostic_overlay.show_gpu_mem_clock = true;
        s.news_portals = vec!["esport1".into(), "pcguru".into(), "gamestar_hu".into()];
        s.custom_news_feeds.push(CustomNewsFeed {
            id: "custom-1".into(),
            name: "My Gaming Feed".into(),
            url: "https://example.com/rss.xml".into(),
            accent: "#38bdf8".into(),
        });

        storage.save_settings(&s).expect("save settings");
        let loaded = storage.load_settings();
        assert_eq!(loaded.language, "hu");
        assert!(!loaded.ui_sounds_enabled);
        assert!(!loaded.boot_sound_enabled);
        assert_eq!(loaded.appearance.tile_size, "large");
        assert_eq!(loaded.appearance.ui_scale, "largest");
        assert!(!loaded.appearance.clock_24h);

        let stats = LifetimeStats {
            total_uptime_seconds: 12_345,
            total_playtime_minutes: 678,
        };
        storage.save_lifetime_stats(&stats).expect("save stats");
        let loaded_stats = storage.load_lifetime_stats();
        assert_eq!(loaded_stats.total_uptime_seconds, 12_345);
        assert_eq!(loaded_stats.total_playtime_minutes, 678);
        assert!(!loaded.appearance.enable_card_sheen);
        assert!(!loaded.appearance.enable_focus_pulse);
        assert!(!loaded.appearance.match_monitor_resolution);
        assert_eq!(loaded.dualsense.vigem_activation_mode, "disabled");
        assert!(loaded.performance.game_mode_enabled);
        assert!(loaded.performance.pause_torrents_in_game);
        assert!(loaded.performance.eco_mode_always);
        assert!(loaded.diagnostic_overlay.enabled);
        assert_eq!(loaded.diagnostic_overlay.mode, "detailed");
        assert_eq!(loaded.diagnostic_overlay.discreet_layout, "vertical");
        assert_eq!(loaded.diagnostic_overlay.position, "top_right");
        assert_eq!(loaded.diagnostic_overlay.bg_color, "#0b1224");
        assert_eq!(loaded.diagnostic_overlay.bg_opacity, 65);
        assert!(loaded.diagnostic_overlay.show_cpu_per_core);
        assert!(loaded.diagnostic_overlay.show_gpu_mem_clock);
        assert_eq!(loaded.news_portals, vec!["esport1", "pcguru", "gamestar_hu"]);
        assert_eq!(loaded.custom_news_feeds.len(), 1);
        assert_eq!(loaded.custom_news_feeds[0].name, "My Gaming Feed");

        // Verify exact camelCase JSON keys expected by TypeScript frontend
        let raw = fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(raw.contains("\"uiSoundsEnabled\": false"));
        assert!(raw.contains("\"bootSoundEnabled\": false"));
        assert!(raw.contains("\"tileSize\": \"large\""));
        assert!(raw.contains("\"clock24h\": false"));
        assert!(raw.contains("\"gameModeEnabled\": true"));
        assert!(raw.contains("\"pauseTorrentsInGame\": true"));
        assert!(raw.contains("\"ecoModeAlways\": true"));
        assert!(raw.contains("\"diagnosticOverlay\""));
        assert!(raw.contains("\"showCpuPerCore\": true"));
        assert!(raw.contains("\"bgOpacity\": 65"));
        assert!(raw.contains("\"newsPortals\""));
        assert!(raw.contains("\"customNewsFeeds\""));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_gpu_upgrade_and_computes_weighted_perf_history() {
        let mut hist = HardwareProfileHistory::default();

        // 1. Initial registration: Ryzen 5800X3D + RTX 3070 Ti
        let ev0 = reconcile_hardware_profile(
            &mut hist,
            "AMD Ryzen 7 5800X3D 8-Core Processor",
            "NVIDIA GeForce RTX 3070 Ti",
            "nvidia",
            8.0,
            32.0,
        );
        assert!(ev0.is_none());
        let p3070 = hist.current_profile.clone().unwrap();

        // 2. Temporary Microsoft Basic Display Adapter after swapping card before driver install
        let ev_basic = reconcile_hardware_profile(
            &mut hist,
            "AMD Ryzen 7 5800X3D 8-Core Processor",
            "Microsoft Basic Display Adapter",
            "unknown",
            0.0,
            32.0,
        );
        assert!(ev_basic.is_some());
        assert!(ev_basic.unwrap().gpu_changed);
        // Must NOT overwrite RTX 3070 Ti baseline!
        assert_eq!(hist.current_profile.as_ref().unwrap().gpu_name, "NVIDIA GeForce RTX 3070 Ti");

        // 3. New RTX 3080 Ti detected with NVIDIA driver installed -> archives 3070 Ti & emits upgrade event!
        let ev_up = reconcile_hardware_profile(
            &mut hist,
            "AMD Ryzen 7 5800X3D 8-Core Processor",
            "NVIDIA GeForce RTX 3080 Ti",
            "nvidia",
            12.0,
            32.0,
        )
        .expect("GPU upgrade event must fire");
        assert!(ev_up.gpu_changed);
        assert!(!ev_up.cpu_changed);
        assert_eq!(ev_up.previous_gpu, "NVIDIA GeForce RTX 3070 Ti");
        assert_eq!(ev_up.new_gpu, "NVIDIA GeForce RTX 3080 Ti");
        assert_eq!(hist.previous_profiles.len(), 1);
        assert_eq!(hist.previous_profiles[0].id, p3070.id);

        // 4. Weighted multi-session benchmark merge
        let p3080 = hist.current_profile.clone().unwrap();
        let mut game = Game {
            id: "g1".into(),
            title: "Forza Horizon 6".into(),
            sort_title: "forza horizon 6".into(),
            source: crate::models::GameSource::Standalone,
            external_id: None,
            executable_path: None,
            install_dir: None,
            launch_uri: None,
            launch_args: String::new(),
            run_as_admin: false,
            cover_path: None,
            hero_path: None,
            logo_path: None,
            screenshots: vec![],
            videos: vec![],
            description_en: String::new(),
            description_hu: String::new(),
            short_description_en: String::new(),
            short_description_hu: String::new(),
            developer: String::new(),
            publisher: String::new(),
            release_date: String::new(),
            genres: vec![],
            metacritic: None,
            accent_color: "#0070d1".into(),
            playtime_minutes: 0,
            last_played: None,
            added_at: String::new(),
            favorite: false,
            hidden: false,
            metadata_fetched: false,
            metadata_uncertain: false,
            controller_support: "both".into(),
            perf_history: vec![],
        };
        merge_game_session_benchmark(&mut game, &p3070, 80.0, 60.0, 48.0, 600);
        merge_game_session_benchmark(&mut game, &p3080, 110.0, 86.0, 70.0, 300);
        merge_game_session_benchmark(&mut game, &p3080, 120.0, 92.0, 76.0, 300);
        assert_eq!(game.perf_history.len(), 2);
        let cur = game.perf_history.iter().find(|p| p.profile_id == p3080.id).unwrap();
        assert_eq!(cur.sessions, 2);
        assert!((cur.avg_fps - 115.0).abs() < 0.2);
        assert!((cur.low_1_fps - 89.0).abs() < 0.2);
    }
}
