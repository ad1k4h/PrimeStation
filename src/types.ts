export type GameSource =
  | "steam"
  | "epic"
  | "gog"
  | "xbox"
  | "ubisoft"
  | "ea"
  | "standalone";

export interface GameVideo {
  title: string;
  thumbnail: string;
  url: string;
}

export interface GameHardwarePerf {
  profileId: string;
  cpuName: string;
  gpuName: string;
  sessions: number;
  totalSeconds: number;
  avgFps: number;
  low1Fps: number;
  low01Fps: number;
  maxFps?: number | null;
  avgFrametimeMs?: number | null;
  p99FrametimeMs?: number | null;
  smoothnessScore?: number | null;
  fpsBuckets?: number[];
  avgGpuTempC?: number | null;
  maxGpuTempC?: number | null;
  avgCpuTempC?: number | null;
  maxCpuTempC?: number | null;
  avgGpuUsagePct?: number | null;
  avgCpuUsagePct?: number | null;
  peakVramMb?: number | null;
  avgGpuPowerW?: number | null;
  graphicsApi?: string | null;
  detectedTech?: string[];
  updatedAt: string;
}

export interface HardwareProfile {
  id: string;
  cpuName: string;
  gpuName: string;
  gpuVendor: string;
  gpuVramGb: number;
  ramGb: number;
  firstSeenAt: string;
  lastSeenAt: string;
}

export interface HardwareChangeEvent {
  id: string;
  detectedAt: string;
  cpuChanged: boolean;
  gpuChanged: boolean;
  ramChanged: boolean;
  previousCpu: string;
  newCpu: string;
  previousGpu: string;
  newGpu: string;
  previousGpuVendor: string;
  newGpuVendor: string;
  previousRamGb: number;
  newRamGb: number;
  previousProfileId: string;
  newProfileId: string;
  dismissed: boolean;
}

export interface HardwareProfileHistory {
  currentProfile: HardwareProfile | null;
  previousProfiles: HardwareProfile[];
  latestChange: HardwareChangeEvent | null;
}

export type GameControllerSupport = "both" | "xbox" | "playstation";

export interface VirtualControllerDriverStatus {
  installed: boolean;
  supported: boolean;
  activeMode: "none" | "ps_to_xbox" | "xbox_to_ps" | string;
  targetName: string | null;
}

export interface ControllerHoldProgressPayload {
  active: boolean;
  kind: "mouse_mode" | "takeover" | string;
  title: string;
  subtitle: string;
  percent: number;
}

export interface DriverUpdateItem {
  id: string;
  name: string;
  category: "gpu" | "controller" | "sensor" | string;
  vendor: string;
  installed: boolean;
  installedVersion: string | null;
  latestVersion: string | null;
  updateAvailable: boolean;
  releaseDate: string | null;
  downloadUrl: string | null;
  infoUrl: string | null;
  installKind: "vigembus" | "pawnio" | "ps_accessories" | "direct_exe" | "open_url" | "xbox_app" | string;
  summaryEn: string;
  summaryHu: string;
}

export interface TileCrop {
  offsetX: number;
  offsetY: number;
  zoom: number;
  source: "cover" | "hero" | string;
}

export interface Game {
  id: string;
  title: string;
  sortTitle: string;
  source: GameSource;
  externalId: string | null;
  executablePath: string | null;
  installDir: string | null;
  launchUri: string | null;
  launchArgs: string;
  runAsAdmin: boolean;
  coverPath: string | null;
  heroPath: string | null;
  logoPath: string | null;
  tilePath?: string | null;
  tileCrop?: TileCrop | null;
  installSizeBytes?: number | null;
  screenshots: string[];
  videos: GameVideo[];
  descriptionEn: string;
  descriptionHu: string;
  shortDescriptionEn: string;
  shortDescriptionHu: string;
  developer: string;
  publisher: string;
  releaseDate: string;
  genres: string[];
  metacritic: number | null;
  accentColor: string;
  playtimeMinutes: number;
  lastPlayed: string | null;
  addedAt: string;
  favorite: boolean;
  hidden: boolean;
  metadataFetched: boolean;
  metadataUncertain?: boolean;
  controllerSupport?: GameControllerSupport;
  perfHistory?: GameHardwarePerf[];
  detectedTech?: string[];
  graphicsApi?: string | null;
  exeCandidates?: string[];
  exeUncertain?: boolean;
  exeConfirmed?: boolean;
  hltb?: HowLongToBeatInfo | null;
  customSaveDir?: string | null;
}

