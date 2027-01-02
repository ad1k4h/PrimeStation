mod appletv_stream;
mod artwork;
mod browser;
mod cache;
mod capture;
mod connectivity;
mod diagnostic_hud;
mod discord_rpc;
mod display;
mod drivers;
mod dualsense;
mod fps_tracker;
mod game_tech;
mod hltb;
mod iso;
mod launcher;
mod live_stream;
mod logger;
mod metadata;
mod models;
mod news;
mod overlay_hud;
mod repair;
mod save_vault;
mod scanner;
mod sensors;
mod storage;
mod system;
mod telemetry_ping;
mod toast_osd;
mod translator;
mod transmission;
mod trophies;
mod true_console_boot;
mod uninstaller;
mod updater;
mod wallpapers;
mod web_portal;
mod web_portal_html;

use crate::capture::CaptureManager;
use crate::connectivity::NetworkMonitor;
use crate::diagnostic_hud::DiagnosticHudManager;
use crate::discord_rpc::DiscordRpcManager;
use crate::dualsense::{parse_hex_rgb, DualSenseCommand, DualSenseManager};
use crate::launcher::LauncherState;
use crate::models::{
    AppSettings, AppleTvStreamStatus, BluetoothState, BrowserBookmark, CapturedMediaItem,
    ControllerStatus,
    DisplayModeSnapshot, DisplaySettingsInfo, DriverUpdateItem, ExcludedGame, FsEntry, Game,
    GameSaveLocationInfo, GameTrophyProgress, GameUninstallInfo, GameUninstallResult,
    HardwareProfileHistory, HardwareTelemetry, HowLongToBeatInfo, IsoMountInfo, MetadataCandidate,
    NetworkStatus, NewsArticle, NewsPortalInfo, OnlineWallpaper, ProcessUsageItem,
    ProfileSwitchSyncResult, RunningGameInfo, SaveBackupRecord, SaveVaultSettings, ScanSummary,
    SystemAudioState, SystemInfo, TelemetryHistoryPoint, TransmissionState, TrophyUnlockEvent,
    UpdateInfo, VaultConnectionHealth, VaultSyncStatus, VirtualControllerDriverStatus, WifiNetwork,
};
use crate::storage::Storage;
use crate::system::TelemetryMonitor;
use crate::transmission::TransmissionManager;
use chrono::Utc;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub storage: Storage,
    pub settings: Arc<Mutex<AppSettings>>,
    pub games: Arc<Mutex<Vec<Game>>>,
    pub bookmarks: Arc<Mutex<Vec<BrowserBookmark>>>,
    pub captured_media: Arc<Mutex<Vec<CapturedMediaItem>>>,
    pub trophies: Arc<Mutex<Vec<GameTrophyProgress>>>,
    pub vault_records: Arc<Mutex<Vec<SaveBackupRecord>>>,
    pub dualsense: DualSenseManager,
    pub transmission: Arc<TransmissionManager>,
    pub launcher: LauncherState,
    pub telemetry: Arc<TelemetryMonitor>,
    pub diagnostic_hud: DiagnosticHudManager,
    pub network: NetworkMonitor,
    pub hardware_history: Arc<Mutex<HardwareProfileHistory>>,
    pub capture: Arc<CaptureManager>,
    pub discord_rpc: Arc<DiscordRpcManager>,
    pub web_portal: Arc<web_portal::WebPortalManager>,
    pub live_stream: Arc<live_stream::LiveStreamManager>,
    pub apple_tv_stream: Arc<appletv_stream::AppleTvStreamManager>,
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> AppSettings {
    state.settings.lock().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    // ALWAYS preserve the permanent machine installation UUID (never rotate or wipe on save/update!)
    settings.install_id = state
        .storage
        .ensure_persistent_install_id(Some(&settings.install_id));
    state
        .dualsense
        .send(DualSenseCommand::SetEnabled(settings.dualsense.enabled));
    state.dualsense.send(DualSenseCommand::SetAdaptiveTriggers(
        settings.dualsense.adaptive_triggers_enabled,
    ));
    state.dualsense.send(DualSenseCommand::SetSpeakerVolume(
        settings.dualsense.speaker_volume,
    ));
    state
        .dualsense
        .send(DualSenseCommand::SetMouseModeShortcut {
            combo: settings.dualsense.mouse_mode_combo.clone(),
            hold_ms: (settings.dualsense.mouse_mode_hold_seconds.clamp(0.5, 10.0) * 1000.0)
                .round() as u64,
        });
    state
        .dualsense
        .send(DualSenseCommand::SetPrimaryControllerMode(
            settings.dualsense.primary_controller_mode.clone(),
        ));
    let (p2r, p2g, p2b) = parse_hex_rgb(&settings.dualsense.p2_lightbar_color);
    state
        .dualsense
        .send(DualSenseCommand::SetP2Lightbar(p2r, p2g, p2b));
    // Enforce ViGEmBus On-Demand vs Always vs Disabled policy live (native is ALWAYS preferred when idle!)
    if state.launcher.get_running().is_none() {
        let vmode = settings.dualsense.vigem_activation_mode.as_str();
        let enable_always = vmode == "always" && settings.dualsense.input_translation_enabled;
        if enable_always {
            state.dualsense.send(DualSenseCommand::SetGameTranslation {
                mode: "ps_to_xbox".to_string(),
                rumble_passthrough: settings.dualsense.translation_rumble_passthrough,
                game_title: "PrimeStation (Always Active)".to_string(),
            });
        } else {
            state.dualsense.send(DualSenseCommand::SetGameTranslation {
                mode: "none".to_string(),
                rumble_passthrough: false,
                game_title: String::new(),
            });
        }
    }
    if settings.dualsense.lightbar_mode == "off" {
        state.dualsense.send(DualSenseCommand::SetLightbar(0, 0, 0));
    } else if settings.dualsense.lightbar_mode == "ps5_blue" {
        state
            .dualsense
            .send(DualSenseCommand::SetLightbar(0, 112, 209));
    } else if settings.dualsense.lightbar_mode == "custom" {
        let (r, g, b) = parse_hex_rgb(&settings.dualsense.lightbar_color);
        state.dualsense.send(DualSenseCommand::SetLightbar(r, g, b));
    }

    // Apply live Always-on-Top, Force-Game-on-Top, Z-Order Guardian, Launch Wait & Cursor Auto-Hide policies!
    launcher::set_window_policy(
        settings.always_on_top,
        settings.force_game_on_top,
        settings.keep_console_foreground_guard,
    );
    launcher::set_launch_wait_timeout(settings.launch_wait_timeout_secs);
    CURSOR_AUTO_HIDE_ENABLED.store(settings.cursor_auto_hide, std::sync::atomic::Ordering::SeqCst);
    CURSOR_AUTO_HIDE_SECONDS.store(
        settings.cursor_auto_hide_seconds.max(1) as u64,
        std::sync::atomic::Ordering::SeqCst,
    );
    if !settings.force_game_on_top {
        launcher::release_active_game_topmost(&state.launcher);
    }
    if !settings.cursor_auto_hide {
        set_main_cursor_visible(&app, true);
    }

    // CRITICAL FIX: Never unexpectedly force fullscreen on unrelated settings saves!
    // Sync Always-on-Top live with both the user's `alwaysOnTop` toggle AND actual fullscreen/game state.
    if let Some(win) = app.get_webview_window("main") {
        let game_active = state.launcher.get_running().is_some();
        let currently_fs = win.is_fullscreen().unwrap_or(false);
        launcher::set_primestation_topmost(
            &app,
            currently_fs && !game_active && settings.always_on_top,
            false,
        );
    }

    let (prev_cap, prev_atv) = state
        .settings
        .lock()
        .map(|s| (s.capture.clone(), s.apple_tv_stream.clone()))
        .unwrap_or_default();

    // Keep Local Vault override in sync immediately whenever settings are saved!
    save_vault::set_local_vault_dir_override(&settings.save_vault.local_vault_dir);

    if let Ok(mut lock) = state.settings.lock() {
        *lock = settings.clone();
    }

    // Apply live Diagnostic Overlay (OSD), Discord Rich Presence, Web Portal, Instant Replay & True Console Boot!
    state
        .diagnostic_hud
        .apply_settings(settings.diagnostic_overlay.clone(), &state.telemetry);
    state.discord_rpc.update_settings(settings.discord_rpc.clone());
    state
        .web_portal
        .apply_settings(app.clone(), settings.web_portal.clone());
    if !settings.web_portal.enabled || !settings.web_portal.allow_live_stream {
        state.live_stream.stop_stream();
    }
    if !settings.apple_tv_stream.enabled {
        state.apple_tv_stream.stop();
    } else if state.apple_tv_stream.is_running() && prev_atv != settings.apple_tv_stream {
        // Re-sync sunshine.conf & apps.json and restart seamlessly ONLY when Apple TV Host settings changed!
        let atv_cfg = settings.apple_tv_stream.clone();
        let games_snap = state.games.lock().map(|g| g.clone()).unwrap_or_default();
        let atv_arc = Arc::clone(&state.apple_tv_stream);
        std::thread::spawn(move || {
            let _ = atv_arc.start(&atv_cfg, &games_snap);
        });
    }
    if state.launcher.get_running().is_none() {
        let game_cnt = state.games.lock().map(|g| g.len()).unwrap_or(0);
        let prof_name = settings.user_name.clone();
        let rpc = Arc::clone(&state.discord_rpc);
        std::thread::spawn(move || {
            rpc.set_menu_presence(game_cnt, &prof_name);
        });
    }
    let replay_cfg_changed = prev_cap.replay_duration_secs != settings.capture.replay_duration_secs
        || prev_cap.replay_quality != settings.capture.replay_quality
        || (prev_cap.replay_bitrate_mbps - settings.capture.replay_bitrate_mbps).abs() > 0.05
        || prev_cap.replay_cache_mode != settings.capture.replay_cache_mode
        || prev_cap.replay_cache_max_mb != settings.capture.replay_cache_max_mb
        || prev_cap.replay_encoder != settings.capture.replay_encoder
        || prev_cap.replay_codec != settings.capture.replay_codec
        || prev_cap.replay_preset != settings.capture.replay_preset
        || prev_cap.replay_tune != settings.capture.replay_tune
        || prev_cap.replay_rate_control != settings.capture.replay_rate_control
        || prev_cap.replay_keyframe_sec != settings.capture.replay_keyframe_sec
        || prev_cap.replay_cpu_threads != settings.capture.replay_cpu_threads
        || prev_cap.replay_audio_enabled != settings.capture.replay_audio_enabled
        || prev_cap.replay_audio_bitrate_kbps != settings.capture.replay_audio_bitrate_kbps;
    if !settings.capture.instant_replay_enabled {
        state.capture.stop_replay_buffer();
    } else if state.launcher.get_running().is_some()
        && (!state.capture.is_replay_running() || replay_cfg_changed)
    {
        // Only run the DVR rolling buffer while a game is running (never capture stale menus!)
        let cap_arc = Arc::clone(&state.capture);
        let cap_cfg = settings.capture.clone();
        let vendor_hint = state.telemetry.snapshot().gpu_vendor;
        let app_ff = app.clone();
        tauri::async_runtime::spawn(async move {
            if capture::find_ffmpeg_binary().is_none() {
                if let Err(e) = capture::install_ffmpeg_binary().await {
                    let _ = app_ff.emit("capture-replay-error", e);
                    return;
                }
            }
            // Re-check enabled flag right before launching in case user unchecked DVR while FFmpeg downloaded
            let still_enabled = app_ff
                .try_state::<AppState>()
                .and_then(|s| s.settings.lock().ok().map(|c| c.capture.instant_replay_enabled))
                .unwrap_or(false);
            if !still_enabled {
                cap_arc.stop_replay_buffer();
                return;
            }
            let res = tauri::async_runtime::spawn_blocking(move || {
                cap_arc.start_replay_buffer(&cap_cfg, vendor_hint.as_deref())
            })
            .await;
            if let Ok(Err(e)) = res {
                let _ = app_ff.emit("capture-replay-error", e);
            }
        });
    } else if settings.capture.instant_replay_enabled && capture::find_ffmpeg_binary().is_none() {
        // Pre-install FFmpeg silently in the background when user enables Instant Replay in Settings!
        let app_ff = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = capture::install_ffmpeg_binary().await {
                let _ = app_ff.emit("capture-replay-error", e);
            }
        });
    }

    let base_dir = state.storage.base_dir.clone();
    let settings_to_save = settings.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let _ = system::set_windows_autostart(settings_to_save.launch_on_startup);
        let storage = Storage::new(base_dir);
        storage.save_settings(&settings_to_save)
    })
    .await
    .map_err(|e| e.to_string())??;

    Ok(settings)
}

#[tauri::command]
fn set_fullscreen(app: AppHandle, state: State<AppState>, fullscreen: bool) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let game_active = state.launcher.get_running().is_some();
        if fullscreen && !game_active {
            state.launcher.set_user_minimized(false);
            state.launcher.set_external_handoff(false);
            launcher::enforce_console_fullscreen_foreground(&app);
        } else {
            win.set_fullscreen(fullscreen).map_err(|e| e.to_string())?;
            launcher::set_primestation_topmost(&app, fullscreen && !game_active, false);
        }
        let _ = app.emit("window-fullscreen-changed", fullscreen);
    }
    Ok(())
}

#[tauri::command]
fn is_fullscreen_cmd(app: AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_fullscreen().ok())
        .unwrap_or(false)
}

static MAIN_CURSOR_VISIBLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);
static CURSOR_AUTO_HIDE_ENABLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);
static CURSOR_AUTO_HIDE_SECONDS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(3);
static PHYSICAL_MOUSE_VISIBLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static LAST_SYNTHETIC_CURSOR_MS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static WAS_FULLSCREEN_BEFORE_MINIMIZE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn now_mono_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn stamp_synthetic_cursor_move() {
    LAST_SYNTHETIC_CURSOR_MS.store(now_mono_ms(), std::sync::atomic::Ordering::SeqCst);
}

/// Zero-flash In-Game Overlay summons:
/// 1. Optionally taps `Escape` while the game STILL owns foreground focus so single-player games
///    cleanly enter their native Pause menu!
/// 2. Emits `"ps-long-overlay"` FIRST so React renders ONLY the transparent floating Control Center
///    (with zero opaque `#05070e` background or lock screen!).
/// 3. Waits ~85ms for React & the game pause menu to paint, then lifts PrimeStation smoothly ON TOP
///    of the live paused game!
pub fn summon_in_game_overlay(app: &AppHandle) {
    let auto_pause = app
        .try_state::<AppState>()
        .and_then(|st| {
            st.launcher.set_overlay_active(true);
            st.diagnostic_hud.set_ui_overlay_active(true);
            st.launcher.set_user_minimized(false);
            st.launcher.set_external_handoff(false);
            st.settings
                .lock()
                .ok()
                .map(|s| s.performance.auto_pause_game_on_overlay)
        })
        .unwrap_or(true);

    // Capture the LIVE visible foreground game frame RIGHT BEFORE PrimeStation lifts on top
    // so the In-Game Overlay ALWAYS floats over a gorgeous frosted blur of the actual paused game!
    let live_snapshot = launcher::capture_foreground_game_backdrop_data_url();

    if auto_pause {
        dualsense::tap_escape_to_pause_game();
    }

    // Deliver the live blurred game frame + summon Control Center BEFORE lifting PrimeStation!
    let _ = app.emit("in-game-overlay-backdrop", live_snapshot);
    let _ = app.emit("ps-long-overlay", true);

    let app_clone = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(85));
        if let Some(st) = app_clone.try_state::<AppState>() {
            if st.launcher.is_overlay_active() {
                launcher::bring_primestation_over_game_overlay(&app_clone, &st.launcher);
                hide_and_park_cursor_if_controller_mode(&app_clone);
            }
        }
    });
}

/// Summons the Trophy List Modal directly over a running game (when the user short-presses the
/// PS / Xbox Guide button after a Trophy unlock notification!).
pub fn summon_in_game_trophy_modal(app: &AppHandle, game_id: &str) {
    let auto_pause = app
        .try_state::<AppState>()
        .and_then(|st| {
            st.launcher.set_overlay_active(true);
            st.diagnostic_hud.set_ui_overlay_active(true);
            st.launcher.set_user_minimized(false);
            st.launcher.set_external_handoff(false);
            st.settings
                .lock()
                .ok()
                .map(|s| s.performance.auto_pause_game_on_overlay)
        })
        .unwrap_or(true);

    let live_snapshot = launcher::capture_foreground_game_backdrop_data_url();
    if auto_pause {
        dualsense::tap_escape_to_pause_game();
    }

    let _ = app.emit("in-game-overlay-backdrop", live_snapshot);
    let _ = app.emit("open-trophy-modal", game_id.to_string());

    let app_clone = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(85));
        if let Some(st) = app_clone.try_state::<AppState>() {
            if st.launcher.is_overlay_active() {
                launcher::bring_primestation_over_game_overlay(&app_clone, &st.launcher);
                hide_and_park_cursor_if_controller_mode(&app_clone);
            }
        }
    });
}

fn localize_capture_error_text(code: &str, is_hu: bool) -> String {
    match code {
        "SCREENSHOT_DISABLED" => {
            if is_hu {
                "A Screenshot funkció ki van kapcsolva a Beállításokban.".into()
            } else {
                "Screenshots are disabled in Settings.".into()
            }
        }
        "REPLAY_DISABLED" => {
            if is_hu {
                "Az Instant Replay ki van kapcsolva a Beállításokban.".into()
            } else {
                "Instant Replay is disabled in Settings.".into()
            }
        }
        "FFMPEG_MISSING" => {
            if is_hu {
                "Hiányzik az FFmpeg — telepítsd a Beállítások → Driverek vagy Rögzítés menüben.".into()
            } else {
                "FFmpeg is not installed — install it in Settings → Drivers or Capture.".into()
            }
        }
        "REPLAY_NOT_ACTIVE" => {
            if is_hu {
                "Az Instant Replay puffer indítása folyamatban — próbáld újra pár másodperc múlva.".into()
            } else {
                "Instant Replay buffer is starting — please try again in a few seconds.".into()
            }
        }
        "REPLAY_EMPTY" => {
            if is_hu {
                "A felvételi puffer éppen most indult el — próbáld újra 2 másodperc múlva.".into()
            } else {
                "Replay buffer just initialized — try again in 2 seconds.".into()
            }
        }
        "REPLAY_MUX_FAILED" => {
            if is_hu {
                "A klip összeillesztése sikertelen volt — ellenőrizd a tárhelyet.".into()
            } else {
                "Failed to save replay clip — please check available disk space.".into()
            }
        }
        other => other.to_string(),
    }
}

fn current_osd_context(app: &AppHandle) -> (bool, String) {
    if let Some(st) = app.try_state::<AppState>() {
        let is_hu = st
            .settings
            .lock()
            .map(|s| s.language == "hu")
            .unwrap_or(false);
        let glyphs = st.dualsense.get_status().input_glyphs;
        let fam = if glyphs == "xbox" {
            "xbox".to_string()
        } else {
            "playstation".to_string()
        };
        (is_hu, fam)
    } else {
        (false, "playstation".to_string())
    }
}

