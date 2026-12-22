import { create } from "zustand";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { api, isTauriRuntime } from "../lib/tauri";
import type {
  ActiveScreen,
  AppSettings,
  BrowserBookmark,
  ControllerStatus,
  FileBrowserRequest,
  Game,
  HardwareTelemetry,
  HomeTab,
  RunningGameInfo,
  SystemInfo,
  ToastItem,
  TransmissionState,
  UpdateInfo,
  VirtualKeyboardRequest,
} from "../types";

const DEFAULT_SETTINGS: AppSettings = {
  language: "en",
  userName: "Player 1",
  avatarColor: "#0070d1",
  startFullscreen: true,
  launchOnStartup: false,
  showBootSplash: true,
  uiSoundVolume: 0.85,
  ambientMusicEnabled: true,
  ambientMusicVolume: 0.25,
  scanFolders: [],
  steamgriddbApiKey: "",
  rawgApiKey: "",
  githubToken: "",
  autoCheckUpdates: true,
  dualsense: {
    enabled: true,
    lightbarMode: "game_sync",
    lightbarColor: "#0070d1",
    hapticsEnabled: true,
    adaptiveTriggersEnabled: true,
    touchpadMouseEnabled: true,
  },
  transmission: {
    engineMode: "builtin",
    autoStart: true,
    rpcUrl: "http://127.0.0.1:9091/transmission/rpc",
    username: "",
    password: "",
    downloadDir: "",
    autoScanCompleted: true,
  },
  widgets: {
    enabled: true,
    style: "cards",
    showCpu: true,
    showGpu: true,
    showRam: true,
    showStorage: true,
    showController: true,
    showTorrents: true,
    showClock: false,
  },
  demoMode: false,
};

const DEFAULT_CONTROLLER: ControllerStatus = {
  connected: false,
  name: "",
  isDualsense: false,
  connectionType: "none",
  batteryPercent: 100,
  charging: false,
  lightbarColor: "#0070d1",
};

const DEFAULT_TRANSMISSION: TransmissionState = {
  connected: false,
  daemonManaged: true,
  daemonAvailable: true,
  engineName: "PrimeStation BitTorrent",
  peerIdentity: "-PS1000- (PrimeStation 1.0.0)",
  version: "PrimeStation 1.0.0",
  downloadSpeed: 0,
  uploadSpeed: 0,
  activeCount: 0,
  pausedCount: 0,
  altSpeedEnabled: false,
  downloadDir: "",
  error: null,
  torrents: [],
};

interface PrimeStore {
  initialized: boolean;
  bootComplete: boolean;
  settings: AppSettings;
  games: Game[];
  bookmarks: BrowserBookmark[];
  controller: ControllerStatus;
  transmission: TransmissionState;
  systemInfo: SystemInfo | null;
  telemetry: HardwareTelemetry | null;
  runningGame: RunningGameInfo | null;
  updateInfo: UpdateInfo | null;
  updateProgress: number | null;

  activeScreen: ActiveScreen;
  homeTab: HomeTab;
  selectedRibbonIndex: number;
  selectedMediaIndex: number;
  browserInitialUrl: string | null;
  browserCurrentUrl: string;
  controlCenterOpen: boolean;
  donateModalOpen: boolean;
  gameOptionsGameId: string | null;
  virtualKeyboard: VirtualKeyboardRequest | null;
  fileBrowser: FileBrowserRequest | null;
  isScanning: boolean;
  notifications: ToastItem[];
  toasts: ToastItem[];

  initialize: () => Promise<void>;
  setBootComplete: (done: boolean) => void;
  replayBootSplash: () => void;
  setActiveScreen: (screen: ActiveScreen) => void;
  setHomeTab: (tab: HomeTab) => void;
  setSelectedRibbonIndex: (idx: number) => void;
  setSelectedMediaIndex: (idx: number) => void;
  openBrowserWithUrl: (url: string) => void;
  setBrowserCurrentUrl: (url: string) => void;
  setControlCenterOpen: (open: boolean) => void;
  setDonateModalOpen: (open: boolean) => void;
  setGameOptionsGameId: (id: string | null) => void;
  openVirtualKeyboard: (req: VirtualKeyboardRequest) => void;
  closeVirtualKeyboard: () => void;
  openFileBrowser: (req: FileBrowserRequest) => void;
  closeFileBrowser: () => void;

  pushToast: (toast: Omit<ToastItem, "id">) => void;
  clearNotifications: () => void;

  setGames: (games: Game[]) => void;
  setController: (status: ControllerStatus) => void;
  setRunningGame: (info: RunningGameInfo | null) => void;
  setUpdateProgress: (pct: number | null) => void;

