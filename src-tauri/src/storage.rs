use crate::models::{AppSettings, BrowserBookmark, Game, LifetimeStats};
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
}