/// Restores PrimeStation cleanly from the Windows taskbar (or background).
/// When a game is running, lifts the PrimeStation Overlay cleanly ON TOP of the game (first
/// dropping the game's Always-on-Top so the game never obscures the overlay!).
pub fn restore_main_window_from_taskbar(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if let Some(st) = app.try_state::<AppState>() {
        st.launcher.set_user_minimized(false);
        st.launcher.set_external_handoff(false);
        if st.launcher.get_running().is_some() {
            // Set overlay_active atomically BEFORE lifting PrimeStation so the game watchdog
            // cannot race and re-force the game on top during the PS/Guide long-press transition!
            st.launcher.set_overlay_active(true);
            st.diagnostic_hud.set_ui_overlay_active(true);
            launcher::bring_primestation_over_game_overlay(app, &st.launcher);
            hide_and_park_cursor_if_controller_mode(app);
            return;
        }
    }

    let was_min = win.is_minimized().unwrap_or(false);
    let restore_fs = WAS_FULLSCREEN_BEFORE_MINIMIZE.swap(false, std::sync::atomic::Ordering::SeqCst);
    if restore_fs || win.is_fullscreen().unwrap_or(false) {
        launcher::enforce_console_fullscreen_foreground(app);
    } else {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
    hide_and_park_cursor_if_controller_mode(app);

    #[cfg(target_os = "windows")]
    {
        if was_min || restore_fs {
            if let Ok(hwnd) = win.hwnd() {
                let raw_hwnd = hwnd.0 as isize;
                #[link(name = "user32")]
                extern "system" {
                    fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
                    fn SetForegroundWindow(hWnd: isize) -> i32;
                }
                unsafe {
                    ShowWindow(raw_hwnd, 9); // SW_RESTORE
                    SetForegroundWindow(raw_hwnd);
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = was_min;
    }
}

#[tauri::command]
fn minimize_app(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    state.launcher.set_user_minimized(true);
    if let Some(win) = app.get_webview_window("main") {
        let was_fs = win.is_fullscreen().unwrap_or(false);
        WAS_FULLSCREEN_BEFORE_MINIMIZE.store(was_fs, std::sync::atomic::Ordering::SeqCst);
        dualsense::unpark_desktop_cursor_if_parked();
        set_main_cursor_visible(&app, true);
    }
    launcher::minimize_primestation_to_taskbar(&app)
}

#[tauri::command]
fn return_to_running_game(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    state.diagnostic_hud.set_ui_overlay_active(false);
    // Bring the running game window smoothly back ON TOP without dumping PrimeStation to the taskbar,
    // and immediately hide & corner-park the Windows cursor when not in Mouse Mode!
    launcher::focus_running_game_window(&app, &state.launcher);
    hide_and_park_cursor_with_settle(&app);
    Ok(())
}

/// Cursor visibility helper that:
/// 1. Refuses to hide the cursor whenever Desktop/Forced Controller-Mouse Mode is active.
/// 2. When showing (`visible == true`), ALWAYS forces `win.set_cursor_visible(true)`,
///    loads the standard Win32 `IDC_ARROW` cursor on the UI thread, and sends a 1px `SendInput`
///    nudge so Windows DWM & WebView2 immediately render the visible arrow pointer!
/// 3. When hiding (`visible == false`), ALWAYS re-applies `win.set_cursor_visible(false)` AND
///    Win32 `SetCursor(0)` / `ShowCursor(0)` unconditionally (never skipping when `prev == false`,
///    because exiting games & Windows DWM reset the OS cursor visibility behind our back!).
pub fn set_main_cursor_visible(app: &AppHandle, visible: bool) {
    set_main_cursor_visible_inner(app, visible, true);
}

fn set_main_cursor_visible_inner(app: &AppHandle, visible: bool, send_nudge: bool) {
    if !visible
        && (dualsense::is_desktop_mouse_active() || live_stream::is_web_stream_cursor_forced())
    {
        return;
    }
    MAIN_CURSOR_VISIBLE.store(visible, std::sync::atomic::Ordering::SeqCst);
    if visible {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.set_cursor_visible(true);
            #[cfg(target_os = "windows")]
            {
                let _ = app.run_on_main_thread(|| {
                    #[link(name = "user32")]
                    extern "system" {
                        fn LoadCursorW(hInstance: isize, lpCursorName: *const u16) -> isize;
                        fn SetCursor(hCursor: isize) -> isize;
                        fn ShowCursor(bShow: i32) -> i32;
                    }
                    unsafe {
                        // Ensure Win32 per-thread cursor display counter is >= 0
                        for _ in 0..8 {
                            if ShowCursor(1) >= 0 {
                                break;
                            }
                        }
                        let arrow = LoadCursorW(0, 32512usize as *const u16); // IDC_ARROW
                        if arrow != 0 {
                            SetCursor(arrow);
                        }
                    }
                });
            }
        }
        if send_nudge {
            stamp_synthetic_cursor_move();
            dualsense::wake_desktop_cursor();
        }
    } else if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_cursor_visible(false);
        #[cfg(target_os = "windows")]
        {
            let _ = app.run_on_main_thread(|| {
                #[link(name = "user32")]
                extern "system" {
                    fn SetCursor(hCursor: isize) -> isize;
                    fn ShowCursor(bShow: i32) -> i32;
                }
                unsafe {
                    for _ in 0..8 {
                        if ShowCursor(0) < 0 {
                            break;
                        }
                    }
                    SetCursor(0);
                }
            });
        }
    }
}

/// Native Win32 physical-mouse watcher (40ms `GetCursorPos` poll, ~0% CPU):
/// Moving a REAL physical mouse anywhere on screen immediately reveals the OS & WebView cursor
/// (even from a parked screen corner or when a modal/wizard is open!), and cleanly hides it in
/// place after `cursor_auto_hide_seconds` (default 3s) of stillness!
fn start_physical_mouse_watcher(app: AppHandle) {
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        #[derive(Copy, Clone, Default)]
        struct POINT {
            x: i32,
            y: i32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn GetCursorPos(lpPoint: *mut POINT) -> i32;
        }

        std::thread::spawn(move || {
            let mut last_pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut last_pt);
            }
            let mut last_physical_move = std::time::Instant::now();
            let mut shown_by_physical = false;

            loop {
                std::thread::sleep(std::time::Duration::from_millis(40));

                if !CURSOR_AUTO_HIDE_ENABLED.load(std::sync::atomic::Ordering::SeqCst) {
                    if !MAIN_CURSOR_VISIBLE.load(std::sync::atomic::Ordering::SeqCst) {
                        set_main_cursor_visible_inner(&app, true, false);
                        let _ = app.emit("physical-mouse-visible", true);
                    }
                    shown_by_physical = false;
                    PHYSICAL_MOUSE_VISIBLE.store(false, std::sync::atomic::Ordering::SeqCst);
                    continue;
                }

                // Never interfere while Controller Mouse Mode or Web Live Stream cursor display is active,
                // or while a game owns foreground!
                if dualsense::is_desktop_mouse_active() || live_stream::is_web_stream_cursor_forced() {
                    shown_by_physical = false;
                    PHYSICAL_MOUSE_VISIBLE.store(false, std::sync::atomic::Ordering::SeqCst);
                    unsafe {
                        let _ = GetCursorPos(&mut last_pt);
                    }
                    continue;
                }
                if let Some(st) = app.try_state::<AppState>() {
                    if st.launcher.get_running().is_some() && !st.launcher.is_overlay_active() {
                        shown_by_physical = false;
                        PHYSICAL_MOUSE_VISIBLE.store(false, std::sync::atomic::Ordering::SeqCst);
                        unsafe {
                            let _ = GetCursorPos(&mut last_pt);
                        }
                        continue;
                    }
                }

                let mut pt = POINT::default();
                if unsafe { GetCursorPos(&mut pt) } == 0 {
                    continue;
                }

                let dx = (pt.x - last_pt.x).abs();
                let dy = (pt.y - last_pt.y).abs();
                let synthetic_recent =
                    now_mono_ms().saturating_sub(LAST_SYNTHETIC_CURSOR_MS.load(std::sync::atomic::Ordering::SeqCst))
                        < 360;

                if synthetic_recent {
                    last_pt = pt;
                    continue;
                }

                if dx + dy >= 5 {
                    last_pt = pt;
                    last_physical_move = std::time::Instant::now();
                    if !shown_by_physical {
                        shown_by_physical = true;
                        PHYSICAL_MOUSE_VISIBLE.store(true, std::sync::atomic::Ordering::SeqCst);
                        set_main_cursor_visible_inner(&app, true, false);
                        let _ = app.emit("physical-mouse-visible", true);
                    }
                } else if shown_by_physical {
                    let hide_secs = CURSOR_AUTO_HIDE_SECONDS
                        .load(std::sync::atomic::Ordering::SeqCst)
                        .max(1);
                    if last_physical_move.elapsed() >= std::time::Duration::from_secs(hide_secs) {
                        shown_by_physical = false;
                        PHYSICAL_MOUSE_VISIBLE.store(false, std::sync::atomic::Ordering::SeqCst);
                        set_main_cursor_visible_inner(&app, false, false);
                        let _ = app.emit("physical-mouse-visible", false);
                    }
                }
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }
}

/// Strictly hides AND corner-parks the Windows OS cursor whenever PrimeStation is in Controller Mode
/// AND `cursorAutoHide` is enabled in Settings — doing NOTHING if Mouse Mode is active or if the
/// user disabled Cursor Auto-Hide!
pub fn hide_and_park_cursor_if_controller_mode(app: &AppHandle) {
    if dualsense::is_desktop_mouse_active()
        || live_stream::is_web_stream_cursor_forced()
        || !CURSOR_AUTO_HIDE_ENABLED.load(std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    PHYSICAL_MOUSE_VISIBLE.store(false, std::sync::atomic::Ordering::SeqCst);
    overlay_hud::set_cursor_overlay(false);
    set_main_cursor_visible_inner(app, false, false);
    stamp_synthetic_cursor_move();
    dualsense::park_desktop_cursor_corner();
}

/// Immediately hides & corner-parks the OS cursor AND runs 180ms / 450ms follow-up passes so
/// Windows DWM / DirectX `WM_ACTIVATE` can never resurrect an unwanted arrow after closing Overlay!
pub fn hide_and_park_cursor_with_settle(app: &AppHandle) {
    if !CURSOR_AUTO_HIDE_ENABLED.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    hide_and_park_cursor_if_controller_mode(app);
    let app_clone = app.clone();
    std::thread::spawn(move || {
        for delay_ms in [180u64, 270u64] {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
            if dualsense::is_desktop_mouse_active()
                || !CURSOR_AUTO_HIDE_ENABLED.load(std::sync::atomic::Ordering::SeqCst)
            {
                return;
            }
            hide_and_park_cursor_if_controller_mode(&app_clone);
        }
    });
}

#[tauri::command]
fn set_cursor_visible_cmd(app: AppHandle, visible: bool, park: Option<bool>) {
    if !visible {
        if !CURSOR_AUTO_HIDE_ENABLED.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        if park.unwrap_or(true) {
            hide_and_park_cursor_with_settle(&app);
        } else {
            // Physical-mouse 3-second idle auto-hide: hide cleanly in place WITHOUT jumping the cursor!
            if !dualsense::is_desktop_mouse_active() {
                set_main_cursor_visible(&app, false);
            }
        }
    } else {
        set_main_cursor_visible(&app, true);
    }
}

#[tauri::command]
fn set_forced_mouse_mode_cmd(app: AppHandle, state: State<AppState>, active: bool) {
    state
        .dualsense
        .send(DualSenseCommand::SetForcedMouseMode(active));
    if active {
        dualsense::unpark_desktop_cursor_if_parked();
        set_main_cursor_visible(&app, true);
        overlay_hud::set_cursor_overlay(true);
    } else {
        overlay_hud::set_cursor_overlay(false);
        set_main_cursor_visible(&app, false);
        dualsense::park_desktop_cursor_corner();
    }
}

#[tauri::command]
fn restart_as_admin_cmd(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    logger::info("app", "restart_as_admin_cmd invoked — requesting UAC elevation");
    let _ = browser::close(&app);
    state.transmission.shutdown_daemon();
    system::restart_as_administrator()?;
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_cursor_visible(true);
        let _ = win.set_always_on_top(false);
        let _ = win.hide();
    }
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(250));
        std::process::exit(0);
    });
    app.exit(0);
    Ok(())
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CpuSensorInstallResult {
    installed: bool,
    needs_admin_relaunch: bool,
    message: String,
}

#[tauri::command]
async fn install_cpu_sensor_driver_cmd(
    state: State<'_, AppState>,
) -> Result<CpuSensorInstallResult, String> {
    let msg = sensors::install_pawnio_driver().await?;
    state.telemetry.force_sensor_reprobe();
    let elevated = system::is_process_elevated();
    Ok(CpuSensorInstallResult {
        installed: true,
        needs_admin_relaunch: !elevated,
        message: msg,
    })
}

#[tauri::command]
async fn get_dualsense_accessories_status_cmd() -> Result<system::DualSenseAccessoriesStatus, String> {
    tauri::async_runtime::spawn_blocking(system::get_dualsense_accessories_status)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_or_launch_dualsense_accessories_cmd(
    app: AppHandle,
    force_reinstall: Option<bool>,
) -> Result<String, String> {
    system::install_or_launch_dualsense_accessories(&app, force_reinstall.unwrap_or(false)).await
}

#[tauri::command]
async fn get_virtual_driver_status_cmd() -> Result<VirtualControllerDriverStatus, String> {
    tauri::async_runtime::spawn_blocking(translator::get_driver_status)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_vigembus_driver_cmd(
    app: AppHandle,
    download_url: Option<String>,
    force_update: Option<bool>,
) -> Result<String, String> {
    translator::install_vigembus_driver(
        &app,
        download_url.as_deref(),
        force_update.unwrap_or(false),
    )
    .await
}

#[tauri::command]
async fn check_driver_updates_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<DriverUpdateItem>, String> {
    let telemetry = state.telemetry.snapshot();
    let token = state
        .settings
        .lock()
        .map(|s| s.github_token.clone())
        .unwrap_or_default();
    Ok(drivers::check_all_driver_updates(telemetry, token).await)
}

#[tauri::command]
async fn install_driver_update_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    driver_id: String,
    download_url: Option<String>,
    force_reinstall: Option<bool>,
) -> Result<String, String> {
    match driver_id.as_str() {
        "vigembus" => {
            translator::install_vigembus_driver(
                &app,
                download_url.as_deref(),
                force_reinstall.unwrap_or(true),
            )
            .await
        }
        "pawnio" => {
            let msg = sensors::install_pawnio_driver().await?;
            state.telemetry.force_sensor_reprobe();
            Ok(msg)
        }
        "ps_accessories" => {
            system::install_or_launch_dualsense_accessories(&app, force_reinstall.unwrap_or(false))
                .await
        }
        "ffmpeg" => capture::install_ffmpeg_binary().await,
        "xbox_accessories" => drivers::launch_xbox_accessories(&app),
        "nvidia" => {
            if let Some(url) = download_url.filter(|u| u.starts_with("https://")) {
                drivers::download_and_launch_driver_exe(&app, "nvidia", &url).await
            } else {
                system::open_external_url("https://www.nvidia.com/en-us/drivers/")?;
                Ok("opened_url".to_string())
            }
        }
        "amd_radeon" => {
            let url = download_url
                .filter(|u| u.starts_with("https://"))
                .unwrap_or_else(|| "https://www.amd.com/en/support/download/drivers.html".into());
            system::open_external_url(&url)?;
            Ok("opened_url".to_string())
        }
        other => Err(format!("Unknown driver id: {}", other)),
    }
}

/// Synchronously flushes all critical PrimeStation JSON state (`settings`, `games`, `trophies`,
/// `captured_media`, lifetime `stats`) AND backs up every discoverable game save into the active
/// profile's local Data Pool (`<AppData>/profiles/<profile_id>/saves/<game_id>`).
/// Called on `exit_app`, `system_power_cmd`, OS `WindowEvent::CloseRequested`, and Web Portal `/api/power`
/// so no save data or progress can EVER be lost on shutdown or app close!
pub(crate) fn persist_critical_state_and_saves_sync(state: &AppState) {
    let base_dir = state.storage.base_dir.clone();
    let (active_profile_folder, save_sync_enabled) = state
        .settings
        .lock()
        .map(|s| {
            let _ = state.storage.save_settings(&s);
            (
                save_vault::profile_folder_name(&s, &s.active_profile_id),
                s.save_vault.game_save_sync_enabled,
            )
        })
        .unwrap_or_else(|_| ("Player".to_string(), false));
    let games_snapshot = state
        .games
        .lock()
        .map(|g| {
            let _ = state.storage.save_games(&g);
            g.clone()
        })
        .unwrap_or_default();
    if let Ok(tr) = state.trophies.lock() {
        let _ = state.storage.save_trophies(&tr);
    }
    if let Ok(cm) = state.captured_media.lock() {
        let _ = state.storage.save_captured_media(&cm);
    }
    state.telemetry.persist_lifetime_stats_now(&base_dir);
    state.telemetry.persist_recent_history_now(&base_dir);
    // ONLY copy game saves if the user explicitly opted into Game Save Sync!
    if save_sync_enabled {
        save_vault::backup_active_profile_local_sync(&base_dir, &games_snapshot, &active_profile_folder);
    }
}

#[tauri::command]
fn exit_app(app: AppHandle, state: State<AppState>) {
    logger::info("app", "exit_app invoked — backing up saves & shutting down PrimeStation cleanly");
    persist_critical_state_and_saves_sync(&state);
    // Unplug any active virtual controller cleanly BEFORE process exit so Windows never keeps a ghost pad!
    state.dualsense.send(DualSenseCommand::SetGameTranslation {
        mode: "none".to_string(),
        rumble_passthrough: false,
        game_title: String::new(),
    });
    state.apple_tv_stream.stop();
    state.live_stream.stop_stream();
    // Guaranteed unstoppable exit (<= 300ms): close embedded browser, drop Always-on-Top,
    // dismiss any hidden game error dialogs, shut down torrent daemon non-blockingly, and guarantee process exit!
    state.capture.stop_replay_buffer();
    state.live_stream.stop_stream();
    state.web_portal.stop();
    state.discord_rpc.clear_presence();
    if let Ok(s) = state.settings.lock() {
        if s.true_console_boot.enabled && s.true_console_boot.auto_launch_explorer_on_exit {
            let _ = true_console_boot::launch_windows_desktop();
        }
    }
    launcher::cleanup_on_app_exit(&state.launcher);
    let _ = browser::close(&app);
    overlay_hud::set_cursor_overlay(false);
    dualsense::unpark_desktop_cursor_if_parked();
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_cursor_visible(true);
        let _ = win.set_always_on_top(false);
        let _ = win.hide();
    }
    state.capture.stop_replay_buffer();
    state.transmission.shutdown_daemon();
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(280));
        std::process::exit(0);
    });
    app.exit(0);
}

#[tauri::command]
fn get_games(app: AppHandle, state: State<AppState>) -> Vec<Game> {
    let mut games = match state.games.lock() {
        Ok(g) => g,
        Err(_) => return Vec::new(),
    };
    let pruned = scanner::prune_missing_games(&mut games);
    let snapshot = games.clone();
    drop(games);
    if pruned > 0 {
        let _ = state.storage.save_games(&snapshot);
        let _ = app.emit("games-updated", snapshot.clone());
    }
    snapshot
}

#[tauri::command]
fn clear_all_games(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let mut games = state.games.lock().map_err(|e| e.to_string())?;
    games.clear();
    state.storage.save_games(&games)?;
    if let Ok(mut s) = state.settings.lock() {
        s.demo_mode = false;
        let _ = state.storage.save_settings(&s);
    }
    let _ = app.emit("games-updated", games.clone());
    Ok(())
}

#[tauri::command]
async fn scan_library(app: AppHandle, state: State<'_, AppState>) -> Result<ScanSummary, String> {
    let (folders, excluded, sgdb_key, rawg_key) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.scan_folders.clone(),
                s.excluded_games.clone(),
                s.steamgriddb_api_key.clone(),
                s.rawg_api_key.clone(),
            )
        })
        .unwrap_or_default();

    let (summary, pending_ids) = {
        let mut games = state.games.lock().map_err(|e| e.to_string())?;
        let summary = scanner::scan_all_games(&mut games, &folders, &excluded);
        let _ = state.storage.save_games(&games);
        let pending: Vec<String> = games
            .iter()
            .filter(|g| !g.metadata_fetched)
            .map(|g| g.id.clone())
            .collect();
        (summary, pending)
    };

    let _ = app.emit("games-updated", get_games_vec(&state.games));

    if !pending_ids.is_empty() {
        let games_arc = Arc::clone(&state.games);
        let artwork_dir = state.storage.artwork_dir.clone();
        let base_dir = state.storage.base_dir.clone();
        let app_clone = app.clone();

        tauri::async_runtime::spawn(async move {
            let storage = Storage::new(base_dir);
            for gid in pending_ids {
                let target_opt = games_arc
                    .lock()
                    .ok()
                    .and_then(|list| list.iter().find(|g| g.id == gid).cloned());
                if let Some(mut game) = target_opt {
                    let _ = metadata::enrich_game_metadata(
                        &mut game,
                        &artwork_dir,
                        &sgdb_key,
                        &rawg_key,
                    )
                    .await;
                    if let Ok(mut list) = games_arc.lock() {
                        if let Some(slot) = list.iter_mut().find(|g| g.id == gid) {
                            *slot = game;
                        }
                        let _ = storage.save_games(&list);
                        let _ = app_clone.emit("games-updated", list.clone());
                    }
                }
            }
        });
    }

    Ok(summary)
}

#[tauri::command]
async fn add_game_executable(
    app: AppHandle,
    state: State<'_, AppState>,
    exe_path: String,
    custom_title: Option<String>,
) -> Result<Game, String> {
    let mut game = scanner::create_game_from_executable(&PathBuf::from(&exe_path), custom_title);
    let (sgdb_key, rawg_key) = state
        .settings
        .lock()
        .map(|s| (s.steamgriddb_api_key.clone(), s.rawg_api_key.clone()))
        .unwrap_or_default();

    let _ = metadata::enrich_game_metadata(
        &mut game,
        &state.storage.artwork_dir,
        &sgdb_key,
        &rawg_key,
    )
    .await;

    {
        let mut games = state.games.lock().map_err(|e| e.to_string())?;
        games.insert(0, game.clone());
        state.storage.save_games(&games)?;
        let _ = app.emit("games-updated", games.clone());
    }
    Ok(game)
}

#[tauri::command]
async fn refresh_game_metadata(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    override_query: Option<String>,
) -> Result<Game, String> {
    let mut game = {
        let games = state.games.lock().map_err(|e| e.to_string())?;
        games
            .iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Game not found".to_string())?
    };

    if let Some(q) = override_query.filter(|s| !s.trim().is_empty()) {
        game.title = q.trim().to_string();
        game.sort_title = game.title.to_lowercase();
    }
    game.cover_path = None;
    game.hero_path = None;
    game.logo_path = None;
    game.videos.clear();
    game.metadata_fetched = false;

    let (sgdb_key, rawg_key) = state
        .settings
        .lock()
        .map(|s| (s.steamgriddb_api_key.clone(), s.rawg_api_key.clone()))
        .unwrap_or_default();

    let _ = metadata::enrich_game_metadata(
        &mut game,
        &state.storage.artwork_dir,
        &sgdb_key,
        &rawg_key,
    )
    .await;

    {
        let mut games = state.games.lock().map_err(|e| e.to_string())?;
        if let Some(slot) = games.iter_mut().find(|g| g.id == game_id) {
            *slot = game.clone();
        }
        state.storage.save_games(&games)?;
        let _ = app.emit("games-updated", games.clone());
    }

    Ok(game)
}

#[tauri::command]
async fn search_game_metadata_cmd(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<MetadataCandidate>, String> {
    let artwork_dir = state.storage.artwork_dir.clone();
    Ok(metadata::search_metadata_candidates(&artwork_dir, &query).await)
}

#[tauri::command]
async fn apply_game_metadata_match_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    candidate: MetadataCandidate,
) -> Result<Game, String> {
    let mut game = {
        let games = state.games.lock().map_err(|e| e.to_string())?;
        games
            .iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Game not found".to_string())?
    };

    let (sgdb_key, rawg_key) = state
        .settings
        .lock()
        .map(|s| (s.steamgriddb_api_key.clone(), s.rawg_api_key.clone()))
        .unwrap_or_default();

    let _ = metadata::apply_metadata_candidate(
        &mut game,
        &candidate,
        &state.storage.artwork_dir,
        &sgdb_key,
        &rawg_key,
    )
    .await;

    {
        let mut games = state.games.lock().map_err(|e| e.to_string())?;
        if let Some(slot) = games.iter_mut().find(|g| g.id == game_id) {
            *slot = game.clone();
        }
        state.storage.save_games(&games)?;
        let _ = app.emit("games-updated", games.clone());
    }

    Ok(game)
}

#[tauri::command]
fn set_game_artwork_file(
    app: AppHandle,
    state: State<AppState>,
    game_id: String,
    slot: String,
    source_path: String,
) -> Result<Game, String> {
    let mut games = state.games.lock().map_err(|e| e.to_string())?;
    let game = games
        .iter_mut()
        .find(|g| g.id == game_id)
        .ok_or_else(|| "Game not found".to_string())?;
    metadata::set_custom_artwork(
        game,
        &state.storage.artwork_dir,
        &slot,
        &PathBuf::from(source_path),
    )?;
    let updated = game.clone();
    state.storage.save_games(&games)?;
    let _ = app.emit("games-updated", games.clone());
    Ok(updated)
}

#[tauri::command]
fn update_game(app: AppHandle, state: State<AppState>, game: Game) -> Result<Game, String> {
    let mut games = state.games.lock().map_err(|e| e.to_string())?;
    if let Some(slot) = games.iter_mut().find(|g| g.id == game.id) {
        *slot = game.clone();
        state.storage.save_games(&games)?;
        let _ = app.emit("games-updated", games.clone());
        return Ok(game);
    }
    Err("Game not found".into())
}