export interface GameSaveLocationInfo {
  gameId: string;
  gameTitle: string;
  detectedDir: string | null;
  isCustom: boolean;
  hasLocalPool: boolean;
  localPoolUpdatedAt: string | null;
  localPoolSizeBytes: number;
  liveFileCount: number;
  hasSafetyBackup?: boolean;
}

export interface SavedGameBackupEntry {
  id: string;
  gameId: string;
  gameTitle: string;
  profileId: string;
  storageKind: "local" | "vault" | "safety" | string;
  backend: string;
  updatedAt: string;
  sizeBytes: number;
  fileCount: number;
  sourceDir?: string | null;
  backupPath: string;
  sampleFiles: string[];
  coverPath?: string | null;
}

export interface SystemBackupEntry {
  id: string;
  title: string;
  profileId: string;
  storageKind: "local" | "vault" | string;
  backend: string;
  updatedAt: string;
  sizeBytes: number;
  fileCount: number;
  backupPath: string;
  includedFiles: string[];
  contentHash?: string | null;
}

export interface ProfileSyncProgressEvent {
  active: boolean;
  phase: "logout" | "backup" | "restore" | "vault_check" | "done" | string;
  profileName: string;
  targetProfileName?: string | null;
  currentGame?: string | null;
  done: number;
  total: number;
}

export interface ProfileSwitchSyncResult {
  activeProfileId: string;
  backedUpCount: number;
  restoredCount: number;
  vaultMirroredCount: number;
  vaultConflicts: GameVaultSyncStatus[];
}

export interface HowLongToBeatInfo {
  mainHours?: number | null;
  mainExtraHours?: number | null;
  completionistHours?: number | null;
  matchedName: string;
  sourceUrl?: string | null;
  fetchedAt: string;
}

export interface CaptureSettings {
  screenshotEnabled: boolean;
  screenshotResolution?: "native" | "1080p" | "1440p" | string;
  screenshotFormat?: "png" | "jpg" | "bmp" | string;
  screenshotJpgQuality?: number;
  instantReplayEnabled: boolean;
  replayDurationSecs: number;
  replayQuality:
    | "native"
    | "1080p30"
    | "1080p60"
    | "1080p120"
    | "1440p30"
    | "1440p60"
    | "1440p120"
    | "2160p30"
    | "2160p60"
    | "2160p120"
    | "4k60"
    | string;
  replayBitrateMbps?: number;
  replayCacheMode?: "disk" | "ram" | string;
  replayCacheMaxMb?: number;
  replayEncoder: "auto" | "nvenc" | "amf" | "qsv" | "cpu" | string;
  replayCodec?: "h264" | "hevc" | "av1" | string;
  replayPreset?: string;
  replayTune?: string;
  replayRateControl?: "vbr" | "cbr" | "cqp" | string;
  replayKeyframeSec?: number;
  replayCpuThreads?: number;
  replayAudioEnabled?: boolean;
  replayAudioBitrateKbps?: number;
  mediaDir: string;
}

export interface VaultDiffItem {
  kind: "config" | "game_save" | string;
  id: string;
  label: string;
  changedFiles: string[];
  direction: "local_newer" | "vault_newer" | "not_synced" | string;
  localUpdatedAt?: string | null;
  vaultUpdatedAt?: string | null;
  autoUploaded: boolean;
}

export interface VaultConnectionHealth {
  state: "disabled" | "connected" | "syncing" | "reconnecting" | "offline" | string;
  backend: string;
  target: string;
  lastCheckedAt?: string | null;
  lastConnectedAt?: string | null;
  lastError?: string | null;
  retryAttempt: number;
  nextRetrySecs: number;
  activeTransferLabel?: string | null;
  activeTransferDirection?: string | null;
  activeTransferPercent: number;
  activeTransferBps: number;
  localVaultDir: string;
}

export interface GameVaultSyncStatus {
  gameId: string;
  gameTitle: string;
  state: "synced" | "local_newer" | "vault_newer" | "not_synced" | string;
  localUpdatedAt?: string | null;
  vaultUpdatedAt?: string | null;
  saveDir?: string | null;
}

export interface VaultSyncStatus {
  state: "synced" | "not_synced" | "local_newer" | "vault_newer" | "unreachable" | "disabled" | string;
  backend: string;
  localUpdatedAt?: string | null;
  vaultUpdatedAt?: string | null;
  detail?: string | null;
  gameConflicts: GameVaultSyncStatus[];
  diffItems?: VaultDiffItem[];
  autoUploadedCount?: number;
  health?: VaultConnectionHealth | null;
}

