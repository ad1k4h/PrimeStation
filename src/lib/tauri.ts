import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  BluetoothDevice,
  BluetoothState,
  BrowserBookmark,
  ControllerStatus,
  DiagnosticLogsInfo,
  DisplayModeSnapshot,
  DisplaySettingsInfo,
  DriverUpdateItem,
  FsEntry,
  Game,
  GameUninstallInfo,
  GameUninstallResult,
  HardwareTelemetry,
  IsoMountInfo,
  MetadataCandidate,
  NetworkStatus,
  NewsArticle,
  NewsPortalInfo,
  OnlineWallpaper,
  ProcessUsageItem,
  RunningGameInfo,
  SavedBrowserLoginInfo,
  ScanSummary,
  SystemAudioState,
  SystemInfo,
  TelemetryHistoryPoint,
  TorrentInspectInfo,
  TransmissionState,
  UpdateInfo,
  VirtualControllerDriverStatus,
  WifiNetwork,
} from "../types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function resolveAssetUrl(localPath: string | null | undefined): string | null {
  if (!localPath) return null;
  if (localPath.startsWith("http://") || localPath.startsWith("https://") || localPath.startsWith("data:")) {
    return localPath;
  }
  if (isTauriRuntime()) {
    return convertFileSrc(localPath);
  }
  return localPath;
}

export async function safeListen<T>(
  event: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<T>(event, (e) => handler(e.payload));
}