#[tauri::command]
async fn list_game_exe_candidates_cmd(
    state: State<'_, AppState>,
    game_id: String,
) -> Result<Vec<models::ExeCandidate>, String> {
    let game = {
        let lock = state.games.lock().map_err(|e| e.to_string())?;
        lock.iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Game not found".to_string())?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let root: Option<PathBuf> = game
            .install_dir
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .or_else(|| {
                game.executable_path
                    .as_ref()
                    .and_then(|e| PathBuf::from(e).parent().map(|p| p.to_path_buf()))
            });
        let current_key = game
            .executable_path
            .as_ref()
            .map(|e| e.replace('\\', "/").to_lowercase());
        let mut out: Vec<models::ExeCandidate> = Vec::new();
        if let Some(root) = root {
            for (idx, (score, path, size)) in scanner::list_exe_candidates(&root)
                .into_iter()
                .take(24)
                .enumerate()
            {
                let full = path.to_string_lossy().to_string();
                let rel = path
                    .strip_prefix(&root)
                    .map(|r| r.to_string_lossy().to_string())
                    .unwrap_or_else(|_| full.clone());
                let file_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let current = current_key.as_deref()
                    == Some(full.replace('\\', "/").to_lowercase().as_str());
                out.push(models::ExeCandidate {
                    path: full,
                    relative_path: rel,
                    file_name,
                    size_bytes: size,
                    score,
                    recommended: idx == 0,
                    current,
                });
            }
        }
        // Make sure the currently configured exe is always selectable, even outside the root.
        if let Some(cur) = &game.executable_path {
            if !out.iter().any(|c| c.current) {
                let p = PathBuf::from(cur);
                if p.is_file() {
                    out.insert(
                        0,
                        models::ExeCandidate {
                            path: cur.clone(),
                            relative_path: cur.clone(),
                            file_name: p
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default(),
                            size_bytes: std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0),
                            score: 0,
                            recommended: false,
                            current: true,
                        },
                    );
                }
            }
        }
        Ok(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_game_executable_cmd(
    app: AppHandle,
    state: State<AppState>,
    game_id: String,
    exe_path: Option<String>,
) -> Result<Game, String> {
    if let Some(path) = &exe_path {
        let p = PathBuf::from(path);
        let is_exe = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if !p.is_file() || !is_exe {
            return Err(format!("Not a valid executable: {path}"));
        }
    }
    let mut games = state.games.lock().map_err(|e| e.to_string())?;
    let slot = games
        .iter_mut()
        .find(|g| g.id == game_id)
        .ok_or_else(|| "Game not found".to_string())?;
    if let Some(path) = exe_path {
        let outside_root = slot
            .install_dir
            .as_ref()
            .map(|d| {
                !path
                    .replace('\\', "/")
                    .to_lowercase()
                    .starts_with(&d.replace('\\', "/").to_lowercase())
            })
            .unwrap_or(true);
        if outside_root {
            slot.install_dir = PathBuf::from(&path)
                .parent()
                .map(|p| p.to_string_lossy().to_string());
        }
        slot.executable_path = Some(path);
    }
    slot.exe_uncertain = false;
    slot.exe_confirmed = true;
    let updated = slot.clone();
    state.storage.save_games(&games)?;
    let _ = app.emit("games-updated", games.clone());
    Ok(updated)
}

#[tauri::command]
fn remove_game(app: AppHandle, state: State<AppState>, game_id: String) -> Result<(), String> {
    let mut games = state.games.lock().map_err(|e| e.to_string())?;
    games.retain(|g| g.id != game_id);
    state.storage.save_games(&games)?;
    let _ = app.emit("games-updated", games.clone());
    Ok(())
}

#[tauri::command]
fn exclude_game(
    app: AppHandle,
    state: State<AppState>,
    game_id: String,
) -> Result<AppSettings, String> {
    let removed_game = {
        let mut games = state.games.lock().map_err(|e| e.to_string())?;
        let idx = games
            .iter()
            .position(|g| g.id == game_id)
            .ok_or_else(|| "Game not found".to_string())?;
        let removed = games.remove(idx);
        state.storage.save_games(&games)?;
        let _ = app.emit("games-updated", games.clone());
        removed
    };

    let updated_settings = {
        let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
        let entry = ExcludedGame {
            id: uuid::Uuid::new_v4().to_string(),
            title: removed_game.title.clone(),
            source: removed_game.source.clone(),
            external_id: removed_game.external_id.clone(),
            executable_path: removed_game.executable_path.clone(),
            install_dir: removed_game.install_dir.clone(),
        };
        if !scanner::is_game_excluded(&removed_game, &settings.excluded_games) {
            settings.excluded_games.push(entry);
        }
        state.storage.save_settings(&settings)?;
        settings.clone()
    };

    Ok(updated_settings)
}

#[tauri::command]
fn restore_excluded_game(
    state: State<AppState>,
    excluded_id: String,
) -> Result<AppSettings, String> {
    let mut settings = state.settings.lock().map_err(|e| e.to_string())?;
    settings.excluded_games.retain(|e| e.id != excluded_id);
    state.storage.save_settings(&settings)?;
    Ok(settings.clone())
}

#[tauri::command]
fn launch_game_cmd(
    app: AppHandle,
    state: State<AppState>,
    game_id: String,
) -> Result<RunningGameInfo, String> {
    launch_game_inner(app, &state, game_id)
}

pub(crate) fn launch_game_inner(
    app: AppHandle,
    state: &AppState,
    game_id: String,
) -> Result<RunningGameInfo, String> {
    let game = {
        let games = state.games.lock().map_err(|e| e.to_string())?;
        games
            .iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Game not found".to_string())?
    };

    let (ds_settings, perf_settings, tx_settings) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.dualsense.clone(),
                s.performance.clone(),
                s.transmission.clone(),
            )
        })
        .unwrap_or_default();

    if ds_settings.haptics_enabled {
        state.dualsense.send(DualSenseCommand::TriggerHaptic {
            left: 110,
            right: 85,
            duration_ms: 140,
        });
    }

    // Per-game Automatic Virtual Controller Input Translation (ViGEmBus):
    // Plug in the virtual Xbox 360 or DUALSHOCK 4 BEFORE spawning the game process so the game
    // immediately detects the translated controller on startup!
    let ctrl_status = state.dualsense.get_status();
    let has_sony = ctrl_status.connected_controllers.iter().any(|c| {
        matches!(
            c.controller_type.as_str(),
            "dualsense" | "dualsense_edge" | "dualshock4"
        )
    });
    let has_xbox = ctrl_status
        .connected_controllers
        .iter()
        .any(|c| c.controller_type == "xbox");

    let vigem_mode = ds_settings.vigem_activation_mode.as_str();
    let effective_translation_enabled =
        ds_settings.input_translation_enabled && vigem_mode != "disabled";
    let desired_translation = if vigem_mode == "always" && effective_translation_enabled && has_sony
    {
        translator::TranslationMode::PlayStationToXbox
    } else {
        translator::resolve_translation_mode(
            &game.controller_support,
            effective_translation_enabled,
            ds_settings.translate_ps_to_xbox,
            ds_settings.translate_xbox_to_ps,
            has_sony,
            has_xbox,
        )
    };

    if desired_translation != translator::TranslationMode::None {
        if cfg!(target_os = "windows") && !translator::is_vigembus_installed() {
            logger::warn(
                "translator",
                &format!(
                    "Game '{}' requested {:?} translation, but ViGEmBus driver is not installed yet.",
                    game.title, desired_translation
                ),
            );
            let _ = app.emit("vigembus-missing", game.title.clone());
        } else {
            state.dualsense.send(DualSenseCommand::SetGameTranslation {
                mode: desired_translation.as_str().to_string(),
                rumble_passthrough: ds_settings.translation_rumble_passthrough,
                game_title: game.title.clone(),
            });
            // Brief settle pause so Windows PnP registers the virtual controller before the game boots!
            #[cfg(target_os = "windows")]
            std::thread::sleep(std::time::Duration::from_millis(180));
        }
    } else {
        state.dualsense.send(DualSenseCommand::SetGameTranslation {
            mode: "none".to_string(),
            rumble_passthrough: false,
            game_title: String::new(),
        });
    }

    // IMPORTANT: Keep input UNLOCKED during the "launching" screen so the user can press Circle (Cancel Launch)!
    // Once the game's actual window appears ON TOP of PrimeStation, `on_game_ready` engages strict in-game
    // input lockout & Game Performance Mode automatically!
    let games_arc = Arc::clone(&state.games);
    let tx_for_ready = Arc::clone(&state.transmission);
    let tx_for_exit = Arc::clone(&state.transmission);
    let settings_for_exit = Arc::clone(&state.settings);
    let base_dir = state.storage.base_dir.clone();
    let app_for_ready = app.clone();
    let app_for_save = app.clone();
    let perf_for_ready = perf_settings.clone();
    let tx_cfg_for_ready = tx_settings.clone();

    let game_for_ready = game.clone();
    let game_for_exit = game.clone();
    let launch_res = launcher::launch_game(
        &app,
        &game,
        &state.launcher,
        Box::new(move || {
            // Game window is now visibly ON TOP of PrimeStation! Lock input & engage Game Performance Mode.
            if let Some(st) = app_for_ready.try_state::<AppState>() {
                let gpid = st.launcher.get_running().and_then(|r| r.pid);
                st.diagnostic_hud.set_game_state(true, gpid, &st.telemetry);
                st.dualsense.send(DualSenseCommand::SetGameLocked(true));

                // Start Instant Replay rolling buffer if user opted in!
                let (cap_cfg, trophy_cfg, active_profile_id) = st
                    .settings
                    .lock()
                    .map(|s| (s.capture.clone(), s.trophies.clone(), s.active_profile_id.clone()))
                    .unwrap_or_default();
                if cap_cfg.instant_replay_enabled {
                    // Always start a FRESH OBS-grade GPU DVR buffer 1.2s AFTER the game window becomes active so
                    // DXGI Desktop Duplication attaches directly to live gameplay (NEVER stale menus!).
                    // Re-checks `instant_replay_enabled` after sleep so turning DVR OFF is 100% authoritative!
                    let cap_arc = Arc::clone(&st.capture);
                    let app_dvr = app_for_ready.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(1200));
                        let (still_on, latest_cfg, vendor_hint) = app_dvr
                            .try_state::<AppState>()
                            .map(|s| {
                                let cfg = s
                                    .settings
                                    .lock()
                                    .map(|x| x.capture.clone())
                                    .unwrap_or_default();
                                let v = s.telemetry.snapshot().gpu_vendor;
                                (cfg.instant_replay_enabled && s.launcher.get_running().is_some(), cfg, v)
                            })
                            .unwrap_or((false, crate::models::CaptureSettings::default(), None));
                        if still_on {
                            let _ = cap_arc.start_replay_buffer(&latest_cfg, vendor_hint.as_deref());
                        }
                    });
                }

                // Update Discord Rich Presence to active game!
                {
                    let rpc = Arc::clone(&st.discord_rpc);
                    let title = game_for_ready.title.clone();
                    let started_epoch = Utc::now().timestamp();
                    std::thread::spawn(move || {
                        rpc.set_game_presence(&title, None, Some(started_epoch));
                    });
                }

                // Start lightweight local Trophy Watcher (polls every 8s while this game runs)
                if trophy_cfg.enabled {
                    let app_t = app_for_ready.clone();
                    let g_t = game_for_ready.clone();
                    let prof_t = active_profile_id.clone();
                    let trophies_arc = Arc::clone(&st.trophies);
                    let base_t = st.storage.base_dir.clone();
                    std::thread::spawn(move || {
                        let mut prev = trophies::scan_game_trophies(&g_t, &prof_t);
                        if let Some(ref snap) = prev {
                            if let Ok(mut lock) = trophies_arc.lock() {
                                if let Some(slot) = lock.iter_mut().find(|x| x.game_id == g_t.id) {
                                    *slot = snap.clone();
                                } else {
                                    lock.push(snap.clone());
                                }
                                let _ = Storage::new(base_t.clone()).save_trophies(&lock);
                            }
                        }
                        loop {
                            std::thread::sleep(std::time::Duration::from_secs(8));
                            let still_running = app_t
                                .try_state::<AppState>()
                                .and_then(|s| s.launcher.get_running())
                                .map(|r| r.game_id == g_t.id)
                                .unwrap_or(false);
                            if !still_running {
                                break;
                            }
                            if let Some(curr) = trophies::scan_game_trophies(&g_t, &prof_t) {
                                let newly = trophies::diff_newly_unlocked(prev.as_ref(), &curr);
                                if !newly.is_empty() {
                                    for tr in newly {
                                        toast_osd::record_trophy_unlock(&g_t.id);
                                        if trophy_cfg.show_toast
                                            && !launcher::is_primestation_foreground()
                                        {
                                            let (is_hu, glyph_family) = current_osd_context(&app_t);
                                            let tier_lbl = match tr.tier.as_str() {
                                                "platinum" => {
                                                    if is_hu { "Platina" } else { "Platinum" }
                                                }
                                                "gold" => {
                                                    if is_hu { "Arany" } else { "Gold" }
                                                }
                                                "silver" => {
                                                    if is_hu { "Ezüst" } else { "Silver" }
                                                }
                                                _ => {
                                                    if is_hu { "Bronz" } else { "Bronze" }
                                                }
                                            };
                                            toast_osd::show_toast(
                                                &app_t,
                                                toast_osd::OsdToastPayload {
                                                    id: 0,
                                                    title: tr.title.clone(),
                                                    subtitle: format!(
                                                        "{} • {} ({}/{})",
                                                        tier_lbl, g_t.title, curr.unlocked, curr.total
                                                    ),
                                                    tag: if is_hu {
                                                        "TRÓFEA MEGSZEREZVE".into()
                                                    } else {
                                                        "TROPHY UNLOCKED".into()
                                                    },
                                                    kind: "trophy".into(),
                                                    tier: Some(tr.tier.clone()),
                                                    show_guide_hint: true,
                                                    glyph_family,
                                                    language: if is_hu { "hu".into() } else { "en".into() },
                                                    duration_ms: 5600,
                                                    res_base_px: 0.0,
                                                    ui_scale: String::new(),
                                                },
                                            );
                                        }
                                        let _ = app_t.emit(
                                            "trophy-unlocked",
                                            TrophyUnlockEvent {
                                                game_id: g_t.id.clone(),
                                                game_title: g_t.title.clone(),
                                                trophy: tr,
                                                total_unlocked: curr.unlocked,
                                                total_count: curr.total,
                                            },
                                        );
                                    }
                                    if let Ok(mut lock) = trophies_arc.lock() {
                                        if let Some(slot) =
                                            lock.iter_mut().find(|x| x.game_id == g_t.id)
                                        {
                                            *slot = curr.clone();
                                        } else {
                                            lock.push(curr.clone());
                                        }
                                        let _ = Storage::new(base_t.clone()).save_trophies(&lock);
                                    }

                                    // Auto-save Instant Replay clip on trophy unlock when BOTH
                                    // `trophies.auto_replay_on_unlock` AND DVR (`capture.instant_replay_enabled`) are ON!
                                    let should_auto_replay = app_t
                                        .try_state::<AppState>()
                                        .and_then(|s| s.settings.lock().ok().map(|cfg| {
                                            cfg.trophies.auto_replay_on_unlock
                                                && cfg.capture.instant_replay_enabled
                                        }))
                                        .unwrap_or(false);
                                    if should_auto_replay {
                                        let app_r = app_t.clone();
                                        let gid_r = g_t.id.clone();
                                        let gtitle_r = g_t.title.clone();
                                        tauri::async_runtime::spawn(async move {
                                            // Wait 2.0s so the trophy popup & celebration moment are inside the clip!
                                            tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
                                            let _ = perform_instant_replay_save(
                                                app_r,
                                                Some(gid_r),
                                                Some(gtitle_r),
                                            )
                                            .await;
                                        });
                                    }
                                }
                                prev = Some(curr);
                            }
                        }
                    });
                }

                if perf_for_ready.game_mode_enabled {
                    if perf_for_ready.lower_process_priority_in_game {
                        system::set_process_low_priority(true);
                    }
                    if perf_for_ready.reduce_controller_polling_in_game {
                        st.dualsense.send(DualSenseCommand::SetInGameLowPower(true));
                    }
                    if perf_for_ready.suspend_dashboard_in_game {
                        st.telemetry.set_paused(true);
                        st.network.set_paused(true);
                    }
                    if perf_for_ready.pause_torrents_in_game {
                        let tx_arc = Arc::clone(&tx_for_ready);
                        let cfg = tx_cfg_for_ready.clone();
                        tauri::async_runtime::spawn(async move {
                            tx_arc.pause_active_for_game(&cfg).await;
                        });
                    }
                }
            }
        }),
        Box::new(move |gid, elapsed_mins| {
            // Restore full performance, capture completed session FPS + HW telemetry benchmark, unplug virtual controller & unlock PrimeStation
            system::set_process_low_priority(false);
            let mut session_bench: Option<crate::fps_tracker::SessionBenchmarkResult> = None;
            let mut session_hw = crate::diagnostic_hud::SessionHardwareSummary::default();
            let mut active_hw_profile: Option<crate::models::HardwareProfile> = None;
            if let Some(st) = app_for_save.try_state::<AppState>() {
                st.capture.stop_replay_buffer();
                let (b, hw) = st.diagnostic_hud.finish_game_benchmark();
                session_bench = b;
                session_hw = hw;
                st.diagnostic_hud.set_game_state(false, None, &st.telemetry);
                st.dualsense.send(DualSenseCommand::SetGameLocked(false));
                st.dualsense.send(DualSenseCommand::SetInGameLowPower(false));
                st.dualsense.send(DualSenseCommand::SetGameTranslation {
                    mode: "none".to_string(),
                    rumble_passthrough: false,
                    game_title: String::new(),
                });
                st.telemetry.set_paused(false);
                st.network.set_paused(false);
                active_hw_profile = st
                    .hardware_history
                    .lock()
                    .ok()
                    .and_then(|h| h.current_profile.clone());

                // Restore Discord Menu Rich Presence + Auto-backup game saves to Save Vault if enabled!
                let (vault_cfg, prof_id, prof_name) = st
                    .settings
                    .lock()
                    .map(|s| {
                        (
                            s.save_vault.clone(),
                            save_vault::profile_folder_name(&s, &s.active_profile_id),
                            s.user_name.clone(),
                        )
                    })
                    .unwrap_or_default();
                let game_cnt = st.games.lock().map(|g| g.len()).unwrap_or(0);
                let rpc = Arc::clone(&st.discord_rpc);
                std::thread::spawn(move || {
                    rpc.set_menu_presence(game_cnt, &prof_name);
                });

                // ONLY touch/backup game saves if the user explicitly enabled Game Save Sync!
                if vault_cfg.game_save_sync_enabled {
                    let g_pool = game_for_exit.clone();
                    let base_pool = st.storage.base_dir.clone();
                    let pid_pool = prof_id.clone();
                    std::thread::spawn(move || {
                        let _ = save_vault::backup_game_to_profile_pool(
                            &base_pool,
                            &pid_pool,
                            &g_pool,
                        );
                    });

                    if vault_cfg.enabled && vault_cfg.auto_backup_on_game_exit {
                        let g_exit = game_for_exit.clone();
                        let vault_records_arc = Arc::clone(&st.vault_records);
                        let app_v = app_for_save.clone();
                        let base_v = st.storage.base_dir.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Ok(rec) = save_vault::backup_game_saves(
                                Some(&app_v),
                                &vault_cfg,
                                &g_exit,
                                &prof_id,
                            )
                            .await
                            {
                                if let Ok(mut lock) = vault_records_arc.lock() {
                                    lock.insert(0, rec.clone());
                                    lock.truncate(80);
                                    let _ = Storage::new(base_v).save_vault_records(&lock);
                                }
                                let _ = app_v.emit("vault-backup-completed", rec);
                            }
                        });
                    }
                }
            }
            let (resume_tx, tx_cfg) = settings_for_exit
                .lock()
                .map(|s| (s.performance.pause_torrents_in_game, s.transmission.clone()))
                .unwrap_or_default();
            if resume_tx {
                let tx_arc = Arc::clone(&tx_for_exit);
                tauri::async_runtime::spawn(async move {
                    tx_arc.resume_paused_for_game(&tx_cfg).await;
                });
            }

            if let Ok(mut list) = games_arc.lock() {
                if let Some(g) = list.iter_mut().find(|item| item.id == gid) {
                    g.playtime_minutes += elapsed_mins;
                    g.last_played = Some(Utc::now().to_rfc3339());
                    if let (Some(bench), Some(prof)) = (session_bench.as_ref(), active_hw_profile.as_ref()) {
                        logger::info(
                            "fps",
                            &format!(
                                "Recorded deep benchmark for '{}': Avg {:.1} FPS, 1% Low {:.1}, 0.1% Low {:.1}, Smooth {}%, API {:?}, Tech {:?} ({}s on {})",
                                g.title, bench.avg_fps, bench.low_1_fps, bench.low_01_fps, bench.smoothness_score, session_hw.graphics_api, session_hw.detected_tech, bench.sample_seconds, prof.gpu_name
                            ),
                        );
                        storage::merge_game_session_benchmark(g, prof, bench, &session_hw);
                    }
                }
                let games_total_mins: u64 = list.iter().map(|g| g.playtime_minutes).sum();
                let storage = Storage::new(base_dir.clone());
                let _ = storage.save_games(&list);
                let _ = app_for_save.emit("games-updated", list.clone());
                if let Some(st) = app_for_save.try_state::<AppState>() {
                    st.telemetry
                        .record_playtime_added(&base_dir, elapsed_mins, games_total_mins);
                }
            }
        }),
    );

    if launch_res.is_ok() {
        // Immediately stamp `last_played` on launch so the Top Ribbon & Quick Launch
        // automatically promote this game to slot #1 right away!
        if let Ok(mut list) = state.games.lock() {
            if let Some(g) = list.iter_mut().find(|item| item.id == game.id) {
                g.last_played = Some(Utc::now().to_rfc3339());
            }
            let _ = state.storage.save_games(&list);
            let _ = app.emit("games-updated", list.clone());
        }
    } else {
        system::set_process_low_priority(false);
        state.dualsense.send(DualSenseCommand::SetGameLocked(false));
        state.dualsense.send(DualSenseCommand::SetInGameLowPower(false));
        state.dualsense.send(DualSenseCommand::SetGameTranslation {
            mode: "none".to_string(),
            rumble_passthrough: false,
            game_title: String::new(),
        });
        state.telemetry.set_paused(false);
        state.network.set_paused(false);
        if let Some(win) = app.get_webview_window("main") {
            if win.is_fullscreen().unwrap_or(false) {
                launcher::set_primestation_topmost(&app, true, false);
            }
        }
    }

    launch_res
}

#[tauri::command]
async fn cancel_game_launch_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    stop_running_game_inner(&app, &state)
}

#[tauri::command]
fn stop_running_game_cmd(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    stop_running_game_inner(&app, &state)
}

pub(crate) fn stop_running_game_inner(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let running_gid = state.launcher.get_running().map(|r| r.game_id);
    let (session_bench, session_hw) = state.diagnostic_hud.finish_game_benchmark();
    let res = launcher::stop_running_game(app, &state.launcher);
    system::set_process_low_priority(false);
    state.diagnostic_hud.set_game_state(false, None, &state.telemetry);
    if let (Some(gid), Some(bench)) = (running_gid, session_bench) {
        let prof_opt = state
            .hardware_history
            .lock()
            .ok()
            .and_then(|h| h.current_profile.clone());
        if let Some(prof) = prof_opt {
            if let Ok(mut list) = state.games.lock() {
                if let Some(g) = list.iter_mut().find(|item| item.id == gid) {
                    storage::merge_game_session_benchmark(g, &prof, &bench, &session_hw);
                }
                let _ = state.storage.save_games(&list);
                let _ = app.emit("games-updated", list.clone());
            }
        }
    }
    state.dualsense.send(DualSenseCommand::SetGameLocked(false));
    state.dualsense.send(DualSenseCommand::SetInGameLowPower(false));
    state.dualsense.send(DualSenseCommand::SetGameTranslation {
        mode: "none".to_string(),
        rumble_passthrough: false,
        game_title: String::new(),
    });
    state.apple_tv_stream.stop();
    state.live_stream.stop_stream();
    state.telemetry.set_paused(false);
    state.network.set_paused(false);
    let (resume_tx, tx_cfg) = state
        .settings
        .lock()
        .map(|s| (s.performance.pause_torrents_in_game, s.transmission.clone()))
        .unwrap_or_default();
    if resume_tx {
        let tx_arc = Arc::clone(&state.transmission);
        tauri::async_runtime::spawn(async move {
            tx_arc.resume_paused_for_game(&tx_cfg).await;
        });
    }
    res
}