export interface VaultTransferProgress {
  active: boolean;
  direction: "upload" | "download" | string;
  label: string;
  bytesDone: number;
  bytesTotal: number;
  bitsPerSec: number;
  percent: number;
}

export interface CaptureStatusInfo {
  replayRunning: boolean;
  encoder: string;
  ffmpegAvailable: boolean;
}

export interface CapturedMediaItem {
  id: string;
  gameId: string;
  gameTitle: string;
  profileId: string;
  kind: "screenshot" | "video" | string;
  createdAt: string;
  fileName: string;
  localPath?: string | null;
  thumbPath?: string | null;
  remoteRef?: string | null;
  remoteBackend?: "smb" | "ftp" | "google_drive" | string | null;
  sizeBytes: number;
  durationSecs?: number | null;
  width?: number | null;
  height?: number | null;
}

export interface TrophySettings {
  enabled: boolean;
  soundEnabled: boolean;
  showToast: boolean;
  autoReplayOnUnlock?: boolean;
}

export interface TrophyItem {
  id: string;
  title: string;
  description: string;
  tier: "bronze" | "silver" | "gold" | "platinum" | string;
  unlocked: boolean;
  unlockedAt?: string | null;
  iconUrl?: string | null;
  source: string;
}

export interface GameTrophyProgress {
  gameId: string;
  gameTitle: string;
  profileId: string;
  total: number;
  unlocked: number;
  bronze: number;
  silver: number;
  gold: number;
  platinum: number;
  source: string;
  trophies: TrophyItem[];
  updatedAt: string;
}

export interface TrophyUnlockEvent {
  gameId: string;
  gameTitle: string;
  trophy: TrophyItem;
  totalUnlocked: number;
  totalCount: number;
}

export interface OledProtectionSettings {
  enabled: boolean;
  idleMinutes: number;
  mode: "screensaver" | "dim" | string;
  dimOpacity: number;
  pixelShift: boolean;
}

export interface SaveVaultSettings {
  enabled: boolean;
  localVaultDir?: string;
  backend: "smb" | "ftp" | "google_drive" | string;
  gameSaveSyncEnabled?: boolean;
  autoBackupOnGameExit: boolean;
  backupSettingsAndTrophies: boolean;
  uploadCapturedMedia: boolean;
  deleteLocalMediaAfterUpload: boolean;
  smbPath: string;
  smbUsername: string;
  smbPassword: string;
  ftpHost: string;
  ftpPort: number;
  ftpUsername: string;
  ftpPassword: string;
  ftpRemoteDir: string;
  gdriveAccessToken: string;
  gdriveRefreshToken?: string;
  gdriveAccountEmail?: string;
  gdriveFolderId: string;
  gdriveLocalSyncDir: string;
}

export interface SaveBackupRecord {
  id: string;
  kind: "game_save" | "config_bundle" | "media" | string;
  gameId?: string | null;
  gameTitle?: string | null;
  profileId: string;
  createdAt: string;
  backend: string;
  remotePath: string;
  sizeBytes: number;
  status: string;
  detail?: string | null;
}

export interface UserProfile {
  id: string;
  name: string;
  avatarEmoji: string;
  avatarColor: string;
  customAvatarPath?: string | null;
  pin?: string | null;
  wallpaperPreset: string;
  accentColor: string;
  controllerLightbarColor: string;
  controllerP2Color: string;
  controllerSpeakerVolume: number;
  favoriteGameIds: string[];
  createdAt: string;
}

export interface DiscordRpcSettings {
  enabled: boolean;
  showFps: boolean;
  showMenuStatus: boolean;
  clientId: string;
}

export interface WebPortalSettings {
  enabled: boolean;
  port: number;
  username: string;
  password: string;
  allowTorrents: boolean;
  allowMedia: boolean;
  allowLiveStream?: boolean;
  streamEncoder?: "auto" | "nvenc" | "amf" | "qsv" | "cpu" | string;
  streamScaler?: "auto" | "gpu" | "cpu" | string;
  streamPreset?: string;
  streamTune?: string;
  streamRateControl?: "cbr" | "vbr" | "cqp" | string;
  streamKeyframeSec?: number;
  streamCpuThreads?: number;
  streamMode?: "transcode" | "source" | string;
  streamCodec?: "h264" | "h265" | string;
  streamResolution?: "720p" | "1080p" | "1440p" | "2160p" | "source" | string;
  streamFps?: number;
  streamBitrateMbps?: number;
  streamAudioEnabled?: boolean;
  streamAudioBitrateKbps?: number;
  streamAllowGamepad?: boolean;
  streamShowCursor?: boolean;
}