export const api = {
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<AppSettings>("save_settings", { settings }),
  setFullscreen: (fullscreen: boolean) => invoke<void>("set_fullscreen", { fullscreen }),
  isFullscreen: () => invoke<boolean>("is_fullscreen_cmd"),
  setCursorVisible: (visible: boolean, park?: boolean) =>
    invoke<void>("set_cursor_visible_cmd", { visible, park: park ?? null }),
  setForcedMouseMode: (active: boolean) => invoke<void>("set_forced_mouse_mode_cmd", { active }),
  restartAsAdmin: () => invoke<void>("restart_as_admin_cmd"),
  installCpuSensorDriver: () =>
    invoke<{ installed: boolean; needsAdminRelaunch: boolean; message: string }>(
      "install_cpu_sensor_driver_cmd",
    ),
  getDualSenseAccessoriesStatus: () =>
    invoke<{ installed: boolean; exePath: string | null }>("get_dualsense_accessories_status_cmd"),
  installOrLaunchDualSenseAccessories: (forceReinstall = false) =>
    invoke<string>("install_or_launch_dualsense_accessories_cmd", { forceReinstall }),
  getVirtualDriverStatus: () =>
    invoke<VirtualControllerDriverStatus>("get_virtual_driver_status_cmd"),
  installVigembusDriver: (downloadUrl?: string | null, forceUpdate = false) =>
    invoke<string>("install_vigembus_driver_cmd", {
      downloadUrl: downloadUrl ?? null,
      forceUpdate,
    }),
  checkDriverUpdates: () => invoke<DriverUpdateItem[]>("check_driver_updates_cmd"),
  installDriverUpdate: (
    driverId: string,
    downloadUrl?: string | null,
    forceReinstall = false,
  ) =>
    invoke<string>("install_driver_update_cmd", {
      driverId,
      downloadUrl: downloadUrl ?? null,
      forceReinstall,
    }),
  minimizeApp: () => invoke<void>("minimize_app"),
  returnToRunningGame: () => invoke<void>("return_to_running_game"),
  exitApp: () => invoke<void>("exit_app"),

  getGames: () => invoke<Game[]>("get_games"),
  clearAllGames: () => invoke<void>("clear_all_games"),
  scanLibrary: () => invoke<ScanSummary>("scan_library"),
  addGameExecutable: (exePath: string, customTitle?: string) =>
    invoke<Game>("add_game_executable", { exePath, customTitle: customTitle || null }),
  refreshGameMetadata: (gameId: string, overrideQuery?: string) =>
    invoke<Game>("refresh_game_metadata", { gameId, overrideQuery: overrideQuery || null }),
  searchGameMetadata: (query: string) =>
    invoke<MetadataCandidate[]>("search_game_metadata_cmd", { query }),
  applyGameMetadataMatch: (gameId: string, candidate: MetadataCandidate) =>
    invoke<Game>("apply_game_metadata_match_cmd", { gameId, candidate }),
  setGameArtworkFile: (gameId: string, slot: "cover" | "hero" | "logo", sourcePath: string) =>
    invoke<Game>("set_game_artwork_file", { gameId, slot, sourcePath }),
  updateGame: (game: Game) => invoke<Game>("update_game", { game }),
  removeGame: (gameId: string) => invoke<void>("remove_game", { gameId }),
  excludeGame: (gameId: string) => invoke<AppSettings>("exclude_game", { gameId }),
  restoreExcludedGame: (excludedId: string) =>
    invoke<AppSettings>("restore_excluded_game", { excludedId }),
  launchGame: (gameId: string) => invoke<RunningGameInfo>("launch_game_cmd", { gameId }),
  cancelGameLaunch: () => invoke<void>("cancel_game_launch_cmd"),
  stopRunningGame: () => invoke<void>("stop_running_game_cmd"),
  respondGameErrorDialog: (hwnd: number, ctrlId: number, keepModal = false) =>
    invoke<void>("respond_game_error_dialog_cmd", { hwnd, ctrlId, keepModal }),
  executeGameRepair: (kind: string, payload?: string | null, targetPath?: string | null) =>
    invoke<import("../types").GameRepairResult>("execute_game_repair_cmd", {
      kind,
      payload: payload ?? null,
      targetPath: targetPath ?? null,
    }),
  setInGameOverlayActive: (active: boolean) =>
    invoke<void>("set_in_game_overlay_active", { active }),
  getRunningGame: () => invoke<RunningGameInfo | null>("get_running_game"),

  getControllerStatus: () => invoke<ControllerStatus>("get_controller_status"),
  setDualSenseLightbar: (hexColor: string) =>
    invoke<void>("set_dualsense_lightbar", { hexColor }),
  triggerDualSenseHaptic: (left: number, right: number, durationMs: number) =>
    invoke<void>("trigger_dualsense_haptic", { left, right, durationMs }),

  transmissionGetState: () => invoke<TransmissionState>("transmission_get_state"),
  transmissionStartDaemon: () => invoke<boolean>("transmission_start_daemon"),
  transmissionApplySettings: () => invoke<void>("transmission_apply_settings"),
  transmissionMoveQueue: (hash: string, direction: "up" | "down" | "top" | "bottom") =>
    invoke<void>("transmission_move_queue", { hash, direction }),
  mountIso: (isoPath: string) => invoke<IsoMountInfo>("mount_iso_cmd", { isoPath }),
  unmountIso: (isoPath: string) => invoke<void>("unmount_iso_cmd", { isoPath }),
  launchIsoInstaller: (installerPath: string, isoPath: string) =>
    invoke<void>("launch_iso_installer_cmd", { installerPath, isoPath }),
  stopRunningInstaller: () => invoke<void>("stop_running_installer_cmd"),
  transmissionAddMagnet: (magnet: string, downloadDir?: string) =>
    invoke<void>("transmission_add_magnet", { magnet, downloadDir: downloadDir || null }),
  transmissionInspectTorrentFile: (filePath: string) =>
    invoke<TorrentInspectInfo>("transmission_inspect_torrent_file", { filePath }),
  transmissionAddFile: (filePath: string, downloadDir?: string, onlyFiles?: number[]) =>
    invoke<void>("transmission_add_file", {
      filePath,
      downloadDir: downloadDir || null,
      onlyFiles: onlyFiles && onlyFiles.length > 0 ? onlyFiles : null,
    }),
  transmissionControl: (id: number, action: string, deleteLocalData = false) =>
    invoke<void>("transmission_control", { id, action, deleteLocalData }),
  transmissionSetOptions: (altSpeedEnabled?: boolean, downloadDir?: string) =>
    invoke<void>("transmission_set_options", {
      altSpeedEnabled: altSpeedEnabled ?? null,
      downloadDir: downloadDir ?? null,
    }),

  browserOpen: (url: string, x: number, y: number, width: number, height: number) =>
    invoke<string>("browser_open", { url, x, y, width, height }),
  getSavedBrowserLogins: () => invoke<SavedBrowserLoginInfo[]>("get_saved_browser_logins_cmd"),
  saveBrowserCredential: (host: string, username: string, password: string) =>
    invoke<void>("save_browser_credential_cmd", { host, username, password }),
  deleteSavedBrowserLogin: (host: string) =>
    invoke<void>("delete_saved_browser_login_cmd", { host }),
  browserSetBounds: (x: number, y: number, width: number, height: number) =>
    invoke<void>("browser_set_bounds", { x, y, width, height }),
  browserSetVisible: (visible: boolean) => invoke<void>("browser_set_visible", { visible }),
  browserSetZoom: (factor: number) => invoke<void>("browser_set_zoom", { factor }),
  browserGoBack: () => invoke<void>("browser_go_back"),
  browserGoForward: () => invoke<void>("browser_go_forward"),
  browserReload: () => invoke<void>("browser_reload"),
  browserClose: () => invoke<void>("browser_close"),
  browserControllerAction: (action: string, dx = 0, dy = 0, text?: string) =>
    invoke<void>("browser_controller_action", { action, dx, dy, text: text ?? null }),

  getBookmarks: () => invoke<BrowserBookmark[]>("get_bookmarks"),
  saveBookmarks: (bookmarks: BrowserBookmark[]) =>
    invoke<BrowserBookmark[]>("save_bookmarks", { bookmarks }),

  fetchDynamicWallpapers: (
    category: string,
    page = 1,
    force = false,
    minWidth?: number,
    minHeight?: number,
    matchResolution?: boolean,
  ) =>
    invoke<OnlineWallpaper[]>("fetch_dynamic_wallpapers_cmd", {
      category,
      page,
      force,
      minWidth: minWidth ?? null,
      minHeight: minHeight ?? null,
      matchResolution: matchResolution ?? null,
    }),
  applyDynamicWallpaper: (wallpaperId: string, fullUrl: string) =>
    invoke<string>("apply_dynamic_wallpaper_cmd", { wallpaperId, fullUrl }),
  getCachedFavicon: (url: string) => invoke<string | null>("get_cached_favicon_cmd", { url }),

  getNewsPortals: () => invoke<NewsPortalInfo[]>("get_news_portals_cmd"),
  getGamingNews: (language: string) => invoke<NewsArticle[]>("get_gaming_news_cmd", { language }),
  getGameTrailers: () =>
    invoke<import("../types").GameTrailerItem[]>("get_game_trailers_cmd"),
  ensureGameVideos: (gameId: string) =>
    invoke<import("../types").GameVideo[]>("ensure_game_videos_cmd", { gameId }),
  getHardwareHistory: () =>
    invoke<import("../types").HardwareProfileHistory>("get_hardware_history_cmd"),
  dismissHardwareChange: () =>
    invoke<import("../types").HardwareProfileHistory>("dismiss_hardware_change_cmd"),
  getSystemInfo: () => invoke<SystemInfo>("get_system_info_cmd"),
  getTelemetry: () => invoke<HardwareTelemetry>("get_telemetry_cmd"),
  getTelemetryHistory: () => invoke<TelemetryHistoryPoint[]>("get_telemetry_history_cmd"),
  getRunningProcesses: (sortBy: "cpu" | "gpu" | "vram" | "ram" = "cpu") =>
    invoke<ProcessUsageItem[]>("get_running_processes_cmd", { sortBy }),
  killProcess: (pid: number) => invoke<string>("kill_process_cmd", { pid }),
  getNetworkStatus: () => invoke<NetworkStatus>("get_network_status_cmd"),
  scanWifi: () => invoke<WifiNetwork[]>("scan_wifi_cmd"),
  connectWifi: (ssid: string, password: string) =>
    invoke<void>("connect_wifi_cmd", { ssid, password }),
  disconnectWifi: () => invoke<void>("disconnect_wifi_cmd"),
  getBluetoothState: () => invoke<BluetoothState>("get_bluetooth_state_cmd"),
  bluetoothDiscover: () => invoke<BluetoothDevice[]>("bluetooth_discover_cmd"),
  bluetoothPair: (deviceId: string, macAddress?: string | null, pin?: string | null) =>
    invoke<void>("bluetooth_pair_cmd", {
      deviceId,
      macAddress: macAddress ?? null,
      pin: pin ?? null,
    }),
  bluetoothDisconnect: (deviceId: string, macAddress?: string | null) =>
    invoke<void>("bluetooth_disconnect_cmd", { deviceId, macAddress: macAddress ?? null }),
  bluetoothRemove: (deviceId: string, macAddress?: string | null) =>
    invoke<void>("bluetooth_remove_cmd", { deviceId, macAddress: macAddress ?? null }),
  getSystemAudio: () => invoke<SystemAudioState>("get_system_audio_cmd"),
  setSystemVolume: (percent: number) => invoke<void>("set_system_volume_cmd", { percent }),
  setSystemMuted: (muted: boolean) => invoke<void>("set_system_muted_cmd", { muted }),
  setDefaultAudioOutput: (deviceId: string) =>
    invoke<SystemAudioState>("set_default_audio_output_cmd", { deviceId }),
  toggleSystemMicMute: () => invoke<boolean>("toggle_system_mic_mute_cmd"),
  getWebPortalStatus: () =>
    invoke<import("../types").WebPortalStatus>("get_web_portal_status_cmd"),
  getAppleTvStreamStatus: () =>
    invoke<import("../types").AppleTvStreamStatus>("get_appletv_stream_status_cmd"),
  installAppleTvStreamEngine: () =>
    invoke<string>("install_appletv_stream_engine_cmd"),
  startAppleTvStream: () =>
    invoke<import("../types").AppleTvStreamStatus>("start_appletv_stream_cmd"),
  stopAppleTvStream: () =>
    invoke<import("../types").AppleTvStreamStatus>("stop_appletv_stream_cmd"),
  pairAppleTvPin: (pin: string, deviceName?: string) =>
    invoke<import("../types").AppleTvStreamStatus>("pair_appletv_pin_cmd", {
      pin,
      deviceName: deviceName || "Apple TV",
    }),
  unpairAppleTvClient: (uuid: string) =>
    invoke<import("../types").AppleTvStreamStatus>("unpair_appletv_client_cmd", { uuid }),
  setControllerSpeakerVolume: (volume: number, playTest = false) =>
    invoke<void>("set_controller_speaker_volume_cmd", { volume, playTest }),
  getDisplayModes: () => invoke<DisplaySettingsInfo>("get_display_modes_cmd"),
  applyDisplayMode: (width: number, height: number, refreshHz: number) =>
    invoke<DisplayModeSnapshot>("apply_display_mode_cmd", { width, height, refreshHz }),
  revertDisplayMode: (width: number, height: number, refreshHz: number) =>
    invoke<void>("revert_display_mode_cmd", { width, height, refreshHz }),
  listGameExeCandidates: (gameId: string) =>
    invoke<import("../types").ExeCandidate[]>("list_game_exe_candidates_cmd", { gameId }),
  setGameExecutable: (gameId: string, exePath: string | null) =>
    invoke<Game>("set_game_executable_cmd", { gameId, exePath }),
  saveGameTileCrop: (
    gameId: string,
    crop: import("../types").TileCrop | null,
    monitorWidth?: number,
    monitorHeight?: number,
  ) =>
    invoke<Game>("save_game_tile_crop_cmd", {
      gameId,
      crop,
      monitorWidth: monitorWidth ?? null,
      monitorHeight: monitorHeight ?? null,
    }),
  rebuildGameTiles: (monitorWidth: number, monitorHeight: number, force = false) =>
    invoke<number>("rebuild_game_tiles_cmd", { monitorWidth, monitorHeight, force }),
  inspectGameUninstall: (gameId: string) =>
    invoke<GameUninstallInfo>("inspect_game_uninstall_cmd", { gameId }),
  uninstallGame: (gameId: string, mode: "native" | "delete_folder") =>
    invoke<GameUninstallResult>("uninstall_game_cmd", { gameId, mode }),
  openOsSettings: (pane: "wifi" | "network" | "bluetooth" | "bluetooth_pair" | "sound") =>
    invoke<void>("open_os_settings_cmd", { pane }),
  systemPower: (action: "sleep" | "standby" | "hibernate" | "restart" | "shutdown") =>
    invoke<void>("system_power_cmd", { action }),
  getDiagnosticLogs: (maxLines = 120) =>
    invoke<DiagnosticLogsInfo>("get_diagnostic_logs_cmd", { maxLines }),
  clearDiagnosticLogs: () => invoke<void>("clear_diagnostic_logs_cmd"),
  openLogFolder: () => invoke<void>("open_log_folder_cmd"),
  logFrontendEvent: (level: "INFO" | "WARN" | "ERROR", target: string, message: string) =>
    invoke<void>("log_frontend_event_cmd", { level, target, message }),
  listDirectory: (path?: string, extensionFilter?: string) =>
    invoke<[string, FsEntry[]]>("list_directory_cmd", {
      path: path || null,
      extensionFilter: extensionFilter || null,
    }),
  createDirectory: (parentPath: string, folderName: string) =>
    invoke<string>("create_directory_cmd", { parentPath, folderName }),
  revealPath: (path: string) => invoke<void>("reveal_path_cmd", { path }),
  openExternalUrl: (url: string) => invoke<void>("open_external_url_cmd", { url }),

  // Screenshot & Instant Replay Capture + Media Gallery
  getCaptureStatus: () =>
    invoke<import("../types").CaptureStatusInfo>("get_capture_status_cmd"),
  captureScreenshot: (gameId?: string | null, gameTitle?: string | null) =>
    invoke<import("../types").CapturedMediaItem>("capture_screenshot_cmd", {
      gameId: gameId ?? null,
      gameTitle: gameTitle ?? null,
    }),
  saveInstantReplay: (gameId?: string | null, gameTitle?: string | null) =>
    invoke<import("../types").CapturedMediaItem>("save_instant_replay_cmd", {
      gameId: gameId ?? null,
      gameTitle: gameTitle ?? null,
    }),
  installFfmpeg: () => invoke<string>("install_ffmpeg_cmd"),
  googleDriveSignIn: () => invoke<AppSettings>("google_drive_signin_cmd"),
  installGoogleDrive: () => invoke<string>("install_google_drive_cmd"),
  listCapturedMedia: (gameId?: string | null) =>
    invoke<import("../types").CapturedMediaItem[]>("list_captured_media_cmd", {
      gameId: gameId ?? null,
    }),
  refreshVaultMedia: (gameId?: string | null) =>
    invoke<{
      items: import("../types").CapturedMediaItem[];
      vaultEnabled: boolean;
      vaultOnline: boolean;
    }>("refresh_vault_media_cmd", {
      gameId: gameId ?? null,
    }),
  resolveCapturedMediaPath: (mediaId: string) =>
    invoke<string>("resolve_captured_media_path_cmd", { mediaId }),
  deleteCapturedMedia: (mediaId: string) =>
    invoke<void>("delete_captured_media_cmd", { mediaId }),

  // Local Trophies & HowLongToBeat
  getGameTrophies: (gameId: string) =>
    invoke<import("../types").GameTrophyProgress | null>("get_game_trophies_cmd", { gameId }),
  listAllTrophies: () =>
    invoke<import("../types").GameTrophyProgress[]>("list_all_trophies_cmd"),
  fetchGameHltb: (gameId: string, force = false) =>
    invoke<import("../types").HowLongToBeatInfo | null>("fetch_game_hltb_cmd", {
      gameId,
      force,
    }),

  // Save Vault (Samba / FTP / Google Drive)
  testSaveVault: (vault: import("../types").SaveVaultSettings) =>
    invoke<string>("test_save_vault_cmd", { vault }),
  backupPrimeStationVault: () =>
    invoke<import("../types").SaveBackupRecord>("backup_primestation_vault_cmd"),
  backupGameSavesVault: (gameId: string) =>
    invoke<import("../types").SaveBackupRecord>("backup_game_saves_vault_cmd", { gameId }),
  backupAllGameSavesVault: () =>
    invoke<import("../types").SaveBackupRecord[]>("backup_all_game_saves_vault_cmd"),
  checkVaultSyncStatus: () =>
    invoke<import("../types").VaultSyncStatus>("check_vault_sync_status_cmd"),
  getVaultConnectionHealth: () =>
    invoke<import("../types").VaultConnectionHealth>("get_vault_connection_health_cmd"),
  setLocalVaultDir: (newDir: string, migrateExisting = true) =>
    invoke<{ path: string; migratedFiles: number }>("set_local_vault_dir_cmd", {
      newDir,
      migrateExisting,
    }),
  restorePrimeStationVault: () =>
    invoke<AppSettings>("restore_primestation_vault_cmd"),
  restoreGameSavesVault: (gameId: string) =>
    invoke<string>("restore_game_saves_vault_cmd", { gameId }),
  getGameSaveStatus: (gameId: string) =>
    invoke<import("../types").GameSaveLocationInfo>("get_game_save_status_cmd", { gameId }),
  listSavedGameBackups: () =>
    invoke<import("../types").SavedGameBackupEntry[]>("list_saved_game_backups_cmd"),
  listSystemBackups: () =>
    invoke<import("../types").SystemBackupEntry[]>("list_system_backups_cmd"),
  restoreProfilePoolSave: (gameId: string) =>
    invoke<string>("restore_profile_pool_save_cmd", { gameId }),
  restoreSafetySave: (gameId: string) =>
    invoke<string>("restore_safety_save_cmd", { gameId }),
  setGameCustomSaveDir: (gameId: string, saveDir: string | null) =>
    invoke<Game>("set_game_custom_save_dir_cmd", { gameId, saveDir }),
  listProfileSavesStatus: () =>
    invoke<import("../types").GameSaveLocationInfo[]>("list_profile_saves_status_cmd"),
  backupActiveProfileOnLogout: () =>
    invoke<import("../types").ProfileSwitchSyncResult>("backup_active_profile_on_logout_cmd"),
  switchProfileWithSync: (targetProfileId: string) =>
    invoke<import("../types").ProfileSwitchSyncResult>("switch_profile_with_sync_cmd", {
      targetProfileId,
    }),
  listVaultRecords: () =>
    invoke<import("../types").SaveBackupRecord[]>("list_vault_records_cmd"),

  // True Console Boot (Windows Shell Replacement)
  getTrueConsoleBoot: () => invoke<boolean>("get_true_console_boot_cmd"),
  setTrueConsoleBoot: (enabled: boolean) =>
    invoke<boolean>("set_true_console_boot_cmd", { enabled }),
  exitToWindowsDesktop: () => invoke<void>("exit_to_windows_desktop_cmd"),

  checkForUpdates: () => invoke<UpdateInfo>("check_for_updates"),
  installUpdate: (downloadUrl: string, assetName: string) =>
    invoke<string>("install_update", { downloadUrl, assetName }),
};