#[tauri::command]
fn set_in_game_overlay_active(app: AppHandle, state: State<AppState>, active: bool) {
    let game_running = state.launcher.get_running().is_some();
    if !game_running {
        state.launcher.set_overlay_active(false);
        state.diagnostic_hud.set_ui_overlay_active(false);
        system::set_process_low_priority(false);
        state.dualsense.send(DualSenseCommand::SetGameLocked(false));
        state.dualsense.send(DualSenseCommand::SetInGameLowPower(false));
        state.telemetry.set_paused(false);
        state.network.set_paused(false);
        if !active {
            hide_and_park_cursor_with_settle(&app);
        }
        return;
    }
    state.launcher.set_overlay_active(active);
    state.diagnostic_hud.set_ui_overlay_active(active);
    let perf = state
        .settings
        .lock()
        .map(|s| s.performance.clone())
        .unwrap_or_default();
    if active {
        // User opened the in-game Overlay or explicitly returned to PrimeStation UI:
        // drop the game's Always-on-Top first, then lift PrimeStation cleanly ON TOP of the game!
        system::set_process_low_priority(false);
        state.dualsense.send(DualSenseCommand::SetGameLocked(false));
        state.dualsense.send(DualSenseCommand::SetInGameLowPower(false));
        state.telemetry.set_paused(false);
        state.network.set_paused(false);
        launcher::bring_primestation_over_game_overlay(&app, &state.launcher);
        hide_and_park_cursor_if_controller_mode(&app);
    } else {
        // User returned to the game: clear snapshot, drop PrimeStation behind the game (NEVER minimized!),
        // re-force the game Always-on-Top, hide & corner-park Windows cursor, lock input & engage zero-resource mode!
        let _ = app.emit("in-game-overlay-backdrop", Option::<String>::None);
        launcher::focus_running_game_window(&app, &state.launcher);
        hide_and_park_cursor_with_settle(&app);
        state.dualsense.send(DualSenseCommand::SetGameLocked(true));
        if perf.game_mode_enabled {
            if perf.lower_process_priority_in_game {
                system::set_process_low_priority(true);
            }
            if perf.reduce_controller_polling_in_game {
                state.dualsense.send(DualSenseCommand::SetInGameLowPower(true));
            }
            if perf.suspend_dashboard_in_game {
                state.telemetry.set_paused(true);
                state.network.set_paused(true);
            }
        }
    }
}

#[tauri::command]
fn respond_game_error_dialog_cmd(
    app: AppHandle,
    state: State<AppState>,
    hwnd: usize,
    ctrl_id: i32,
    keep_modal: Option<bool>,
) {
    launcher::respond_to_game_error_dialog(
        &app,
        &state.launcher,
        hwnd,
        ctrl_id,
        keep_modal.unwrap_or(false),
    );
}

#[tauri::command]
async fn execute_game_repair_cmd(
    kind: String,
    payload: Option<String>,
    target_path: Option<String>,
) -> Result<models::GameRepairResult, String> {
    repair::execute_repair_action(&kind, payload.as_deref(), target_path.as_deref()).await
}

#[tauri::command]
fn get_running_game(state: State<AppState>) -> Option<RunningGameInfo> {
    state.launcher.get_running()
}

// =========================================================================
// DUALSENSE & DUALSHOCK 4 COMMANDS
// =========================================================================
#[tauri::command]
fn get_controller_status(state: State<AppState>) -> ControllerStatus {
    state.dualsense.get_status()
}

#[tauri::command]
fn set_dualsense_lightbar(state: State<AppState>, hex_color: String) {
    let settings_mode = state
        .settings
        .lock()
        .map(|s| {
            (
                s.dualsense.lightbar_mode.clone(),
                s.dualsense.lightbar_color.clone(),
            )
        })
        .unwrap_or_else(|_| ("game_sync".into(), "#0070d1".into()));

    let target_hex = match settings_mode.0.as_str() {
        "off" => "#000000".to_string(),
        "ps5_blue" => "#0070d1".to_string(),
        "custom" => settings_mode.1,
        _ => hex_color,
    };
    let (r, g, b) = parse_hex_rgb(&target_hex);
    state.dualsense.send(DualSenseCommand::SetLightbar(r, g, b));
}

#[tauri::command]
fn trigger_dualsense_haptic(state: State<AppState>, left: u8, right: u8, duration_ms: u64) {
    let enabled = state
        .settings
        .lock()
        .map(|s| s.dualsense.haptics_enabled)
        .unwrap_or(true);
    if enabled {
        state.dualsense.send(DualSenseCommand::TriggerHaptic {
            left,
            right,
            duration_ms,
        });
    }
}

// =========================================================================
// BUILT-IN PRIMETORRENT ENGINE COMMANDS
// =========================================================================
#[tauri::command]
async fn transmission_get_state(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<TransmissionState, String> {
    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();

    // Auto-importing completed torrent downloads is intentionally disabled:
    // games typically arrive as ISOs to be mounted, installed, and added manually with custom title.
    let (tx_state, _completed_dirs) = state.transmission.fetch_state(&app, &tx_settings).await;
    Ok(tx_state)
}

#[tauri::command]
async fn transmission_start_daemon(state: State<'_, AppState>) -> Result<bool, String> {
    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();
    state.transmission.ensure_builtin_session(&tx_settings).await?;
    Ok(true)
}

#[tauri::command]
async fn transmission_apply_settings(state: State<'_, AppState>) -> Result<(), String> {
    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();
    state.transmission.reconfigure_session(&tx_settings).await
}

#[tauri::command]
fn transmission_move_queue(
    state: State<AppState>,
    hash: String,
    direction: String,
) -> Result<(), String> {
    state.transmission.move_queue_order(&hash, &direction)
}

#[tauri::command]
async fn mount_iso_cmd(state: State<'_, AppState>, iso_path: String) -> Result<IsoMountInfo, String> {
    // STRICT 100% COMPLETION GUARD: Never mount a partial/incomplete ISO still downloading in PrimeTorrent!
    if let Some((torrent_name, pct)) = state.transmission.find_incomplete_torrent_for_iso(&iso_path)
    {
        return Err(format!(
            "ISO cannot be mounted yet: '{}' is only {:.1}% downloaded. Wait until it reaches 100%.",
            torrent_name, pct
        ));
    }

    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();

    // 1. FIRST release ALL of PrimeStation's own librqbit file handles on the .iso!
    // (Prevents HRESULT 0x80070020 ERROR_SHARING_VIOLATION when seeding an ISO we want to mount!)
    state.transmission.suspend_for_iso(&tx_settings).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;

    let iso_owned = iso_path.clone();
    let mount_res = tauri::async_runtime::spawn_blocking(move || iso::mount_and_inspect_iso(&iso_owned))
        .await
        .map_err(|e| e.to_string())?;

    if mount_res.is_err() {
        // Restore PrimeTorrent automatically if mount still failed
        state.transmission.resume_after_iso(&tx_settings).await;
    }

    mount_res
}

#[tauri::command]
async fn unmount_iso_cmd(state: State<'_, AppState>, iso_path: String) -> Result<(), String> {
    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();

    let res = tauri::async_runtime::spawn_blocking(move || iso::unmount_iso(&iso_path))
        .await
        .map_err(|e| e.to_string())?;

    // Seamlessly resume PrimeTorrent seeding once the ISO is dismounted!
    state.transmission.resume_after_iso(&tx_settings).await;
    res
}

#[tauri::command]
fn launch_iso_installer_cmd(
    app: AppHandle,
    installer_path: String,
    iso_path: String,
) -> Result<(), String> {
    iso::launch_iso_installer(&app, &installer_path, &iso_path)
}

#[tauri::command]
fn stop_running_installer_cmd(app: AppHandle) -> Result<(), String> {
    iso::stop_running_installer(&app)
}

#[tauri::command]
async fn transmission_add_magnet(
    state: State<'_, AppState>,
    magnet: String,
    download_dir: Option<String>,
) -> Result<(), String> {
    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();
    state
        .transmission
        .add_magnet(&tx_settings, &magnet, download_dir)
        .await
}

#[tauri::command]
fn transmission_inspect_torrent_file(file_path: String) -> Result<crate::models::TorrentInspectInfo, String> {
    transmission::inspect_torrent_file(&PathBuf::from(file_path))
}

#[tauri::command]
async fn transmission_add_file(
    state: State<'_, AppState>,
    file_path: String,
    download_dir: Option<String>,
    only_files: Option<Vec<usize>>,
) -> Result<(), String> {
    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();
    state
        .transmission
        .add_torrent_file(&tx_settings, &PathBuf::from(file_path), download_dir, only_files)
        .await
}

#[tauri::command]
async fn transmission_control(
    state: State<'_, AppState>,
    id: i64,
    action: String,
    delete_local_data: bool,
) -> Result<(), String> {
    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();
    state
        .transmission
        .control_torrent(&tx_settings, id, &action, delete_local_data)
        .await
}

#[tauri::command]
async fn transmission_set_options(
    state: State<'_, AppState>,
    alt_speed_enabled: Option<bool>,
    download_dir: Option<String>,
) -> Result<(), String> {
    let tx_settings = state
        .settings
        .lock()
        .map(|s| s.transmission.clone())
        .unwrap_or_default();
    state
        .transmission
        .set_session_options(&tx_settings, alt_speed_enabled, download_dir)
        .await
}

// =========================================================================
// EMBEDDED NATIVE BROWSER & BOOKMARK COMMANDS
// CRITICAL: All browser commands are `async fn` so WebView2 child creation
// (`window.add_child`) NEVER runs synchronously on the Win32 UI thread (which deadlocks on Windows!).
// =========================================================================
#[tauri::command]
async fn browser_open(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<String, String> {
    let base_dir = state.storage.base_dir.clone();
    browser::open_or_navigate(&app, &base_dir, &url, x, y, width, height)
}

#[tauri::command]
fn get_saved_browser_logins_cmd(state: State<AppState>) -> Vec<crate::models::SavedBrowserLoginInfo> {
    browser::list_saved_logins(&state.storage.base_dir)
}

#[tauri::command]
fn save_browser_credential_cmd(
    state: State<AppState>,
    host: String,
    username: String,
    password: String,
) {
    browser::save_credential(&state.storage.base_dir, &host, &username, &password);
}

#[tauri::command]
fn delete_saved_browser_login_cmd(state: State<AppState>, host: String) -> Result<(), String> {
    browser::delete_saved_login(&state.storage.base_dir, &host)
}

#[tauri::command]
async fn browser_set_bounds(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    browser::set_bounds(&app, x, y, width, height)
}

#[tauri::command]
async fn browser_set_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    browser::set_visible(&app, visible)
}

#[tauri::command]
async fn browser_set_zoom(app: AppHandle, factor: f64) -> Result<(), String> {
    browser::set_zoom(&app, factor)
}

#[tauri::command]
async fn browser_go_back(app: AppHandle) -> Result<(), String> {
    browser::go_back(&app)
}

#[tauri::command]
async fn browser_go_forward(app: AppHandle) -> Result<(), String> {
    browser::go_forward(&app)
}

#[tauri::command]
async fn browser_reload(app: AppHandle) -> Result<(), String> {
    browser::reload(&app)
}

#[tauri::command]
async fn browser_close(app: AppHandle) -> Result<(), String> {
    browser::close(&app)
}

#[tauri::command]
async fn browser_controller_action(
    app: AppHandle,
    action: String,
    dx: f64,
    dy: f64,
    text: Option<String>,
) -> Result<(), String> {
    browser::controller_action(&app, &action, dx, dy, text)
}

#[tauri::command]
fn get_bookmarks(state: State<AppState>) -> Vec<BrowserBookmark> {
    state.bookmarks.lock().map(|b| b.clone()).unwrap_or_default()
}

#[tauri::command]
fn save_bookmarks(
    state: State<AppState>,
    bookmarks: Vec<BrowserBookmark>,
) -> Result<Vec<BrowserBookmark>, String> {
    state.storage.save_bookmarks(&bookmarks)?;
    if let Ok(mut lock) = state.bookmarks.lock() {
        *lock = bookmarks.clone();
    }
    Ok(bookmarks)
}

// =========================================================================
// GAMING NEWS, SYSTEM TELEMETRY, FILESYSTEM & UPDATER COMMANDS
// =========================================================================
#[tauri::command]
async fn fetch_dynamic_wallpapers_cmd(
    state: State<'_, AppState>,
    category: String,
    page: u32,
    force: Option<bool>,
    min_width: Option<u32>,
    min_height: Option<u32>,
    match_resolution: Option<bool>,
) -> Result<Vec<OnlineWallpaper>, String> {
    let (allow_nsfw, api_key, default_match_res) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.appearance.allow_nsfw_wallpapers,
                s.appearance.wallhaven_api_key.clone(),
                s.appearance.match_monitor_resolution,
            )
        })
        .unwrap_or((false, String::new(), true));
    let (native_w, native_h) = system::detect_primary_display_resolution();
    let req_w = min_width.filter(|&w| w >= 1280).unwrap_or(native_w);
    let req_h = min_height.filter(|&h| h >= 720).unwrap_or(native_h);
    let use_match = match_resolution.unwrap_or(default_match_res);
    let artwork_dir = state.storage.artwork_dir.clone();
    wallpapers::fetch_dynamic_wallpapers(
        &artwork_dir,
        &category,
        page,
        allow_nsfw,
        &api_key,
        force.unwrap_or(false),
        req_w,
        req_h,
        use_match,
    )
    .await
}

#[tauri::command]
async fn get_cached_favicon_cmd(
    state: State<'_, AppState>,
    url: String,
) -> Result<Option<String>, String> {
    let cache_root = state.storage.base_dir.join("cache");
    Ok(cache::get_or_cache_favicon(&cache_root, &url).await)
}

#[tauri::command]
async fn apply_dynamic_wallpaper_cmd(
    state: State<'_, AppState>,
    wallpaper_id: String,
    full_url: String,
) -> Result<String, String> {
    let artwork_dir = state.storage.artwork_dir.clone();
    wallpapers::download_and_cache_wallpaper(&artwork_dir, &wallpaper_id, &full_url).await
}

#[tauri::command]
fn get_news_portals_cmd() -> Vec<NewsPortalInfo> {
    news::builtin_news_portals()
}

#[tauri::command]
async fn get_gaming_news_cmd(
    state: State<'_, AppState>,
    language: String,
) -> Result<Vec<NewsArticle>, String> {
    let (selected, custom) = state
        .settings
        .lock()
        .map(|s| (s.news_portals.clone(), s.custom_news_feeds.clone()))
        .unwrap_or_default();
    let cache_dir = state.storage.base_dir.join("cache");
    Ok(news::fetch_gaming_news(&cache_dir, &language, &selected, &custom).await)
}

#[tauri::command]
async fn get_game_trailers_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<models::GameTrailerItem>, String> {
    let games = state
        .games
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let allow_nsfw = state
        .settings
        .lock()
        .map(|s| s.appearance.allow_nsfw_wallpapers)
        .unwrap_or(false);
    let cache_dir = state.storage.base_dir.join("cache");
    Ok(news::fetch_game_trailers(&cache_dir, &games, allow_nsfw).await)
}

#[tauri::command]
async fn ensure_game_videos_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> Result<Vec<models::GameVideo>, String> {
    let target = state
        .games
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|g| g.id == game_id).cloned())
        .ok_or_else(|| "Game not found".to_string())?;
    if !target.videos.is_empty() {
        return Ok(target.videos);
    }
    let vids = metadata::fetch_videos_for_game(&target).await;
    if !vids.is_empty() {
        if let Ok(mut list) = state.games.lock() {
            if let Some(slot) = list.iter_mut().find(|g| g.id == game_id) {
                slot.videos = vids.clone();
            }
            let _ = state.storage.save_games(&list);
            let _ = app.emit("games-updated", list.clone());
        }
    }
    Ok(vids)
}

#[tauri::command]
async fn get_hardware_history_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<HardwareProfileHistory, String> {
    let tel = state.telemetry.snapshot();
    let sys_info = tauri::async_runtime::spawn_blocking(system::get_system_info)
        .await
        .map_err(|e| e.to_string())?;
    let gpu_name = tel.gpu_name.clone().unwrap_or_default();
    let gpu_vendor = tel.gpu_vendor.clone().unwrap_or_else(|| "unknown".into());
    let gpu_vram_gb = tel.gpu_vram_total_mb.unwrap_or(0) as f32 / 1024.0;
    let ram_gb = sys_info.total_memory_gb as f32;

    let (snapshot, changed_ev) = {
        let mut hist = state.hardware_history.lock().map_err(|e| e.to_string())?;
        let ev = storage::reconcile_hardware_profile(
            &mut hist,
            &sys_info.cpu_brand,
            &gpu_name,
            &gpu_vendor,
            gpu_vram_gb,
            ram_gb,
        );
        let _ = state.storage.save_hardware_history(&hist);
        (hist.clone(), ev)
    };

    if let Some(ev) = changed_ev {
        let _ = app.emit("hardware-changed", ev);
    }
    Ok(snapshot)
}

#[tauri::command]
fn dismiss_hardware_change_cmd(state: State<AppState>) -> Result<HardwareProfileHistory, String> {
    let mut hist = state.hardware_history.lock().map_err(|e| e.to_string())?;
    if let Some(ref mut ch) = hist.latest_change {
        ch.dismissed = true;
    }
    let _ = state.storage.save_hardware_history(&hist);
    Ok(hist.clone())
}