  updateSettings: (patch: Partial<AppSettings>) => Promise<void>;
  scanLibrary: () => Promise<void>;
  loadShowcaseLibrary: () => Promise<void>;
  addGameFromExe: (exePath: string, title?: string) => Promise<void>;
  launchGame: (gameId: string) => Promise<void>;
  stopRunningGame: () => Promise<void>;
  refreshMetadata: (gameId: string, overrideQuery?: string) => Promise<void>;
  setCustomArtwork: (gameId: string, slot: "cover" | "hero" | "logo", path: string) => Promise<void>;
  saveGameChanges: (game: Game) => Promise<void>;
  deleteGame: (gameId: string) => Promise<void>;
  pollTransmission: () => Promise<void>;
  pollTelemetry: () => Promise<void>;
  addMagnetToTransmission: (magnet: string) => Promise<void>;
  checkForUpdates: (silent?: boolean) => Promise<void>;
  installUpdateNow: () => Promise<void>;
  syncAccentToDualSense: (hex: string) => void;
}

export const usePrimeStore = create<PrimeStore>((set, get) => ({
  initialized: false,
  bootComplete: false,
  settings: DEFAULT_SETTINGS,
  games: [],
  bookmarks: [],
  controller: DEFAULT_CONTROLLER,
  transmission: DEFAULT_TRANSMISSION,
  systemInfo: null,
  telemetry: null,
  runningGame: null,
  updateInfo: null,
  updateProgress: null,

  activeScreen: "home",
  homeTab: "games",
  selectedRibbonIndex: 1,
  selectedMediaIndex: 0,
  browserInitialUrl: null,
  browserCurrentUrl: "",
  controlCenterOpen: false,
  donateModalOpen: false,
  gameOptionsGameId: null,
  virtualKeyboard: null,
  fileBrowser: null,
  isScanning: false,
  notifications: [],
  toasts: [],

  initialize: async () => {
    if (!isTauriRuntime()) {
      set({
        initialized: true,
        bootComplete: true,
        bookmarks: [
          { id: "yt-tv", title: "YouTube", url: "https://www.youtube.com", category: "media", accent: "#ff0033" },
          { id: "twitch", title: "Twitch", url: "https://www.twitch.tv", category: "media", accent: "#9146ff" },
          { id: "netflix", title: "Netflix", url: "https://www.netflix.com", category: "media", accent: "#e50914" },
          { id: "spotify", title: "Spotify", url: "https://open.spotify.com", category: "media", accent: "#1db954" },
          { id: "steam-store", title: "Steam Store", url: "https://store.steampowered.com", category: "gaming", accent: "#1b9bf0" },
          { id: "google", title: "Google", url: "https://www.google.com", category: "web", accent: "#4285f4" },
        ],
      });
      return;
    }

    try {
      const [rawSettings, games, bookmarks, controller, systemInfo, runningGame, telemetry] =
        await Promise.all([
          api.getSettings(),
          api.getGames(),
          api.getBookmarks(),
          api.getControllerStatus(),
          api.getSystemInfo(),
          api.getRunningGame(),
          api.getTelemetry(),
        ]);

      const settings: AppSettings = {
        ...DEFAULT_SETTINGS,
        ...rawSettings,
        dualsense: { ...DEFAULT_SETTINGS.dualsense, ...(rawSettings.dualsense ?? {}) },
        transmission: { ...DEFAULT_SETTINGS.transmission, ...(rawSettings.transmission ?? {}) },
        widgets: { ...DEFAULT_SETTINGS.widgets, ...(rawSettings.widgets ?? {}) },
      };

      ps5Audio.configure(
        settings.uiSoundVolume,
        settings.ambientMusicEnabled,
        settings.ambientMusicVolume,
      );

      set({
        initialized: true,
        bootComplete: !settings.showBootSplash,
        settings,
        games,
        bookmarks,
        controller,
        systemInfo,
        runningGame,
        telemetry,
        selectedRibbonIndex: games.length > 0 ? 1 : 0,
      });

      if (games.length === 0 && systemInfo.platform === "windows") {
        void get().scanLibrary();
      }

      // Start/poll built-in PrimeStation BitTorrent engine automatically!
      void get().pollTransmission();

      if (settings.autoCheckUpdates) {
        void get().checkForUpdates(true);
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
    set({ activeScreen: screen, controlCenterOpen: false });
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
      donateModalOpen: false,
    });
  },

  setBrowserCurrentUrl: (url) => set({ browserCurrentUrl: url }),

  setControlCenterOpen: (open) => {
    ps5Audio.playControlCenter(open);
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(!open);
    }
    set({ controlCenterOpen: open });
  },

  setDonateModalOpen: (open) => {
    if (get().activeScreen === "browser" && isTauriRuntime()) {
      void api.browserSetVisible(!open);
    }
    set({ donateModalOpen: open, controlCenterOpen: false });
  },

  setGameOptionsGameId: (id) => set({ gameOptionsGameId: id }),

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
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    const item: ToastItem = { ...toast, id };
    ps5Audio.playToast();
    set((s) => ({
      toasts: [...s.toasts.slice(-3), item],
      notifications: [item, ...s.notifications].slice(0, 30),
    }));
    window.setTimeout(() => {
      set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
    }, 4500);
  },

  clearNotifications: () => set({ notifications: [] }),

  setGames: (games) => set({ games }),
  setController: (controller) => set({ controller }),
  setRunningGame: (runningGame) => {
    ps5Audio.setAmbientSuspended(Boolean(runningGame) || get().activeScreen === "browser");
    set({ runningGame });
  },
  setUpdateProgress: (updateProgress) => set({ updateProgress }),

  updateSettings: async (patch) => {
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
    };
    ps5Audio.configure(
      merged.uiSoundVolume,
      merged.ambientMusicEnabled,
      merged.ambientMusicVolume,
    );
    set({ settings: merged });
    if (isTauriRuntime()) {
      try {
        const saved = await api.saveSettings(merged);
        set({ settings: saved });
      } catch (e) {
        console.error("saveSettings failed:", e);
      }
    }
  },

  scanLibrary: async () => {
    if (!isTauriRuntime() || get().isScanning) return;
    set({ isScanning: true });
    try {
      const summary = await api.scanLibrary();
      const games = await api.getGames();
      const t = getTranslations(get().settings.language);
      set({ games, isScanning: false, selectedRibbonIndex: games.length > 0 ? 1 : 0 });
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

  loadShowcaseLibrary: async () => {
    if (!isTauriRuntime()) return;
    set({ isScanning: true });
    try {
      const games = await api.loadShowcaseLibrary();
      set({ games, isScanning: false, selectedRibbonIndex: 1 });
      const t = getTranslations(get().settings.language);
      get().pushToast({
        title: t.toasts.scanComplete,
        subtitle: `${games.length} titles ready — fetching HD art`,
        kind: "success",
      });
    } catch (e) {
      set({ isScanning: false });
      get().pushToast({ title: "Error", subtitle: String(e), kind: "warning" });
    }
  },

  addGameFromExe: async (exePath, title) => {
    if (!isTauriRuntime()) return;
    set({ isScanning: true });
    try {
      const game = await api.addGameExecutable(exePath, title);
      const games = await api.getGames();
      const t = getTranslations(get().settings.language);
      set({ games, isScanning: false, selectedRibbonIndex: 1, activeScreen: "home", homeTab: "games" });
      get().pushToast({
        title: t.toasts.gameAdded,
        subtitle: game.title,
        kind: "success",
      });
    } catch (e) {
      set({ isScanning: false });
      get().pushToast({ title: "Error", subtitle: String(e), kind: "warning" });
    }
  },

  launchGame: async (gameId) => {
    const game = get().games.find((g) => g.id === gameId);
    if (!game) return;
    ps5Audio.playLaunch();
    if (!isTauriRuntime()) {
      get().pushToast({ title: "Preview Mode", subtitle: game.title, kind: "info" });
      return;
    }
    try {
      const info = await api.launchGame(gameId);
      const t = getTranslations(get().settings.language);
      set({ runningGame: info });
      get().pushToast({
        title: t.toasts.gameLaunched,
        subtitle: game.title,
        kind: "info",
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

  stopRunningGame: async () => {
    if (!isTauriRuntime()) return;
    try {
      await api.stopRunningGame();
      set({ runningGame: null });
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

  pollTransmission: async () => {
    if (!isTauriRuntime()) return;
    try {
      const tx = await api.transmissionGetState();
      set({ transmission: tx });
    } catch {
      // keep previous state silently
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

  addMagnetToTransmission: async (magnet) => {
    if (!isTauriRuntime()) return;
    try {
      await api.transmissionAddMagnet(magnet, get().settings.transmission.downloadDir);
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

  checkForUpdates: async (silent = false) => {
    if (!isTauriRuntime()) return;
    try {
      const info = await api.checkForUpdates();
      set({ updateInfo: info });
      const t = getTranslations(get().settings.language);
      if (info.updateAvailable) {
        get().pushToast({
          title: t.toasts.updateReady,
          subtitle: `v${info.latestVersion} — ${info.releaseName}`,
          kind: "info",
        });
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
