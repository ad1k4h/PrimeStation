use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GameSource {
    Steam,
    Epic,
    Gog,
    Xbox,
    Ubisoft,
    Ea,
    Standalone,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub title: String,
    pub sort_title: String,
    pub source: GameSource,
    pub external_id: Option<String>,
    pub executable_path: Option<String>,
    pub install_dir: Option<String>,
    pub launch_uri: Option<String>,
    pub launch_args: String,
    pub run_as_admin: bool,
    pub cover_path: Option<String>,
    pub hero_path: Option<String>,
    pub logo_path: Option<String>,
    pub screenshots: Vec<String>,
    pub description_en: String,
    pub description_hu: String,
    pub short_description_en: String,
    pub short_description_hu: String,
    pub developer: String,
    pub publisher: String,
    pub release_date: String,
    pub genres: Vec<String>,
    pub metacritic: Option<u32>,
    pub accent_color: String,
    pub playtime_minutes: u64,
    pub last_played: Option<String>,
    pub added_at: String,
    pub favorite: bool,
    pub hidden: bool,
    pub metadata_fetched: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DualSenseSettings {
    pub enabled: bool,
    pub lightbar_mode: String, // "game_sync" | "ps5_blue" | "custom" | "off"
    pub lightbar_color: String,
    pub haptics_enabled: bool,
    pub adaptive_triggers_enabled: bool,
    pub touchpad_mouse_enabled: bool,
}

impl Default for DualSenseSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            lightbar_mode: "game_sync".to_string(),
            lightbar_color: "#0070d1".to_string(),
            haptics_enabled: true,
            adaptive_triggers_enabled: true,
            touchpad_mouse_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TransmissionSettings {
    pub engine_mode: String, // "builtin" (default native PrimeStation BitTorrent) | "external_rpc"
    pub auto_start: bool,
    pub rpc_url: String,
    pub username: String,
    pub password: String,
    pub download_dir: String,
    pub auto_scan_completed: bool,
}

impl Default for TransmissionSettings {
    fn default() -> Self {
        let default_dl = dirs::download_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join("Downloads"))
            .join("PrimeStation")
            .to_string_lossy()
            .to_string();
        Self {
            engine_mode: "builtin".to_string(),
            auto_start: true,
            rpc_url: "http://127.0.0.1:9091/transmission/rpc".to_string(),
            username: String::new(),
            password: String::new(),
            download_dir: default_dl,
            auto_scan_completed: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WidgetSettings {
    pub enabled: bool,
    pub style: String, // "cards" | "compact"
    pub show_cpu: bool,
    pub show_gpu: bool,
    pub show_ram: bool,
    pub show_storage: bool,
    pub show_controller: bool,
    pub show_torrents: bool,
    pub show_clock: bool,
}

impl Default for WidgetSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            style: "cards".to_string(),
            show_cpu: true,
            show_gpu: true,
            show_ram: true,
            show_storage: true,
            show_controller: true,
            show_torrents: true,
            show_clock: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub language: String, // "en" (default) | "hu"
    pub user_name: String,
    pub avatar_color: String,
    pub start_fullscreen: bool,
    pub launch_on_startup: bool,
    pub show_boot_splash: bool,
    pub ui_sound_volume: f32,
    pub ambient_music_enabled: bool,
    pub ambient_music_volume: f32,
    pub scan_folders: Vec<String>,
    pub steamgriddb_api_key: String,
    pub rawg_api_key: String,
    pub github_token: String,
    pub auto_check_updates: bool,
    pub dualsense: DualSenseSettings,
    pub transmission: TransmissionSettings,
    pub widgets: WidgetSettings,
    pub demo_mode: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut default_folders = Vec::new();
        #[cfg(target_os = "windows")]
        {
            for drive in ["C", "D", "E", "F"] {
                let candidate = format!("{}:\\Games", drive);
                if std::path::Path::new(&candidate).exists() {
                    default_folders.push(candidate);
                }
            }
            if let Some(dl) = dirs::download_dir() {
                default_folders.push(dl.to_string_lossy().to_string());
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Some(dl) = dirs::download_dir() {
                default_folders.push(dl.to_string_lossy().to_string());
            }
        }

        Self {
            language: "en".to_string(),
            user_name: "Player 1".to_string(),
            avatar_color: "#0070d1".to_string(),
            start_fullscreen: true,
            launch_on_startup: false,
            show_boot_splash: true,
            ui_sound_volume: 0.85,
            ambient_music_enabled: true,
            ambient_music_volume: 0.25,
            scan_folders: default_folders,
            steamgriddb_api_key: String::new(),
            rawg_api_key: String::new(),
            github_token: String::new(),
            auto_check_updates: true,
            dualsense: DualSenseSettings::default(),
            transmission: TransmissionSettings::default(),
            widgets: WidgetSettings::default(),
            demo_mode: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerStatus {
    pub connected: bool,
    pub name: String,
    pub is_dualsense: bool,
    pub connection_type: String,
    pub battery_percent: u8,
    pub charging: bool,
    pub lightbar_color: String,
}

impl Default for ControllerStatus {
    fn default() -> Self {
        Self {
            connected: false,
            name: String::new(),
            is_dualsense: false,
            connection_type: "none".to_string(),
            battery_percent: 100,
            charging: false,
            lightbar_color: "#0070d1".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DualSenseButtonEvent {
    pub button: String,
    pub pressed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DualSenseTouchEvent {
    pub dx: f32,
    pub dy: f32,
    pub active: bool,
    pub clicked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DualSenseStickEvent {
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub l2: f32,
    pub r2: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFile {
    pub name: String,
    pub length: u64,
    pub bytes_completed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentItem {
    pub id: i64,
    pub hash_string: String,
    pub name: String,
    pub status: i64, // 0=stopped, 1=check_wait, 2=checking, 3=dl_wait, 4=downloading, 5=seed_wait, 6=seeding
    pub percent_done: f64,
    pub total_size: u64,
    pub downloaded_ever: u64,
    pub uploaded_ever: u64,
    pub rate_download: u64,
    pub rate_upload: u64,
    pub eta: i64,
    pub peers_connected: i64,
    pub peers_sending_to_us: i64,
    pub peers_getting_from_us: i64,
    pub upload_ratio: f64,
    pub download_dir: String,
    pub error_string: String,
    pub added_date: i64,
    pub files: Vec<TorrentFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransmissionState {
    pub connected: bool,
    pub daemon_managed: bool,
    pub daemon_available: bool,
    pub engine_name: String,
    pub peer_identity: String,
    pub version: String,
    pub download_speed: u64,
    pub upload_speed: u64,
    pub active_count: usize,
    pub paused_count: usize,
    pub alt_speed_enabled: bool,
    pub download_dir: String,
    pub error: Option<String>,
    pub torrents: Vec<TorrentItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserBookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub category: String,
    pub accent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    pub name: String,
    pub mount_point: String,
    pub available_gb: f64,
    pub total_gb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SensorReading {
    pub label: String,
    pub temp_c: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareTelemetry {
    pub cpu_usage_percent: f32,
    pub cpu_temp_c: Option<f32>,
    pub gpu_name: Option<String>,
    pub gpu_usage_percent: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_vram_used_mb: Option<u64>,
    pub gpu_vram_total_mb: Option<u64>,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_percent: f32,
    pub disk_free_gb: f64,
    pub disk_total_gb: f64,
    pub uptime_seconds: u64,
    pub sensors: Vec<SensorReading>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub os_name: String,
    pub os_version: String,
    pub hostname: String,
    pub cpu_brand: String,
    pub total_memory_gb: f64,
    pub used_memory_gb: f64,
    pub drives: Vec<DriveInfo>,
    pub app_version: String,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    pub total_games: usize,
    pub newly_added: usize,
    pub steam_count: usize,
    pub epic_count: usize,
    pub gog_count: usize,
    pub xbox_count: usize,
    pub standalone_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningGameInfo {
    pub game_id: String,
    pub title: String,
    pub pid: Option<u32>,
    pub started_at: String,
}
