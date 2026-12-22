use crate::models::{AppSettings, BrowserBookmark, Game};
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

    pub fn load_settings(&self) -> AppSettings {
        let path = self.settings_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(settings) = serde_json::from_str::<AppSettings>(&raw) {
                return settings;
            }
        }
        let defaults = AppSettings::default();
        let _ = self.save_settings(&defaults);
        defaults
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
        fs::write(self.settings_path(), json).map_err(|e| e.to_string())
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
        fs::write(self.games_path(), json).map_err(|e| e.to_string())
    }

    pub fn load_bookmarks(&self) -> Vec<BrowserBookmark> {
        let path = self.bookmarks_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(bookmarks) = serde_json::from_str::<Vec<BrowserBookmark>>(&raw) {
                if !bookmarks.is_empty() {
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
        fs::write(self.bookmarks_path(), json).map_err(|e| e.to_string())
    }
}

pub fn default_bookmarks() -> Vec<BrowserBookmark> {
    vec![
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