export interface WebPortalStatus {
  running: boolean;
  port: number;
  lanIp: string;
  url: string;
  authEnabled: boolean;
  error?: string | null;
}

export interface AppleTvStreamSettings {
  enabled: boolean;
  autoStart: boolean;
  hostName: string;
  port?: number;
  captureMethod?: "auto" | "ddx" | "wgc" | string;
  encoder: "auto" | "nvenc" | "amf" | "qsv" | "cpu" | string;
  nvencPreset: "p1" | "p2" | "p3" | "p4" | "p5" | "p6" | "p7" | string;
  nvencTwopass?: "disabled" | "quarter_res" | "full_res" | string;
  nvencSpatialAq?: boolean;
  nvencRealtimeHags?: boolean;
  nvencLatencyOverPower?: boolean;
  amdQuality?: "speed" | "balanced" | "quality" | string;
  amdRc?: "auto" | "cbr" | "vbr_latency" | "vbr_peak" | string;
  qsvPreset?: "veryfast" | "faster" | "fast" | "medium" | "slow" | string;
  swPreset?: "ultrafast" | "superfast" | "veryfast" | "faster" | "fast" | "medium" | string;
  minThreads?: number;
  qp?: number;
  maxBitrateMbps?: number;
  hevcMode: "auto" | "disabled" | "enabled" | "hdr" | string;
  av1Mode: "auto" | "disabled" | "enabled" | "hdr" | string;
  streamAudio?: boolean;
  externalAudio?: boolean;
  ddMatchDisplay?: boolean;
  gamepadMode: "x360" | "ds4" | "auto" | string;
  ds4BackAsTouchpadClick?: boolean;
  backButtonTimeoutMs?: number;
  fecPercentage: number;
  lanEncryptionMode?: number;
  pingTimeoutMs?: number;
  upnp: boolean;
  webUiAccess: "pc" | "lan" | string;
}

export interface PairedAppleTvClient {
  uuid: string;
  name: string;
}

export interface AppleTvStreamStatus {
  installed: boolean;
  installing: boolean;
  running: boolean;
  engineVersion: string;
  enginePath: string;
  hostName: string;
  lanIp: string;
  vigemInstalled: boolean;
  activeEncoder: string;
  pairedClients: PairedAppleTvClient[];
  lastError?: string | null;
}

export interface TrueConsoleBootSettings {
  enabled: boolean;
  autoLaunchExplorerOnExit: boolean;
}

export interface ExeCandidate {
  path: string;
  relativePath: string;
  fileName: string;
  sizeBytes: number;
  score: number;
  recommended: boolean;
  current: boolean;
}

export interface MetadataCandidate {
  provider: "steam" | "epic" | "gog" | string;
  externalId: string;
  title: string;
  coverUrl: string | null;
  heroUrl: string | null;
  releaseDate: string;
  developer: string;
  score: number;
}

export interface MetadataPickerRequest {
  gameId?: string;
  initialQuery: string;
  uncertain?: boolean;
  onSelectCandidate?: (candidate: MetadataCandidate) => void;
}

export interface ExcludedGame {
  id: string;
  title: string;
  source: GameSource;
  externalId: string | null;
  executablePath: string | null;
  installDir: string | null;
}

export interface DualSenseSettings {
  enabled: boolean;
  lightbarMode: "game_sync" | "ps5_blue" | "custom" | "off";
  lightbarColor: string;
  p2LightbarColor?: string;
  primaryControllerMode?: "both" | "p1" | "p2" | "p3" | "p4";
  hapticsEnabled: boolean;
  adaptiveTriggersEnabled: boolean;
  touchpadMouseEnabled: boolean;
  speakerVolume?: number;
  mouseModeCombo?: string[];
  mouseModeHoldSeconds?: number;
  inputTranslationEnabled?: boolean;
  translatePsToXbox?: boolean;
  translateXboxToPs?: boolean;
  translationRumblePassthrough?: boolean;
  vigemActivationMode?: "on_demand" | "always" | "disabled" | string;
}

export interface TransmissionSettings {
  engineMode: "builtin" | "external_rpc";
  autoStart: boolean;
  rpcUrl: string;
  username: string;
  password: string;
  downloadDir: string;
  downloadDirs: string[];
  autoScanCompleted: boolean;
  maxDownloadKbps: number;
  maxUploadKbps: number;
  peerLimit: number;
  listenPort: number;
  enableDht: boolean;
  enableUpnp: boolean;
  enableUtp: boolean;
  enableLsd: boolean;
  ipv4Only: boolean;
  concurrentInitLimit: number;
  maxActiveTorrents: number;
  workerThreads: number;
}

