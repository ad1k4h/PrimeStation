import { create } from "zustand";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { controllerBus } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import type {
  ActiveScreen,
  AppSettings,
  BluetoothState,
  BrowserBookmark,
  ControllerHoldProgressPayload,
  ControllerStatus,
  DriverUpdateItem,
  FileBrowserRequest,
  Game,
  GameErrorDialogPayload,
  GameTrailerItem,
  HardwareChangeEvent,
  HardwareProfileHistory,
  HardwareTelemetry,
  HomeTab,
  InputGlyphFamily,
  MetadataCandidate,
  MetadataPickerRequest,
  NetworkStatus,
  NewsArticle,
  NewsPortalInfo,
  PendingTorrentImport,
  RunningGameInfo,
  SystemAudioState,
  SystemInfo,
  TelemetryHistoryPoint,
  ToastItem,
  TransmissionState,
  UpdateInfo,
  VideoPlayerRequest,
  VideoPlayerTrack,
  VirtualKeyboardRequest,
} from "../types";

const DEFAULT_SETTINGS: AppSettings = {
  language: "en",
  userName: "Player 1",
  avatarColor: "#0070d1",
  startFullscreen: true,
  alwaysOnTop: true,
  forceGameOnTop: true,
  keepConsoleForegroundGuard: true,
  cursorAutoHide: true,
  cursorAutoHideSeconds: 3,
  launchWaitTimeoutSecs: 120,
  launchOnStartup: false,
  showBootSplash: true,
  onboardingCompleted: false,
  featureSetupVersion: 0,
  uiSoundsEnabled: true,
  bootSoundEnabled: true,
  uiSoundVolume: 0.85,
  ambientMusicEnabled: true,
  ambientMusicVolume: 0.25,
  scanFolders: [],
  excludedGames: [],
  newsPortals: [],
  customNewsFeeds: [],
  steamgriddbApiKey: "",
  rawgApiKey: "",
  githubToken: "",
  autoCheckUpdates: true,
  dualsense: {
    enabled: true,
    lightbarMode: "game_sync",
    lightbarColor: "#0070d1",
    p2LightbarColor: "#e11d48",
    primaryControllerMode: "both",
    hapticsEnabled: true,
    adaptiveTriggersEnabled: false,
    touchpadMouseEnabled: true,
    speakerVolume: 50,
    mouseModeCombo: ["dpad_down", "touchpad", "r2"],
    mouseModeHoldSeconds: 3,
    inputTranslationEnabled: true,
    translatePsToXbox: true,
    translateXboxToPs: true,
    translationRumblePassthrough: true,
    vigemActivationMode: "on_demand",
  },
  transmission: {
    engineMode: "builtin",
    autoStart: true,
    rpcUrl: "http://127.0.0.1:9091/transmission/rpc",
    username: "",
    password: "",
    downloadDir: "",
    downloadDirs: [],
    autoScanCompleted: false,
    maxDownloadKbps: 0,
    maxUploadKbps: 0,
    peerLimit: 50,
    listenPort: 6881,
    enableDht: true,
    enableUpnp: false,
    enableUtp: false,
    enableLsd: false,
    ipv4Only: true,
    concurrentInitLimit: 2,
    maxActiveTorrents: 3,
    workerThreads: 2,
  },
  widgets: {
    showPerformance: true,
    showStorage: true,
    showController: true,
    showTorrents: true,
    showTrophies: true,
    showRecentGames: true,
    showNews: true,
    topBarCpuTemp: true,
    topBarGpuTemp: true,
    topBarRam: false,
    topBarTorrentSpeed: true,
  },
  appearance: {
    wallpaperPreset: "ps5_cobalt",
    customWallpaperPath: null,
    animationStyle: "silk_waves",
    ribbonAnimation: "ps5_bounce",
    animationSpeed: "normal",
    particleDensity: "medium",
    glassBlur: "standard",
    accentColor: "#0070d1",
    tileSize: "standard",
    uiScale: "small",
    clock24h: true,
    enableCardSheen: false,
    enableFocusPulse: false,
    allowNsfwWallpapers: false,
    wallhavenApiKey: "",
    matchMonitorResolution: true,
  },
  performance: {
    gameModeEnabled: true,
    pauseAnimationsInGame: true,
    disableBlurInGame: true,
    suspendDashboardInGame: true,
    minimizeOnGameLaunch: false,
    lowerProcessPriorityInGame: true,
    suspendAudioInGame: true,
    reduceControllerPollingInGame: true,
    pauseTorrentsInGame: false,
    reduceTorrentPollingInGame: true,
    ecoModeAlways: false,
    autoPauseGameOnOverlay: true,
  },
  diagnosticOverlay: {
    enabled: false,
    mode: "normal",
    position: "top_left",
    discreetLayout: "horizontal",
    scale: 1.0,
    bgColor: "#060912",
    bgOpacity: 42,
    visibility: "in_game_only",
    refreshMs: 500,
    showFps: true,
    showFpsLows: true,
    showFrametime: true,
    showGpuTemp: true,
    showGpuUsage: true,
    showGpuClock: true,
    showGpuMemClock: false,
    showGpuFan: true,
    showGpuPower: false,
    showVram: true,
    showCpuTemp: true,
    showCpuUsage: true,
    showCpuClock: true,
    showCpuPerCore: false,
    showRam: true,
  },
  capture: {
    screenshotEnabled: true,
    screenshotResolution: "native",
    screenshotFormat: "png",
    screenshotJpgQuality: 92,
    instantReplayEnabled: false,
    replayDurationSecs: 30,
    replayQuality: "native",
    replayBitrateMbps: 0,
    replayCacheMode: "disk",
    replayCacheMaxMb: 512,
    replayEncoder: "auto",
    replayCodec: "h264",
    replayPreset: "p2",
    replayTune: "ll",
    replayRateControl: "cbr",
    replayKeyframeSec: 2,
    replayCpuThreads: 4,
    replayAudioEnabled: true,
    replayAudioBitrateKbps: 192,
    mediaDir: "",
  },
  trophies: {
    enabled: true,
    soundEnabled: true,
    showToast: true,
    autoReplayOnUnlock: true,
  },
  oledProtection: {
    enabled: false,
    idleMinutes: 5,
    mode: "screensaver",
    dimOpacity: 84,
    pixelShift: true,
  },
  saveVault: {
    enabled: false,
    localVaultDir: "",
    backend: "smb",
    gameSaveSyncEnabled: false,
    autoBackupOnGameExit: false,
    backupSettingsAndTrophies: true,
    uploadCapturedMedia: true,
    deleteLocalMediaAfterUpload: true,
    smbPath: "",
    smbUsername: "",
    smbPassword: "",
    ftpHost: "",
    ftpPort: 21,
    ftpUsername: "",
    ftpPassword: "",
    ftpRemoteDir: "/PrimeStation",
    gdriveAccessToken: "",
    gdriveFolderId: "",
    gdriveLocalSyncDir: "",
  },
  discordRpc: {
    enabled: true,
    showFps: true,
    showMenuStatus: true,
    clientId: "1326598014764912721",
  },
  trueConsoleBoot: {
    enabled: false,
    autoLaunchExplorerOnExit: true,
  },
  webPortal: {
    enabled: false,
    port: 8787,
    username: "admin",
    password: "primestation",
    allowTorrents: true,
    allowMedia: true,
    allowLiveStream: false,
    streamEncoder: "auto",
    streamScaler: "auto",
    streamPreset: "p2",
    streamTune: "ll",
    streamRateControl: "cbr",
    streamKeyframeSec: 1,
    streamCpuThreads: 4,
    streamMode: "transcode",
    streamCodec: "h264",
    streamResolution: "1080p",
    streamFps: 60,
    streamBitrateMbps: 15,
    streamAudioEnabled: true,
    streamAudioBitrateKbps: 192,
    streamAllowGamepad: true,
    streamShowCursor: false,
  },
  appleTvStream: {
    enabled: false,
    autoStart: false,
    hostName: "PrimeStation",
    port: 47989,
    captureMethod: "auto",
    encoder: "auto",
    nvencPreset: "p1",
    nvencTwopass: "quarter_res",
    nvencSpatialAq: false,
    nvencRealtimeHags: true,
    nvencLatencyOverPower: true,
    amdQuality: "speed",
    amdRc: "vbr_latency",
    qsvPreset: "veryfast",
    swPreset: "superfast",
    minThreads: 2,
    qp: 28,
    maxBitrateMbps: 0,
    hevcMode: "auto",
    av1Mode: "auto",
    streamAudio: true,
    externalAudio: false,
    ddMatchDisplay: false,
    gamepadMode: "x360",
    ds4BackAsTouchpadClick: true,
    backButtonTimeoutMs: 2000,
    fecPercentage: 20,
    lanEncryptionMode: 0,
    pingTimeoutMs: 10000,
    upnp: false,
    webUiAccess: "pc",
  },
  profiles: [
    {
      id: "default",
      name: "Player 1",
      avatarEmoji: "🎮",
      avatarColor: "#0070d1",
      customAvatarPath: null,
      pin: null,
      wallpaperPreset: "ps5_cobalt",
      accentColor: "#0070d1",
      controllerLightbarColor: "#0070d1",
      controllerP2Color: "#ef4444",
      controllerSpeakerVolume: 50,
      favoriteGameIds: [],
      createdAt: "2026-01-01T00:00:00Z",
    },
  ],
  activeProfileId: "default",
  showProfilePickerOnBoot: true,
  demoMode: false,
  usageAnalyticsEnabled: true,
  eulaAccepted: false,
  supportGamesClosedCount: 0,
  supportPromptNextAt: 10,
  supportAlreadySupportedCount: 0,
};

const DEFAULT_CONTROLLER: ControllerStatus = {
  connected: false,
  name: "",
  controllerType: "none",
  isDualsense: false,
  connectionType: "none",
  remoteSource: null,
  batteryPercent: 0,
  charging: false,
  batteryState: "unknown",
  lightbarColor: "#0070d1",
};

