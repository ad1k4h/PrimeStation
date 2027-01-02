import React, { useCallback, useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import {
  Activity,
  ArrowLeft,
  Ban,
  Bluetooth,
  Cpu,
  Download,
  ExternalLink,
  FileText,
  Flame,
  FolderOpen,
  FolderPlus,
  Gamepad2,
  Gauge,
  Globe,
  HardDrive,
  Headphones,
  Heart,
  Image,
  Keyboard,
  Lock,
  Maximize2,
  Monitor,
  Network,
  Newspaper,
  Palette,
  Play,
  Plus,
  Power,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Thermometer,
  Trash2,
  Unlink,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
  X,
  Zap,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { EULA_CONTENT } from "../data/eula";
import { RemoteControllerBadge } from "./RemoteControllerBadge";
import { getTranslations } from "../i18n";
import {
  controllerBus,
  DEFAULT_MOUSE_MODE_COMBO,
  DEFAULT_MOUSE_MODE_HOLD_SECONDS,
  formatHoldSeconds,
  formatMouseModeCombo,
  MOUSE_MODE_BUTTON_OPTIONS,
  MOUSE_MODE_PRESETS,
  useConsoleInput,
} from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusFirstIn,
  getCurrentSpatialFocus,
  moveSpatialFocus,
  resetSpatialMemory,
  setSpatialFocus,
} from "../input/spatialNav";
import { api, isTauriRuntime, resolveAssetUrl, safeListen } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type {
  BluetoothDevice,
  DiagnosticLogsInfo,
  DriverUpdateItem,
  OnlineWallpaper,
  SavedBrowserLoginInfo,
  VirtualControllerDriverStatus,
  WifiNetwork,
} from "../types";
import { LIVE_WALLPAPER_PRESETS, WALLPAPER_PRESETS } from "./AmbientBackdrop";
import { BottomHintBar } from "./BottomHintBar";
import { BrandIcon } from "./BrandIcons";
import { ChangelogView } from "./ChangelogView";
import { ConsoleExtrasSettings } from "./ConsoleExtrasSettings";
import { ProfileAvatar } from "./ProfileAvatar";
import { PrimeLogo, PSButtonGlyph } from "./PS5Icons";
import { ControllerBatteryBadge } from "./TopBar";
import { WebPortalSettings } from "./WebPortalSettings";

type CatKey =
  | "general"
  | "appearance"
  | "performance"
  | "overlay"
  | "widgets"
  | "news"
  | "display"
  | "library"
  | "network"
  | "bluetooth"
  | "dualsense"
  | "audio"
  | "transmission"
  | "web_portal"
  | "console_extras"
  | "system";

const CATEGORIES: Array<{ key: CatKey; icon: React.ComponentType<{ className?: string }> }> = [
  { key: "general", icon: Globe },
  { key: "appearance", icon: Palette },
  { key: "performance", icon: Zap },
  { key: "overlay", icon: Gauge },
  { key: "widgets", icon: Activity },
  { key: "news", icon: Newspaper },
  { key: "display", icon: Monitor },
  { key: "library", icon: FolderPlus },
  { key: "network", icon: Wifi },
  { key: "bluetooth", icon: Bluetooth },
  { key: "dualsense", icon: Gamepad2 },
  { key: "audio", icon: Volume2 },
  { key: "transmission", icon: Download },
  { key: "web_portal", icon: Globe },
  { key: "console_extras", icon: Sparkles },
  { key: "system", icon: Cpu },
];

const OVERLAY_BG_COLORS = ["#060912", "#000000", "#0b162a", "#14091d", "#071a14", "#1a1207"];

const ACCENT_COLORS = ["#0070d1", "#38bdf8", "#a855f7", "#ec4899", "#e11d48", "#f59e0b", "#10b981", "#e2e8f0"];

/** Hoisted outside SettingsScreen so toggling NEVER unmounts/remounts the button & preserves controller focus! */
const ToggleRow: React.FC<{
  title: string;
  desc?: string;
  checked: boolean;
  onToggle: () => void;
}> = ({ title, desc, checked, onToggle }) => (
  <button
    onClick={() => {
      ps5Audio.playSelect();
      onToggle();
    }}
    className="w-full p-5 rounded-2xl bg-white/[0.06] hover:bg-white/[0.11] border border-white/10 flex items-center justify-between gap-6 text-left transition cursor-pointer"
  >
    <div>
      <p className="text-base font-medium text-white">{title}</p>
      {desc && <p className="text-xs text-white/55 mt-1 leading-relaxed">{desc}</p>}
    </div>
    <div
      className={`w-13 h-7 rounded-full p-1 transition-colors shrink-0 ${
        checked ? "bg-sky-500" : "bg-white/20"
      }`}
    >
      <div
        className={`w-5 h-5 rounded-full bg-white shadow transition-transform ${
          checked ? "translate-x-6" : "translate-x-0"
        }`}
      />
    </div>
  </button>
);

export const SettingsScreen: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const setDonateModalOpen = usePrimeStore((s) => s.setDonateModalOpen);
  const openPowerMenu = usePrimeStore((s) => s.openPowerMenu);
  const replayBootSplash = usePrimeStore((s) => s.replayBootSplash);
  const setOnboardingOpen = usePrimeStore((s) => s.setOnboardingOpen);
  const setProfileSwitcherOpen = usePrimeStore((s) => s.setProfileSwitcherOpen);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const openAddGameModal = usePrimeStore((s) => s.openAddGameModal);
  const scanLibrary = usePrimeStore((s) => s.scanLibrary);
  const clearAllGames = usePrimeStore((s) => s.clearAllGames);
  const restoreExcludedGame = usePrimeStore((s) => s.restoreExcludedGame);
  const applyTorrentSettings = usePrimeStore((s) => s.applyTorrentSettings);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const controller = usePrimeStore((s) => s.controller);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const networkStatus = usePrimeStore((s) => s.networkStatus);
  const pollNetwork = usePrimeStore((s) => s.pollNetwork);
  const bluetoothState = usePrimeStore((s) => s.bluetoothState);
  const pollBluetooth = usePrimeStore((s) => s.pollBluetooth);
  const disconnectBluetooth = usePrimeStore((s) => s.disconnectBluetooth);
  const removeBluetooth = usePrimeStore((s) => s.removeBluetooth);
  const newsPortalsCatalog = usePrimeStore((s) => s.newsPortals);
  const systemAudio = usePrimeStore((s) => s.systemAudio);
  const pollSystemAudio = usePrimeStore((s) => s.pollSystemAudio);
  const setSystemVolume = usePrimeStore((s) => s.setSystemVolume);
  const setSystemMuted = usePrimeStore((s) => s.setSystemMuted);
  const updateInfo = usePrimeStore((s) => s.updateInfo);
  const updateProgress = usePrimeStore((s) => s.updateProgress);
  const checkForUpdates = usePrimeStore((s) => s.checkForUpdates);
  const installUpdateNow = usePrimeStore((s) => s.installUpdateNow);
  const driverUpdates = usePrimeStore((s) => s.driverUpdates);
  const driversChecking = usePrimeStore((s) => s.driversChecking);
  const checkDriverUpdates = usePrimeStore((s) => s.checkDriverUpdates);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const settingsInitialCategory = usePrimeStore((s) => s.settingsInitialCategory);
  const clearSettingsInitialCategory = usePrimeStore((s) => s.clearSettingsInitialCategory);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const donateModalOpen = usePrimeStore((s) => s.donateModalOpen);
  const onboardingOpen = usePrimeStore((s) => s.onboardingOpen);
  const telemetryHistoryOpen = usePrimeStore((s) => s.telemetryHistoryOpen);
  const addGameModalOpen = usePrimeStore((s) => s.addGameModalOpen);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);

  const t = getTranslations(settings.language);
  const [catIdx, setCatIdx] = useState(0);
  const [paneFocus, setPaneFocus] = useState<"header" | "categories" | "detail">("categories");
  const [headerIdx, setHeaderIdx] = useState<0 | 1 | 2>(1);
  const [headerReturnPane, setHeaderReturnPane] = useState<"categories" | "detail">("categories");
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [applyingTx, setApplyingTx] = useState(false);
  const [wifiList, setWifiList] = useState<WifiNetwork[]>([]);
  const [scanningWifi, setScanningWifi] = useState(false);
  const [btLoading, setBtLoading] = useState(false);
  const [btDiscovering, setBtDiscovering] = useState(false);
  const [btDiscovered, setBtDiscovered] = useState<BluetoothDevice[]>([]);
  const [btDiscoveryRan, setBtDiscoveryRan] = useState(false);
  const [btPairingId, setBtPairingId] = useState<string | null>(null);
  const [btForgetConfirmId, setBtForgetConfirmId] = useState<string | null>(null);
  const [installingCpuSensor, setInstallingCpuSensor] = useState(false);
  const [psAccStatus, setPsAccStatus] = useState<{ installed: boolean; exePath: string | null } | null>(null);
  const [psAccBusy, setPsAccBusy] = useState(false);
  const [psAccProgress, setPsAccProgress] = useState<number | null>(null);
  const [vigemStatus, setVigemStatus] = useState<VirtualControllerDriverStatus | null>(null);
  const [vigemBusy, setVigemBusy] = useState(false);
  const [vigemProgress, setVigemProgress] = useState<number | null>(null);
  const [driverBusyId, setDriverBusyId] = useState<string | null>(null);
  const [driverProgress, setDriverProgress] = useState<{ id: string; percent: number } | null>(null);
  const driversAutoCheckedRef = useRef(false);
  const [wpCategory, setWpCategory] = useState<string>("gaming");
  const [wpPage, setWpPage] = useState(1);
  const [onlineWallpapers, setOnlineWallpapers] = useState<OnlineWallpaper[]>([]);
  const [wpLoading, setWpLoading] = useState(false);
  const [wpError, setWpError] = useState<string | null>(null);
  const [wpCooldown, setWpCooldown] = useState(false);
  const [wpApplyingId, setWpApplyingId] = useState<string | null>(null);
  const [diagLogs, setDiagLogs] = useState<DiagnosticLogsInfo | null>(null);
  const [diagLogsLoading, setDiagLogsLoading] = useState(false);
  const [savedLogins, setSavedLogins] = useState<SavedBrowserLoginInfo[]>([]);
  const wpAutoLoadedRef = useRef(false);
  const sidebarRef = useRef<HTMLDivElement | null>(null);

  // Smoothly auto-center the active category in the left sidebar so small screens or high DPI
  // scales ALWAYS glide smoothly with D-Pad selection (never hiding items below the fold!)
  useEffect(() => {
    const nav = sidebarRef.current;
    if (!nav) return;
    const btn = nav.querySelector<HTMLElement>(`[data-cat-idx="${catIdx}"]`);
    if (!btn) return;
    const targetTop = btn.offsetTop - nav.clientHeight / 2 + btn.offsetHeight / 2;
    nav.scrollTo({
      top: Math.max(0, targetTop),
      behavior: "smooth",
    });
  }, [catIdx]);

  const loadPsAccessoriesStatus = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [st, vigem] = await Promise.all([
        api.getDualSenseAccessoriesStatus(),
        api.getVirtualDriverStatus().catch(() => null),
      ]);
      setPsAccStatus(st);
      if (vigem) setVigemStatus(vigem);
    } catch {
      // ignore
    }
  }, []);

  useEffect(() => {
    const key = CATEGORIES[catIdx]?.key;
    if (activeScreen === "settings" && key === "dualsense") {
      void loadPsAccessoriesStatus();
    }
    if (
      activeScreen === "settings" &&
      (key === "system" || key === "dualsense") &&
      !driversAutoCheckedRef.current &&
      driverUpdates.length === 0 &&
      isTauriRuntime()
    ) {
      driversAutoCheckedRef.current = true;
      void checkDriverUpdates(true);
    }
  }, [activeScreen, catIdx, loadPsAccessoriesStatus, driverUpdates.length, checkDriverUpdates]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const unsubs: Array<() => void> = [];
    void safeListen<number>("accessories-download-progress", (pct) => {
      setPsAccProgress(pct);
    }).then((u) => unsubs.push(u));
    void safeListen<boolean>("accessories-install-finished", () => {
      setPsAccBusy(false);
      setPsAccProgress(null);
      setDriverBusyId((cur) => (cur === "ps_accessories" ? null : cur));
      void loadPsAccessoriesStatus();
      void checkDriverUpdates(true);
    }).then((u) => unsubs.push(u));
    void safeListen<number>("vigem-download-progress", (pct) => {
      setVigemProgress(pct);
    }).then((u) => unsubs.push(u));
    void safeListen<boolean>("vigem-install-finished", () => {
      setVigemBusy(false);
      setVigemProgress(null);
      setDriverBusyId((cur) => (cur === "vigembus" ? null : cur));
      void loadPsAccessoriesStatus();
      void checkDriverUpdates(true);
    }).then((u) => unsubs.push(u));
    void safeListen<{ id: string; percent: number }>("driver-install-progress", (ev) => {
      setDriverProgress(ev);
    }).then((u) => unsubs.push(u));
    void safeListen<string>("driver-install-finished", (id) => {
      setDriverBusyId((cur) => (cur === id ? null : cur));
      setDriverProgress((cur) => (cur?.id === id ? null : cur));
      void checkDriverUpdates(true);
    }).then((u) => unsubs.push(u));
    return () => unsubs.forEach((u) => u());
  }, [loadPsAccessoriesStatus, checkDriverUpdates]);

  const handleInstallDriverItem = useCallback(
    async (item: DriverUpdateItem) => {
      if (!isTauriRuntime() || driverBusyId) return;
      ps5Audio.playSelect();
      const isHu = settings.language === "hu";
      setDriverBusyId(item.id);
      if (item.installKind === "direct_exe") {
        setDriverProgress({ id: item.id, percent: 1 });
      }
      try {
        const res = await api.installDriverUpdate(
          item.id,
          item.downloadUrl,
          item.updateAvailable || !item.installed,
        );
        if (res === "opened_url" || res === "store_opened") {
          pushToast({
            kind: "info",
            title: item.name,
            subtitle: isHu
              ? "Hivatalos letöltési oldal megnyitva."
              : "Official download page opened.",
          });
          setDriverBusyId(null);
        } else if (res === "launched") {
          pushToast({
            kind: "success",
            title: item.name,
            subtitle: isHu
              ? "Alkalmazás elindítva (Egér mód aktív)."
              : "Application launched (Mouse Mode active).",
          });
          setDriverBusyId(null);
        } else if (res === "installing") {
          pushToast({
            kind: "info",
            title: item.name,
            subtitle: isHu
              ? "Telepítő elindítva — a kontroller-egérrel végigkattinthatod."
              : "Installer started — use controller mouse to complete setup.",
          });
        } else {
          pushToast({
            kind: "success",
            title: isHu ? `${item.name} frissítve!` : `${item.name} Updated!`,
            subtitle: item.latestVersion ? `v${item.latestVersion}` : undefined,
          });
          setDriverBusyId(null);
          setDriverProgress(null);
          void loadPsAccessoriesStatus();
          void checkDriverUpdates(true);
        }
      } catch (e) {
        pushToast({
          kind: "warning",
          title: item.name,
          subtitle: String(e),
        });
        setDriverBusyId(null);
        setDriverProgress(null);
      }
    },
    [driverBusyId, settings.language, pushToast, loadPsAccessoriesStatus, checkDriverUpdates],
  );

  const loadSavedLogins = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const list = await api.getSavedBrowserLogins();
      setSavedLogins(list);
    } catch {
      // ignore
    }
  }, []);

  const loadDiagnosticLogs = useCallback(async () => {
    if (!isTauriRuntime()) {
      setDiagLogs({
        logPath: "%APPDATA%\\PrimeStation\\logs\\primestation.log",
        logDir: "%APPDATA%\\PrimeStation\\logs",
        sizeBytes: 0,
        lines: ["[Preview Mode] Local diagnostic log file is active in the Windows desktop runtime."],
      });
      return;
    }
    setDiagLogsLoading(true);
    try {
      const info = await api.getDiagnosticLogs(120);
      setDiagLogs(info);
    } catch {
      // ignore
    } finally {
      setDiagLogsLoading(false);
    }
  }, []);
  const wpCacheRef = useRef<Map<string, OnlineWallpaper[]>>(new Map());
  const detailRef = useRef<HTMLDivElement | null>(null);
  const inlineLogRef = useRef<HTMLDivElement | null>(null);
  const logZoomScrollRef = useRef<HTMLDivElement | null>(null);
  const changelogScrollRef = useRef<HTMLDivElement | null>(null);
  const eulaScrollRef = useRef<HTMLDivElement | null>(null);
  const [logZoomOpen, setLogZoomOpen] = useState(false);
  const [logLevelFilter, setLogLevelFilter] = useState<"all" | "info" | "warn" | "error">("all");
  const [changelogModalOpen, setChangelogModalOpen] = useState(false);
  const [eulaModalOpen, setEulaModalOpen] = useState(false);
  const [wpSourceFilter, setWpSourceFilter] = useState<string>("all");
  const [wpPreviewItem, setWpPreviewItem] = useState<OnlineWallpaper | null>(null);
  const [wpBrokenIds, setWpBrokenIds] = useState<Record<string, boolean>>({});
  const [liveWpPage, setLiveWpPage] = useState(0);

  // Monitor Resolution & Refresh Rate (Hz) Switcher + 15-Second Console Safety Confirmation!
  const [displayModes, setDisplayModes] = useState<import("../types").DisplaySettingsInfo | null>(
    null,
  );
  const [displayLoading, setDisplayLoading] = useState(false);
  const [selectedResKey, setSelectedResKey] = useState<string>("");
  const [selectedHz, setSelectedHz] = useState<number>(60);
  const [applyingDisplayMode, setApplyingDisplayMode] = useState(false);
  const [displayRevertSnap, setDisplayRevertSnap] = useState<
    import("../types").DisplayModeSnapshot | null
  >(null);
  const [displayRevertCountdown, setDisplayRevertCountdown] = useState(15);
  const [rebuildingTiles, setRebuildingTiles] = useState(false);

  const loadDisplayModes = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setDisplayLoading(true);
    try {
      const info = await api.getDisplayModes();
      setDisplayModes(info);
      setSelectedResKey(`${info.currentWidth}x${info.currentHeight}`);
      setSelectedHz(info.currentRefreshHz || 60);
    } catch {
      // ignore
    } finally {
      setDisplayLoading(false);
    }
  }, []);

  const handleRevertDisplayMode = useCallback(async () => {
    const snap = displayRevertSnap;
    setDisplayRevertSnap(null);
    if (!snap || !isTauriRuntime()) return;
    try {
      await api.revertDisplayMode(snap.previousWidth, snap.previousHeight, snap.previousRefreshHz);
      pushToast({
        title:
          settings.language === "hu"
            ? "Korábbi felbontás visszaállítva"
            : "Previous Display Mode Restored",
        subtitle: `${snap.previousWidth}×${snap.previousHeight} @ ${snap.previousRefreshHz}Hz`,
        kind: "info",
      });
      await loadDisplayModes();
    } catch {
      // ignore
    }
  }, [displayRevertSnap, settings.language, pushToast, loadDisplayModes]);

  useEffect(() => {
    if (!displayRevertSnap) return;
    setDisplayRevertCountdown(15);
    const id = window.setInterval(() => {
      setDisplayRevertCountdown((c) => {
        if (c <= 1) {
          window.clearInterval(id);
          void handleRevertDisplayMode();
          return 0;
        }
        return c - 1;
      });
    }, 1000);
    return () => window.clearInterval(id);
  }, [displayRevertSnap, handleRevertDisplayMode]);

  // Native physical monitor resolution (prefers Rust EnumDisplaySettingsW true 3840x2160 over DPI-scaled CSS!)
  const detectedDisplayW =
    (systemInfo?.displayWidth && systemInfo.displayWidth >= 1280
      ? systemInfo.displayWidth
      : Math.round((typeof window !== "undefined" ? window.screen.width * (window.devicePixelRatio || 1) : 3840))) || 3840;
  const detectedDisplayH =
    (systemInfo?.displayHeight && systemInfo.displayHeight >= 720
      ? systemInfo.displayHeight
      : Math.round((typeof window !== "undefined" ? window.screen.height * (window.devicePixelRatio || 1) : 2160))) || 2160;
  const matchMonitorRes = settings.appearance.matchMonitorResolution ?? true;

  const loadOnlineWallpapers = useCallback(
    async (
      category: string,
      page: number,
      allowNsfwOverride?: boolean,
      force = false,
      matchResOverride?: boolean,
    ) => {
      if (!isTauriRuntime()) return;
      const nsfwFlag = allowNsfwOverride ?? Boolean(settings.appearance.allowNsfwWallpapers);
      const useMatchRes = matchResOverride ?? Boolean(settings.appearance.matchMonitorResolution ?? true);
      const cacheKey = `${category}:${nsfwFlag ? "1" : "0"}:${useMatchRes ? `${detectedDisplayW}x${detectedDisplayH}` : "any"}:p${page}`;
      if (!force) {
        const memCached = wpCacheRef.current.get(cacheKey);
        if (memCached && memCached.length > 0) {
          setOnlineWallpapers(memCached);
          setWpError(null);
          return;
        }
      }

      setWpLoading(true);
      setWpError(null);
      setWpCooldown(true);
      window.setTimeout(() => setWpCooldown(false), force ? 1100 : 1800);
      try {
        const list = await api.fetchDynamicWallpapers(
          category,
          page,
          force,
          detectedDisplayW,
          detectedDisplayH,
          useMatchRes,
        );
        wpCacheRef.current.set(cacheKey, list);
        setOnlineWallpapers(list);
      } catch (e) {
        setWpError(String(e));
      } finally {
        setWpLoading(false);
      }
    },
    [
      settings.appearance.allowNsfwWallpapers,
      settings.appearance.matchMonitorResolution,
      detectedDisplayW,
      detectedDisplayH,
    ],
  );

  useEffect(() => {
    if (settingsInitialCategory) {
      const idx = CATEGORIES.findIndex((c) => c.key === settingsInitialCategory);
      if (idx >= 0) setCatIdx(idx);
      clearSettingsInitialCategory();
    }
  }, [settingsInitialCategory, clearSettingsInitialCategory]);

  const activeCat = CATEGORIES[catIdx].key;

  // Refresh live OS subsystems when entering their category (Appearance loads ONCE gently, NEVER in an infinite retry loop!)
  useEffect(() => {
    if (activeCat === "network") {
      void pollNetwork();
    } else if (activeCat === "bluetooth") {
      setBtLoading(true);
      void pollBluetooth().finally(() => setBtLoading(false));
    } else if (activeCat === "audio") {
      void pollSystemAudio();
    } else if (activeCat === "display") {
      void loadDisplayModes();
    } else if (activeCat === "appearance" && !wpAutoLoadedRef.current) {
      wpAutoLoadedRef.current = true;
      void loadOnlineWallpapers(wpCategory, 1);
    } else if (activeCat === "system") {
      void loadDiagnosticLogs();
      void loadSavedLogins();
      if (!updateInfo) {
        void checkForUpdates(true);
      }
    }
  }, [activeCat, pollNetwork, pollBluetooth, pollSystemAudio, loadDisplayModes, loadOnlineWallpapers, wpCategory, loadDiagnosticLogs, loadSavedLogins, updateInfo, checkForUpdates]);

  // Reset detail scroll/focus memory ONLY when switching categories
  useEffect(() => {
    resetSpatialMemory(detailRef.current);
    setBtForgetConfirmId(null);
    if (detailRef.current) detailRef.current.scrollTop = 0;
  }, [activeCat]);

  // Sync spatial focus when entering/leaving the right detail panel
  useEffect(() => {
    if (paneFocus === "detail") {
      focusFirstIn(detailRef.current, true);
    } else {
      clearSpatialFocus(detailRef.current);
    }
  }, [paneFocus, activeCat]);

  // Right Stick smooth scrolling inside the right settings panel
  useEffect(() => {
    return controllerBus.subscribeSticks((st) => {
      if (
        activeScreen !== "settings" ||
        controlCenterOpen ||
        donateModalOpen ||
        telemetryHistoryOpen ||
        addGameModalOpen ||
        virtualKeyboard ||
        fileBrowser
      ) {
        return;
      }
      if (Math.abs(st.ry) > 0.36 && Math.abs(st.ry) > Math.abs(st.rx) * 1.15) {
        if (logZoomOpen && logZoomScrollRef.current) {
          logZoomScrollRef.current.scrollTop += st.ry * 22;
        } else if (eulaModalOpen && eulaScrollRef.current) {
          eulaScrollRef.current.scrollTop += st.ry * 20;
        } else if (changelogModalOpen && changelogScrollRef.current) {
          changelogScrollRef.current.scrollTop += st.ry * 20;
        } else if (detailRef.current) {
          detailRef.current.scrollTop += st.ry * 18;
        }
      }
    });
  }, [activeScreen, controlCenterOpen, donateModalOpen, telemetryHistoryOpen, addGameModalOpen, virtualKeyboard, fileBrowser, logZoomOpen, changelogModalOpen, eulaModalOpen]);

  const handleScanWifi = useCallback(async () => {
    if (!isTauriRuntime()) return;
    ps5Audio.playSelect();
    setScanningWifi(true);
    try {
      const list = await api.scanWifi();
      setWifiList(list);
      await pollNetwork();
    } catch (e) {
      pushToast({ title: "Wi-Fi", subtitle: String(e), kind: "warning" });
    } finally {
      setScanningWifi(false);
    }
  }, [pollNetwork, pushToast]);

  const handleConnectWifi = useCallback(
    (net: WifiNetwork) => {
      ps5Audio.playSelect();
      openVirtualKeyboard({
        title: `${t.settings.wifiPasswordPrompt}: ${net.ssid}`,
        initialValue: "",
        placeholder: "Wi-Fi Password",
        mode: "password",
        onSubmit: async (pwd) => {
          if (!isTauriRuntime()) return;
          try {
            await api.connectWifi(net.ssid, pwd);
            pushToast({ title: t.toasts.wifiConnected, subtitle: net.ssid, kind: "success" });
            window.setTimeout(() => void pollNetwork(), 1800);
          } catch (e) {
            pushToast({ title: "Wi-Fi", subtitle: String(e), kind: "warning" });
          }
        },
      });
    },
    [openVirtualKeyboard, t, pushToast, pollNetwork],
  );

  const applyOnlineWallpaper = useCallback(
    async (target: OnlineWallpaper) => {
      if (!isTauriRuntime()) return;
      setWpApplyingId(target.id);
      try {
        const localPath = await api.applyDynamicWallpaper(target.id, target.fullUrl);
        await updateSettings({
          appearance: {
            ...settings.appearance,
            wallpaperPreset: "custom",
            customWallpaperPath: localPath,
            accentColor: target.accent || settings.appearance.accentColor,
          },
        });
        pushToast({
          title: t.settings.dynamicWallpapersApplied,
          subtitle: `${target.source || "4K"} • ${target.resolution}`,
          kind: "success",
        });
      } finally {
        setWpApplyingId(null);
      }
    },
    [settings.appearance, updateSettings, pushToast, t.settings.dynamicWallpapersApplied],
  );

  useConsoleInput(
    10,
    activeScreen === "settings" &&
      !controlCenterOpen &&
      !donateModalOpen &&
      !onboardingOpen &&
      !telemetryHistoryOpen &&
      !addGameModalOpen &&
      !virtualKeyboard &&
      !fileBrowser,
    useCallback(
      (action) => {
        // Fullscreen Diagnostic Log Zoom Modal — 100% Controller Scrollable!
        if (logZoomOpen) {
          const levels: Array<"all" | "info" | "warn" | "error"> = ["all", "info", "warn", "error"];
          if (action === "circle") {
            ps5Audio.playBack();
            setLogZoomOpen(false);
            return true;
          }
          if (action === "up") {
            logZoomScrollRef.current?.scrollBy({ top: -110, behavior: "smooth" });
            return true;
          }
          if (action === "down") {
            logZoomScrollRef.current?.scrollBy({ top: 110, behavior: "smooth" });
            return true;
          }
          if (action === "l1" || action === "left") {
            ps5Audio.playTab();
            setLogLevelFilter((cur) => levels[(levels.indexOf(cur) - 1 + levels.length) % levels.length]);
            return true;
          }
          if (action === "r1" || action === "right") {
            ps5Audio.playTab();
            setLogLevelFilter((cur) => levels[(levels.indexOf(cur) + 1) % levels.length]);
            return true;
          }
          if (action === "l2") {
            if (logZoomScrollRef.current) logZoomScrollRef.current.scrollTop = 0;
            return true;
          }
          if (action === "r2") {
            if (logZoomScrollRef.current) {
              logZoomScrollRef.current.scrollTop = logZoomScrollRef.current.scrollHeight;
            }
            return true;
          }
          if (action === "triangle") {
            ps5Audio.playSelect();
            void loadDiagnosticLogs();
            return true;
          }
          if (action === "square") {
            ps5Audio.playSelect();
            if (isTauriRuntime()) {
              void api.clearDiagnosticLogs().then(() => loadDiagnosticLogs());
            }
            return true;
          }
          return true;
        }

        // 15-Second Display Mode Keep/Revert Confirmation Modal — Cross keeps, Circle reverts immediately!
        if (displayRevertSnap) {
          if (action === "cross") {
            ps5Audio.playSelect();
            setDisplayRevertSnap(null);
            pushToast({
              title:
                settings.language === "hu"
                  ? "Kijelző beállítás elmentve"
                  : "Display Mode Confirmed",
              subtitle: `${displayRevertSnap.width}×${displayRevertSnap.height} @ ${displayRevertSnap.refreshHz}Hz`,
              kind: "success",
            });
            return true;
          }
          if (action === "circle") {
            ps5Audio.playBack();
            void handleRevertDisplayMode();
            return true;
          }
          return true;
        }

        // Fullscreen 4K Wallpaper Preview Modal — Circle closes, Cross applies immediately!
        if (wpPreviewItem) {
          if (action === "circle") {
            ps5Audio.playBack();
            setWpPreviewItem(null);
            return true;
          }
          if (action === "cross") {
            ps5Audio.playSelect();
            const item = wpPreviewItem;
            setWpPreviewItem(null);
            void applyOnlineWallpaper(item);
            return true;
          }
          return true;
        }

        // Fullscreen EULA Modal — 100% Controller Scrollable!
        if (eulaModalOpen) {
          if (action === "circle") {
            ps5Audio.playBack();
            setEulaModalOpen(false);
            return true;
          }
          if (action === "up") {
            eulaScrollRef.current?.scrollBy({ top: -110, behavior: "smooth" });
            return true;
          }
          if (action === "down") {
            eulaScrollRef.current?.scrollBy({ top: 110, behavior: "smooth" });
            return true;
          }
          if (action === "l1" || action === "l2") {
            eulaScrollRef.current?.scrollBy({ top: -280, behavior: "smooth" });
            return true;
          }
          if (action === "r1" || action === "r2") {
            eulaScrollRef.current?.scrollBy({ top: 280, behavior: "smooth" });
            return true;
          }
          return true;
        }

        // Fullscreen Rich Changelog Modal — 100% Controller Scrollable!
        if (changelogModalOpen) {
          if (action === "circle") {
            ps5Audio.playBack();
            setChangelogModalOpen(false);
            return true;
          }
          if (action === "up") {
            changelogScrollRef.current?.scrollBy({ top: -110, behavior: "smooth" });
            return true;
          }
          if (action === "down") {
            changelogScrollRef.current?.scrollBy({ top: 110, behavior: "smooth" });
            return true;
          }
          if (action === "l1" || action === "l2") {
            changelogScrollRef.current?.scrollBy({ top: -280, behavior: "smooth" });
            return true;
          }
          if (action === "r1" || action === "r2") {
            changelogScrollRef.current?.scrollBy({ top: 280, behavior: "smooth" });
            return true;
          }
          return true;
        }

        if (action === "l1") {
          ps5Audio.playTab();
          setPaneFocus("categories");
          setCatIdx((i) => (i - 1 + CATEGORIES.length) % CATEGORIES.length);
          return true;
        }
        if (action === "r1") {
          ps5Audio.playTab();
          setPaneFocus("categories");
          setCatIdx((i) => (i + 1) % CATEGORIES.length);
          return true;
        }

        if (paneFocus === "header") {
          if (action === "circle") {
            ps5Audio.playBack();
            setPaneFocus(headerReturnPane);
            return true;
          }
          if (action === "left") {
            ps5Audio.playMove();
            setHeaderIdx((i) => (i === 0 ? 2 : ((i - 1) as 0 | 1 | 2)));
            return true;
          }
          if (action === "right") {
            ps5Audio.playMove();
            setHeaderIdx((i) => (((i + 1) % 3) as 0 | 1 | 2));
            return true;
          }
          if (action === "down") {
            ps5Audio.playMove();
            setPaneFocus(headerIdx === 0 ? "categories" : headerReturnPane);
            return true;
          }
          if (action === "cross") {
            if (headerIdx === 0) {
              ps5Audio.playBack();
              setActiveScreen("home");
            } else if (headerIdx === 1) {
              ps5Audio.playSelect();
              setDonateModalOpen(true, "manual", "paypal");
            } else {
              ps5Audio.playSelect();
              openPowerMenu();
            }
            return true;
          }
          return true;
        }

        if (paneFocus === "detail") {
          if (action === "circle") {
            ps5Audio.playBack();
            setPaneFocus("categories");
            return true;
          }
          const focusedEl = getCurrentSpatialFocus(detailRef.current);
          // Smooth in-place scrolling inside the inline Diagnostic Log box when focused!
          if (focusedEl?.getAttribute("data-log-box") === "true" && inlineLogRef.current) {
            const box = inlineLogRef.current;
            if (action === "down" && box.scrollTop + box.clientHeight < box.scrollHeight - 6) {
              box.scrollBy({ top: 80, behavior: "smooth" });
              return true;
            }
            if (action === "up" && box.scrollTop > 6) {
              box.scrollBy({ top: -80, behavior: "smooth" });
              return true;
            }
            if (action === "cross") {
              ps5Audio.playSelect();
              setLogZoomOpen(true);
              return true;
            }
          }
          if (action === "up" || action === "down" || action === "left" || action === "right") {
            const res = moveSpatialFocus(detailRef.current, action);
            if (res === "edge" && action === "left") {
              ps5Audio.playMove();
              setPaneFocus("categories");
            } else if (res === "edge" && action === "up") {
              ps5Audio.playMove();
              setHeaderReturnPane("detail");
              setHeaderIdx(1);
              setPaneFocus("header");
            }
          } else if (action === "cross") {
            activateSpatialFocus(detailRef.current);
          }
          return true;
        }

        // paneFocus === "categories"
        if (action === "circle") {
          ps5Audio.playBack();
          setActiveScreen("home");
          return true;
        }
        if (action === "up") {
          ps5Audio.playMove();
          if (catIdx === 0) {
            setHeaderReturnPane("categories");
            setHeaderIdx(1);
            setPaneFocus("header");
          } else {
            setCatIdx((i) => i - 1);
          }
          return true;
        }
        if (action === "down") {
          ps5Audio.playMove();
          setCatIdx((i) => (i + 1) % CATEGORIES.length);
          return true;
        }
        if (action === "right" || action === "cross") {
          ps5Audio.playSelect();
          setPaneFocus("detail");
          return true;
        }
        return true;
      },
      [
        paneFocus,
        headerIdx,
        headerReturnPane,
        catIdx,
        setActiveScreen,
        setDonateModalOpen,
        openPowerMenu,
        logZoomOpen,
        changelogModalOpen,
        eulaModalOpen,
        wpPreviewItem,
        applyOnlineWallpaper,
        displayRevertSnap,
        handleRevertDisplayMode,
        settings.language,
        pushToast,
        loadDiagnosticLogs,
      ],
    ),
  );

  const formatSpeedLimit = (kbps: number) => {
    if (kbps <= 0) return t.common.unlimited;
    if (kbps >= 1024) return `${(kbps / 1024).toFixed(kbps % 1024 === 0 ? 0 : 1)} MB/s`;
    return `${kbps} KB/s`;
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: 18 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 14 }}
      className="relative z-20 flex flex-col h-full w-full px-10 pt-7 pb-16"
    >
      {/* Header */}
      <div className="flex items-center justify-between gap-4 mb-7">
        <div className="flex items-center gap-4">
          <button
            onMouseEnter={() => {
              if (paneFocus === "header") setHeaderIdx(0);
            }}
            onClick={() => {
              ps5Audio.playBack();
              setActiveScreen("home");
            }}
            className={`w-11 h-11 rounded-full flex items-center justify-center transition cursor-pointer ${
              paneFocus === "header" && headerIdx === 0
                ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                : "bg-white/10 hover:bg-white/20 text-white"
            }`}
          >
            <ArrowLeft className="w-5 h-5" />
          </button>
          <h1 className="text-3xl font-semibold tracking-tight text-white">
            {t.settings.title}
          </h1>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            onMouseEnter={() => {
              if (paneFocus === "header") setHeaderIdx(1);
            }}
            onClick={() => {
              ps5Audio.playSelect();
              setDonateModalOpen(true, "manual", "paypal");
            }}
            className={`h-10 px-5 rounded-full bg-gradient-to-r from-[#0070ba] to-[#005ea6] hover:brightness-110 text-white text-xs font-semibold flex items-center gap-2 shadow-lg transition cursor-pointer ${
              paneFocus === "header" && headerIdx === 1
                ? "ps5-focus-ring brightness-125 scale-105 ring-2 ring-white"
                : ""
            }`}
          >
            <Heart className="w-3.5 h-3.5 text-rose-300 fill-rose-300" />
            <span>{t.donate.buttonShort}</span>
          </button>

          <button
            onMouseEnter={() => {
              if (paneFocus === "header") setHeaderIdx(2);
            }}
            onClick={() => openPowerMenu()}
            title={`${t.controlCenter.powerTitle} (${t.controlCenter.exitApp})`}
            className={`w-10 h-10 rounded-full border flex items-center justify-center transition cursor-pointer ${
              paneFocus === "header" && headerIdx === 2
                ? "bg-rose-500 text-white border-rose-300 ps5-focus-ring scale-105"
                : "bg-white/10 hover:bg-rose-500 text-white border-white/15 hover:border-rose-400/60"
            }`}
          >
            <Power className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Authentic PS5 Two-Column Settings Layout */}
      <div className="flex-1 grid grid-cols-12 gap-7 min-h-0">
        {/* Left Navigation Column (smooth auto-centering scroll + generous padding so focus rings NEVER clip!) */}
        <div
          ref={sidebarRef}
          className="col-span-4 space-y-2 overflow-y-auto no-scrollbar px-3 pt-2 pb-16 relative"
        >
          {CATEGORIES.map((cat, idx) => {
            const Icon = cat.icon;
            const active = idx === catIdx;
            return (
              <button
                key={cat.key}
                data-cat-idx={idx}
                onClick={() => {
                  ps5Audio.playMove();
                  setCatIdx(idx);
                  setPaneFocus("categories");
                }}
                className={`w-full px-5 py-3.5 rounded-2xl flex items-center gap-3.5 text-left transition cursor-pointer ${
                  active && paneFocus === "categories"
                    ? "bg-white text-slate-950 font-semibold ps5-focus-ring"
                    : active
                      ? "bg-sky-500/25 text-white font-semibold border border-sky-400/45"
                      : "bg-white/[0.05] text-white/78 hover:bg-white/[0.11] hover:text-white"
                }`}
              >
                <Icon className="w-5 h-5 shrink-0" />
                <span className="text-sm truncate">{t.settings.categories[cat.key]}</span>
              </button>
            );
          })}
        </div>

        {/* Right Detail Panel (100% Spatial Controller & Mouse Navigable!) */}
        <div
          ref={detailRef}
          onMouseDown={(e) => {
            const target = (e.target as HTMLElement | null)?.closest(
              'button:not([disabled]), input[type="range"]:not([disabled])',
            ) as HTMLElement | null;
            if (target && detailRef.current) {
              setSpatialFocus(detailRef.current, target, undefined, false);
            }
            setPaneFocus("detail");
          }}
          className="col-span-8 ps5-glass rounded-[32px] p-8 pb-28 overflow-y-auto no-scrollbar space-y-5"
        >
          {activeCat === "general" && (
            <>
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <div>
                  <p className="text-base font-medium text-white">{t.settings.language}</p>
                  <p className="text-xs text-white/55 mt-1">{t.settings.languageDesc}</p>
                </div>
                <div className="flex gap-3 pt-1">
                  {(
                    [
                      { code: "en", label: "English (Default)" },
                      { code: "hu", label: "Magyar (Hungarian)" },
                    ] as const
                  ).map((lang) => (
                    <button
                      key={lang.code}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({ language: lang.code });
                      }}
                      className={`px-5 py-2.5 rounded-full text-sm font-semibold transition cursor-pointer ${
                        settings.language === lang.code
                          ? "bg-white text-slate-950 shadow-lg"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {lang.label}
                    </button>
                  ))}
                </div>
              </div>

              {/* Active Console Profile Card (single source of truth via Profile Switcher!) */}
              {(() => {
                const activeProf = (settings.profiles ?? []).find(
                  (p) => p.id === settings.activeProfileId,
                );
                return (
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setProfileSwitcherOpen(true);
                    }}
                    className="w-full p-5 rounded-2xl bg-white/[0.06] hover:bg-white/[0.11] border border-white/10 flex items-center justify-between gap-4 text-left cursor-pointer transition"
                  >
                    <div className="flex items-center gap-4 min-w-0">
                      <ProfileAvatar
                        avatarId={activeProf?.avatarEmoji}
                        color={activeProf?.avatarColor || settings.avatarColor}
                        customImagePath={activeProf?.customAvatarPath}
                        name={activeProf?.name || settings.userName}
                        sizeClass="w-12 h-12"
                        roundedClass="rounded-2xl"
                      />
                      <div className="min-w-0">
                        <p className="text-xs uppercase tracking-wider text-white/50 font-bold">
                          {settings.language === "hu" ? "Aktív konzol profil" : "Active Console Profile"}
                        </p>
                        <p className="text-base font-bold text-white truncate">
                          {activeProf?.name || settings.userName}
                        </p>
                      </div>
                    </div>
                    <span className="px-4 py-1.5 rounded-full bg-white text-slate-950 text-xs font-bold shrink-0">
                      {settings.language === "hu" ? "Profilok / Szerkesztés" : "Profiles / Edit"}
                    </span>
                  </button>
                );
              })()}

              <ToggleRow
                title={t.settings.bootSplash}
                desc={t.settings.bootSplashDesc}
                checked={settings.showBootSplash}
                onToggle={() => void updateSettings({ showBootSplash: !settings.showBootSplash })}
              />

              <ToggleRow
                title={
                  settings.language === "hu"
                    ? "Első indítási bemutató varázsló"
                    : "First-Run Setup Wizard"
                }
                desc={
                  settings.language === "hu"
                    ? "Bekapcsolva a következő indításkor megjelenik az interaktív beállító varázsló. Kikapcsolva végleg letiltva marad."
                    : "Show the interactive first-time walkthrough on launch. Disable to skip it permanently."
                }
                checked={!settings.onboardingCompleted}
                onToggle={() =>
                  void updateSettings({ onboardingCompleted: !settings.onboardingCompleted })
                }
              />

              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <button
                  onClick={() => {
                    ps5Audio.playSelect();
                    setActiveScreen("home");
                    setOnboardingOpen(true);
                  }}
                  className="w-full py-3.5 rounded-2xl bg-indigo-500/20 hover:bg-indigo-500/32 border border-indigo-400/35 text-indigo-100 text-sm font-semibold flex items-center justify-center gap-2 cursor-pointer transition"
                >
                  <Sparkles className="w-4 h-4 text-indigo-300" />
                  <span>
                    {settings.language === "hu"
                      ? "Bemutató varázsló"
                      : "Launch Setup Wizard"}
                  </span>
                </button>
                <button
                  onClick={() => {
                    setActiveScreen("home");
                    replayBootSplash();
                  }}
                  className="w-full py-3.5 rounded-2xl bg-sky-500/20 hover:bg-sky-500/30 border border-sky-400/35 text-sky-100 text-sm font-semibold flex items-center justify-center gap-2 cursor-pointer transition"
                >
                  <Play className="w-4 h-4 fill-current" />
                  <span>{t.settings.replayBoot}</span>
                </button>
                <button
                  onClick={() => {
                    pushToast({
                      title: "PrimeStation v1.2.4",
                      subtitle:
                        settings.language === "hu"
                          ? "Konzol értesítés sikeresen megjelenítve!"
                          : "Console slide-in notification preview!",
                      kind: "success",
                    });
                  }}
                  className="w-full py-3.5 rounded-2xl bg-white/10 hover:bg-white/20 border border-white/15 text-white text-sm font-semibold flex items-center justify-center gap-2 cursor-pointer transition"
                >
                  <Sparkles className="w-4 h-4 text-sky-300" />
                  <span>{t.settings.testNotificationBtn}</span>
                </button>
              </div>
            </>
          )}

          {activeCat === "appearance" && (
            <>
              {/* Built-in Animated Wallpaper & Theme Presets */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-4">
                <div className="flex items-center justify-between gap-3 flex-wrap">
                  <p className="text-base font-semibold text-white flex items-center gap-2">
                    <Sparkles className="w-4 h-4 text-sky-400" />
                    <span>{t.settings.appearanceTitle}</span>
                  </p>
                  <div className="flex items-center gap-2">
                    <button
                      onClick={() =>
                        openFileBrowser({
                          title: t.settings.appearanceCustomWallpaper,
                          mode: "file",
                          extensionFilter: "jpg,jpeg,png,webp",
                          onSelect: (imgPath) => {
                            void updateSettings({
                              appearance: {
                                ...settings.appearance,
                                wallpaperPreset: "custom",
                                customWallpaperPath: imgPath,
                              },
                            });
                          },
                        })
                      }
                      className="px-3.5 py-1.5 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-sky-100 transition"
                    >
                      <Image className="w-3.5 h-3.5" />
                      <span>{t.settings.appearanceCustomWallpaper}</span>
                    </button>
                    {settings.appearance.wallpaperPreset === "custom" && (
                      <button
                        onClick={() =>
                          void updateSettings({
                            appearance: {
                              ...settings.appearance,
                              wallpaperPreset: "ps5_cobalt",
                              customWallpaperPath: null,
                            },
                          })
                        }
                        className="px-3 py-1.5 rounded-full bg-rose-500/20 text-rose-200 text-xs font-semibold cursor-pointer"
                      >
                        {t.settings.appearanceClearCustom}
                      </button>
                    )}
                  </div>
                </div>

                <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
                  {WALLPAPER_PRESETS.map((wp) => {
                    const active = settings.appearance.wallpaperPreset === wp.id;
                    return (
                      <button
                        key={wp.id}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            appearance: {
                              ...settings.appearance,
                              wallpaperPreset: wp.id,
                              customWallpaperPath: null,
                              ...(wp.accentDefault ? { accentColor: wp.accentDefault } : {}),
                            },
                          });
                        }}
                        className={`relative h-24 rounded-2xl p-3 flex flex-col justify-end text-left overflow-hidden transition cursor-pointer ${
                          active
                            ? "ring-2 ring-white shadow-lg scale-[1.02]"
                            : "border border-white/15 opacity-82 hover:opacity-100"
                        }`}
                        style={{ background: wp.preview }}
                      >
                        <span className="text-xs font-semibold text-white drop-shadow">
                          {settings.language === "hu" ? wp.nameHu : wp.nameEn}
                        </span>
                        {active && (
                          <span className="absolute top-2 right-2 px-2 py-0.5 rounded-full bg-white text-slate-950 text-[10px] font-bold">
                            ✓
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Background Animation Effect (auto-disabled when a custom/4K image wallpaper is active) */}
              <div
                className={`p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3 transition ${
                  settings.appearance.wallpaperPreset === "custom" &&
                  settings.appearance.customWallpaperPath
                    ? "opacity-60"
                    : ""
                }`}
              >
                <div className="flex items-center justify-between gap-2 flex-wrap">
                  <p className="text-base font-medium text-white">{t.settings.appearanceAnimStyle}</p>
                  {settings.appearance.wallpaperPreset === "custom" &&
                    settings.appearance.customWallpaperPath && (
                      <span className="px-2.5 py-1 rounded-full bg-amber-500/18 border border-amber-400/35 text-amber-200 text-[11px] font-semibold">
                        {settings.language === "hu"
                          ? "Háttérkép aktív — mozgó háttér kikapcsolva"
                          : "Image wallpaper active — dynamic backdrop off"}
                      </span>
                    )}
                </div>
                <div className="flex flex-wrap gap-2">
                  {(
                    [
                      { id: "auto_seasonal", label: settings.language === "hu" ? "✨ Automatikus Évszak" : "✨ Auto Seasonal" },
                      { id: "silk_waves", label: "Prime Silk Waves" },
                      { id: "winter_snow", label: settings.language === "hu" ? "❄️ Téli Hóesés" : "❄️ Winter Snow" },
                      { id: "sakura_petals", label: settings.language === "hu" ? "🌸 Sakura Szirmok" : "🌸 Sakura Petals" },
                      { id: "autumn_leaves", label: settings.language === "hu" ? "🍂 Őszi Falevelek" : "🍂 Autumn Leaves" },
                      { id: "aurora", label: "Aurora Borealis" },
                      { id: "stardust", label: "Bokeh Stardust" },
                      { id: "grid_pulse", label: "Cyber Grid" },
                      { id: "none", label: settings.language === "hu" ? "Statikus (Ki)" : "Static (Off)" },
                    ] as const
                  ).map((st) => (
                    <button
                      key={st.id}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          appearance: { ...settings.appearance, animationStyle: st.id },
                        });
                      }}
                      className={`px-4 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                        settings.appearance.animationStyle === st.id
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {st.label}
                    </button>
                  ))}
                </div>
              </div>

              {/* SELECTABLE TOP RIBBON POP / BOUNCE ANIMATIONS (7 Console Styles — Single Focused Tile!) */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
                <div className="flex items-center justify-between gap-2 flex-wrap">
                  <div>
                    <p className="text-base font-semibold text-white">
                      {settings.language === "hu"
                        ? "Felső menüsáv csempe-animáció (Pattanó / Kiugrott effektek)"
                        : "Top Ribbon Tile Focus Animation (Pop / Bounce Styles)"}
                    </p>
                    <p className="text-xs text-white/55 mt-0.5">
                      {settings.language === "hu"
                        ? "Kizárólag az aktív csempén fut, 100% GPU gyorsítással — válaszd ki a kedvenc konzolos pattanásod!"
                        : "Runs strictly on the focused tile with 100% GPU acceleration — choose your favorite console pop feel!"}
                    </p>
                  </div>
                  <span className="px-2.5 py-1 rounded-full bg-sky-500/20 border border-sky-400/35 text-sky-200 text-[10px] font-bold">
                    4 {settings.language === "hu" ? "stílus" : "styles"}
                  </span>
                </div>
                <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
                  {[
                    {
                      id: "ps5_bounce",
                      emoji: "⚡",
                      hu: "Prime Rugós Pattanás",
                      en: "Prime Spring Bounce",
                      descHu: "Klasszikus, feszes konzolos rugó",
                      descEn: "Signature crisp console spring",
                    },
                    {
                      id: "elastic_pop",
                      emoji: "🏀",
                      hu: "Erős Rugós Pattanás",
                      en: "Lively Spring Pop",
                      descHu: "Dinamikusabb túllendülés",
                      descEn: "Livelier spring overshoot",
                    },
                    {
                      id: "float_levitate",
                      emoji: "✨",
                      hu: "Lebegő Fókusz",
                      en: "Floating Focus",
                      descHu: "Rugós kiemelés + finom lebegés",
                      descEn: "Spring pop + subtle float",
                    },
                    {
                      id: "classic_smooth",
                      emoji: "🌊",
                      hu: "Sima Klasszikus",
                      en: "Classic Smooth",
                      descHu: "Letisztult, túllendülés nélkül",
                      descEn: "Clean zero-overshoot glide",
                    },
                  ].map((anim) => {
                    const active = (settings.appearance.ribbonAnimation || "ps5_bounce") === anim.id;
                    return (
                      <button
                        key={anim.id}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            appearance: { ...settings.appearance, ribbonAnimation: anim.id },
                          });
                        }}
                        className={`p-3 rounded-2xl border text-left transition cursor-pointer ${
                          active
                            ? "bg-white text-slate-950 border-white shadow-lg"
                            : "bg-white/[0.06] hover:bg-white/[0.14] border-white/12 text-white"
                        }`}
                      >
                        <div className="flex items-center justify-between gap-1">
                          <span className="text-base">{anim.emoji}</span>
                          {active && (
                            <span className="text-[10px] font-extrabold px-1.5 py-0.5 rounded bg-sky-500 text-white">
                              ✓
                            </span>
                          )}
                        </div>
                        <p className="text-xs font-bold mt-1.5 truncate">
                          {settings.language === "hu" ? anim.hu : anim.en}
                        </p>
                        <p
                          className={`text-[10px] mt-0.5 truncate ${
                            active ? "text-slate-600" : "text-white/55"
                          }`}
                        >
                          {settings.language === "hu" ? anim.descHu : anim.descEn}
                        </p>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* LIVE DYNAMIC ANIMATED 4K WALLPAPERS (16 Real-Time GPU Scenes — Paginated!) */}
              <div className="p-5 rounded-2xl bg-gradient-to-br from-sky-500/12 via-fuchsia-500/8 to-black/40 border border-sky-400/25 space-y-3.5">
                <div className="flex items-center justify-between gap-3 flex-wrap">
                  <div>
                    <p className="text-base font-semibold text-white flex items-center gap-2">
                      <Sparkles className="w-4 h-4 text-sky-400" />
                      <span>
                        {settings.language === "hu"
                          ? `Dinamikus / Mozgó Háttérképek (${LIVE_WALLPAPER_PRESETS.length} élő 4K jelenet)`
                          : `Dynamic Animated Live Wallpapers (${LIVE_WALLPAPER_PRESETS.length} Live 4K Scenes)`}
                      </span>
                    </p>
                    <p className="text-xs text-white/60 mt-0.5">
                      {settings.language === "hu"
                        ? "Valós idejű GPU-animált 4K jelenetek (Synthwave, Matrix, Cyberpunk eső, Sakura, Északi Fény, Napfogyatkozás, Warp) — Forrás: PrimeStation GPU Engine (0% GPU játék közben!)"
                        : "Real-time GPU-rendered 4K scenes (Synthwave, Matrix, Cyberpunk Rain, Sakura, Aurora, Eclipse, Warp) — Source: PrimeStation GPU Engine (0% GPU in-game!)"}
                    </p>
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    <button
                      onClick={() => {
                        ps5Audio.playTab();
                        setLiveWpPage((p) => (p === 0 ? 1 : 0));
                      }}
                      className="px-3 py-1 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-[11px] font-bold transition cursor-pointer"
                    >
                      {settings.language === "hu"
                        ? `Oldal ${liveWpPage + 1} / 2 ⇄`
                        : `Page ${liveWpPage + 1} / 2 ⇄`}
                    </button>
                    <span
                      className={`px-2.5 py-1 rounded-full border text-[10px] font-bold uppercase tracking-wider ${
                        settings.appearance.wallpaperPreset === "custom" &&
                        settings.appearance.customWallpaperPath
                          ? "bg-amber-500/18 border-amber-400/35 text-amber-200"
                          : "bg-emerald-500/18 border-emerald-400/35 text-emerald-200"
                      }`}
                    >
                      {settings.appearance.wallpaperPreset === "custom" &&
                      settings.appearance.customWallpaperPath
                        ? settings.language === "hu"
                          ? "Kép aktív • Ki"
                          : "Image Active • Off"
                        : "LIVE 4K"}
                    </span>
                  </div>
                </div>

                <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
                  {LIVE_WALLPAPER_PRESETS.slice(liveWpPage * 8, liveWpPage * 8 + 8).map((lp) => {
                    const active = settings.appearance.wallpaperPreset === lp.id;
                    return (
                      <button
                        key={lp.id}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            appearance: {
                              ...settings.appearance,
                              wallpaperPreset: lp.id,
                              customWallpaperPath: null,
                              accentColor: lp.accentDefault || settings.appearance.accentColor,
                            },
                          });
                        }}
                        className={`group relative rounded-2xl overflow-hidden border transition text-left cursor-pointer ${
                          active
                            ? "border-white ring-2 ring-sky-400/80 shadow-[0_0_24px_rgba(56,189,248,0.4)]"
                            : "border-white/15 hover:border-white/55"
                        }`}
                      >
                        <div className="h-20 w-full relative" style={{ background: lp.preview }}>
                          <span className="absolute top-1.5 left-1.5 px-1.5 py-0.5 rounded-md bg-black/65 backdrop-blur border border-white/15 text-[9px] font-bold text-sky-200 uppercase">
                            LIVE GPU
                          </span>
                          {active && (
                            <span className="absolute top-1.5 right-1.5 px-1.5 py-0.5 rounded-md bg-emerald-400 text-slate-950 text-[9px] font-extrabold">
                              ✓
                            </span>
                          )}
                        </div>
                        <div className="p-2 bg-black/65 space-y-0.5">
                          <p className="text-[11px] font-semibold text-white truncate">
                            {settings.language === "hu" ? lp.nameHu : lp.nameEn}
                          </p>
                          <p className="text-[9px] text-sky-300/75 truncate">
                            PrimeStation GPU Engine
                          </p>
                        </div>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* FULL PAGINATED MULTI-SOURCE 4K ONLINE WALLPAPER GALLERY (Wallhaven.cc + Reddit r/... + Steam 4K + Unsplash 4K!) */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-4">
                <div className="flex items-start justify-between gap-3 flex-wrap">
                  <div className="max-w-xl">
                    <p className="text-base font-semibold text-white flex items-center gap-2 flex-wrap">
                      <Globe className="w-4 h-4 text-pink-400" />
                      <span>
                        {settings.language === "hu"
                          ? "4K Online Háttérkép Galéria"
                          : "4K Online Wallpaper Gallery"}
                      </span>
                      <span className="px-2 py-0.5 rounded-full bg-sky-500/20 border border-sky-400/35 text-sky-200 text-[10px] font-mono font-bold">
                        {detectedDisplayW}×{detectedDisplayH}
                      </span>
                      <span className="px-2 py-0.5 rounded-full bg-white/10 text-white/80 text-[10px] font-semibold">
                        {settings.language === "hu" ? `Oldal ${wpPage}` : `Page ${wpPage}`}
                      </span>
                    </p>
                    <p className="text-xs text-white/60 mt-1 leading-relaxed">
                      {settings.language === "hu"
                        ? "Lapozható többforrásos 4K galéria (Wallhaven.cc, Reddit r/WidescreenWallpaper & több subreddit, Steam 4K Art, Unsplash 4K) — minden képen pontos forrás és felbontás jelöléssel!"
                        : "Paginated multi-source 4K gallery (Wallhaven.cc, Reddit subreddits, Steam 4K Art, Unsplash 4K) — explicit source & resolution badges on every wallpaper!"}
                    </p>
                  </div>
                  <div className="flex items-center gap-2 shrink-0 flex-wrap">
                    <button
                      disabled={wpLoading}
                      onClick={() => {
                        ps5Audio.playSelect();
                        setWpBrokenIds({});
                        void loadOnlineWallpapers(wpCategory, wpPage, undefined, true);
                      }}
                      className="px-4 py-2 rounded-full bg-sky-500/25 hover:bg-sky-500/40 border border-sky-400/40 disabled:opacity-45 text-sky-100 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <RefreshCw className={`w-3.5 h-3.5 ${wpLoading ? "animate-spin" : ""}`} />
                      <span>{settings.language === "hu" ? "Frissítés" : "Refresh"}</span>
                    </button>
                  </div>
                </div>

                {/* Native Monitor Resolution Filter Toggle (Default ON! e.g. 3840x2160) */}
                <ToggleRow
                  title={
                    settings.language === "hu"
                      ? `Felbontáshoz legjobban illő képek megjelenítése (${detectedDisplayW}×${detectedDisplayH})`
                      : `Show wallpapers best matching monitor resolution (${detectedDisplayW}×${detectedDisplayH})`
                  }
                  desc={
                    settings.language === "hu"
                      ? `Automatikusan a kijelződ valódi felbontására (${detectedDisplayW}×${detectedDisplayH}) és képarányára szűri a háttérképeket, hogy 4K TV-n is tűélesek legyenek.`
                      : `Automatically filters and prioritizes wallpapers matching your monitor's native ${detectedDisplayW}×${detectedDisplayH} resolution for razor-sharp 4K clarity.`
                  }
                  checked={matchMonitorRes}
                  onToggle={async () => {
                    const next = !matchMonitorRes;
                    await updateSettings({
                      appearance: {
                        ...settings.appearance,
                        matchMonitorResolution: next,
                      },
                    });
                    setWpPage(1);
                    setWpSourceFilter("all");
                    void loadOnlineWallpapers(wpCategory, 1, undefined, true, next);
                  }}
                />

                {/* Curated Online Wallpaper Categories (12 SFW + 3 Opt-In 18+ when enabled!) */}
                <div className="flex flex-wrap gap-2">
                  {[
                    { id: "gaming", labelEn: "🎮 Gaming 4K", labelHu: "🎮 Gaming 4K", mature: false },
                    { id: "esports", labelEn: "🏆 Esports & RGB", labelHu: "🏆 Esport & RGB", mature: false },
                    { id: "cute_pink", labelEn: "🎀 Cute & Pink", labelHu: "🎀 Csajos & Pink", mature: false },
                    { id: "pastel_aesthetic", labelEn: "🦋 Pastel Dream", labelHu: "🦋 Pasztell Álom", mature: false },
                    { id: "sakura", labelEn: "🌸 Sakura & Anime", labelHu: "🌸 Sakura & Anime", mature: false },
                    { id: "winter_christmas", labelEn: "❄️ Winter & Christmas", labelHu: "❄️ Tél & Karácsony", mature: false },
                    { id: "cyberpunk", labelEn: "🌆 Cyberpunk", labelHu: "🌆 Cyberpunk", mature: false },
                    { id: "cars_supercars", labelEn: "🏎️ Supercars 4K", labelHu: "🏎️ Szuperautók 4K", mature: false },
                    { id: "space", labelEn: "🌌 Space & Galaxy", labelHu: "🌌 Űr & Galaxis", mature: false },
                    { id: "nature", labelEn: "🏔️ Nature 4K", labelHu: "🏔️ Természet 4K", mature: false },
                    { id: "fantasy", labelEn: "🐉 Fantasy & Sci-Fi", labelHu: "🐉 Fantasy & Sci-Fi", mature: false },
                    { id: "abstract", labelEn: "✨ Abstract Dark", labelHu: "✨ Absztrakt", mature: false },
                    ...(settings.appearance.allowNsfwWallpapers
                      ? [
                          { id: "mature_anime", labelEn: "🔥 18+ Anime / Waifu", labelHu: "🔥 18+ Anime / Waifu", mature: true },
                          { id: "mature_glamour", labelEn: "💋 18+ Glamour", labelHu: "💋 18+ Glamour", mature: true },
                          { id: "mature_fantasy", labelEn: "🌙 18+ Dark Fantasy", labelHu: "🌙 18+ Dark Fantasy", mature: true },
                        ]
                      : []),
                  ].map((cat) => (
                    <button
                      key={cat.id}
                      onClick={() => {
                        ps5Audio.playTab();
                        setWpCategory(cat.id);
                        setWpPage(1);
                        setWpSourceFilter("all");
                        setWpBrokenIds({});
                        void loadOnlineWallpapers(cat.id, 1);
                      }}
                      className={`px-3.5 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                        wpCategory === cat.id
                          ? "bg-white text-slate-950"
                          : cat.mature
                            ? "bg-rose-500/20 text-rose-200 border border-rose-400/35 hover:bg-rose-500/35"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {settings.language === "hu" ? cat.labelHu : cat.labelEn}
                    </button>
                  ))}
                </div>

                {/* Opt-In 18+ / NSFW Toggle (Strictly OFF by default!) */}
                <div className="pt-2 border-t border-white/10 space-y-3">
                  <ToggleRow
                    title={t.settings.nsfwWallpapersTitle}
                    desc={t.settings.nsfwWallpapersDesc}
                    checked={Boolean(settings.appearance.allowNsfwWallpapers)}
                    onToggle={async () => {
                      const next = !settings.appearance.allowNsfwWallpapers;
                      await updateSettings({
                        appearance: {
                          ...settings.appearance,
                          allowNsfwWallpapers: next,
                        },
                      });
                      const nextCat = !next && wpCategory.startsWith("mature_") ? "gaming" : wpCategory;
                      setWpCategory(nextCat);
                      setWpPage(1);
                      setWpSourceFilter("all");
                      void loadOnlineWallpapers(nextCat, 1, next);
                    }}
                  />

                  {settings.appearance.allowNsfwWallpapers && (
                    <button
                      onClick={() =>
                        openVirtualKeyboard({
                          title: t.settings.wallhavenApiKey,
                          initialValue: settings.appearance.wallhavenApiKey || "",
                          placeholder: "wallhaven.cc API Key (optional)",
                          onSubmit: async (val) => {
                            await updateSettings({
                              appearance: {
                                ...settings.appearance,
                                wallhavenApiKey: val.trim(),
                              },
                            });
                            void loadOnlineWallpapers(wpCategory, 1);
                          },
                        })
                      }
                      className="w-full p-4 rounded-2xl bg-black/30 hover:bg-black/45 border border-rose-400/25 flex items-center justify-between text-left cursor-pointer transition"
                    >
                      <div className="pr-4">
                        <p className="text-sm font-medium text-white">
                          {t.settings.wallhavenApiKey}
                        </p>
                        <p className="text-xs text-white/55 mt-0.5 leading-relaxed">
                          {t.settings.wallhavenApiKeyDesc}
                        </p>
                      </div>
                      <span className="px-3.5 py-1.5 rounded-full bg-white/10 text-xs font-medium shrink-0">
                        {settings.appearance.wallhavenApiKey ? "Configured ✓" : "Set Key"}
                      </span>
                    </button>
                  )}
                </div>

                {/* Source Provider Filter + Top Pagination Controls */}
                {(() => {
                  const uniqueSources = Array.from(
                    new Set(onlineWallpapers.map((w) => w.source || "Online 4K")),
                  );
                  const visibleWallpapers = onlineWallpapers.filter((w) => {
                    if (wpBrokenIds[w.id]) return false;
                    if (wpSourceFilter === "all") return true;
                    return (w.source || "Online 4K") === wpSourceFilter;
                  });
                  const goToPage = (p: number) => {
                    const targetP = Math.max(1, p);
                    ps5Audio.playTab();
                    setWpPage(targetP);
                    setWpSourceFilter("all");
                    setWpBrokenIds({});
                    void loadOnlineWallpapers(wpCategory, targetP, undefined, false);
                  };
                  const pageWindowStart = Math.max(1, wpPage - 2);
                  const pageNums = [0, 1, 2, 3, 4].map((d) => pageWindowStart + d);

                  const PaginationBar = () => (
                    <div
                      data-spatial-row="true"
                      className="flex items-center justify-between gap-2 flex-wrap pt-1"
                    >
                      <button
                        disabled={wpLoading || wpPage <= 1}
                        onClick={() => goToPage(wpPage - 1)}
                        className="px-4 py-2 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 disabled:opacity-35 text-xs font-semibold transition cursor-pointer"
                      >
                        ← {settings.language === "hu" ? "Előző oldal" : "Previous Page"}
                      </button>

                      <div className="flex items-center gap-1.5 flex-wrap">
                        {pageNums.map((num) => (
                          <button
                            key={num}
                            disabled={wpLoading}
                            onClick={() => goToPage(num)}
                            className={`w-9 h-9 rounded-full text-xs font-bold tabular-nums transition cursor-pointer ${
                              num === wpPage
                                ? "bg-sky-500 text-white shadow-lg"
                                : "bg-white/10 text-white/75 hover:bg-white/25 hover:text-white"
                            }`}
                          >
                            {num}
                          </button>
                        ))}
                      </div>

                      <button
                        disabled={wpLoading || wpCooldown}
                        onClick={() => goToPage(wpPage + 1)}
                        className="px-4 py-2 rounded-full bg-sky-500/25 hover:bg-sky-500 border border-sky-400/45 disabled:opacity-35 text-white text-xs font-semibold transition cursor-pointer"
                      >
                        {settings.language === "hu" ? "Következő oldal" : "Next Page"} →
                      </button>
                    </div>
                  );

                  return (
                    <div className="space-y-3.5">
                      {uniqueSources.length > 1 && (
                        <div
                          data-spatial-row="true"
                          className="flex items-center gap-2 flex-wrap"
                        >
                          <span className="text-[10px] font-bold uppercase tracking-wider text-white/50">
                            {settings.language === "hu" ? "Forrás:" : "Source:"}
                          </span>
                          <button
                            onClick={() => {
                              ps5Audio.playTab();
                              setWpSourceFilter("all");
                            }}
                            className={`px-3 py-1 rounded-full text-[11px] font-semibold cursor-pointer transition ${
                              wpSourceFilter === "all"
                                ? "bg-white text-slate-950"
                                : "bg-white/10 text-white/75 hover:bg-white/20"
                            }`}
                          >
                            {t.common.all} ({onlineWallpapers.length})
                          </button>
                          {uniqueSources.map((src) => (
                            <button
                              key={src}
                              onClick={() => {
                                ps5Audio.playTab();
                                setWpSourceFilter(src);
                              }}
                              className={`px-3 py-1 rounded-full text-[11px] font-semibold cursor-pointer transition ${
                                wpSourceFilter === src
                                  ? "bg-sky-500 text-white"
                                  : "bg-white/10 text-white/75 hover:bg-white/20"
                              }`}
                            >
                              {src}
                            </button>
                          ))}
                        </div>
                      )}

                      <PaginationBar />

                      {wpError && (
                        <p className="text-xs text-amber-200/90 bg-amber-500/12 border border-amber-400/25 rounded-xl px-4 py-2.5">
                          {wpError}
                        </p>
                      )}

                      {wpLoading ? (
                        <p className="text-xs text-white/55 py-8 text-center">
                          {t.settings.dynamicWallpapersLoading}
                        </p>
                      ) : visibleWallpapers.length > 0 ? (
                        <>
                          <div className="grid grid-cols-2 md:grid-cols-3 gap-3.5 p-1">
                            {visibleWallpapers.map((wp) => {
                              const applying = wpApplyingId === wp.id;
                              const thumbSrc = resolveAssetUrl(wp.thumbUrl) || wp.thumbUrl;
                              return (
                                <div
                                  key={wp.id}
                                  className="group relative aspect-video rounded-2xl overflow-hidden border border-white/15 hover:border-white transition bg-black/50 shadow-lg"
                                >
                                  <button
                                    onClick={async () => {
                                      if (!isTauriRuntime() || wpApplyingId) return;
                                      ps5Audio.playSelect();
                                      setWpApplyingId(wp.id);
                                      try {
                                        const localPath = await api.applyDynamicWallpaper(
                                          wp.id,
                                          wp.fullUrl,
                                        );
                                        await updateSettings({
                                          appearance: {
                                            ...settings.appearance,
                                            wallpaperPreset: "custom",
                                            customWallpaperPath: localPath,
                                            accentColor:
                                              wp.accent || settings.appearance.accentColor,
                                          },
                                        });
                                        pushToast({
                                          title: t.settings.dynamicWallpapersApplied,
                                          subtitle: `${wp.source || "4K"} • ${wp.resolution}`,
                                          kind: "success",
                                        });
                                      } catch (e) {
                                        pushToast({
                                          title: "Wallpaper",
                                          subtitle: String(e),
                                          kind: "warning",
                                        });
                                      } finally {
                                        setWpApplyingId(null);
                                      }
                                    }}
                                    className="w-full h-full cursor-pointer block text-left"
                                  >
                                    <img
                                      src={thumbSrc}
                                      alt={`${wp.source || "4K"} ${wp.resolution}`}
                                      referrerPolicy="no-referrer"
                                      onError={() =>
                                        setWpBrokenIds((prev) => ({ ...prev, [wp.id]: true }))
                                      }
                                      className="w-full h-full object-cover group-hover:scale-105 transition-transform duration-300"
                                      loading="lazy"
                                      draggable={false}
                                    />
                                    {/* Top Source Attribution Badge */}
                                    <div className="absolute top-2 left-2 right-10 flex items-center gap-1.5">
                                      <span className="px-2 py-0.5 rounded-md bg-black/75 backdrop-blur border border-white/18 text-[10px] font-bold text-sky-200 truncate">
                                        {wp.source || "4K Online"}
                                      </span>
                                    </div>
                                    {/* Bottom Resolution + Apply Status Bar */}
                                    <div className="absolute inset-x-0 bottom-0 px-2.5 py-2 bg-gradient-to-t from-black/92 via-black/55 to-transparent flex items-center justify-between text-[10px] font-semibold text-white">
                                      <span className="font-mono">{wp.resolution}</span>
                                      <span className="flex items-center gap-1.5 text-emerald-300">
                                        {applying ? (
                                          <RefreshCw className="w-3.5 h-3.5 animate-spin text-sky-300" />
                                        ) : (
                                          <span>
                                            {settings.language === "hu" ? "Alkalmazás" : "Apply"}
                                          </span>
                                        )}
                                      </span>
                                    </div>
                                  </button>

                                  {/* Fullscreen Preview Trigger */}
                                  <button
                                    title={settings.language === "hu" ? "Nagyítás" : "Preview"}
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      ps5Audio.playSelect();
                                      setWpPreviewItem(wp);
                                    }}
                                    className="absolute top-2 right-2 w-7 h-7 rounded-full bg-black/75 hover:bg-white text-white hover:text-slate-950 border border-white/20 flex items-center justify-center text-xs transition cursor-pointer"
                                  >
                                    ⤢
                                  </button>
                                </div>
                              );
                            })}
                          </div>
                          <PaginationBar />
                        </>
                      ) : null}

                      {/* Fullscreen 4K Wallpaper Preview Modal */}
                      {wpPreviewItem && (
                        <div
                          onClick={() => setWpPreviewItem(null)}
                          className="fixed inset-0 z-[185] bg-black/90 backdrop-blur-2xl flex flex-col items-center justify-center p-6 xl:p-10 gap-4"
                        >
                          <div
                            onClick={(e) => e.stopPropagation()}
                            className="w-full max-w-5xl space-y-3"
                          >
                            <div className="flex items-center justify-between gap-3">
                              <div className="flex items-center gap-2.5 flex-wrap">
                                <span className="px-3 py-1 rounded-full bg-sky-500/25 border border-sky-400/45 text-sky-200 text-xs font-bold">
                                  {wpPreviewItem.source || "4K Gallery"}
                                </span>
                                <span className="px-3 py-1 rounded-full bg-white/12 text-white text-xs font-mono font-semibold">
                                  {wpPreviewItem.resolution}
                                </span>
                              </div>
                              <div className="flex items-center gap-2">
                                <button
                                  onClick={() => {
                                    const target = wpPreviewItem;
                                    setWpPreviewItem(null);
                                    void applyOnlineWallpaper(target);
                                  }}
                                  className="h-10 px-5 rounded-full bg-white text-slate-950 font-bold text-xs cursor-pointer"
                                >
                                  {settings.language === "hu"
                                    ? "Beállítás háttérképként"
                                    : "Set as Wallpaper"}
                                </button>
                                <button
                                  onClick={() => setWpPreviewItem(null)}
                                  className="h-10 px-4 rounded-full bg-white/12 hover:bg-white/25 text-white text-xs font-semibold cursor-pointer"
                                >
                                  {t.common.close}
                                </button>
                              </div>
                            </div>
                            <img
                              src={wpPreviewItem.fullUrl}
                              alt={wpPreviewItem.resolution}
                              referrerPolicy="no-referrer"
                              className="w-full max-h-[76vh] object-contain rounded-3xl border border-white/20 shadow-2xl bg-black"
                            />
                          </div>
                        </div>
                      )}
                    </div>
                  );
                })()}
              </div>

              {/* Animation Speed + Particle Density + Glass Blur */}
              <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
                <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                  <p className="text-sm font-medium text-white">{t.settings.appearanceAnimSpeed}</p>
                  <div className="flex flex-wrap gap-2">
                    {(["low", "normal", "high"] as const).map((sp) => (
                      <button
                        key={sp}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            appearance: { ...settings.appearance, animationSpeed: sp },
                          });
                        }}
                        className={`px-3.5 py-1.5 rounded-full text-xs font-semibold capitalize cursor-pointer transition ${
                          settings.appearance.animationSpeed === sp
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {sp}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                  <p className="text-sm font-medium text-white">{t.settings.appearanceParticles}</p>
                  <div className="flex flex-wrap gap-2">
                    {(["off", "low", "medium", "high"] as const).map((den) => (
                      <button
                        key={den}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            appearance: { ...settings.appearance, particleDensity: den },
                          });
                        }}
                        className={`px-3 py-1.5 rounded-full text-xs font-semibold capitalize cursor-pointer transition ${
                          settings.appearance.particleDensity === den
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {den}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                  <p className="text-sm font-medium text-white">{t.settings.appearanceGlassBlur}</p>
                  <div className="flex flex-wrap gap-2">
                    {(["subtle", "standard", "frosted"] as const).map((bl) => (
                      <button
                        key={bl}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            appearance: { ...settings.appearance, glassBlur: bl },
                          });
                        }}
                        className={`px-3 py-1.5 rounded-full text-xs font-semibold capitalize cursor-pointer transition ${
                          settings.appearance.glassBlur === bl
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {bl}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              {/* Console Accent Color */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <p className="text-base font-medium text-white">{t.settings.appearanceAccent}</p>
                <div className="flex items-center gap-3 flex-wrap">
                  {ACCENT_COLORS.map((hex) => (
                    <button
                      key={hex}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          appearance: { ...settings.appearance, accentColor: hex },
                        });
                      }}
                      className={`w-9 h-9 rounded-full transition cursor-pointer ${
                        settings.appearance.accentColor === hex
                          ? "ring-3 ring-white scale-110"
                          : "opacity-75 hover:opacity-100"
                      }`}
                      style={{ backgroundColor: hex }}
                    />
                  ))}
                </div>
              </div>

              {/* Responsive UI Scale (Small [default] / Large / Largest — tuned for 1080p, 1440p, 4K TV!) */}
              <div className="p-5 rounded-2xl bg-gradient-to-br from-sky-500/12 via-white/[0.06] to-indigo-500/10 border border-sky-400/30 space-y-3">
                <div>
                  <p className="text-base font-semibold text-white">
                    {t.settings.appearanceUiScale}
                  </p>
                  <p className="text-xs text-white/60 mt-0.5 leading-relaxed">
                    {t.settings.appearanceUiScaleDesc}
                  </p>
                </div>
                <div className="flex flex-wrap gap-2.5">
                  {(["small", "large", "largest"] as const).map((sc) => {
                    const active = (settings.appearance.uiScale || "small") === sc;
                    return (
                      <button
                        key={sc}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            appearance: { ...settings.appearance, uiScale: sc },
                          });
                        }}
                        className={`px-5 py-2 rounded-full text-xs font-semibold cursor-pointer transition ${
                          active
                            ? "bg-white text-slate-950 shadow-lg"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {t.settings.uiScaleOptions[sc]}
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Home Tile Size + 24h Clock */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <p className="text-base font-medium text-white">{t.settings.appearanceTileSize}</p>
                <div className="flex flex-wrap gap-2">
                  {(["compact", "standard", "large"] as const).map((sz) => (
                    <button
                      key={sz}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          appearance: { ...settings.appearance, tileSize: sz },
                        });
                      }}
                      className={`px-4 py-1.5 rounded-full text-xs font-semibold capitalize cursor-pointer transition ${
                        (settings.appearance.tileSize || "standard") === sz
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {sz}
                    </button>
                  ))}
                </div>
              </div>

              <ToggleRow
                title={t.settings.appearanceClock24h}
                checked={settings.appearance.clock24h ?? true}
                onToggle={() =>
                  void updateSettings({
                    appearance: {
                      ...settings.appearance,
                      clock24h: !(settings.appearance.clock24h ?? true),
                    },
                  })
                }
              />

              <ToggleRow
                title={t.settings.appearanceFocusPulse}
                checked={settings.appearance.enableFocusPulse}
                onToggle={() =>
                  void updateSettings({
                    appearance: {
                      ...settings.appearance,
                      enableFocusPulse: !settings.appearance.enableFocusPulse,
                    },
                  })
                }
              />
            </>
          )}

          {activeCat === "news" && (
            <>
              <div className="flex items-start justify-between gap-4 flex-wrap">
                <div className="space-y-1">
                  <h2 className="text-xl font-semibold text-white">{t.settings.newsPortalsTitle}</h2>
                  <p className="text-xs text-white/60 max-w-2xl leading-relaxed">
                    {t.settings.newsPortalsDesc}
                  </p>
                </div>
                <button
                  onClick={() => {
                    ps5Audio.playSelect();
                    void updateSettings({ newsPortals: [] });
                  }}
                  className="px-4 py-2 rounded-full bg-white/10 hover:bg-white/20 text-xs font-semibold text-white cursor-pointer shrink-0 transition"
                >
                  {t.settings.newsUseDefaults}
                </button>
              </div>

              {(["hu", "en"] as const).map((langGroup) => {
                const groupPortals = newsPortalsCatalog.filter((p) => p.language === langGroup);
                if (groupPortals.length === 0) return null;
                const activeSet = new Set(
                  settings.newsPortals.length > 0
                    ? settings.newsPortals
                    : newsPortalsCatalog
                        .filter((p) => p.language === settings.language)
                        .map((p) => p.id),
                );
                return (
                  <div key={langGroup} className="space-y-2.5">
                    <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold pt-1">
                      {langGroup === "hu" ? t.settings.newsPortalsHu : t.settings.newsPortalsIntl}
                    </p>
                    <div className="grid grid-cols-2 sm:grid-cols-3 gap-2.5">
                      {groupPortals.map((portal) => {
                        const enabled = activeSet.has(portal.id);
                        return (
                          <button
                            key={portal.id}
                            onClick={() => {
                              ps5Audio.playSelect();
                              const baseList =
                                settings.newsPortals.length > 0
                                  ? [...settings.newsPortals]
                                  : newsPortalsCatalog
                                      .filter((p) => p.language === settings.language)
                                      .map((p) => p.id);
                              const next = enabled
                                ? baseList.filter((id) => id !== portal.id)
                                : [...baseList, portal.id];
                              void updateSettings({ newsPortals: next });
                            }}
                            className={`p-4 rounded-2xl border flex items-center justify-between gap-2 text-left transition cursor-pointer ${
                              enabled
                                ? "bg-white/[0.12] border-sky-400/55 text-white"
                                : "bg-white/[0.04] border-white/10 text-white/55 hover:bg-white/[0.08]"
                            }`}
                          >
                            <div className="flex items-center gap-2.5 min-w-0">
                              <span
                                className="w-3 h-3 rounded-full shrink-0"
                                style={{ backgroundColor: portal.accent }}
                              />
                              <span className="text-sm font-semibold truncate">{portal.name}</span>
                            </div>
                            <span
                              className={`text-xs font-bold shrink-0 ${
                                enabled ? "text-emerald-400" : "text-white/30"
                              }`}
                            >
                              {enabled ? "✓" : "+"}
                            </span>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                );
              })}

              {/* Custom User RSS Portals */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <div className="flex items-center justify-between gap-3">
                  <p className="text-base font-medium text-white">{t.settings.newsCustomTitle}</p>
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      openVirtualKeyboard({
                        title: t.settings.newsCustomUrl,
                        initialValue: "https://",
                        placeholder: "https://example.com/rss",
                        mode: "url",
                        onSubmit: (rawUrl) => {
                          const url = rawUrl.trim();
                          if (!url || url === "https://") return;
                          let guessedName = "Custom RSS";
                          try {
                            guessedName = new URL(url).hostname.replace(/^www\./, "");
                          } catch {
                            // keep default
                          }
                          openVirtualKeyboard({
                            title: t.settings.newsCustomName,
                            initialValue: guessedName,
                            onSubmit: (name) => {
                              const nextFeeds = [
                                ...(settings.customNewsFeeds ?? []),
                                {
                                  id: `rss-${Date.now()}`,
                                  name: name.trim() || guessedName,
                                  url,
                                  accent: "#38bdf8",
                                },
                              ];
                              void updateSettings({ customNewsFeeds: nextFeeds });
                            },
                          });
                        },
                      });
                    }}
                    className="px-4 py-2 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                  >
                    <Plus className="w-4 h-4" />
                    <span>{t.settings.newsAddCustom}</span>
                  </button>
                </div>

                {(settings.customNewsFeeds ?? []).length > 0 && (
                  <div className="space-y-2">
                    {(settings.customNewsFeeds ?? []).map((feed) => (
                      <div
                        key={feed.id}
                        className="px-4 py-2.5 rounded-xl bg-black/35 border border-white/10 flex items-center justify-between gap-3"
                      >
                        <div className="min-w-0">
                          <p className="text-sm font-semibold text-white truncate">{feed.name}</p>
                          <p className="text-[11px] font-mono text-white/50 truncate">{feed.url}</p>
                        </div>
                        <button
                          onClick={() =>
                            void updateSettings({
                              customNewsFeeds: (settings.customNewsFeeds ?? []).filter(
                                (f) => f.id !== feed.id,
                              ),
                            })
                          }
                          className="text-rose-300 hover:text-rose-200 cursor-pointer"
                        >
                          <Trash2 className="w-4 h-4" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </>
          )}

          {activeCat === "overlay" && (() => {
            const isHu = settings.language === "hu";
            const diag = settings.diagnosticOverlay ?? {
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
            };
            const patchDiag = (patch: Partial<typeof diag>) => {
              void updateSettings({
                diagnosticOverlay: { ...diag, ...patch },
              });
            };
            const hexToRgba = (hex: string, op: number) => {
              const c = hex.replace("#", "");
              const r = parseInt(c.slice(0, 2), 16) || 6;
              const g = parseInt(c.slice(2, 4), 16) || 9;
              const b = parseInt(c.slice(4, 6), 16) || 18;
              return `rgba(${r}, ${g}, ${b}, ${(op / 100).toFixed(2)})`;
            };
            const previewAlign =
              diag.position === "top_right"
                ? "items-start justify-end"
                : diag.position === "top_center"
                  ? "items-start justify-center"
                  : diag.position === "bottom_left"
                    ? "items-end justify-start"
                    : diag.position === "bottom_right"
                      ? "items-end justify-end"
                      : "items-start justify-start";
            const pGpuName = (telemetry?.gpuName || "RTX 4080")
              .replace("NVIDIA GeForce ", "")
              .replace("AMD Radeon ", "")
              .slice(0, 14);
            const pGpuTemp = telemetry?.gpuTempC != null ? Math.round(telemetry.gpuTempC) : 58;
            const pGpuUse = telemetry?.gpuUsagePercent != null ? Math.round(telemetry.gpuUsagePercent) : 86;
            const pGpuClk = telemetry?.gpuClockMhz ?? 2580;
            const pGpuMemClk = telemetry?.gpuMemClockMhz ?? 10500;
            const pGpuFanRpm = telemetry?.gpuFanRpm ?? 1420;
            const pGpuFanPct = telemetry?.gpuFanPercent ?? 45;
            const pGpuPwr = telemetry?.gpuPowerW != null ? Math.round(telemetry.gpuPowerW) : 218;
            const pVramUsed = telemetry?.gpuVramUsedMb ?? 5840;
            const pVramTot = telemetry?.gpuVramTotalMb ?? 12288;
            const pCpuTemp = telemetry?.cpuTempC != null ? Math.round(telemetry.cpuTempC) : 62;
            const pCpuUse = telemetry ? Math.round(telemetry.cpuUsagePercent) : 38;
            const pCpuClk = telemetry?.cpuBoostClockMhz ?? telemetry?.cpuClockMhz ?? 4450;
            const pRamUsed = telemetry ? telemetry.ramUsedGb.toFixed(1) : "14.2";
            const pRamTot = telemetry ? Math.round(telemetry.ramTotalGb) : 32;
            const pRamUsedMb = Math.round((telemetry?.ramUsedGb ?? 14.2) * 1024);
            const pRamTotMb = Math.round((telemetry?.ramTotalGb ?? 32) * 1024);

            return (
              <>
                <div className="space-y-1">
                  <h2 className="text-xl font-semibold text-white flex items-center gap-2.5">
                    <Gauge className="w-5 h-5 text-emerald-400" />
                    <span>
                      {isHu ? "Diagnosztikus Overlay (OSD)" : "Diagnostic Overlay (OSD)"}
                    </span>
                  </h2>
                  <p className="text-xs text-white/60 leading-relaxed">
                    {isHu
                      ? "Natív, átkattintható Windows teljesítmény-overlay játékok és PrimeStation fölé (ETW FPS + NVML/PDH — DLL injektálás nélkül, anti-cheat kompatibilis!)."
                      : "Native click-through Windows performance OSD over live games & PrimeStation (ETW FPS + NVML/PDH — zero DLL injection, anti-cheat safe!)."}
                  </p>
                </div>

                {/* Master Toggle */}
                <ToggleRow
                  title={
                    isHu
                      ? "Diagnosztikus Overlay megjelenítése"
                      : "Enable Diagnostic Overlay (OSD)"
                  }
                  desc={
                    isHu
                      ? "A Vezérlőközpont (Guide / Home gomb) overlayéről is egy kattintással ki- és bekapcsolható."
                      : "Can also be toggled with 1 click right inside the Control Center overlay (Guide / Home button)."
                  }
                  checked={diag.enabled}
                  onToggle={() => patchDiag({ enabled: !diag.enabled })}
                />

                {/* LIVE VISUAL PREVIEW CARD */}
                <div className="rounded-3xl overflow-hidden border border-white/15 bg-gradient-to-br from-[#0e1b2e] via-[#13263d] to-[#08101c] relative p-4 min-h-[210px] flex">
                  <div className="absolute inset-0 bg-[radial-gradient(ellipse_at_70%_40%,rgba(56,189,248,0.16),transparent_60%)] pointer-events-none" />
                  <div className="absolute bottom-2.5 right-3.5 text-[10px] uppercase tracking-[0.2em] text-white/35 font-semibold pointer-events-none">
                    {isHu ? "Élő előnézet" : "Live Preview"}
                  </div>
                  <div className={`relative z-10 w-full flex ${previewAlign}`}>
                    <div
                      className="font-mono leading-snug transition-all duration-200"
                      style={{
                        backgroundColor: hexToRgba(diag.bgColor, diag.bgOpacity),
                        border:
                          diag.bgOpacity >= 15
                            ? "1px solid rgba(220,236,255,0.16)"
                            : "1px solid transparent",
                        borderRadius: diag.mode === "discreet" ? "12px" : "10px",
                        padding: diag.mode === "discreet" ? "7px 11px" : "9px 13px",
                        transform: `scale(${Math.min(1.18, Math.max(0.75, diag.scale))})`,
                        transformOrigin:
                          diag.position === "top_right"
                            ? "top right"
                            : diag.position === "bottom_left"
                              ? "bottom left"
                              : diag.position === "bottom_right"
                                ? "bottom right"
                                : diag.position === "top_center"
                                  ? "top center"
                                  : "top left",
                        textShadow: "1px 1px 2px rgba(0,0,0,0.92)",
                      }}
                    >
                      {diag.mode === "discreet" ? (
                        diag.discreetLayout === "horizontal" ? (
                          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-[11px] font-semibold whitespace-nowrap">
                            {diag.showFps && (
                              <span>
                                <span className="text-rose-300">FPS </span>
                                <span className="text-white">120</span>
                                {diag.showFrametime && (
                                  <span className="text-white/65 font-normal"> 8.3ms</span>
                                )}
                              </span>
                            )}
                            {(diag.showGpuTemp || diag.showGpuUsage || diag.showGpuClock) && (
                              <span>
                                <span className="text-emerald-400">GPU</span>
                                {diag.showGpuTemp && (
                                  <span className="text-amber-300"> {pGpuTemp}°C</span>
                                )}
                                {diag.showGpuUsage && (
                                  <span className="text-orange-400"> {pGpuUse}%</span>
                                )}
                                {diag.showGpuClock && (
                                  <span className="text-white font-normal"> {pGpuClk}MHz</span>
                                )}
                              </span>
                            )}
                            {diag.showVram && (
                              <span>
                                <span className="text-emerald-400">VRAM </span>
                                <span className="text-orange-400">
                                  {pVramUsed}/{pVramTot}MB
                                </span>
                              </span>
                            )}
                            {(diag.showCpuTemp || diag.showCpuUsage || diag.showCpuClock) && (
                              <span>
                                <span className="text-sky-400">CPU</span>
                                {diag.showCpuTemp && (
                                  <span className="text-amber-300"> {pCpuTemp}°C</span>
                                )}
                                {diag.showCpuUsage && (
                                  <span className="text-orange-400"> {pCpuUse}%</span>
                                )}
                                {diag.showCpuClock && (
                                  <span className="text-white font-normal">
                                    {" "}
                                    {(pCpuClk / 1000).toFixed(2)}GHz
                                  </span>
                                )}
                              </span>
                            )}
                            {diag.showRam && (
                              <span>
                                <span className="text-violet-300">RAM </span>
                                <span className="text-white">
                                  {pRamUsed}/{pRamTot}GB
                                </span>
                              </span>
                            )}
                          </div>
                        ) : (
                          <div className="space-y-0.5 text-[11px] font-semibold">
                            {diag.showFps && (
                              <div>
                                <span className="text-rose-300 inline-block w-11">FPS</span>
                                <span className="text-white">120</span>
                                {diag.showFrametime && (
                                  <span className="text-white/65 font-normal"> 8.3 ms</span>
                                )}
                              </div>
                            )}
                            {(diag.showGpuTemp || diag.showGpuUsage || diag.showGpuClock) && (
                              <div>
                                <span className="text-emerald-400 inline-block w-11">GPU</span>
                                {diag.showGpuTemp && (
                                  <span className="text-amber-300">{pGpuTemp}°C </span>
                                )}
                                {diag.showGpuUsage && (
                                  <span className="text-orange-400">{pGpuUse}% </span>
                                )}
                                {diag.showGpuClock && (
                                  <span className="text-white font-normal">{pGpuClk} MHz</span>
                                )}
                              </div>
                            )}
                            {diag.showVram && (
                              <div>
                                <span className="text-emerald-400 inline-block w-11">VRAM</span>
                                <span className="text-orange-400">
                                  {pVramUsed} / {pVramTot} MB
                                </span>
                              </div>
                            )}
                            {(diag.showCpuTemp || diag.showCpuUsage || diag.showCpuClock) && (
                              <div>
                                <span className="text-sky-400 inline-block w-11">CPU</span>
                                {diag.showCpuTemp && (
                                  <span className="text-amber-300">{pCpuTemp}°C </span>
                                )}
                                {diag.showCpuUsage && (
                                  <span className="text-orange-400">{pCpuUse}% </span>
                                )}
                                {diag.showCpuClock && (
                                  <span className="text-white font-normal">{pCpuClk} MHz</span>
                                )}
                              </div>
                            )}
                            {diag.showRam && (
                              <div>
                                <span className="text-violet-300 inline-block w-11">RAM</span>
                                <span className="text-white">
                                  {pRamUsed} / {pRamTot} GB
                                </span>
                              </div>
                            )}
                          </div>
                        )
                      ) : diag.mode === "detailed" ? (
                        <div className="space-y-0.5 text-[11px] font-semibold">
                          {diag.showFps && (
                            <div className="text-white">
                              <span className="inline-block w-16">FPS</span>
                              <span>120</span>
                              {diag.showFrametime && (
                                <span className="text-white/70 font-normal">
                                  {" "}
                                  8.3 ms · 98 min · 118 avg · 144 max
                                </span>
                              )}
                            </div>
                          )}
                          {(diag.showCpuTemp || diag.showCpuUsage || diag.showCpuClock) && (
                            <div>
                              <span className="text-sky-400 inline-block w-16">CPU avg</span>
                              {diag.showCpuTemp && (
                                <span className="text-amber-300">{pCpuTemp}°C </span>
                              )}
                              {diag.showCpuUsage && (
                                <span className="text-white">{pCpuUse}% </span>
                              )}
                              {diag.showCpuClock && (
                                <span className="text-white/90 font-normal">{pCpuClk} MHz</span>
                              )}
                            </div>
                          )}
                          {diag.showCpuPerCore && (
                            <div className="grid grid-cols-2 gap-x-4 text-[10px]">
                              {[1, 2, 3, 4].map((c) => (
                                <div key={c}>
                                  <span className="text-sky-400">CPU {c} </span>
                                  <span className="text-white/90">{22 + c * 9}% </span>
                                  <span className="text-white/75 font-normal">
                                    {pCpuClk - c * 25} MHz
                                  </span>
                                </div>
                              ))}
                            </div>
                          )}
                          {(diag.showGpuTemp ||
                            diag.showGpuUsage ||
                            diag.showGpuClock ||
                            diag.showVram) && (
                            <div>
                              <span className="text-emerald-400 inline-block w-16">GPU</span>
                              {diag.showGpuTemp && (
                                <span className="text-amber-300">{pGpuTemp}°C </span>
                              )}
                              {diag.showGpuUsage && (
                                <span className="text-orange-400">{pGpuUse}% </span>
                              )}
                              {diag.showGpuClock && (
                                <span className="text-white font-normal">{pGpuClk} MHz </span>
                              )}
                              {diag.showGpuMemClock && (
                                <span className="text-white/70 font-normal">{pGpuMemClk} MHz </span>
                              )}
                              {diag.showGpuFan && (
                                <span className="text-white/85 font-normal">{pGpuFanRpm} RPM </span>
                              )}
                              {diag.showGpuPower && (
                                <span className="text-orange-300 font-normal">{pGpuPwr} W </span>
                              )}
                              {diag.showVram && (
                                <span className="text-orange-400">
                                  {pVramUsed}/{pVramTot} MB
                                </span>
                              )}
                            </div>
                          )}
                          {diag.showRam && (
                            <div>
                              <span className="text-violet-300 inline-block w-16">RAM</span>
                              <span className="text-white">
                                {pRamUsed} / {pRamTot} GB
                              </span>
                              <span className="text-white/65 font-normal"> ({pRamUsedMb} MB)</span>
                            </div>
                          )}
                        </div>
                      ) : (
                        /* Normal Mode (Ref Image #1 — RivaTuner / MSI Afterburner bold columns) */
                        <div className="space-y-0.5 text-sm font-bold tracking-tight">
                          {(diag.showGpuTemp || diag.showGpuUsage) && (
                            <div>
                              <span className="text-emerald-400 inline-block w-28">{pGpuName}</span>
                              {diag.showGpuTemp && (
                                <span className="text-orange-400">{pGpuTemp} °C </span>
                              )}
                              {diag.showGpuUsage && (
                                <span className="text-orange-400 ml-2">{pGpuUse} %</span>
                              )}
                            </div>
                          )}
                          {diag.showGpuClock && (
                            <div>
                              <span className="text-emerald-400 inline-block w-28">GPU Clock</span>
                              <span className="text-orange-400">{pGpuClk} MHz</span>
                            </div>
                          )}
                          {diag.showGpuFan && (
                            <div>
                              <span className="text-emerald-400 inline-block w-28">GPU Fan</span>
                              <span className="text-orange-400">
                                {pGpuFanRpm} RPM · {pGpuFanPct} %
                              </span>
                            </div>
                          )}
                          {diag.showVram && (
                            <div>
                              <span className="text-emerald-400 inline-block w-28">VRAM</span>
                              <span className="text-orange-400">
                                {pVramUsed} / {pVramTot} MB
                              </span>
                            </div>
                          )}
                          {(diag.showCpuTemp || diag.showCpuUsage) && (
                            <div>
                              <span className="text-sky-400 inline-block w-28">CPU</span>
                              {diag.showCpuTemp && (
                                <span className="text-orange-400">{pCpuTemp} °C </span>
                              )}
                              {diag.showCpuUsage && (
                                <span className="text-orange-400 ml-2">{pCpuUse} %</span>
                              )}
                            </div>
                          )}
                          {diag.showCpuClock && (
                            <div>
                              <span className="text-sky-400 inline-block w-28">CPU Clock</span>
                              <span className="text-orange-400">{pCpuClk} MHz</span>
                            </div>
                          )}
                          {diag.showRam && (
                            <div>
                              <span className="text-sky-400 inline-block w-28">RAM</span>
                              <span className="text-orange-400">
                                {pRamUsedMb} / {pRamTotMb} MB
                              </span>
                            </div>
                          )}
                          {diag.showFps && (
                            <div>
                              <span className="text-rose-300 inline-block w-28">FPS</span>
                              <span className="text-white">120 FPS</span>
                              {diag.showFrametime && (
                                <span className="text-white/70 text-xs font-normal ml-2">
                                  8.3 ms
                                </span>
                              )}
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  </div>
                </div>

                {/* Display Mode Preset Selector: Discreet / Normal / Detailed */}
                <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                  <p className="text-base font-medium text-white">
                    {isHu ? "Megjelenítési mód" : "Display Style Mode"}
                  </p>
                  <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
                    {(
                      [
                        {
                          id: "discreet",
                          title: isHu ? "Diszkrét mód" : "Discreet Mode",
                          desc: isHu
                            ? "Kisebb, letisztult sáv vagy kompakt kártya, állítható háttérrel."
                            : "Compact minimal pill/card with customizable translucent background.",
                          apply: () =>
                            patchDiag({
                              mode: "discreet",
                              bgOpacity: diag.bgOpacity < 25 ? 76 : diag.bgOpacity,
                              showCpuPerCore: false,
                            }),
                        },
                        {
                          id: "normal",
                          title: isHu ? "Normál mód" : "Normal Mode",
                          desc: isHu
                            ? "Klasszikus RivaTuner / Afterburner stílus — élénk, jól látható sorok."
                            : "Classic bold RivaTuner / Afterburner color-coded OSD rows.",
                          apply: () =>
                            patchDiag({
                              mode: "normal",
                              bgOpacity: diag.bgOpacity > 65 ? 28 : diag.bgOpacity,
                              showCpuPerCore: false,
                            }),
                        },
                        {
                          id: "detailed",
                          title: isHu ? "Részletes mód" : "Detailed Mode",
                          desc: isHu
                            ? "FPS Monitor stílus — magonkénti CPU órajelek, frametime, min/avg/max."
                            : "FPS Monitor matrix — per-core CPU clocks/loads, frametime & min/avg/max.",
                          apply: () =>
                            patchDiag({
                              mode: "detailed",
                              showCpuPerCore: true,
                              showFrametime: true,
                              showGpuMemClock: true,
                            }),
                        },
                      ] as const
                    ).map((m) => {
                      const active = diag.mode === m.id;
                      return (
                        <button
                          key={m.id}
                          onClick={() => {
                            ps5Audio.playSelect();
                            m.apply();
                          }}
                          className={`p-3.5 rounded-2xl border text-left transition cursor-pointer ${
                            active
                              ? "bg-white text-slate-950 border-white shadow-lg"
                              : "bg-white/[0.05] text-white border-white/12 hover:bg-white/12"
                          }`}
                        >
                          <p className="text-sm font-bold">{m.title}</p>
                          <p
                            className={`text-[11px] mt-1 leading-snug ${
                              active ? "text-slate-700" : "text-white/60"
                            }`}
                          >
                            {m.desc}
                          </p>
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Discreet Layout + Screen Position + Visibility */}
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  {diag.mode === "discreet" && (
                    <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                      <p className="text-sm font-medium text-white">
                        {isHu ? "Diszkrét elrendezés" : "Discreet Layout"}
                      </p>
                      <div className="flex flex-wrap gap-2">
                        {(
                          [
                            ["horizontal", isHu ? "Vízszintes sáv" : "Horizontal Bar"],
                            ["vertical", isHu ? "Függőleges kártya" : "Vertical Card"],
                          ] as const
                        ).map(([val, lbl]) => (
                          <button
                            key={val}
                            onClick={() => {
                              ps5Audio.playSelect();
                              patchDiag({ discreetLayout: val });
                            }}
                            className={`px-4 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                              diag.discreetLayout === val
                                ? "bg-white text-slate-950"
                                : "bg-white/10 text-white/80 hover:bg-white/20"
                            }`}
                          >
                            {lbl}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                    <p className="text-sm font-medium text-white">
                      {isHu ? "Képernyő pozíció" : "Screen Position"}
                    </p>
                    <div className="flex flex-wrap gap-2">
                      {(
                        [
                          ["top_left", isHu ? "Bal felső" : "Top Left"],
                          ["top_center", isHu ? "Felső közép" : "Top Center"],
                          ["top_right", isHu ? "Jobb felső" : "Top Right"],
                          ["bottom_left", isHu ? "Bal alsó" : "Bottom Left"],
                          ["bottom_right", isHu ? "Jobb alsó" : "Bottom Right"],
                        ] as const
                      ).map(([pos, lbl]) => (
                        <button
                          key={pos}
                          onClick={() => {
                            ps5Audio.playSelect();
                            patchDiag({ position: pos });
                          }}
                          className={`px-3 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                            diag.position === pos
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {lbl}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-2">
                    <p className="text-sm font-medium text-white">
                      {isHu ? "Megjelenítés" : "Overlay Visibility"}
                    </p>
                    <p className="text-xs text-sky-200/85 leading-relaxed">
                      {isHu
                        ? "A Diagnosztikus Overlay automatikusan csak játék közben jelenik meg — a PrimeStation felületén rejtve marad."
                        : "The Diagnostic Overlay automatically appears only while a game is running — hidden on PrimeStation menus."}
                    </p>
                  </div>

                  <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                    <p className="text-sm font-medium text-white">
                      {isHu ? "Frissítési gyakoriság" : "Refresh Interval"}
                    </p>
                    <div className="flex flex-wrap gap-2">
                      {([250, 500, 1000] as const).map((ms) => (
                        <button
                          key={ms}
                          onClick={() => {
                            ps5Audio.playSelect();
                            patchDiag({ refreshMs: ms });
                          }}
                          className={`px-3.5 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                            diag.refreshMs === ms
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {ms} ms
                        </button>
                      ))}
                    </div>
                  </div>
                </div>

                {/* Background Color, Opacity & Scale Sliders */}
                <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-4">
                  <div className="flex items-center justify-between gap-4 flex-wrap">
                    <p className="text-sm font-medium text-white">
                      {isHu ? "Háttérszín" : "Background Color"}
                    </p>
                    <div className="flex items-center gap-2.5">
                      {OVERLAY_BG_COLORS.map((hex) => (
                        <button
                          key={hex}
                          onClick={() => {
                            ps5Audio.playSelect();
                            patchDiag({ bgColor: hex });
                          }}
                          className={`w-8 h-8 rounded-full border-2 cursor-pointer transition ${
                            diag.bgColor === hex
                              ? "border-white scale-110 ring-2 ring-sky-400"
                              : "border-white/30 opacity-80 hover:opacity-100"
                          }`}
                          style={{ backgroundColor: hex }}
                        />
                      ))}
                    </div>
                  </div>

                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between text-xs">
                      <span className="text-white/80 font-medium">
                        {isHu
                          ? "Háttér átlátszatlansága (0% = teljesen áttetsző)"
                          : "Background Opacity (0% = fully transparent)"}
                      </span>
                      <span className="font-bold text-sky-300 tabular-nums">{diag.bgOpacity}%</span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      step={5}
                      value={diag.bgOpacity}
                      onChange={(e) => patchDiag({ bgOpacity: Number(e.target.value) })}
                      className="w-full accent-sky-400 cursor-pointer"
                    />
                  </div>

                  <div className="space-y-1.5">
                    <div className="flex items-center justify-between text-xs">
                      <span className="text-white/80 font-medium">
                        {isHu ? "Overlay mérete (Betűméret)" : "Overlay Scale (Font Size)"}
                      </span>
                      <span className="font-bold text-sky-300 tabular-nums">
                        {Math.round(diag.scale * 100)}%
                      </span>
                    </div>
                    <input
                      type="range"
                      min={75}
                      max={150}
                      step={5}
                      value={Math.round(diag.scale * 100)}
                      onChange={(e) => patchDiag({ scale: Number(e.target.value) / 100 })}
                      className="w-full accent-sky-400 cursor-pointer"
                    />
                  </div>
                </div>

                {/* Granular Metric Selection */}
                <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold pt-1">
                  {isHu ? "Megjelenített szenzorok és értékek" : "Displayed Sensors & Metrics"}
                </p>
                <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                  <ToggleRow
                    title={isHu ? "FPS számláló (ETW)" : "FPS Counter (ETW)"}
                    checked={diag.showFps}
                    onToggle={() => patchDiag({ showFps: !diag.showFps })}
                  />
                  <ToggleRow
                    title={isHu ? "1% Low & 0.1% Low FPS" : "1% Low & 0.1% Low FPS"}
                    checked={diag.showFpsLows ?? true}
                    onToggle={() => patchDiag({ showFpsLows: !(diag.showFpsLows ?? true) })}
                  />
                  <ToggleRow
                    title={isHu ? "Frametime (ms) + Min/Avg/Max" : "Frametime (ms) + Min/Avg/Max"}
                    checked={diag.showFrametime}
                    onToggle={() => patchDiag({ showFrametime: !diag.showFrametime })}
                  />
                  <ToggleRow
                    title={isHu ? "GPU Hőmérséklet (°C)" : "GPU Temperature (°C)"}
                    checked={diag.showGpuTemp}
                    onToggle={() => patchDiag({ showGpuTemp: !diag.showGpuTemp })}
                  />
                  <ToggleRow
                    title={isHu ? "GPU Terhelés (%)" : "GPU Usage (%)"}
                    checked={diag.showGpuUsage}
                    onToggle={() => patchDiag({ showGpuUsage: !diag.showGpuUsage })}
                  />
                  <ToggleRow
                    title={isHu ? "GPU Órajel (MHz)" : "GPU Core Clock (MHz)"}
                    checked={diag.showGpuClock}
                    onToggle={() => patchDiag({ showGpuClock: !diag.showGpuClock })}
                  />
                  <ToggleRow
                    title={isHu ? "GPU Memória Órajel (MHz)" : "GPU Memory Clock (MHz)"}
                    checked={diag.showGpuMemClock}
                    onToggle={() => patchDiag({ showGpuMemClock: !diag.showGpuMemClock })}
                  />
                  <ToggleRow
                    title={isHu ? "GPU Ventilátor (RPM / %)" : "GPU Fan Speed (RPM / %)"}
                    checked={diag.showGpuFan}
                    onToggle={() => patchDiag({ showGpuFan: !diag.showGpuFan })}
                  />
                  <ToggleRow
                    title={isHu ? "GPU Fogyasztás (W)" : "GPU Power Draw (W)"}
                    checked={diag.showGpuPower}
                    onToggle={() => patchDiag({ showGpuPower: !diag.showGpuPower })}
                  />
                  <ToggleRow
                    title={isHu ? "VRAM (Aktuális / Összes MB)" : "VRAM (Used / Total MB)"}
                    checked={diag.showVram}
                    onToggle={() => patchDiag({ showVram: !diag.showVram })}
                  />
                  <ToggleRow
                    title={isHu ? "CPU Hőmérséklet (°C)" : "CPU Temperature (°C)"}
                    checked={diag.showCpuTemp}
                    onToggle={() => patchDiag({ showCpuTemp: !diag.showCpuTemp })}
                  />
                  <ToggleRow
                    title={isHu ? "CPU Terhelés (%)" : "CPU Usage (%)"}
                    checked={diag.showCpuUsage}
                    onToggle={() => patchDiag({ showCpuUsage: !diag.showCpuUsage })}
                  />
                  <ToggleRow
                    title={isHu ? "CPU Órajel (MHz)" : "CPU Clock (MHz)"}
                    checked={diag.showCpuClock}
                    onToggle={() => patchDiag({ showCpuClock: !diag.showCpuClock })}
                  />
                  <ToggleRow
                    title={
                      isHu
                        ? "CPU Magonkénti frekvencia és terhelés"
                        : "Per-Core CPU Clocks & Usage"
                    }
                    checked={diag.showCpuPerCore}
                    onToggle={() => patchDiag({ showCpuPerCore: !diag.showCpuPerCore })}
                  />
                  <ToggleRow
                    title={isHu ? "RAM Memória (MB / GB)" : "System RAM Usage (MB / GB)"}
                    checked={diag.showRam}
                    onToggle={() => patchDiag({ showRam: !diag.showRam })}
                  />
                </div>
              </>
            );
          })()}

          {activeCat === "widgets" && (
            <>
              <div className="space-y-1">
                <h2 className="text-xl font-semibold text-white">{t.widgets.title}</h2>
                <p className="text-xs text-white/60">{t.widgets.subtitle}</p>
              </div>

              <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold pt-2">
                {t.dashboard.topBarPinsSection}
              </p>
              <div className="space-y-2.5">
                <ToggleRow
                  title={t.dashboard.pinCpuTemp}
                  checked={settings.widgets.topBarCpuTemp}
                  onToggle={() =>
                    void updateSettings({
                      widgets: {
                        ...settings.widgets,
                        topBarCpuTemp: !settings.widgets.topBarCpuTemp,
                      },
                    })
                  }
                />
                <ToggleRow
                  title={t.dashboard.pinGpuTemp}
                  checked={settings.widgets.topBarGpuTemp}
                  onToggle={() =>
                    void updateSettings({
                      widgets: {
                        ...settings.widgets,
                        topBarGpuTemp: !settings.widgets.topBarGpuTemp,
                      },
                    })
                  }
                />
                <ToggleRow
                  title={t.dashboard.pinRam}
                  checked={settings.widgets.topBarRam}
                  onToggle={() =>
                    void updateSettings({
                      widgets: { ...settings.widgets, topBarRam: !settings.widgets.topBarRam },
                    })
                  }
                />
                <ToggleRow
                  title={t.dashboard.pinTorrent}
                  checked={settings.widgets.topBarTorrentSpeed}
                  onToggle={() =>
                    void updateSettings({
                      widgets: {
                        ...settings.widgets,
                        topBarTorrentSpeed: !settings.widgets.topBarTorrentSpeed,
                      },
                    })
                  }
                />
              </div>

              <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold pt-3">
                {t.dashboard.tilesSection}
              </p>
              <div className="space-y-2.5">
                <ToggleRow
                  title={t.dashboard.performanceTile}
                  checked={settings.widgets.showPerformance}
                  onToggle={() =>
                    void updateSettings({
                      widgets: {
                        ...settings.widgets,
                        showPerformance: !settings.widgets.showPerformance,
                      },
                    })
                  }
                />
                <ToggleRow
                  title={t.dashboard.storageTile}
                  checked={settings.widgets.showStorage}
                  onToggle={() =>
                    void updateSettings({
                      widgets: {
                        ...settings.widgets,
                        showStorage: !settings.widgets.showStorage,
                      },
                    })
                  }
                />
                <ToggleRow
                  title={t.dashboard.controllerTile}
                  checked={settings.widgets.showController}
                  onToggle={() =>
                    void updateSettings({
                      widgets: {
                        ...settings.widgets,
                        showController: !settings.widgets.showController,
                      },
                    })
                  }
                />
                <ToggleRow
                  title={t.dashboard.torrentsTile}
                  checked={settings.widgets.showTorrents}
                  onToggle={() =>
                    void updateSettings({
                      widgets: {
                        ...settings.widgets,
                        showTorrents: !settings.widgets.showTorrents,
                      },
                    })
                  }
                />
                <ToggleRow
                  title={t.dashboard.recentGamesTile}
                  checked={settings.widgets.showRecentGames}
                  onToggle={() =>
                    void updateSettings({
                      widgets: {
                        ...settings.widgets,
                        showRecentGames: !settings.widgets.showRecentGames,
                      },
                    })
                  }
                />
                <ToggleRow
                  title={t.dashboard.newsTile}
                  checked={settings.widgets.showNews}
                  onToggle={() =>
                    void updateSettings({
                      widgets: { ...settings.widgets, showNews: !settings.widgets.showNews },
                    })
                  }
                />
              </div>

              {telemetry && telemetry.sensors.length > 0 && (
                <div className="p-5 rounded-2xl bg-black/30 border border-white/10 space-y-3">
                  <p className="text-xs uppercase tracking-widest text-sky-300 font-semibold flex items-center gap-2">
                    <Thermometer className="w-4 h-4" />
                    {t.widgets.sensorsDetected}
                  </p>
                  <div className="grid grid-cols-2 gap-2.5 text-xs">
                    {telemetry.sensors.map((sensor) => (
                      <div
                        key={sensor.label}
                        className="px-3.5 py-2.5 rounded-xl bg-white/[0.05] flex items-center justify-between gap-2"
                      >
                        <span className="text-white/75 truncate">{sensor.label}</span>
                        <span className="font-semibold text-emerald-300 tabular-nums shrink-0">
                          {sensor.tempC.toFixed(1)}°C
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </>
          )}

          {activeCat === "performance" && (
            <>
              <div className="p-5 rounded-2xl bg-gradient-to-br from-emerald-500/12 via-sky-500/8 to-transparent border border-emerald-400/25 space-y-4">
                <div className="flex items-start justify-between gap-4">
                  <div>
                    <p className="text-base font-semibold text-white flex items-center gap-2">
                      <Zap className="w-4 h-4 text-emerald-400" />
                      <span>{t.performance.title}</span>
                    </p>
                    <p className="text-xs text-white/65 mt-1 leading-relaxed">
                      {t.performance.subtitle}
                    </p>
                  </div>
                </div>

                {/* Quick 1-click Performance Presets */}
                <div className="space-y-2">
                  <p className="text-[11px] uppercase tracking-wider text-white/50 font-semibold">
                    {t.performance.presetsLabel}
                  </p>
                  <div className="flex flex-wrap gap-2">
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          performance: {
                            gameModeEnabled: true,
                            pauseAnimationsInGame: true,
                            disableBlurInGame: true,
                            suspendDashboardInGame: true,
                            minimizeOnGameLaunch: true,
                            lowerProcessPriorityInGame: true,
                            suspendAudioInGame: true,
                            reduceControllerPollingInGame: true,
                            pauseTorrentsInGame: true,
                            reduceTorrentPollingInGame: true,
                            ecoModeAlways: false,
                          },
                        });
                      }}
                      className="px-4 py-2 rounded-full bg-emerald-500/25 hover:bg-emerald-500/40 border border-emerald-400/40 text-emerald-100 text-xs font-semibold cursor-pointer transition"
                    >
                      {t.performance.presetMaxFps}
                    </button>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          performance: {
                            gameModeEnabled: true,
                            pauseAnimationsInGame: true,
                            disableBlurInGame: true,
                            suspendDashboardInGame: true,
                            minimizeOnGameLaunch: true,
                            lowerProcessPriorityInGame: true,
                            suspendAudioInGame: true,
                            reduceControllerPollingInGame: true,
                            pauseTorrentsInGame: false,
                            reduceTorrentPollingInGame: true,
                            ecoModeAlways: false,
                          },
                        });
                      }}
                      className="px-4 py-2 rounded-full bg-sky-500/20 hover:bg-sky-500/35 border border-sky-400/35 text-sky-100 text-xs font-semibold cursor-pointer transition"
                    >
                      {t.performance.presetBalanced}
                    </button>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          performance: {
                            gameModeEnabled: true,
                            pauseAnimationsInGame: true,
                            disableBlurInGame: true,
                            suspendDashboardInGame: true,
                            minimizeOnGameLaunch: true,
                            lowerProcessPriorityInGame: true,
                            suspendAudioInGame: true,
                            reduceControllerPollingInGame: true,
                            pauseTorrentsInGame: true,
                            reduceTorrentPollingInGame: true,
                            ecoModeAlways: true,
                          },
                        });
                      }}
                      className="px-4 py-2 rounded-full bg-amber-500/20 hover:bg-amber-500/35 border border-amber-400/35 text-amber-100 text-xs font-semibold cursor-pointer transition"
                    >
                      {t.performance.presetEco}
                    </button>
                  </div>
                </div>
              </div>

              {/* Master Switch */}
              <ToggleRow
                title={t.performance.gameModeEnabled}
                desc={t.performance.gameModeEnabledDesc}
                checked={settings.performance.gameModeEnabled}
                onToggle={() =>
                  void updateSettings({
                    performance: {
                      ...settings.performance,
                      gameModeEnabled: !settings.performance.gameModeEnabled,
                    },
                  })
                }
              />

              {/* Granular In-Game Resource Controls */}
              <div
                className={`space-y-3 transition-opacity ${
                  settings.performance.gameModeEnabled ? "opacity-100" : "opacity-50"
                }`}
              >
                <ToggleRow
                  title={t.performance.pauseAnimations}
                  desc={t.performance.pauseAnimationsDesc}
                  checked={settings.performance.pauseAnimationsInGame}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        pauseAnimationsInGame: !settings.performance.pauseAnimationsInGame,
                      },
                    })
                  }
                />

                <ToggleRow
                  title={t.performance.disableBlur}
                  desc={t.performance.disableBlurDesc}
                  checked={settings.performance.disableBlurInGame}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        disableBlurInGame: !settings.performance.disableBlurInGame,
                      },
                    })
                  }
                />

                <ToggleRow
                  title={t.performance.suspendDashboard}
                  desc={t.performance.suspendDashboardDesc}
                  checked={settings.performance.suspendDashboardInGame}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        suspendDashboardInGame: !settings.performance.suspendDashboardInGame,
                      },
                    })
                  }
                />

                <ToggleRow
                  title={t.performance.minimizeOnLaunch}
                  desc={t.performance.minimizeOnLaunchDesc}
                  checked={settings.performance.minimizeOnGameLaunch}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        minimizeOnGameLaunch: !settings.performance.minimizeOnGameLaunch,
                      },
                    })
                  }
                />

                <ToggleRow
                  title={t.performance.lowerPriority}
                  desc={t.performance.lowerPriorityDesc}
                  checked={settings.performance.lowerProcessPriorityInGame}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        lowerProcessPriorityInGame: !settings.performance.lowerProcessPriorityInGame,
                      },
                    })
                  }
                />

                <ToggleRow
                  title={t.performance.suspendAudio}
                  desc={t.performance.suspendAudioDesc}
                  checked={settings.performance.suspendAudioInGame}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        suspendAudioInGame: !settings.performance.suspendAudioInGame,
                      },
                    })
                  }
                />

                <ToggleRow
                  title={t.performance.reduceController}
                  desc={t.performance.reduceControllerDesc}
                  checked={settings.performance.reduceControllerPollingInGame}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        reduceControllerPollingInGame:
                          !settings.performance.reduceControllerPollingInGame,
                      },
                    })
                  }
                />

                <ToggleRow
                  title={
                    settings.language === "hu"
                      ? "Játék automatikus szüneteltetése Overlay megnyitásakor"
                      : "Auto-Pause Game When Opening In-Game Overlay"
                  }
                  desc={
                    settings.language === "hu"
                      ? "Az overlay megnyitásakor a játék a háttérben látható marad, és a PrimeStation biztonságos Pause (ESC) jelet küld a játéknak."
                      : "Keeps your live game visible behind the translucent overlay and sends a safe Pause (ESC) signal so single-player games pause cleanly."
                  }
                  checked={settings.performance.autoPauseGameOnOverlay ?? true}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        autoPauseGameOnOverlay: !(
                          settings.performance.autoPauseGameOnOverlay ?? true
                        ),
                      },
                    })
                  }
                />

                <ToggleRow
                  title={t.performance.pauseTorrents}
                  desc={t.performance.pauseTorrentsDesc}
                  checked={settings.performance.pauseTorrentsInGame}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        pauseTorrentsInGame: !settings.performance.pauseTorrentsInGame,
                      },
                    })
                  }
                />

                <ToggleRow
                  title={t.performance.reduceTorrentPoll}
                  desc={t.performance.reduceTorrentPollDesc}
                  checked={settings.performance.reduceTorrentPollingInGame}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        reduceTorrentPollingInGame:
                          !settings.performance.reduceTorrentPollingInGame,
                      },
                    })
                  }
                />
              </div>

              {/* Always-On Eco Mode */}
              <div className="pt-2 border-t border-white/10">
                <ToggleRow
                  title={t.performance.ecoModeAlways}
                  desc={t.performance.ecoModeAlwaysDesc}
                  checked={settings.performance.ecoModeAlways}
                  onToggle={() =>
                    void updateSettings({
                      performance: {
                        ...settings.performance,
                        ecoModeAlways: !settings.performance.ecoModeAlways,
                      },
                    })
                  }
                />
              </div>
            </>
          )}

          {activeCat === "display" && (
            <>
              {/* NATIVE MONITOR RESOLUTION & REFRESH RATE (Hz) SWITCHER + LIVE HIDPI TILE RE-CONVERSION */}
              <div className="p-5 rounded-2xl bg-gradient-to-br from-sky-500/16 via-indigo-950/40 to-black/45 border border-sky-400/35 space-y-4">
                <div className="flex items-center justify-between gap-3 flex-wrap">
                  <div>
                    <p className="text-base font-semibold text-white flex items-center gap-2">
                      <Monitor className="w-5 h-5 text-sky-300" />
                      <span>
                        {settings.language === "hu"
                          ? "Felbontás és Képfrissítés (Hz)"
                          : "Display Resolution & Refresh Rate (Hz)"}
                      </span>
                    </p>
                    <p className="text-xs text-white/60 mt-0.5">
                      {displayModes
                        ? `${displayModes.displayName} • ${
                            settings.language === "hu" ? "Aktív:" : "Active:"
                          } ${displayModes.currentWidth}×${displayModes.currentHeight} @ ${displayModes.currentRefreshHz}Hz`
                        : `${detectedDisplayW}×${detectedDisplayH}`}
                    </p>
                  </div>
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      void loadDisplayModes();
                    }}
                    className="px-3.5 py-2 rounded-full bg-white/10 hover:bg-white/20 text-xs font-semibold text-white flex items-center gap-1.5 cursor-pointer transition"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${displayLoading ? "animate-spin" : ""}`} />
                    <span>{settings.language === "hu" ? "Frissítés" : "Refresh"}</span>
                  </button>
                </div>

                {displayModes && displayModes.resolutions.length > 0 && (
                  <>
                    <div className="space-y-2">
                      <p className="text-[11px] uppercase tracking-widest text-white/55 font-semibold">
                        {settings.language === "hu" ? "Felbontás" : "Resolution"}
                      </p>
                      <div className="flex flex-wrap gap-2">
                        {displayModes.resolutions.slice(0, 10).map((res) => {
                          const key = `${res.width}x${res.height}`;
                          const active = selectedResKey === key;
                          const isCurrent =
                            res.width === displayModes.currentWidth &&
                            res.height === displayModes.currentHeight;
                          const tag =
                            res.width >= 3840
                              ? " 4K"
                              : res.width === 2560 && res.height === 1440
                                ? " 1440p"
                                : res.width === 1920 && res.height === 1080
                                  ? " 1080p"
                                  : "";
                          return (
                            <button
                              key={key}
                              onClick={() => {
                                ps5Audio.playSelect();
                                setSelectedResKey(key);
                                if (!res.refreshRates.includes(selectedHz)) {
                                  setSelectedHz(res.refreshRates[0] ?? 60);
                                }
                              }}
                              className={`px-3.5 py-2 rounded-xl text-xs font-semibold transition cursor-pointer tabular-nums ${
                                active
                                  ? "bg-white text-slate-950 shadow-lg"
                                  : "bg-white/10 text-white/85 hover:bg-white/20 border border-white/10"
                              }`}
                            >
                              {res.width}×{res.height}
                              {tag}
                              {isCurrent ? " ✓" : ""}
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    {(() => {
                      const activeResObj =
                        displayModes.resolutions.find(
                          (r) => `${r.width}x${r.height}` === selectedResKey,
                        ) ?? displayModes.resolutions[0];
                      if (!activeResObj) return null;
                      const changed =
                        activeResObj.width !== displayModes.currentWidth ||
                        activeResObj.height !== displayModes.currentHeight ||
                        selectedHz !== displayModes.currentRefreshHz;
                      return (
                        <div className="space-y-3 pt-1">
                          <div className="space-y-2">
                            <p className="text-[11px] uppercase tracking-widest text-white/55 font-semibold">
                              {settings.language === "hu" ? "Képfrissítés (Hz)" : "Refresh Rate (Hz)"}
                            </p>
                            <div className="flex flex-wrap gap-2">
                              {activeResObj.refreshRates.map((hz) => {
                                const active = selectedHz === hz;
                                return (
                                  <button
                                    key={hz}
                                    onClick={() => {
                                      ps5Audio.playSelect();
                                      setSelectedHz(hz);
                                    }}
                                    className={`px-4 py-2 rounded-xl text-xs font-bold transition cursor-pointer tabular-nums ${
                                      active
                                        ? "bg-sky-400 text-slate-950 shadow-lg"
                                        : "bg-white/10 text-white/85 hover:bg-white/20 border border-white/10"
                                    }`}
                                  >
                                    {hz} Hz
                                  </button>
                                );
                              })}
                            </div>
                          </div>

                          <div className="flex items-center gap-3 flex-wrap pt-1">
                            {displayModes.supported && (
                              <button
                                disabled={!changed || applyingDisplayMode}
                                onClick={async () => {
                                  if (!isTauriRuntime()) return;
                                  ps5Audio.playSelect();
                                  setApplyingDisplayMode(true);
                                  try {
                                    const snap = await api.applyDisplayMode(
                                      activeResObj.width,
                                      activeResObj.height,
                                      selectedHz,
                                    );
                                    setDisplayRevertSnap(snap);
                                    await loadDisplayModes();
                                  } catch (e) {
                                    pushToast({
                                      title:
                                        settings.language === "hu"
                                          ? "Felbontásváltás sikertelen"
                                          : "Display Mode Failed",
                                      subtitle: String(e),
                                      kind: "warning",
                                    });
                                  } finally {
                                    setApplyingDisplayMode(false);
                                  }
                                }}
                                className="h-10 px-6 rounded-full bg-white text-slate-950 hover:bg-sky-100 disabled:opacity-40 text-xs font-bold cursor-pointer transition shadow-lg"
                              >
                                {applyingDisplayMode
                                  ? settings.language === "hu"
                                    ? "Alkalmazás..."
                                    : "Applying..."
                                  : settings.language === "hu"
                                    ? `Alkalmazás (${activeResObj.width}×${activeResObj.height} @ ${selectedHz}Hz)`
                                    : `Apply (${activeResObj.width}×${activeResObj.height} @ ${selectedHz}Hz)`}
                              </button>
                            )}

                            <button
                              disabled={rebuildingTiles}
                              onClick={async () => {
                                if (!isTauriRuntime()) return;
                                ps5Audio.playSelect();
                                setRebuildingTiles(true);
                                try {
                                  const count = await api.rebuildGameTiles(
                                    displayModes.currentWidth || detectedDisplayW,
                                    displayModes.currentHeight || detectedDisplayH,
                                    true,
                                  );
                                  pushToast({
                                    title:
                                      settings.language === "hu"
                                        ? "HiDPI csempe képek újrakonvertálva"
                                        : "HiDPI Game Tiles Re-converted",
                                    subtitle: `${count} ${
                                      settings.language === "hu" ? "játék" : "games"
                                    } • ${displayModes.currentWidth}×${displayModes.currentHeight} (Lanczos3)`,
                                    kind: "success",
                                  });
                                } finally {
                                  setRebuildingTiles(false);
                                }
                              }}
                              className="h-10 px-4 rounded-full bg-white/12 hover:bg-white/22 border border-white/15 text-xs font-semibold text-white flex items-center gap-2 cursor-pointer transition disabled:opacity-50"
                            >
                              <Sparkles className="w-3.5 h-3.5 text-sky-300" />
                              <span>
                                {rebuildingTiles
                                  ? settings.language === "hu"
                                    ? "Konvertálás..."
                                    : "Converting..."
                                  : settings.language === "hu"
                                    ? "Csempék újrakonvertálása a monitorhoz (HiDPI)"
                                    : "Re-convert Tiles for Monitor (HiDPI)"}
                              </span>
                            </button>
                          </div>
                        </div>
                      );
                    })()}
                  </>
                )}

                {/* 15-Second Console Display Confirmation Safety Modal */}
                {displayRevertSnap && (
                  <div className="fixed inset-0 z-[190] bg-black/82 backdrop-blur-xl flex items-center justify-center p-6">
                    <div className="w-full max-w-md ps5-glass rounded-3xl border border-sky-400/45 p-7 text-center space-y-5 shadow-2xl">
                      <Monitor className="w-10 h-10 text-sky-300 mx-auto" />
                      <div className="space-y-1.5">
                        <h3 className="text-xl font-bold text-white">
                          {settings.language === "hu"
                            ? "Megtartod az új kijelzőbeállítást?"
                            : "Keep these display settings?"}
                        </h3>
                        <p className="text-sm text-sky-200 font-mono">
                          {displayRevertSnap.width}×{displayRevertSnap.height} @{" "}
                          {displayRevertSnap.refreshHz}Hz
                        </p>
                        <p className="text-xs text-white/60">
                          {settings.language === "hu"
                            ? `Automatikus visszaállítás ${displayRevertCountdown} mp múlva...`
                            : `Reverting automatically in ${displayRevertCountdown}s...`}
                        </p>
                      </div>
                      <div className="flex gap-3">
                        <button
                          onClick={() => {
                            ps5Audio.playSelect();
                            setDisplayRevertSnap(null);
                          }}
                          className="flex-1 py-3 rounded-2xl bg-white text-slate-950 font-bold text-sm cursor-pointer"
                        >
                          {settings.language === "hu" ? "Megtartás (✕)" : "Keep Changes (✕)"}
                        </button>
                        <button
                          onClick={() => {
                            ps5Audio.playBack();
                            void handleRevertDisplayMode();
                          }}
                          className="flex-1 py-3 rounded-2xl bg-white/12 hover:bg-white/22 text-white font-semibold text-sm cursor-pointer"
                        >
                          {settings.language === "hu" ? "Visszaállítás (○)" : "Revert (○)"}
                        </button>
                      </div>
                    </div>
                  </div>
                )}
              </div>

              <ToggleRow
                title={t.settings.startFullscreen}
                desc={t.settings.startFullscreenDesc}
                checked={settings.startFullscreen}
                onToggle={() => {
                  const next = !settings.startFullscreen;
                  void updateSettings({ startFullscreen: next });
                  if (isTauriRuntime()) void api.setFullscreen(next);
                }}
              />

              {/* Configurable Always-on-Top & Window Focus Controls */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <div>
                  <p className="text-base font-semibold text-white">
                    {settings.language === "hu"
                      ? "Ablak- és Always-on-Top viselkedés"
                      : "Window & Always-on-Top Behavior"}
                  </p>
                  <p className="text-xs text-white/55 mt-0.5">
                    {settings.language === "hu"
                      ? "Szabályozd pontosan, mikor maradjon legfelül a PrimeStation és az elindított játékok."
                      : "Fine-tune when PrimeStation and launched games stay Always-on-Top above Windows."}
                  </p>
                </div>

                <ToggleRow
                  title={
                    settings.language === "hu"
                      ? "PrimeStation mindig legfelül (Always on Top)"
                      : "Keep PrimeStation Always on Top"
                  }
                  desc={
                    settings.language === "hu"
                      ? "Teljes képernyős konzol módban a Windows tálca és Start menü fölött tartja a felületet (ablakos módban és játék közben automatikusan kikapcsol)."
                      : "Keeps the fullscreen console above the Windows Taskbar and Start Menu (automatically yields in windowed mode and during gameplay)."
                  }
                  checked={settings.alwaysOnTop ?? true}
                  onToggle={() =>
                    void updateSettings({ alwaysOnTop: !(settings.alwaysOnTop ?? true) })
                  }
                />

                <ToggleRow
                  title={
                    settings.language === "hu"
                      ? "Elindított játékok mindig legfelül (Force Game on Top)"
                      : "Force Launched Games Always on Top"
                  }
                  desc={
                    settings.language === "hu"
                      ? "Játék indításakor erőltetetten előtérben tartja a játék ablakát, hogy háttérablakok ne ugorhassanak elé. Kikapcsolva szabadon Alt+Tabozhatsz."
                      : "Forces launched games above background popups while playing. Disable if you prefer unrestricted Alt+Tab to desktop apps."
                  }
                  checked={settings.forceGameOnTop ?? true}
                  onToggle={() =>
                    void updateSettings({ forceGameOnTop: !(settings.forceGameOnTop ?? true) })
                  }
                />

                <ToggleRow
                  title={
                    settings.language === "hu"
                      ? "Konzol fókusz-védelem (Z-Order Guardian)"
                      : "Console Focus & Popup Guardian"
                  }
                  desc={
                    settings.language === "hu"
                      ? "Megakadályozza, hogy kósza Windows ablakok vagy értesítések elvegyék a fókuszt a PrimeStationtől teljes képernyős módban."
                      : "Prevents stray Windows popups or the Start Menu from stealing focus from PrimeStation while in fullscreen console mode."
                  }
                  checked={settings.keepConsoleForegroundGuard ?? true}
                  onToggle={() =>
                    void updateSettings({
                      keepConsoleForegroundGuard: !(settings.keepConsoleForegroundGuard ?? true),
                    })
                  }
                />

                {/* Game Launch Wait Timeout (30s / 60s / 120s / 300s / Unlimited) */}
                <div className="flex items-center justify-between gap-3 flex-wrap px-2 pt-2 border-t border-white/10">
                  <div>
                    <p className="text-sm font-medium text-white">
                      {settings.language === "hu"
                        ? "Játék indítási várakozási idő"
                        : "Game Launch Wait Timeout"}
                    </p>
                    <p className="text-xs text-white/55">
                      {settings.language === "hu"
                        ? "Mennyi ideig várjon a PrimeStation a játék elindulására (pl. lassú launcherek, shader fordítás, anti-cheat), mielőtt feladná."
                        : "How long PrimeStation waits for a launched game window to appear (e.g. slow launchers, anti-cheat, shader precompile)."}
                    </p>
                  </div>
                  <div className="flex items-center gap-2 flex-wrap">
                    {[
                      { val: 30, hu: "30 mp", en: "30s" },
                      { val: 60, hu: "60 mp", en: "60s" },
                      { val: 120, hu: "120 mp", en: "120s" },
                      { val: 300, hu: "300 mp", en: "300s" },
                      { val: 0, hu: "Korlátlan", en: "Unlimited" },
                    ].map((opt) => {
                      const active = (settings.launchWaitTimeoutSecs ?? 120) === opt.val;
                      return (
                        <button
                          key={opt.val}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({ launchWaitTimeoutSecs: opt.val });
                          }}
                          className={`px-3.5 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                            active
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {settings.language === "hu" ? opt.hu : opt.en}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>

              {/* Physical Mouse Cursor Auto-Show & Auto-Hide Timeout */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
                <ToggleRow
                  title={
                    settings.language === "hu"
                      ? "Fizikai egérkurzor automatikus elrejtése"
                      : "Auto-Hide Physical Mouse Cursor"
                  }
                  desc={
                    settings.language === "hu"
                      ? "A fizikai egér megmozdításakor azonnal megjelenik a kurzor, majd tétlenség után automatikusan eltűnik. (A Kontroller+Egér módot nem érinti!)"
                      : "Moving your physical mouse immediately reveals the cursor, then hides it automatically when idle. (Does not affect Controller Mouse Mode!)"
                  }
                  checked={settings.cursorAutoHide ?? true}
                  onToggle={() =>
                    void updateSettings({ cursorAutoHide: !(settings.cursorAutoHide ?? true) })
                  }
                />

                {(settings.cursorAutoHide ?? true) && (
                  <div className="flex items-center justify-between gap-3 flex-wrap px-2 pt-1">
                    <div>
                      <p className="text-sm font-medium text-white">
                        {settings.language === "hu"
                          ? "Egérkurzor elrejtési késleltetés"
                          : "Mouse Cursor Auto-Hide Delay"}
                      </p>
                      <p className="text-xs text-white/50">
                        {settings.language === "hu"
                          ? "Ennyi másodperc mozdulatlanság után tűnik el a fizikai egérkurzor."
                          : "Seconds of physical mouse stillness before hiding the cursor."}
                      </p>
                    </div>
                    <div className="flex items-center gap-2">
                      {[2, 3, 5, 10].map((sec) => {
                        const active = (settings.cursorAutoHideSeconds ?? 3) === sec;
                        return (
                          <button
                            key={sec}
                            onClick={() => {
                              ps5Audio.playSelect();
                              void updateSettings({ cursorAutoHideSeconds: sec });
                            }}
                            className={`px-3.5 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                              active
                                ? "bg-white text-slate-950 shadow-lg"
                                : "bg-white/10 text-white/80 hover:bg-white/20"
                            }`}
                          >
                            {sec} {settings.language === "hu" ? "mp" : "s"}
                            {sec === 3 ? (settings.language === "hu" ? " (Alap)" : " (Def)") : ""}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>

              <ToggleRow
                title={t.settings.launchOnStartup}
                desc={t.settings.launchOnStartupDesc}
                checked={settings.launchOnStartup}
                onToggle={() =>
                  void updateSettings({ launchOnStartup: !settings.launchOnStartup })
                }
              />
            </>
          )}

          {activeCat === "library" && (
            <>
              <div className="p-4 rounded-2xl bg-sky-500/12 border border-sky-400/30 text-xs text-sky-100/90 leading-relaxed">
                {t.settings.artworkSourcesInfo}
              </div>

              {/* Manual Game Add (.exe + Custom Name for automatic Cover/Icon/Trailer lookup) */}
              <div className="p-5 rounded-2xl bg-gradient-to-br from-sky-500/18 via-indigo-950/40 to-black/40 border border-sky-400/35 flex items-center justify-between gap-4">
                <div>
                  <p className="text-base font-semibold text-white">
                    {t.settings.manualAddTitle}
                  </p>
                  <p className="text-xs text-white/65 mt-1 leading-relaxed">
                    {t.settings.manualAddDesc}
                  </p>
                </div>
                <button
                  onClick={() => {
                    ps5Audio.playSelect();
                    openAddGameModal();
                  }}
                  className="px-5 py-2.5 rounded-full bg-white hover:bg-sky-100 text-slate-950 text-xs font-semibold flex items-center gap-2 shrink-0 cursor-pointer shadow-lg transition"
                >
                  <Gamepad2 className="w-4 h-4" />
                  <span>{t.settings.manualAddBtn}</span>
                </button>
              </div>

              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-4">
                <div className="flex items-center justify-between gap-4">
                  <div>
                    <p className="text-base font-medium text-white">{t.settings.scanFolders}</p>
                    <p className="text-xs text-white/55 mt-1">{t.settings.scanFoldersDesc}</p>
                  </div>
                  <button
                    onClick={() =>
                      openFileBrowser({
                        title: t.settings.addFolder,
                        mode: "folder",
                        onSelect: (folder) => {
                          if (!settings.scanFolders.includes(folder)) {
                            void updateSettings({
                              scanFolders: [...settings.scanFolders, folder],
                            });
                          }
                        },
                      })
                    }
                    className="px-4 py-2 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer"
                  >
                    <FolderPlus className="w-4 h-4" />
                    {t.settings.addFolder}
                  </button>
                </div>

                <div className="space-y-2">
                  {settings.scanFolders.map((folder) => (
                    <div
                      key={folder}
                      className="px-4 py-2.5 rounded-xl bg-black/35 border border-white/10 flex items-center justify-between gap-3"
                    >
                      <span className="text-xs font-mono text-white/85 truncate">{folder}</span>
                      <button
                        onClick={() =>
                          void updateSettings({
                            scanFolders: settings.scanFolders.filter((f) => f !== folder),
                          })
                        }
                        className="text-rose-300 hover:text-rose-200 cursor-pointer"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </div>
                  ))}
                </div>

                <button
                  type="button"
                  onClick={() => {
                    ps5Audio.playSelect();
                    void scanLibrary();
                  }}
                  className="w-full py-3.5 rounded-2xl bg-sky-500/25 hover:bg-sky-500/40 border border-sky-400/45 text-sky-100 text-sm font-semibold flex items-center justify-center gap-2 cursor-pointer transition"
                >
                  <RefreshCw className={`w-4 h-4 ${isScanning ? "animate-spin" : ""}`} />
                  <span>{isScanning ? t.home.scanning : t.settings.scanNow}</span>
                </button>
              </div>

              <button
                onClick={() =>
                  openVirtualKeyboard({
                    title: t.settings.sgdbKey,
                    initialValue: settings.steamgriddbApiKey,
                    onSubmit: (val) => void updateSettings({ steamgriddbApiKey: val.trim() }),
                  })
                }
                className="w-full p-5 rounded-2xl bg-white/[0.06] hover:bg-white/[0.11] border border-white/10 flex items-center justify-between text-left cursor-pointer"
              >
                <div className="pr-4">
                  <p className="text-base font-medium text-white">{t.settings.sgdbKey}</p>
                  <p className="text-xs text-white/55 mt-1">{t.settings.sgdbKeyDesc}</p>
                </div>
                <span className="px-4 py-1.5 rounded-full bg-white/10 text-xs font-mono shrink-0">
                  {settings.steamgriddbApiKey ? "••••••••" : "Optional"}
                </span>
              </button>

              <button
                onClick={() =>
                  openVirtualKeyboard({
                    title: t.settings.rawgKey,
                    initialValue: settings.rawgApiKey,
                    onSubmit: (val) => void updateSettings({ rawgApiKey: val.trim() }),
                  })
                }
                className="w-full p-5 rounded-2xl bg-white/[0.06] hover:bg-white/[0.11] border border-white/10 flex items-center justify-between text-left cursor-pointer"
              >
                <div className="pr-4">
                  <p className="text-base font-medium text-white">{t.settings.rawgKey}</p>
                  <p className="text-xs text-white/55 mt-1">{t.settings.rawgKeyDesc}</p>
                </div>
                <span className="px-4 py-1.5 rounded-full bg-white/10 text-xs font-mono shrink-0">
                  {settings.rawgApiKey ? "••••••••" : "Optional"}
                </span>
              </button>

              {/* Excluded Games Blacklist */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <p className="text-base font-medium text-white flex items-center gap-2">
                      <Ban className="w-4 h-4 text-amber-300" />
                      <span>{t.settings.excludedGamesTitle}</span>
                    </p>
                    <p className="text-xs text-white/55 mt-1">{t.settings.excludedGamesDesc}</p>
                  </div>
                  <span className="px-2.5 py-1 rounded-full bg-white/10 text-xs font-semibold tabular-nums">
                    {(settings.excludedGames ?? []).length}
                  </span>
                </div>

                {(settings.excludedGames ?? []).length === 0 ? (
                  <p className="text-xs text-white/45 py-1">{t.settings.excludedGamesEmpty}</p>
                ) : (
                  <div className="space-y-2 max-h-[200px] overflow-y-auto no-scrollbar">
                    {(settings.excludedGames ?? []).map((ex) => (
                      <div
                        key={ex.id}
                        className="px-4 py-2.5 rounded-xl bg-black/35 border border-white/10 flex items-center justify-between gap-3"
                      >
                        <div className="min-w-0">
                          <p className="text-sm font-medium text-white truncate">{ex.title}</p>
                          <p className="text-[11px] font-mono text-white/45 truncate">
                            {ex.source.toUpperCase()}
                            {ex.executablePath ? ` • ${ex.executablePath}` : ""}
                          </p>
                        </div>
                        <button
                          onClick={() => {
                            ps5Audio.playSelect();
                            void restoreExcludedGame(ex.id);
                          }}
                          className="px-3.5 py-1.5 rounded-full bg-sky-500/25 hover:bg-sky-500 text-sky-100 hover:text-white text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer transition"
                        >
                          <RotateCcw className="w-3.5 h-3.5" />
                          <span>{t.settings.restoreExcluded}</span>
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {/* Clear Entire Library */}
              <div className="p-5 rounded-2xl bg-rose-500/10 border border-rose-400/25 flex items-center justify-between gap-4">
                <div>
                  <p className="text-base font-medium text-rose-100">{t.settings.clearLibrary}</p>
                  <p className="text-xs text-rose-200/65 mt-1">{t.settings.clearLibraryDesc}</p>
                </div>
                {confirmClear ? (
                  <div className="flex gap-2 shrink-0">
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        void clearAllGames();
                        setConfirmClear(false);
                      }}
                      className="px-4 py-2 rounded-full bg-rose-500 text-white text-xs font-semibold cursor-pointer"
                    >
                      {t.settings.clearLibraryConfirm}
                    </button>
                    <button
                      onClick={() => setConfirmClear(false)}
                      className="px-4 py-2 rounded-full bg-white/12 text-white text-xs font-semibold cursor-pointer"
                    >
                      {t.common.cancel}
                    </button>
                  </div>
                ) : (
                  <button
                    onClick={() => setConfirmClear(true)}
                    className="px-5 py-2.5 rounded-full bg-rose-500/25 hover:bg-rose-500 text-rose-100 hover:text-white text-xs font-semibold flex items-center gap-2 shrink-0 cursor-pointer transition"
                  >
                    <Trash2 className="w-4 h-4" />
                    <span>{t.common.delete}</span>
                  </button>
                )}
              </div>
            </>
          )}

          {activeCat === "network" && (
            <>
              <div className="p-6 rounded-2xl bg-gradient-to-br from-sky-500/18 via-slate-900/50 to-black/50 border border-sky-400/30 space-y-4">
                <div className="flex items-center justify-between gap-4">
                  <div className="flex items-center gap-3.5">
                    <div className="w-12 h-12 rounded-2xl bg-sky-500/20 border border-sky-400/35 flex items-center justify-center">
                      {networkStatus?.connectionType === "ethernet" ? (
                        <Network className="w-6 h-6 text-emerald-300" />
                      ) : networkStatus?.connected === false ? (
                        <WifiOff className="w-6 h-6 text-rose-400" />
                      ) : (
                        <Wifi className="w-6 h-6 text-sky-300" />
                      )}
                    </div>
                    <div>
                      <p className="text-lg font-semibold text-white">
                        {networkStatus?.connected
                          ? networkStatus.connectionType === "wifi"
                            ? networkStatus.ssid || t.settings.networkWifi
                            : t.settings.networkEthernet
                          : t.settings.networkDisconnected}
                      </p>
                      <p className="text-xs text-white/60 mt-0.5">
                        {networkStatus?.interfaceName || t.settings.networkTitle}
                        {networkStatus?.signalPercent != null
                          ? ` • ${networkStatus.signalPercent}%`
                          : ""}
                      </p>
                    </div>
                  </div>
                  <button
                    onClick={() => void pollNetwork()}
                    className="px-4 py-2 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer"
                  >
                    <RefreshCw className="w-3.5 h-3.5" />
                    <span>{t.common.refresh}</span>
                  </button>
                </div>

                <div className="grid grid-cols-2 md:grid-cols-4 gap-3 text-xs">
                  <div className="p-3 rounded-xl bg-black/35 border border-white/8">
                    <span className="text-white/50 block">{t.settings.networkIp}</span>
                    <span className="text-white font-mono font-semibold mt-1 block">
                      {networkStatus?.ipAddress || "—"}
                    </span>
                  </div>
                  <div className="p-3 rounded-xl bg-black/35 border border-white/8">
                    <span className="text-white/50 block">{t.settings.networkGateway}</span>
                    <span className="text-white font-mono font-semibold mt-1 block">
                      {networkStatus?.gateway || "—"}
                    </span>
                  </div>
                  <div className="p-3 rounded-xl bg-black/35 border border-white/8">
                    <span className="text-white/50 block">{t.settings.networkDns}</span>
                    <span className="text-white font-mono font-semibold mt-1 block truncate">
                      {networkStatus?.dns?.length ? networkStatus.dns.join(", ") : "—"}
                    </span>
                  </div>
                  <div className="p-3 rounded-xl bg-black/35 border border-white/8">
                    <span className="text-white/50 block">{t.settings.networkSpeed}</span>
                    <span className="text-sky-300 font-mono font-semibold mt-1 block tabular-nums">
                      ↓ {networkStatus?.rxKbps ?? 0} • ↑ {networkStatus?.txKbps ?? 0} KB/s
                    </span>
                  </div>
                </div>
              </div>

              {/* Wi-Fi Scan & Actions */}
              <div className="flex flex-wrap items-center gap-3">
                <button
                  onClick={() => void handleScanWifi()}
                  className="h-11 px-5 rounded-full bg-white hover:bg-sky-100 text-slate-950 text-xs font-semibold flex items-center gap-2 cursor-pointer transition shadow"
                >
                  <RefreshCw className={`w-4 h-4 ${scanningWifi ? "animate-spin" : ""}`} />
                  <span>{scanningWifi ? t.settings.scanningWifi : t.settings.scanWifi}</span>
                </button>

                {networkStatus?.connectionType === "wifi" && (
                  <button
                    onClick={async () => {
                      if (!isTauriRuntime()) return;
                      ps5Audio.playBack();
                      try {
                        await api.disconnectWifi();
                        pushToast({ title: t.toasts.wifiDisconnected, kind: "info" });
                        window.setTimeout(() => void pollNetwork(), 1000);
                      } catch (e) {
                        pushToast({ title: "Wi-Fi", subtitle: String(e), kind: "warning" });
                      }
                    }}
                    className="h-11 px-5 rounded-full bg-rose-500/20 hover:bg-rose-500 border border-rose-400/35 text-rose-100 hover:text-white text-xs font-semibold cursor-pointer transition"
                  >
                    {t.settings.wifiDisconnect}
                  </button>
                )}

                <button
                  onClick={() => {
                    ps5Audio.playSelect();
                    if (isTauriRuntime()) void api.openOsSettings("wifi");
                  }}
                  className="h-11 px-5 rounded-full bg-white/10 hover:bg-white/20 border border-white/15 text-white text-xs font-semibold flex items-center gap-2 cursor-pointer transition"
                >
                  <ExternalLink className="w-4 h-4" />
                  <span>{t.settings.openOsNetwork}</span>
                </button>
              </div>

              {/* Discovered Wi-Fi Networks List */}
              {wifiList.length > 0 && (
                <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                  <p className="text-xs uppercase tracking-widest text-sky-300 font-semibold">
                    {t.settings.wifiNetworksTitle} ({wifiList.length})
                  </p>
                  <div className="space-y-2">
                    {wifiList.map((net) => (
                      <button
                        key={net.ssid}
                        onClick={() => handleConnectWifi(net)}
                        className="w-full p-4 rounded-2xl bg-black/35 hover:bg-white/[0.12] border border-white/10 flex items-center justify-between gap-4 text-left transition cursor-pointer"
                      >
                        <div className="flex items-center gap-3 min-w-0">
                          <Wifi className={`w-5 h-5 shrink-0 ${net.connected ? "text-emerald-400" : "text-sky-300"}`} />
                          <div className="min-w-0">
                            <p className="text-sm font-semibold text-white truncate">{net.ssid}</p>
                            <p className="text-[11px] text-white/50 flex items-center gap-2">
                              <Lock className="w-3 h-3" />
                              <span>{net.security}</span>
                              <span>• {net.signalPercent}%</span>
                            </p>
                          </div>
                        </div>
                        <span
                          className={`px-3.5 py-1.5 rounded-full text-xs font-semibold shrink-0 ${
                            net.connected
                              ? "bg-emerald-500/20 text-emerald-300 border border-emerald-400/35"
                              : "bg-white text-slate-950"
                          }`}
                        >
                          {net.connected ? t.settings.networkConnected : t.settings.wifiConnect}
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </>
          )}

          {activeCat === "bluetooth" && (
            <>
              <div className="p-6 rounded-2xl bg-gradient-to-br from-indigo-500/20 via-sky-950/50 to-black/50 border border-sky-400/35 flex items-center justify-between gap-4 flex-wrap">
                <div className="flex items-center gap-3.5">
                  <div className="w-12 h-12 rounded-2xl bg-sky-500/25 border border-sky-400/40 flex items-center justify-center text-sky-300">
                    <Bluetooth className="w-6 h-6" />
                  </div>
                  <div>
                    <h3 className="text-lg font-semibold text-white">{t.settings.bluetoothTitle}</h3>
                    <p className="text-xs text-white/65 mt-0.5">
                      {bluetoothState?.enabled
                        ? t.settings.bluetoothEnabled
                        : t.settings.bluetoothDisabled}
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2.5 flex-wrap">
                  <button
                    disabled={btDiscovering}
                    onClick={async () => {
                      if (!isTauriRuntime() || btDiscovering) return;
                      ps5Audio.playSelect();
                      setBtDiscovering(true);
                      setBtDiscoveryRan(true);
                      try {
                        const found = await api.bluetoothDiscover();
                        setBtDiscovered(found);
                        void pollBluetooth();
                        if (found.length === 0) {
                          pushToast({
                            kind: "info",
                            title:
                              settings.language === "hu"
                                ? "Nem található új Bluetooth eszköz"
                                : "No nearby unpaired devices found",
                            subtitle:
                              settings.language === "hu"
                                ? "Tedd párosítási módba a kontrollert (DualSense: Create+PS • DS4: Share+PS villogásig)!"
                                : "Put controller in pairing mode (DualSense: Create+PS • DS4: Share+PS until flashing)!",
                          });
                        }
                      } catch (e) {
                        pushToast({
                          kind: "warning",
                          title: "Bluetooth",
                          subtitle: String(e),
                        });
                      } finally {
                        setBtDiscovering(false);
                      }
                    }}
                    className="h-10 px-5 rounded-full bg-white hover:bg-sky-100 text-slate-950 text-xs font-semibold flex items-center gap-2 cursor-pointer shadow transition disabled:opacity-60"
                  >
                    <Plus className={`w-4 h-4 ${btDiscovering ? "animate-spin" : ""}`} />
                    <span>
                      {btDiscovering
                        ? settings.language === "hu"
                          ? "Keresés (5 mp)..."
                          : "Scanning (5s)..."
                        : settings.language === "hu"
                          ? "Közeli eszközök keresése"
                          : "Scan Nearby Devices"}
                    </span>
                  </button>

                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setBtLoading(true);
                      void pollBluetooth().finally(() => setBtLoading(false));
                    }}
                    className="h-10 px-4 rounded-full bg-white/12 hover:bg-white/22 text-white text-xs font-semibold flex items-center gap-2 cursor-pointer transition"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${btLoading ? "animate-spin" : ""}`} />
                    <span>{t.settings.bluetoothScan}</span>
                  </button>

                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      if (isTauriRuntime()) void api.openOsSettings("bluetooth_pair");
                    }}
                    className="h-10 px-4 rounded-full bg-white/10 hover:bg-white/20 border border-white/15 text-white/85 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                    <span>{settings.language === "hu" ? "Windows Bluetooth" : "OS Settings"}</span>
                  </button>
                </div>
              </div>

              <div className="p-4 rounded-2xl bg-sky-500/10 border border-sky-400/25 text-xs text-sky-100/90 leading-relaxed">
                {settings.language === "hu"
                  ? "Új kontroller felvétele közvetlenül itt: Tartsd nyomva a DualSense-en a Create + Home gombot (vagy DUALSHOCK 4-en a Share + Home gombot), amíg gyorsan villog a fénycsík, majd nyomd meg a „Közeli eszközök keresése” gombot!"
                  : "Pair directly inside PrimeStation: Hold Create + PS on DualSense (or Share + PS on DUALSHOCK 4) until the lightbar flashes rapidly, then click Scan Nearby Devices!"}
              </div>

              {/* IN-APP DISCOVERED NEARBY UNPAIRED BLUETOOTH DEVICES */}
              {(btDiscovering || btDiscovered.length > 0 || btDiscoveryRan) && (
                <div className="p-5 rounded-2xl bg-gradient-to-br from-sky-500/14 via-indigo-950/35 to-black/35 border border-sky-400/35 space-y-3">
                  <div className="flex items-center justify-between gap-3">
                    <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold">
                      {settings.language === "hu"
                        ? `Felfedezett új eszközök (${btDiscovered.length})`
                        : `Nearby Unpaired Devices (${btDiscovered.length})`}
                    </p>
                    {btDiscovering && (
                      <span className="text-xs text-sky-200 flex items-center gap-1.5">
                        <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                        <span>
                          {settings.language === "hu"
                            ? "Bluetooth rádió keresése..."
                            : "Inquiring Bluetooth radio..."}
                        </span>
                      </span>
                    )}
                  </div>

                  {btDiscovered.length === 0 && !btDiscovering ? (
                    <p className="text-xs text-white/60 py-1">
                      {settings.language === "hu"
                        ? "Nem látszott párosítási módban lévő Bluetooth eszköz. Győződj meg róla, hogy gyorsan villog az eszköz, majd próbáld újra!"
                        : "No discoverable devices replied. Make sure your controller or headset is flashing in pairing mode and scan again!"}
                    </p>
                  ) : (
                    <div className="space-y-2">
                      {btDiscovered.map((dev) => {
                        const DevIcon =
                          dev.deviceType === "controller"
                            ? Gamepad2
                            : dev.deviceType === "audio"
                              ? Headphones
                              : dev.deviceType === "input"
                                ? Keyboard
                                : Bluetooth;
                        const isPairing = btPairingId === dev.id;
                        return (
                          <div
                            key={dev.id}
                            className="p-3.5 rounded-2xl bg-black/40 border border-white/12 flex items-center justify-between gap-4"
                          >
                            <div className="flex items-center gap-3 min-w-0">
                              <div className="w-10 h-10 rounded-xl bg-sky-500/20 border border-sky-400/35 text-sky-300 flex items-center justify-center shrink-0">
                                <DevIcon className="w-5 h-5" />
                              </div>
                              <div className="min-w-0">
                                <p className="text-sm font-semibold text-white truncate">
                                  {dev.name}
                                </p>
                                <p className="text-[11px] font-mono text-white/50 truncate">
                                  {dev.macAddress || dev.deviceType}
                                </p>
                              </div>
                            </div>

                            <button
                              disabled={Boolean(btPairingId)}
                              onClick={async () => {
                                if (!isTauriRuntime() || btPairingId) return;
                                ps5Audio.playSelect();
                                setBtPairingId(dev.id);
                                try {
                                  await api.bluetoothPair(dev.id, dev.macAddress);
                                  setBtDiscovered((prev) => prev.filter((d) => d.id !== dev.id));
                                  pushToast({
                                    kind: "success",
                                    title:
                                      settings.language === "hu"
                                        ? "Bluetooth eszköz párosítva!"
                                        : "Bluetooth Device Paired!",
                                    subtitle: dev.name,
                                  });
                                  window.setTimeout(() => void pollBluetooth(), 1200);
                                } catch (e) {
                                  pushToast({
                                    kind: "warning",
                                    title:
                                      settings.language === "hu"
                                        ? "Párosítás sikertelen"
                                        : "Pairing Failed",
                                    subtitle: String(e),
                                  });
                                } finally {
                                  setBtPairingId(null);
                                }
                              }}
                              className="h-9 px-4 rounded-full bg-sky-500 hover:bg-sky-400 text-white text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer transition disabled:opacity-50"
                            >
                              {isPairing ? (
                                <>
                                  <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                                  <span>
                                    {settings.language === "hu" ? "Párosítás..." : "Pairing..."}
                                  </span>
                                </>
                              ) : (
                                <>
                                  <Plus className="w-3.5 h-3.5" />
                                  <span>
                                    {settings.language === "hu" ? "Párosítás" : "Pair"}
                                  </span>
                                </>
                              )}
                            </button>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}

              <p className="text-xs uppercase tracking-[0.2em] text-white/50 font-semibold pt-1 px-1">
                {settings.language === "hu" ? "Párosított eszközök" : "Paired Devices"}
              </p>

              <div className="space-y-2.5">
                {!bluetoothState || bluetoothState.devices.length === 0 ? (
                  <div className="p-8 rounded-2xl bg-white/[0.05] border border-white/10 text-center space-y-2">
                    <Bluetooth className="w-9 h-9 text-white/25 mx-auto" />
                    <p className="text-sm text-white/60">{t.settings.bluetoothEmpty}</p>
                  </div>
                ) : (
                  bluetoothState.devices.map((dev) => {
                    const DevIcon =
                      dev.deviceType === "controller"
                        ? Gamepad2
                        : dev.deviceType === "audio"
                          ? Headphones
                          : dev.deviceType === "input"
                            ? Keyboard
                            : Bluetooth;
                    return (
                      <div
                        key={dev.id}
                        className="p-4 rounded-2xl bg-white/[0.06] border border-white/10 flex items-center justify-between gap-4"
                      >
                        <div className="flex items-center gap-3.5 min-w-0">
                          <div
                            className={`w-10 h-10 rounded-xl flex items-center justify-center shrink-0 ${
                              dev.connected
                                ? "bg-sky-500/25 text-sky-300 border border-sky-400/35"
                                : "bg-white/10 text-white/60"
                            }`}
                          >
                            <DevIcon className="w-5 h-5" />
                          </div>
                          <div className="min-w-0">
                            <p className="text-sm font-semibold text-white truncate">{dev.name}</p>
                            <p className="text-[11px] text-white/50">
                              {dev.connected ? t.settings.bluetoothConnected : t.settings.bluetoothPaired}
                              {dev.batteryPercent != null ? ` • Battery ${dev.batteryPercent}%` : ""}
                            </p>
                          </div>
                        </div>
                        <div className="flex items-center gap-2 shrink-0 flex-wrap justify-end">
                          <span
                            className={`px-3 py-1 rounded-full text-[11px] font-semibold ${
                              dev.connected
                                ? "bg-emerald-500/20 text-emerald-300 border border-emerald-400/35"
                                : "bg-white/10 text-white/60"
                            }`}
                          >
                            {dev.connected ? t.settings.bluetoothConnected : t.settings.bluetoothPaired}
                          </span>

                          {dev.connected && (
                            <button
                              onClick={() => {
                                ps5Audio.playSelect();
                                void disconnectBluetooth(dev.id, dev.macAddress);
                              }}
                              className="h-8 px-3 rounded-full bg-amber-500/20 hover:bg-amber-400 hover:text-slate-950 border border-amber-400/35 text-amber-200 text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer"
                            >
                              <Unlink className="w-3.5 h-3.5" />
                              <span>{t.settings.bluetoothDisconnect}</span>
                            </button>
                          )}

                          {btForgetConfirmId === dev.id ? (
                            <div className="flex items-center gap-1.5">
                              <button
                                onClick={() => {
                                  ps5Audio.playBack();
                                  setBtForgetConfirmId(null);
                                  void removeBluetooth(dev.id, dev.macAddress);
                                }}
                                className="h-8 px-3 rounded-full bg-rose-500 text-white text-xs font-semibold cursor-pointer"
                              >
                                {t.settings.bluetoothForgetConfirm}
                              </button>
                              <button
                                onClick={() => setBtForgetConfirmId(null)}
                                className="h-8 px-3 rounded-full bg-white/12 text-white text-xs font-semibold cursor-pointer"
                              >
                                {t.common.cancel}
                              </button>
                            </div>
                          ) : (
                            <button
                              onClick={() => {
                                ps5Audio.playSelect();
                                setBtForgetConfirmId(dev.id);
                              }}
                              className="h-8 px-3 rounded-full bg-rose-500/18 hover:bg-rose-500 border border-rose-400/35 text-rose-200 hover:text-white text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer"
                            >
                              <Trash2 className="w-3.5 h-3.5" />
                              <span>{t.settings.bluetoothForget}</span>
                            </button>
                          )}
                        </div>
                      </div>
                    );
                  })
                )}
              </div>
            </>
          )}

          {activeCat === "dualsense" && (
            <>
              <div className="p-5 rounded-2xl bg-sky-500/12 border border-sky-400/30 space-y-3">
                <div className="flex items-center justify-between gap-4 flex-wrap">
                  <div className="space-y-1">
                    <p className="text-base font-semibold text-white">
                      {controller.connected
                        ? settings.language === "hu"
                          ? `Csatlakoztatott kontrollerek (${controller.connectedControllers?.length || 1})`
                          : `Connected Controllers (${controller.connectedControllers?.length || 1})`
                        : t.controlCenter.controllerDisconnected}
                    </p>
                    {!controller.connected && (
                      <p className="text-xs text-white/60">
                        {t.controlCenter.gamepadFallbackHint}
                      </p>
                    )}
                  </div>
                  <div className="flex items-center gap-2 shrink-0 flex-wrap">
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        if (isTauriRuntime()) void api.setForcedMouseMode(true);
                      }}
                      className="px-4 py-2.5 rounded-full bg-cyan-500/20 hover:bg-cyan-400 border border-cyan-400/45 text-cyan-100 hover:text-slate-950 text-xs font-semibold cursor-pointer transition shrink-0"
                    >
                      {settings.language === "hu"
                        ? `Egér mód (${formatMouseModeCombo(settings.dualsense.mouseModeCombo, settings.language, inputGlyphs)} • ${formatHoldSeconds(settings.dualsense.mouseModeHoldSeconds, settings.language)})`
                        : `Mouse Mode (${formatMouseModeCombo(settings.dualsense.mouseModeCombo, settings.language, inputGlyphs)} • ${formatHoldSeconds(settings.dualsense.mouseModeHoldSeconds, settings.language)})`}
                    </button>
                    <button
                      onClick={() => {
                        ps5Audio.playLaunch();
                        if (isTauriRuntime()) void api.triggerDualSenseHaptic(180, 150, 260);
                      }}
                      className="px-5 py-2.5 rounded-full bg-white text-slate-950 text-xs font-semibold cursor-pointer shrink-0"
                    >
                      {t.controlCenter.testRumble}
                    </button>
                  </div>
                </div>

                {controller.connected && (
                  <div className="space-y-2 pt-1">
                    {(controller.connectedControllers && controller.connectedControllers.length > 0
                      ? controller.connectedControllers
                      : [
                          {
                            id: "primary",
                            slot: 1,
                            name: controller.name,
                            controllerType: controller.controllerType,
                            isDualsense: controller.isDualsense,
                            connectionType: controller.connectionType,
                            remoteSource: controller.remoteSource ?? null,
                            batteryPercent:
                              controller.batteryState === "unknown"
                                ? null
                                : controller.batteryPercent,
                            charging: controller.charging,
                            batteryState: controller.batteryState,
                            lightbarColor: controller.lightbarColor,
                          },
                        ]
                    ).map((ctrl, idx) => (
                      <div
                        key={ctrl.id}
                        className="px-4 py-2.5 rounded-xl bg-black/35 border border-white/10 flex items-center justify-between gap-3 flex-wrap"
                      >
                        <div className="flex items-center gap-2.5 min-w-0">
                          <span
                            className="w-3 h-3 rounded-full shrink-0"
                            style={{
                              backgroundColor: ctrl.lightbarColor || "#0070d1",
                              boxShadow: `0 0 10px ${ctrl.lightbarColor || "#0070d1"}`,
                            }}
                          />
                          <span className="px-2 py-0.5 rounded bg-white/10 text-[11px] font-bold text-white">
                            P{idx + 1}
                          </span>
                          <span className="text-sm font-semibold text-white truncate">
                            {ctrl.name}
                          </span>
                        </div>
                        <div className="flex items-center gap-3 text-xs text-white/80 shrink-0">
                          {ctrl.remoteSource ? (
                            <RemoteControllerBadge remoteSource={ctrl.remoteSource} />
                          ) : (
                            <span
                              className={`uppercase font-mono px-2 py-0.5 rounded text-[10px] ${
                                ctrl.controllerType === "xbox"
                                  ? "bg-emerald-500/20 text-emerald-200 border border-emerald-400/35"
                                  : "bg-white/10"
                              }`}
                            >
                              {ctrl.connectionType === "wireless_adapter"
                                ? "XBOX ADAPTER"
                                : ctrl.connectionType}
                            </span>
                          )}
                          {!ctrl.remoteSource && ctrl.batteryPercent != null && (
                            <ControllerBatteryBadge
                              percent={ctrl.batteryPercent}
                              charging={ctrl.charging}
                              batteryState={ctrl.batteryState}
                            />
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {/* DualSense / DualShock Built-in Controller Speaker Volume (Default 50%!) */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <p className="text-base font-semibold text-white flex items-center gap-2">
                      <Volume2 className="w-4 h-4 text-sky-300" />
                      <span>
                        {settings.language === "hu"
                          ? "DualSense / DualShock hangszóró hangerő"
                          : "DualSense / DualShock Speaker Volume"}
                      </span>
                    </p>
                    <p className="text-xs text-white/55 mt-0.5">
                      {settings.language === "hu"
                        ? "Szabályozza a kontroller beépített hangszóróját USB-n és Bluetooth-on egyaránt (alapértelmezett: 50%)."
                        : "Controls the controller's built-in speaker over both USB and Bluetooth (default: 50%)."}
                    </p>
                  </div>
                  <span className="text-lg font-bold text-sky-300 tabular-nums">
                    {settings.dualsense.speakerVolume ?? 50}%
                  </span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={settings.dualsense.speakerVolume ?? 50}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    if (controller.connectionType !== "usb" || !isTauriRuntime()) {
                      ps5Audio.playSpeakerTestChime(v / 100);
                    }
                    if (isTauriRuntime()) void api.setControllerSpeakerVolume(v, true);
                    void updateSettings({
                      dualsense: { ...settings.dualsense, speakerVolume: v },
                    });
                  }}
                  className="w-full accent-sky-400"
                />
                <div className="flex items-center gap-2 flex-wrap">
                  {[0, 25, 50, 75, 100].map((pct) => {
                    const active = (settings.dualsense.speakerVolume ?? 50) === pct;
                    return (
                      <button
                        key={pct}
                        onClick={() => {
                          if (controller.connectionType !== "usb" || !isTauriRuntime()) {
                            ps5Audio.playSpeakerTestChime(pct / 100);
                          }
                          if (isTauriRuntime()) void api.setControllerSpeakerVolume(pct, true);
                          void updateSettings({
                            dualsense: { ...settings.dualsense, speakerVolume: pct },
                          });
                        }}
                        className={`px-3.5 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer tabular-nums ${
                          active
                            ? "bg-white text-slate-950 shadow"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {pct === 0
                          ? settings.language === "hu"
                            ? "Némítva (0%)"
                            : "Muted (0%)"
                          : pct === 50
                            ? settings.language === "hu"
                              ? "50% (Alap)"
                              : "50% (Def)"
                            : `${pct}%`}
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* PRIMARY UI CONTROLLER SELECTOR (ALL / P1 / P2 / P3 / P4) + INSTANT TAKEOVER SHORTCUT */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <div>
                  <p className="text-base font-medium text-white">
                    {settings.language === "hu"
                      ? "Elsődleges vezérlő kontroller (UI irányítás)"
                      : "Primary UI Controller"}
                  </p>
                  <p className="text-xs text-white/55 mt-0.5 leading-relaxed">
                    {settings.language === "hu"
                      ? "Válaszd ki, hogy melyik kontroller irányíthassa a PrimeStation felületét (DualSense, DUALSHOCK 4 és Xbox Wireless Adapter / Bluetooth / USB együtt is támogatott — az ikonok automatikusan váltanak!)."
                      : "Choose which controller(s) navigate PrimeStation (DualSense, DUALSHOCK 4, and Xbox Wireless Adapter / Bluetooth / USB are all supported simultaneously — button glyphs switch live!)."}
                  </p>
                </div>
                <div className="flex flex-wrap gap-2">
                  {(
                    [
                      [
                        "both",
                        settings.language === "hu"
                          ? "Mindegyik (P1 + P2 + ...)"
                          : "All Connected",
                      ],
                      ["p1", settings.language === "hu" ? "Csak P1 (1. kontroller)" : "P1 Only"],
                      ["p2", settings.language === "hu" ? "Csak P2 (2. kontroller)" : "P2 Only"],
                      ...((controller.connectedControllers?.length ?? 0) >= 3
                        ? ([
                            [
                              "p3",
                              settings.language === "hu" ? "Csak P3 (3. kontroller)" : "P3 Only",
                            ],
                          ] as const)
                        : []),
                      ...((controller.connectedControllers?.length ?? 0) >= 4
                        ? ([
                            [
                              "p4",
                              settings.language === "hu" ? "Csak P4 (4. kontroller)" : "P4 Only",
                            ],
                          ] as const)
                        : []),
                    ] as Array<["both" | "p1" | "p2" | "p3" | "p4", string]>
                  ).map(([mode, label]) => (
                    <button
                      key={mode}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          dualsense: {
                            ...settings.dualsense,
                            primaryControllerMode: mode,
                          },
                        });
                      }}
                      className={`px-4 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                        (settings.dualsense.primaryControllerMode ?? "both") === mode
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>

                {/* Instant 3-Second Control Takeover Keystroke Banner */}
                <div className="p-3.5 rounded-xl bg-sky-500/12 border border-sky-400/30 flex items-center justify-between gap-3 flex-wrap">
                  <div className="text-xs text-sky-100/90 leading-relaxed">
                    <span className="font-bold text-white">
                      {settings.language === "hu"
                        ? "Gyors irányítás-átvétel (Keystroke): "
                        : "Quick Control Takeover Shortcut: "}
                    </span>
                    {settings.language === "hu"
                      ? "Tartsd lenyomva bármelyik csatlakoztatott kontrolleren a D-Pad Fel + L2 + R2 (Xbox: D-Pad Fel + LT + RT) gombokat 3 másodpercig, hogy az adott kontroller azonnal átvegye a vezérlést!"
                      : "Hold D-Pad Up + L2 + R2 (Xbox: D-Pad Up + LT + RT) for 3 seconds on ANY connected controller to instantly take over UI control!"}
                  </div>
                  <span className="px-3 py-1 rounded-full bg-white/15 border border-white/20 text-[11px] font-bold text-white shrink-0">
                    {inputGlyphs === "xbox"
                      ? settings.language === "hu"
                        ? "D-Pad Fel + LT + RT (3 mp)"
                        : "D-Pad Up + LT + RT (3s)"
                      : settings.language === "hu"
                        ? "D-Pad Fel + L2 + R2 (3 mp)"
                        : "D-Pad Up + L2 + R2 (3s)"}
                  </span>
                </div>
              </div>

              {/* PLAYER 2 (P2) DISTINCT LIGHTBAR COLOR PICKER */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <div>
                  <p className="text-base font-medium text-white">
                    {settings.language === "hu"
                      ? "2. kontroller (P2) fénysáv színe"
                      : "Player 2 (P2) Lightbar Color"}
                  </p>
                  <p className="text-xs text-white/55 mt-0.5">
                    {settings.language === "hu"
                      ? "A 2. csatlakoztatott kontroller (pl. DUALSHOCK 4) automatikusan külön színt kap (alapértelmezett: piros), hogy ne keveredjen az 1-essel."
                      : "The second connected controller (e.g. DUALSHOCK 4) automatically uses a distinct LED color (default: crimson red) so P1 and P2 are instantly distinguishable."}
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2.5">
                  {[
                    { hex: "#e11d48", labelHu: "Piros", labelEn: "Red" },
                    { hex: "#10b981", labelHu: "Zöld", labelEn: "Green" },
                    { hex: "#a855f7", labelHu: "Lila", labelEn: "Violet" },
                    { hex: "#f97316", labelHu: "Narancs", labelEn: "Orange" },
                    { hex: "#06b6d4", labelHu: "Cián", labelEn: "Cyan" },
                    { hex: "#eab308", labelHu: "Sárga", labelEn: "Amber" },
                    { hex: "#ec4899", labelHu: "Rózsaszín", labelEn: "Pink" },
                  ].map((sw) => {
                    const active =
                      (settings.dualsense.p2LightbarColor || "#e11d48").toLowerCase() === sw.hex;
                    return (
                      <button
                        key={sw.hex}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            dualsense: {
                              ...settings.dualsense,
                              p2LightbarColor: sw.hex,
                            },
                          });
                        }}
                        className={`px-3.5 py-1.5 rounded-full text-xs font-semibold flex items-center gap-2 transition cursor-pointer border ${
                          active
                            ? "bg-white text-slate-950 border-white"
                            : "bg-white/8 text-white/85 border-white/12 hover:bg-white/16"
                        }`}
                      >
                        <span
                          className="w-3 h-3 rounded-full shrink-0"
                          style={{
                            backgroundColor: sw.hex,
                            boxShadow: `0 0 8px ${sw.hex}`,
                          }}
                        />
                        <span>{settings.language === "hu" ? sw.labelHu : sw.labelEn}</span>
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* PER-GAME AUTOMATIC CONTROLLER INPUT TRANSLATION (XBOX <-> DUALSENSE / DUALSHOCK 4) */}
              {(() => {
                const isHu = settings.language === "hu";
                const masterOn = settings.dualsense.inputTranslationEnabled ?? true;
                const psToXbox = settings.dualsense.translatePsToXbox ?? true;
                const xboxToPs = settings.dualsense.translateXboxToPs ?? true;
                const rumblePass = settings.dualsense.translationRumblePassthrough ?? true;

                return (
                  <div className="p-5 rounded-2xl bg-gradient-to-br from-emerald-500/12 via-sky-500/10 to-black/40 border border-emerald-400/30 space-y-4">
                    <div className="flex items-start justify-between gap-4 flex-wrap">
                      <div className="space-y-1 min-w-0">
                        <div className="flex items-center gap-2 flex-wrap">
                          <Gamepad2 className="w-4 h-4 text-emerald-300 shrink-0" />
                          <p className="text-base font-semibold text-white">
                            {isHu
                              ? "Kontroller bemenet-átfordítás (Xbox ↔ DualSense / DUALSHOCK 4)"
                              : "Controller Input Translation (Xbox ↔ DualSense / DUALSHOCK 4)"}
                          </p>
                          {vigemStatus?.activeMode && vigemStatus.activeMode !== "none" && (
                            <span className="px-2.5 py-0.5 rounded-full text-[11px] font-bold bg-sky-500/25 border border-sky-400/40 text-sky-200">
                              {vigemStatus.activeMode === "ps_to_xbox"
                                ? isHu
                                  ? "Aktív: Virtuális Xbox 360"
                                  : "Active: Virtual Xbox 360"
                                : isHu
                                  ? "Aktív: Virtuális DUALSHOCK 4"
                                  : "Active: Virtual DUALSHOCK 4"}
                            </span>
                          )}
                        </div>
                        <p className="text-xs text-white/65 leading-relaxed">
                          {isHu
                            ? "Ha egy játék csak Xbox kontrollert támogat, a DualSense / DUALSHOCK 4 bemenetet automatikusan virtuális Xbox 360 kontrollerként fordítja át — és ugyanígy fordítva a csak DualShock / DualSense támogatású játékoknál. Játékonként az Options (Xbox: Menu) gomb menüjében állítható be."
                            : "Automatically translates DualSense / DUALSHOCK 4 to a virtual Xbox 360 controller for Xbox-only games, and translates Xbox controllers to a virtual DUALSHOCK 4 for DualSense/DualShock-only games. Configure per title via Options (Xbox: Menu) → Game Controller Support."}
                        </p>
                      </div>
                    </div>

                    {/* Windows ViGEmBus Kernel Driver Status, Version & 1-Click Install/Update */}
                    {systemInfo?.platform === "windows" &&
                      (() => {
                        const vigemDriver = driverUpdates.find((d) => d.id === "vigembus");
                        const vigemInstalled = Boolean(vigemStatus?.installed || vigemDriver?.installed);
                        const vigemHasUpdate = Boolean(vigemDriver?.updateAvailable);
                        return (
                          <div className="p-4 rounded-xl bg-black/35 border border-white/10 space-y-2.5">
                            <div className="flex items-center justify-between gap-3 flex-wrap">
                              <div className="space-y-0.5 min-w-0">
                                <div className="flex items-center gap-2 flex-wrap">
                                  <span className="text-xs font-semibold text-white">
                                    {isHu
                                      ? "ViGEmBus Virtuális Kontroller Illesztőprogram"
                                      : "ViGEmBus Virtual Controller Driver"}
                                  </span>
                                  <span
                                    className={`px-2.5 py-0.5 rounded-full text-[11px] font-bold border ${
                                      vigemHasUpdate
                                        ? "bg-sky-500/25 border-sky-400/45 text-sky-200"
                                        : vigemInstalled
                                          ? "bg-emerald-500/20 border-emerald-400/40 text-emerald-300"
                                          : "bg-amber-500/20 border-amber-400/40 text-amber-200"
                                    }`}
                                  >
                                    {vigemHasUpdate
                                      ? isHu
                                        ? `Frissítés: v${vigemDriver?.latestVersion}`
                                        : `Update: v${vigemDriver?.latestVersion}`
                                      : vigemInstalled
                                        ? isHu
                                          ? `Telepítve${vigemDriver?.installedVersion ? ` (v${vigemDriver.installedVersion})` : " • Kész"}`
                                          : `Installed${vigemDriver?.installedVersion ? ` (v${vigemDriver.installedVersion})` : " • Ready"}`
                                        : isHu
                                          ? "Telepítés szükséges"
                                          : "Required for Emulation"}
                                  </span>
                                </div>
                                <p className="text-[11px] text-white/55">
                                  {isHu
                                    ? `Aláírt Windows kernel driver (${vigemDriver?.latestVersion ? `legújabb: v${vigemDriver.latestVersion}` : "v1.22.0"}), amely a játékok számára valódi Xbox 360 és DUALSHOCK 4 kontrollerként jeleníti meg az átfordított bemenetet.`
                                    : `Signed Windows kernel driver (${vigemDriver?.latestVersion ? `latest: v${vigemDriver.latestVersion}` : "v1.22.0"}) that exposes translated controllers natively to every PC game.`}
                                </p>
                              </div>

                              <div className="flex items-center gap-2 shrink-0 flex-wrap">
                                {(!vigemInstalled || vigemHasUpdate) && (
                                  <button
                                    disabled={vigemBusy}
                                    onClick={async () => {
                                      if (!isTauriRuntime() || vigemBusy) return;
                                      ps5Audio.playSelect();
                                      setVigemBusy(true);
                                      setVigemProgress(2);
                                      try {
                                        await api.installVigembusDriver(
                                          vigemDriver?.downloadUrl ?? null,
                                          vigemHasUpdate,
                                        );
                                        pushToast({
                                          kind: "success",
                                          title: isHu
                                            ? vigemHasUpdate
                                              ? "ViGEmBus frissítve!"
                                              : "ViGEmBus driver telepítve!"
                                            : vigemHasUpdate
                                              ? "ViGEmBus Updated!"
                                              : "ViGEmBus Driver Installed!",
                                          subtitle: isHu
                                            ? "A kontroller-átfordítás azonnal használatra kész."
                                            : "Virtual controller translation is now ready to use.",
                                        });
                                      } catch (e) {
                                        pushToast({
                                          kind: "warning",
                                          title: "ViGEmBus",
                                          subtitle: String(e),
                                        });
                                      } finally {
                                        setVigemBusy(false);
                                        setVigemProgress(null);
                                        void loadPsAccessoriesStatus();
                                        void checkDriverUpdates(true);
                                      }
                                    }}
                                    className="px-4 py-2 rounded-full bg-emerald-400 hover:bg-emerald-300 text-slate-950 text-xs font-bold flex items-center gap-1.5 cursor-pointer transition shrink-0 disabled:opacity-50"
                                  >
                                    <Download className="w-3.5 h-3.5" />
                                    <span>
                                      {vigemBusy
                                        ? vigemProgress != null && vigemProgress < 95
                                          ? `${isHu ? "Letöltés" : "Downloading"} ${vigemProgress}%`
                                          : isHu
                                            ? "Csendes telepítés..."
                                            : "Installing silently..."
                                        : vigemHasUpdate
                                          ? isHu
                                            ? `ViGEmBus frissítése (v${vigemDriver?.latestVersion})`
                                            : `Update ViGEmBus (v${vigemDriver?.latestVersion})`
                                          : isHu
                                            ? "ViGEmBus telepítése (1 kattintás)"
                                            : "Install ViGEmBus (1-Click)"}
                                    </span>
                                  </button>
                                )}

                                <button
                                  disabled={driversChecking}
                                  onClick={() => {
                                    ps5Audio.playSelect();
                                    void checkDriverUpdates(false);
                                  }}
                                  className="px-3.5 py-2 rounded-full bg-white/10 hover:bg-white/20 border border-white/15 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition disabled:opacity-50"
                                >
                                  <RefreshCw
                                    className={`w-3.5 h-3.5 ${driversChecking ? "animate-spin" : ""}`}
                                  />
                                  <span>
                                    {isHu ? "Frissítés keresése" : "Check Updates"}
                                  </span>
                                </button>
                              </div>
                            </div>

                            {vigemProgress != null && (
                              <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                                <div
                                  className="h-full rounded-full bg-gradient-to-r from-emerald-400 to-sky-400 transition-all duration-200"
                                  style={{ width: `${Math.min(100, vigemProgress)}%` }}
                                />
                              </div>
                            )}
                          </div>
                        );
                      })()}

                    {/* ViGEmBus Activation Policy (On-Demand Per Game vs Always vs Strictly Native) */}
                    {(() => {
                      const vigemMode = settings.dualsense.vigemActivationMode || "on_demand";
                      return (
                        <div className="p-4 rounded-xl bg-black/35 border border-white/10 space-y-2.5">
                          <div>
                            <p className="text-xs font-semibold text-white">
                              {isHu
                                ? "ViGEmBus aktiválási mód (Natív elsőbbség)"
                                : "ViGEmBus Activation Policy (Native Priority)"}
                            </p>
                            <p className="text-[11px] text-white/55 mt-0.5 leading-relaxed">
                              {isHu
                                ? "A natív kontroller-támogatás mindig jobb (kevesebb késleltetés, teljes haptika és adaptív ravasz). Ajánlott csak akkor aktiválni a ViGEmBus-t, ha az elindított játék profilja kifejezetten kéri!"
                                : "Native controller input is always preferred (lower latency, full haptics & adaptive triggers). Recommended: activate ViGEmBus ONLY while a game that requires translation is running."}
                            </p>
                          </div>
                          <div className="grid grid-cols-1 md:grid-cols-3 gap-2">
                            {(
                              [
                                {
                                  id: "on_demand",
                                  title: isHu ? "Csak ha a játék kéri (Ajánlott)" : "On-Demand In-Game (Recommended)",
                                  sub: isHu
                                    ? "Alapból natív; csak Xbox/PS-only játéknál aktív"
                                    : "Native by default; attaches only for matching games",
                                },
                                {
                                  id: "always",
                                  title: isHu ? "Mindig aktív (Xbox 360)" : "Always Active (Xbox 360)",
                                  sub: isHu
                                    ? "Folyamatos virtuális Xbox kontroller"
                                    : "Keep virtual Xbox pad connected continuously",
                                },
                                {
                                  id: "disabled",
                                  title: isHu ? "Kikapcsolva (Csak natív)" : "Disabled (Native Only)",
                                  sub: isHu
                                    ? "Soha nem indítja el a ViGEmBus-t"
                                    : "Never attach ViGEmBus virtual controllers",
                                },
                              ] as const
                            ).map((opt) => {
                              const active = vigemMode === opt.id;
                              return (
                                <button
                                  key={opt.id}
                                  onClick={() => {
                                    ps5Audio.playSelect();
                                    void updateSettings({
                                      dualsense: {
                                        ...settings.dualsense,
                                        vigemActivationMode: opt.id,
                                        inputTranslationEnabled: opt.id !== "disabled",
                                      },
                                    });
                                  }}
                                  className={`p-3 rounded-xl border text-left transition cursor-pointer ${
                                    active
                                      ? "bg-white text-slate-950 border-white font-semibold"
                                      : "bg-white/[0.06] text-white/85 border-white/12 hover:bg-white/12"
                                  }`}
                                >
                                  <p className="text-xs font-bold leading-snug">{opt.title}</p>
                                  <p
                                    className={`text-[10px] mt-0.5 leading-snug ${
                                      active ? "text-slate-700" : "text-white/55"
                                    }`}
                                  >
                                    {opt.sub}
                                  </p>
                                </button>
                              );
                            })}
                          </div>
                        </div>
                      );
                    })()}

                    {/* Master Toggle */}
                    <ToggleRow
                      title={
                        isHu
                          ? "Automatikus kontroller-átfordítás engedélyezése"
                          : "Enable Automatic Controller Translation"
                      }
                      desc={
                        isHu
                          ? "Játék indításakor automatikusan elindítja a játék profiljához szükséges virtuális kontrollert, kilépéskor pedig leválasztja."
                          : "Automatically activates the needed virtual controller when launching a game and unplugs it cleanly when you exit."
                      }
                      checked={masterOn}
                      onToggle={() =>
                        void updateSettings({
                          dualsense: {
                            ...settings.dualsense,
                            inputTranslationEnabled: !masterOn,
                          },
                        })
                      }
                    />

                    {/* Granular Direction & Rumble Controls */}
                    <div className={`space-y-2.5 transition-opacity ${masterOn ? "opacity-100" : "opacity-45"}`}>
                      <ToggleRow
                        title={
                          isHu
                            ? "DualSense / DUALSHOCK 4 → Xbox 360 (XInput)"
                            : "DualSense / DUALSHOCK 4 → Xbox 360 (XInput)"
                        }
                        desc={
                          isHu
                            ? "Csak Xbox támogatású játékoknál a Sony kontroller bemenetét valódi Xbox 360 kontrollerként adja át a játéknak."
                            : "For Xbox-only games, translates DualSense / DUALSHOCK 4 input into a standard virtual Xbox 360 controller."
                        }
                        checked={psToXbox}
                        onToggle={() =>
                          void updateSettings({
                            dualsense: {
                              ...settings.dualsense,
                              translatePsToXbox: !psToXbox,
                            },
                          })
                        }
                      />

                      <ToggleRow
                        title={
                          isHu
                            ? "Xbox → DUALSHOCK 4"
                            : "Xbox → DUALSHOCK 4"
                        }
                        desc={
                          isHu
                            ? "Csak DualShock / DualSense támogatású játékoknál az Xbox kontroller bemenetét virtuális DUALSHOCK 4 kontrollerként adja át."
                            : "For DualShock / DualSense-only games, translates Xbox controller input into a virtual wired DUALSHOCK 4."
                        }
                        checked={xboxToPs}
                        onToggle={() =>
                          void updateSettings({
                            dualsense: {
                              ...settings.dualsense,
                              translateXboxToPs: !xboxToPs,
                            },
                          })
                        }
                      />

                      <ToggleRow
                        title={
                          isHu
                            ? "Rezgés-visszacsatolás továbbítása"
                            : "Rumble Feedback Passthrough"
                        }
                        desc={
                          isHu
                            ? "Az Xbox-only játékok által küldött rezgést valós időben továbbítja a fizikai DualSense / DUALSHOCK 4 motorjaira."
                            : "Forwards in-game Xbox vibration feedback in real time back to your physical DualSense / DUALSHOCK 4 motors."
                        }
                        checked={rumblePass}
                        onToggle={() =>
                          void updateSettings({
                            dualsense: {
                              ...settings.dualsense,
                              translationRumblePassthrough: !rumblePass,
                            },
                          })
                        }
                      />
                    </div>
                  </div>
                );
              })()}

              {/* Windows-only Official PlayStation Accessories Installer & Firmware Updater */}
              {systemInfo?.platform === "windows" && (
                <div className="p-5 rounded-2xl bg-gradient-to-br from-indigo-500/15 via-sky-500/10 to-black/30 border border-sky-400/30 space-y-3">
                  <div className="flex items-start justify-between gap-4 flex-wrap">
                    <div className="space-y-1 min-w-0">
                      <div className="flex items-center gap-2 flex-wrap">
                        <p className="text-base font-semibold text-white">
                          PlayStation Accessories (DualSense Driver &amp; Firmware)
                        </p>
                        {(() => {
                          const psDriver = driverUpdates.find((d) => d.id === "ps_accessories");
                          const hasUpd = Boolean(psDriver?.updateAvailable);
                          const inst = Boolean(psAccStatus?.installed || psDriver?.installed);
                          return (
                            <span
                              className={`px-2.5 py-0.5 rounded-full text-[11px] font-bold border ${
                                hasUpd
                                  ? "bg-sky-500/25 border-sky-400/45 text-sky-200"
                                  : inst
                                    ? "bg-emerald-500/20 border-emerald-400/40 text-emerald-300"
                                    : "bg-white/10 border-white/15 text-white/70"
                              }`}
                            >
                              {hasUpd
                                ? settings.language === "hu"
                                  ? `Frissítés: v${psDriver?.latestVersion}`
                                  : `Update: v${psDriver?.latestVersion}`
                                : inst
                                  ? settings.language === "hu"
                                    ? `Telepítve${psDriver?.installedVersion ? ` (v${psDriver.installedVersion})` : ""}`
                                    : `Installed${psDriver?.installedVersion ? ` (v${psDriver.installedVersion})` : ""}`
                                  : settings.language === "hu"
                                    ? "Nincs telepítve"
                                    : "Not Installed"}
                            </span>
                          );
                        })()}
                      </div>
                      <p className="text-xs text-white/65 leading-relaxed">
                        {settings.language === "hu"
                          ? "Hivatalos Windows alkalmazás a DualSense kontroller firmware frissítéséhez (fwupdater.dl.playstation.net)."
                          : "Official Windows app for updating DualSense controller firmware (fwupdater.dl.playstation.net)."}
                      </p>
                    </div>

                    <div className="flex items-center gap-2 shrink-0 flex-wrap">
                      <button
                        disabled={psAccBusy}
                        onClick={async () => {
                          if (!isTauriRuntime() || psAccBusy) return;
                          ps5Audio.playSelect();
                          setPsAccBusy(true);
                          setPsAccProgress(psAccStatus?.installed ? null : 1);
                          try {
                            const res = await api.installOrLaunchDualSenseAccessories(false);
                            if (res === "launched") {
                              setPsAccBusy(false);
                              setPsAccProgress(null);
                              pushToast({
                                kind: "success",
                                title: "PlayStation Accessories",
                                subtitle:
                                  settings.language === "hu"
                                    ? "Alkalmazás elindítva (Egér mód aktív)."
                                    : "Application launched (Mouse Mode active).",
                              });
                            } else {
                              pushToast({
                                kind: "info",
                                title: "PlayStation Accessories",
                                subtitle:
                                  settings.language === "hu"
                                    ? "Telepítő elindítva — a kontroller-egérrel végigkattinthatod."
                                    : "Installer started — use controller mouse to complete setup.",
                              });
                            }
                          } catch (e) {
                            setPsAccBusy(false);
                            setPsAccProgress(null);
                            pushToast({
                              kind: "warning",
                              title: "PlayStation Accessories",
                              subtitle: String(e),
                            });
                          }
                        }}
                        className="px-4 py-2 rounded-full bg-white text-slate-950 hover:bg-sky-100 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition disabled:opacity-50"
                      >
                        <Download className="w-3.5 h-3.5" />
                        <span>
                          {psAccBusy
                            ? psAccProgress != null && psAccProgress < 100
                              ? `${settings.language === "hu" ? "Letöltés" : "Downloading"} ${psAccProgress}%`
                              : settings.language === "hu"
                                ? "Telepítés folyamatban..."
                                : "Installing..."
                            : psAccStatus?.installed
                              ? settings.language === "hu"
                                ? "Indítás (Kontroller frissítés)"
                                : "Launch (Update Controller)"
                              : settings.language === "hu"
                                ? "PlayStation Accessories telepítése"
                                : "Install PlayStation Accessories"}
                        </span>
                      </button>

                      {psAccStatus?.installed && (
                        <button
                          disabled={psAccBusy}
                          onClick={async () => {
                            if (!isTauriRuntime() || psAccBusy) return;
                            ps5Audio.playSelect();
                            setPsAccBusy(true);
                            setPsAccProgress(1);
                            try {
                              await api.installOrLaunchDualSenseAccessories(true);
                              pushToast({
                                kind: "info",
                                title: "PlayStation Accessories",
                                subtitle:
                                  settings.language === "hu"
                                    ? "Telepítő elindítva újratelepítéshez."
                                    : "Installer started for reinstall.",
                              });
                            } catch (e) {
                              setPsAccBusy(false);
                              setPsAccProgress(null);
                              pushToast({
                                kind: "warning",
                                title: "PlayStation Accessories",
                                subtitle: String(e),
                              });
                            }
                          }}
                          className="px-3.5 py-2 rounded-full bg-white/10 hover:bg-white/20 border border-white/15 text-white text-xs font-semibold cursor-pointer transition disabled:opacity-50"
                        >
                          {settings.language === "hu" ? "Újratelepítés" : "Reinstall"}
                        </button>
                      )}
                    </div>
                  </div>

                  {psAccProgress != null && (
                    <div className="space-y-1">
                      <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                        <div
                          className="h-full rounded-full bg-gradient-to-r from-sky-400 to-cyan-300 transition-all duration-200"
                          style={{ width: `${Math.min(100, psAccProgress)}%` }}
                        />
                      </div>
                    </div>
                  )}
                </div>
              )}

              <ToggleRow
                title={t.settings.dualsenseEnable}
                desc={t.settings.dualsenseEnableDesc}
                checked={settings.dualsense.enabled}
                onToggle={() =>
                  void updateSettings({
                    dualsense: { ...settings.dualsense, enabled: !settings.dualsense.enabled },
                  })
                }
              />

              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <p className="text-base font-medium text-white">{t.settings.lightbarMode}</p>
                <div className="flex flex-wrap gap-2">
                  {(["game_sync", "ps5_blue", "custom", "off"] as const).map((mode) => (
                    <button
                      key={mode}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          dualsense: { ...settings.dualsense, lightbarMode: mode },
                        });
                      }}
                      className={`px-4 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                        settings.dualsense.lightbarMode === mode
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {t.settings.lightbarModes[mode]}
                    </button>
                  ))}
                </div>
              </div>

              <ToggleRow
                title={t.settings.haptics}
                checked={settings.dualsense.hapticsEnabled}
                onToggle={() =>
                  void updateSettings({
                    dualsense: {
                      ...settings.dualsense,
                      hapticsEnabled: !settings.dualsense.hapticsEnabled,
                    },
                  })
                }
              />

              <ToggleRow
                title={t.settings.touchpadMouse}
                checked={settings.dualsense.touchpadMouseEnabled}
                onToggle={() =>
                  void updateSettings({
                    dualsense: {
                      ...settings.dualsense,
                      touchpadMouseEnabled: !settings.dualsense.touchpadMouseEnabled,
                    },
                  })
                }
              />

              {/* CUSTOMIZABLE MOUSE MODE ACTIVATION COMBO & HOLD DURATION */}
              {(() => {
                const isHu = settings.language === "hu";
                const activeCombo = settings.dualsense.mouseModeCombo ?? DEFAULT_MOUSE_MODE_COMBO;
                const activeHold =
                  settings.dualsense.mouseModeHoldSeconds ?? DEFAULT_MOUSE_MODE_HOLD_SECONDS;

                const saveMouseShortcut = (nextCombo: string[], nextHold: number) => {
                  const clampedHold = Math.round(Math.min(10, Math.max(0.5, nextHold)) * 2) / 2;
                  ps5Audio.playSelect();
                  void updateSettings({
                    dualsense: {
                      ...settings.dualsense,
                      mouseModeCombo: nextCombo,
                      mouseModeHoldSeconds: clampedHold,
                    },
                  });
                };

                const toggleButtonInCombo = (btnId: string) => {
                  const exists = activeCombo.includes(btnId);
                  const next = exists
                    ? activeCombo.filter((b) => b !== btnId)
                    : [...activeCombo, btnId];
                  saveMouseShortcut(next, activeHold);
                };

                const isSameCombo = (a: string[], b: string[]) =>
                  a.length === b.length && a.every((x) => b.includes(x));

                return (
                  <div className="p-5 rounded-2xl bg-gradient-to-br from-cyan-500/12 via-slate-900/45 to-black/40 border border-cyan-400/30 space-y-4">
                    <div className="flex items-start justify-between gap-3 flex-wrap">
                      <div>
                        <p className="text-base font-semibold text-white">
                          {isHu
                            ? "Egérmód aktiválási billentyűkombináció"
                            : "Mouse Mode Activation Shortcut"}
                        </p>
                        <p className="text-xs text-white/60 mt-0.5 leading-relaxed">
                          {isHu
                            ? "Állítsd be, mely gombok együttes nyomva tartásával és hány másodperc után váltson a kontroller kényszerített egérmódba (és vissza)."
                            : "Choose which controller buttons to hold together and for how many seconds to toggle Forced Mouse Mode on and off."}
                        </p>
                      </div>
                      <button
                        onClick={() =>
                          saveMouseShortcut(
                            [...DEFAULT_MOUSE_MODE_COMBO],
                            DEFAULT_MOUSE_MODE_HOLD_SECONDS,
                          )
                        }
                        className="px-3.5 py-1.5 rounded-full bg-white/10 hover:bg-white/20 border border-white/15 text-[11px] font-semibold text-cyan-200 transition cursor-pointer shrink-0"
                      >
                        {isHu ? "Alapértelmezett visszaállítása" : "Reset to Default"}
                      </button>
                    </div>

                    {/* Active Combo & Hold Summary Banner */}
                    <div className="rounded-2xl bg-black/40 border border-cyan-400/25 px-4 py-3 flex items-center justify-between gap-3 flex-wrap">
                      <span className="text-xs text-white/60 font-medium">
                        {isHu ? "Aktív billentyűkombináció:" : "Active Shortcut:"}
                      </span>
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="px-3 py-1 rounded-full bg-cyan-500/20 border border-cyan-400/40 text-cyan-100 text-xs font-bold">
                          {formatMouseModeCombo(activeCombo, settings.language, inputGlyphs)}
                        </span>
                        {activeCombo.length > 0 && (
                          <span className="px-3 py-1 rounded-full bg-white/12 border border-white/15 text-white text-xs font-bold tabular-nums">
                            ⏱ {formatHoldSeconds(activeHold, settings.language)}
                          </span>
                        )}
                      </div>
                    </div>

                    {/* Hold Duration Picker */}
                    <div className="space-y-2">
                      <p className="text-xs uppercase tracking-[0.16em] text-white/55 font-semibold">
                        {isHu ? "Nyomva tartás időtartama" : "Hold Duration"}
                      </p>
                      <div className="flex flex-wrap items-center gap-2">
                        <button
                          onClick={() => saveMouseShortcut(activeCombo, activeHold - 0.5)}
                          disabled={activeHold <= 0.5}
                          className="w-9 h-8 rounded-full bg-white/10 hover:bg-white/20 text-white text-sm font-bold transition cursor-pointer disabled:opacity-35"
                        >
                          −
                        </button>
                        {[1, 1.5, 2, 3, 4, 5, 7].map((sec) => (
                          <button
                            key={sec}
                            onClick={() => saveMouseShortcut(activeCombo, sec)}
                            className={`px-3.5 py-1.5 rounded-full text-xs font-semibold tabular-nums transition cursor-pointer ${
                              Math.abs(activeHold - sec) < 0.05
                                ? "bg-white text-slate-950 shadow"
                                : "bg-white/10 text-white/80 hover:bg-white/20"
                            }`}
                          >
                            {formatHoldSeconds(sec, settings.language)}
                          </button>
                        ))}
                        <button
                          onClick={() => saveMouseShortcut(activeCombo, activeHold + 0.5)}
                          disabled={activeHold >= 10}
                          className="w-9 h-8 rounded-full bg-white/10 hover:bg-white/20 text-white text-sm font-bold transition cursor-pointer disabled:opacity-35"
                        >
                          +
                        </button>
                      </div>
                    </div>

                    {/* Quick Presets */}
                    <div className="space-y-2">
                      <p className="text-xs uppercase tracking-[0.16em] text-white/55 font-semibold">
                        {isHu ? "Gyors sablonok" : "Quick Presets"}
                      </p>
                      <div className="flex flex-wrap gap-2">
                        {MOUSE_MODE_PRESETS.map((preset) => {
                          const selected = isSameCombo(activeCombo, preset.combo);
                          return (
                            <button
                              key={preset.id}
                              onClick={() => saveMouseShortcut([...preset.combo], preset.holdSeconds)}
                              className={`px-3.5 py-2 rounded-xl text-xs font-semibold border transition cursor-pointer ${
                                selected
                                  ? "bg-cyan-500 text-slate-950 border-cyan-300 shadow"
                                  : "bg-white/[0.07] text-white/85 border-white/10 hover:bg-white/15"
                              }`}
                            >
                              {isHu ? preset.nameHu : preset.nameEn}
                            </button>
                          );
                        })}
                        <button
                          onClick={() => saveMouseShortcut([], activeHold)}
                          className={`px-3.5 py-2 rounded-xl text-xs font-semibold border transition cursor-pointer ${
                            activeCombo.length === 0
                              ? "bg-rose-500 text-white border-rose-300 shadow"
                              : "bg-white/[0.07] text-white/65 border-white/10 hover:bg-white/15"
                          }`}
                        >
                          {isHu ? "Kikapcsolva" : "Disabled"}
                        </button>
                      </div>
                    </div>

                    {/* Custom Multi-Button Combination Builder */}
                    <div className="space-y-2 pt-1 border-t border-white/10">
                      <p className="text-xs uppercase tracking-[0.16em] text-white/55 font-semibold">
                        {isHu
                          ? "Egyéni gombkombináció (válassz tetszőleges gombokat)"
                          : "Custom Button Combo (toggle any buttons to hold together)"}
                      </p>
                      <div className="flex flex-wrap gap-2">
                        {MOUSE_MODE_BUTTON_OPTIONS.map((btn) => {
                          const active = activeCombo.includes(btn.id);
                          return (
                            <button
                              key={btn.id}
                              onClick={() => toggleButtonInCombo(btn.id)}
                              className={`px-3 py-1.5 rounded-full text-xs font-semibold border transition cursor-pointer ${
                                active
                                  ? "bg-sky-400 text-slate-950 border-sky-200 shadow"
                                  : "bg-white/[0.06] text-white/75 border-white/10 hover:bg-white/15"
                              }`}
                            >
                              {active ? "✓ " : "+ "}
                              {inputGlyphs === "xbox"
                                ? formatMouseModeCombo([btn.id], settings.language, "xbox")
                                : isHu
                                  ? btn.labelHu
                                  : btn.labelEn}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  </div>
                );
              })()}
            </>
          )}

          {activeCat === "audio" && (
            <>
              {/* Real System Master Volume, Mute & Output Devices */}
              <div className="p-5 rounded-2xl bg-gradient-to-br from-sky-500/15 via-slate-900/40 to-black/40 border border-sky-400/30 space-y-4">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <p className="text-base font-semibold text-white flex items-center gap-2">
                      {systemAudio?.muted ? (
                        <VolumeX className="w-5 h-5 text-rose-400" />
                      ) : (
                        <Volume2 className="w-5 h-5 text-sky-400" />
                      )}
                      <span>{t.settings.systemMasterVolume}</span>
                    </p>
                    {systemAudio?.defaultDevice && (
                      <p className="text-xs text-sky-200/80 mt-0.5">{systemAudio.defaultDevice}</p>
                    )}
                  </div>
                  <span className="text-lg font-semibold text-sky-300 tabular-nums">
                    {systemAudio?.muted ? "Muted" : `${systemAudio?.volumePercent ?? 75}%`}
                  </span>
                </div>

                <input
                  type="range"
                  min={0}
                  max={100}
                  value={systemAudio?.volumePercent ?? 75}
                  onChange={(e) => void setSystemVolume(Number(e.target.value))}
                  className="w-full accent-sky-400"
                />

                <div className="flex flex-wrap items-center gap-2.5">
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      void setSystemMuted(!(systemAudio?.muted ?? false));
                    }}
                    className={`h-10 px-4 rounded-full text-xs font-semibold flex items-center gap-2 cursor-pointer transition ${
                      systemAudio?.muted
                        ? "bg-rose-500 text-white"
                        : "bg-white/12 hover:bg-white/22 text-white"
                    }`}
                  >
                    <VolumeX className="w-4 h-4" />
                    <span>{t.settings.systemMute}</span>
                  </button>

                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      if (isTauriRuntime()) void api.openOsSettings("sound");
                    }}
                    className="h-10 px-4 rounded-full bg-white text-slate-950 hover:bg-sky-100 text-xs font-semibold flex items-center gap-2 cursor-pointer transition"
                  >
                    <ExternalLink className="w-4 h-4" />
                    <span>{t.settings.openOsAudio}</span>
                  </button>
                </div>

                {systemAudio && systemAudio.devices.length > 0 && (
                  <div className="pt-3 border-t border-white/10 space-y-2">
                    <p className="text-[11px] uppercase tracking-widest text-white/55 font-semibold">
                      {t.settings.audioOutputs}
                    </p>
                    <div className="flex flex-wrap gap-2">
                      {systemAudio.devices.map((dev) => (
                        <span
                          key={dev.id}
                          className={`px-3 py-1.5 rounded-xl text-xs flex items-center gap-1.5 ${
                            dev.isDefault
                              ? "bg-sky-500/25 border border-sky-400/40 text-sky-100 font-semibold"
                              : "bg-black/35 border border-white/10 text-white/70"
                          }`}
                        >
                          <Headphones className="w-3.5 h-3.5" />
                          <span>{dev.name}</span>
                        </span>
                      ))}
                    </div>
                  </div>
                )}
              </div>

              {/* DualSense / DualShock Built-in Controller Speaker Volume (Default 50%!) */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <p className="text-base font-semibold text-white flex items-center gap-2">
                      <Gamepad2 className="w-4 h-4 text-sky-300" />
                      <span>
                        {settings.language === "hu"
                          ? "Kontroller hangszóró hangerő (DualSense / DualShock)"
                          : "Controller Speaker Volume (DualSense / DualShock)"}
                      </span>
                    </p>
                    <p className="text-xs text-white/55 mt-0.5">
                      {settings.language === "hu"
                        ? "Alapértelmezetten 50%, hogy ne legyen túl hangos a kontroller hangszórója."
                        : "Defaults to 50% so the built-in controller speaker is never overly loud."}
                    </p>
                  </div>
                  <span className="text-lg font-bold text-sky-300 tabular-nums">
                    {settings.dualsense.speakerVolume ?? 50}%
                  </span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={settings.dualsense.speakerVolume ?? 50}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    if (controller.connectionType !== "usb" || !isTauriRuntime()) {
                      ps5Audio.playSpeakerTestChime(v / 100);
                    }
                    if (isTauriRuntime()) void api.setControllerSpeakerVolume(v, true);
                    void updateSettings({
                      dualsense: { ...settings.dualsense, speakerVolume: v },
                    });
                  }}
                  className="w-full accent-sky-400"
                />
                <div className="flex items-center gap-2 flex-wrap">
                  {[0, 25, 50, 75, 100].map((pct) => {
                    const active = (settings.dualsense.speakerVolume ?? 50) === pct;
                    return (
                      <button
                        key={pct}
                        onClick={() => {
                          if (controller.connectionType !== "usb" || !isTauriRuntime()) {
                            ps5Audio.playSpeakerTestChime(pct / 100);
                          }
                          if (isTauriRuntime()) void api.setControllerSpeakerVolume(pct, true);
                          void updateSettings({
                            dualsense: { ...settings.dualsense, speakerVolume: pct },
                          });
                        }}
                        className={`px-3.5 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer tabular-nums ${
                          active
                            ? "bg-white text-slate-950 shadow"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {pct === 0
                          ? settings.language === "hu"
                            ? "Némítva"
                            : "Mute"
                          : pct === 50
                            ? "50% ★"
                            : `${pct}%`}
                      </button>
                    );
                  })}
                </div>
              </div>

              <ToggleRow
                title={t.controlCenter.uiSoundsEnabled}
                checked={settings.uiSoundsEnabled ?? true}
                onToggle={() =>
                  void updateSettings({ uiSoundsEnabled: !(settings.uiSoundsEnabled ?? true) })
                }
              />

              <ToggleRow
                title={t.controlCenter.bootSoundEnabled}
                checked={settings.bootSoundEnabled ?? true}
                onToggle={() =>
                  void updateSettings({ bootSoundEnabled: !(settings.bootSoundEnabled ?? true) })
                }
              />

              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <div className="flex justify-between">
                  <span className="text-base font-medium text-white">
                    {t.controlCenter.soundVolume}
                  </span>
                  <span className="text-sky-300 font-semibold">
                    {Math.round(settings.uiSoundVolume * 100)}%
                  </span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={Math.round(settings.uiSoundVolume * 100)}
                  onChange={(e) => {
                    void updateSettings({ uiSoundVolume: Number(e.target.value) / 100 });
                    ps5Audio.playMove();
                  }}
                  className="w-full accent-sky-400"
                />
              </div>

              <ToggleRow
                title={t.controlCenter.ambientAudio}
                checked={settings.ambientMusicEnabled}
                onToggle={() =>
                  void updateSettings({
                    ambientMusicEnabled: !settings.ambientMusicEnabled,
                  })
                }
              />

              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <div className="flex justify-between">
                  <span className="text-base font-medium text-white">
                    {t.controlCenter.ambientVolume}
                  </span>
                  <span className="text-sky-300 font-semibold">
                    {Math.round(settings.ambientMusicVolume * 100)}%
                  </span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={100}
                  value={Math.round(settings.ambientMusicVolume * 100)}
                  onChange={(e) =>
                    void updateSettings({
                      ambientMusicVolume: Number(e.target.value) / 100,
                    })
                  }
                  className="w-full accent-sky-400"
                />
              </div>
            </>
          )}

          {activeCat === "transmission" && (
            <>
              {/* Engine Mode */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                <p className="text-base font-medium text-white">{t.settings.engineMode}</p>
                <div className="flex flex-wrap gap-2.5">
                  {(
                    [
                      { id: "builtin", label: t.settings.engineBuiltin },
                      { id: "external_rpc", label: t.settings.engineExternalRpc },
                    ] as const
                  ).map((mode) => (
                    <button
                      key={mode.id}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          transmission: { ...settings.transmission, engineMode: mode.id },
                        });
                      }}
                      className={`px-4 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                        settings.transmission.engineMode === mode.id
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {mode.label}
                    </button>
                  ))}
                </div>
              </div>

              {/* Multiple Saved Download Folders (pick target drive/folder on torrent import!) */}
              <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-4">
                <div className="flex items-center justify-between gap-4">
                  <div>
                    <p className="text-base font-medium text-white">
                      {t.settings.downloadDirsTitle}
                    </p>
                    <p className="text-xs text-white/55 mt-1">{t.settings.downloadDirsDesc}</p>
                  </div>
                  <button
                    onClick={() =>
                      openFileBrowser({
                        title: t.settings.addDownloadDir,
                        mode: "folder",
                        onSelect: (dir) => {
                          const existing = settings.transmission.downloadDirs ?? [];
                          const nextDirs = Array.from(
                            new Set([settings.transmission.downloadDir, ...existing, dir].filter(Boolean)),
                          );
                          void updateSettings({
                            transmission: {
                              ...settings.transmission,
                              downloadDir: settings.transmission.downloadDir || dir,
                              downloadDirs: nextDirs,
                            },
                          });
                        },
                      })
                    }
                    className="px-4 py-2 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer"
                  >
                    <FolderPlus className="w-4 h-4" />
                    <span>{t.settings.addDownloadDir}</span>
                  </button>
                </div>

                <div className="space-y-2">
                  {Array.from(
                    new Set(
                      [
                        settings.transmission.downloadDir,
                        ...(settings.transmission.downloadDirs ?? []),
                      ].filter(Boolean),
                    ),
                  ).map((dir) => {
                    const isDef = dir === settings.transmission.downloadDir;
                    return (
                      <div
                        key={dir}
                        className="px-4 py-3 rounded-xl bg-black/35 border border-white/10 flex items-center justify-between gap-3"
                      >
                        <div className="min-w-0 flex items-center gap-2">
                          <HardDrive className="w-4 h-4 text-sky-400 shrink-0" />
                          <span className="text-xs font-mono text-white/90 truncate">{dir}</span>
                          {isDef && (
                            <span className="px-2 py-0.5 rounded-full bg-sky-500/25 text-sky-200 text-[10px] font-bold shrink-0">
                              {t.torrents.defaultFolderBadge}
                            </span>
                          )}
                        </div>
                        <div className="flex items-center gap-2 shrink-0">
                          {!isDef && (
                            <button
                              onClick={() => {
                                ps5Audio.playSelect();
                                void updateSettings({
                                  transmission: { ...settings.transmission, downloadDir: dir },
                                });
                              }}
                              className="px-3 py-1 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-[11px] font-semibold transition cursor-pointer"
                            >
                              {t.settings.setAsDefault}
                            </button>
                          )}
                          <button
                            onClick={() => {
                              ps5Audio.playBack();
                              const remaining = (settings.transmission.downloadDirs ?? []).filter(
                                (d) => d !== dir,
                              );
                              const nextDef = isDef
                                ? remaining[0] || settings.transmission.downloadDir
                                : settings.transmission.downloadDir;
                              void updateSettings({
                                transmission: {
                                  ...settings.transmission,
                                  downloadDir: nextDef,
                                  downloadDirs: remaining.length ? remaining : [nextDef],
                                },
                              });
                            }}
                            className="p-1.5 rounded-lg text-rose-300 hover:bg-rose-500/20 cursor-pointer"
                          >
                            <Trash2 className="w-4 h-4" />
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>

              {/* Built-in PrimeTorrent Advanced Connection & Speed Settings */}
              {settings.transmission.engineMode === "builtin" && (
                <>
                  {/* Max Download Limit */}
                  <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                    <div className="flex items-center justify-between">
                      <p className="text-base font-medium text-white">
                        {t.settings.maxDownloadLimit}
                      </p>
                      <span className="text-sm font-semibold text-sky-300 tabular-nums">
                        {formatSpeedLimit(settings.transmission.maxDownloadKbps)}
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-2">
                      {[0, 5120, 15360, 51200, 102400].map((v) => (
                        <button
                          key={v}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              transmission: { ...settings.transmission, maxDownloadKbps: v },
                            });
                          }}
                          className={`px-3.5 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                            settings.transmission.maxDownloadKbps === v
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {formatSpeedLimit(v)}
                        </button>
                      ))}
                      <button
                        onClick={() =>
                          openVirtualKeyboard({
                            title: `${t.settings.maxDownloadLimit} (KB/s, 0 = Unlimited)`,
                            initialValue: String(settings.transmission.maxDownloadKbps),
                            onSubmit: (raw) => {
                              const n = Math.max(0, parseInt(raw, 10) || 0);
                              void updateSettings({
                                transmission: { ...settings.transmission, maxDownloadKbps: n },
                              });
                            },
                          })
                        }
                        className="px-3.5 py-1.5 rounded-full text-xs font-semibold bg-sky-500/20 text-sky-200 cursor-pointer"
                      >
                        Custom KB/s
                      </button>
                    </div>
                  </div>

                  {/* Max Upload Limit */}
                  <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                    <div className="flex items-center justify-between">
                      <p className="text-base font-medium text-white">
                        {t.settings.maxUploadLimit}
                      </p>
                      <span className="text-sm font-semibold text-emerald-300 tabular-nums">
                        {formatSpeedLimit(settings.transmission.maxUploadKbps)}
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-2">
                      {[0, 1024, 5120, 15360, 51200].map((v) => (
                        <button
                          key={v}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              transmission: { ...settings.transmission, maxUploadKbps: v },
                            });
                          }}
                          className={`px-3.5 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                            settings.transmission.maxUploadKbps === v
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {formatSpeedLimit(v)}
                        </button>
                      ))}
                      <button
                        onClick={() =>
                          openVirtualKeyboard({
                            title: `${t.settings.maxUploadLimit} (KB/s, 0 = Unlimited)`,
                            initialValue: String(settings.transmission.maxUploadKbps),
                            onSubmit: (raw) => {
                              const n = Math.max(0, parseInt(raw, 10) || 0);
                              void updateSettings({
                                transmission: { ...settings.transmission, maxUploadKbps: n },
                              });
                            },
                          })
                        }
                        className="px-3.5 py-1.5 rounded-full text-xs font-semibold bg-sky-500/20 text-sky-200 cursor-pointer"
                      >
                        Custom KB/s
                      </button>
                    </div>
                  </div>

                  {/* Max Active Torrents */}
                  <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                    <div className="flex items-center justify-between">
                      <p className="text-base font-medium text-white">
                        {t.settings.maxActiveTorrents}
                      </p>
                      <span className="text-sm font-semibold text-sky-300 tabular-nums">
                        {settings.transmission.maxActiveTorrents === 0
                          ? t.common.unlimited
                          : settings.transmission.maxActiveTorrents}
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-2">
                      {[1, 2, 3, 5, 10, 0].map((n) => (
                        <button
                          key={n}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              transmission: { ...settings.transmission, maxActiveTorrents: n },
                            });
                          }}
                          className={`px-4 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                            settings.transmission.maxActiveTorrents === n
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {n === 0 ? t.common.unlimited : n}
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* Max Active Worker Threads */}
                  <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                    <div className="flex items-center justify-between">
                      <p className="text-base font-medium text-white">
                        {t.settings.workerThreads}
                      </p>
                      <span className="text-sm font-semibold text-sky-300 tabular-nums">
                        {settings.transmission.workerThreads}
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-2">
                      {[2, 4, 8, 12, 16].map((n) => (
                        <button
                          key={n}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              transmission: { ...settings.transmission, workerThreads: n },
                            });
                          }}
                          className={`px-4 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                            settings.transmission.workerThreads === n
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {n}
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* Max Peer Connections per Torrent */}
                  <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
                    <div className="flex items-center justify-between">
                      <p className="text-base font-medium text-white">{t.settings.peerLimit}</p>
                      <span className="text-sm font-semibold text-sky-300 tabular-nums">
                        {settings.transmission.peerLimit}
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-2">
                      {[30, 50, 80, 150, 250, 500].map((n) => (
                        <button
                          key={n}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              transmission: { ...settings.transmission, peerLimit: n },
                            });
                          }}
                          className={`px-4 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                            settings.transmission.peerLimit === n
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {n}
                        </button>
                      ))}
                      <button
                        onClick={() =>
                          openVirtualKeyboard({
                            title: t.settings.peerLimit,
                            initialValue: String(settings.transmission.peerLimit),
                            onSubmit: (raw) => {
                              const n = Math.max(10, Math.min(2000, parseInt(raw, 10) || 80));
                              void updateSettings({
                                transmission: { ...settings.transmission, peerLimit: n },
                              });
                            },
                          })
                        }
                        className="px-3.5 py-1.5 rounded-full text-xs font-semibold bg-sky-500/20 text-sky-200 cursor-pointer"
                      >
                        Custom
                      </button>
                    </div>
                  </div>

                  {/* Incoming Listen Port */}
                  <button
                    onClick={() =>
                      openVirtualKeyboard({
                        title: t.settings.listenPort,
                        initialValue: String(settings.transmission.listenPort),
                        onSubmit: (raw) => {
                          const p = Math.max(0, Math.min(65535, parseInt(raw, 10) || 6881));
                          void updateSettings({
                            transmission: { ...settings.transmission, listenPort: p },
                          });
                        },
                      })
                    }
                    className="w-full p-5 rounded-2xl bg-white/[0.06] hover:bg-white/[0.11] border border-white/10 flex items-center justify-between text-left cursor-pointer"
                  >
                    <div>
                      <p className="text-base font-medium text-white">{t.settings.listenPort}</p>
                      <p className="text-xs font-mono text-sky-300 mt-1">
                        Port {settings.transmission.listenPort === 0 ? "Auto (Random)" : settings.transmission.listenPort}
                      </p>
                    </div>
                    <span className="px-4 py-1.5 rounded-full bg-white/10 text-xs font-medium">
                      Edit
                    </span>
                  </button>

                  {/* Protocol Toggles */}
                  <ToggleRow
                    title={t.settings.enableDht}
                    checked={settings.transmission.enableDht}
                    onToggle={() =>
                      void updateSettings({
                        transmission: {
                          ...settings.transmission,
                          enableDht: !settings.transmission.enableDht,
                        },
                      })
                    }
                  />
                  <ToggleRow
                    title={t.settings.enableUpnp}
                    checked={settings.transmission.enableUpnp}
                    onToggle={() =>
                      void updateSettings({
                        transmission: {
                          ...settings.transmission,
                          enableUpnp: !settings.transmission.enableUpnp,
                        },
                      })
                    }
                  />
                  <ToggleRow
                    title={t.settings.enableUtp}
                    checked={settings.transmission.enableUtp}
                    onToggle={() =>
                      void updateSettings({
                        transmission: {
                          ...settings.transmission,
                          enableUtp: !settings.transmission.enableUtp,
                        },
                      })
                    }
                  />
                  <ToggleRow
                    title={t.settings.enableLsd}
                    checked={settings.transmission.enableLsd}
                    onToggle={() =>
                      void updateSettings({
                        transmission: {
                          ...settings.transmission,
                          enableLsd: !settings.transmission.enableLsd,
                        },
                      })
                    }
                  />
                  <ToggleRow
                    title={t.settings.ipv4Only}
                    checked={settings.transmission.ipv4Only}
                    onToggle={() =>
                      void updateSettings({
                        transmission: {
                          ...settings.transmission,
                          ipv4Only: !settings.transmission.ipv4Only,
                        },
                      })
                    }
                  />
                </>
              )}

              {settings.transmission.engineMode === "external_rpc" && (
                <button
                  onClick={() =>
                    openVirtualKeyboard({
                      title: t.settings.rpcUrl,
                      initialValue: settings.transmission.rpcUrl,
                      mode: "url",
                      onSubmit: (val) =>
                        void updateSettings({
                          transmission: { ...settings.transmission, rpcUrl: val.trim() },
                        }),
                    })
                  }
                  className="w-full p-5 rounded-2xl bg-white/[0.06] hover:bg-white/[0.11] border border-white/10 flex items-center justify-between gap-4 text-left cursor-pointer"
                >
                  <div className="min-w-0">
                    <p className="text-base font-medium text-white">{t.settings.rpcUrl}</p>
                    <p className="text-xs font-mono text-white/60 truncate mt-1">
                      {settings.transmission.rpcUrl}
                    </p>
                  </div>
                  <span className="px-4 py-1.5 rounded-full bg-white/10 text-xs font-medium shrink-0">
                    Edit
                  </span>
                </button>
              )}

              {/* Apply & Restart Built-in Engine Button */}
              <button
                onClick={async () => {
                  ps5Audio.playSelect();
                  setApplyingTx(true);
                  await applyTorrentSettings();
                  setApplyingTx(false);
                }}
                className="w-full py-3.5 rounded-2xl bg-sky-500 hover:bg-sky-400 text-white text-sm font-semibold flex items-center justify-center gap-2 shadow-lg cursor-pointer transition"
              >
                <RefreshCw className={`w-4 h-4 ${applyingTx ? "animate-spin" : ""}`} />
                <span>{t.settings.applyTorrentSettings}</span>
              </button>
            </>
          )}

          {activeCat === "web_portal" && <WebPortalSettings />}
          {activeCat === "console_extras" && <ConsoleExtrasSettings />}

          {activeCat === "system" && (
            <>
              <div className="p-6 rounded-2xl bg-gradient-to-br from-[#0070d1]/25 via-indigo-950/60 to-black/50 border border-sky-400/35 flex items-center justify-between gap-6">
                <div className="flex items-center gap-4">
                  <div className="w-16 h-16 rounded-2xl bg-white/[0.08] border border-white/15 flex items-center justify-center shrink-0">
                    <PrimeLogo className="w-11 h-11" />
                  </div>
                  <div>
                    <div className="flex items-center gap-2.5">
                      <h3 className="text-xl font-semibold text-white">PrimeStation</h3>
                      <span className="px-2.5 py-0.5 rounded-full bg-sky-500/25 border border-sky-400/40 text-xs font-semibold text-sky-200">
                        v{systemInfo?.appVersion || "1.2.4"}
                        {systemInfo?.buildNumber ? ` • Build #${systemInfo.buildNumber}` : ""}
                      </span>
                    </div>
                    <p className="text-xs text-white/80 mt-1 font-medium">
                      PrimeStation 2027 © Adam &quot;ad1k4h&quot; Kecskes
                    </p>
                    <p className="text-[11px] text-white/50 mt-0.5">
                      github.com/ad1k4h/PrimeStation • paypal.me/ad1k4h • revolut.me/ad1k4h
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2.5 shrink-0 flex-wrap justify-end">
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setDonateModalOpen(true, "manual", "paypal");
                    }}
                    className="px-4 py-3 rounded-2xl bg-gradient-to-r from-[#0070ba] to-[#00457c] hover:brightness-110 text-white text-sm font-semibold flex items-center gap-2 shadow-lg shrink-0 cursor-pointer transition"
                  >
                    <BrandIcon idOrUrl="paypal" className="w-5 h-5" />
                    <span>{t.donate.paypalLabel}</span>
                  </button>

                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setDonateModalOpen(true, "manual", "revolut");
                    }}
                    className="px-4 py-3 rounded-2xl bg-gradient-to-r from-zinc-900 to-black hover:from-zinc-800 hover:to-zinc-950 border border-white/25 hover:border-white/50 text-white text-sm font-semibold flex items-center gap-2 shadow-lg shrink-0 cursor-pointer transition"
                  >
                    <BrandIcon idOrUrl="revolut" className="w-5 h-5 text-white" />
                    <span>{t.donate.revolutLabel}</span>
                    <span className="text-[11px] font-mono text-white/70">@ad1k4h</span>
                  </button>
                </div>
              </div>

              <div className="p-6 rounded-2xl bg-white/[0.06] border border-white/12 space-y-4">
                <div className="flex items-center justify-between gap-4">
                  <div>
                    <p className="text-lg font-semibold text-white">
                      {t.settings.updatesTitle}
                    </p>
                    <p className="text-xs text-white/65 mt-0.5">
                      {t.settings.currentVersion}:{" "}
                      <span className="text-sky-300 font-semibold">
                        v{systemInfo?.appVersion || "1.2.4"}
                        {systemInfo?.buildNumber ? ` (Build #${systemInfo.buildNumber})` : ""}
                      </span>{" "}
                      • github.com/ad1k4h/PrimeStation
                    </p>
                  </div>
                  <button
                    onClick={async () => {
                      ps5Audio.playSelect();
                      setCheckingUpdate(true);
                      await checkForUpdates(false);
                      setCheckingUpdate(false);
                    }}
                    className="px-5 py-2.5 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-2 cursor-pointer shrink-0"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
                    {checkingUpdate ? t.settings.checking : t.settings.checkUpdates}
                  </button>
                </div>

                {updateInfo && (
                  <div className="p-4 rounded-xl bg-black/35 border border-white/10 space-y-3">
                    {updateInfo.updateAvailable ? (
                      <>
                        <div className="flex items-center justify-between gap-2 flex-wrap">
                          <span className="text-sm font-semibold text-emerald-300">
                            {t.settings.updateAvailable}: v{updateInfo.latestVersion}
                            {updateInfo.latestBuildNumber ? ` (Build #${updateInfo.latestBuildNumber})` : ""}
                          </span>
                          <span className="text-xs text-white/55">{updateInfo.releaseName}</span>
                        </div>
                        {updateInfo.releaseNotes && (
                          <div className="space-y-2">
                            <div className="max-h-48 overflow-y-auto no-scrollbar rounded-xl bg-black/30 border border-white/10 p-3">
                              <ChangelogView
                                notes={updateInfo.releaseNotes}
                                language={settings.language}
                                compact
                              />
                            </div>
                            <button
                              onClick={() => {
                                ps5Audio.playSelect();
                                setChangelogModalOpen(true);
                              }}
                              className="px-4 py-2 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 border border-white/15 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                            >
                              <Maximize2 className="w-3.5 h-3.5" />
                              <span>
                                {settings.language === "hu"
                                  ? "Teljes Changelog megnyitása (Görgethető)"
                                  : "Open Full Changelog (Scrollable)"}
                              </span>
                            </button>
                          </div>
                        )}
                        {updateProgress !== null ? (
                          <div className="space-y-1.5">
                            <div className="flex justify-between text-xs text-sky-300">
                              <span>{t.settings.downloadingUpdate}</span>
                              <span>{updateProgress}%</span>
                            </div>
                            <div className="h-2 rounded-full bg-white/10 overflow-hidden">
                              <div
                                className="h-full bg-sky-400 transition-all"
                                style={{ width: `${updateProgress}%` }}
                              />
                            </div>
                          </div>
                        ) : (
                          updateInfo.downloadUrl && (
                            <button
                              onClick={() => void installUpdateNow()}
                              className="w-full py-2.5 rounded-xl bg-sky-500 hover:bg-sky-400 text-white text-sm font-semibold cursor-pointer"
                            >
                              {t.settings.downloadInstall}
                            </button>
                          )
                        )}
                      </>
                    ) : (
                      <div className="space-y-3">
                        <div className="flex items-center justify-between gap-3 flex-wrap">
                          <p className="text-xs text-emerald-300 font-semibold">{t.settings.upToDate}</p>
                          {updateInfo.releaseNotes && (
                            <button
                              onClick={() => {
                                ps5Audio.playSelect();
                                setChangelogModalOpen(true);
                              }}
                              className="px-3.5 py-1.5 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 border border-white/15 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                            >
                              <Maximize2 className="w-3.5 h-3.5" />
                              <span>
                                {settings.language === "hu"
                                  ? "Kiadási Changelog megtekintése"
                                  : "View Release Changelog"}
                              </span>
                            </button>
                          )}
                        </div>
                        {updateInfo.releaseNotes && (
                          <div className="max-h-40 overflow-y-auto no-scrollbar rounded-xl bg-black/30 border border-white/10 p-3">
                            <ChangelogView
                              notes={updateInfo.releaseNotes}
                              language={settings.language}
                              compact
                            />
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                )}

                <div className="p-4 rounded-xl bg-sky-500/10 border border-sky-400/25 space-y-2">
                  <div className="flex items-center justify-between gap-3 flex-wrap">
                    <p className="text-xs font-semibold text-sky-200">
                      {t.settings.githubTokenGuideTitle}
                    </p>
                    <button
                      onClick={() =>
                        openVirtualKeyboard({
                          title: t.settings.githubToken,
                          initialValue: settings.githubToken,
                          placeholder: "github_pat_...",
                          onSubmit: (val) => void updateSettings({ githubToken: val.trim() }),
                        })
                      }
                      className="px-4 py-1.5 rounded-full bg-white text-slate-950 text-xs font-semibold cursor-pointer hover:bg-sky-100 transition"
                    >
                      {t.settings.githubToken} {settings.githubToken ? "✓" : ""}
                    </button>
                  </div>
                  <p className="text-[11px] text-white/65 leading-relaxed">
                    {t.settings.githubTokenGuideDesc}
                  </p>
                </div>
              </div>

              {/* UNIFIED DRIVERS & SYSTEM COMPONENTS UPDATE CENTER (NVIDIA / AMD RADEON / VIGEMBUS / PS / XBOX / PAWNIO) */}
              <div className="p-6 rounded-2xl bg-gradient-to-br from-emerald-500/10 via-sky-500/8 to-black/40 border border-white/14 space-y-4">
                <div className="flex items-start justify-between gap-4 flex-wrap">
                  <div>
                    <div className="flex items-center gap-2.5 flex-wrap">
                      <p className="text-lg font-semibold text-white">
                        {settings.language === "hu"
                          ? "Illesztőprogramok és Rendszerkomponensek"
                          : "Drivers & System Components"}
                      </p>
                      {driverUpdates.filter((d) => d.updateAvailable).length > 0 && (
                        <span className="px-2.5 py-0.5 rounded-full bg-sky-500/25 border border-sky-400/45 text-sky-200 text-[11px] font-bold">
                          {driverUpdates.filter((d) => d.updateAvailable).length}{" "}
                          {settings.language === "hu" ? "frissítés" : "updates"}
                        </span>
                      )}
                    </div>
                    <p className="text-xs text-white/60 mt-0.5 leading-relaxed">
                      {settings.language === "hu"
                        ? "Automatikus verzióellenőrzés és frissítés: NVIDIA GeForce, AMD Radeon Adrenalin, ViGEmBus, PlayStation Accessories, Xbox Accessories és PawnIO CPU szenzor."
                        : "Live version checks & 1-click updates for NVIDIA GeForce, AMD Radeon Adrenalin, ViGEmBus, PlayStation Accessories, Xbox Accessories, and PawnIO CPU sensors."}
                    </p>
                  </div>
                  <button
                    disabled={driversChecking}
                    onClick={() => {
                      ps5Audio.playSelect();
                      void checkDriverUpdates(false);
                    }}
                    className="px-5 py-2.5 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-2 cursor-pointer shrink-0 disabled:opacity-50"
                  >
                    <RefreshCw className={`w-3.5 h-3.5 ${driversChecking ? "animate-spin" : ""}`} />
                    <span>
                      {driversChecking
                        ? settings.language === "hu"
                          ? "Ellenőrzés..."
                          : "Checking..."
                        : settings.language === "hu"
                          ? "Összes driver ellenőrzése"
                          : "Check All Drivers"}
                    </span>
                  </button>
                </div>

                {driverUpdates.length === 0 ? (
                  <p className="text-xs text-white/55 py-2">
                    {driversChecking
                      ? settings.language === "hu"
                        ? "GPU, kontroller és szenzor illesztőprogramok ellenőrzése..."
                        : "Checking GPU, controller, and sensor drivers..."
                      : settings.language === "hu"
                        ? "Nyomd meg az „Összes driver ellenőrzése” gombot a frissítések lekérdezéséhez."
                        : "Press Check All Drivers to inspect installed & latest official versions."}
                  </p>
                ) : (
                  <div className="space-y-2.5">
                    {driverUpdates.map((drv) => {
                      const isHu = settings.language === "hu";
                      const isBusy = driverBusyId === drv.id;
                      const prog = driverProgress?.id === drv.id ? driverProgress.percent : null;
                      const statusPill = drv.updateAvailable
                        ? {
                            cls: "bg-sky-500/25 border-sky-400/45 text-sky-200",
                            text: isHu
                              ? `Frissítés: v${drv.latestVersion}`
                              : `Update: v${drv.latestVersion}`,
                          }
                        : drv.installed
                          ? {
                              cls: "bg-emerald-500/20 border-emerald-400/40 text-emerald-300",
                              text: isHu ? "Naprakész ✓" : "Up to Date ✓",
                            }
                          : {
                              cls: "bg-white/10 border-white/15 text-white/65",
                              text: isHu ? "Nincs telepítve" : "Not Installed",
                            };

                      const actionLabel = isBusy
                        ? prog != null && prog < 100
                          ? `${isHu ? "Letöltés" : "Downloading"} ${prog}%`
                          : isHu
                            ? "Folyamatban..."
                            : "Installing..."
                        : drv.updateAvailable
                          ? isHu
                            ? "Frissítés"
                            : "Update"
                          : !drv.installed
                            ? drv.installKind === "open_url"
                              ? isHu
                                ? "Letöltés"
                                : "Download"
                              : isHu
                                ? "Telepítés"
                                : "Install"
                            : drv.installKind === "ps_accessories" || drv.installKind === "xbox_app"
                              ? isHu
                                ? "Indítás"
                                : "Launch"
                              : drv.installKind === "open_url"
                                ? isHu
                                  ? "Weboldal"
                                  : "Website"
                                : isHu
                                  ? "Újratelepítés"
                                  : "Reinstall";

                      return (
                        <div
                          key={drv.id}
                          className="p-4 rounded-xl bg-black/35 border border-white/10 space-y-2"
                        >
                          <div className="flex items-center justify-between gap-3 flex-wrap">
                            <div className="min-w-0 space-y-0.5 flex-1">
                              <div className="flex items-center gap-2 flex-wrap">
                                <span className="text-sm font-semibold text-white">
                                  {drv.name}
                                </span>
                                <span
                                  className={`px-2 py-0.5 rounded-full text-[10px] font-bold border ${statusPill.cls}`}
                                >
                                  {statusPill.text}
                                </span>
                              </div>
                              <p className="text-[11px] text-white/55">
                                {isHu ? drv.summaryHu : drv.summaryEn}
                              </p>
                              <div className="flex items-center gap-3 text-[11px] text-white/60 font-mono flex-wrap pt-0.5">
                                <span>
                                  {isHu ? "Telepítve:" : "Installed:"}{" "}
                                  <strong className="text-white/90">
                                    {drv.installedVersion
                                      ? `v${drv.installedVersion}`
                                      : drv.installed
                                        ? isHu
                                          ? "Igen"
                                          : "Yes"
                                        : "—"}
                                  </strong>
                                </span>
                                {drv.latestVersion && (
                                  <span>
                                    {isHu ? "Legújabb:" : "Latest:"}{" "}
                                    <strong
                                      className={
                                        drv.updateAvailable ? "text-sky-300" : "text-emerald-300"
                                      }
                                    >
                                      v{drv.latestVersion}
                                    </strong>
                                    {drv.releaseDate ? ` (${drv.releaseDate})` : ""}
                                  </span>
                                )}
                              </div>
                            </div>

                            {systemInfo?.platform === "windows" && (
                              <button
                                disabled={Boolean(driverBusyId)}
                                onClick={() => void handleInstallDriverItem(drv)}
                                className={`px-4 py-2 rounded-full text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition shrink-0 disabled:opacity-50 ${
                                  drv.updateAvailable
                                    ? "bg-sky-500 hover:bg-sky-400 text-white shadow"
                                    : !drv.installed
                                      ? "bg-emerald-400 hover:bg-emerald-300 text-slate-950 font-bold"
                                      : "bg-white/12 hover:bg-white hover:text-slate-950 text-white"
                                }`}
                              >
                                <Download className="w-3.5 h-3.5" />
                                <span>{actionLabel}</span>
                              </button>
                            )}
                          </div>

                          {prog != null && (
                            <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                              <div
                                className="h-full rounded-full bg-gradient-to-r from-sky-400 to-emerald-400 transition-all duration-200"
                                style={{ width: `${Math.min(100, prog)}%` }}
                              />
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>

              {systemInfo && (
                <div className="p-6 rounded-2xl bg-white/[0.06] border border-white/10 space-y-4">
                  <div className="flex items-center justify-between gap-3 flex-wrap">
                    <div className="flex items-center gap-2.5">
                      <p className="text-base font-semibold text-white">{t.settings.systemInfo}</p>
                      {systemInfo.isElevated && (
                        <span className="px-2.5 py-0.5 rounded-full bg-emerald-500/20 border border-emerald-400/40 text-emerald-300 text-[11px] font-bold">
                          ADMIN
                        </span>
                      )}
                    </div>
                    {!systemInfo.isElevated && systemInfo.platform === "windows" && (
                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          if (isTauriRuntime()) void api.restartAsAdmin();
                        }}
                        className="px-4 py-1.5 rounded-full bg-amber-400/20 hover:bg-amber-400 border border-amber-400/45 text-amber-100 hover:text-slate-950 text-xs font-semibold cursor-pointer transition"
                      >
                        {settings.language === "hu"
                          ? "Újraindítás Rendszergazdaként (CPU °C & Admin telepítők)"
                          : "Restart as Administrator (CPU °C & Admin Installers)"}
                      </button>
                    )}
                  </div>
                  <div className="grid grid-cols-2 gap-3 text-xs">
                    <div className="p-3 rounded-xl bg-black/30">
                      <span className="text-white/50 block">OS</span>
                      <span className="text-white font-medium mt-0.5 block">
                        {systemInfo.osName} {systemInfo.osVersion}
                      </span>
                    </div>
                    <div className="p-3 rounded-xl bg-black/30">
                      <span className="text-white/50 block">RAM</span>
                      <span className="text-white font-medium mt-0.5 block">
                        {systemInfo.usedMemoryGb} / {systemInfo.totalMemoryGb} GB
                      </span>
                    </div>
                    <div className="col-span-2 p-3 rounded-xl bg-black/30 flex items-center justify-between gap-3 flex-wrap">
                      <div className="min-w-0">
                        <span className="text-white/50 block">CPU</span>
                        <span className="text-white font-medium mt-0.5 block">
                          {systemInfo.cpuBrand}
                        </span>
                        {telemetry?.cpuTempC != null ? (
                          <span className="text-[11px] text-emerald-300 mt-1 block">
                            {settings.language === "hu" ? "Szenzor aktív" : "Sensor active"}:{" "}
                            {telemetry.cpuTempSource || "Hardware"} • {Math.round(telemetry.cpuTempC)}°C
                          </span>
                        ) : (
                          systemInfo.platform === "windows" && (
                            <span className="text-[11px] text-amber-200/80 mt-1 block">
                              {telemetry?.pawnioInstalled
                                ? settings.language === "hu"
                                  ? "PawnIO telepítve — Rendszergazda mód (vagy futó HWiNFO64) szükséges a Ryzen/Intel hőfokhoz."
                                  : "PawnIO installed — Administrator mode (or running HWiNFO64) is needed for Ryzen/Intel temp."
                                : settings.language === "hu"
                                  ? "AMD Ryzen (pl. 5800X3D) / Intel CPU hőfokhoz telepítsd a hivatalos WHQL PawnIO szenzort (vagy futtass HWiNFO64 / Afterburnert)."
                                  : "For AMD Ryzen (e.g. 5800X3D) / Intel CPU temps, install the official WHQL PawnIO sensor (or run HWiNFO64 / Afterburner)."}
                            </span>
                          )
                        )}
                      </div>
                      {systemInfo.platform === "windows" && telemetry?.cpuTempC == null && (
                        <button
                          disabled={installingCpuSensor}
                          onClick={async () => {
                            if (!isTauriRuntime()) return;
                            ps5Audio.playSelect();
                            if (telemetry?.pawnioInstalled && !systemInfo.isElevated) {
                              try {
                                await api.restartAsAdmin();
                              } catch (e) {
                                pushToast({ kind: "warning", title: "Admin", subtitle: String(e) });
                              }
                              return;
                            }
                            setInstallingCpuSensor(true);
                            pushToast({
                              kind: "info",
                              title: settings.language === "hu" ? "CPU Szenzor (PawnIO)" : "CPU Sensor (PawnIO)",
                              subtitle:
                                settings.language === "hu"
                                  ? "Hivatalos PawnIO driver letöltése és telepítése..."
                                  : "Downloading & installing official PawnIO sensor driver...",
                            });
                            try {
                              const res = await api.installCpuSensorDriver();
                              if (res.needsAdminRelaunch) {
                                pushToast({
                                  kind: "success",
                                  title: settings.language === "hu" ? "PawnIO telepítve!" : "PawnIO Installed!",
                                  subtitle:
                                    settings.language === "hu"
                                      ? "Újraindítás Admin módban a CPU hőmérséklethez..."
                                      : "Relaunching as Admin for live CPU temp...",
                                });
                                await api.restartAsAdmin();
                              } else {
                                pushToast({
                                  kind: "success",
                                  title: settings.language === "hu" ? "CPU szenzor aktív!" : "CPU Sensor Active!",
                                  subtitle:
                                    settings.language === "hu"
                                      ? "PawnIO telepítve — CPU hőfok aktív!"
                                      : "PawnIO installed — live CPU temp active!",
                                });
                              }
                            } catch (e) {
                              pushToast({
                                kind: "warning",
                                title:
                                  settings.language === "hu"
                                    ? "Szenzor telepítés sikertelen"
                                    : "Sensor Install Failed",
                                subtitle: String(e),
                              });
                            } finally {
                              setInstallingCpuSensor(false);
                            }
                          }}
                          className="px-3.5 py-2 rounded-xl bg-sky-500/20 hover:bg-sky-500 border border-sky-400/45 text-sky-100 hover:text-white text-xs font-semibold cursor-pointer transition shrink-0 disabled:opacity-50"
                        >
                          {installingCpuSensor
                            ? settings.language === "hu"
                              ? "Telepítés..."
                              : "Installing..."
                            : telemetry?.pawnioInstalled && !systemInfo.isElevated
                              ? settings.language === "hu"
                                ? "Admin mód aktiválása (°C)"
                                : "Enable Admin Mode (°C)"
                              : settings.language === "hu"
                                ? "PawnIO Szenzor telepítése"
                                : "Install PawnIO Sensor"}
                        </button>
                      )}
                    </div>
                    {telemetry?.gpuName && (
                      <div className="col-span-2 p-3 rounded-xl bg-black/30 flex items-center justify-between gap-3">
                        <div className="min-w-0">
                          <span className="text-white/50 flex items-center gap-1.5">
                            <Flame className="w-3.5 h-3.5 text-sky-400" />
                            <span>GPU ({telemetry.gpuVendor || "Graphics"})</span>
                          </span>
                          <span className="text-white font-medium mt-0.5 block truncate">
                            {telemetry.gpuName}
                            {telemetry.gpuVramTotalMb
                              ? ` • ${(telemetry.gpuVramTotalMb / 1024).toFixed(0)} GB VRAM`
                              : ""}
                          </span>
                        </div>
                        {telemetry.gpuDriver && (
                          <span className="px-2.5 py-1 rounded-lg bg-white/10 text-[11px] font-mono text-sky-200 shrink-0">
                            {telemetry.gpuDriver}
                          </span>
                        )}
                      </div>
                    )}
                  </div>

                  {systemInfo.drives.length > 0 && (
                    <div className="space-y-2.5 pt-2">
                      {systemInfo.drives.slice(0, 5).map((drv) => {
                        const used = Math.max(0, drv.totalGb - drv.availableGb);
                        const pct = drv.totalGb > 0 ? (used / drv.totalGb) * 100 : 0;
                        return (
                          <div key={drv.mountPoint} className="space-y-1">
                            <div className="flex justify-between text-xs">
                              <span className="flex items-center gap-1.5 text-white/85">
                                <HardDrive className="w-3.5 h-3.5 text-sky-400" />
                                {drv.name} ({drv.mountPoint})
                              </span>
                              <span className="text-white/60 tabular-nums">
                                {drv.availableGb} GB free / {drv.totalGb} GB
                              </span>
                            </div>
                            <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                              <div
                                className="h-full rounded-full bg-sky-400"
                                style={{ width: `${Math.min(100, pct)}%` }}
                              />
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}

              {/* Saved Browser Logins (Console Password Vault) */}
              <div className="p-6 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
                <div className="flex items-center gap-2.5">
                  <Lock className="w-5 h-5 text-sky-400 shrink-0" />
                  <div>
                    <p className="text-base font-semibold text-white">
                      {settings.language === "hu"
                        ? "Mentett weboldal jelszavak (PrimeBrowser)"
                        : "Saved Website Passwords (PrimeBrowser)"}
                    </p>
                    <p className="text-xs text-white/55 mt-0.5">
                      {settings.language === "hu"
                        ? "A bejelentkezési adatok automatikusan mentődnek és kitöltődnek a meglátogatott oldalakon."
                        : "Logins are automatically saved and auto-filled when you revisit websites."}
                    </p>
                  </div>
                </div>
                {savedLogins.length === 0 ? (
                  <p className="text-xs text-white/45 px-1">
                    {settings.language === "hu"
                      ? "Még nincs mentett weboldal bejelentkezés."
                      : "No saved website logins yet."}
                  </p>
                ) : (
                  <div className="space-y-2">
                    {savedLogins.map((entry) => (
                      <div
                        key={entry.host}
                        className="px-4 py-2.5 rounded-xl bg-black/35 border border-white/10 flex items-center justify-between gap-3"
                      >
                        <div className="min-w-0">
                          <p className="text-sm font-semibold text-white truncate">{entry.host}</p>
                          <p className="text-xs text-sky-300/80 truncate">{entry.username} • ••••••••</p>
                        </div>
                        <button
                          onClick={async () => {
                            ps5Audio.playBack();
                            if (isTauriRuntime()) {
                              await api.deleteSavedBrowserLogin(entry.host);
                              await loadSavedLogins();
                            }
                          }}
                          className="px-3 py-1.5 rounded-full bg-rose-500/20 hover:bg-rose-500 text-rose-100 hover:text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition shrink-0"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                          <span>{settings.language === "hu" ? "Törlés" : "Remove"}</span>
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {/* Local Diagnostic Logs Panel (primestation.log — Auto 24h Retention + Controller Scroll & Fullscreen Zoom!) */}
              <div className="p-6 rounded-2xl bg-white/[0.06] border border-white/10 space-y-4">
                <div className="flex items-center justify-between gap-3 flex-wrap">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <FileText className="w-5 h-5 text-sky-400 shrink-0" />
                    <div className="min-w-0">
                      <div className="flex items-center gap-2 flex-wrap">
                        <p className="text-base font-semibold text-white">
                          {settings.language === "hu"
                            ? "Helyi hibakeresési napló (Log)"
                            : "Local Diagnostic Log"}
                        </p>
                        <span className="px-2 py-0.5 rounded-full bg-sky-500/18 border border-sky-400/35 text-sky-200 text-[10px] font-bold">
                          {settings.language === "hu" ? "24 órás tárolás" : "24h Retention"}
                        </span>
                      </div>
                      <p className="text-[11px] font-mono text-white/55 truncate mt-0.5">
                        {diagLogs?.logPath || "%APPDATA%\\PrimeStation\\logs\\primestation.log"}
                        {diagLogs && diagLogs.sizeBytes > 0
                          ? ` • ${(diagLogs.sizeBytes / 1024).toFixed(1)} KB`
                          : ""}
                      </p>
                    </div>
                  </div>
                  <div className="flex items-center gap-2 flex-wrap">
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        void loadDiagnosticLogs();
                        setLogZoomOpen(true);
                      }}
                      className="px-3.5 py-2 rounded-full bg-white text-slate-950 hover:bg-sky-100 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <Maximize2 className="w-3.5 h-3.5" />
                      <span>
                        {settings.language === "hu" ? "Kinagyítás (Teljes nézet)" : "Zoom Fullscreen"}
                      </span>
                    </button>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        void loadDiagnosticLogs();
                      }}
                      className="px-3.5 py-2 rounded-full bg-white/10 hover:bg-white/20 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <RefreshCw className={`w-3.5 h-3.5 ${diagLogsLoading ? "animate-spin" : ""}`} />
                      <span>{settings.language === "hu" ? "Frissítés" : "Refresh"}</span>
                    </button>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        if (isTauriRuntime()) void api.openLogFolder();
                      }}
                      className="px-3.5 py-2 rounded-full bg-sky-500/25 hover:bg-sky-500/40 border border-sky-400/40 text-sky-100 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                      <span>{settings.language === "hu" ? "Mappa" : "Folder"}</span>
                    </button>
                    <button
                      onClick={async () => {
                        ps5Audio.playSelect();
                        if (isTauriRuntime()) {
                          await api.clearDiagnosticLogs();
                          await loadDiagnosticLogs();
                        }
                      }}
                      className="px-3.5 py-2 rounded-full bg-rose-500/20 hover:bg-rose-500/35 border border-rose-400/35 text-rose-100 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                      <span>{settings.language === "hu" ? "Törlés" : "Clear"}</span>
                    </button>
                  </div>
                </div>

                {/* Controller-focusable & scrollable inline Log Box (Up/Down scrolls, Cross zooms fullscreen!) */}
                <div
                  ref={inlineLogRef}
                  tabIndex={0}
                  role="button"
                  data-focusable="true"
                  data-log-box="true"
                  onClick={() => {
                    ps5Audio.playSelect();
                    setLogZoomOpen(true);
                  }}
                  className="rounded-xl bg-black/55 border border-white/12 hover:border-sky-400/50 p-3.5 max-h-[260px] overflow-y-auto font-mono text-[11px] leading-relaxed text-sky-100/85 space-y-0.5 cursor-pointer transition"
                >
                  {diagLogs && diagLogs.lines.length > 0 ? (
                    diagLogs.lines.map((line, i) => (
                      <div
                        key={i}
                        className={
                          line.includes("[ERROR]")
                            ? "text-rose-300 break-all"
                            : line.includes("[WARN")
                              ? "text-amber-300 break-all"
                              : "text-white/75 break-all"
                        }
                      >
                        {line}
                      </div>
                    ))
                  ) : (
                    <p className="text-white/45">
                      {settings.language === "hu"
                        ? "Még nincs naplóbejegyzés."
                        : "No diagnostic log entries yet."}
                    </p>
                  )}
                </div>
                <p className="text-[11px] text-white/50">
                  {settings.language === "hu"
                    ? "Kontroller tipp: lépj le a napló dobozra a D-Paddel a görgetéshez, vagy nyomj X / Kinagyítás gombot a teljes képernyős, szűrhető naplónézethez. A 24 óránál régebbi sorok automatikusan törlődnek."
                    : "Controller tip: move down onto the log box to scroll with D-Pad, or press Cross / Zoom Fullscreen for the full-screen filterable log viewer. Lines older than 24 hours are pruned automatically."}
                </p>
              </div>

              <div className="pt-2 flex items-center justify-between gap-4 px-4 py-3 rounded-xl bg-white/[0.03] border border-white/[0.06] flex-wrap">
                <div className="min-w-0 flex-1">
                  <p className="text-[11px] font-semibold text-white/70">
                    {settings.language === "hu"
                      ? "Anonim használati és hardver statisztika"
                      : "Anonymous usage & hardware statistics"}
                  </p>
                  <p className="text-[10px] text-white/45 mt-0.5 leading-relaxed">
                    {settings.language === "hu"
                      ? "Névtelen telepítési azonosítót, használati statisztikát és hardver-összegzést küld (személyes adat vagy fájlok nélkül). Nagyban segíti a fejlesztői munkát és az optimalizálást — bármikor kikapcsolható."
                      : "Sends an anonymous install ID, usage statistics, and hardware summary (zero personal data or files). Greatly helps ongoing development and hardware optimization — opt out anytime."}
                  </p>
                </div>
                <div className="flex items-center gap-2 shrink-0">
                  <button
                    type="button"
                    onClick={() => {
                      ps5Audio.playSelect();
                      setEulaModalOpen(true);
                    }}
                    className="px-3 py-1.5 rounded-full text-[10px] font-semibold bg-white/[0.07] hover:bg-white/15 text-white/75 cursor-pointer transition"
                  >
                    {settings.language === "hu" ? "Licenc / EULA" : "License / EULA"}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      ps5Audio.playSelect();
                      void updateSettings({
                        usageAnalyticsEnabled: !(settings.usageAnalyticsEnabled ?? true),
                      });
                    }}
                    className={`px-3 py-1.5 rounded-full text-[10px] font-bold cursor-pointer transition ${
                      (settings.usageAnalyticsEnabled ?? true)
                        ? "bg-white/18 text-white/90"
                        : "bg-white/5 text-white/40"
                    }`}
                  >
                    {(settings.usageAnalyticsEnabled ?? true) ? t.common.on : t.common.off}
                  </button>
                </div>
              </div>
            </>
          )}
        </div>
      </div>

      {/* EULA & OPEN-SOURCE LICENSE MODAL */}
      {eulaModalOpen && (() => {
        const doc = EULA_CONTENT[settings.language === "hu" ? "hu" : "en"];
        return (
          <div
            onClick={() => setEulaModalOpen(false)}
            className="fixed inset-0 z-[195] bg-black/85 backdrop-blur-2xl flex items-center justify-center p-6"
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-3xl max-h-[85vh] ps5-glass rounded-[28px] border border-sky-400/35 p-6 flex flex-col gap-4 shadow-[0_32px_90px_rgba(0,0,0,0.9)]"
            >
              <div className="flex items-start justify-between gap-4 shrink-0">
                <div>
                  <span className="inline-block px-3 py-0.5 rounded-full bg-amber-500/15 border border-amber-400/35 text-amber-200 text-[11px] font-bold mb-1.5">
                    {doc.licenseBadge}
                  </span>
                  <h2 className="text-xl font-bold text-white">{doc.title}</h2>
                  <p className="text-xs text-white/55 mt-0.5">{doc.version}</p>
                </div>
                <button
                  type="button"
                  onClick={() => setEulaModalOpen(false)}
                  className="px-4 py-1.5 rounded-full bg-white text-slate-950 text-xs font-bold cursor-pointer"
                >
                  {t.common.close}
                </button>
              </div>
              <div
                ref={eulaScrollRef}
                className="flex-1 overflow-y-auto rounded-2xl bg-black/45 border border-white/10 p-5 space-y-4 text-xs sm:text-sm text-white/80 leading-relaxed"
              >
                {doc.sections.map((sec) => (
                  <div key={sec.title} className="space-y-1">
                    <h3 className="text-sm font-bold text-sky-300">{sec.title}</h3>
                    <p className="text-white/75">{sec.body}</p>
                  </div>
                ))}
              </div>
            </div>
          </div>
        );
      })()}

      {/* FULLSCREEN CONTROLLER-NAVIGABLE DIAGNOSTIC LOG ZOOM MODAL */}
      {logZoomOpen && (
        <div
          onClick={() => setLogZoomOpen(false)}
          className="fixed inset-0 z-[190] bg-black/88 backdrop-blur-2xl flex items-center justify-center p-6 xl:p-10"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full h-full max-w-6xl ps5-glass rounded-[28px] border border-sky-400/35 p-6 flex flex-col gap-4 shadow-[0_32px_90px_rgba(0,0,0,0.9)]"
          >
            <div className="flex items-center justify-between gap-4 flex-wrap shrink-0">
              <div className="flex items-center gap-3 min-w-0">
                <FileText className="w-6 h-6 text-sky-400 shrink-0" />
                <div className="min-w-0">
                  <h2 className="text-xl font-semibold text-white">
                    {settings.language === "hu"
                      ? "Hibakeresési napló — Teljes képernyős nézet"
                      : "Diagnostic Log — Fullscreen Viewer"}
                  </h2>
                  <p className="text-xs font-mono text-white/55 truncate">
                    {diagLogs?.logPath} •{" "}
                    {settings.language === "hu"
                      ? "Automatikus 24 órás megőrzés"
                      : "Automatic 24h retention"}
                  </p>
                </div>
              </div>

              <div className="flex items-center gap-2 flex-wrap">
                <PSButtonGlyph button="l1" />
                {(["all", "info", "warn", "error"] as const).map((lvl) => (
                  <button
                    key={lvl}
                    onClick={() => {
                      ps5Audio.playTab();
                      setLogLevelFilter(lvl);
                    }}
                    className={`px-3 py-1 rounded-full text-xs font-bold uppercase cursor-pointer transition ${
                      logLevelFilter === lvl
                        ? "bg-white text-slate-950"
                        : "bg-white/10 text-white/75 hover:bg-white/20"
                    }`}
                  >
                    {lvl === "all" ? (settings.language === "hu" ? "Összes" : "All") : lvl}
                  </button>
                ))}
                <PSButtonGlyph button="r1" />
                <button
                  onClick={() => setLogZoomOpen(false)}
                  className="w-9 h-9 rounded-full bg-white/10 hover:bg-white/25 flex items-center justify-center text-white cursor-pointer ml-2"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>
            </div>

            <div
              ref={logZoomScrollRef}
              className="flex-1 min-h-0 overflow-y-auto rounded-2xl bg-black/70 border border-white/12 p-5 font-mono text-xs leading-relaxed space-y-1"
            >
              {(() => {
                const allLines = diagLogs?.lines ?? [];
                const filtered = allLines.filter((l) => {
                  if (logLevelFilter === "error") return l.includes("[ERROR]");
                  if (logLevelFilter === "warn") return l.includes("[WARN");
                  if (logLevelFilter === "info") return l.includes("[INFO");
                  return true;
                });
                if (filtered.length === 0) {
                  return (
                    <p className="text-white/50 text-center py-8">
                      {settings.language === "hu"
                        ? "Nincs a szűrőnek megfelelő naplóbejegyzés az elmúlt 24 órából."
                        : "No matching log entries in the past 24 hours."}
                    </p>
                  );
                }
                return filtered.map((line, i) => (
                  <div
                    key={i}
                    className={
                      line.includes("[ERROR]")
                        ? "text-rose-300 bg-rose-500/10 px-2 py-0.5 rounded break-all"
                        : line.includes("[WARN")
                          ? "text-amber-300 bg-amber-500/8 px-2 py-0.5 rounded break-all"
                          : "text-sky-100/85 px-2 py-0.5 break-all"
                    }
                  >
                    {line}
                  </div>
                ));
              })()}
            </div>

            <div className="flex items-center justify-between gap-4 flex-wrap text-xs text-white/60 shrink-0">
              <div className="flex items-center gap-4 flex-wrap">
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="dpad" />
                  <span>{settings.language === "hu" ? "Görgetés" : "Scroll"}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="l1" />/<PSButtonGlyph button="r1" />
                  <span>{settings.language === "hu" ? "Szint szűrő" : "Level Filter"}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="l2" />/<PSButtonGlyph button="r2" />
                  <span>{settings.language === "hu" ? "Elejére / Aljára" : "Top / Bottom"}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="triangle" />
                  <span>{settings.language === "hu" ? "Frissítés" : "Refresh"}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="circle" />
                  <span>{t.hints.back}</span>
                </span>
              </div>
              <span className="font-mono text-white/45">
                {diagLogs?.lines.length ?? 0} {settings.language === "hu" ? "sor" : "lines"}
              </span>
            </div>
          </div>
        </div>
      )}

      {/* FULLSCREEN CONTROLLER-SCROLLABLE RICH CHANGELOG MODAL */}
      {changelogModalOpen && updateInfo && (
        <div
          onClick={() => setChangelogModalOpen(false)}
          className="fixed inset-0 z-[190] bg-black/88 backdrop-blur-2xl flex items-center justify-center p-6 xl:p-10"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-3xl max-h-[85vh] ps5-glass rounded-[28px] border border-sky-400/35 p-6 flex flex-col gap-4 shadow-[0_32px_90px_rgba(0,0,0,0.9)]"
          >
            <div className="flex items-center justify-between gap-4 shrink-0">
              <div className="flex items-center gap-3">
                <div className="w-11 h-11 rounded-2xl bg-sky-500/20 border border-sky-400/40 flex items-center justify-center">
                  <PrimeLogo className="w-7 h-7" />
                </div>
                <div>
                  <h2 className="text-xl font-semibold text-white">
                    {updateInfo.releaseName || `PrimeStation v${updateInfo.latestVersion}`}
                  </h2>
                  <p className="text-xs text-sky-300 font-mono">
                    v{updateInfo.latestVersion}
                    {updateInfo.latestBuildNumber ? ` • Build #${updateInfo.latestBuildNumber}` : ""}
                  </p>
                </div>
              </div>
              <button
                onClick={() => setChangelogModalOpen(false)}
                className="w-9 h-9 rounded-full bg-white/10 hover:bg-white/25 flex items-center justify-center text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div
              ref={changelogScrollRef}
              className="flex-1 min-h-0 overflow-y-auto no-scrollbar pr-1"
            >
              <ChangelogView notes={updateInfo.releaseNotes} language={settings.language} />
            </div>

            <div className="flex items-center justify-between gap-4 text-xs text-white/60 shrink-0 pt-2 border-t border-white/10">
              <div className="flex items-center gap-4">
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="dpad" />
                  <span>{settings.language === "hu" ? "Görgetés" : "Scroll"}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="l1" />/<PSButtonGlyph button="r1" />
                  <span>{settings.language === "hu" ? "Oldal ugrás" : "Page Scroll"}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="circle" />
                  <span>{t.hints.back}</span>
                </span>
              </div>
              {updateInfo.updateAvailable && updateInfo.downloadUrl && (
                <button
                  onClick={() => {
                    setChangelogModalOpen(false);
                    void installUpdateNow();
                  }}
                  className="px-4 py-2 rounded-full bg-sky-500 hover:bg-sky-400 text-white text-xs font-semibold cursor-pointer"
                >
                  {t.settings.downloadInstall}
                </button>
              )}
            </div>
          </div>
        </div>
      )}

      <BottomHintBar
        hints={[
          { button: "dpad", label: settings.language === "hu" ? "Kategóriák" : "Categories" },
          { button: "cross", label: t.hints.select },
          { button: "circle", label: t.hints.back },
        ]}
      />
    </motion.div>
  );
};