export interface WidgetSettings {
  showPerformance: boolean;
  showStorage: boolean;
  showController: boolean;
  showTorrents: boolean;
  showTrophies?: boolean;
  showRecentGames: boolean;
  showNews: boolean;
  topBarCpuTemp: boolean;
  topBarGpuTemp: boolean;
  topBarRam: boolean;
  topBarTorrentSpeed: boolean;
}

export interface AppearanceSettings {
  wallpaperPreset:
    | "ps5_cobalt"
    | "ps5_gold"
    | "cyber_neon"
    | "aurora_emerald"
    | "crimson_eclipse"
    | "cosmic_nebula"
    | "obsidian_minimal"
    | "custom"
    | string;
  customWallpaperPath: string | null;
  animationStyle: "silk_waves" | "stardust" | "aurora" | "grid_pulse" | "none" | string;
  ribbonAnimation?:
    | "ps5_bounce"
    | "elastic_pop"
    | "jelly_squash"
    | "tilt_3d"
    | "float_levitate"
    | "neon_pulse"
    | "classic_smooth"
    | string;
  animationSpeed: "low" | "normal" | "high" | string;
  particleDensity: "off" | "low" | "medium" | "high" | string;
  glassBlur: "subtle" | "standard" | "frosted" | string;
  accentColor: string;
  tileSize: "compact" | "standard" | "large" | string;
  uiScale?: "small" | "large" | "largest" | string;
  clock24h: boolean;
  enableCardSheen: boolean;
  enableFocusPulse: boolean;
  allowNsfwWallpapers: boolean;
  wallhavenApiKey: string;
  matchMonitorResolution?: boolean;
}

export interface DiagnosticOverlaySettings {
  enabled: boolean;
  mode: "discreet" | "normal" | "detailed" | string;
  position: "top_left" | "top_right" | "top_center" | "bottom_left" | "bottom_right" | string;
  discreetLayout: "horizontal" | "vertical" | string;
  scale: number;
  bgColor: string;
  bgOpacity: number;
  visibility: "always" | "in_game_only" | string;
  refreshMs: number;
  showFps: boolean;
  showFpsLows?: boolean;
  showFrametime: boolean;
  showGpuTemp: boolean;
  showGpuUsage: boolean;
  showGpuClock: boolean;
  showGpuMemClock: boolean;
  showGpuFan: boolean;
  showGpuPower: boolean;
  showVram: boolean;
  showCpuTemp: boolean;
  showCpuUsage: boolean;
  showCpuClock: boolean;
  showCpuPerCore: boolean;
  showRam: boolean;
}

export interface PerformanceSettings {
  gameModeEnabled: boolean;
  pauseAnimationsInGame: boolean;
  disableBlurInGame: boolean;
  suspendDashboardInGame: boolean;
  minimizeOnGameLaunch: boolean;
  lowerProcessPriorityInGame: boolean;
  suspendAudioInGame: boolean;
  reduceControllerPollingInGame: boolean;
  pauseTorrentsInGame: boolean;
  reduceTorrentPollingInGame: boolean;
  ecoModeAlways: boolean;
  autoPauseGameOnOverlay?: boolean;
}

export interface DisplayResolutionOption {
  width: number;
  height: number;
  refreshRates: number[];
}

export interface DisplaySettingsInfo {
  supported: boolean;
  displayName: string;
  currentWidth: number;
  currentHeight: number;
  currentRefreshHz: number;
  resolutions: DisplayResolutionOption[];
}

export interface DisplayModeSnapshot {
  width: number;
  height: number;
  refreshHz: number;
  previousWidth: number;
  previousHeight: number;
  previousRefreshHz: number;
}

export interface GameUninstallInfo {
  gameId: string;
  title: string;
  source: GameSource;
  installDir: string | null;
  installSizeBytes: number;
  hasNativeUninstaller: boolean;
  uninstallerKind: "steam" | "exe_uninstaller" | "registry" | "folder_only" | string;
  uninstallerPath: string | null;
  canDeleteFolderSafely: boolean;
}

export interface GameUninstallResult {
  mode: string;
  removedFromLibrary: boolean;
  launchedExternal: boolean;
  freedBytes: number;
  message: string;
}

export interface CustomNewsFeed {
  id: string;
  name: string;
  url: string;
  accent: string;
}

export interface OnlineWallpaper {
  id: string;
  thumbUrl: string;
  fullUrl: string;
  resolution: string;
  accent: string;
  category: string;
  source?: string;
}

export interface NewsPortalInfo {
  id: string;
  name: string;
  language: string;
  url: string;
  accent: string;
}

