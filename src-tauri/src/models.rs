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
pub struct GameVideo {
    pub title: String,
    pub thumbnail: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameHardwarePerf {
    pub profile_id: String,
    pub cpu_name: String,
    pub gpu_name: String,
    pub sessions: u32,
    pub total_seconds: u64,
    pub avg_fps: f32,
    pub low_1_fps: f32,
    pub low_01_fps: f32,
    #[serde(default)]
    pub max_fps: Option<f32>,
    #[serde(default)]
    pub avg_frametime_ms: Option<f32>,
    #[serde(default)]
    pub p99_frametime_ms: Option<f32>,
    /// 0..=100 frametime smoothness / pacing stability score
    #[serde(default)]
    pub smoothness_score: Option<u8>,
    /// Percentage distribution across `[<30, 30-59, 60-89, 90-119, 120+]` FPS
    #[serde(default)]
    pub fps_buckets: Vec<u8>,
    #[serde(default)]
    pub avg_gpu_temp_c: Option<f32>,
    #[serde(default)]
    pub max_gpu_temp_c: Option<f32>,
    #[serde(default)]
    pub avg_cpu_temp_c: Option<f32>,
    #[serde(default)]
    pub max_cpu_temp_c: Option<f32>,
    #[serde(default)]
    pub avg_gpu_usage_pct: Option<f32>,
    #[serde(default)]
    pub avg_cpu_usage_pct: Option<f32>,
    #[serde(default)]
    pub peak_vram_mb: Option<u64>,
    #[serde(default)]
    pub avg_gpu_power_w: Option<f32>,
    #[serde(default)]
    pub graphics_api: Option<String>,
    #[serde(default)]
    pub detected_tech: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HardwareProfile {
    pub id: String,
    pub cpu_name: String,
    pub gpu_name: String,
    pub gpu_vendor: String,
    pub gpu_vram_gb: f32,
    pub ram_gb: f32,
    pub first_seen_at: String,
    pub last_seen_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareChangeEvent {
    pub id: String,
    pub detected_at: String,
    pub cpu_changed: bool,
    pub gpu_changed: bool,
    pub ram_changed: bool,
    pub previous_cpu: String,
    pub new_cpu: String,
    pub previous_gpu: String,
    pub new_gpu: String,
    pub previous_gpu_vendor: String,
    pub new_gpu_vendor: String,
    pub previous_ram_gb: f32,
    pub new_ram_gb: f32,
    pub previous_profile_id: String,
    pub new_profile_id: String,
    #[serde(default)]
    pub dismissed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HardwareProfileHistory {
    pub current_profile: Option<HardwareProfile>,
    #[serde(default)]
    pub previous_profiles: Vec<HardwareProfile>,
    #[serde(default)]
    pub latest_change: Option<HardwareChangeEvent>,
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
    #[serde(default)]
    pub launch_args: String,
    #[serde(default)]
    pub run_as_admin: bool,
    pub cover_path: Option<String>,
    pub hero_path: Option<String>,
    pub logo_path: Option<String>,
    #[serde(default)]
    pub tile_path: Option<String>,
    #[serde(default)]
    pub tile_crop: Option<TileCrop>,
    #[serde(default)]
    pub install_size_bytes: Option<u64>,
    #[serde(default)]
    pub screenshots: Vec<String>,
    #[serde(default)]
    pub videos: Vec<GameVideo>,
    #[serde(default)]
    pub description_en: String,
    #[serde(default)]
    pub description_hu: String,
    #[serde(default)]
    pub short_description_en: String,
    #[serde(default)]
    pub short_description_hu: String,
    #[serde(default)]
    pub developer: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub genres: Vec<String>,
    pub metacritic: Option<u32>,
    #[serde(default = "default_accent")]
    pub accent_color: String,
    #[serde(default)]
    pub playtime_minutes: u64,
    pub last_played: Option<String>,
    pub added_at: String,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub metadata_fetched: bool,
    #[serde(default)]
    pub metadata_uncertain: bool,
    /// Per-game controller support declaration for automatic virtual controller input translation:
    /// `"both"` (native Xbox + DualShock/DualSense, no translation),
    /// `"xbox"` (Xbox / XInput only -> translates DualSense/DS4 to virtual Xbox 360),
    /// `"playstation"` (DualShock/DualSense only -> translates Xbox controller to virtual DUALSHOCK 4).
    #[serde(default = "default_controller_support")]
    pub controller_support: String,
    /// Per-hardware-configuration recorded FPS benchmarks (`Avg FPS`, `1% Low`, `0.1% Low`, thermals, upscalers)
    #[serde(default)]
    pub perf_history: Vec<GameHardwarePerf>,
    /// Detected rendering & upscaling technologies in the game install / runtime (`DLSS`, `Frame Gen`, `FSR 3`, `XeSS`, `Reflex`, `DirectStorage`)
    #[serde(default)]
    pub detected_tech: Vec<String>,
    /// Detected graphics API (`DX12`, `Vulkan`, `DX11`, etc.)
    #[serde(default)]
    pub graphics_api: Option<String>,
    /// Ranked plausible launch executables found inside the game root (best first).
    #[serde(default)]
    pub exe_candidates: Vec<String>,
    /// True when the scanner could not confidently pick a single launch executable.
    #[serde(default)]
    pub exe_uncertain: bool,
    /// True once the user explicitly confirmed / picked the launch executable (never re-prompt).
    #[serde(default)]
    pub exe_confirmed: bool,
    /// Cached HowLongToBeat completion time estimates (Main / Main+Extra / Completionist).
    #[serde(default)]
    pub hltb: Option<HowLongToBeatInfo>,
    /// User-selected custom save folder override for per-profile Save Data Pool & Save Vault sync.
    #[serde(default)]
    pub custom_save_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HowLongToBeatInfo {
    pub main_hours: Option<f32>,
    pub main_extra_hours: Option<f32>,
    pub completionist_hours: Option<f32>,
    #[serde(default)]
    pub matched_name: String,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub fetched_at: String,
}

/// One selectable launch executable for the "Choose the real launcher" picker.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExeCandidate {
    pub path: String,
    pub relative_path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub score: i64,
    pub recommended: bool,
    pub current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TileCrop {
    /// Horizontal pan offset (-100.0 ..= 100.0, 0 = centered)
    #[serde(default)]
    pub offset_x: f32,
    /// Vertical pan offset (-100.0 ..= 100.0, 0 = centered)
    #[serde(default)]
    pub offset_y: f32,
    /// Zoom multiplier (0.45 ..= 3.0; 1.0 = full-bleed cover fit, < 1.0 zooms out to fit entire cover)
    #[serde(default = "default_tile_zoom")]
    pub zoom: f32,
    /// Which artwork source to use: `"cover"` (default) | `"hero"`
    #[serde(default = "default_tile_source")]
    pub source: String,
}

fn default_tile_zoom() -> f32 {
    1.0
}

fn default_tile_source() -> String {
    "cover".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataCandidate {
    pub provider: String, // "steam" | "epic" | "gog"
    pub external_id: String,
    pub title: String,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub release_date: String,
    pub developer: String,
    pub score: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExcludedGame {
    pub id: String,
    pub title: String,
    pub source: GameSource,
    pub external_id: Option<String>,
    pub executable_path: Option<String>,
    pub install_dir: Option<String>,
}

fn default_accent() -> String {
    "#0070d1".to_string()
}

fn default_controller_support() -> String {
    "both".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VirtualControllerDriverStatus {
    pub installed: bool,
    pub supported: bool,
    pub active_mode: String, // "none" | "ps_to_xbox" | "xbox_to_ps"
    pub target_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverUpdateItem {
    pub id: String,
    pub name: String,
    pub category: String, // "gpu" | "controller" | "sensor"
    pub vendor: String,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_date: Option<String>,
    pub download_url: Option<String>,
    pub info_url: Option<String>,
    pub install_kind: String, // "vigembus" | "pawnio" | "ps_accessories" | "direct_exe" | "open_url" | "xbox_app"
    pub summary_en: String,
    pub summary_hu: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DualSenseSettings {
    pub enabled: bool,
    pub lightbar_mode: String, // "game_sync" | "ps5_blue" | "custom" | "off"
    pub lightbar_color: String,
    pub haptics_enabled: bool,
    pub adaptive_triggers_enabled: bool,
    pub touchpad_mouse_enabled: bool,
    /// Built-in DualSense / DualShock controller speaker volume (0–100%, default 50% so it's never deafening!).
    pub speaker_volume: u8,
    /// Customizable button combination held simultaneously to toggle Forced Controller-Mouse Mode.
    /// Default: `["dpad_down", "touchpad", "r2"]` (zero conflict with in-game Touchpad menus!).
    pub mouse_mode_combo: Vec<String>,
    /// Hold duration in seconds (0.5 – 10.0, default 3.0s) required to toggle Forced Mouse Mode.
    pub mouse_mode_hold_seconds: f32,
    /// Which connected controller(s) control the PrimeStation console UI:
    /// `"both"` (default — P1 & P2 both navigate), `"p1"` (Slot 1 only), or `"p2"` (Slot 2 only, with auto-fallback if P2 disconnects).
    pub primary_controller_mode: String,
    /// Player 2 controller lightbar color (default crimson red `#e11d48` to distinguish from Player 1 blue!).
    pub p2_lightbar_color: String,
    /// Master switch for per-game automatic virtual controller input translation (ViGEmBus).
    pub input_translation_enabled: bool,
    /// Translate DualSense / DUALSHOCK 4 -> virtual Xbox 360 (XInput) for Xbox-only games.
    pub translate_ps_to_xbox: bool,
    /// Translate Xbox controllers -> virtual DUALSHOCK 4 for DualShock/DualSense-only games.
    pub translate_xbox_to_ps: bool,
    /// Forward virtual controller rumble feedback back to the physical controller.
    pub translation_rumble_passthrough: bool,
    /// When ViGEmBus virtual controller emulation activates:
    /// `"on_demand"` (default — native ALWAYS preferred; activates ONLY for the duration of a game that requires it!)
    /// `"always"` (keep virtual Xbox 360 active whenever a Sony controller is connected)
    /// `"disabled"` (strictly native only; never attach ViGEmBus)
    pub vigem_activation_mode: String,
}

impl Default for DualSenseSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            lightbar_mode: "game_sync".to_string(),
            lightbar_color: "#0070d1".to_string(),
            haptics_enabled: true,
            adaptive_triggers_enabled: false,
            touchpad_mouse_enabled: true,
            speaker_volume: 50,
            mouse_mode_combo: vec![
                "dpad_down".to_string(),
                "touchpad".to_string(),
                "r2".to_string(),
            ],
            mouse_mode_hold_seconds: 3.0,
            primary_controller_mode: "both".to_string(),
            p2_lightbar_color: "#e11d48".to_string(),
            input_translation_enabled: true,
            translate_ps_to_xbox: true,
            translate_xbox_to_ps: true,
            translation_rumble_passthrough: true,
            vigem_activation_mode: "on_demand".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TransmissionSettings {
    pub engine_mode: String, // "builtin" | "external_rpc"
    pub auto_start: bool,
    pub rpc_url: String,
    pub username: String,
    pub password: String,
    pub download_dir: String,
    pub download_dirs: Vec<String>,
    pub auto_scan_completed: bool,
    // Advanced Built-in PrimeTorrent Engine settings
    pub max_download_kbps: u32,        // 0 = unlimited
    pub max_upload_kbps: u32,          // 0 = unlimited
    pub peer_limit: usize,             // max peer connections per torrent
    pub max_active_torrents: usize,    // 0 = unlimited
    pub worker_threads: usize,         // max active worker threads
    pub listen_port: u16,              // 0 = random, default 6881
    pub enable_dht: bool,
    pub enable_upnp: bool,
    pub enable_utp: bool,
    pub enable_lsd: bool,
    pub ipv4_only: bool,
    pub concurrent_init_limit: usize,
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
            download_dir: default_dl.clone(),
            download_dirs: vec![default_dl],
            auto_scan_completed: false,
            max_download_kbps: 0,
            max_upload_kbps: 0,
            peer_limit: 50,
            max_active_torrents: 3,
            worker_threads: 2,
            listen_port: 6881,
            enable_dht: true,
            enable_upnp: false,
            enable_utp: false,
            enable_lsd: false,
            ipv4_only: true,
            concurrent_init_limit: 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WidgetSettings {
    // PS5 Welcome Hub / Dashboard tile widgets
    pub show_performance: bool,
    pub show_storage: bool,
    pub show_controller: bool,
    pub show_torrents: bool,
    pub show_trophies: bool,
    pub show_recent_games: bool,
    pub show_news: bool,
    // Top-right status bar pinned mini-widgets
    pub top_bar_cpu_temp: bool,
    pub top_bar_gpu_temp: bool,
    pub top_bar_ram: bool,
    pub top_bar_torrent_speed: bool,
}

impl Default for WidgetSettings {
    fn default() -> Self {
        Self {
            show_performance: true,
            show_storage: true,
            show_controller: true,
            show_torrents: true,
            show_trophies: true,
            show_recent_games: true,
            show_news: true,
            top_bar_cpu_temp: true,
            top_bar_gpu_temp: true,
            top_bar_ram: false,
            top_bar_torrent_speed: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceSettings {
    pub wallpaper_preset: String, // "ps5_cobalt" | "ps5_gold" | "cyber_neon" | "aurora_emerald" | "crimson_eclipse" | "cosmic_nebula" | "obsidian_minimal" | "custom"
    pub custom_wallpaper_path: Option<String>,
    pub animation_style: String,  // "silk_waves" | "stardust" | "aurora" | "grid_pulse" | "none"
    pub ribbon_animation: String, // "ps5_bounce" | "elastic_pop" | "jelly_squash" | "tilt_3d" | "float_levitate" | "neon_pulse" | "classic_smooth"
    pub animation_speed: String,  // "low" | "normal" | "high"
    pub particle_density: String, // "off" | "low" | "medium" | "high"
    pub glass_blur: String,       // "subtle" | "standard" | "frosted"
    pub accent_color: String,
    pub tile_size: String,        // "compact" | "standard" | "large"
    pub ui_scale: String,         // "small" (default) | "large" | "largest"
    pub clock_24h: bool,
    pub enable_card_sheen: bool,
    pub enable_focus_pulse: bool,
    /// Opt-in 18+ / NSFW wallpapers toggle (STRICTLY OFF by default!)
    pub allow_nsfw_wallpapers: bool,
    /// Optional free Wallhaven.cc API key for full 18+ purity=111 access when allow_nsfw_wallpapers is enabled
    pub wallhaven_api_key: String,
    /// Filter online wallpapers to best match active monitor native resolution (e.g. 3840x2160) — ON by default!
    pub match_monitor_resolution: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            wallpaper_preset: "ps5_cobalt".to_string(),
            custom_wallpaper_path: None,
            animation_style: "silk_waves".to_string(),
            ribbon_animation: "ps5_bounce".to_string(),
            animation_speed: "normal".to_string(),
            particle_density: "medium".to_string(),
            glass_blur: "standard".to_string(),
            accent_color: "#0070d1".to_string(),
            tile_size: "standard".to_string(),
            ui_scale: "small".to_string(),
            clock_24h: true,
            enable_card_sheen: false,
            enable_focus_pulse: false,
            allow_nsfw_wallpapers: false,
            wallhaven_api_key: String::new(),
            match_monitor_resolution: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagnosticOverlaySettings {
    pub enabled: bool,
    /// "discreet" | "normal" | "detailed"
    pub mode: String,
    /// "top_left" | "top_right" | "top_center" | "bottom_left" | "bottom_right"
    pub position: String,
    /// "horizontal" | "vertical" (used in discreet mode)
    pub discreet_layout: String,
    /// Visual scale multiplier: 0.75..=1.50
    pub scale: f32,
    /// Background color hex (e.g. "#060912")
    pub bg_color: String,
    /// Background opacity 0..=100
    pub bg_opacity: u8,
    /// "always" | "in_game_only"
    pub visibility: String,
    /// Refresh interval in ms (250 | 500 | 1000)
    pub refresh_ms: u32,
    // Individual metric toggles
    pub show_fps: bool,
    pub show_fps_lows: bool,
    pub show_frametime: bool,
    pub show_gpu_temp: bool,
    pub show_gpu_usage: bool,
    pub show_gpu_clock: bool,
    pub show_gpu_mem_clock: bool,
    pub show_gpu_fan: bool,
    pub show_gpu_power: bool,
    pub show_vram: bool,
    pub show_cpu_temp: bool,
    pub show_cpu_usage: bool,
    pub show_cpu_clock: bool,
    pub show_cpu_per_core: bool,
    pub show_ram: bool,
}

impl Default for DiagnosticOverlaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: "normal".to_string(),
            position: "top_left".to_string(),
            discreet_layout: "horizontal".to_string(),
            scale: 1.0,
            bg_color: "#060912".to_string(),
            bg_opacity: 42,
            visibility: "in_game_only".to_string(),
            refresh_ms: 500,
            show_fps: true,
            show_fps_lows: true,
            show_frametime: true,
            show_gpu_temp: true,
            show_gpu_usage: true,
            show_gpu_clock: true,
            show_gpu_mem_clock: false,
            show_gpu_fan: true,
            show_gpu_power: false,
            show_vram: true,
            show_cpu_temp: true,
            show_cpu_usage: true,
            show_cpu_clock: true,
            show_cpu_per_core: false,
            show_ram: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PerformanceSettings {
    /// Master switch: minimize PrimeStation CPU/GPU/RAM/IO load automatically while a game is running
    pub game_mode_enabled: bool,
    /// Freeze background canvas, Framer Motion springs, CSS animations & trailers while in-game
    pub pause_animations_in_game: bool,
    /// Disable GPU-heavy backdrop-filter glass blur shaders while in-game
    pub disable_blur_in_game: bool,
    /// Suspend heavy Dashboard rendering, hardware telemetry & network polling while in-game
    pub suspend_dashboard_in_game: bool,
    /// Minimize PrimeStation window on game launch so DWM skips compositing behind the game
    pub minimize_on_game_launch: bool,
    /// Lower PrimeStation OS process priority & trim working set RAM on Windows while playing
    pub lower_process_priority_in_game: bool,
    /// Suspend ambient console audio DSP while playing
    pub suspend_audio_in_game: bool,
    /// Suppress gameplay HID stick/button/touch IPC wakeups while in-game (keeps PS long-press overlay active!)
    pub reduce_controller_polling_in_game: bool,
    /// Automatically pause active PrimeTorrent downloads/uploads while playing & resume on game exit
    pub pause_torrents_in_game: bool,
    /// Slow background PrimeTorrent status polling from 4s to 25s while playing
    pub reduce_torrent_polling_in_game: bool,
    /// Optional Eco Mode: keep animations & heavy blur disabled even on the Dashboard (for low-end PCs)
    pub eco_mode_always: bool,
    /// Automatically sends a safe Pause (Escape) signal to the active game when summoning the In-Game Overlay
    pub auto_pause_game_on_overlay: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            game_mode_enabled: true,
            pause_animations_in_game: true,
            disable_blur_in_game: true,
            suspend_dashboard_in_game: true,
            minimize_on_game_launch: false,
            lower_process_priority_in_game: true,
            suspend_audio_in_game: true,
            reduce_controller_polling_in_game: true,
            pause_torrents_in_game: false,
            reduce_torrent_polling_in_game: true,
            eco_mode_always: false,
            auto_pause_game_on_overlay: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayResolutionOption {
    pub width: u32,
    pub height: u32,
    pub refresh_rates: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DisplaySettingsInfo {
    pub supported: bool,
    pub display_name: String,
    pub current_width: u32,
    pub current_height: u32,
    pub current_refresh_hz: u32,
    pub resolutions: Vec<DisplayResolutionOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayModeSnapshot {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub previous_width: u32,
    pub previous_height: u32,
    pub previous_refresh_hz: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameUninstallInfo {
    pub game_id: String,
    pub title: String,
    pub source: GameSource,
    pub install_dir: Option<String>,
    pub install_size_bytes: u64,
    pub has_native_uninstaller: bool,
    /// `"steam"` | `"exe_uninstaller"` | `"registry"` | `"folder_only"`
    pub uninstaller_kind: String,
    pub uninstaller_path: Option<String>,
    pub can_delete_folder_safely: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameUninstallResult {
    pub mode: String,
    pub removed_from_library: bool,
    pub launched_external: bool,
    pub freed_bytes: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomNewsFeed {
    pub id: String,
    pub name: String,
    pub url: String,
    pub accent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineWallpaper {
    pub id: String,
    pub thumb_url: String,
    pub full_url: String,
    pub resolution: String,
    pub accent: String,
    pub category: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsPortalInfo {
    pub id: String,
    pub name: String,
    pub language: String,
    pub url: String,
    pub accent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptureSettings {
    /// Screenshot capture on Share/Create short press (default: ON)
    pub screenshot_enabled: bool,
    /// Target screenshot resolution: "native" | "1080p" | "1440p"
    pub screenshot_resolution: String,
    /// Output screenshot format: "png" | "jpg" | "bmp"
    pub screenshot_format: String,
    /// JPEG quality slider (50..=100, default 92)
    pub screenshot_jpg_quality: u8,
    /// Instant Replay rolling hardware-encoded video buffer (default: OFF — asked on install/patch!)
    pub instant_replay_enabled: bool,
    /// Buffer length in seconds: 30 or 60
    pub replay_duration_secs: u32,
    /// Target capture resolution/framerate: "native" | "1080p30" | "1080p60" | "1080p120" | "1440p30" | "1440p60" | "1440p120" | "2160p30" | "2160p60" | "2160p120"
    pub replay_quality: String,
    /// Video bitrate in Mbit/s (0.0 = Auto recommended per profile, e.g. 8.5 Mbit/s for 1080p60, 50 Mbit/s for 2160p60)
    pub replay_bitrate_mbps: f32,
    /// DVR rolling cache location: "disk" | "ram"
    pub replay_cache_mode: String,
    /// Maximum DVR cache footprint in MB (128..=4096)
    pub replay_cache_max_mb: u32,
    /// Hardware encoder preference: "auto" | "nvenc" | "amf" | "qsv" | "cpu"
    pub replay_encoder: String,
    /// Codec selection tailored to chosen encoder: "h264" | "hevc" | "av1"
    pub replay_codec: String,
    /// Encoder-specific quality preset: NVENC `p1..p7`, CPU `ultrafast|superfast|veryfast|faster|fast|medium`, AMF `speed|balanced|quality`, QSV `veryfast|faster|fast|medium` (also maps legacy `fast|balanced|quality`)
    pub replay_preset: String,
    /// Encoder-specific tune/latency mode: NVENC `ull|ll|hq`, CPU `zerolatency|fastdecode|film|animation|none`, AMF `ultralowlatency|lowlatency|transcoding`, QSV `low_power|normal`
    pub replay_tune: String,
    /// Rate control mode: "vbr" | "cbr" | "cqp"
    pub replay_rate_control: String,
    /// Keyframe / GOP interval in seconds (1 or 2; default 2)
    pub replay_keyframe_sec: u32,
    /// CPU encoder thread count when using x264/x265 (0 = auto, 2..=16; default 4)
    pub replay_cpu_threads: u32,
    /// Record desktop / game audio via Windows WASAPI Loopback (default: ON)
    pub replay_audio_enabled: bool,
    /// AAC audio bitrate in kbps (128, 192, 256, 320; default: 192)
    pub replay_audio_bitrate_kbps: u32,
    /// Optional custom output directory (empty -> <AppData>/media)
    pub media_dir: String,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        Self {
            screenshot_enabled: true,
            screenshot_resolution: "native".to_string(),
            screenshot_format: "png".to_string(),
            screenshot_jpg_quality: 92,
            instant_replay_enabled: false,
            replay_duration_secs: 30,
            replay_quality: "native".to_string(),
            replay_bitrate_mbps: 0.0,
            replay_cache_mode: "disk".to_string(),
            replay_cache_max_mb: 512,
            replay_encoder: "auto".to_string(),
            replay_codec: "h264".to_string(),
            replay_preset: "p2".to_string(),
            replay_tune: "ll".to_string(),
            replay_rate_control: "cbr".to_string(),
            replay_keyframe_sec: 2,
            replay_cpu_threads: 4,
            replay_audio_enabled: true,
            replay_audio_bitrate_kbps: 192,
            media_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameVaultSyncStatus {
    pub game_id: String,
    pub game_title: String,
    /// "synced" | "local_newer" | "vault_newer" | "not_synced"
    pub state: String,
    pub local_updated_at: Option<String>,
    pub vault_updated_at: Option<String>,
    pub save_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSaveLocationInfo {
    pub game_id: String,
    pub game_title: String,
    pub detected_dir: Option<String>,
    pub is_custom: bool,
    pub has_local_pool: bool,
    pub local_pool_updated_at: Option<String>,
    pub local_pool_size_bytes: u64,
    pub live_file_count: usize,
    #[serde(default)]
    pub has_safety_backup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedGameBackupEntry {
    pub id: String,
    pub game_id: String,
    pub game_title: String,
    pub profile_id: String,
    /// "local" | "vault" | "safety"
    pub storage_kind: String,
    pub backend: String,
    pub updated_at: String,
    pub size_bytes: u64,
    pub file_count: usize,
    pub source_dir: Option<String>,
    pub backup_path: String,
    #[serde(default)]
    pub sample_files: Vec<String>,
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemBackupEntry {
    pub id: String,
    pub title: String,
    pub profile_id: String,
    /// "local" | "vault"
    pub storage_kind: String,
    pub backend: String,
    pub updated_at: String,
    pub size_bytes: u64,
    pub file_count: usize,
    pub backup_path: String,
    #[serde(default)]
    pub included_files: Vec<String>,
    #[serde(default)]
    pub content_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSyncProgressEvent {
    pub active: bool,
    /// "logout" | "backup" | "restore" | "vault_check" | "done"
    pub phase: String,
    pub profile_name: String,
    pub target_profile_name: Option<String>,
    pub current_game: Option<String>,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSwitchSyncResult {
    pub active_profile_id: String,
    pub backed_up_count: usize,
    pub restored_count: usize,
    pub vault_mirrored_count: usize,
    pub vault_conflicts: Vec<GameVaultSyncStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultDiffItem {
    /// "config" | "game_save"
    pub kind: String,
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub changed_files: Vec<String>,
    /// "local_newer" | "vault_newer" | "not_synced"
    pub direction: String,
    pub local_updated_at: Option<String>,
    pub vault_updated_at: Option<String>,
    #[serde(default)]
    pub auto_uploaded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VaultConnectionHealth {
    /// "disabled" | "connected" | "syncing" | "reconnecting" | "offline"
    pub state: String,
    pub backend: String,
    pub target: String,
    pub last_checked_at: Option<String>,
    pub last_connected_at: Option<String>,
    pub last_error: Option<String>,
    #[serde(default)]
    pub retry_attempt: u32,
    #[serde(default)]
    pub next_retry_secs: u32,
    pub active_transfer_label: Option<String>,
    pub active_transfer_direction: Option<String>,
    #[serde(default)]
    pub active_transfer_percent: u8,
    #[serde(default)]
    pub active_transfer_bps: u64,
    #[serde(default)]
    pub local_vault_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultSyncStatus {
    /// "synced" | "not_synced" | "local_newer" | "vault_newer" | "unreachable" | "disabled"
    pub state: String,
    pub backend: String,
    pub local_updated_at: Option<String>,
    pub vault_updated_at: Option<String>,
    pub detail: Option<String>,
    #[serde(default)]
    pub game_conflicts: Vec<GameVaultSyncStatus>,
    #[serde(default)]
    pub diff_items: Vec<VaultDiffItem>,
    #[serde(default)]
    pub auto_uploaded_count: usize,
    #[serde(default)]
    pub health: Option<VaultConnectionHealth>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultTransferProgress {
    pub active: bool,
    /// "upload" | "download"
    pub direction: String,
    pub label: String,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub bits_per_sec: u64,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedMediaItem {
    pub id: String,
    pub game_id: String,
    pub game_title: String,
    #[serde(default = "default_profile_id")]
    pub profile_id: String,
    pub kind: String, // "screenshot" | "video"
    pub created_at: String,
    pub file_name: String,
    pub local_path: Option<String>,
    pub thumb_path: Option<String>,
    pub remote_ref: Option<String>,
    pub remote_backend: Option<String>, // "smb" | "ftp" | "google_drive"
    #[serde(default)]
    pub size_bytes: u64,
    pub duration_secs: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrophySettings {
    /// Local + storefront trophy/achievement tracking (default: ON — with non-guarantee disclaimer!)
    pub enabled: bool,
    pub sound_enabled: bool,
    pub show_toast: bool,
    /// Automatically saves an Instant Replay clip whenever a trophy unlocks (ONLY if Instant Replay DVR is enabled!)
    pub auto_replay_on_unlock: bool,
}

impl Default for TrophySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            sound_enabled: true,
            show_toast: true,
            auto_replay_on_unlock: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrophyItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub tier: String, // "bronze" | "silver" | "gold" | "platinum"
    pub unlocked: bool,
    pub unlocked_at: Option<String>,
    pub icon_url: Option<String>,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTrophyProgress {
    pub game_id: String,
    pub game_title: String,
    #[serde(default = "default_profile_id")]
    pub profile_id: String,
    pub total: usize,
    pub unlocked: usize,
    pub bronze: usize,
    pub silver: usize,
    pub gold: usize,
    pub platinum: usize,
    pub source: String,
    pub trophies: Vec<TrophyItem>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrophyUnlockEvent {
    pub game_id: String,
    pub game_title: String,
    pub trophy: TrophyItem,
    pub total_unlocked: usize,
    pub total_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OledProtectionSettings {
    /// OLED burn-in dimmer / screensaver (default: OFF — asked on install/patch!)
    pub enabled: bool,
    pub idle_minutes: u32,
    pub mode: String, // "screensaver" | "dim"
    pub dim_opacity: u8,
    pub pixel_shift: bool,
}

impl Default for OledProtectionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            idle_minutes: 5,
            mode: "screensaver".to_string(),
            dim_opacity: 84,
            pixel_shift: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SaveVaultSettings {
    pub enabled: bool,
    /// Optional custom local directory / drive for PrimeStation's local Vault data pool
    /// (profile saves, safety copies, and local media fallback). Empty -> `<AppData>/profiles`.
    pub local_vault_dir: String,
    /// "smb" | "ftp" | "google_drive"
    pub backend: String,
    /// Master opt-in switch for automatic game save backup, profile-switch swapping, upload/restore/clear.
    /// STRICTLY FALSE by default because certain games with account signatures or anti-tamper checks
    /// do not tolerate external moving/swapping of live save files!
    pub game_save_sync_enabled: bool,
    pub auto_backup_on_game_exit: bool,
    pub backup_settings_and_trophies: bool,
    pub upload_captured_media: bool,
    /// When true, once a screenshot/video uploads to the Vault, the local original is deleted
    /// (a tiny thumbnail stays locally & full file streams on demand from the Vault!).
    pub delete_local_media_after_upload: bool,
    pub smb_path: String,
    pub smb_username: String,
    pub smb_password: String,
    pub ftp_host: String,
    pub ftp_port: u16,
    pub ftp_username: String,
    pub ftp_password: String,
    pub ftp_remote_dir: String,
    pub gdrive_access_token: String,
    pub gdrive_refresh_token: String,
    pub gdrive_account_email: String,
    pub gdrive_folder_id: String,
    pub gdrive_local_sync_dir: String,
}

impl Default for SaveVaultSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            local_vault_dir: String::new(),
            backend: "smb".to_string(),
            game_save_sync_enabled: false,
            auto_backup_on_game_exit: false,
            backup_settings_and_trophies: true,
            upload_captured_media: true,
            delete_local_media_after_upload: true,
            smb_path: String::new(),
            smb_username: String::new(),
            smb_password: String::new(),
            ftp_host: String::new(),
            ftp_port: 21,
            ftp_username: String::new(),
            ftp_password: String::new(),
            ftp_remote_dir: "/PrimeStation".to_string(),
            gdrive_access_token: String::new(),
            gdrive_refresh_token: String::new(),
            gdrive_account_email: String::new(),
            gdrive_folder_id: String::new(),
            gdrive_local_sync_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBackupRecord {
    pub id: String,
    pub kind: String, // "game_save" | "config_bundle" | "media"
    pub game_id: Option<String>,
    pub game_title: Option<String>,
    #[serde(default = "default_profile_id")]
    pub profile_id: String,
    pub created_at: String,
    pub backend: String,
    pub remote_path: String,
    pub size_bytes: u64,
    pub status: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserProfile {
    pub id: String,
    pub name: String,
    pub avatar_emoji: String,
    pub avatar_color: String,
    pub custom_avatar_path: Option<String>,
    pub pin: Option<String>,
    pub wallpaper_preset: String,
    pub accent_color: String,
    pub controller_lightbar_color: String,
    pub controller_p2_color: String,
    pub controller_speaker_volume: u8,
    #[serde(default)]
    pub favorite_game_ids: Vec<String>,
    pub created_at: String,
}

fn default_profile_id() -> String {
    "default".to_string()
}

pub fn default_user_profile() -> UserProfile {
    UserProfile {
        id: "default".to_string(),
        name: "Player 1".to_string(),
        avatar_emoji: "🎮".to_string(),
        avatar_color: "#0070d1".to_string(),
        custom_avatar_path: None,
        pin: None,
        wallpaper_preset: "ps5_cobalt".to_string(),
        accent_color: "#0070d1".to_string(),
        controller_lightbar_color: "#0070d1".to_string(),
        controller_p2_color: "#ef4444".to_string(),
        controller_speaker_volume: 50,
        favorite_game_ids: Vec::new(),
        created_at: "2026-01-01T00:00:00Z".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiscordRpcSettings {
    pub enabled: bool,
    pub show_fps: bool,
    pub show_menu_status: bool,
    pub client_id: String,
}

impl Default for DiscordRpcSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            show_fps: true,
            show_menu_status: true,
            client_id: "1326598014764912721".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrueConsoleBootSettings {
    pub enabled: bool,
    pub auto_launch_explorer_on_exit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WebPortalSettings {
    /// Enables the embedded LAN Web Portal (PrimeTorrent remote + Screenshot/Video gallery & download)
    pub enabled: bool,
    /// HTTP port (default: 8787)
    pub port: u16,
    /// Optional login username (default: "admin")
    pub username: String,
    /// Optional login password (empty = open on LAN; non-empty = login screen + HTTP Basic Auth)
    pub password: String,
    pub allow_torrents: bool,
    pub allow_media: bool,
    /// Enables Live Screen Streaming + Remote Control to the Web Companion (default: OFF; zero idle load!)
    pub allow_live_stream: bool,
    /// "auto" | "nvenc" | "amf" | "qsv" | "cpu"
    pub stream_encoder: String,
    /// Where 4K->1080p scaling runs: "auto" (GPU VRAM ★) | "gpu" (D3D11 Hardware) | "cpu" (Software)
    pub stream_scaler: String,
    /// Encoder-specific preset: NVENC `p1..p6`, CPU `ultrafast|superfast|veryfast|faster|fast|medium`, AMF `speed|balanced|quality`, QSV `veryfast|faster|fast|medium`
    pub stream_preset: String,
    /// Encoder-specific tune: CPU `zerolatency|fastdecode|film|animation|none`, NVENC `ll|ull|hq`, AMF `ultralowlatency|lowlatency|transcoding`
    pub stream_tune: String,
    /// "cbr" | "vbr" | "cqp"
    pub stream_rate_control: String,
    /// Keyframe interval in seconds (1 or 2; default 1 for instant MSE recovery)
    pub stream_keyframe_sec: u32,
    /// CPU encoder thread count (0 = auto, 2..=12; default 4 to avoid starving games)
    pub stream_cpu_threads: u32,
    /// "transcode" | "source"
    pub stream_mode: String,
    /// "h264" | "h265"
    pub stream_codec: String,
    /// "720p" | "1080p" | "1440p" | "2160p" | "source"
    pub stream_resolution: String,
    /// 30 | 60 | 120
    pub stream_fps: u32,
    /// 2.0..=80.0 Mbps
    pub stream_bitrate_mbps: f32,
    /// Capture & stream live Windows system audio via native WASAPI Loopback (AAC)
    pub stream_audio_enabled: bool,
    /// 128 | 192 | 256 | 320 kbps
    pub stream_audio_bitrate_kbps: u32,
    /// Allows remote Keyboard, Mouse (incl. FPS Pointer Lock) & XInput/DualSense Gamepad input!
    pub stream_allow_gamepad: bool,
    /// Composite Windows hardware OS cursor onto live stream (default: OFF so picking up mouse in-game never shows a stray cursor!)
    pub stream_show_cursor: bool,
}

impl Default for WebPortalSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 8787,
            username: "admin".to_string(),
            password: "primestation".to_string(),
            allow_torrents: true,
            allow_media: true,
            allow_live_stream: false,
            stream_encoder: "auto".to_string(),
            stream_scaler: "auto".to_string(),
            stream_preset: "p2".to_string(),
            stream_tune: "ll".to_string(),
            stream_rate_control: "cbr".to_string(),
            stream_keyframe_sec: 1,
            stream_cpu_threads: 4,
            stream_mode: "transcode".to_string(),
            stream_codec: "h264".to_string(),
            stream_resolution: "1080p".to_string(),
            stream_fps: 60,
            stream_bitrate_mbps: 15.0,
            stream_audio_enabled: true,
            stream_audio_bitrate_kbps: 192,
            stream_allow_gamepad: true,
            stream_show_cursor: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppleTvStreamSettings {
    /// Enable managed Apple TV / Moonlight Zero-Latency Host (Sunshine engine)
    pub enabled: bool,
    /// Automatically start Apple TV Host when PrimeStation boots
    pub auto_start: bool,
    /// Host name shown inside the Apple TV Moonlight app (default: "PrimeStation")
    pub host_name: String,
    /// Base Sunshine port (default: 47989; web UI runs on port + 1 = 47990)
    pub port: u16,
    /// Capture backend: "auto" | "ddx" (DXGI Desktop Duplication) | "wgc" (Windows Graphics Capture)
    pub capture_method: String,
    /// Video encoder: "auto" | "nvenc" | "amf" | "qsv" | "cpu"
    pub encoder: String,
    /// NVENC preset: "p1".."p7" (default: "p1" for ultra-low latency)
    pub nvenc_preset: String,
    /// NVENC two-pass mode: "disabled" | "quarter_res" | "full_res"
    pub nvenc_twopass: String,
    /// NVENC spatial adaptive quantization
    pub nvenc_spatial_aq: bool,
    /// NVENC real-time scheduling with Windows HAGS
    pub nvenc_realtime_hags: bool,
    /// NVENC prefer lowest frame latency over GPU power saving
    pub nvenc_latency_over_power: bool,
    /// AMD AMF quality: "speed" | "balanced" | "quality"
    pub amd_quality: String,
    /// AMD AMF rate control: "auto" | "cbr" | "vbr_latency" | "vbr_peak"
    pub amd_rc: String,
    /// Intel QSV preset: "veryfast" | "faster" | "fast" | "medium" | "slow"
    pub qsv_preset: String,
    /// CPU software preset: "ultrafast" | "superfast" | "veryfast" | "faster" | "fast" | "medium"
    pub sw_preset: String,
    /// Minimum CPU encoding threads (1..=16)
    pub min_threads: u32,
    /// Quantization parameter (18..=36, lower = sharper, default: 28)
    pub qp: u32,
    /// Max bitrate cap in Mbps (0 = unlimited / client controls bitrate)
    pub max_bitrate_mbps: u32,
    /// HEVC / H.265 mode: "auto" | "disabled" | "enabled" | "hdr"
    pub hevc_mode: String,
    /// AV1 mode: "auto" | "disabled" | "enabled" | "hdr"
    pub av1_mode: String,
    /// Stream Windows audio to Apple TV / Moonlight client
    pub stream_audio: bool,
    /// Keep audio playing on PC speakers while streaming (false = mute PC speakers during stream)
    pub external_audio: bool,
    /// Auto-match PC display resolution, refresh rate & HDR to Apple TV client and revert on disconnect
    pub dd_match_display: bool,
    /// Virtual controller presented to PrimeStation & games: "x360" | "ds4" | "auto"
    pub gamepad_mode: String,
    /// Map Back/Select button to DS4 touchpad click when using DS4 emulation
    pub ds4_back_as_touchpad_click: bool,
    /// Hold Back/Select (ms) to emulate Guide/Home button for PrimeStation Overlay (-1 = disabled, default: 2000)
    pub back_button_timeout_ms: i32,
    /// Forward Error Correction percentage (5..=80, default: 20)
    pub fec_percentage: u32,
    /// LAN stream encryption: 0 = Disabled (max speed), 1 = Opportunistic, 2 = Mandatory
    pub lan_encryption_mode: u32,
    /// Disconnect grace timeout in ms (3000..=60000, default: 10000)
    pub ping_timeout_ms: u32,
    /// Enable UPnP port forwarding for remote play outside LAN (default: false)
    pub upnp: bool,
    /// Sunshine local web UI access: "pc" | "lan" (default: "pc")
    pub web_ui_access: String,
}

impl Default for AppleTvStreamSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_start: false,
            host_name: "PrimeStation".to_string(),
            port: 47989,
            capture_method: "auto".to_string(),
            encoder: "auto".to_string(),
            nvenc_preset: "p1".to_string(),
            nvenc_twopass: "quarter_res".to_string(),
            nvenc_spatial_aq: false,
            nvenc_realtime_hags: true,
            nvenc_latency_over_power: true,
            amd_quality: "speed".to_string(),
            amd_rc: "vbr_latency".to_string(),
            qsv_preset: "veryfast".to_string(),
            sw_preset: "superfast".to_string(),
            min_threads: 2,
            qp: 28,
            max_bitrate_mbps: 0,
            hevc_mode: "auto".to_string(),
            av1_mode: "auto".to_string(),
            stream_audio: true,
            external_audio: false,
            dd_match_display: false,
            gamepad_mode: "x360".to_string(),
            ds4_back_as_touchpad_click: true,
            back_button_timeout_ms: 2000,
            fec_percentage: 20,
            lan_encryption_mode: 0,
            ping_timeout_ms: 10000,
            upnp: false,
            web_ui_access: "pc".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PairedAppleTvClient {
    pub uuid: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppleTvStreamStatus {
    pub installed: bool,
    pub installing: bool,
    pub running: bool,
    pub engine_version: String,
    pub engine_path: String,
    pub host_name: String,
    pub lan_ip: String,
    pub vigem_installed: bool,
    pub active_encoder: String,
    pub paired_clients: Vec<PairedAppleTvClient>,
    pub last_error: Option<String>,
}

impl Default for TrueConsoleBootSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            auto_launch_explorer_on_exit: true,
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
    pub always_on_top: bool,
    pub force_game_on_top: bool,
    pub keep_console_foreground_guard: bool,
    pub cursor_auto_hide: bool,
    pub cursor_auto_hide_seconds: u32,
    pub launch_wait_timeout_secs: u64,
    pub launch_on_startup: bool,
    pub show_boot_splash: bool,
    pub onboarding_completed: bool,
    /// Tracks which feature-setup wave the user has answered (bumped to 2 for Capture/Trophies/OLED/Boot prompt)
    pub feature_setup_version: u32,
    pub ui_sounds_enabled: bool,
    pub boot_sound_enabled: bool,
    pub ui_sound_volume: f32,
    pub ambient_music_enabled: bool,
    pub ambient_music_volume: f32,
    pub scan_folders: Vec<String>,
    pub excluded_games: Vec<ExcludedGame>,
    pub news_portals: Vec<String>,
    pub custom_news_feeds: Vec<CustomNewsFeed>,
    pub steamgriddb_api_key: String,
    pub rawg_api_key: String,
    pub github_token: String,
    pub auto_check_updates: bool,
    pub dualsense: DualSenseSettings,
    pub transmission: TransmissionSettings,
    pub widgets: WidgetSettings,
    pub appearance: AppearanceSettings,
    pub performance: PerformanceSettings,
    pub diagnostic_overlay: DiagnosticOverlaySettings,
    pub capture: CaptureSettings,
    pub trophies: TrophySettings,
    pub oled_protection: OledProtectionSettings,
    pub save_vault: SaveVaultSettings,
    pub discord_rpc: DiscordRpcSettings,
    pub true_console_boot: TrueConsoleBootSettings,
    pub web_portal: WebPortalSettings,
    #[serde(default)]
    pub apple_tv_stream: AppleTvStreamSettings,
    pub profiles: Vec<UserProfile>,
    pub active_profile_id: String,
    pub show_profile_picker_on_boot: bool,
    pub demo_mode: bool,
    #[serde(default = "default_install_id")]
    pub install_id: String,
    #[serde(default = "default_true_flag")]
    pub usage_analytics_enabled: bool,
    #[serde(default)]
    pub eula_accepted: bool,
    /// Total number of game sessions closed since installation (used for the periodic Support prompt).
    #[serde(default)]
    pub support_games_closed_count: u32,
    /// Next `support_games_closed_count` milestone at which the Support modal should appear (default: 10).
    #[serde(default = "default_support_prompt_next_at")]
    pub support_prompt_next_at: u32,
    /// Number of times the user has clicked "I Already Supported" (1st => +100 games, 2nd+ => +500 games).
    #[serde(default)]
    pub support_already_supported_count: u32,
}

fn default_install_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn default_support_prompt_next_at() -> u32 {
    10
}

fn default_true_flag() -> bool {
    true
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
            always_on_top: true,
            force_game_on_top: true,
            keep_console_foreground_guard: true,
            cursor_auto_hide: true,
            cursor_auto_hide_seconds: 3,
            launch_wait_timeout_secs: 120,
            launch_on_startup: false,
            show_boot_splash: true,
            onboarding_completed: false,
            feature_setup_version: 0,
            ui_sounds_enabled: true,
            boot_sound_enabled: true,
            ui_sound_volume: 0.85,
            ambient_music_enabled: true,
            ambient_music_volume: 0.25,
            scan_folders: default_folders,
            excluded_games: Vec::new(),
            news_portals: Vec::new(),
            custom_news_feeds: Vec::new(),
            steamgriddb_api_key: String::new(),
            rawg_api_key: String::new(),
            github_token: String::new(),
            auto_check_updates: true,
            dualsense: DualSenseSettings::default(),
            transmission: TransmissionSettings::default(),
            widgets: WidgetSettings::default(),
            appearance: AppearanceSettings::default(),
            performance: PerformanceSettings::default(),
            diagnostic_overlay: DiagnosticOverlaySettings::default(),
            capture: CaptureSettings::default(),
            trophies: TrophySettings::default(),
            oled_protection: OledProtectionSettings::default(),
            save_vault: SaveVaultSettings::default(),
            discord_rpc: DiscordRpcSettings::default(),
            true_console_boot: TrueConsoleBootSettings::default(),
            web_portal: WebPortalSettings::default(),
            apple_tv_stream: AppleTvStreamSettings::default(),
            profiles: vec![default_user_profile()],
            active_profile_id: "default".to_string(),
            show_profile_picker_on_boot: true,
            demo_mode: false,
            install_id: default_install_id(),
            usage_analytics_enabled: true,
            eula_accepted: false,
            support_games_closed_count: 0,
            support_prompt_next_at: 10,
            support_already_supported_count: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedControllerInfo {
    pub id: String,
    pub slot: u8,
    pub name: String,
    pub controller_type: String, // "dualsense" | "dualsense_edge" | "dualshock4" | "xbox" | "gamepad"
    pub is_dualsense: bool,
    pub connection_type: String, // "usb" | "bluetooth" | "wireless_adapter" | "gamepad"
    /// Remote origin if this controller is connected remotely: `"appletv"` | `"web"` | `None` (local).
    #[serde(default)]
    pub remote_source: Option<String>,
    pub battery_percent: Option<u8>,
    pub charging: bool,
    pub battery_state: String, // "charging" | "full" | "discharging" | "unknown"
    pub lightbar_color: String,
}

fn default_input_glyphs() -> String {
    "playstation".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerStatus {
    pub connected: bool,
    pub name: String,
    pub controller_type: String, // "dualsense" | "dualsense_edge" | "dualshock4" | "xbox" | "gamepad" | "none"
    pub is_dualsense: bool,
    pub connection_type: String, // "usb" | "bluetooth" | "wireless_adapter" | "gamepad" | "none"
    /// Remote origin of the active primary controller: `"appletv"` | `"web"` | `None` (local).
    #[serde(default)]
    pub remote_source: Option<String>,
    pub battery_percent: u8,
    pub charging: bool,
    pub battery_state: String, // "charging" | "full" | "discharging" | "unknown"
    pub lightbar_color: String,
    /// Dynamic prompt glyph family reflecting the last controller that sent input: `"playstation"` | `"xbox"`.
    #[serde(default = "default_input_glyphs")]
    pub input_glyphs: String,
    #[serde(default)]
    pub connected_controllers: Vec<ConnectedControllerInfo>,
    /// True ONLY when ViGEmBus virtual pad is currently attached & actively translating right now.
    #[serde(default)]
    pub translation_active: bool,
    /// `"none"` | `"ps_to_xbox"` | `"xbox_to_ps"`
    #[serde(default)]
    pub translation_mode: String,
}

impl Default for ControllerStatus {
    fn default() -> Self {
        Self {
            connected: false,
            name: String::new(),
            controller_type: "none".to_string(),
            is_dualsense: false,
            connection_type: "none".to_string(),
            remote_source: None,
            battery_percent: 0,
            charging: false,
            battery_state: "unknown".to_string(),
            lightbar_color: "#0070d1".to_string(),
            input_glyphs: "playstation".to_string(),
            connected_controllers: Vec::new(),
            translation_active: false,
            translation_mode: "none".to_string(),
        }
    }
}

#[allow(dead_code)]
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
    #[serde(default)]
    pub sent_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFile {
    pub name: String,
    pub length: u64,
    pub bytes_completed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentInspectFile {
    pub index: usize,
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TorrentInspectInfo {
    pub name: String,
    pub total_bytes: u64,
    pub files: Vec<TorrentInspectFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedBrowserLoginInfo {
    pub host: String,
    pub username: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentItem {
    pub id: i64,
    pub hash_string: String,
    pub name: String,
    pub status: i64,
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
    pub listen_port: u16,
    pub dht_enabled: bool,
    pub peer_limit: usize,
    pub max_active_torrents: usize,
    pub worker_threads: usize,
    pub error: Option<String>,
    pub torrents: Vec<TorrentItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IsoMountInfo {
    pub iso_path: String,
    pub mount_path: String,
    pub installers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserBookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub category: String,
    pub accent: String,
    #[serde(default)]
    pub custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewsArticle {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub url: String,
    pub image_url: Option<String>,
    pub source: String,
    pub published_at: String,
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
pub struct FanReading {
    pub label: String,
    pub rpm: u32,
    #[serde(default)]
    pub percent: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUsageItem {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_mb: u64,
    #[serde(default)]
    pub gpu_percent: Option<f32>,
    #[serde(default)]
    pub vram_mb: Option<u64>,
    #[serde(default)]
    pub is_self: bool,
    #[serde(default)]
    pub is_system: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryHistoryPoint {
    pub timestamp_ms: u64,
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub cpu_usage_percent: f32,
    pub gpu_usage_percent: Option<f32>,
    pub ram_percent: f32,
    #[serde(default)]
    pub cpu_clock_mhz: Option<u32>,
    #[serde(default)]
    pub gpu_clock_mhz: Option<u32>,
    #[serde(default)]
    pub gpu_mem_clock_mhz: Option<u32>,
    #[serde(default)]
    pub gpu_vram_used_mb: Option<u64>,
    #[serde(default)]
    pub gpu_power_w: Option<f32>,
    #[serde(default)]
    pub gpu_fan_rpm: Option<u32>,
    #[serde(default)]
    pub cpu_fan_rpm: Option<u32>,
    #[serde(default)]
    pub gpu_fan_percent: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LifetimeStats {
    pub total_uptime_seconds: u64,
    pub total_playtime_minutes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HardwareTelemetry {
    pub cpu_usage_percent: f32,
    pub cpu_temp_c: Option<f32>,
    pub cpu_temp_source: Option<String>,
    pub cpu_clock_mhz: Option<u32>,
    pub cpu_boost_clock_mhz: Option<u32>,
    pub cpu_base_clock_mhz: Option<u32>,
    #[serde(default)]
    pub cpu_core_clocks_mhz: Vec<u32>,
    #[serde(default)]
    pub cpu_core_usages: Vec<f32>,
    pub pawnio_installed: bool,
    pub cpu_sensor_hint: Option<String>,
    pub gpu_vendor: Option<String>,
    pub gpu_name: Option<String>,
    pub gpu_usage_percent: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_vram_used_mb: Option<u64>,
    pub gpu_vram_total_mb: Option<u64>,
    pub gpu_clock_mhz: Option<u32>,
    #[serde(default)]
    pub gpu_mem_clock_mhz: Option<u32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_fan_percent: Option<u32>,
    #[serde(default)]
    pub gpu_fan_rpm: Option<u32>,
    pub gpu_driver: Option<String>,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_percent: f32,
    pub disk_free_gb: f64,
    pub disk_total_gb: f64,
    pub uptime_seconds: u64,
    #[serde(default)]
    pub lifetime_uptime_seconds: u64,
    #[serde(default)]
    pub lifetime_playtime_minutes: u64,
    pub sensors: Vec<SensorReading>,
    #[serde(default)]
    pub fans: Vec<FanReading>,
    #[serde(default)]
    pub top_cpu_process: Option<ProcessUsageItem>,
    #[serde(default)]
    pub top_gpu_process: Option<ProcessUsageItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal_percent: u8,
    pub security: String,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStatus {
    pub connected: bool,
    pub connection_type: String, // "ethernet" | "wifi" | "disconnected"
    pub interface_name: String,
    pub ssid: Option<String>,
    pub ip_address: String,
    pub gateway: String,
    pub dns: Vec<String>,
    pub signal_percent: Option<u8>,
    pub rx_kbps: u64,
    pub tx_kbps: u64,
    pub wifi_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothDevice {
    pub id: String,
    pub name: String,
    pub mac_address: Option<String>,
    pub connected: bool,
    pub paired: bool,
    pub device_type: String, // "controller" | "audio" | "input" | "device"
    pub battery_percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothState {
    pub supported: bool,
    pub enabled: bool,
    pub devices: Vec<BluetoothDevice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemAudioState {
    pub volume_percent: u8,
    pub muted: bool,
    #[serde(default)]
    pub mic_muted: bool,
    pub default_device: String,
    pub devices: Vec<AudioDevice>,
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
    #[serde(default)]
    pub build_number: u64,
    #[serde(default)]
    pub build_sha: String,
    pub platform: String,
    #[serde(default)]
    pub is_elevated: bool,
    /// Primary monitor native physical resolution (e.g. 3840x2160 even under 150%/200% Windows DPI scaling)
    #[serde(default)]
    pub display_width: u32,
    #[serde(default)]
    pub display_height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    #[serde(default)]
    pub current_build_number: u64,
    #[serde(default)]
    pub latest_build_number: u64,
    #[serde(default)]
    pub current_build: String,
    #[serde(default)]
    pub latest_build: String,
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
    /// "launching" while waiting for the game window to appear (cancelable!),
    /// "running" once the game window is live on top of PrimeStation.
    #[serde(default = "default_running_phase")]
    pub phase: String,
}

fn default_running_phase() -> String {
    "running".to_string()
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameErrorButton {
    pub ctrl_id: i32,
    pub label: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRepairAction {
    pub id: String,
    pub kind: String, // "copy_local_dll" | "download_amd_ags" | "install_vcredist_2022" | "install_vcredist_legacy" | "install_directx" | "install_dotnet" | "install_openal" | "install_physx" | "install_all_runtimes" | "run_local_redist" | "defender_exclusion" | "open_drivers" | "reveal_folder"
    pub label_en: String,
    pub label_hu: String,
    pub desc_en: String,
    pub desc_hu: String,
    pub recommended: bool,
    #[serde(default)]
    pub payload: Option<String>,
    #[serde(default)]
    pub target_path: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameErrorDiagnosis {
    pub category: String, // "missing_dll" | "vcredist" | "directx" | "dotnet" | "gpu_driver" | "antivirus" | "crash" | "unknown"
    pub missing_file: Option<String>,
    pub error_code: Option<String>,
    pub summary_en: String,
    pub summary_hu: String,
    pub actions: Vec<GameRepairAction>,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameErrorDialogPayload {
    pub id: String,
    pub hwnd: usize,
    pub owner_pid: u32,
    pub game_id: String,
    pub game_title: String,
    pub exe_path: Option<String>,
    pub install_dir: Option<String>,
    pub dialog_title: String,
    pub message: String,
    pub buttons: Vec<GameErrorButton>,
    pub diagnosis: GameErrorDiagnosis,
    pub captured_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRepairResult {
    pub success: bool,
    pub message_en: String,
    pub message_hu: String,
    pub should_retry_launch: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTrailerItem {
    pub id: String,
    pub game_title: String,
    pub trailer_title: String,
    pub stream_url: String,
    pub thumbnail: String,
    pub source: String, // "Library" | "Trending" | "Featured"
    #[serde(default)]
    pub steam_app_id: Option<String>,
    #[serde(default)]
    pub game_id: Option<String>,
}