const DEFAULT_TRANSMISSION: TransmissionState = {
  connected: false,
  daemonManaged: true,
  daemonAvailable: true,
  engineName: "PrimeStation BitTorrent",
  peerIdentity: "-PS1100- (PrimeStation 1.1.0)",
  version: "PrimeStation 1.1.0",
  downloadSpeed: 0,
  uploadSpeed: 0,
  activeCount: 0,
  pausedCount: 0,
  altSpeedEnabled: false,
  downloadDir: "",
  listenPort: 6881,
  dhtEnabled: true,
  peerLimit: 80,
  maxActiveTorrents: 3,
  workerThreads: 4,
  error: null,
  torrents: [],
};

interface PrimeStore {
  initialized: boolean;
  bootComplete: boolean;
  settings: AppSettings;
  games: Game[];
  bookmarks: BrowserBookmark[];
  newsPortals: NewsPortalInfo[];
  news: NewsArticle[];
  newsLoading: boolean;
  trailers: GameTrailerItem[];
  trailersLoading: boolean;
  videoPlayer: VideoPlayerRequest | null;
  controller: ControllerStatus;
  inputGlyphs: InputGlyphFamily;
  transmission: TransmissionState;
  systemInfo: SystemInfo | null;
  telemetry: HardwareTelemetry | null;
  telemetryHistory: TelemetryHistoryPoint[];
  networkStatus: NetworkStatus | null;
  bluetoothState: BluetoothState | null;
  systemAudio: SystemAudioState | null;
  runningGame: RunningGameInfo | null;
  gameErrorDialogs: GameErrorDialogPayload[];
  runningInstaller: RunningGameInfo | null;
  browserRunning: boolean;
  pendingTorrentImport: PendingTorrentImport | null;
  updateInfo: UpdateInfo | null;
  updateProgress: number | null;
  updateModalOpen: boolean;
  lastNotifiedUpdateKey: string | null;
  hardwareHistory: HardwareProfileHistory | null;
  hardwareChangeModalOpen: boolean;

  activeScreen: ActiveScreen;
  settingsInitialCategory: string | null;
  backdropHero: string | null;
  backdropAccent: string;
  homeTab: HomeTab;
  selectedRibbonIndex: number;
  selectedMediaIndex: number;
  browserInitialUrl: string | null;
  browserCurrentUrl: string;
  controlCenterOpen: boolean;
  controlCenterSummonedInGame: boolean;
  inGameOverlayBackdrop: string | null;
  inGameUiUnlocked: boolean;
  controlCenterInitialPanel: "power" | null;
  donateModalOpen: boolean;
  donateModalMode: "manual" | "prompt";
  donateInitialProvider: "paypal" | "revolut";
  onboardingOpen: boolean;
  featureSetupOpen: boolean;
  profileSwitcherOpen: boolean;
  profilePickedThisSession: boolean;
  profileSyncState: import("../types").ProfileSyncProgressEvent | null;
  profileVaultConflicts: import("../types").GameVaultSyncStatus[];
  capturedMedia: import("../types").CapturedMediaItem[];
  capturedMediaLoading: boolean;
  vaultMediaOnline: boolean | null;
  trophiesByGame: Record<string, import("../types").GameTrophyProgress>;
  lastUnlockedTrophy: import("../types").TrophyUnlockEvent | null;
  trophyModalOpen: boolean;
  trophyModalGameId: string | null;
  trophyModalFromInGame: boolean;
  vaultRecords: import("../types").SaveBackupRecord[];
  vaultTransfer: import("../types").VaultTransferProgress | null;
  telemetryHistoryOpen: boolean;
  addGameModalOpen: boolean;
  addGameInitialExe: string | null;
  gameOptionsGameId: string | null;
  tileCropGameId: string | null;
  exePickerGameId: string | null;
  exePickerSnoozed: string[];
  metadataPicker: MetadataPickerRequest | null;
  virtualKeyboard: VirtualKeyboardRequest | null;
  fileBrowser: FileBrowserRequest | null;
  isScanning: boolean;
  notifications: ToastItem[];
  toasts: ToastItem[];
  holdProgress: ControllerHoldProgressPayload | null;
  driverUpdates: DriverUpdateItem[];
  driversChecking: boolean;

  initialize: () => Promise<void>;
  setBootComplete: (done: boolean) => void;
  replayBootSplash: () => void;
  setActiveScreen: (screen: ActiveScreen) => void;
  openSettingsCategory: (category: string) => void;
  clearSettingsInitialCategory: () => void;
  setBackdrop: (heroUrl: string | null, accent: string) => void;
  setHomeTab: (tab: HomeTab) => void;
  setSelectedRibbonIndex: (idx: number) => void;
  setSelectedMediaIndex: (idx: number) => void;
  openBrowserWithUrl: (url: string) => void;
  setBrowserCurrentUrl: (url: string) => void;
  setBrowserRunning: (running: boolean) => void;
  closeBrowserApp: () => Promise<void>;
  setRunningInstaller: (info: RunningGameInfo | null) => void;
  stopRunningInstaller: () => Promise<void>;
  requestTorrentImport: (req: PendingTorrentImport) => void;
  closeTorrentImportModal: () => void;
  confirmTorrentImport: (downloadDir: string, onlyFiles?: number[]) => Promise<void>;
  setControlCenterOpen: (open: boolean) => void;
  openPowerMenu: () => void;
  clearControlCenterInitialPanel: () => void;
  openInGameOverlay: () => void;
  setInGameOverlayBackdrop: (url: string | null) => void;
  unlockPrimeStationInGame: () => void;
  setDonateModalOpen: (
    open: boolean,
    mode?: "manual" | "prompt",
    provider?: "paypal" | "revolut",
  ) => void;
  setOnboardingOpen: (open: boolean) => void;
  setFeatureSetupOpen: (open: boolean) => void;
  setProfileSwitcherOpen: (open: boolean) => void;
  setProfileSyncState: (ev: import("../types").ProfileSyncProgressEvent | null) => void;
  setProfileVaultConflicts: (conflicts: import("../types").GameVaultSyncStatus[]) => void;
  markProfilePickedThisSession: () => void;
  switchUserProfile: (profileId: string) => Promise<void>;
  logoutToProfilePicker: () => Promise<void>;
  exitAppWithBackup: (powerAction?: "standby" | "hibernate" | "restart" | "shutdown") => Promise<void>;
  saveUserProfile: (profile: import("../types").UserProfile) => Promise<void>;
  deleteUserProfile: (profileId: string) => Promise<void>;
  loadCapturedMedia: (gameId?: string | null) => Promise<void>;
  pushCapturedMedia: (item: import("../types").CapturedMediaItem) => void;
  captureScreenshot: (gameId?: string | null, gameTitle?: string | null) => Promise<import("../types").CapturedMediaItem | null>;
  saveInstantReplay: (gameId?: string | null, gameTitle?: string | null) => Promise<import("../types").CapturedMediaItem | null>;
  deleteCapturedMedia: (mediaId: string) => Promise<void>;
  loadGameTrophies: (gameId: string) => Promise<import("../types").GameTrophyProgress | null>;
  setLastUnlockedTrophy: (ev: import("../types").TrophyUnlockEvent | null) => void;
  openTrophyModal: (gameId?: string | null, fromInGame?: boolean) => void;
  closeTrophyModal: () => void;
  fetchGameHltb: (gameId: string, force?: boolean) => Promise<import("../types").HowLongToBeatInfo | null>;
  loadVaultRecords: () => Promise<void>;
  setVaultTransfer: (progress: import("../types").VaultTransferProgress | null) => void;
  setTelemetryHistoryOpen: (open: boolean) => void;
  openAddGameModal: (initialExe?: string | null) => void;
  closeAddGameModal: () => void;
  setGameOptionsGameId: (id: string | null) => void;
  setTileCropGameId: (id: string | null) => void;
  setExePickerGameId: (id: string | null) => void;
  snoozeExePicker: (id: string) => void;
  setGameExecutable: (gameId: string, exePath: string | null) => Promise<void>;
  saveGameTileCrop: (gameId: string, crop: import("../types").TileCrop | null) => Promise<void>;
  openMetadataPicker: (req: MetadataPickerRequest) => void;
  closeMetadataPicker: () => void;
  openVirtualKeyboard: (req: VirtualKeyboardRequest) => void;
  closeVirtualKeyboard: () => void;
  openFileBrowser: (req: FileBrowserRequest) => void;
  closeFileBrowser: () => void;

  pushToast: (toast: Omit<ToastItem, "id">) => void;
  setHoldProgress: (progress: ControllerHoldProgressPayload | null) => void;
  checkDriverUpdates: (silent?: boolean) => Promise<DriverUpdateItem[]>;
  clearNotifications: () => void;

  setGames: (games: Game[]) => void;
  setController: (status: ControllerStatus) => void;
  setInputGlyphs: (family: InputGlyphFamily) => void;
  setRunningGame: (info: RunningGameInfo | null) => void;
  pushGameErrorDialog: (dlg: GameErrorDialogPayload) => void;
  dismissGameErrorDialog: (hwnd: number) => void;
  clearGameErrorDialogs: () => void;
  setUpdateProgress: (pct: number | null) => void;
  setUpdateModalOpen: (open: boolean) => void;