export interface PendingTorrentImport {
  kind: "magnet" | "file";
  value: string;
  label: string;
}

export interface AppSettings {
  language: "en" | "hu";
  userName: string;
  avatarColor: string;
  startFullscreen: boolean;
  alwaysOnTop?: boolean;
  forceGameOnTop?: boolean;
  keepConsoleForegroundGuard?: boolean;
  cursorAutoHide?: boolean;
  cursorAutoHideSeconds?: number;
  launchWaitTimeoutSecs?: number;
  launchOnStartup: boolean;
  showBootSplash: boolean;
  onboardingCompleted?: boolean;
  featureSetupVersion?: number;
  uiSoundsEnabled: boolean;
  bootSoundEnabled: boolean;
  uiSoundVolume: number;
  ambientMusicEnabled: boolean;
  ambientMusicVolume: number;
  scanFolders: string[];
  excludedGames: ExcludedGame[];
  newsPortals: string[];
  customNewsFeeds: CustomNewsFeed[];
  steamgriddbApiKey: string;
  rawgApiKey: string;
  githubToken: string;
  autoCheckUpdates: boolean;
  dualsense: DualSenseSettings;
  transmission: TransmissionSettings;
  widgets: WidgetSettings;
  appearance: AppearanceSettings;
  performance: PerformanceSettings;
  diagnosticOverlay: DiagnosticOverlaySettings;
  capture?: CaptureSettings;
  trophies?: TrophySettings;
  oledProtection?: OledProtectionSettings;
  saveVault?: SaveVaultSettings;
  discordRpc?: DiscordRpcSettings;
  trueConsoleBoot?: TrueConsoleBootSettings;
  webPortal?: WebPortalSettings;
  appleTvStream?: AppleTvStreamSettings;
  profiles?: UserProfile[];
  activeProfileId?: string;
  showProfilePickerOnBoot?: boolean;
  demoMode: boolean;
  installId?: string;
  usageAnalyticsEnabled?: boolean;
  eulaAccepted?: boolean;
  supportGamesClosedCount?: number;
  supportPromptNextAt?: number;
  supportAlreadySupportedCount?: number;
}

export interface ConnectedControllerInfo {
  id: string;
  slot: number;
  name: string;
  controllerType: "dualsense" | "dualsense_edge" | "dualshock4" | "xbox" | "gamepad" | string;
  isDualsense: boolean;
  connectionType: string;
  remoteSource?: "appletv" | "web" | string | null;
  batteryPercent: number | null;
  charging: boolean;
  batteryState: "charging" | "full" | "discharging" | "unknown" | string;
  lightbarColor: string;
}

export type InputGlyphFamily = "playstation" | "xbox";

export interface ControllerTakeoverPayload {
  slot: number;
  mode: "p1" | "p2" | "p3" | "p4" | string;
  controllerName: string;
  glyphFamily: InputGlyphFamily;
}

export interface ControllerBatteryAlertPayload {
  level: "low" | "critical";
  percent: number;
  controllerName: string;
}

export interface ControllerChargerPayload {
  percent: number;
  controllerName: string;
}

export interface ControllerStatus {
  connected: boolean;
  name: string;
  controllerType: "dualsense" | "dualsense_edge" | "dualshock4" | "xbox" | "gamepad" | "none" | string;
  isDualsense: boolean;
  connectionType: string;
  remoteSource?: "appletv" | "web" | string | null;
  batteryPercent: number;
  charging: boolean;
  batteryState: "charging" | "full" | "discharging" | "unknown" | string;
  lightbarColor: string;
  inputGlyphs?: InputGlyphFamily;
  connectedControllers?: ConnectedControllerInfo[];
  translationActive?: boolean;
  translationMode?: "none" | "ps_to_xbox" | "xbox_to_ps" | string;
}

export interface TorrentFile {
  name: string;
  length: number;
  bytesCompleted: number;
}

export interface TorrentItem {
  id: number;
  hashString: string;
  name: string;
  status: number;
  percentDone: number;
  totalSize: number;
  downloadedEver: number;
  uploadedEver: number;
  rateDownload: number;
  rateUpload: number;
  eta: number;
  peersConnected: number;
  peersSendingToUs: number;
  peersGettingFromUs: number;
  uploadRatio: number;
  downloadDir: string;
  errorString: string;
  addedDate: number;
  files: TorrentFile[];
}

