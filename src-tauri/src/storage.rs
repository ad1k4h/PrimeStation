use crate::models::{
    default_user_profile, AppSettings, BrowserBookmark, CapturedMediaItem, Game, GameHardwarePerf,
    GameTrophyProgress, HardwareChangeEvent, HardwareProfile, HardwareProfileHistory,
    LifetimeStats, SaveBackupRecord,
};
use chrono::Utc;
use std::fs;
use std::path::PathBuf;

pub struct Storage {
    pub base_dir: PathBuf,
    pub artwork_dir: PathBuf,
    pub media_dir: PathBuf,
    pub transmission_config_dir: PathBuf,
}

impl Storage {
    pub fn new(app_data_dir: PathBuf) -> Self {
        let artwork_dir = app_data_dir.join("cache").join("artwork");
        let media_dir = app_data_dir.join("media");
        let transmission_config_dir = app_data_dir.join("transmission");
        let _ = fs::create_dir_all(&app_data_dir);
        let _ = fs::create_dir_all(&artwork_dir);
        let _ = fs::create_dir_all(&media_dir);
        let _ = fs::create_dir_all(&transmission_config_dir);

        Self {
            base_dir: app_data_dir,
            artwork_dir,
            media_dir,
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

    fn media_path(&self) -> PathBuf {
        self.base_dir.join("captured_media.json")
    }

    fn trophies_path(&self) -> PathBuf {
        self.base_dir.join("trophies.json")
    }

    fn vault_records_path(&self) -> PathBuf {
        self.base_dir.join("save_vault_records.json")
    }

    pub fn load_captured_media(&self) -> Vec<CapturedMediaItem> {
        if let Ok(raw) = fs::read_to_string(self.media_path()) {
            if let Ok(list) = serde_json::from_str::<Vec<CapturedMediaItem>>(&raw) {
                return list;
            }
        }
        Vec::new()
    }

    pub fn save_captured_media(&self, list: &[CapturedMediaItem]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
        self.atomic_write(self.media_path(), &json)
    }

    pub fn load_trophies(&self) -> Vec<GameTrophyProgress> {
        if let Ok(raw) = fs::read_to_string(self.trophies_path()) {
            if let Ok(list) = serde_json::from_str::<Vec<GameTrophyProgress>>(&raw) {
                return list;
            }
        }
        Vec::new()
    }

    pub fn save_trophies(&self, list: &[GameTrophyProgress]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
        self.atomic_write(self.trophies_path(), &json)
    }

    pub fn load_vault_records(&self) -> Vec<SaveBackupRecord> {
        if let Ok(raw) = fs::read_to_string(self.vault_records_path()) {
            if let Ok(list) = serde_json::from_str::<Vec<SaveBackupRecord>>(&raw) {
                return list;
            }
        }
        Vec::new()
    }

    pub fn save_vault_records(&self, list: &[SaveBackupRecord]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
        self.atomic_write(self.vault_records_path(), &json)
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

    /// Returns the permanent machine installation UUID stored in `install_id.txt`.
    /// Migrates any existing ID from `settings.json` once, and NEVER changes across auto-updates!
    pub fn ensure_persistent_install_id(&self, existing: Option<&str>) -> String {
        let id_path = self.base_dir.join("install_id.txt");
        if let Ok(saved) = fs::read_to_string(&id_path) {
            let trimmed = saved.trim();
            if trimmed.len() >= 8 {
                return trimmed.to_string();
            }
        }
        let chosen = existing
            .map(str::trim)
            .filter(|s| s.len() >= 8)
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let _ = fs::write(&id_path, &chosen);
        chosen
    }

    pub fn load_settings(&self) -> AppSettings {
        let path = self.settings_path();
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(mut settings) = serde_json::from_str::<AppSettings>(&raw) {
                    if settings.profiles.is_empty() {
                        let mut def = default_user_profile();
                        def.name = settings.user_name.clone();
                        def.avatar_color = settings.avatar_color.clone();
                        def.wallpaper_preset = settings.appearance.wallpaper_preset.clone();
                        def.accent_color = settings.appearance.accent_color.clone();
                        def.controller_lightbar_color = settings.dualsense.lightbar_color.clone();
                        def.controller_p2_color = settings.dualsense.p2_lightbar_color.clone();
                        def.controller_speaker_volume = settings.dualsense.speaker_volume;
                        settings.active_profile_id = def.id.clone();
                        settings.profiles.push(def);
                    } else if settings.profiles.len() == 1
                        && settings.profiles[0].id == "default"
                        && settings.profiles[0].name == "Player 1"
                        && !settings.user_name.trim().is_empty()
                        && settings.user_name != "Player 1"
                    {
                        settings.profiles[0].name = settings.user_name.clone();
                        settings.profiles[0].avatar_color = settings.avatar_color.clone();
                    }
                    let existing_hint = if raw.contains("\"installId\"") && !settings.install_id.trim().is_empty() {
                        Some(settings.install_id.as_str())
                    } else {
                        None
                    };
                    let permanent_id = self.ensure_persistent_install_id(existing_hint);
                    if settings.install_id != permanent_id || !raw.contains("\"installId\"") {
                        settings.install_id = permanent_id;
                        let _ = self.save_settings(&settings);
                    }
                    return settings;
                }
            }
            // File exists but couldn't be parsed cleanly: return defaults WITHOUT wiping the user's file!
            let mut def = AppSettings::default();
            def.install_id = self.ensure_persistent_install_id(None);
            return def;
        }
        let mut defaults = AppSettings::default();
        defaults.install_id = self.ensure_persistent_install_id(None);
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
            if let Ok(bookmarks) = serde_json::from_str::<Vec<BrowserBookmark>>(&raw) {
                if !bookmarks.is_empty() {
                    // Preserve existing user bookmarks verbatim without injecting extra items!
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
            id: "google".into(),
            title: "Google".into(),
            url: "https://www.google.com".into(),
            category: "web".into(),
            accent: "#4285f4".into(),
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
        || l.contains("microsoft basic")
        || l.contains("basic display")
        || l.contains("basic render")
        || l.contains("standard vga")
        || l.contains("generic pnp")
        || l.contains("remote display")
        || l.contains("virtual display")
        || l.contains("parsec virtual")
        || l.contains("iddsample")
        || l.contains("luminoncore")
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

    // Transient fallback / virtual / display-switch GPU readings (e.g. "Microsoft Basic Display Adapter"
    // or "Microsoft Basic Render Driver" during monitor mode change or HDMI handshake) must NEVER
    // trigger a false-positive "Hardware Changed" alert or overwrite the real GPU baseline!
    if is_placeholder_gpu(&gpu) {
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

/// Merges a newly completed game session's deep FPS + Hardware Telemetry benchmark into
/// `game.perf_history` weighted by sample duration for the active hardware profile!
pub fn merge_game_session_benchmark(
    game: &mut Game,
    profile: &HardwareProfile,
    bench: &crate::fps_tracker::SessionBenchmarkResult,
    hw: &crate::diagnostic_hud::SessionHardwareSummary,
) {
    let now = Utc::now().to_rfc3339();
    let secs = bench.sample_seconds.max(1);

    // Also keep the game's top-level graphics API & detected tech tags enriched!
    if hw.graphics_api.is_some() {
        game.graphics_api = hw.graphics_api.clone();
    }
    if !hw.detected_tech.is_empty() {
        for tag in &hw.detected_tech {
            if !game.detected_tech.iter().any(|t| t == tag) {
                game.detected_tech.push(tag.clone());
            }
        }
    }

    let blend_opt = |prev: Option<f32>, next: Option<f32>, pw: f64, nw: f64| -> Option<f32> {
        match (prev, next) {
            (Some(a), Some(b)) => Some((((a as f64 * pw + b as f64 * nw) / (pw + nw)) * 10.0).round() as f32 / 10.0),
            (None, Some(b)) => Some(b),
            (Some(a), None) => Some(a),
            (None, None) => None,
        }
    };
    let max_opt = |prev: Option<f32>, next: Option<f32>| -> Option<f32> {
        match (prev, next) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (None, Some(b)) => Some(b),
            (Some(a), None) => Some(a),
            (None, None) => None,
        }
    };

    let merged_tech = if !hw.detected_tech.is_empty() {
        hw.detected_tech.clone()
    } else {
        game.detected_tech.clone()
    };
    let merged_api = hw.graphics_api.clone().or_else(|| game.graphics_api.clone());

    if let Some(entry) = game
        .perf_history
        .iter_mut()
        .find(|p| p.profile_id == profile.id)
    {
        let prev_w = entry.total_seconds.max(1) as f64;
        let new_w = secs as f64;
        let tot_w = prev_w + new_w;
        entry.avg_fps = (((entry.avg_fps as f64 * prev_w + bench.avg_fps as f64 * new_w) / tot_w) * 10.0)
            .round() as f32
            / 10.0;
        entry.low_1_fps =
            (((entry.low_1_fps as f64 * prev_w + bench.low_1_fps as f64 * new_w) / tot_w) * 10.0).round()
                as f32
                / 10.0;
        entry.low_01_fps =
            (((entry.low_01_fps as f64 * prev_w + bench.low_01_fps as f64 * new_w) / tot_w) * 10.0)
                .round() as f32
                / 10.0;
        entry.max_fps = max_opt(entry.max_fps, Some(bench.max_fps));
        entry.avg_frametime_ms = blend_opt(entry.avg_frametime_ms, Some(bench.avg_frametime_ms), prev_w, new_w);
        entry.p99_frametime_ms = blend_opt(entry.p99_frametime_ms, Some(bench.p99_frametime_ms), prev_w, new_w);
        entry.smoothness_score = Some(match entry.smoothness_score {
            Some(prev_s) => ((prev_s as f64 * prev_w + bench.smoothness_score as f64 * new_w) / tot_w).round() as u8,
            None => bench.smoothness_score,
        });
        if entry.fps_buckets.len() == 5 {
            for i in 0..5 {
                entry.fps_buckets[i] =
                    ((entry.fps_buckets[i] as f64 * prev_w + bench.fps_buckets[i] as f64 * new_w) / tot_w)
                        .round() as u8;
            }
        } else {
            entry.fps_buckets = bench.fps_buckets.to_vec();
        }
        entry.avg_gpu_temp_c = blend_opt(entry.avg_gpu_temp_c, hw.avg_gpu_temp_c, prev_w, new_w);
        entry.max_gpu_temp_c = max_opt(entry.max_gpu_temp_c, hw.max_gpu_temp_c);
        entry.avg_cpu_temp_c = blend_opt(entry.avg_cpu_temp_c, hw.avg_cpu_temp_c, prev_w, new_w);
        entry.max_cpu_temp_c = max_opt(entry.max_cpu_temp_c, hw.max_cpu_temp_c);
        entry.avg_gpu_usage_pct = blend_opt(entry.avg_gpu_usage_pct, hw.avg_gpu_usage_pct, prev_w, new_w);
        entry.avg_cpu_usage_pct = blend_opt(entry.avg_cpu_usage_pct, hw.avg_cpu_usage_pct, prev_w, new_w);
        entry.peak_vram_mb = match (entry.peak_vram_mb, hw.peak_vram_mb) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (None, Some(b)) => Some(b),
            (Some(a), None) => Some(a),
            (None, None) => None,
        };
        entry.avg_gpu_power_w = blend_opt(entry.avg_gpu_power_w, hw.avg_gpu_power_w, prev_w, new_w);
        if merged_api.is_some() {
            entry.graphics_api = merged_api;
        }
        for tag in merged_tech {
            if !entry.detected_tech.iter().any(|t| t == &tag) {
                entry.detected_tech.push(tag);
            }
        }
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
                avg_fps: (bench.avg_fps * 10.0).round() / 10.0,
                low_1_fps: (bench.low_1_fps * 10.0).round() / 10.0,
                low_01_fps: (bench.low_01_fps * 10.0).round() / 10.0,
                max_fps: Some(bench.max_fps),
                avg_frametime_ms: Some(bench.avg_frametime_ms),
                p99_frametime_ms: Some(bench.p99_frametime_ms),
                smoothness_score: Some(bench.smoothness_score),
                fps_buckets: bench.fps_buckets.to_vec(),
                avg_gpu_temp_c: hw.avg_gpu_temp_c,
                max_gpu_temp_c: hw.max_gpu_temp_c,
                avg_cpu_temp_c: hw.avg_cpu_temp_c,
                max_cpu_temp_c: hw.max_cpu_temp_c,
                avg_gpu_usage_pct: hw.avg_gpu_usage_pct,
                avg_cpu_usage_pct: hw.avg_cpu_usage_pct,
                peak_vram_mb: hw.peak_vram_mb,
                avg_gpu_power_w: hw.avg_gpu_power_w,
                graphics_api: merged_api,
                detected_tech: merged_tech,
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

        // 2. Transient Microsoft Basic Display Adapter during monitor mode switch -> MUST NOT trigger false alert!
        let ev_basic = reconcile_hardware_profile(
            &mut hist,
            "AMD Ryzen 7 5800X3D 8-Core Processor",
            "Microsoft Basic Display Adapter",
            "unknown",
            0.0,
            32.0,
        );
        assert!(ev_basic.is_none());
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
            tile_path: None,
            tile_crop: None,
            install_size_bytes: None,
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
            detected_tech: vec![],
            graphics_api: None,
            exe_candidates: vec![],
            exe_uncertain: false,
            exe_confirmed: false,
            hltb: None,
            custom_save_dir: None,
        };
        let mk_bench = |avg: f32, l1: f32, l01: f32, secs: u64| crate::fps_tracker::SessionBenchmarkResult {
            avg_fps: avg,
            low_1_fps: l1,
            low_01_fps: l01,
            max_fps: avg + 25.0,
            avg_frametime_ms: 1000.0 / avg,
            p99_frametime_ms: 1000.0 / l1,
            smoothness_score: 92,
            fps_buckets: [0, 5, 25, 45, 25],
            total_frames: (avg as u64) * secs,
            sample_seconds: secs,
        };
        let hw_sum = crate::diagnostic_hud::SessionHardwareSummary {
            avg_gpu_temp_c: Some(66.0),
            max_gpu_temp_c: Some(71.0),
            avg_cpu_temp_c: Some(62.0),
            max_cpu_temp_c: Some(68.0),
            avg_gpu_usage_pct: Some(97.0),
            avg_cpu_usage_pct: Some(36.0),
            peak_vram_mb: Some(7420),
            avg_gpu_power_w: Some(265.0),
            graphics_api: Some("DX12".into()),
            detected_tech: vec!["DLSS".into(), "DLSS Frame Gen".into()],
        };
        merge_game_session_benchmark(&mut game, &p3070, &mk_bench(80.0, 60.0, 48.0, 600), &hw_sum);
        merge_game_session_benchmark(&mut game, &p3080, &mk_bench(110.0, 86.0, 70.0, 300), &hw_sum);
        merge_game_session_benchmark(&mut game, &p3080, &mk_bench(120.0, 92.0, 76.0, 300), &hw_sum);
        assert_eq!(game.perf_history.len(), 2);
        let cur = game.perf_history.iter().find(|p| p.profile_id == p3080.id).unwrap();
        assert_eq!(cur.sessions, 2);
        assert!((cur.avg_fps - 115.0).abs() < 0.2);
        assert!((cur.low_1_fps - 89.0).abs() < 0.2);
        assert_eq!(cur.graphics_api.as_deref(), Some("DX12"));
        assert!(cur.detected_tech.contains(&"DLSS".to_string()));
        assert_eq!(cur.peak_vram_mb, Some(7420));
    }

    #[test]
    fn preserves_window_cursor_and_ribbon_settings_with_legacy_defaults() {
        // Legacy settings JSON missing Build #51 fields must seamlessly receive safe defaults
        let legacy: AppSettings = serde_json::from_str(r#"{"language":"hu","startFullscreen":true}"#)
            .expect("deserialize legacy settings");
        assert!(legacy.always_on_top);
        assert!(legacy.force_game_on_top);
        assert!(legacy.keep_console_foreground_guard);
        assert!(legacy.cursor_auto_hide);
        assert_eq!(legacy.cursor_auto_hide_seconds, 3);
        assert_eq!(legacy.appearance.ribbon_animation, "ps5_bounce");
        assert_eq!(legacy.dualsense.speaker_volume, 50);
        assert!(legacy.performance.auto_pause_game_on_overlay);
        assert!(!legacy.onboarding_completed);

        // Custom overrides must serialize & deserialize verbatim
        let mut custom = AppSettings::default();
        custom.always_on_top = false;
        custom.force_game_on_top = false;
        custom.keep_console_foreground_guard = false;
        custom.cursor_auto_hide = true;
        custom.cursor_auto_hide_seconds = 5;
        custom.appearance.ribbon_animation = "elastic_pop".into();
        custom.onboarding_completed = true;
        let json = serde_json::to_string(&custom).expect("serialize custom settings");
        let parsed: AppSettings = serde_json::from_str(&json).expect("deserialize custom settings");
        assert!(!parsed.always_on_top);
        assert!(!parsed.force_game_on_top);
        assert!(!parsed.keep_console_foreground_guard);
        assert!(parsed.cursor_auto_hide);
        assert_eq!(parsed.cursor_auto_hide_seconds, 5);
        assert_eq!(parsed.appearance.ribbon_animation, "elastic_pop");
        assert!(parsed.onboarding_completed);
    }
}