  updateSettings: (patch: Partial<AppSettings>) => Promise<void>;
  scanLibrary: () => Promise<void>;
  clearAllGames: () => Promise<void>;
  addGameFromExe: (
    exePath: string,
    title?: string,
    selectedMatch?: MetadataCandidate | null,
  ) => Promise<void>;
  launchGame: (gameId: string) => Promise<void>;
  cancelGameLaunch: () => Promise<void>;
  returnToGame: () => Promise<void>;
  stopRunningGame: () => Promise<void>;
  refreshMetadata: (gameId: string, overrideQuery?: string) => Promise<void>;
  applyGameMetadataMatch: (gameId: string, candidate: MetadataCandidate) => Promise<void>;
  setCustomArtwork: (gameId: string, slot: "cover" | "hero" | "logo", path: string) => Promise<void>;
  saveGameChanges: (game: Game) => Promise<void>;
  deleteGame: (gameId: string) => Promise<void>;
  excludeGame: (gameId: string) => Promise<void>;
  restoreExcludedGame: (excludedId: string) => Promise<void>;
  addCustomBookmark: (rawUrl: string, customTitle?: string, accent?: string) => Promise<void>;
  removeBookmark: (bookmarkId: string) => Promise<void>;
  fetchNews: () => Promise<void>;
  fetchTrailers: () => Promise<void>;
  ensureGameVideos: (gameId: string) => Promise<void>;
  fetchHardwareHistory: () => Promise<void>;
  onHardwareChanged: (ev: HardwareChangeEvent) => void;
  openHardwareChangeModal: () => void;
  closeHardwareChangeModal: () => void;
  dismissHardwareChange: () => Promise<void>;
  openVideoPlayer: (tracks: VideoPlayerTrack[], initialIndex?: number) => void;
  closeVideoPlayer: () => void;
  pollTransmission: () => Promise<void>;
  applyTorrentSettings: () => Promise<void>;
  moveTorrentQueue: (hash: string, direction: "up" | "down" | "top" | "bottom") => Promise<void>;
  pollTelemetry: () => Promise<void>;
  pollTelemetryHistory: () => Promise<void>;
  pollNetwork: () => Promise<void>;
  pollBluetooth: () => Promise<void>;
  disconnectBluetooth: (deviceId: string, macAddress?: string | null) => Promise<void>;
  removeBluetooth: (deviceId: string, macAddress?: string | null) => Promise<void>;
  pollSystemAudio: () => Promise<void>;
  setSystemVolume: (percent: number) => Promise<void>;
  setSystemMuted: (muted: boolean) => Promise<void>;
  setDefaultAudioOutput: (deviceId: string) => Promise<void>;
  toggleSystemMicMute: () => Promise<void>;
  addMagnetToTransmission: (magnet: string, downloadDir?: string) => Promise<void>;
  addFileToTransmission: (filePath: string, downloadDir?: string, onlyFiles?: number[]) => Promise<void>;
  checkForUpdates: (silent?: boolean, isStartup?: boolean) => Promise<void>;
  installUpdateNow: () => Promise<void>;
  syncAccentToDualSense: (hex: string) => void;
}

// Serializes settings disk writes strictly in order so rapid clicks NEVER race or lose settings!
let settingsSaveQueue: Promise<void> = Promise.resolve();
let initStarted = false;
let mediaRefreshSeq = 0;

// Strictly single-at-a-time animated toast FIFO queue + 2.8s deduplication!
const toastQueue: ToastItem[] = [];
const recentToastTimestamps = new Map<string, number>();
let activeToastTimer: number | null = null;
let nextToastTimer: number | null = null;
const TOAST_VISIBLE_MS = 4200;
const TOAST_GAP_MS = 260;
const TOAST_DEDUPE_MS = 2800;