export interface TransmissionState {
  connected: boolean;
  daemonManaged: boolean;
  daemonAvailable: boolean;
  engineName: string;
  peerIdentity: string;
  version: string;
  downloadSpeed: number;
  uploadSpeed: number;
  activeCount: number;
  pausedCount: number;
  altSpeedEnabled: boolean;
  downloadDir: string;
  listenPort: number;
  dhtEnabled: boolean;
  peerLimit: number;
  maxActiveTorrents: number;
  workerThreads: number;
  error: string | null;
  torrents: TorrentItem[];
}

export interface IsoMountInfo {
  isoPath: string;
  mountPath: string;
  installers: string[];
}

export interface BrowserBookmark {
  id: string;
  title: string;
  url: string;
  category: string;
  accent: string;
  custom?: boolean;
}

export interface NewsArticle {
  id: string;
  title: string;
  summary: string;
  url: string;
  imageUrl: string | null;
  source: string;
  publishedAt: string;
}

export interface FsEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
}

export interface DriveInfo {
  name: string;
  mountPoint: string;
  availableGb: number;
  totalGb: number;
}

export interface SensorReading {
  label: string;
  tempC: number;
}

export interface FanReading {
  label: string;
  rpm: number;
  percent?: number | null;
}

export interface ProcessUsageItem {
  pid: number;
  name: string;
  cpuPercent: number;
  memoryMb: number;
  gpuPercent?: number | null;
  vramMb?: number | null;
  isSelf?: boolean;
  isSystem?: boolean;
}

export interface TelemetryHistoryPoint {
  timestampMs: number;
  cpuTempC: number | null;
  gpuTempC: number | null;
  cpuUsagePercent: number;
  gpuUsagePercent: number | null;
  ramPercent: number;
  cpuClockMhz?: number | null;
  gpuClockMhz?: number | null;
  gpuVramUsedMb?: number | null;
  gpuPowerW?: number | null;
  gpuFanRpm?: number | null;
  cpuFanRpm?: number | null;
  gpuFanPercent?: number | null;
}

export interface HardwareTelemetry {
  cpuUsagePercent: number;
  cpuTempC: number | null;
  cpuTempSource?: string | null;
  cpuClockMhz?: number | null;
  cpuBoostClockMhz?: number | null;
  cpuBaseClockMhz?: number | null;
  cpuCoreClocksMhz?: number[];
  cpuCoreUsages?: number[];
  pawnioInstalled?: boolean;
  cpuSensorHint?: "install_pawnio" | "need_admin" | string | null;
  gpuVendor: string | null;
  gpuName: string | null;
  gpuUsagePercent: number | null;
  gpuTempC: number | null;
  gpuVramUsedMb: number | null;
  gpuVramTotalMb: number | null;
  gpuClockMhz: number | null;
  gpuMemClockMhz?: number | null;
  gpuPowerW: number | null;
  gpuFanPercent: number | null;
  gpuFanRpm?: number | null;
  gpuDriver: string | null;
  ramUsedGb: number;
  ramTotalGb: number;
  ramPercent: number;
  diskFreeGb: number;
  diskTotalGb: number;
  uptimeSeconds: number;
  lifetimeUptimeSeconds?: number;
  lifetimePlaytimeMinutes?: number;
  sensors: SensorReading[];
  fans?: FanReading[];
  topCpuProcess?: ProcessUsageItem | null;
  topGpuProcess?: ProcessUsageItem | null;
}

export interface WifiNetwork {
  ssid: string;
  signalPercent: number;
  security: string;
  connected: boolean;
}

export interface NetworkStatus {
  connected: boolean;
  connectionType: "ethernet" | "wifi" | "disconnected" | string;
  interfaceName: string;
  ssid: string | null;
  ipAddress: string;
  gateway: string;
  dns: string[];
  signalPercent: number | null;
  rxKbps: number;
  txKbps: number;
  wifiEnabled: boolean;
}

export interface BluetoothDevice {
  id: string;
  name: string;
  macAddress: string | null;
  connected: boolean;
  paired: boolean;
  deviceType: "controller" | "audio" | "input" | "device" | string;
  batteryPercent: number | null;
}

export interface BluetoothState {
  supported: boolean;
  enabled: boolean;
  devices: BluetoothDevice[];
}

export interface AudioDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface SystemAudioState {
  volumePercent: number;
  muted: boolean;
  micMuted?: boolean;
  defaultDevice: string;
  devices: AudioDevice[];
}

export interface SystemInfo {
  osName: string;
  osVersion: string;
  hostname: string;
  cpuBrand: string;
  totalMemoryGb: number;
  usedMemoryGb: number;
  drives: DriveInfo[];
  appVersion: string;
  buildNumber?: number;
  buildSha?: string;
  platform: string;
  isElevated?: boolean;
  displayWidth?: number;
  displayHeight?: number;
}