#[tauri::command]
async fn get_system_info_cmd() -> Result<SystemInfo, String> {
    tauri::async_runtime::spawn_blocking(system::get_system_info)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_telemetry_cmd(state: State<'_, AppState>) -> Result<HardwareTelemetry, String> {
    Ok(state.telemetry.snapshot())
}

#[tauri::command]
async fn get_telemetry_history_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<TelemetryHistoryPoint>, String> {
    Ok(state.telemetry.history_snapshot())
}

#[tauri::command]
async fn get_running_processes_cmd(
    sort_by: Option<String>,
) -> Result<Vec<ProcessUsageItem>, String> {
    tauri::async_runtime::spawn_blocking(move || system::get_running_processes(sort_by.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn kill_process_cmd(pid: u32) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || system::kill_process_by_pid(pid))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_network_status_cmd(state: State<'_, AppState>) -> Result<NetworkStatus, String> {
    Ok(state.network.snapshot())
}

#[tauri::command]
async fn scan_wifi_cmd() -> Result<Vec<WifiNetwork>, String> {
    tauri::async_runtime::spawn_blocking(connectivity::scan_wifi_networks)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn connect_wifi_cmd(
    state: State<'_, AppState>,
    ssid: String,
    password: String,
) -> Result<(), String> {
    let res = tauri::async_runtime::spawn_blocking(move || connectivity::connect_wifi(&ssid, &password))
        .await
        .map_err(|e| e.to_string())?;
    state.network.trigger_refresh();
    res
}

#[tauri::command]
async fn disconnect_wifi_cmd(state: State<'_, AppState>) -> Result<(), String> {
    let res = tauri::async_runtime::spawn_blocking(connectivity::disconnect_wifi)
        .await
        .map_err(|e| e.to_string())?;
    state.network.trigger_refresh();
    res
}

#[tauri::command]
async fn get_bluetooth_state_cmd() -> Result<BluetoothState, String> {
    tauri::async_runtime::spawn_blocking(connectivity::get_bluetooth_state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn bluetooth_discover_cmd() -> Result<Vec<crate::models::BluetoothDevice>, String> {
    tauri::async_runtime::spawn_blocking(connectivity::discover_bluetooth_devices)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn bluetooth_pair_cmd(
    app: AppHandle,
    device_id: String,
    mac_address: Option<String>,
    pin: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        connectivity::pair_bluetooth_device(&app, &device_id, mac_address.as_deref(), pin.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn bluetooth_disconnect_cmd(
    app: AppHandle,
    device_id: String,
    mac_address: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        connectivity::disconnect_bluetooth_device(&app, &device_id, mac_address.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn bluetooth_remove_cmd(
    app: AppHandle,
    device_id: String,
    mac_address: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        connectivity::remove_bluetooth_device(&app, &device_id, mac_address.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_system_audio_cmd() -> Result<SystemAudioState, String> {
    tauri::async_runtime::spawn_blocking(connectivity::get_system_audio_state)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_system_volume_cmd(percent: u8) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || connectivity::set_system_volume(percent))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_system_muted_cmd(muted: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || connectivity::set_system_muted(muted))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_default_audio_output_cmd(device_id: String) -> Result<SystemAudioState, String> {
    tauri::async_runtime::spawn_blocking(move || connectivity::set_default_audio_output(&device_id))
        .await
        .map_err(|e| e.to_string())?
}

/// Shared handler called BOTH by the physical DualSense Mute button (in-game & in-menu) AND by
/// the Overlay Mic Mute button: toggles Windows/Discord microphone mute, syncs the DualSense
/// orange Mute LED, emits `"mic-mute-changed"`, and shows a crisp console toast!
pub fn toggle_system_mic_from_controller(app: &AppHandle) {
    let Ok(muted) = connectivity::toggle_system_mic_mute() else {
        return;
    };
    if let Some(st) = app.try_state::<AppState>() {
        st.dualsense.send(DualSenseCommand::SetMicMutedLed(muted));
        let (is_hu, glyph_family) = current_osd_context(app);
        let in_game =
            st.launcher.get_running().is_some() || !launcher::is_primestation_foreground();
        let _ = app.emit("mic-mute-changed", muted);
        if in_game {
            toast_osd::show_toast(
                app,
                toast_osd::OsdToastPayload {
                    id: 0,
                    title: if muted {
                        if is_hu { "Mikrofon némítva".into() } else { "Microphone Muted".into() }
                    } else if is_hu {
                        "Mikrofon aktív".into()
                    } else {
                        "Microphone Active".into()
                    },
                    subtitle: if is_hu {
                        "Windows / Discord mikrofon szinkronizálva".into()
                    } else {
                        "Windows / Discord microphone synced".into()
                    },
                    tag: if is_hu { "MIKROFON".into() } else { "MICROPHONE".into() },
                    kind: if muted { "warning".into() } else { "success".into() },
                    tier: None,
                    show_guide_hint: false,
                    glyph_family,
                    language: if is_hu { "hu".into() } else { "en".into() },
                    duration_ms: 2600,
                    res_base_px: 0.0,
                    ui_scale: String::new(),
                },
            );
        }
    }
}

#[tauri::command]
async fn toggle_system_mic_mute_cmd(app: AppHandle) -> Result<bool, String> {
    let muted = tauri::async_runtime::spawn_blocking(connectivity::toggle_system_mic_mute)
        .await
        .map_err(|e| e.to_string())??;
    if let Some(st) = app.try_state::<AppState>() {
        st.dualsense.send(DualSenseCommand::SetMicMutedLed(muted));
    }
    let _ = app.emit("mic-mute-changed", muted);
    Ok(muted)
}

#[tauri::command]
fn get_web_portal_status_cmd(state: State<AppState>) -> web_portal::WebPortalStatus {
    let cfg = state
        .settings
        .lock()
        .map(|s| s.web_portal.clone())
        .unwrap_or_default();
    state.web_portal.status(&cfg)
}

#[tauri::command]
async fn get_appletv_stream_status_cmd(
    state: State<'_, AppState>,
) -> Result<AppleTvStreamStatus, String> {
    let cfg = state
        .settings
        .lock()
        .map(|s| s.apple_tv_stream.clone())
        .unwrap_or_default();
    Ok(state.apple_tv_stream.get_status(&cfg).await)
}

#[tauri::command]
async fn install_appletv_stream_engine_cmd(
    state: State<'_, AppState>,
) -> Result<String, String> {
    state.apple_tv_stream.install_engine().await
}

#[tauri::command]
async fn start_appletv_stream_cmd(
    state: State<'_, AppState>,
) -> Result<AppleTvStreamStatus, String> {
    let (cfg, games) = {
        let mut s = state.settings.lock().map_err(|e| e.to_string())?;
        s.apple_tv_stream.enabled = true;
        let _ = state.storage.save_settings(&s);
        let gs = state.games.lock().map(|g| g.clone()).unwrap_or_default();
        (s.apple_tv_stream.clone(), gs)
    };
    if appletv_stream::AppleTvStreamManager::find_sunshine_binary().is_none() {
        state.apple_tv_stream.install_engine().await?;
    }
    let atv = Arc::clone(&state.apple_tv_stream);
    let cfg_c = cfg.clone();
    tokio::task::spawn_blocking(move || atv.start(&cfg_c, &games))
        .await
        .map_err(|e| e.to_string())??;
    Ok(state.apple_tv_stream.get_status(&cfg).await)
}

#[tauri::command]
async fn stop_appletv_stream_cmd(
    state: State<'_, AppState>,
) -> Result<AppleTvStreamStatus, String> {
    let cfg = {
        let mut s = state.settings.lock().map_err(|e| e.to_string())?;
        s.apple_tv_stream.enabled = false;
        let _ = state.storage.save_settings(&s);
        s.apple_tv_stream.clone()
    };
    state.apple_tv_stream.stop();
    Ok(state.apple_tv_stream.get_status(&cfg).await)
}

#[tauri::command]
async fn pair_appletv_pin_cmd(
    state: State<'_, AppState>,
    pin: String,
    device_name: Option<String>,
) -> Result<AppleTvStreamStatus, String> {
    let name = device_name.unwrap_or_else(|| "Apple TV".to_string());
    state.apple_tv_stream.pair_pin(&pin, &name).await?;
    let cfg = state
        .settings
        .lock()
        .map(|s| s.apple_tv_stream.clone())
        .unwrap_or_default();
    Ok(state.apple_tv_stream.get_status(&cfg).await)
}

#[tauri::command]
async fn unpair_appletv_client_cmd(
    state: State<'_, AppState>,
    uuid: String,
) -> Result<AppleTvStreamStatus, String> {
    state.apple_tv_stream.unpair_client(&uuid).await?;
    let cfg = state
        .settings
        .lock()
        .map(|s| s.apple_tv_stream.clone())
        .unwrap_or_default();
    Ok(state.apple_tv_stream.get_status(&cfg).await)
}

#[tauri::command]
fn open_os_settings_cmd(app: AppHandle, state: State<AppState>, pane: String) -> Result<(), String> {
    state.launcher.set_external_handoff(true);
    connectivity::open_os_settings(&app, &pane)
}

#[tauri::command]
fn system_power_cmd(app: AppHandle, state: State<AppState>, action: String) -> Result<(), String> {
    logger::info("power", &format!("system_power_cmd action={} — flushing saves & state first", action));
    // ALWAYS back up active profile saves & critical JSON files before shutdown/restart/sleep/hibernate!
    persist_critical_state_and_saves_sync(&state);
    state.capture.stop_replay_buffer();
    let _ = browser::close(&app);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_cursor_visible(true);
        let _ = win.set_always_on_top(false);
    }
    let res = system::system_power_action(&action);
    if let Err(ref e) = res {
        logger::error("power", &format!("system_power_action({}) failed: {}", action, e));
    }
    if res.is_ok() && (action == "shutdown" || action == "restart") {
        state.web_portal.stop();
        state.transmission.shutdown_daemon();
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            std::process::exit(0);
        });
        app.exit(0);
    }
    res
}

#[tauri::command]
fn set_controller_speaker_volume_cmd(
    state: State<AppState>,
    volume: u8,
    play_test: Option<bool>,
) -> Result<(), String> {
    let clamped = volume.min(100);
    if let Ok(mut s) = state.settings.lock() {
        s.dualsense.speaker_volume = clamped;
    }
    state
        .dualsense
        .send(DualSenseCommand::SetSpeakerVolume(clamped));
    if play_test.unwrap_or(false) {
        // Tactile micro-blip + 48kHz Stereo DualSense/DualShock speaker test chime!
        state.dualsense.send(DualSenseCommand::TriggerHaptic {
            left: 38,
            right: 45,
            duration_ms: 40,
        });
        std::thread::spawn(move || {
            // Brief 30ms settle so DualSense HID audio routing register (0x20) applies before PCM plays
            std::thread::sleep(std::time::Duration::from_millis(30));
            let _ = connectivity::play_controller_speaker_test_chime(clamped);
        });
    }
    Ok(())
}

#[tauri::command]
async fn get_display_modes_cmd() -> Result<DisplaySettingsInfo, String> {
    tauri::async_runtime::spawn_blocking(display::get_display_modes)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_display_mode_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    width: u32,
    height: u32,
    refresh_hz: u32,
) -> Result<DisplayModeSnapshot, String> {
    let snap = tauri::async_runtime::spawn_blocking(move || {
        display::apply_display_mode(width, height, refresh_hz)
    })
    .await
    .map_err(|e| e.to_string())??;

    // Re-fit fullscreen window to new monitor dimensions cleanly
    if let Some(win) = app.get_webview_window("main") {
        if win.is_fullscreen().unwrap_or(false) {
            launcher::enforce_console_fullscreen_foreground(&app);
        }
    }

    // Automatically re-convert all game tiles to razor-sharp HiDPI Lanczos3 PNGs matched to new resolution!
    let games_arc = Arc::clone(&state.games);
    let art_dir = state.storage.artwork_dir.clone();
    let base_dir = state.storage.base_dir.clone();
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut snapshot = games_arc.lock().map(|g| g.clone()).unwrap_or_default();
        let rebuilt = artwork::rebuild_all_game_tiles(&mut snapshot, &art_dir, width, height, true);
        if rebuilt > 0 {
            if let Ok(mut lock) = games_arc.lock() {
                for up in &snapshot {
                    if let Some(slot) = lock.iter_mut().find(|g| g.id == up.id) {
                        slot.tile_path = up.tile_path.clone();
                    }
                }
                let st = Storage::new(base_dir);
                let _ = st.save_games(&lock);
                let _ = app_bg.emit("games-updated", lock.clone());
            }
            logger::info(
                "artwork",
                &format!(
                    "Rebuilt {} HiDPI Lanczos3 game tiles for new display resolution {}x{}",
                    rebuilt, width, height
                ),
            );
        }
    });

    Ok(snap)
}

#[tauri::command]
async fn revert_display_mode_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    width: u32,
    height: u32,
    refresh_hz: u32,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        display::revert_display_mode(width, height, refresh_hz)
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Some(win) = app.get_webview_window("main") {
        if win.is_fullscreen().unwrap_or(false) {
            launcher::enforce_console_fullscreen_foreground(&app);
        }
    }

    let games_arc = Arc::clone(&state.games);
    let art_dir = state.storage.artwork_dir.clone();
    let base_dir = state.storage.base_dir.clone();
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut snapshot = games_arc.lock().map(|g| g.clone()).unwrap_or_default();
        let rebuilt = artwork::rebuild_all_game_tiles(&mut snapshot, &art_dir, width, height, false);
        if rebuilt > 0 {
            if let Ok(mut lock) = games_arc.lock() {
                for up in &snapshot {
                    if let Some(slot) = lock.iter_mut().find(|g| g.id == up.id) {
                        slot.tile_path = up.tile_path.clone();
                    }
                }
                let st = Storage::new(base_dir);
                let _ = st.save_games(&lock);
                let _ = app_bg.emit("games-updated", lock.clone());
            }
        }
    });
    Ok(())
}

#[tauri::command]
async fn save_game_tile_crop_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    crop: Option<models::TileCrop>,
    monitor_width: Option<u32>,
    monitor_height: Option<u32>,
) -> Result<Game, String> {
    let mw = monitor_width.unwrap_or(3840).max(1280);
    let mh = monitor_height.unwrap_or(2160).max(720);
    let games_arc = Arc::clone(&state.games);
    let art_dir = state.storage.artwork_dir.clone();
    let base_dir = state.storage.base_dir.clone();

    let updated_game = tauri::async_runtime::spawn_blocking(move || -> Result<Game, String> {
        let mut target = {
            let lock = games_arc.lock().map_err(|_| "lock poisoned".to_string())?;
            lock.iter()
                .find(|g| g.id == game_id)
                .cloned()
                .ok_or_else(|| "Game not found".to_string())?
        };
        target.tile_crop = crop;
        target.tile_path = artwork::generate_tile_for_game(&target, &art_dir, mw, mh, true);

        let snapshot = {
            let mut lock = games_arc.lock().map_err(|_| "lock poisoned".to_string())?;
            if let Some(slot) = lock.iter_mut().find(|g| g.id == target.id) {
                slot.tile_crop = target.tile_crop.clone();
                slot.tile_path = target.tile_path.clone();
            }
            lock.clone()
        };
        let st = Storage::new(base_dir);
        st.save_games(&snapshot)?;
        Ok(target)
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Ok(lock) = state.games.lock() {
        let _ = app.emit("games-updated", lock.clone());
    }
    Ok(updated_game)
}

#[tauri::command]
async fn rebuild_game_tiles_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    monitor_width: u32,
    monitor_height: u32,
    force: Option<bool>,
) -> Result<usize, String> {
    let games_arc = Arc::clone(&state.games);
    let art_dir = state.storage.artwork_dir.clone();
    let base_dir = state.storage.base_dir.clone();
    let do_force = force.unwrap_or(false);
    let rebuilt = tauri::async_runtime::spawn_blocking(move || {
        let mut snapshot = games_arc.lock().map(|g| g.clone()).unwrap_or_default();
        let count = artwork::rebuild_all_game_tiles(
            &mut snapshot,
            &art_dir,
            monitor_width,
            monitor_height,
            do_force,
        );
        if count > 0 {
            if let Ok(mut lock) = games_arc.lock() {
                for up in &snapshot {
                    if let Some(slot) = lock.iter_mut().find(|g| g.id == up.id) {
                        slot.tile_path = up.tile_path.clone();
                    }
                }
                let st = Storage::new(base_dir);
                let _ = st.save_games(&lock);
                let _ = app.emit("games-updated", lock.clone());
            }
        }
        count
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(rebuilt)
}

#[tauri::command]
async fn inspect_game_uninstall_cmd(
    state: State<'_, AppState>,
    game_id: String,
) -> Result<GameUninstallInfo, String> {
    let game = state
        .games
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|g| g.id == game_id).cloned())
        .ok_or_else(|| "Game not found".to_string())?;
    let games_arc = Arc::clone(&state.games);
    let base_dir = state.storage.base_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let info = uninstaller::inspect_game_uninstall(&game);
        if info.install_size_bytes > 0 {
            if let Ok(mut lock) = games_arc.lock() {
                if let Some(slot) = lock.iter_mut().find(|g| g.id == game.id) {
                    if slot.install_size_bytes != Some(info.install_size_bytes) {
                        slot.install_size_bytes = Some(info.install_size_bytes);
                        let st = Storage::new(base_dir);
                        let _ = st.save_games(&lock);
                    }
                }
            }
        }
        info
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn uninstall_game_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    mode: String,
) -> Result<GameUninstallResult, String> {
    // Stop the game cleanly first if it is currently running!
    if let Some(running) = state.launcher.get_running() {
        if running.game_id == game_id {
            let _ = launcher::stop_running_game(&app, &state.launcher);
        }
    }

    let game = state
        .games
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|g| g.id == game_id).cloned())
        .ok_or_else(|| "Game not found".to_string())?;

    let is_native_mode = mode != "delete_folder";
    if is_native_mode {
        // Yield Always-on-Top and enable Controller Mouse Mode while external uninstaller runs!
        state.launcher.set_external_handoff(true);
        launcher::set_primestation_topmost(&app, false, false);
        state
            .dualsense
            .send(DualSenseCommand::SetDesktopMouseMode(true));
        dualsense::unpark_desktop_cursor_if_parked();
        set_main_cursor_visible(&app, true);
    }

    let res = tauri::async_runtime::spawn_blocking(move || {
        let info = uninstaller::inspect_game_uninstall(&game);
        uninstaller::execute_game_uninstall(&game, &info, &mode)
    })
    .await
    .map_err(|e| e.to_string())??;

    if res.removed_from_library {
        if let Ok(mut lock) = state.games.lock() {
            lock.retain(|g| g.id != game_id);
            let _ = state.storage.save_games(&lock);
            let _ = app.emit("games-updated", lock.clone());
        }
    } else if res.launched_external {
        // Watch in background for the game's executable to disappear after the native uninstaller finishes,
        // then automatically prune it from PrimeStation's library!
        let games_arc = Arc::clone(&state.games);
        let base_dir = state.storage.base_dir.clone();
        let app_watch = app.clone();
        tauri::async_runtime::spawn(async move {
            for _ in 0..90 {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let mut changed = false;
                if let Ok(mut lock) = games_arc.lock() {
                    if scanner::prune_missing_games(&mut lock) > 0 {
                        let st = Storage::new(base_dir.clone());
                        let _ = st.save_games(&lock);
                        let _ = app_watch.emit("games-updated", lock.clone());
                        changed = true;
                    }
                }
                if changed {
                    break;
                }
            }
        });
    }

    Ok(res)
}

#[tauri::command]
fn get_diagnostic_logs_cmd(max_lines: Option<usize>) -> logger::DiagnosticLogsInfo {
    logger::read_recent_logs(max_lines.unwrap_or(120))
}

#[tauri::command]
fn clear_diagnostic_logs_cmd() -> Result<(), String> {
    logger::clear_logs()
}

#[tauri::command]
fn open_log_folder_cmd(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    if let Some(p) = logger::get_log_path() {
        state.launcher.set_external_handoff(true);
        launcher::set_primestation_topmost(&app, false, false);
        let dir = p.parent().unwrap_or(&p);
        return system::reveal_in_file_manager(&dir.to_string_lossy());
    }
    Err("Log folder not initialized".into())
}

#[tauri::command]
fn log_frontend_event_cmd(level: String, target: String, message: String) {
    logger::write_log(&level, &target, &message);
}

#[tauri::command]
async fn list_directory_cmd(
    path: Option<String>,
    extension_filter: Option<String>,
) -> Result<(String, Vec<FsEntry>), String> {
    tauri::async_runtime::spawn_blocking(move || system::list_directory(path, extension_filter))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn create_directory_cmd(
    parent_path: String,
    folder_name: String,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let parent = parent_path.trim();
        let name = folder_name.trim();
        if parent.is_empty() {
            return Err("Select a drive or parent folder first.".to_string());
        }
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || name.contains('\\')
            || name.chars().any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        {
            return Err("Invalid folder name — avoid / \\ : * ? \" < > |".to_string());
        }
        let target = std::path::PathBuf::from(parent).join(name);
        std::fs::create_dir_all(&target)
            .map_err(|e| format!("Failed to create folder '{}': {e}", target.display()))?;
        Ok(target.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn reveal_path_cmd(app: AppHandle, state: State<AppState>, path: String) -> Result<(), String> {
    state.launcher.set_external_handoff(true);
    launcher::set_primestation_topmost(&app, false, false);
    system::reveal_in_file_manager(&path)
}

#[tauri::command]
fn open_external_url_cmd(app: AppHandle, state: State<AppState>, url: String) -> Result<(), String> {
    state.launcher.set_external_handoff(true);
    launcher::set_primestation_topmost(&app, false, false);
    system::open_external_url(&url)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct CaptureStatusInfo {
    replay_running: bool,
    encoder: String,
    ffmpeg_available: bool,
}

#[tauri::command]
fn get_capture_status_cmd(state: State<AppState>) -> CaptureStatusInfo {
    CaptureStatusInfo {
        replay_running: state.capture.is_replay_running(),
        encoder: state.capture.active_encoder_name(),
        ffmpeg_available: capture::find_ffmpeg_binary().is_some(),
    }
}

#[tauri::command]
fn get_latest_osd_toast_cmd() -> Option<toast_osd::OsdToastPayload> {
    toast_osd::get_latest_toast()
}

/// Direct 0ms in-game screenshot trigger called straight from the Rust controller daemon
/// (bypasses background-throttled WebView2 IPC completely!).
pub fn trigger_in_game_screenshot(app: &AppHandle) {
    let app_h = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = perform_screenshot_capture(app_h, None, None).await;
    });
}

/// Direct 0ms in-game Instant Replay trigger called straight from the Rust controller daemon
/// (bypasses background-throttled WebView2 IPC completely!).
pub fn trigger_in_game_replay(app: &AppHandle) {
    let app_h = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = perform_instant_replay_save(app_h, None, None).await;
    });
}

pub(crate) async fn perform_screenshot_capture(
    app: AppHandle,
    game_id: Option<String>,
    game_title: Option<String>,
) -> Result<CapturedMediaItem, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "AppState unavailable".to_string())?;
    let (cap_cfg, vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.capture.clone(),
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();

    let (is_hu, glyph_family) = current_osd_context(&app);
    let running = state.launcher.get_running();
    let show_osd = running.is_some() || !launcher::is_primestation_foreground();

    if !cap_cfg.screenshot_enabled {
        let msg = localize_capture_error_text("SCREENSHOT_DISABLED", is_hu);
        if show_osd {
            toast_osd::show_toast(
                &app,
                toast_osd::OsdToastPayload {
                    id: 0,
                    title: if is_hu { "Screenshot letiltva".into() } else { "Screenshots Disabled".into() },
                    subtitle: msg,
                    tag: if is_hu { "FIGYELMEZTETÉS".into() } else { "ALERT".into() },
                    kind: "warning".into(),
                    tier: None,
                    show_guide_hint: false,
                    glyph_family,
                    language: if is_hu { "hu".into() } else { "en".into() },
                    duration_ms: 3600,
                    res_base_px: 0.0,
                    ui_scale: String::new(),
                },
            );
        }
        return Err("SCREENSHOT_DISABLED".into());
    }

    let gid = game_id
        .or_else(|| running.as_ref().map(|r| r.game_id.clone()))
        .unwrap_or_else(|| "system".to_string());
    let gtitle = game_title
        .or_else(|| running.as_ref().map(|r| r.title.clone()))
        .unwrap_or_else(|| "PrimeStation".to_string());

    // STAGE 1 (~12ms): Grab the live screen framebuffer FIRST so the toast NEVER shows up inside the image!
    let raw_frame = tauri::async_runtime::spawn_blocking(capture::grab_screen_frame)
        .await
        .map_err(|e| e.to_string())??;

    // INSTANT NOTIFICATION (~15ms after Share press!): Slide in the unified PrimeStation toast
    // IMMEDIATELY while fast-buffered PNG/JPG encoding finishes on a background thread!
    if show_osd {
        toast_osd::show_toast(
            &app,
            toast_osd::OsdToastPayload {
                id: 0,
                title: if is_hu {
                    "Screenshot mentve".into()
                } else {
                    "Screenshot Saved".into()
                },
                subtitle: gtitle.clone(),
                tag: if is_hu { "KÉSZ".into() } else { "SAVED".into() },
                kind: "screenshot".into(),
                tier: None,
                show_guide_hint: false,
                glyph_family,
                language: if is_hu { "hu".into() } else { "en".into() },
                duration_ms: 3400,
                res_base_px: 0.0,
                ui_scale: String::new(),
            },
        );
    }

    // STAGE 2 (~80ms): Fast buffered PNG/JPG encode + instant thumbnail + persist in profile Data Pool!
    let base_dir = state.storage.base_dir.clone();
    let default_media_dir = save_vault::profile_media_dir(&base_dir, &profile_id);
    let item = tauri::async_runtime::spawn_blocking(move || {
        capture::encode_and_save_screenshot(
            raw_frame,
            &cap_cfg,
            &default_media_dir,
            &gid,
            &gtitle,
            &profile_id,
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Ok(mut lock) = state.captured_media.lock() {
        lock.insert(0, item.clone());
        let _ = Storage::new(base_dir.clone()).save_captured_media(&lock);
    }
    let _ = app.emit("media-captured", item.clone());

    // Background Save Vault media offload (NEVER blocks the instant notification or return!)
    if vault_cfg.enabled && vault_cfg.upload_captured_media {
        if let Some(lp) = item.local_path.clone() {
            let app_u = app.clone();
            let media_arc = Arc::clone(&state.captured_media);
            let item_u = item.clone();
            tauri::async_runtime::spawn(async move {
                let p = PathBuf::from(&lp);
                if let Ok((remote_ref, backend)) =
                    save_vault::upload_media_file(Some(&app_u), &vault_cfg, &item_u, &p).await
                {
                    let mut updated_item = item_u.clone();
                    updated_item.remote_ref = Some(remote_ref);
                    updated_item.remote_backend = Some(backend);
                    if vault_cfg.delete_local_media_after_upload {
                        let _ = std::fs::remove_file(&p);
                        updated_item.local_path = None;
                    }
                    if let Ok(mut lock) = media_arc.lock() {
                        if let Some(slot) = lock.iter_mut().find(|m| m.id == updated_item.id) {
                            *slot = updated_item;
                        }
                        let _ = Storage::new(base_dir).save_captured_media(&lock);
                    }
                }
            });
        }
    }

    Ok(item)
}

#[tauri::command]
async fn capture_screenshot_cmd(
    app: AppHandle,
    _state: State<'_, AppState>,
    game_id: Option<String>,
    game_title: Option<String>,
) -> Result<CapturedMediaItem, String> {
    perform_screenshot_capture(app, game_id, game_title).await
}

pub(crate) async fn perform_instant_replay_save(
    app: AppHandle,
    game_id: Option<String>,
    game_title: Option<String>,
) -> Result<CapturedMediaItem, String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "AppState unavailable".to_string())?;
    let (cap_cfg, vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.capture.clone(),
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();

    let (is_hu, glyph_family) = current_osd_context(&app);
    let running = state.launcher.get_running();
    let show_osd = running.is_some() || !launcher::is_primestation_foreground();

    if !cap_cfg.instant_replay_enabled {
        let msg = localize_capture_error_text("REPLAY_DISABLED", is_hu);
        if show_osd {
            toast_osd::show_toast(
                &app,
                toast_osd::OsdToastPayload {
                    id: 0,
                    title: if is_hu { "Instant Replay letiltva".into() } else { "Instant Replay Disabled".into() },
                    subtitle: msg,
                    tag: if is_hu { "FIGYELMEZTETÉS".into() } else { "ALERT".into() },
                    kind: "warning".into(),
                    tier: None,
                    show_guide_hint: false,
                    glyph_family,
                    language: if is_hu { "hu".into() } else { "en".into() },
                    duration_ms: 3600,
                    res_base_px: 0.0,
                    ui_scale: String::new(),
                },
            );
        }
        return Err("REPLAY_DISABLED".into());
    }

    let gid = game_id
        .or_else(|| running.as_ref().map(|r| r.game_id.clone()))
        .unwrap_or_else(|| "system".to_string());
    let gtitle = game_title
        .or_else(|| running.as_ref().map(|r| r.title.clone()))
        .unwrap_or_else(|| "PrimeStation".to_string());

    // INSTANT 0ms CONSOLE NOTIFICATION right when Hold Share triggers!
    if show_osd {
        let dur_lbl = cap_cfg.replay_duration_secs.clamp(15, 120);
        toast_osd::show_toast(
            &app,
            toast_osd::OsdToastPayload {
                id: 0,
                title: if is_hu {
                    format!("Instant Replay mentve ({} mp)", dur_lbl)
                } else {
                    format!("Instant Replay Saved ({}s)", dur_lbl)
                },
                subtitle: gtitle.clone(),
                tag: "INSTANT REPLAY".into(),
                kind: "replay".into(),
                tier: None,
                show_guide_hint: false,
                glyph_family: glyph_family.clone(),
                language: if is_hu { "hu".into() } else { "en".into() },
                duration_ms: 3800,
                res_base_px: 0.0,
                ui_scale: String::new(),
            },
        );
    }

    let base_dir = state.storage.base_dir.clone();
    let default_media_dir = save_vault::profile_media_dir(&base_dir, &profile_id);
    let cap_arc = Arc::clone(&state.capture);
    let vendor_hint = state.telemetry.snapshot().gpu_vendor;
    let save_res = tauri::async_runtime::spawn_blocking(move || {
        cap_arc.save_instant_replay(
            &cap_cfg,
            &default_media_dir,
            &gid,
            &gtitle,
            &profile_id,
            vendor_hint.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?;

    let item = match save_res {
        Ok(it) => it,
        Err(code) => {
            if show_osd {
                toast_osd::show_toast(
                    &app,
                    toast_osd::OsdToastPayload {
                        id: 0,
                        title: "Instant Replay".into(),
                        subtitle: localize_capture_error_text(&code, is_hu),
                        tag: if is_hu { "FIGYELMEZTETÉS".into() } else { "ALERT".into() },
                        kind: "warning".into(),
                        tier: None,
                        show_guide_hint: false,
                        glyph_family,
                        language: if is_hu { "hu".into() } else { "en".into() },
                        duration_ms: 4000,
                        res_base_px: 0.0,
                        ui_scale: String::new(),
                    },
                );
            }
            return Err(code);
        }
    };

    if let Ok(mut lock) = state.captured_media.lock() {
        lock.insert(0, item.clone());
        let _ = Storage::new(base_dir.clone()).save_captured_media(&lock);
    }
    let _ = app.emit("media-captured", item.clone());

    // Background Save Vault video offload (with live TopBar bitrate telemetry, NEVER blocking toast!)
    if vault_cfg.enabled && vault_cfg.upload_captured_media {
        if let Some(lp) = item.local_path.clone() {
            let app_u = app.clone();
            let media_arc = Arc::clone(&state.captured_media);
            let item_u = item.clone();
            tauri::async_runtime::spawn(async move {
                let p = PathBuf::from(&lp);
                if let Ok((remote_ref, backend)) =
                    save_vault::upload_media_file(Some(&app_u), &vault_cfg, &item_u, &p).await
                {
                    let mut updated_item = item_u.clone();
                    updated_item.remote_ref = Some(remote_ref);
                    updated_item.remote_backend = Some(backend);
                    if vault_cfg.delete_local_media_after_upload {
                        let _ = std::fs::remove_file(&p);
                        updated_item.local_path = None;
                    }
                    if let Ok(mut lock) = media_arc.lock() {
                        if let Some(slot) = lock.iter_mut().find(|m| m.id == updated_item.id) {
                            *slot = updated_item;
                        }
                        let _ = Storage::new(base_dir).save_captured_media(&lock);
                    }
                }
            });
        }
    }

    Ok(item)
}

#[tauri::command]
async fn save_instant_replay_cmd(
    app: AppHandle,
    _state: State<'_, AppState>,
    game_id: Option<String>,
    game_title: Option<String>,
) -> Result<CapturedMediaItem, String> {
    perform_instant_replay_save(app, game_id, game_title).await
}

/// Unified console notification for ANY remote LAN Web Portal action (login, failed login,
/// logout, remote torrent queued/paused/removed, media deleted, remote game launch/stop,
/// audio/power control). Fires BOTH the 0ms Win32 OSD toast when a game is running or
/// PrimeStation is not foreground AND the sleek in-app toast inside the main window!
pub(crate) fn notify_web_portal_event(
    app: &AppHandle,
    title_hu: &str,
    title_en: &str,
    sub_hu: &str,
    sub_en: &str,
    kind: &str,
    tag: &str,
) {
    let (is_hu, glyph_family) = current_osd_context(app);
    let title = if is_hu { title_hu } else { title_en }.to_string();
    let subtitle = if is_hu { sub_hu } else { sub_en }.to_string();
    logger::info(
        "web_portal",
        &format!("Notify [{}]: {} — {}", kind, title, subtitle),
    );

    let running = app
        .try_state::<AppState>()
        .and_then(|s| s.launcher.get_running());
    let main_foreground = launcher::is_primestation_foreground();
    let show_osd = running.is_some() || !main_foreground;
    if show_osd {
        toast_osd::show_toast(
            app,
            toast_osd::OsdToastPayload {
                id: 0,
                title: title.clone(),
                subtitle: subtitle.clone(),
                tag: tag.to_string(),
                kind: kind.to_string(),
                tier: None,
                show_guide_hint: false,
                glyph_family,
                language: if is_hu { "hu".into() } else { "en".into() },
                duration_ms: 4500,
                res_base_px: 0.0,
                ui_scale: String::new(),
            },
        );
    }

    let payload = serde_json::json!({
        "title": title,
        "subtitle": subtitle,
        "kind": kind,
        "osdShown": show_osd,
    });
    let _ = app.emit_to("main", "web-portal-event", payload.clone());
    let _ = app.emit("web-portal-event", payload);
}

pub(crate) fn notify_remote_torrent_added(
    app: &AppHandle,
    label: &str,
    paused_for_game: bool,
    client_ip: &str,
) {
    let clean_label = if label.trim().is_empty() {
        "Torrent"
    } else {
        label.trim()
    };
    let (sub_hu, sub_en) = if paused_for_game {
        (
            format!("{} • Szüneteltetve a játék végéig ({})", clean_label, client_ip),
            format!("{} • Paused until game exits ({})", clean_label, client_ip),
        )
    } else {
        (
            format!("{} • {}", clean_label, client_ip),
            format!("{} • {}", clean_label, client_ip),
        )
    };
    notify_web_portal_event(
        app,
        "Távoli torrent a sorban",
        "Remote Torrent Queued",
        &sub_hu,
        &sub_en,
        "info",
        "PRIMETORRENT WEB",
    );
}

/// Background worker that continuously monitors Save Vault reachability (updating live health
/// state for both PrimeStation UI & Web Companion with retry attempts/countdowns!), and
/// automatically uploads pending local captures & config diffs once connectivity returns!
fn start_vault_media_sync_worker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(6)).await;
        let mut retry_attempt: u32 = 0;
        let mut ticks_since_ok_probe: u32 = 99;
        loop {
            let Some(state) = app.try_state::<AppState>() else {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                continue;
            };
            let Some(vault_cfg) = state
                .settings
                .lock()
                .ok()
                .map(|s| s.save_vault.clone())
            else {
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                continue;
            };
            if !vault_cfg.enabled {
                retry_attempt = 0;
                ticks_since_ok_probe = 99;
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                continue;
            }

            // Collect local-only captures that have not been uploaded to Save Vault yet
            let pending: Vec<CapturedMediaItem> = if vault_cfg.upload_captured_media {
                state
                    .captured_media
                    .lock()
                    .map(|list| {
                        list.iter()
                            .filter(|m| {
                                m.remote_ref.is_none()
                                    && m.local_path
                                        .as_deref()
                                        .map(|p| std::path::Path::new(p).exists())
                                        .unwrap_or(false)
                            })
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            let was_offline = save_vault::is_vault_offline();
            let should_probe = was_offline || !pending.is_empty() || ticks_since_ok_probe >= 3;

            if should_probe {
                match save_vault::test_connection(&vault_cfg, false).await {
                    Ok(_) => {
                        retry_attempt = 0;
                        ticks_since_ok_probe = 0;
                        save_vault::record_vault_health_connected(Some(&app), &vault_cfg);
                        if was_offline {
                            save_vault::mark_vault_online();
                            logger::info(
                                "save_vault",
                                &format!(
                                    "Save Vault ({}) reconnected — {} pending local media file(s) to sync",
                                    vault_cfg.backend,
                                    pending.len()
                                ),
                            );
                            let _ = app.emit(
                                "vault-connection-restored",
                                serde_json::json!({
                                    "backend": vault_cfg.backend,
                                    "pendingCount": pending.len(),
                                }),
                            );
                        }
                    }
                    Err(reason) => {
                        retry_attempt = retry_attempt.saturating_add(1);
                        let next_secs: u32 = if retry_attempt <= 3 { 15 } else { 30 };
                        save_vault::notify_vault_offline_once(
                            Some(&app),
                            &vault_cfg.backend,
                            &reason,
                        );
                        save_vault::record_vault_health_reconnecting(
                            Some(&app),
                            &vault_cfg,
                            &reason,
                            retry_attempt,
                            next_secs,
                        );
                        tokio::time::sleep(std::time::Duration::from_secs(next_secs as u64)).await;
                        continue;
                    }
                }
            } else {
                ticks_since_ok_probe = ticks_since_ok_probe.saturating_add(1);
            }

            if pending.is_empty() {
                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
                continue;
            }

            let base_dir = state.storage.base_dir.clone();
            let mut uploaded = 0usize;
            for item in pending {
                let Some(lp) = item.local_path.clone() else {
                    continue;
                };
                let path = PathBuf::from(&lp);
                if !path.exists() {
                    continue;
                }
                match save_vault::upload_media_file(Some(&app), &vault_cfg, &item, &path).await {
                    Ok((remote_ref, backend)) => {
                        let mut updated_item = item.clone();
                        updated_item.remote_ref = Some(remote_ref);
                        updated_item.remote_backend = Some(backend);
                        if vault_cfg.delete_local_media_after_upload {
                            let _ = std::fs::remove_file(&path);
                            updated_item.local_path = None;
                        }
                        if let Ok(mut lock) = state.captured_media.lock() {
                            if let Some(slot) = lock.iter_mut().find(|m| m.id == updated_item.id) {
                                *slot = updated_item.clone();
                            }
                            let _ = Storage::new(base_dir.clone()).save_captured_media(&lock);
                        }
                        uploaded += 1;
                    }
                    Err(_) => {
                        // Connection dropped again mid-batch; wait for next cycle
                        break;
                    }
                }
            }

            if uploaded > 0 {
                let _ = app.emit(
                    "vault-media-synced",
                    serde_json::json!({
                        "uploadedCount": uploaded,
                        "deletedLocal": vault_cfg.delete_local_media_after_upload,
                        "backend": vault_cfg.backend,
                    }),
                );
            }
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        }
    });
}

#[tauri::command]
async fn install_ffmpeg_cmd(state: State<'_, AppState>) -> Result<String, String> {
    let msg = capture::install_ffmpeg_binary().await?;
    let cap_cfg = state
        .settings
        .lock()
        .map(|s| s.capture.clone())
        .unwrap_or_default();
    if cap_cfg.instant_replay_enabled
        && state.launcher.get_running().is_some()
        && !state.capture.is_replay_running()
    {
        let vendor_hint = state.telemetry.snapshot().gpu_vendor;
        let _ = state
            .capture
            .start_replay_buffer(&cap_cfg, vendor_hint.as_deref());
    }
    Ok(msg)
}

#[tauri::command]
async fn google_drive_signin_cmd(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let is_hu = state
        .settings
        .lock()
        .map(|s| s.language == "hu")
        .unwrap_or(false);
    let (sync_dir, email_label) = save_vault::sign_in_google_drive(is_hu).await?;
    let updated = {
        let mut lock = state.settings.lock().map_err(|e| e.to_string())?;
        lock.save_vault.backend = "google_drive".to_string();
        lock.save_vault.gdrive_local_sync_dir = sync_dir;
        lock.save_vault.gdrive_account_email = email_label;
        lock.save_vault.enabled = true;
        let _ = state.storage.save_settings(&lock);
        lock.clone()
    };
    Ok(updated)
}

#[tauri::command]
async fn install_google_drive_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let is_hu = state
        .settings
        .lock()
        .map(|s| s.language == "hu")
        .unwrap_or(false);
    save_vault::install_google_drive_app(Some(&app), is_hu).await
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct VaultMediaRefreshResult {
    items: Vec<CapturedMediaItem>,
    vault_enabled: bool,
    vault_online: bool,
}

#[tauri::command]
fn list_captured_media_cmd(
    state: State<AppState>,
    game_id: Option<String>,
) -> Vec<CapturedMediaItem> {
    let list = state
        .captured_media
        .lock()
        .map(|m| m.clone())
        .unwrap_or_default();
    match game_id {
        Some(gid) => list.into_iter().filter(|m| m.game_id == gid).collect(),
        None => list,
    }
}

/// Non-blocking fresh Save Vault media loader called whenever the user opens the Media Gallery
/// or selects a Game page:
/// - Immediately shows local items first in the UI, then runs this asynchronously with a preloader.
/// - Reconciles fresh remote Vault items cleanly; if the Vault is unreachable, notifies ONCE and
///   falls back seamlessly to locally available files in the configured local capture folder!
#[tauri::command]
async fn refresh_vault_media_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: Option<String>,
) -> Result<VaultMediaRefreshResult, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();

    if !vault_cfg.enabled {
        let local_items = state
            .captured_media
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default();
        let filtered = match &game_id {
            Some(gid) => local_items.into_iter().filter(|m| &m.game_id == gid).collect(),
            None => local_items,
        };
        return Ok(VaultMediaRefreshResult {
            items: filtered,
            vault_enabled: false,
            vault_online: false,
        });
    }

    let games = state
        .games
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();

    let scan_res = save_vault::scan_vault_media_items(
        Some(&app),
        &vault_cfg,
        &games,
        &profile_id,
        game_id.as_deref(),
    )
    .await;

    match scan_res {
        Ok(remote_items) => {
            let merged_filtered = {
                let mut lock = state.captured_media.lock().map_err(|e| e.to_string())?;
                // 1. Update or append every freshly discovered remote Vault item
                for r in &remote_items {
                    if let Some(existing) = lock.iter_mut().find(|m| {
                        (m.remote_ref.is_some() && m.remote_ref == r.remote_ref)
                            || (m.game_id == r.game_id && m.file_name == r.file_name)
                    }) {
                        existing.remote_ref = r.remote_ref.clone();
                        existing.remote_backend = r.remote_backend.clone();
                        if existing.thumb_path.is_none() && r.thumb_path.is_some() {
                            existing.thumb_path = r.thumb_path.clone();
                        }
                        if existing.size_bytes == 0 {
                            existing.size_bytes = r.size_bytes;
                        }
                    } else {
                        lock.push(r.clone());
                    }
                }
                // 2. Remove stale remote-only entries (no local copy) that were deleted from Vault
                let remote_keys: std::collections::HashSet<(String, String)> = remote_items
                    .iter()
                    .map(|r| (r.game_id.clone(), r.file_name.clone()))
                    .collect();
                lock.retain(|m| {
                    let in_scope = game_id
                        .as_deref()
                        .map(|gid| m.game_id == gid)
                        .unwrap_or(true);
                    if !in_scope {
                        return true;
                    }
                    let has_local = m
                        .local_path
                        .as_deref()
                        .map(|p| std::path::Path::new(p).exists())
                        .unwrap_or(false);
                    if has_local {
                        return true;
                    }
                    remote_keys.contains(&(m.game_id.clone(), m.file_name.clone()))
                });
                lock.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                let _ = state.storage.save_captured_media(&lock);

                match &game_id {
                    Some(gid) => lock.iter().filter(|m| &m.game_id == gid).cloned().collect(),
                    None => lock.clone(),
                }
            };
            // Background thumbnail hydration for any Vault/NAS images or videos missing a local thumbnail!
            let missing_thumbs: Vec<CapturedMediaItem> = merged_filtered
                .iter()
                .filter(|m| {
                    !m.thumb_path
                        .as_deref()
                        .map(|p| std::path::Path::new(p).exists())
                        .unwrap_or(false)
                })
                .take(24)
                .cloned()
                .collect();
            if !missing_thumbs.is_empty() {
                let app_th = app.clone();
                let base_th = state.storage.base_dir.clone();
                let vault_th = vault_cfg.clone();
                let media_arc = Arc::clone(&state.captured_media);
                tauri::async_runtime::spawn(async move {
                    let mut any_updated = false;
                    for item in missing_thumbs {
                        if let Some(tp) =
                            save_vault::ensure_media_thumbnail(&base_th, &vault_th, &item).await
                        {
                            let tp_str = tp.to_string_lossy().to_string();
                            if let Ok(mut lock) = media_arc.lock() {
                                if let Some(slot) = lock.iter_mut().find(|m| m.id == item.id) {
                                    slot.thumb_path = Some(tp_str);
                                    any_updated = true;
                                }
                            }
                        }
                    }
                    if any_updated {
                        if let Ok(lock) = media_arc.lock() {
                            let _ = Storage::new(base_th).save_captured_media(&lock);
                        }
                        let _ = app_th.emit("captured-media-updated", ());
                    }
                });
            }

            Ok(VaultMediaRefreshResult {
                items: merged_filtered,
                vault_enabled: true,
                vault_online: true,
            })
        }
        Err(_) => {
            // Vault unreachable -> seamlessly fall back to locally stored files!
            let local_only: Vec<CapturedMediaItem> = state
                .captured_media
                .lock()
                .map(|m| {
                    m.iter()
                        .filter(|item| {
                            let in_scope = game_id
                                .as_deref()
                                .map(|gid| item.game_id == gid)
                                .unwrap_or(true);
                            let has_local = item
                                .local_path
                                .as_deref()
                                .map(|p| std::path::Path::new(p).exists())
                                .unwrap_or(false);
                            in_scope && has_local
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            Ok(VaultMediaRefreshResult {
                items: local_only,
                vault_enabled: true,
                vault_online: false,
            })
        }
    }
}

#[tauri::command]
async fn resolve_captured_media_path_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    media_id: String,
) -> Result<String, String> {
    let item = {
        let lock = state.captured_media.lock().map_err(|e| e.to_string())?;
        lock.iter()
            .find(|m| m.id == media_id)
            .cloned()
            .ok_or_else(|| "Media item not found".to_string())?
    };
    let vault_cfg = state
        .settings
        .lock()
        .map(|s| s.save_vault.clone())
        .unwrap_or_default();
    let cache_dir = state.storage.base_dir.join("cache").join("vault_media");
    let resolved =
        save_vault::download_media_file(Some(&app), &vault_cfg, &item, &cache_dir).await?;
    Ok(resolved.to_string_lossy().to_string())
}

#[tauri::command]
async fn delete_captured_media_cmd(
    state: State<'_, AppState>,
    media_id: String,
) -> Result<(), String> {
    let removed_opt = {
        let mut lock = state.captured_media.lock().map_err(|e| e.to_string())?;
        if let Some(pos) = lock.iter().position(|m| m.id == media_id) {
            let removed = lock.remove(pos);
            state.storage.save_captured_media(&lock)?;
            Some(removed)
        } else {
            None
        }
    };

    if let Some(removed) = removed_opt {
        if let Some(ref lp) = removed.local_path {
            let _ = std::fs::remove_file(lp);
        }
        if let Some(ref tp) = removed.thumb_path {
            let _ = std::fs::remove_file(tp);
        }
        // Also delete cached Vault copy if previously streamed locally
        let cached = state
            .storage
            .base_dir
            .join("cache")
            .join("vault_media")
            .join(format!(
                "{}_{}",
                &removed.id[..8.min(removed.id.len())],
                removed.file_name
            ));
        if cached.exists() {
            let _ = std::fs::remove_file(cached);
        }
        // Delete from Save Vault (Samba/SMB, FTP, Google Drive) too!
        if removed.remote_ref.is_some() {
            let vault_cfg = state
                .settings
                .lock()
                .map(|s| s.save_vault.clone())
                .unwrap_or_default();
            let _ = save_vault::delete_media_file(&vault_cfg, &removed).await;
        }
    }
    Ok(())
}

#[tauri::command]
async fn get_game_trophies_cmd(
    state: State<'_, AppState>,
    game_id: String,
) -> Result<Option<GameTrophyProgress>, String> {
    let (enabled, profile_id) = state
        .settings
        .lock()
        .map(|s| (s.trophies.enabled, s.active_profile_id.clone()))
        .unwrap_or((true, "default".to_string()));
    if !enabled {
        return Ok(None);
    }
    let game = {
        let lock = state.games.lock().map_err(|e| e.to_string())?;
        lock.iter().find(|g| g.id == game_id).cloned()
    };
    let Some(g) = game else {
        return Ok(None);
    };
    let base_dir = state.storage.base_dir.clone();
    let trophies_arc = Arc::clone(&state.trophies);
    let scanned = tauri::async_runtime::spawn_blocking(move || {
        trophies::scan_game_trophies(&g, &profile_id)
    })
    .await
    .map_err(|e| e.to_string())?;

    if let Some(ref prog) = scanned {
        if let Ok(mut lock) = trophies_arc.lock() {
            if let Some(slot) = lock.iter_mut().find(|x| x.game_id == prog.game_id) {
                *slot = prog.clone();
            } else {
                lock.push(prog.clone());
            }
            let _ = Storage::new(base_dir).save_trophies(&lock);
        }
        return Ok(scanned);
    }

    // Fallback to previously cached trophy progress if file temporarily unavailable
    let cached = trophies_arc
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|x| x.game_id == game_id).cloned());
    Ok(cached)
}

#[tauri::command]
async fn list_all_trophies_cmd(state: State<'_, AppState>) -> Result<Vec<GameTrophyProgress>, String> {
    let (enabled, profile_id) = state
        .settings
        .lock()
        .map(|s| (s.trophies.enabled, s.active_profile_id.clone()))
        .unwrap_or((true, "default".to_string()));
    let games = state
        .games
        .lock()
        .map(|g| g.iter().filter(|x| !x.hidden).cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    let trophies_arc = Arc::clone(&state.trophies);
    let base_dir = state.storage.base_dir.clone();

    if !enabled {
        return Ok(trophies_arc.lock().map(|t| t.clone()).unwrap_or_default());
    }

    let result = tokio::task::spawn_blocking(move || {
        let mut fresh_scans: Vec<GameTrophyProgress> = Vec::new();
        for g in &games {
            if let Some(p) = trophies::scan_game_trophies(g, &profile_id) {
                fresh_scans.push(p);
            }
        }
        if let Ok(mut lock) = trophies_arc.lock() {
            let mut changed = false;
            for p in fresh_scans {
                if let Some(slot) = lock.iter_mut().find(|x| x.game_id == p.game_id) {
                    if slot.unlocked != p.unlocked || slot.total != p.total || slot.trophies.len() != p.trophies.len() {
                        *slot = p;
                        changed = true;
                    }
                } else {
                    lock.push(p);
                    changed = true;
                }
            }
            if changed {
                let _ = Storage::new(base_dir).save_trophies(&lock);
            }
            lock.clone()
        } else {
            Vec::new()
        }
    })
    .await
    .map_err(|e| e.to_string())?;

    Ok(result)
}

#[tauri::command]
async fn fetch_game_hltb_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    force: Option<bool>,
) -> Result<Option<HowLongToBeatInfo>, String> {
    let game = {
        let lock = state.games.lock().map_err(|e| e.to_string())?;
        lock.iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Game not found".to_string())?
    };
    if !force.unwrap_or(false) {
        if let Some(existing) = game.hltb {
            return Ok(Some(existing));
        }
    }
    let fetched = hltb::fetch_how_long_to_beat(&game.title).await;
    if let Some(ref info) = fetched {
        if let Ok(mut lock) = state.games.lock() {
            if let Some(slot) = lock.iter_mut().find(|g| g.id == game_id) {
                slot.hltb = Some(info.clone());
            }
            let _ = state.storage.save_games(&lock);
            let _ = app.emit("games-updated", lock.clone());
        }
    }
    Ok(fetched)
}

#[tauri::command]
async fn test_save_vault_cmd(
    state: State<'_, AppState>,
    vault: SaveVaultSettings,
) -> Result<String, String> {
    let is_hu = state
        .settings
        .lock()
        .map(|s| s.language == "hu")
        .unwrap_or(false);
    save_vault::test_connection(&vault, is_hu).await
}

#[tauri::command]
async fn backup_primestation_vault_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SaveBackupRecord, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();
    let rec =
        save_vault::backup_primestation_bundle(Some(&app), &vault_cfg, &base_dir, &profile_id)
            .await?;
    if let Ok(mut lock) = state.vault_records.lock() {
        lock.insert(0, rec.clone());
        lock.truncate(80);
        let _ = Storage::new(base_dir).save_vault_records(&lock);
    }
    let _ = app.emit("vault-backup-completed", rec.clone());
    Ok(rec)
}

#[tauri::command]
async fn backup_game_saves_vault_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> Result<SaveBackupRecord, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let game = {
        let lock = state.games.lock().map_err(|e| e.to_string())?;
        lock.iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Game not found".to_string())?
    };
    let base_dir = state.storage.base_dir.clone();
    let rec = save_vault::backup_game_saves(Some(&app), &vault_cfg, &game, &profile_id).await?;
    if let Ok(mut lock) = state.vault_records.lock() {
        lock.insert(0, rec.clone());
        lock.truncate(80);
        let _ = Storage::new(base_dir).save_vault_records(&lock);
    }
    let _ = app.emit("vault-backup-completed", rec.clone());
    Ok(rec)
}

#[tauri::command]
async fn backup_all_game_saves_vault_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<SaveBackupRecord>, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let games = state
        .games
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();
    let mut saved: Vec<SaveBackupRecord> = Vec::new();
    for g in games.iter().filter(|x| !x.hidden) {
        if let Ok(rec) = save_vault::backup_game_saves(Some(&app), &vault_cfg, g, &profile_id).await {
            if let Ok(mut lock) = state.vault_records.lock() {
                lock.insert(0, rec.clone());
                lock.truncate(80);
                let _ = Storage::new(base_dir.clone()).save_vault_records(&lock);
            }
            let _ = app.emit("vault-backup-completed", rec.clone());
            saved.push(rec);
        }
    }
    Ok(saved)
}

#[tauri::command]
async fn check_vault_sync_status_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<VaultSyncStatus, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let games = state
        .games
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();
    Ok(save_vault::check_sync_status(Some(&app), &vault_cfg, &base_dir, &games, &profile_id).await)
}

#[tauri::command]
fn get_vault_connection_health_cmd(state: State<'_, AppState>) -> VaultConnectionHealth {
    let vault_cfg = state
        .settings
        .lock()
        .map(|s| s.save_vault.clone())
        .unwrap_or_default();
    save_vault::get_connection_health(&vault_cfg, &state.storage.base_dir)
}

#[tauri::command]
async fn set_local_vault_dir_cmd(
    state: State<'_, AppState>,
    new_dir: String,
    migrate_existing: Option<bool>,
) -> Result<serde_json::Value, String> {
    let (old_dir, legacy_media_dir, profile_folder) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.local_vault_dir.clone(),
                s.capture.media_dir.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();
    let migrate = migrate_existing.unwrap_or(true);
    let new_dir_c = new_dir.clone();
    let (resolved_path, migrated_files) = tokio::task::spawn_blocking(move || {
        save_vault::migrate_local_vault_dir(
            &base_dir,
            &old_dir,
            &new_dir_c,
            migrate,
            if legacy_media_dir.trim().is_empty() {
                None
            } else {
                Some(legacy_media_dir.as_str())
            },
            &profile_folder,
        )
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Ok(mut s) = state.settings.lock() {
        s.save_vault.local_vault_dir = new_dir.trim().to_string();
        s.capture.media_dir.clear();
        let _ = state.storage.save_settings(&s);
    }
    Ok(serde_json::json!({
        "path": resolved_path,
        "migratedFiles": migrated_files,
    }))
}

#[tauri::command]
async fn restore_primestation_vault_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();
    let _ = save_vault::restore_primestation_bundle(Some(&app), &vault_cfg, &base_dir, &profile_id)
        .await?;

    // Reload restored state cleanly into memory
    let st = Storage::new(base_dir);
    let new_settings = st.load_settings();
    let new_games = st.load_games();
    let new_bookmarks = st.load_bookmarks();
    let new_trophies = st.load_trophies();
    let new_media = st.load_captured_media();

    if let Ok(mut g) = state.settings.lock() {
        *g = new_settings.clone();
    }
    if let Ok(mut g) = state.games.lock() {
        *g = new_games.clone();
    }
    if let Ok(mut g) = state.bookmarks.lock() {
        *g = new_bookmarks;
    }
    if let Ok(mut g) = state.trophies.lock() {
        *g = new_trophies;
    }
    if let Ok(mut g) = state.captured_media.lock() {
        *g = new_media;
    }
    let _ = app.emit("games-updated", new_games);
    Ok(new_settings)
}

#[tauri::command]
async fn restore_game_saves_vault_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> Result<String, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let game = {
        let lock = state.games.lock().map_err(|e| e.to_string())?;
        lock.iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Game not found".to_string())?
    };
    let base_dir = state.storage.base_dir.clone();
    let restored_path = save_vault::restore_game_saves(
        Some(&app),
        Some(&base_dir),
        &vault_cfg,
        &game,
        &profile_id,
    )
    .await?;
    // Mirror restored Vault saves straight back into the active profile's local Data Pool!
    let _ = tokio::task::spawn_blocking(move || {
        save_vault::backup_game_to_profile_pool(&base_dir, &profile_id, &game)
    })
    .await;
    Ok(restored_path)
}

#[tauri::command]
async fn get_game_save_status_cmd(
    state: State<'_, AppState>,
    game_id: String,
) -> Result<GameSaveLocationInfo, String> {
    let profile_id = state
        .settings
        .lock()
        .map(|s| save_vault::profile_folder_name(&s, &s.active_profile_id))
        .unwrap_or_else(|_| "Player".to_string());
    let game = state
        .games
        .lock()
        .map_err(|e| e.to_string())?
        .iter()
        .find(|g| g.id == game_id)
        .cloned()
        .ok_or_else(|| "Game not found".to_string())?;
    let base_dir = state.storage.base_dir.clone();
    tokio::task::spawn_blocking(move || {
        save_vault::inspect_game_save_location(&base_dir, &profile_id, &game)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn restore_profile_pool_save_cmd(
    state: State<'_, AppState>,
    game_id: String,
) -> Result<String, String> {
    let profile_id = state
        .settings
        .lock()
        .map(|s| save_vault::profile_folder_name(&s, &s.active_profile_id))
        .unwrap_or_else(|_| "Player".to_string());
    let game = state
        .games
        .lock()
        .map_err(|e| e.to_string())?
        .iter()
        .find(|g| g.id == game_id)
        .cloned()
        .ok_or_else(|| "Game not found".to_string())?;
    let base_dir = state.storage.base_dir.clone();
    tokio::task::spawn_blocking(move || {
        save_vault::restore_profile_pool_save_explicit(&base_dir, &profile_id, &game)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn restore_safety_save_cmd(
    state: State<'_, AppState>,
    game_id: String,
) -> Result<String, String> {
    let profile_id = state
        .settings
        .lock()
        .map(|s| save_vault::profile_folder_name(&s, &s.active_profile_id))
        .unwrap_or_else(|_| "Player".to_string());
    let game = state
        .games
        .lock()
        .map_err(|e| e.to_string())?
        .iter()
        .find(|g| g.id == game_id)
        .cloned()
        .ok_or_else(|| "Game not found".to_string())?;
    let base_dir = state.storage.base_dir.clone();
    tokio::task::spawn_blocking(move || {
        save_vault::restore_safety_save(&base_dir, &profile_id, &game)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_game_custom_save_dir_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    save_dir: Option<String>,
) -> Result<Game, String> {
    let cleaned = save_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let updated_game = {
        let mut lock = state.games.lock().map_err(|e| e.to_string())?;
        let slot = lock
            .iter_mut()
            .find(|g| g.id == game_id)
            .ok_or_else(|| "Game not found".to_string())?;
        slot.custom_save_dir = cleaned;
        let cloned = slot.clone();
        state.storage.save_games(&lock)?;
        let _ = app.emit("games-updated", lock.clone());
        cloned
    };

    // Immediately snapshot the newly configured save folder into the active profile's local Data Pool!
    let profile_id = state
        .settings
        .lock()
        .map(|s| save_vault::profile_folder_name(&s, &s.active_profile_id))
        .unwrap_or_else(|_| "Player".to_string());
    let base_dir = state.storage.base_dir.clone();
    let g_clone = updated_game.clone();
    let _ = tokio::task::spawn_blocking(move || {
        save_vault::backup_game_to_profile_pool(&base_dir, &profile_id, &g_clone)
    })
    .await;

    Ok(updated_game)
}

#[tauri::command]
async fn list_profile_saves_status_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<GameSaveLocationInfo>, String> {
    let profile_id = state
        .settings
        .lock()
        .map(|s| save_vault::profile_folder_name(&s, &s.active_profile_id))
        .unwrap_or_else(|_| "Player".to_string());
    let games = state
        .games
        .lock()
        .map(|g| g.iter().filter(|x| !x.hidden).cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();
    tokio::task::spawn_blocking(move || {
        games
            .iter()
            .map(|g| save_vault::inspect_game_save_location(&base_dir, &profile_id, g))
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_saved_game_backups_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<models::SavedGameBackupEntry>, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let games = state
        .games
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();
    Ok(save_vault::list_saved_game_backups(&base_dir, &vault_cfg, &games, &profile_id).await)
}

#[tauri::command]
async fn list_system_backups_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<models::SystemBackupEntry>, String> {
    let (vault_cfg, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.save_vault.clone(),
                save_vault::profile_folder_name(&s, &s.active_profile_id),
            )
        })
        .unwrap_or_default();
    let records = state
        .vault_records
        .lock()
        .map(|r| r.clone())
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();
    Ok(save_vault::list_system_backups(&base_dir, &vault_cfg, &profile_id, &records).await)
}

#[tauri::command]
async fn backup_active_profile_on_logout_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ProfileSwitchSyncResult, String> {
    let (vault_cfg, profile_id, profile_folder, profile_name) = state
        .settings
        .lock()
        .map(|s| {
            let pname = s
                .profiles
                .iter()
                .find(|p| p.id == s.active_profile_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| s.user_name.clone());
            let pfolder = save_vault::profile_folder_name(&s, &s.active_profile_id);
            (s.save_vault.clone(), s.active_profile_id.clone(), pfolder, pname)
        })
        .unwrap_or_default();
    if !vault_cfg.game_save_sync_enabled {
        let _ = app.emit(
            "profile-sync-progress",
            models::ProfileSyncProgressEvent {
                active: false,
                phase: "done".to_string(),
                profile_name,
                target_profile_name: None,
                current_game: None,
                done: 1,
                total: 1,
            },
        );
        return Ok(ProfileSwitchSyncResult {
            active_profile_id: profile_id,
            backed_up_count: 0,
            restored_count: 0,
            vault_mirrored_count: 0,
            vault_conflicts: Vec::new(),
        });
    }
    let games = state
        .games
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();

    let (backed_up_count, vault_mirrored_count, _) =
        save_vault::backup_profile_saves_and_mirror_vault(
            Some(&app),
            &base_dir,
            &vault_cfg,
            &games,
            &profile_folder,
            &profile_name,
            None,
        )
        .await;

    let _ = app.emit(
        "profile-sync-progress",
        models::ProfileSyncProgressEvent {
            active: false,
            phase: "done".to_string(),
            profile_name,
            target_profile_name: None,
            current_game: None,
            done: backed_up_count,
            total: backed_up_count.max(1),
        },
    );

    Ok(ProfileSwitchSyncResult {
        active_profile_id: profile_id,
        backed_up_count,
        restored_count: 0,
        vault_mirrored_count,
        vault_conflicts: Vec::new(),
    })
}

#[tauri::command]
async fn switch_profile_with_sync_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    target_profile_id: String,
) -> Result<ProfileSwitchSyncResult, String> {
    let (vault_cfg, prev_id, prev_folder, prev_name, target_folder, target_name) = state
        .settings
        .lock()
        .map(|s| {
            let pn = s
                .profiles
                .iter()
                .find(|p| p.id == s.active_profile_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| s.user_name.clone());
            let tn = s
                .profiles
                .iter()
                .find(|p| p.id == target_profile_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| target_profile_id.clone());
            let pf = save_vault::profile_folder_name(&s, &s.active_profile_id);
            let tf = save_vault::profile_folder_name(&s, &target_profile_id);
            (s.save_vault.clone(), s.active_profile_id.clone(), pf, pn, tf, tn)
        })
        .unwrap_or_default();

    // Respect opt-in safety setting: NEVER move, swap, or clear live game save folders unless explicitly enabled!
    if !vault_cfg.game_save_sync_enabled {
        let _ = app.emit(
            "profile-sync-progress",
            models::ProfileSyncProgressEvent {
                active: false,
                phase: "done".to_string(),
                profile_name: target_name,
                target_profile_name: None,
                current_game: None,
                done: 1,
                total: 1,
            },
        );
        return Ok(ProfileSwitchSyncResult {
            active_profile_id: target_profile_id,
            backed_up_count: 0,
            restored_count: 0,
            vault_mirrored_count: 0,
            vault_conflicts: Vec::new(),
        });
    }

    let games = state
        .games
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let base_dir = state.storage.base_dir.clone();

    // 1. If switching AWAY from another profile, back up outgoing profile's saves -> local pool + Vault!
    let (backed_up_count, vault_mirrored_count, backed_up_ids) = if prev_id != target_profile_id {
        save_vault::backup_profile_saves_and_mirror_vault(
            Some(&app),
            &base_dir,
            &vault_cfg,
            &games,
            &prev_folder,
            &prev_name,
            Some(&target_name),
        )
        .await
    } else {
        (0, 0, Vec::new())
    };

    // 2. Restore incoming profile's saves from its local Data Pool -> live game folders & check Vault conflicts!
    let (restored_count, vault_conflicts) = save_vault::activate_profile_saves_and_check_vault(
        Some(&app),
        &base_dir,
        &vault_cfg,
        &games,
        &target_folder,
        &target_name,
        &backed_up_ids,
    )
    .await;

    Ok(ProfileSwitchSyncResult {
        active_profile_id: target_profile_id,
        backed_up_count,
        restored_count,
        vault_mirrored_count,
        vault_conflicts,
    })
}

#[tauri::command]
fn list_vault_records_cmd(state: State<AppState>) -> Vec<SaveBackupRecord> {
    state
        .vault_records
        .lock()
        .map(|r| r.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn get_true_console_boot_cmd() -> bool {
    true_console_boot::is_true_console_boot_enabled()
}

#[tauri::command]
fn set_true_console_boot_cmd(state: State<AppState>, enabled: bool) -> Result<bool, String> {
    let active = true_console_boot::set_true_console_boot(enabled)?;
    if let Ok(mut lock) = state.settings.lock() {
        lock.true_console_boot.enabled = active;
        let _ = state.storage.save_settings(&lock);
    }
    Ok(active)
}

#[tauri::command]
fn exit_to_windows_desktop_cmd(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let _ = true_console_boot::launch_windows_desktop();
    exit_app(app, state);
    Ok(())
}

#[tauri::command]
async fn check_for_updates(state: State<'_, AppState>) -> Result<UpdateInfo, String> {
    let token = state
        .settings
        .lock()
        .map(|s| s.github_token.clone())
        .unwrap_or_default();
    updater::check_github_update(&token).await
}

#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    download_url: String,
    asset_name: String,
) -> Result<String, String> {
    logger::info("updater", "install_update invoked — saving critical state & backing up saves before update...");

    // 1. Always persist settings, trophies, media metadata, lifetime stats & local profile save backup!
    persist_critical_state_and_saves_sync(&state);

    // 2. If Save Vault backup is enabled, ALSO mirror saves + PrimeStation config bundle to Vault BEFORE installing update!
    let (token, vault_cfg, active_profile_folder, active_profile_name, games_snapshot) = state
        .settings
        .lock()
        .map(|s| {
            let folder = save_vault::profile_folder_name(&s, &s.active_profile_id);
            let pname = s
                .profiles
                .iter()
                .find(|p| p.id == s.active_profile_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| folder.clone());
            (
                s.github_token.clone(),
                s.save_vault.clone(),
                folder,
                pname,
                get_games_vec(&state.games),
            )
        })
        .unwrap_or_else(|_| {
            (
                String::new(),
                models::SaveVaultSettings::default(),
                "default".to_string(),
                "Player 1".to_string(),
                Vec::new(),
            )
        });

    let base_dir = state.storage.base_dir.clone();
    if vault_cfg.enabled {
        if vault_cfg.game_save_sync_enabled {
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(20),
                save_vault::backup_profile_saves_and_mirror_vault(
                    Some(&app),
                    &base_dir,
                    &vault_cfg,
                    &games_snapshot,
                    &active_profile_folder,
                    &active_profile_name,
                    None,
                ),
            )
            .await;
        }
        if vault_cfg.backup_settings_and_trophies {
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(12),
                save_vault::backup_primestation_bundle(
                    Some(&app),
                    &vault_cfg,
                    &base_dir,
                    &active_profile_folder,
                ),
            )
            .await;
        }
    }

    // 3. Stop all background daemons/streams cleanly so NSIS can replace binaries smoothly
    state.capture.stop_replay_buffer();
    state.live_stream.stop_stream();
    state.web_portal.stop();
    state.transmission.shutdown_daemon();

    updater::download_and_install_update(&app, &download_url, &asset_name, &token).await
}

fn get_games_vec(games: &Arc<Mutex<Vec<Game>>>) -> Vec<Game> {
    games.lock().map(|g| g.clone()).unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Install explicit Rustls CryptoProvider (`ring`) once at startup so reqwest, librqbit, and
    // WebRTC DTLS (webrtc-dtls) NEVER panic over ambiguous `ring` vs `aws-lc-rs` features!
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        logger::error("panic", &format!("Thread panic at {}: {}", loc, msg));
    }));

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| dirs::data_dir().unwrap_or_default().join("PrimeStation"));

            let storage = Storage::new(app_data);
            logger::init(&storage.base_dir);
            // Safety self-heal: ensure default Windows Explorer shell is intact (True Console Boot removed)
            true_console_boot::restore_windows_explorer_shell();
            overlay_hud::init();
            let mut settings = storage.load_settings();
            save_vault::set_local_vault_base_dir(&storage.base_dir);
            save_vault::set_local_vault_dir_override(&settings.save_vault.local_vault_dir);
            let mut games = storage.load_games();
            let bookmarks = storage.load_bookmarks();

            // Automatically clean out legacy demo/showcase entries AND any uninstalled/deleted games on startup!
            if settings.demo_mode {
                games.retain(|g| {
                    g.executable_path
                        .as_deref()
                        .map(|p| std::path::Path::new(p).exists())
                        .unwrap_or(false)
                });
                settings.demo_mode = false;
                let _ = storage.save_games(&games);
                let _ = storage.save_settings(&settings);
            }
            if scanner::prune_missing_games(&mut games) > 0 {
                let _ = storage.save_games(&games);
            }

            let dualsense = DualSenseManager::start(app.handle().clone());
            let transmission = Arc::new(TransmissionManager::new(storage.transmission_config_dir.clone()));
            let loaded_stats = storage.load_lifetime_stats();
            let games_playtime_sum: u64 = games.iter().map(|g| g.playtime_minutes).sum();
            let initial_playtime = loaded_stats.total_playtime_minutes.max(games_playtime_sum);
            let telemetry = Arc::new(TelemetryMonitor::new(
                storage.base_dir.clone(),
                loaded_stats.total_uptime_seconds,
                initial_playtime,
            ));
            let diagnostic_hud = DiagnosticHudManager::start(Arc::clone(&telemetry));
            diagnostic_hud.apply_settings(settings.diagnostic_overlay.clone(), &telemetry);
            let network = NetworkMonitor::new();

            dualsense.send(DualSenseCommand::SetEnabled(settings.dualsense.enabled));
            dualsense.send(DualSenseCommand::SetAdaptiveTriggers(
                settings.dualsense.adaptive_triggers_enabled,
            ));
            dualsense.send(DualSenseCommand::SetSpeakerVolume(
                settings.dualsense.speaker_volume,
            ));
            dualsense.send(DualSenseCommand::SetMouseModeShortcut {
                combo: settings.dualsense.mouse_mode_combo.clone(),
                hold_ms: (settings.dualsense.mouse_mode_hold_seconds.clamp(0.5, 10.0) * 1000.0)
                    .round() as u64,
            });
            dualsense.send(DualSenseCommand::SetPrimaryControllerMode(
                settings.dualsense.primary_controller_mode.clone(),
            ));
            let (p2r, p2g, p2b) = parse_hex_rgb(&settings.dualsense.p2_lightbar_color);
            dualsense.send(DualSenseCommand::SetP2Lightbar(p2r, p2g, p2b));
            if settings.dualsense.lightbar_mode == "off" {
                dualsense.send(DualSenseCommand::SetLightbar(0, 0, 0));
            } else if settings.dualsense.lightbar_mode == "ps5_blue" {
                dualsense.send(DualSenseCommand::SetLightbar(0, 112, 209));
            } else if settings.dualsense.lightbar_mode == "custom" {
                let (r, g, b) = parse_hex_rgb(&settings.dualsense.lightbar_color);
                dualsense.send(DualSenseCommand::SetLightbar(r, g, b));
            }

            // Sync persisted Always-on-Top, Force-Game-on-Top, Z-Order Guardian, Launch Wait & Cursor Auto-Hide policies!
            launcher::set_window_policy(
                settings.always_on_top,
                settings.force_game_on_top,
                settings.keep_console_foreground_guard,
            );
            launcher::set_launch_wait_timeout(settings.launch_wait_timeout_secs);
            CURSOR_AUTO_HIDE_ENABLED
                .store(settings.cursor_auto_hide, std::sync::atomic::Ordering::SeqCst);

            let force_windowed = std::env::var("PRIMESTATION_WINDOWED").is_ok();
            let start_fs = settings.start_fullscreen && !force_windowed;
            if start_fs {
                launcher::enforce_console_fullscreen_foreground(app.handle());
                // Post-WebView2-init & UAC/Start-Menu settle passes:
                // When launched from the Windows Start Menu or on Windows logon (with Admin UAC),
                // Explorer / StartMenuExperienceHost / WebView2 can briefly reclaim focus or show
                // the taskbar 200-800ms after setup(). Re-assert true console fullscreen cleanly
                // (skipped if a game launched, Mouse Mode was activated, or user exited fullscreen).
                let app_boot = app.handle().clone();
                std::thread::spawn(move || {
                    for delay_ms in [250u64, 750u64] {
                        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                        if dualsense::is_desktop_mouse_active() {
                            return;
                        }
                        let skip = app_boot
                            .try_state::<AppState>()
                            .map(|st| {
                                st.launcher.get_running().is_some()
                                    || st
                                        .settings
                                        .lock()
                                        .map(|s| !s.start_fullscreen)
                                        .unwrap_or(false)
                            })
                            .unwrap_or(false);
                        if skip {
                            return;
                        }
                        launcher::enforce_console_fullscreen_foreground(&app_boot);
                        hide_and_park_cursor_if_controller_mode(&app_boot);
                    }
                });
            } else if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_always_on_top(false);
            }

            // Strict Controller-First Startup: hide & park the OS mouse cursor immediately on boot
            // (when Cursor Auto-Hide is enabled) so no idle arrow sits in the middle of the console UI!
            overlay_hud::set_cursor_overlay(false);
            if settings.cursor_auto_hide {
                set_main_cursor_visible(app.handle(), false);
                dualsense::park_desktop_cursor_corner();
            } else {
                set_main_cursor_visible(app.handle(), true);
            }

            let games_arc = Arc::new(Mutex::new(games));
            let settings_arc = Arc::new(Mutex::new(settings));

            // One-time silent self-repair: if any non-GOG game previously got a mismatched GOG fallback cover
            // (e.g. "Pragmata" getting "Liberated Free Trial" before 2026 hashed Steam assets were added),
            // automatically re-fetch official Steam 2026 hashed artwork in the background on launch!
            let repair_ids: Vec<String> = games_arc
                .lock()
                .map(|list| {
                    list.iter()
                        .filter(|g| {
                            g.source != crate::models::GameSource::Gog
                                && (g.cover_path.as_deref().map(|p| p.ends_with("cover_gog.jpg")).unwrap_or(false)
                                    || g.hero_path.as_deref().map(|p| p.ends_with("hero_gog.jpg")).unwrap_or(false))
                        })
                        .map(|g| g.id.clone())
                        .collect()
                })
                .unwrap_or_default();

            if !repair_ids.is_empty() {
                let repair_games = Arc::clone(&games_arc);
                let repair_settings = Arc::clone(&settings_arc);
                let repair_art = storage.artwork_dir.clone();
                let repair_base = storage.base_dir.clone();
                let repair_app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let (sgdb_key, rawg_key) = repair_settings
                        .lock()
                        .map(|s| (s.steamgriddb_api_key.clone(), s.rawg_api_key.clone()))
                        .unwrap_or_default();
                    let st = Storage::new(repair_base);
                    for gid in repair_ids {
                        let target = repair_games
                            .lock()
                            .ok()
                            .and_then(|l| l.iter().find(|g| g.id == gid).cloned());
                        if let Some(mut game) = target {
                            game.cover_path = None;
                            game.hero_path = None;
                            game.logo_path = None;
                            game.metadata_fetched = false;
                            let _ = metadata::enrich_game_metadata(
                                &mut game,
                                &repair_art,
                                &sgdb_key,
                                &rawg_key,
                            )
                            .await;
                            if let Ok(mut list) = repair_games.lock() {
                                if let Some(slot) = list.iter_mut().find(|g| g.id == gid) {
                                    *slot = game;
                                }
                                let _ = st.save_games(&list);
                                let _ = repair_app.emit("games-updated", list.clone());
                            }
                        }
                    }
                });
            }

            let mut loaded_hw_hist = storage.load_hardware_history();
            // Auto-clean any stale false-positive placeholder GPU change alert (e.g. Microsoft Basic Display Adapter)
            if let Some(ref lc) = loaded_hw_hist.latest_change {
                if lc.gpu_changed
                    && !lc.cpu_changed
                    && !lc.ram_changed
                    && (storage::is_placeholder_gpu(&lc.new_gpu)
                        || storage::is_placeholder_gpu(&lc.previous_gpu))
                {
                    loaded_hw_hist.latest_change = None;
                    let _ = storage.save_hardware_history(&loaded_hw_hist);
                }
            }
            let hardware_history = Arc::new(Mutex::new(loaded_hw_hist));

            // Background monitor-matched HiDPI Lanczos3 tile builder + install size calculator!
            {
                let tile_games = Arc::clone(&games_arc);
                let tile_art_dir = storage.artwork_dir.clone();
                let tile_base = storage.base_dir.clone();
                let tile_app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                    let disp = tauri::async_runtime::spawn_blocking(display::get_display_modes)
                        .await
                        .unwrap_or_default();
                    let mw = disp.current_width.max(1920);
                    let mh = disp.current_height.max(1080);

                    let tile_games_bg = Arc::clone(&tile_games);
                    let tile_base_bg = tile_base.clone();
                    let tile_app_bg = tile_app.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let mut snapshot =
                            tile_games_bg.lock().map(|g| g.clone()).unwrap_or_default();
                        let rebuilt = artwork::rebuild_all_game_tiles(
                            &mut snapshot,
                            &tile_art_dir,
                            mw,
                            mh,
                            false,
                        );
                        let mut size_updated = 0usize;
                        for g in &mut snapshot {
                            if g.hidden || g.install_size_bytes.unwrap_or(0) > 0 {
                                continue;
                            }
                            if let Some(dir) = uninstaller::resolve_game_install_dir(g) {
                                let sz = uninstaller::compute_dir_size_bytes(&dir);
                                if sz > 0 {
                                    g.install_size_bytes = Some(sz);
                                    size_updated += 1;
                                }
                            }
                        }
                        if rebuilt > 0 || size_updated > 0 {
                            if let Ok(mut lock) = tile_games_bg.lock() {
                                for up in &snapshot {
                                    if let Some(slot) = lock.iter_mut().find(|g| g.id == up.id) {
                                        if up.tile_path.is_some() {
                                            slot.tile_path = up.tile_path.clone();
                                        }
                                        if up.install_size_bytes.is_some() {
                                            slot.install_size_bytes = up.install_size_bytes;
                                        }
                                    }
                                }
                                let st = Storage::new(tile_base_bg);
                                let _ = st.save_games(&lock);
                                let _ = tile_app_bg.emit("games-updated", lock.clone());
                            }
                            logger::info(
                                "artwork",
                                &format!(
                                    "Prepared {} HiDPI tiles ({}x{}) and {} install footprint sizes",
                                    rebuilt, mw, mh, size_updated
                                ),
                            );
                        }
                    })
                    .await;
                });
            }

            // Background static DLL scan for installed games (`DLSS`, `Frame Gen`, `FSR 3`, `XeSS`, `Reflex`, `DirectStorage`, `DX12`/`Vulkan`)
            {
                let tech_games = Arc::clone(&games_arc);
                let tech_base = storage.base_dir.clone();
                let tech_app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    let snapshot: Vec<(String, Option<String>, Option<String>)> = tech_games
                        .lock()
                        .map(|list| {
                            list.iter()
                                .filter(|g| !g.hidden && g.detected_tech.is_empty() && g.graphics_api.is_none())
                                .map(|g| (g.id.clone(), g.executable_path.clone(), g.install_dir.clone()))
                                .collect()
                        })
                        .unwrap_or_default();
                    if snapshot.is_empty() {
                        return;
                    }
                    let scanned = tauri::async_runtime::spawn_blocking(move || {
                        snapshot
                            .into_iter()
                            .map(|(id, exe, dir)| {
                                let res = game_tech::scan_game_folder_tech(exe.as_deref(), dir.as_deref());
                                (id, res)
                            })
                            .collect::<Vec<_>>()
                    })
                    .await
                    .unwrap_or_default();
                    let mut changed = false;
                    if let Ok(mut list) = tech_games.lock() {
                        for (gid, res) in scanned {
                            if res.tech_tags.is_empty() && res.graphics_api.is_none() {
                                continue;
                            }
                            if let Some(slot) = list.iter_mut().find(|g| g.id == gid) {
                                if slot.graphics_api.is_none() && res.graphics_api.is_some() {
                                    slot.graphics_api = res.graphics_api;
                                    changed = true;
                                }
                                if !res.tech_tags.is_empty() {
                                    for tag in res.tech_tags {
                                        if !slot.detected_tech.iter().any(|t| t == &tag) {
                                            slot.detected_tech.push(tag);
                                            changed = true;
                                        }
                                    }
                                }
                            }
                        }
                        if changed {
                            let st = Storage::new(tech_base);
                            let _ = st.save_games(&list);
                            let _ = tech_app.emit("games-updated", list.clone());
                        }
                    }
                });
            }

            // Background backfill of official Steam HD trailers (hls_h264) for any existing library
            // games whose `videos` array was empty prior to Build #49!
            let video_backfill_ids: Vec<String> = games_arc
                .lock()
                .map(|list| {
                    list.iter()
                        .filter(|g| !g.hidden && g.videos.is_empty())
                        .take(18)
                        .map(|g| g.id.clone())
                        .collect()
                })
                .unwrap_or_default();

            if !video_backfill_ids.is_empty() {
                let vb_games = Arc::clone(&games_arc);
                let vb_base = storage.base_dir.clone();
                let vb_app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                    let st = Storage::new(vb_base);
                    let mut any_updated = false;
                    for gid in video_backfill_ids {
                        let target = vb_games
                            .lock()
                            .ok()
                            .and_then(|l| l.iter().find(|g| g.id == gid).cloned());
                        if let Some(game) = target {
                            if !game.videos.is_empty() {
                                continue;
                            }
                            let vids = metadata::fetch_videos_for_game(&game).await;
                            if !vids.is_empty() {
                                if let Ok(mut list) = vb_games.lock() {
                                    if let Some(slot) = list.iter_mut().find(|g| g.id == gid) {
                                        slot.videos = vids;
                                        any_updated = true;
                                    }
                                    let _ = st.save_games(&list);
                                    let _ = vb_app.emit("games-updated", list.clone());
                                }
                            }
                            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                        }
                    }
                    if any_updated {
                        logger::info("metadata", "Backfilled official HD game trailers for existing library games");
                    }
                });
            }

            // Background Hardware Change Detection (e.g. RTX 3070 Ti -> RTX 3080 Ti, CPU/RAM upgrade):
            // Waits 3s so NVML/WMI/DXGI finishes resolving the active GPU name cleanly, then reconciles!
            {
                let hw_hist = Arc::clone(&hardware_history);
                let hw_tel = Arc::clone(&telemetry);
                let hw_base = storage.base_dir.clone();
                let hw_app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    let tel = hw_tel.snapshot();
                    let sys_info = tauri::async_runtime::spawn_blocking(system::get_system_info)
                        .await
                        .ok();
                    if let Some(si) = sys_info {
                        let gpu_name = tel.gpu_name.clone().unwrap_or_default();
                        let gpu_vendor = tel.gpu_vendor.clone().unwrap_or_else(|| "unknown".into());
                        let gpu_vram_gb = tel.gpu_vram_total_mb.unwrap_or(0) as f32 / 1024.0;
                        let ram_gb = si.total_memory_gb as f32;
                        let ev = {
                            if let Ok(mut h) = hw_hist.lock() {
                                let res = storage::reconcile_hardware_profile(
                                    &mut h,
                                    &si.cpu_brand,
                                    &gpu_name,
                                    &gpu_vendor,
                                    gpu_vram_gb,
                                    ram_gb,
                                );
                                let st = Storage::new(hw_base);
                                let _ = st.save_hardware_history(&h);
                                res
                            } else {
                                None
                            }
                        };
                        if let Some(change) = ev {
                            logger::info(
                                "hardware",
                                &format!(
                                    "Hardware change detected! GPU: '{}' -> '{}', CPU: '{}' -> '{}'",
                                    change.previous_gpu, change.new_gpu, change.previous_cpu, change.new_cpu
                                ),
                            );
                            let _ = hw_app.emit("hardware-changed", change);
                        }
                    }
                });
            }

            capture::set_tools_dir(storage.base_dir.join("tools"));
            toast_osd::prewarm(&app.handle());
            let captured_media_list = storage.load_captured_media();
            let trophies_list = storage.load_trophies();
            let vault_records_list = storage.load_vault_records();
            let capture_mgr = Arc::new(CaptureManager::new());
            // DVR starts cleanly when a game window enters gameplay (never recording idle menus!)
            let (init_discord_cfg, init_uname, init_portal_cfg, init_atv_cfg) = settings_arc
                .lock()
                .map(|s| {
                    (
                        s.discord_rpc.clone(),
                        s.user_name.clone(),
                        s.web_portal.clone(),
                        s.apple_tv_stream.clone(),
                    )
                })
                .unwrap_or_default();
            let discord_mgr = Arc::new(DiscordRpcManager::new(init_discord_cfg));
            let web_portal_mgr = Arc::new(web_portal::WebPortalManager::new());
            let live_stream_mgr = Arc::new(live_stream::LiveStreamManager::new());
            let apple_tv_mgr = Arc::new(appletv_stream::AppleTvStreamManager::new(
                storage.base_dir.clone(),
            ));
            if init_portal_cfg.enabled {
                web_portal_mgr.apply_settings(app.handle().clone(), init_portal_cfg);
            }
            if init_atv_cfg.enabled && init_atv_cfg.auto_start {
                let atv_boot = Arc::clone(&apple_tv_mgr);
                let games_boot = games_arc.lock().map(|g| g.clone()).unwrap_or_default();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let _ = atv_boot.start(&init_atv_cfg, &games_boot);
                });
            }
            {
                let rpc = Arc::clone(&discord_mgr);
                let gcount = games_arc.lock().map(|g| g.len()).unwrap_or(0);
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    rpc.set_menu_presence(gcount, &init_uname);
                });
            }
            // Sync initial Windows microphone mute state into DualSense orange Mute LED cleanly!
            {
                let app_mic = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1400));
                    let mic_muted = connectivity::get_system_mic_muted();
                    if let Some(st) = app_mic.try_state::<AppState>() {
                        st.dualsense.send(DualSenseCommand::SetMicMutedLed(mic_muted));
                    }
                });
            }

            app.manage(AppState {
                storage,
                settings: settings_arc,
                games: games_arc,
                bookmarks: Arc::new(Mutex::new(bookmarks)),
                captured_media: Arc::new(Mutex::new(captured_media_list)),
                trophies: Arc::new(Mutex::new(trophies_list)),
                vault_records: Arc::new(Mutex::new(vault_records_list)),
                dualsense,
                transmission,
                launcher: LauncherState::new(),
                telemetry,
                diagnostic_hud,
                network,
                hardware_history,
                capture: capture_mgr,
                discord_rpc: discord_mgr,
                web_portal: web_portal_mgr,
                live_stream: live_stream_mgr,
                apple_tv_stream: apple_tv_mgr,
            });

            // Start lightweight Console Z-Order Guardian so stray OS/background windows cannot
            // appear in front of PrimeStation while in console fullscreen mode!
            launcher::start_console_zorder_guardian(app.handle().clone());

            // Start native Win32 Physical Mouse Watcher (shows cursor immediately on real mouse
            // movement anywhere on screen, auto-hides cleanly in place after 3s of stillness)!
            CURSOR_AUTO_HIDE_SECONDS.store(
                app.state::<AppState>()
                    .settings
                    .lock()
                    .map(|s| s.cursor_auto_hide_seconds.max(1) as u64)
                    .unwrap_or(3),
                std::sync::atomic::Ordering::SeqCst,
            );
            start_physical_mouse_watcher(app.handle().clone());

            // Start Save Vault Auto-Reconnect & Pending Media Upload/Cleanup Worker:
            // Whenever the Save Vault temporarily disconnects, captures fall back locally; the moment
            // connectivity returns, pending local screenshots & replays are uploaded automatically
            // and cleaned up locally (when `delete_local_media_after_upload` is enabled)!
            start_vault_media_sync_worker(app.handle().clone());
            telemetry_ping::start_activity_ping_worker(app.handle().clone());

            // Check for any explicit one-shot `_pending_restore.json` save recovery requests on Save Vault
            {
                let app_pr = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
                    let Some(state) = app_pr.try_state::<AppState>() else { return };
                    let (vault_cfg, profile_folder) = state
                        .settings
                        .lock()
                        .map(|s| {
                            (
                                s.save_vault.clone(),
                                save_vault::profile_folder_name(&s, &s.active_profile_id),
                            )
                        })
                        .unwrap_or_default();
                    let games = state
                        .games
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    let base_dir = state.storage.base_dir.clone();
                    let restored = save_vault::process_pending_vault_restores(
                        &base_dir,
                        &vault_cfg,
                        &games,
                        &profile_folder,
                    )
                    .await;
                    for (title, target_dir, count) in restored {
                        notify_web_portal_event(
                            &app_pr,
                            "Játékmentés sikeresen visszaállítva!",
                            "Game Save Restored Successfully!",
                            &format!("{} ({} fájl → {})", title, count, target_dir),
                            &format!("{} ({} files → {})", title, count, target_dir),
                            "success",
                            "SAVE VAULT",
                        );
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                tauri::WindowEvent::Resized(_) => {
                    let is_fs = window.is_fullscreen().unwrap_or(false);
                    let _ = window.app_handle().emit("window-fullscreen-changed", is_fs);
                }
                tauri::WindowEvent::Focused(true) => {
                    if !PHYSICAL_MOUSE_VISIBLE.load(std::sync::atomic::Ordering::SeqCst) {
                        hide_and_park_cursor_if_controller_mode(window.app_handle());
                    }
                    if let Some(state) = window.try_state::<AppState>() {
                        if !window.is_minimized().unwrap_or(false) {
                            state.launcher.set_user_minimized(false);
                            state.launcher.set_external_handoff(false);
                        }
                        if state.launcher.get_running().is_some() {
                            if !state.launcher.is_overlay_active() {
                                // User is supposed to be in-game: keep PrimeStation behind the game!
                                launcher::set_primestation_topmost(window.app_handle(), false, true);
                            }
                        } else if !dualsense::is_desktop_mouse_active()
                            && window.is_fullscreen().unwrap_or(false)
                            && launcher::is_always_on_top_enabled()
                        {
                            // Re-assert Always-on-Top when returning focus to console fullscreen (if enabled)!
                            launcher::set_primestation_topmost(window.app_handle(), true, false);
                        }
                    }
                }
                tauri::WindowEvent::CloseRequested { .. } => {
                    // When the user closes PrimeStation from Windows (Alt+F4, Taskbar close, Window X),
                    // ALWAYS guarantee full immediate termination with ZERO zombie background process!
                    logger::info("app", "Main window CloseRequested from OS — terminating PrimeStation");
                    let app_handle = window.app_handle().clone();
                    let _ = browser::close(&app_handle);
                    overlay_hud::set_cursor_overlay(false);
                    dualsense::unpark_desktop_cursor_if_parked();
                    let _ = window.set_cursor_visible(true);
                    let _ = window.set_always_on_top(false);
                    let _ = window.hide();
                    if let Some(state) = window.try_state::<AppState>() {
                        persist_critical_state_and_saves_sync(&state);
                        state.capture.stop_replay_buffer();
                        state.web_portal.stop();
                        if let Ok(s) = state.settings.lock() {
                            if s.true_console_boot.enabled
                                && s.true_console_boot.auto_launch_explorer_on_exit
                            {
                                let _ = true_console_boot::launch_windows_desktop();
                            }
                        }
                        launcher::cleanup_on_app_exit(&state.launcher);
                        state.dualsense.send(DualSenseCommand::SetGameTranslation {
                            mode: "none".to_string(),
                            rumble_passthrough: false,
                            game_title: String::new(),
                        });
                        state.transmission.shutdown_daemon();
                    }
                    std::thread::spawn(|| {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        std::process::exit(0);
                    });
                    app_handle.exit(0);
                }
                tauri::WindowEvent::Destroyed => {
                    logger::info("app", "Main window Destroyed — ensuring daemon shutdown");
                    if let Some(state) = window.try_state::<AppState>() {
                        state.capture.stop_replay_buffer();
                        state.telemetry.persist_lifetime_stats_now(&state.storage.base_dir);
                        state.dualsense.send(DualSenseCommand::SetGameTranslation {
                            mode: "none".to_string(),
                            rumble_passthrough: false,
                            game_title: String::new(),
                        });
                        state.transmission.shutdown_daemon();
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            set_fullscreen,
            is_fullscreen_cmd,
            set_cursor_visible_cmd,
            set_forced_mouse_mode_cmd,
            restart_as_admin_cmd,
            install_cpu_sensor_driver_cmd,
            get_dualsense_accessories_status_cmd,
            install_or_launch_dualsense_accessories_cmd,
            get_virtual_driver_status_cmd,
            install_vigembus_driver_cmd,
            check_driver_updates_cmd,
            install_driver_update_cmd,
            minimize_app,
            return_to_running_game,
            exit_app,
            get_games,
            clear_all_games,
            scan_library,
            add_game_executable,
            refresh_game_metadata,
            search_game_metadata_cmd,
            apply_game_metadata_match_cmd,
            set_game_artwork_file,
            update_game,
            remove_game,
            exclude_game,
            restore_excluded_game,
            launch_game_cmd,
            cancel_game_launch_cmd,
            stop_running_game_cmd,
            respond_game_error_dialog_cmd,
            execute_game_repair_cmd,
            set_in_game_overlay_active,
            get_running_game,
            get_controller_status,
            set_dualsense_lightbar,
            trigger_dualsense_haptic,
            transmission_get_state,
            transmission_start_daemon,
            transmission_apply_settings,
            transmission_move_queue,
            mount_iso_cmd,
            unmount_iso_cmd,
            launch_iso_installer_cmd,
            stop_running_installer_cmd,
            transmission_add_magnet,
            transmission_inspect_torrent_file,
            transmission_add_file,
            transmission_control,
            transmission_set_options,
            browser_open,
            get_saved_browser_logins_cmd,
            save_browser_credential_cmd,
            delete_saved_browser_login_cmd,
            browser_set_bounds,
            browser_set_visible,
            browser_set_zoom,
            browser_go_back,
            browser_go_forward,
            browser_reload,
            browser_close,
            browser_controller_action,
            get_bookmarks,
            save_bookmarks,
            fetch_dynamic_wallpapers_cmd,
            apply_dynamic_wallpaper_cmd,
            get_cached_favicon_cmd,
            get_news_portals_cmd,
            get_gaming_news_cmd,
            get_game_trailers_cmd,
            ensure_game_videos_cmd,
            get_hardware_history_cmd,
            dismiss_hardware_change_cmd,
            get_system_info_cmd,
            get_telemetry_cmd,
            get_telemetry_history_cmd,
            get_running_processes_cmd,
            kill_process_cmd,
            get_network_status_cmd,
            scan_wifi_cmd,
            connect_wifi_cmd,
            disconnect_wifi_cmd,
            get_bluetooth_state_cmd,
            bluetooth_discover_cmd,
            bluetooth_pair_cmd,
            bluetooth_disconnect_cmd,
            bluetooth_remove_cmd,
            get_system_audio_cmd,
            set_system_volume_cmd,
            set_system_muted_cmd,
            set_default_audio_output_cmd,
            toggle_system_mic_mute_cmd,
            get_web_portal_status_cmd,
            get_appletv_stream_status_cmd,
            install_appletv_stream_engine_cmd,
            start_appletv_stream_cmd,
            stop_appletv_stream_cmd,
            pair_appletv_pin_cmd,
            unpair_appletv_client_cmd,
            set_controller_speaker_volume_cmd,
            get_display_modes_cmd,
            apply_display_mode_cmd,
            revert_display_mode_cmd,
            save_game_tile_crop_cmd,
            list_game_exe_candidates_cmd,
            set_game_executable_cmd,
            rebuild_game_tiles_cmd,
            inspect_game_uninstall_cmd,
            uninstall_game_cmd,
            open_os_settings_cmd,
            system_power_cmd,
            get_diagnostic_logs_cmd,
            clear_diagnostic_logs_cmd,
            open_log_folder_cmd,
            log_frontend_event_cmd,
            list_directory_cmd,
            create_directory_cmd,
            reveal_path_cmd,
            open_external_url_cmd,
            get_capture_status_cmd,
            get_latest_osd_toast_cmd,
            capture_screenshot_cmd,
            save_instant_replay_cmd,
            install_ffmpeg_cmd,
            google_drive_signin_cmd,
            install_google_drive_cmd,
            list_captured_media_cmd,
            refresh_vault_media_cmd,
            resolve_captured_media_path_cmd,
            delete_captured_media_cmd,
            get_game_trophies_cmd,
            list_all_trophies_cmd,
            fetch_game_hltb_cmd,
            test_save_vault_cmd,
            backup_primestation_vault_cmd,
            backup_game_saves_vault_cmd,
            backup_all_game_saves_vault_cmd,
            check_vault_sync_status_cmd,
            get_vault_connection_health_cmd,
            set_local_vault_dir_cmd,
            restore_primestation_vault_cmd,
            restore_game_saves_vault_cmd,
            get_game_save_status_cmd,
            list_saved_game_backups_cmd,
            list_system_backups_cmd,
            restore_profile_pool_save_cmd,
            restore_safety_save_cmd,
            set_game_custom_save_dir_cmd,
            list_profile_saves_status_cmd,
            backup_active_profile_on_logout_cmd,
            switch_profile_with_sync_cmd,
            list_vault_records_cmd,
            get_true_console_boot_cmd,
            set_true_console_boot_cmd,
            exit_to_windows_desktop_cmd,
            check_for_updates,
            install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PrimeStation");
}