export const usePrimeStore = create<PrimeStore>((set, get) => ({
  initialized: false,
  bootComplete: false,
  settings: DEFAULT_SETTINGS,
  games: [],
  bookmarks: [],
  newsPortals: [],
  news: [],
  newsLoading: false,
  trailers: [],
  trailersLoading: false,
  videoPlayer: null,
  controller: DEFAULT_CONTROLLER,
  inputGlyphs: "playstation",
  transmission: DEFAULT_TRANSMISSION,
  systemInfo: null,
  telemetry: null,
  telemetryHistory: [],
  networkStatus: null,
  bluetoothState: null,
  systemAudio: null,
  runningGame: null,
  gameErrorDialogs: [],
  runningInstaller: null,
  browserRunning: false,
  pendingTorrentImport: null,
  updateInfo: null,
  updateProgress: null,
  updateModalOpen: false,
  lastNotifiedUpdateKey: null,
  hardwareHistory: null,
  hardwareChangeModalOpen: false,

  activeScreen: "home",
  settingsInitialCategory: null,
  backdropHero: null,
  backdropAccent: "#0070d1",
  homeTab: "games",
  selectedRibbonIndex: 0, // Tile 0 = PS5 Dashboard!
  selectedMediaIndex: 0,
  browserInitialUrl: null,
  browserCurrentUrl: "",
  controlCenterOpen: false,
  controlCenterSummonedInGame: false,
  inGameOverlayBackdrop: null,
  inGameUiUnlocked: false,
  controlCenterInitialPanel: null,
  donateModalOpen: false,
  donateModalMode: "manual",
  donateInitialProvider: "paypal",
  onboardingOpen: false,
  featureSetupOpen: false,
  profileSwitcherOpen: false,
  profilePickedThisSession: false,
  profileSyncState: null,
  profileVaultConflicts: [],
  capturedMedia: [],
  capturedMediaLoading: false,
  vaultMediaOnline: null,
  trophiesByGame: {},
  lastUnlockedTrophy: null,
  trophyModalOpen: false,
  trophyModalGameId: null,
  trophyModalFromInGame: false,
  vaultRecords: [],
  vaultTransfer: null,
  telemetryHistoryOpen: false,
  addGameModalOpen: false,
  addGameInitialExe: null,
  gameOptionsGameId: null,
  tileCropGameId: null,
  exePickerGameId: null,
  exePickerSnoozed: [],
  metadataPicker: null,
  virtualKeyboard: null,
  fileBrowser: null,
  isScanning: false,
  notifications: [],
  toasts: [],
  holdProgress: null,
  driverUpdates: [],
  driversChecking: false,

  initialize: async () => {
    if (initStarted) return;
    initStarted = true;
    if (!isTauriRuntime()) {
      set({
        initialized: true,
        bootComplete: true,
        bookmarks: [
          { id: "yt-tv", title: "YouTube", url: "https://www.youtube.com", category: "media", accent: "#ff0033" },
          { id: "twitch", title: "Twitch", url: "https://www.twitch.tv", category: "media", accent: "#9146ff" },
          { id: "netflix", title: "Netflix", url: "https://www.netflix.com", category: "media", accent: "#e50914" },
          { id: "google", title: "Google", url: "https://www.google.com", category: "web", accent: "#4285f4" },
        ],
      });
      return;
    }

    try {
      const [
        rawSettings,
        games,
        bookmarks,
        newsPortals,
        controller,
        systemInfo,
        runningGame,
        telemetry,
      ] = await Promise.all([
        api.getSettings(),
        api.getGames(),
        api.getBookmarks(),
        api.getNewsPortals(),
        api.getControllerStatus(),
        api.getSystemInfo(),
        api.getRunningGame(),
        api.getTelemetry(),
      ]);

      const txRaw = rawSettings.transmission ?? {};
      const defaultDir = txRaw.downloadDir || DEFAULT_SETTINGS.transmission.downloadDir;
      const mergedDirs = Array.from(
        new Set(
          [...(txRaw.downloadDirs ?? []), defaultDir].filter((d): d is string => Boolean(d && d.trim())),
        ),
      );

      const settings: AppSettings = {
        ...DEFAULT_SETTINGS,
        ...rawSettings,
        dualsense: { ...DEFAULT_SETTINGS.dualsense, ...(rawSettings.dualsense ?? {}) },
        transmission: {
          ...DEFAULT_SETTINGS.transmission,
          ...txRaw,
          downloadDir: defaultDir,
          downloadDirs: mergedDirs,
        },
        widgets: { ...DEFAULT_SETTINGS.widgets, ...(rawSettings.widgets ?? {}) },
        appearance: { ...DEFAULT_SETTINGS.appearance, ...(rawSettings.appearance ?? {}) },
        performance: { ...DEFAULT_SETTINGS.performance, ...(rawSettings.performance ?? {}) },
        diagnosticOverlay: {
          ...DEFAULT_SETTINGS.diagnosticOverlay,
          ...(rawSettings.diagnosticOverlay ?? {}),
        },
      };

      ps5Audio.configure(
        settings.uiSoundsEnabled,
        settings.uiSoundVolume,
        settings.ambientMusicEnabled,
        settings.ambientMusicVolume,
        settings.bootSoundEnabled,
      );

      // Immediately inform controllerEngine if native HID DualSense/DualShock is already connected on boot (prevents Web Gamepad double-fire!)
      controllerBus.setNativeDualSenseActive(Boolean(controller.connected && controller.isDualsense));

      set({
        initialized: true,
        bootComplete: !settings.showBootSplash,
        settings,
        games,
        bookmarks,
        newsPortals,
        controller,
        inputGlyphs: controller.inputGlyphs === "xbox" ? "xbox" : "playstation",
        systemInfo,
        runningGame,
        telemetry,
        selectedRibbonIndex: 0,
      });

      if (games.length === 0 && systemInfo.platform === "windows") {
        void get().scanLibrary();
      }

      void get().pollTransmission();
      void get().pollNetwork();
      void get().pollSystemAudio();
      void get().fetchHardwareHistory();
      if (settings.widgets.showNews) {
        void get().fetchNews();
      }

      if (settings.autoCheckUpdates) {
        window.setTimeout(() => {
          void get().checkForUpdates(true, true);
        }, 2000);
      }
    } catch (e) {
      console.error("PrimeStation init error:", e);
      set({ initialized: true, bootComplete: true });
    }
  },

  setBootComplete: (done) => {
    set({ bootComplete: done });
    if (done) {
      ps5Audio.startAmbientIfReady();
    }
  },

  replayBootSplash: () => {
    set({ controlCenterOpen: false, bootComplete: false });
  },

  setActiveScreen: (screen) => {
    const prev = get().activeScreen;
    if (prev === "browser" && screen !== "browser" && isTauriRuntime()) {
      void api.browserSetVisible(false);
    }
    ps5Audio.setAmbientSuspended(screen === "browser" || Boolean(get().runningGame));
    set({ activeScreen: screen, controlCenterOpen: false, controlCenterSummonedInGame: false });
  },

  openSettingsCategory: (category) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(false);
    }
    ps5Audio.setAmbientSuspended(Boolean(get().runningGame));
    set({
      activeScreen: "settings",
      settingsInitialCategory: category,
      controlCenterOpen: false,
      controlCenterSummonedInGame: false,
    });
  },

  clearSettingsInitialCategory: () => set({ settingsInitialCategory: null }),

  setBackdrop: (backdropHero, backdropAccent) => {
    const prev = get();
    if (prev.backdropHero === backdropHero && prev.backdropAccent === backdropAccent) return;
    set({ backdropHero, backdropAccent });
  },

  setHomeTab: (tab) => {
    if (get().homeTab !== tab) {
      ps5Audio.playTab();
      set({ homeTab: tab });
    }
  },

  setSelectedRibbonIndex: (idx) => set({ selectedRibbonIndex: idx }),
  setSelectedMediaIndex: (idx) => set({ selectedMediaIndex: idx }),

  openBrowserWithUrl: (url) => {
    ps5Audio.playSelect();
    ps5Audio.setAmbientSuspended(true);
    set({
      activeScreen: "browser",
      browserInitialUrl: url,
      browserCurrentUrl: url,
      controlCenterOpen: false,
      controlCenterSummonedInGame: false,
      donateModalOpen: false,
    });
  },

  setBrowserCurrentUrl: (url) => set({ browserCurrentUrl: url }),
  setBrowserRunning: (running) => set({ browserRunning: running }),

  closeBrowserApp: async () => {
    ps5Audio.playBack();
    if (isTauriRuntime()) {
      try {
        await api.browserClose();
      } catch (e) {
        console.error("browserClose error:", e);
      }
    }
    const wasOnBrowser = get().activeScreen === "browser";
    set({
      browserRunning: false,
      browserInitialUrl: null,
      browserCurrentUrl: "",
      ...(wasOnBrowser ? { activeScreen: "home" } : {}),
    });
    ps5Audio.setAmbientSuspended(Boolean(get().runningGame));
  },

  setRunningInstaller: (info) => set({ runningInstaller: info }),

  stopRunningInstaller: async () => {
    ps5Audio.playBack();
    if (isTauriRuntime()) {
      try {
        await api.stopRunningInstaller();
      } catch (e) {
        console.error(e);
      }
    }
    set({ runningInstaller: null });
  },

  requestTorrentImport: (req) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(false);
    }
    set({ pendingTorrentImport: req });
  },

  closeTorrentImportModal: () => {
    set({ pendingTorrentImport: null });
    if (get().activeScreen === "browser" && !get().controlCenterOpen && isTauriRuntime()) {
      void api.browserSetVisible(true);
    }
  },

  confirmTorrentImport: async (downloadDir, onlyFiles) => {
    const req = get().pendingTorrentImport;
    set({ pendingTorrentImport: null });
    if (!req) return;
    // Always open PrimeTorrent so the user immediately sees their live download progress!
    if (get().activeScreen !== "torrents") {
      get().setActiveScreen("torrents");
    }
    if (req.kind === "magnet") {
      await get().addMagnetToTransmission(req.value, downloadDir);
    } else {
      await get().addFileToTransmission(req.value, downloadDir, onlyFiles);
    }
  },

  setControlCenterOpen: (open) => {
    ps5Audio.playControlCenter(open);
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(!open);
    }
    set({
      controlCenterOpen: open,
      ...(open
        ? {}
        : {
            controlCenterSummonedInGame: false,
            controlCenterInitialPanel: null,
            inGameOverlayBackdrop: null,
          }),
    });
  },

  openPowerMenu: () => {
    ps5Audio.playControlCenter(true);
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(false);
    }
    set({
      controlCenterOpen: true,
      controlCenterInitialPanel: "power",
    });
  },

  clearControlCenterInitialPanel: () => set({ controlCenterInitialPanel: null }),

  openInGameOverlay: () => {
    ps5Audio.playControlCenter(true);
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(false);
    }
    set({
      controlCenterOpen: true,
      controlCenterSummonedInGame: Boolean(get().runningGame),
    });
  },

  setInGameOverlayBackdrop: (url) => set({ inGameOverlayBackdrop: url }),

  unlockPrimeStationInGame: () => {
    ps5Audio.playSelect();
    set({
      inGameUiUnlocked: true,
      controlCenterOpen: false,
      controlCenterSummonedInGame: false,
      inGameOverlayBackdrop: null,
    });
  },

  setDonateModalOpen: (open, mode, provider) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(!open);
    }
    set((state) => ({
      donateModalOpen: open,
      donateModalMode: open ? (mode ?? "manual") : "manual",
      donateInitialProvider: open ? (provider ?? state.donateInitialProvider) : state.donateInitialProvider,
      controlCenterOpen: false,
    }));
  },

  setOnboardingOpen: (open) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(!open);
    }
    set({ onboardingOpen: open, controlCenterOpen: false });
  },

  setTelemetryHistoryOpen: (open) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(!open);
    }
    set({ telemetryHistoryOpen: open, controlCenterOpen: false });
    if (open) {
      void get().pollTelemetryHistory();
    }
  },

  openAddGameModal: (initialExe = null) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(false);
    }
    set({ addGameModalOpen: true, addGameInitialExe: initialExe, controlCenterOpen: false });
  },

  closeAddGameModal: () => {
    set({ addGameModalOpen: false, addGameInitialExe: null });
    if (get().activeScreen === "browser" && !get().controlCenterOpen && isTauriRuntime()) {
      void api.browserSetVisible(true);
    }
  },

  setGameOptionsGameId: (id) => set({ gameOptionsGameId: id }),
  setFeatureSetupOpen: (open) => set({ featureSetupOpen: open }),
  setProfileSwitcherOpen: (open) => set({ profileSwitcherOpen: open }),
  setProfileSyncState: (ev) => set({ profileSyncState: ev }),
  setProfileVaultConflicts: (conflicts) => set({ profileVaultConflicts: conflicts }),
  markProfilePickedThisSession: () => set({ profilePickedThisSession: true }),

  switchUserProfile: async (profileId) => {
    const s = get().settings;
    const profiles = s.profiles ?? [];
    const target = profiles.find((p) => p.id === profileId);
    if (!target) return;
    const isHu = s.language === "hu";
    const switchingAway = s.activeProfileId !== target.id;
    const currentProf = profiles.find((p) => p.id === s.activeProfileId);

    set({ profileSwitcherOpen: false });

    if (isTauriRuntime()) {
      set({
        profileSyncState: {
          active: true,
          phase: switchingAway ? "logout" : "restore",
          profileName: currentProf?.name || s.userName,
          targetProfileName: target.name,
          currentGame: null,
          done: 0,
          total: 1,
        },
      });
      try {
        const res = await api.switchProfileWithSync(target.id);
        await get().updateSettings({
          activeProfileId: target.id,
          userName: target.name,
          avatarColor: target.avatarColor,
          appearance: {
            ...s.appearance,
            wallpaperPreset: target.wallpaperPreset as AppSettings["appearance"]["wallpaperPreset"],
            accentColor: target.accentColor,
          },
          dualsense: {
            ...s.dualsense,
            lightbarColor: target.controllerLightbarColor,
            p2LightbarColor: target.controllerP2Color,
            speakerVolume: target.controllerSpeakerVolume,
          },
        });
        set({
          profilePickedThisSession: true,
          profileSyncState: null,
          profileVaultConflicts: res.vaultConflicts ?? [],
        });
        void get().loadCapturedMedia();
        if (switchingAway || res.restoredCount > 0) {
          get().pushToast({
            title: isHu ? `Üdv, ${target.name}!` : `Welcome, ${target.name}!`,
            subtitle: isHu
              ? `${res.backedUpCount} mentés elmentve • ${res.restoredCount} betöltve${res.vaultConflicts?.length ? ` • ${res.vaultConflicts.length} Vault eltérés!` : ""}`
              : `${res.backedUpCount} saved • ${res.restoredCount} restored${res.vaultConflicts?.length ? ` • ${res.vaultConflicts.length} Vault conflict(s)!` : ""}`,
            kind: res.vaultConflicts?.length ? "warning" : "success",
          });
        }
        return;
      } catch (e) {
        set({ profileSyncState: null });
        get().pushToast({
          title: isHu ? "Profil szinkronizálási hiba" : "Profile Sync Error",
          subtitle: String(e),
          kind: "warning",
        });
      }
    }

    await get().updateSettings({
      activeProfileId: target.id,
      userName: target.name,
      avatarColor: target.avatarColor,
      appearance: {
        ...s.appearance,
        wallpaperPreset: target.wallpaperPreset as AppSettings["appearance"]["wallpaperPreset"],
        accentColor: target.accentColor,
      },
      dualsense: {
        ...s.dualsense,
        lightbarColor: target.controllerLightbarColor,
        p2LightbarColor: target.controllerP2Color,
        speakerVolume: target.controllerSpeakerVolume,
      },
    });
    set({ profilePickedThisSession: true, profileSwitcherOpen: false });
  },

  logoutToProfilePicker: async () => {
    const s = get().settings;
    const currentProf = (s.profiles ?? []).find((p) => p.id === s.activeProfileId);
    set({ controlCenterOpen: false });
    if (isTauriRuntime()) {
      set({
        profileSyncState: {
          active: true,
          phase: "logout",
          profileName: currentProf?.name || s.userName,
          targetProfileName: null,
          currentGame: null,
          done: 0,
          total: 1,
        },
      });
      try {
        await api.backupActiveProfileOnLogout();
      } catch {
        // Never block logout on sync failure
      }
      await new Promise((r) => window.setTimeout(r, 420));
      set({ profileSyncState: null });
    }
    set({ profileSwitcherOpen: true });
  },

  exitAppWithBackup: async (powerAction) => {
    const s = get().settings;
    const currentProf = (s.profiles ?? []).find((p) => p.id === s.activeProfileId);
    set({ controlCenterOpen: false });
    if (!isTauriRuntime()) return;
    set({
      profileSyncState: {
        active: true,
        phase: "logout",
        profileName: currentProf?.name || s.userName,
        targetProfileName: null,
        currentGame: null,
        done: 0,
        total: 1,
      },
    });
    try {
      await api.backupActiveProfileOnLogout();
    } catch {
      // Never block shutdown/exit on sync failure
    }
    await new Promise((r) => window.setTimeout(r, 380));
    if (powerAction) {
      await api.systemPower(powerAction).catch(() => {});
      set({ profileSyncState: null });
    } else {
      await api.exitApp();
    }
  },

  saveUserProfile: async (profile) => {
    const s = get().settings;
    const list = [...(s.profiles ?? [])];
    const idx = list.findIndex((p) => p.id === profile.id);
    if (idx >= 0) {
      list[idx] = profile;
    } else {
      list.push(profile);
    }
    const patch: Partial<AppSettings> = { profiles: list };
    if (s.activeProfileId === profile.id) {
      patch.userName = profile.name;
      patch.avatarColor = profile.avatarColor;
      patch.appearance = {
        ...s.appearance,
        wallpaperPreset: profile.wallpaperPreset as AppSettings["appearance"]["wallpaperPreset"],
        accentColor: profile.accentColor,
      };
      patch.dualsense = {
        ...s.dualsense,
        lightbarColor: profile.controllerLightbarColor,
        p2LightbarColor: profile.controllerP2Color,
        speakerVolume: profile.controllerSpeakerVolume,
      };
    }
    await get().updateSettings(patch);
  },

  deleteUserProfile: async (profileId) => {
    const s = get().settings;
    const list = (s.profiles ?? []).filter((p) => p.id !== profileId);
    if (list.length === 0) return;
    const nextActive =
      (s.activeProfileId === profileId ? list[0].id : s.activeProfileId) ?? list[0].id;
    await get().updateSettings({ profiles: list, activeProfileId: nextActive });
    if (s.activeProfileId === profileId) {
      await get().switchUserProfile(nextActive);
    }
  },

  loadCapturedMedia: async (gameId) => {
    if (!isTauriRuntime()) return;
    const reqSeq = ++mediaRefreshSeq;
    // Step 1 (0ms instant): Always show local captured media IMMEDIATELY with zero blocking!
    try {
      const localItems = await api.listCapturedMedia(gameId ?? null);
      if (reqSeq !== mediaRefreshSeq) return;
      if (!gameId) {
        set({ capturedMedia: localItems });
      } else {
        set((s) => ({
          capturedMedia: [
            ...localItems,
            ...s.capturedMedia.filter((m) => m.gameId !== gameId),
          ],
        }));
      }
    } catch {}

    // Step 2 (Non-blocking background Vault refresh): If Save Vault is enabled, fetch fresh remote
    // items asynchronously with a subtle "Betöltés..." preloader — NEVER freezes UI or navigation!
    if (!get().settings.saveVault?.enabled) {
      set({ capturedMediaLoading: false, vaultMediaOnline: null });
      return;
    }

    set({ capturedMediaLoading: true });
    try {
      const res = await api.refreshVaultMedia(gameId ?? null);
      if (reqSeq !== mediaRefreshSeq) return;
      if (!gameId) {
        set({
          capturedMedia: res.items,
          vaultMediaOnline: res.vaultEnabled ? res.vaultOnline : null,
          capturedMediaLoading: false,
        });
      } else {
        set((s) => ({
          capturedMedia: [
            ...res.items,
            ...s.capturedMedia.filter((m) => m.gameId !== gameId),
          ],
          vaultMediaOnline: res.vaultEnabled ? res.vaultOnline : null,
          capturedMediaLoading: false,
        }));
      }
    } catch {
      if (reqSeq === mediaRefreshSeq) {
        set({ capturedMediaLoading: false, vaultMediaOnline: false });
      }
    }
  },

  pushCapturedMedia: (item) =>
    set((s) => ({
      capturedMedia: [item, ...s.capturedMedia.filter((m) => m.id !== item.id)],
    })),

  captureScreenshot: async (gameId, gameTitle) => {
    if (!isTauriRuntime()) return null;
    try {
      const item = await api.captureScreenshot(gameId ?? null, gameTitle ?? null);
      get().pushCapturedMedia(item);
      return item;
    } catch (e) {
      const isHu = get().settings.language === "hu";
      const code = String(e).trim();
      const subtitle =
        code === "SCREENSHOT_DISABLED"
          ? isHu
            ? "A Screenshot funkció ki van kapcsolva a Beállításokban."
            : "Screenshots are disabled in Settings."
          : code;
      get().pushToast({
        title: isHu ? "Screenshot sikertelen" : "Screenshot Failed",
        subtitle,
        kind: "warning",
      });
      return null;
    }
  },

  saveInstantReplay: async (gameId, gameTitle) => {
    if (!isTauriRuntime()) return null;
    try {
      const item = await api.saveInstantReplay(gameId ?? null, gameTitle ?? null);
      get().pushCapturedMedia(item);
      return item;
    } catch (e) {
      const isHu = get().settings.language === "hu";
      const code = String(e).trim();
      const subtitle =
        code === "REPLAY_DISABLED"
          ? isHu
            ? "Az Instant Replay ki van kapcsolva a Beállításokban."
            : "Instant Replay is disabled in Settings."
          : code === "FFMPEG_MISSING"
            ? isHu
              ? "Hiányzik az FFmpeg — telepítsd a Beállítások → Driverek vagy Rögzítés menüben."
              : "FFmpeg is not installed — install it in Settings → Drivers or Capture."
            : code === "REPLAY_NOT_ACTIVE"
              ? isHu
                ? "Az Instant Replay puffer indítása folyamatban — próbáld újra pár másodperc múlva."
                : "Instant Replay buffer is starting — try again in a few seconds."
              : code === "REPLAY_EMPTY"
                ? isHu
                  ? "A felvételi puffer éppen most indult el — próbáld újra 2 másodperc múlva."
                  : "Replay buffer just started — try again in 2 seconds."
                : code === "REPLAY_MUX_FAILED"
                  ? isHu
                    ? "A klip összeillesztése sikertelen volt — ellenőrizd a szabad tárhelyet."
                    : "Failed to save replay clip — check available disk space."
                  : code;
      get().pushToast({
        title: isHu ? "Instant Replay hiba" : "Instant Replay Error",
        subtitle,
        kind: "warning",
      });
      return null;
    }
  },

  deleteCapturedMedia: async (mediaId) => {
    if (isTauriRuntime()) {
      await api.deleteCapturedMedia(mediaId);
    }
    set((s) => ({
      capturedMedia: s.capturedMedia.filter((m) => m.id !== mediaId),
    }));
  },

  loadGameTrophies: async (gameId) => {
    if (!isTauriRuntime()) return null;
    try {
      const prog = await api.getGameTrophies(gameId);
      if (prog) {
        set((s) => ({
          trophiesByGame: { ...s.trophiesByGame, [gameId]: prog },
        }));
      }
      return prog;
    } catch {
      return null;
    }
  },

  setLastUnlockedTrophy: (ev) => set({ lastUnlockedTrophy: ev }),

  openTrophyModal: (gameId = null, fromInGame = false) => {
    set({
      trophyModalOpen: true,
      trophyModalGameId: gameId ?? get().lastUnlockedTrophy?.gameId ?? get().runningGame?.gameId ?? null,
      trophyModalFromInGame: fromInGame,
      controlCenterOpen: false,
    });
  },

  closeTrophyModal: () => {
    const wasFromInGame = get().trophyModalFromInGame;
    const isRunning = Boolean(get().runningGame && get().runningGame?.phase === "running");
    set({ trophyModalOpen: false, trophyModalFromInGame: false });
    if (wasFromInGame && isRunning) {
      void get().returnToGame();
    }
  },

  fetchGameHltb: async (gameId, force = false) => {
    if (!isTauriRuntime()) return null;
    try {
      const info = await api.fetchGameHltb(gameId, force);
      if (info) {
        set((s) => ({
          games: s.games.map((g) => (g.id === gameId ? { ...g, hltb: info } : g)),
        }));
      }
      return info;
    } catch {
      return null;
    }
  },

  loadVaultRecords: async () => {
    if (!isTauriRuntime()) return;
    try {
      const recs = await api.listVaultRecords();
      set({ vaultRecords: recs });
    } catch {}
  },
  setVaultTransfer: (progress) => set({ vaultTransfer: progress }),
  setTileCropGameId: (id) => set({ tileCropGameId: id }),
  setExePickerGameId: (id) => set({ exePickerGameId: id }),
  snoozeExePicker: (id) =>
    set((s) => ({
      exePickerSnoozed: s.exePickerSnoozed.includes(id) ? s.exePickerSnoozed : [...s.exePickerSnoozed, id],
    })),
  setGameExecutable: async (gameId, exePath) => {
    if (!isTauriRuntime()) {
      set((s) => ({
        games: s.games.map((g) =>
          g.id === gameId
            ? { ...g, executablePath: exePath ?? g.executablePath, exeUncertain: false, exeConfirmed: true }
            : g,
        ),
      }));
      return;
    }
    const updated = await api.setGameExecutable(gameId, exePath);
    set((s) => ({
      games: s.games.map((g) => (g.id === updated.id ? updated : g)),
    }));
  },

  saveGameTileCrop: async (gameId, crop) => {
    if (!isTauriRuntime()) {
      set((s) => ({
        games: s.games.map((g) => (g.id === gameId ? { ...g, tileCrop: crop } : g)),
      }));
      return;
    }
    const physW = Math.round(window.screen.width * (window.devicePixelRatio || 1));
    const physH = Math.round(window.screen.height * (window.devicePixelRatio || 1));
    const updated = await api.saveGameTileCrop(gameId, crop, physW, physH);
    set((s) => ({
      games: s.games.map((g) => (g.id === updated.id ? updated : g)),
    }));
  },

  openMetadataPicker: (req) => set({ metadataPicker: req }),
  closeMetadataPicker: () => set({ metadataPicker: null }),

  openVirtualKeyboard: (req) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(false);
    }
    set({ virtualKeyboard: req });
  },

  closeVirtualKeyboard: () => {
    set({ virtualKeyboard: null });
    if (get().activeScreen === "browser" && !get().controlCenterOpen && isTauriRuntime()) {
      void api.browserSetVisible(true);
    }
  },

  openFileBrowser: (req) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(false);
    }
    set({ fileBrowser: req });
  },

  closeFileBrowser: () => {
    set({ fileBrowser: null });
    if (get().activeScreen === "browser" && !get().controlCenterOpen && isTauriRuntime()) {
      void api.browserSetVisible(true);
    }
  },

  pushToast: (toast) => {
    const now = Date.now();
    const dedupeKey = `${toast.kind}|${toast.title.trim().toLowerCase()}|${(toast.subtitle ?? "").trim().toLowerCase()}`;
    const lastSeen = recentToastTimestamps.get(dedupeKey);
    if (lastSeen && now - lastSeen < TOAST_DEDUPE_MS) {
      return;
    }
    recentToastTimestamps.set(dedupeKey, now);
    // Prune stale dedupe keys
    for (const [k, ts] of recentToastTimestamps) {
      if (now - ts > 15_000) recentToastTimestamps.delete(k);
    }

    const id = `${now}-${Math.random().toString(36).slice(2, 7)}`;
    const item: ToastItem = { ...toast, id };

    const showItem = (nextItem: ToastItem) => {
      if (activeToastTimer !== null) {
        window.clearTimeout(activeToastTimer);
        activeToastTimer = null;
      }
      if (nextToastTimer !== null) {
        window.clearTimeout(nextToastTimer);
        nextToastTimer = null;
      }
      ps5Audio.playToast();
      set({ toasts: [nextItem] });
      activeToastTimer = window.setTimeout(() => {
        activeToastTimer = null;
        set({ toasts: [] });
        if (toastQueue.length > 0) {
          const upcoming = toastQueue.shift()!;
          nextToastTimer = window.setTimeout(() => {
            nextToastTimer = null;
            showItem(upcoming);
          }, TOAST_GAP_MS);
        }
      }, TOAST_VISIBLE_MS);
    };

    // Always append to Control Center notification history
    set((s) => ({
      notifications: [item, ...s.notifications].slice(0, 30),
    }));

    const current = get().toasts[0] ?? null;
    if (!current && nextToastTimer === null) {
      showItem(item);
      return;
    }

    // If a rapid same-category controller mode toggle (e.g. Mouse Mode <-> Controller Mode) or warning
    // arrives while one is already on screen, replace cleanly so ONLY 1 toast ever shows and stays fresh!
    if (current && current.kind === "controller" && item.kind === "controller") {
      showItem(item);
      return;
    }

    // Deduplicate against already queued items and keep queue bounded
    const alreadyQueued = toastQueue.some(
      (q) =>
        q.kind === item.kind &&
        q.title.trim().toLowerCase() === item.title.trim().toLowerCase() &&
        (q.subtitle ?? "").trim().toLowerCase() === (item.subtitle ?? "").trim().toLowerCase(),
    );
    if (!alreadyQueued) {
      if (toastQueue.length >= 4) toastQueue.shift();
      toastQueue.push(item);
    }
  },

  setHoldProgress: (holdProgress) =>
    set({ holdProgress: holdProgress?.active ? holdProgress : null }),

  checkDriverUpdates: async (silent = false) => {
    if (!isTauriRuntime()) return [];
    set({ driversChecking: true });
    try {
      const list = await api.checkDriverUpdates();
      set({ driverUpdates: list });
      const updates = list.filter((d) => d.updateAvailable);
      const isHu = get().settings.language === "hu";
      if (updates.length > 0) {
        const names = updates
          .map((u) => (u.latestVersion ? `${u.name} (${u.latestVersion})` : u.name))
          .join(", ");
        get().pushToast({
          title: isHu
            ? `Illesztőprogram-frissítés elérhető (${updates.length})`
            : `Driver Update Available (${updates.length})`,
          subtitle: names,
          kind: "info",
        });
      } else if (!silent) {
        get().pushToast({
          title: isHu
            ? "Minden illesztőprogram naprakész"
            : "All Drivers Are Up to Date",
          subtitle: isHu
            ? "GPU, ViGEmBus, kontroller és szenzor driverek ellenőrizve"
            : "GPU, ViGEmBus, controller, and sensor drivers checked",
          kind: "success",
        });
      }
      return list;
    } catch (e) {
      if (!silent) {
        get().pushToast({
          title: get().settings.language === "hu" ? "Driver ellenőrzés hiba" : "Driver Check Error",
          subtitle: String(e),
          kind: "warning",
        });
      }
      return get().driverUpdates;
    } finally {
      set({ driversChecking: false });
    }
  },

  clearNotifications: () => set({ notifications: [] }),

  setGames: (games) => set({ games }),
  setController: (controller) =>
    set((s) => ({
      controller,
      inputGlyphs:
        controller.inputGlyphs === "xbox" || controller.inputGlyphs === "playstation"
          ? controller.inputGlyphs
          : s.inputGlyphs,
    })),
  setInputGlyphs: (inputGlyphs) =>
    set((s) => (s.inputGlyphs === inputGlyphs ? s : { inputGlyphs })),
  setRunningGame: (runningGame) => {
    const perf = get().settings.performance;
    const muteForGame = Boolean(runningGame) && (!perf.gameModeEnabled || perf.suspendAudioInGame);
    ps5Audio.setAmbientSuspended(muteForGame || get().activeScreen === "browser");
    set({
      runningGame,
      inGameUiUnlocked: false,
      ...(runningGame ? { controlCenterOpen: false, controlCenterSummonedInGame: false } : {}),
    });
  },
  pushGameErrorDialog: (dlg) =>
    set((s) => ({
      gameErrorDialogs: s.gameErrorDialogs.some((d) => d.hwnd === dlg.hwnd)
        ? s.gameErrorDialogs
        : [...s.gameErrorDialogs, dlg],
    })),
  dismissGameErrorDialog: (hwnd) =>
    set((s) => ({
      gameErrorDialogs: s.gameErrorDialogs.filter((d) => d.hwnd !== hwnd),
    })),
  clearGameErrorDialogs: () => set({ gameErrorDialogs: [] }),
  setUpdateProgress: (updateProgress) => set({ updateProgress }),
  setUpdateModalOpen: (updateModalOpen) => set({ updateModalOpen }),

  updateSettings: async (patch) => {
    const prevLang = get().settings.language;
    const prevPortals = JSON.stringify(get().settings.newsPortals);
    const prevCustomFeeds = JSON.stringify(get().settings.customNewsFeeds);
    const merged: AppSettings = {
      ...get().settings,
      ...patch,
      dualsense: {
        ...get().settings.dualsense,
        ...(patch.dualsense ?? {}),
      },
      transmission: {
        ...get().settings.transmission,
        ...(patch.transmission ?? {}),
      },
      widgets: {
        ...get().settings.widgets,
        ...(patch.widgets ?? {}),
      },
      appearance: {
        ...get().settings.appearance,
        ...(patch.appearance ?? {}),
      },
      performance: {
        ...get().settings.performance,
        ...(patch.performance ?? {}),
      },
      diagnosticOverlay: {
        ...get().settings.diagnosticOverlay,
        ...(patch.diagnosticOverlay ?? {}),
      },
      ...(patch.capture
        ? {
            capture: {
              ...get().settings.capture,
              ...patch.capture,
            } as NonNullable<AppSettings["capture"]>,
          }
        : {}),
      ...(patch.trophies
        ? {
            trophies: {
              ...get().settings.trophies,
              ...patch.trophies,
            } as NonNullable<AppSettings["trophies"]>,
          }
        : {}),
      ...(patch.oledProtection
        ? {
            oledProtection: {
              ...get().settings.oledProtection,
              ...patch.oledProtection,
            } as NonNullable<AppSettings["oledProtection"]>,
          }
        : {}),
      ...(patch.saveVault
        ? {
            saveVault: {
              ...get().settings.saveVault,
              ...patch.saveVault,
            } as NonNullable<AppSettings["saveVault"]>,
          }
        : {}),
      ...(patch.discordRpc
        ? {
            discordRpc: {
              ...get().settings.discordRpc,
              ...patch.discordRpc,
            } as NonNullable<AppSettings["discordRpc"]>,
          }
        : {}),
      ...(patch.trueConsoleBoot
        ? {
            trueConsoleBoot: {
              ...get().settings.trueConsoleBoot,
              ...patch.trueConsoleBoot,
            } as NonNullable<AppSettings["trueConsoleBoot"]>,
          }
        : {}),
      ...(patch.webPortal
        ? {
            webPortal: {
              ...get().settings.webPortal,
              ...patch.webPortal,
            } as NonNullable<AppSettings["webPortal"]>,
          }
        : {}),
    };
    ps5Audio.configure(
      merged.uiSoundsEnabled,
      merged.uiSoundVolume,
      merged.ambientMusicEnabled,
      merged.ambientMusicVolume,
      merged.bootSoundEnabled,
    );
    // Immediately update Zustand state optimistically & persist sequentially without overwriting newer state!
    set({ settings: merged });
    if (isTauriRuntime()) {
      settingsSaveQueue = settingsSaveQueue
        .then(async () => {
          await api.saveSettings(get().settings);
        })
        .catch((e) => {
          console.error("saveSettings failed:", e);
        });
      await settingsSaveQueue;
    }
    if (
      (patch.language && patch.language !== prevLang) ||
      (patch.newsPortals && JSON.stringify(patch.newsPortals) !== prevPortals) ||
      (patch.customNewsFeeds && JSON.stringify(patch.customNewsFeeds) !== prevCustomFeeds)
    ) {
      void get().fetchNews();
    }
  },

  scanLibrary: async () => {
    if (!isTauriRuntime() || get().isScanning) return;
    set({ isScanning: true });
    try {
      const summary = await api.scanLibrary();
      const games = await api.getGames();
      const t = getTranslations(get().settings.language);
      set({ games, isScanning: false });
      get().pushToast({
        title: t.toasts.scanComplete,
        subtitle:
          summary.newlyAdded > 0
            ? `${summary.newlyAdded} ${t.toasts.gamesAdded}`
            : t.toasts.noNewGames,
        kind: "success",
      });
    } catch (e) {
      set({ isScanning: false });
      get().pushToast({ title: "Scan failed", subtitle: String(e), kind: "warning" });
    }
  },

  clearAllGames: async () => {
    if (!isTauriRuntime()) {
      set({ games: [], selectedRibbonIndex: 0 });
      return;
    }
    try {
      await api.clearAllGames();
      const t = getTranslations(get().settings.language);
      set({ games: [], selectedRibbonIndex: 0 });
      get().pushToast({ title: t.toasts.libraryCleared, kind: "info" });
    } catch (e) {
      get().pushToast({ title: "Error", subtitle: String(e), kind: "warning" });
    }
  },

  addGameFromExe: async (exePath, title, selectedMatch) => {
    if (!isTauriRuntime()) return;
    set({ isScanning: true });
    try {
      let game = await api.addGameExecutable(exePath, selectedMatch?.title || title);
      if (selectedMatch) {
        game = await api.applyGameMetadataMatch(game.id, selectedMatch);
      }
      const games = await api.getGames();
      const t = getTranslations(get().settings.language);
      set({
        games,
        isScanning: false,
        selectedRibbonIndex: 2,
        activeScreen: "home",
        homeTab: "games",
      });
      get().pushToast({
        title: t.toasts.gameAdded,
        subtitle: game.title,
        kind: "success",
      });

      // If auto-match was uncertain or missing a cover and user didn't already hand-pick a match,
      // automatically open the interactive Database Match Picker so they can pick the exact game!
      if (!selectedMatch && (game.metadataUncertain || !game.coverPath)) {
        set({
          metadataPicker: {
            gameId: game.id,
            initialQuery: title?.trim() || game.title,
            uncertain: true,
          },
        });
      }
    } catch (e) {
      set({ isScanning: false });
      get().pushToast({ title: "Error", subtitle: String(e), kind: "warning" });
    }
  },

  launchGame: async (gameId) => {
    // If this exact game is ALREADY running, seamlessly return into the running game instead of relaunching!
    if (get().runningGame?.gameId === gameId) {
      await get().returnToGame();
      return;
    }
    const game = get().games.find((g) => g.id === gameId);
    if (!game) return;
    ps5Audio.playLaunch();
    if (!isTauriRuntime()) {
      set({
        runningGame: {
          gameId: game.id,
          title: game.title,
          pid: null,
          startedAt: new Date().toISOString(),
          phase: "launching",
        },
        gameErrorDialogs: [],
        inGameUiUnlocked: false,
        controlCenterOpen: false,
        controlCenterSummonedInGame: false,
      });
      return;
    }
    try {
      const info = await api.launchGame(gameId);
      const st = get();
      set({
        runningGame: info,
        gameErrorDialogs: [],
        inGameUiUnlocked: false,
        controlCenterOpen: false,
        controlCenterSummonedInGame: false,
        ...(st.activeScreen === "home" && st.homeTab === "games" && st.selectedRibbonIndex >= 2
          ? { selectedRibbonIndex: 2 }
          : {}),
      });
    } catch (e) {
      ps5Audio.playError();
      get().pushToast({
        title: game.title,
        subtitle: String(e),
        kind: "warning",
      });
    }
  },

  cancelGameLaunch: async () => {
    const t = getTranslations(get().settings.language);
    if (isTauriRuntime()) {
      try {
        await api.cancelGameLaunch();
      } catch (e) {
        console.error(e);
      }
    }
    set({
      runningGame: null,
      gameErrorDialogs: [],
      inGameUiUnlocked: false,
      controlCenterSummonedInGame: false,
    });
    get().pushToast({
      title: t.launchOverlay.cancelledToast,
      kind: "info",
    });
  },

  returnToGame: async () => {
    set({
      controlCenterOpen: false,
      controlCenterSummonedInGame: false,
      inGameUiUnlocked: false,
    });
    if (isTauriRuntime()) {
      try {
        await api.setInGameOverlayActive(false);
        await api.returnToRunningGame();
      } catch (e) {
        console.error(e);
      }
    }
  },

  stopRunningGame: async () => {
    if (!isTauriRuntime()) {
      set({
        runningGame: null,
        gameErrorDialogs: [],
        inGameUiUnlocked: false,
        controlCenterSummonedInGame: false,
      });
      return;
    }
    try {
      await api.stopRunningGame();
      set({
        runningGame: null,
        gameErrorDialogs: [],
        inGameUiUnlocked: false,
        controlCenterSummonedInGame: false,
      });
    } catch (e) {
      console.error(e);
    }
  },

  refreshMetadata: async (gameId, overrideQuery) => {
    if (!isTauriRuntime()) return;
    set({ isScanning: true });
    try {
      const updated = await api.refreshGameMetadata(gameId, overrideQuery);
      const games = await api.getGames();
      const t = getTranslations(get().settings.language);
      set({ games, isScanning: false });
      get().pushToast({
        title: t.toasts.metadataRefreshed,
        subtitle: updated.title,
        kind: "success",
      });
      if (updated.metadataUncertain || !updated.coverPath) {
        set({
          metadataPicker: {
            gameId: updated.id,
            initialQuery: overrideQuery?.trim() || updated.title,
            uncertain: true,
          },
        });
      }
    } catch (e) {
      set({ isScanning: false });
      get().pushToast({ title: "Metadata error", subtitle: String(e), kind: "warning" });
    }
  },

  applyGameMetadataMatch: async (gameId, candidate) => {
    if (!isTauriRuntime()) return;
    set({ isScanning: true });
    try {
      const updated = await api.applyGameMetadataMatch(gameId, candidate);
      const games = await api.getGames();
      const t = getTranslations(get().settings.language);
      set({ games, isScanning: false });
      get().pushToast({
        title: t.toasts.metadataRefreshed,
        subtitle: updated.title,
        kind: "success",
      });
    } catch (e) {
      set({ isScanning: false });
      get().pushToast({ title: "Metadata error", subtitle: String(e), kind: "warning" });
    }
  },

  setCustomArtwork: async (gameId, slot, path) => {
    if (!isTauriRuntime()) return;
    try {
      const updated = await api.setGameArtworkFile(gameId, slot, path);
      const games = await api.getGames();
      const t = getTranslations(get().settings.language);
      set({ games });
      get().pushToast({
        title: t.toasts.metadataRefreshed,
        subtitle: updated.title,
        kind: "success",
      });
    } catch (e) {
      get().pushToast({ title: "Artwork error", subtitle: String(e), kind: "warning" });
    }
  },

  saveGameChanges: async (game) => {
    if (!isTauriRuntime()) return;
    try {
      await api.updateGame(game);
      const games = await api.getGames();
      set({ games });
    } catch (e) {
      console.error(e);
    }
  },

  deleteGame: async (gameId) => {
    if (!isTauriRuntime()) return;
    try {
      await api.removeGame(gameId);
      const games = await api.getGames();
      set({ games, gameOptionsGameId: null });
    } catch (e) {
      console.error(e);
    }
  },

  excludeGame: async (gameId) => {
    if (!isTauriRuntime()) return;
    try {
      const gameTitle = get().games.find((g) => g.id === gameId)?.title ?? "";
      const savedSettings = await api.excludeGame(gameId);
      const games = await api.getGames();
      const t = getTranslations(get().settings.language);
      set({ settings: savedSettings, games, gameOptionsGameId: null });
      get().pushToast({
        title: t.toasts.gameExcluded,
        subtitle: gameTitle,
        kind: "info",
      });
    } catch (e) {
      get().pushToast({ title: "Error", subtitle: String(e), kind: "warning" });
    }
  },

  restoreExcludedGame: async (excludedId) => {
    if (!isTauriRuntime()) return;
    try {
      const savedSettings = await api.restoreExcludedGame(excludedId);
      const t = getTranslations(get().settings.language);
      set({ settings: savedSettings });
      get().pushToast({ title: t.toasts.gameRestored, kind: "success" });
    } catch (e) {
      console.error(e);
    }
  },

  addCustomBookmark: async (rawUrl, customTitle, accent = "#0070d1") => {
    const trimmed = rawUrl.trim();
    if (!trimmed) return;
    const url =
      trimmed.startsWith("http://") || trimmed.startsWith("https://")
        ? trimmed
        : `https://${trimmed}`;

    let fallbackTitle = trimmed.replace(/^https?:\/\/(www\.)?/, "").split("/")[0];
    try {
      const host = new URL(url).hostname.replace(/^www\./, "");
      fallbackTitle = host;
    } catch {
      // keep fallbackTitle
    }

    const entry: BrowserBookmark = {
      id: `custom-${Date.now()}`,
      title: customTitle?.trim() || fallbackTitle,
      url,
      category: "media",
      accent,
      custom: true,
    };

    const next = [...get().bookmarks, entry];
    set({ bookmarks: next });
    if (isTauriRuntime()) {
      await api.saveBookmarks(next);
    }
    const t = getTranslations(get().settings.language);
    get().pushToast({
      title: t.toasts.bookmarkAdded,
      subtitle: entry.title,
      kind: "success",
    });
  },

  removeBookmark: async (bookmarkId) => {
    const next = get().bookmarks.filter((b) => b.id !== bookmarkId);
    set({ bookmarks: next });
    if (isTauriRuntime()) {
      await api.saveBookmarks(next);
    }
  },

  fetchNews: async () => {
    if (!isTauriRuntime()) return;
    set({ newsLoading: true });
    try {
      const items = await api.getGamingNews(get().settings.language);
      set({ news: items, newsLoading: false });
    } catch {
      set({ newsLoading: false });
    }
  },

  fetchTrailers: async () => {
    if (!isTauriRuntime()) return;
    set({ trailersLoading: true });
    try {
      const items = await api.getGameTrailers();
      set({ trailers: items, trailersLoading: false });
    } catch {
      set({ trailersLoading: false });
    }
  },

  ensureGameVideos: async (gameId: string) => {
    if (!isTauriRuntime()) return;
    const g = get().games.find((x) => x.id === gameId);
    if (!g || (g.videos && g.videos.length > 0)) return;
    try {
      await api.ensureGameVideos(gameId);
    } catch {
      // ignore transient network errors
    }
  },

  fetchHardwareHistory: async () => {
    if (!isTauriRuntime()) return;
    try {
      const hist = await api.getHardwareHistory();
      const hasUnseen = Boolean(hist.latestChange && !hist.latestChange.dismissed);
      set({
        hardwareHistory: hist,
        ...(hasUnseen ? { hardwareChangeModalOpen: true } : {}),
      });
    } catch {
      // ignore
    }
  },

  onHardwareChanged: (ev: HardwareChangeEvent) => {
    const st = get();
    const isHu = st.settings.language === "hu";
    set((prev) => ({
      hardwareHistory: prev.hardwareHistory
        ? { ...prev.hardwareHistory, latestChange: ev }
        : { currentProfile: null, previousProfiles: [], latestChange: ev },
      hardwareChangeModalOpen: true,
    }));
    const subtitle = ev.gpuChanged
      ? `${ev.previousGpu} → ${ev.newGpu}`
      : ev.cpuChanged
        ? `${ev.previousCpu} → ${ev.newCpu}`
        : `${Math.round(ev.previousRamGb)} GB → ${Math.round(ev.newRamGb)} GB RAM`;
    st.pushToast({
      title: isHu ? "Hardverváltozás észlelve!" : "Hardware Change Detected!",
      subtitle,
      kind: "success",
    });
  },

  openHardwareChangeModal: () => set({ hardwareChangeModalOpen: true }),
  closeHardwareChangeModal: () => set({ hardwareChangeModalOpen: false }),
  dismissHardwareChange: async () => {
    set({ hardwareChangeModalOpen: false });
    if (isTauriRuntime()) {
      try {
        const hist = await api.dismissHardwareChange();
        set({ hardwareHistory: hist });
      } catch {
        // ignore
      }
    }
  },

  openVideoPlayer: (tracks, initialIndex = 0) => {
    if (!tracks.length) return;
    set({
      videoPlayer: {
        tracks,
        initialIndex: Math.max(0, Math.min(initialIndex, tracks.length - 1)),
      },
    });
  },

  closeVideoPlayer: () => set({ videoPlayer: null }),

  pollTransmission: async () => {
    if (!isTauriRuntime()) return;
    try {
      const tx = await api.transmissionGetState();
      set({ transmission: tx });
    } catch {
      // keep previous state silently
    }
  },

  applyTorrentSettings: async () => {
    if (!isTauriRuntime()) return;
    try {
      await api.transmissionApplySettings();
      await get().pollTransmission();
      const t = getTranslations(get().settings.language);
      get().pushToast({ title: t.toasts.torrentApplied, kind: "success" });
    } catch (e) {
      get().pushToast({ title: "PrimeTorrent", subtitle: String(e), kind: "warning" });
    }
  },

  moveTorrentQueue: async (hash, direction) => {
    if (!isTauriRuntime()) return;
    try {
      await api.transmissionMoveQueue(hash, direction);
      await get().pollTransmission();
    } catch (e) {
      get().pushToast({ title: "PrimeTorrent", subtitle: String(e), kind: "warning" });
    }
  },

  pollTelemetry: async () => {
    if (!isTauriRuntime()) return;
    try {
      const tel = await api.getTelemetry();
      set({ telemetry: tel });
    } catch {
      // ignore transient errors
    }
  },

  pollTelemetryHistory: async () => {
    if (!isTauriRuntime()) return;
    try {
      const hist = await api.getTelemetryHistory();
      set({ telemetryHistory: hist });
    } catch {
      // ignore transient errors
    }
  },

  pollNetwork: async () => {
    if (!isTauriRuntime()) return;
    try {
      const net = await api.getNetworkStatus();
      set({ networkStatus: net });
    } catch {
      // ignore
    }
  },

  pollBluetooth: async () => {
    if (!isTauriRuntime()) return;
    try {
      const bt = await api.getBluetoothState();
      set({ bluetoothState: bt });
    } catch {
      // ignore
    }
  },

  disconnectBluetooth: async (deviceId, macAddress) => {
    if (!isTauriRuntime()) return;
    try {
      await api.bluetoothDisconnect(deviceId, macAddress);
      const t = getTranslations(get().settings.language);
      get().pushToast({ title: t.toasts.btDisconnected, kind: "info" });
      window.setTimeout(() => void get().pollBluetooth(), 900);
    } catch (e) {
      get().pushToast({ title: "Bluetooth", subtitle: String(e), kind: "warning" });
    }
  },

  removeBluetooth: async (deviceId, macAddress) => {
    if (!isTauriRuntime()) return;
    try {
      await api.bluetoothRemove(deviceId, macAddress);
      const t = getTranslations(get().settings.language);
      get().pushToast({ title: t.toasts.btForgotten, kind: "info" });
      window.setTimeout(() => void get().pollBluetooth(), 900);
    } catch (e) {
      get().pushToast({ title: "Bluetooth", subtitle: String(e), kind: "warning" });
    }
  },

  pollSystemAudio: async () => {
    if (!isTauriRuntime()) return;
    try {
      const audio = await api.getSystemAudio();
      set({ systemAudio: audio });
    } catch {
      // ignore
    }
  },

  setSystemVolume: async (percent) => {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    set((s) => ({
      systemAudio: s.systemAudio ? { ...s.systemAudio, volumePercent: clamped, muted: false } : null,
    }));
    if (isTauriRuntime()) {
      try {
        await api.setSystemVolume(clamped);
      } catch (e) {
        console.error(e);
      }
    }
  },

  setSystemMuted: async (muted) => {
    set((s) => ({
      systemAudio: s.systemAudio ? { ...s.systemAudio, muted } : null,
    }));
    if (isTauriRuntime()) {
      try {
        await api.setSystemMuted(muted);
      } catch (e) {
        console.error(e);
      }
    }
  },

  setDefaultAudioOutput: async (deviceId) => {
    if (!isTauriRuntime()) return;
    try {
      const updated = await api.setDefaultAudioOutput(deviceId);
      set({ systemAudio: updated });
      const isHu = get().settings.language === "hu";
      get().pushToast({
        title: isHu ? "Hangkimenet átváltva" : "Audio Output Switched",
        subtitle: updated.defaultDevice,
        kind: "success",
      });
    } catch (e) {
      get().pushToast({
        title: get().settings.language === "hu" ? "Hangkimenet hiba" : "Audio Switch Error",
        subtitle: String(e),
        kind: "warning",
      });
    }
  },

  toggleSystemMicMute: async () => {
    if (!isTauriRuntime()) return;
    try {
      const muted = await api.toggleSystemMicMute();
      set((s) => ({
        systemAudio: s.systemAudio ? { ...s.systemAudio, micMuted: muted } : null,
      }));
    } catch (e) {
      console.error(e);
    }
  },

  addMagnetToTransmission: async (magnet, downloadDir) => {
    if (!isTauriRuntime()) return;
    try {
      await api.transmissionAddMagnet(magnet, downloadDir || get().settings.transmission.downloadDir);
      const t = getTranslations(get().settings.language);
      get().pushToast({
        title: t.toasts.torrentAdded,
        subtitle: magnet.slice(0, 64),
        kind: "download",
      });
      void get().pollTransmission();
    } catch (e) {
      ps5Audio.playError();
      get().pushToast({
        title: "PrimeTorrent",
        subtitle: String(e),
        kind: "warning",
      });
    }
  },

  addFileToTransmission: async (filePath, downloadDir, onlyFiles) => {
    if (!isTauriRuntime()) return;
    try {
      await api.transmissionAddFile(
        filePath,
        downloadDir || get().settings.transmission.downloadDir,
        onlyFiles,
      );
      const t = getTranslations(get().settings.language);
      get().pushToast({
        title: t.toasts.torrentAdded,
        subtitle: filePath.split(/[\\/]/).pop() || filePath,
        kind: "download",
      });
      void get().pollTransmission();
    } catch (e) {
      ps5Audio.playError();
      get().pushToast({
        title: "PrimeTorrent",
        subtitle: String(e),
        kind: "warning",
      });
    }
  },

  checkForUpdates: async (silent = false, isStartup = false) => {
    if (!isTauriRuntime()) return;
    try {
      const info = await api.checkForUpdates();
      set({ updateInfo: info });
      const t = getTranslations(get().settings.language);
      const isHu = get().settings.language === "hu";
      if (info.updateAvailable) {
        const updateKey = `${info.latestVersion}#${info.latestBuildNumber || info.latestBuild}`;
        const alreadyNotified = get().lastNotifiedUpdateKey === updateKey;

        // Open Update Modal immediately on manual check OR initial startup check (when no game is running);
        // during mid-session background polling, show a crisp live slide-in notification without hijacking!
        if (!silent || (isStartup && !get().runningGame && !get().videoPlayer)) {
          set({ updateModalOpen: true });
        }
        if (!silent || !alreadyNotified) {
          set({ lastNotifiedUpdateKey: updateKey });
          ps5Audio.playToast();
          const buildBadge = info.latestBuildNumber
            ? `Build #${info.latestBuildNumber}`
            : info.latestBuild || "";
          get().pushToast({
            title: t.toasts.updateReady,
            subtitle: `v${info.latestVersion}${buildBadge ? ` • ${buildBadge}` : ""} — ${
              isHu ? "Beállítások → Rendszer" : "Settings → System"
            }`,
            kind: "info",
          });
        }
      } else if (!silent) {
        get().pushToast({
          title: t.settings.updatesTitle,
          subtitle: t.settings.upToDate,
          kind: "success",
        });
      }
    } catch (e) {
      if (!silent) {
        get().pushToast({
          title: "Update check failed",
          subtitle: String(e),
          kind: "warning",
        });
      }
    }
  },

  installUpdateNow: async () => {
    const info = get().updateInfo;
    if (!info?.downloadUrl || !info?.assetName || !isTauriRuntime()) return;
    set({ updateProgress: 1 });
    try {
      await api.installUpdate(info.downloadUrl, info.assetName);
      set({ updateProgress: 100 });
    } catch (e) {
      set({ updateProgress: null });
      get().pushToast({
        title: "Update failed",
        subtitle: String(e),
        kind: "warning",
      });
    }
  },

  syncAccentToDualSense: (hex) => {
    document.documentElement.style.setProperty("--ps-accent", hex);
    if (isTauriRuntime()) {
      void api.setDualSenseLightbar(hex);
    }
  },
}));