export interface DiagnosticLogsInfo {
  logPath: string;
  logDir: string;
  sizeBytes: number;
  lines: string[];
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  currentBuildNumber?: number;
  latestBuildNumber?: number;
  currentBuild?: string;
  latestBuild?: string;
  updateAvailable: boolean;
  releaseName: string;
  releaseNotes: string;
  publishedAt: string;
  downloadUrl: string | null;
  assetName: string | null;
  assetSize: number;
  htmlUrl: string;
}

export interface ScanSummary {
  totalGames: number;
  newlyAdded: number;
  steamCount: number;
  epicCount: number;
  gogCount: number;
  xboxCount: number;
  standaloneCount: number;
}

export interface RunningGameInfo {
  gameId: string;
  title: string;
  pid: number | null;
  startedAt: string;
  phase?: "launching" | "running" | string;
}

export interface GameErrorButton {
  ctrlId: number;
  label: string;
}

export interface GameRepairAction {
  id: string;
  kind: string;
  labelEn: string;
  labelHu: string;
  descEn: string;
  descHu: string;
  recommended: boolean;
  payload?: string | null;
  targetPath?: string | null;
}

export interface GameErrorDiagnosis {
  category: string;
  missingFile: string | null;
  errorCode: string | null;
  summaryEn: string;
  summaryHu: string;
  actions: GameRepairAction[];
}

export interface GameErrorDialogPayload {
  id: string;
  hwnd: number;
  ownerPid: number;
  gameId: string;
  gameTitle: string;
  exePath: string | null;
  installDir: string | null;
  dialogTitle: string;
  message: string;
  buttons: GameErrorButton[];
  diagnosis: GameErrorDiagnosis;
  capturedAt: string;
}

export interface GameRepairResult {
  success: boolean;
  messageEn: string;
  messageHu: string;
  shouldRetryLaunch: boolean;
}

export interface GameTrailerItem {
  id: string;
  gameTitle: string;
  trailerTitle: string;
  streamUrl: string;
  thumbnail: string;
  source: string;
  steamAppId?: string | null;
  gameId?: string | null;
}

export interface VideoPlayerTrack {
  id: string;
  title: string;
  subtitle?: string;
  streamUrl: string;
  thumbnail?: string;
  badge?: string;
}

export interface VideoPlayerRequest {
  tracks: VideoPlayerTrack[];
  initialIndex: number;
}

export type ActiveScreen =
  | "home"
  | "library"
  | "browser"
  | "torrents"
  | "media_gallery"
  | "settings"
  | "search";

export type HomeTab = "games" | "media";

export interface ToastItem {
  id: string;
  title: string;
  subtitle?: string;
  kind:
    | "info"
    | "success"
    | "warning"
    | "download"
    | "controller"
    | "trophy"
    | "screenshot"
    | "replay";
  tier?: "bronze" | "silver" | "gold" | "platinum" | string;
  showGuideHint?: boolean;
  gameId?: string;
}

export interface OsdToastPayload {
  id: number;
  title: string;
  subtitle: string;
  tag: string;
  kind: "screenshot" | "replay" | "trophy" | "warning" | "success" | string;
  tier?: string | null;
  showGuideHint: boolean;
  glyphFamily: "playstation" | "xbox" | string;
  language: "hu" | "en" | string;
  durationMs: number;
  resBasePx?: number;
  uiScale?: string;
}

export interface VirtualKeyboardRequest {
  title: string;
  initialValue: string;
  placeholder?: string;
  mode?: "text" | "url" | "magnet" | "password";
  onSubmit: (value: string) => void;
}

export interface BrowserInputRequest {
  title: string;
  value: string;
  inputType: string;
  placeholder: string;
  singleField: boolean;
}

export interface BrowserDialogRequest {
  kind: string;
  message: string;
}

export interface BrowserSelectOption {
  index: number;
  label: string;
  selected: boolean;
}

export interface BrowserSelectRequest {
  title: string;
  options: BrowserSelectOption[];
}

export interface TorrentInspectFile {
  index: number;
  path: string;
  size: number;
}

export interface TorrentInspectInfo {
  name: string;
  totalBytes: number;
  files: TorrentInspectFile[];
}

export interface SavedBrowserLoginInfo {
  host: string;
  username: string;
  updatedAt: string;
}

export interface BrowserTorrentDownloadedPayload {
  path: string;
  filename: string;
  url: string;
}

export interface FileBrowserRequest {
  title: string;
  mode: "folder" | "file";
  extensionFilter?: string;
  initialPath?: string;
  onSelect: (path: string) => void;
}
