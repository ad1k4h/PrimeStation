import React, { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  ChevronLeft,
  ChevronRight,
  Clock,
  Cpu,
  Download,
  Fan,
  Film,
  Flame,
  FolderPlus,
  Gamepad2,
  Gauge,
  HardDrive,
  MemoryStick,
  Network,
  Newspaper,
  Play,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
  Thermometer,
  TrendingUp,
  Trophy,
  Wifi,
  WifiOff,
  Zap,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { getSmartGreeting } from "../lib/greetings";
import { RemoteControllerBadge } from "./RemoteControllerBadge";
import { sortGamesByMostRecentlyLaunched } from "../lib/sortGames";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { ConnectedControllerInfo, TelemetryHistoryPoint } from "../types";
import { DualSenseIcon, XboxControllerIcon } from "./PS5Icons";
import { ControllerBatteryBadge, formatSpeed } from "./TopBar";

function buildMiniSparkline(
  points: TelemetryHistoryPoint[],
  getValue: (p: TelemetryHistoryPoint) => number | null,
  minY: number,
  maxY: number,
  w: number,
  h: number,
): string {
  const valid: Array<{ idx: number; val: number }> = [];
  for (let i = 0; i < points.length; i++) {
    const v = getValue(points[i]);
    if (v != null && Number.isFinite(v)) valid.push({ idx: i, val: v });
  }
  if (valid.length < 2) return "";
  const denomX = Math.max(1, points.length - 1);
  const spanY = Math.max(1, maxY - minY);
  return valid
    .map((pt, k) => {
      const x = (pt.idx / denomX) * w;
      const y = h - Math.min(1, Math.max(0, (pt.val - minY) / spanY)) * (h - 4) - 2;
      return `${k === 0 ? "M" : "L"} ${x.toFixed(1)} ${y.toFixed(1)}`;
    })
    .join(" ");
}

function tempColor(c: number | null): string {
  if (c === null) return "text-white/55";
  if (c >= 82) return "text-rose-400";
  if (c >= 68) return "text-amber-300";
  return "text-emerald-300";
}

function gpuVendorStyle(vendor: string | null | undefined): {
  badgeBg: string;
  barGrad: string;
  iconColor: string;
  label: string;
} {
  const v = (vendor ?? "").toLowerCase();
  if (v.includes("nvidia")) {
    return {
      badgeBg: "bg-emerald-500/20 border-emerald-400/40 text-emerald-300",
      barGrad: "from-emerald-400 to-lime-300",
      iconColor: "text-emerald-400",
      label: "NVIDIA",
    };
  }
  if (v.includes("amd") || v.includes("radeon")) {
    return {
      badgeBg: "bg-rose-500/20 border-rose-400/40 text-rose-300",
      barGrad: "from-rose-500 to-orange-400",
      iconColor: "text-rose-400",
      label: "AMD Radeon",
    };
  }
  if (v.includes("apple") || v.includes("metal")) {
    return {
      badgeBg: "bg-sky-500/20 border-sky-300/40 text-sky-200",
      barGrad: "from-sky-400 to-indigo-300",
      iconColor: "text-sky-300",
      label: "Apple Metal",
    };
  }
  if (v.includes("intel")) {
    return {
      badgeBg: "bg-cyan-500/20 border-cyan-400/40 text-cyan-200",
      barGrad: "from-cyan-400 to-sky-400",
      iconColor: "text-cyan-300",
      label: "Intel Graphics",
    };
  }
  return {
    badgeBg: "bg-violet-500/20 border-violet-400/35 text-violet-200",
    barGrad: "from-violet-400 to-fuchsia-400",
    iconColor: "text-violet-400",
    label: "GPU",
  };
}

function formatDurationSeconds(secs: number, lang: "en" | "hu" | string): string {
  const isHu = lang === "hu";
  const d = Math.floor(secs / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  const m = Math.floor((secs % 3600) / 60);
  if (d > 0) return isHu ? `${d}n ${h}ó` : `${d}d ${h}h`;
  if (h > 0) return isHu ? `${h}ó ${m}p` : `${h}h ${m}m`;
  return isHu ? `${m}p` : `${m}m`;
}

function formatDurationMinutes(mins: number, lang: "en" | "hu" | string): string {
  const isHu = lang === "hu";
  if (mins <= 0) return isHu ? "0p" : "0m";
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  if (h > 0) return isHu ? `${h}ó ${m}p` : `${h}h ${m}m`;
  return isHu ? `${m}p` : `${m}m`;
}

export const DashboardHub: React.FC<{
  scrollRef?: React.RefObject<HTMLDivElement | null>;
  onOpenExePicker: () => void;
}> = ({ scrollRef, onOpenExePicker }) => {
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const telemetryHistory = usePrimeStore((s) => s.telemetryHistory);
  const pollTelemetryHistory = usePrimeStore((s) => s.pollTelemetryHistory);
  const setTelemetryHistoryOpen = usePrimeStore((s) => s.setTelemetryHistoryOpen);
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const networkStatus = usePrimeStore((s) => s.networkStatus);
  const controller = usePrimeStore((s) => s.controller);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const transmission = usePrimeStore((s) => s.transmission);
  const games = usePrimeStore((s) => s.games);
  const news = usePrimeStore((s) => s.news);
  const newsLoading = usePrimeStore((s) => s.newsLoading);
  const fetchNews = usePrimeStore((s) => s.fetchNews);
  const trailers = usePrimeStore((s) => s.trailers);
  const trailersLoading = usePrimeStore((s) => s.trailersLoading);
  const fetchTrailers = usePrimeStore((s) => s.fetchTrailers);
  const openVideoPlayer = usePrimeStore((s) => s.openVideoPlayer);
  const hardwareHistory = usePrimeStore((s) => s.hardwareHistory);
  const openHardwareChangeModal = usePrimeStore((s) => s.openHardwareChangeModal);
  const updateInfo = usePrimeStore((s) => s.updateInfo);
  const setUpdateModalOpen = usePrimeStore((s) => s.setUpdateModalOpen);
  const launchGame = usePrimeStore((s) => s.launchGame);
  const scanLibrary = usePrimeStore((s) => s.scanLibrary);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openSettingsCategory = usePrimeStore((s) => s.openSettingsCategory);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const trophiesByGame = usePrimeStore((s) => s.trophiesByGame);
  const lastUnlockedTrophy = usePrimeStore((s) => s.lastUnlockedTrophy);
  const openTrophyModal = usePrimeStore((s) => s.openTrophyModal);
  const [allTrophies, setAllTrophies] = useState<import("../types").GameTrophyProgress[]>([]);

  useEffect(() => {
    if (!isTauriRuntime() || settings.trophies?.enabled === false) return;
    void api.listAllTrophies().then(setAllTrophies).catch(() => {});
  }, [settings.trophies?.enabled, trophiesByGame, lastUnlockedTrophy]);

  const trophySummary = React.useMemo(() => {
    const map = new Map<string, import("../types").GameTrophyProgress>();
    for (const item of allTrophies) map.set(item.gameId, item);
    for (const item of Object.values(trophiesByGame)) map.set(item.gameId, item);
    const list = Array.from(map.values());
    let unlocked = 0;
    let total = 0;
    let platinum = 0;
    let gold = 0;
    let silver = 0;
    let bronze = 0;
    for (const g of list) {
      unlocked += g.unlocked;
      total += g.total;
      platinum += g.platinum;
      gold += g.gold;
      silver += g.silver;
      bronze += g.bronze;
    }
    list.sort((a, b) => b.unlocked - a.unlocked);
    return { list, unlocked, total, platinum, gold, silver, bronze };
  }, [allTrophies, trophiesByGame]);

  const t = getTranslations(settings.language);
  const w = settings.widgets;
  const perf = settings.performance;
  const isSuspendedForGame =
    Boolean(runningGame) &&
    !controlCenterOpen &&
    (perf?.gameModeEnabled ?? true) &&
    (perf?.suspendDashboardInGame ?? true);
  const [editing, setEditing] = useState(false);
  const [newsSourceFilter, setNewsSourceFilter] = useState<string>("all");
  const [failedThumbIds, setFailedThumbIds] = useState<Record<string, boolean>>({});
  const [installingSensor, setInstallingSensor] = useState(false);
  const [storagePage, setStoragePage] = useState(0);
  const [storageHover, setStorageHover] = useState(false);
  const [ctrlPage, setCtrlPage] = useState(0);
  const [ctrlHover, setCtrlHover] = useState(false);

  const handleActivateCpuSensor = async () => {
    if (!isTauriRuntime() || installingSensor) return;
    ps5Audio.playSelect();
    if (telemetry?.cpuSensorHint === "need_admin") {
      try {
        await api.restartAsAdmin();
      } catch (e) {
        pushToast({ kind: "warning", title: "Admin", subtitle: String(e) });
      }
      return;
    }
    setInstallingSensor(true);
    pushToast({
      kind: "info",
      title: settings.language === "hu" ? "CPU Szenzor (PawnIO)" : "CPU Sensor (PawnIO)",
      subtitle:
        settings.language === "hu"
          ? "Hivatalos PawnIO driver letöltése és telepítése (Ryzen / Intel)..."
          : "Downloading & installing official PawnIO sensor driver (Ryzen / Intel)...",
    });
    try {
      const res = await api.installCpuSensorDriver();
      if (res.needsAdminRelaunch) {
        pushToast({
          kind: "success",
          title: settings.language === "hu" ? "PawnIO telepítve!" : "PawnIO Installed!",
          subtitle:
            settings.language === "hu"
              ? "Újraindítás Rendszergazda módban a CPU hőfok aktiválásához..."
              : "Relaunching as Administrator to activate live CPU temperature...",
        });
        await api.restartAsAdmin();
      } else {
        pushToast({
          kind: "success",
          title: settings.language === "hu" ? "CPU szenzor aktív!" : "CPU Sensor Active!",
          subtitle:
            settings.language === "hu"
              ? "PawnIO telepítve — élő hőmérséklet olvasása aktív."
              : "PawnIO installed — live temperature active.",
        });
      }
    } catch (e) {
      pushToast({
        kind: "warning",
        title: settings.language === "hu" ? "Szenzor telepítés sikertelen" : "Sensor Install Failed",
        subtitle: String(e),
      });
    } finally {
      setInstallingSensor(false);
    }
  };

  const newsSources = Array.from(new Set(news.map((a) => a.source)));
  const filteredNews =
    newsSourceFilter === "all" ? news : news.filter((a) => a.source === newsSourceFilter);

  // Keep 1-hour telemetry history sparkline fresh while Dashboard is visible
  useEffect(() => {
    if (isSuspendedForGame || !w.showPerformance) return;
    void pollTelemetryHistory();
    const id = window.setInterval(() => {
      void pollTelemetryHistory();
    }, 15_000);
    return () => clearInterval(id);
  }, [isSuspendedForGame, w.showPerformance, pollTelemetryHistory]);

  // Merge Rust Sony HID connected controllers + any extra non-Sony Web Gamepad API controllers
  const [extraGamepads, setExtraGamepads] = useState<ConnectedControllerInfo[]>([]);
  useEffect(() => {
    const isNativeManagedWebId = (id: string) => {
      const l = id.toLowerCase();
      return (
        l.includes("054c") ||
        l.includes("045e") ||
        l.includes("dualsense") ||
        l.includes("dualshock") ||
        l.includes("wireless controller") ||
        l.includes("xbox") ||
        l.includes("xinput")
      );
    };
    const scanGamepads = () => {
      if (typeof navigator === "undefined" || !navigator.getGamepads) return;
      const pads = Array.from(navigator.getGamepads()).filter(
        (g): g is Gamepad => Boolean(g && g.connected),
      );
      const list: ConnectedControllerInfo[] = [];
      for (const gp of pads) {
        // In native Tauri mode, our Rust HID + XInput engine handles ALL Sony & Xbox controllers
        // with live battery telemetry & strict liveness — NEVER show stale/duplicate Web Gamepads!
        if (isTauriRuntime() && isNativeManagedWebId(gp.id)) continue;
        list.push({
          id: `webgp-${gp.index}-${gp.id}`,
          slot: list.length + 1,
          name:
            gp.id.replace(/\s*\(STANDARD GAMEPAD.*?\)/i, "").trim() ||
            `Controller #${gp.index + 1}`,
          controllerType: gp.id.toLowerCase().includes("xbox")
            ? "xbox"
            : isNativeManagedWebId(gp.id)
              ? "dualsense"
              : "gamepad",
          isDualsense: gp.id.toLowerCase().includes("dualsense") || gp.id.toLowerCase().includes("054c"),
          connectionType: "gamepad",
          batteryPercent: null,
          charging: false,
          batteryState: "unknown",
          lightbarColor: list.length === 1 ? "#e11d48" : "#0070d1",
        });
      }
      setExtraGamepads(list);
    };
    scanGamepads();
    const id = window.setInterval(scanGamepads, 4000);
    window.addEventListener("gamepadconnected", scanGamepads);
    window.addEventListener("gamepaddisconnected", scanGamepads);
    return () => {
      clearInterval(id);
      window.removeEventListener("gamepadconnected", scanGamepads);
      window.removeEventListener("gamepaddisconnected", scanGamepads);
    };
  }, []);

  const connectedControllers: ConnectedControllerInfo[] = React.useMemo(() => {
    const nativeList: ConnectedControllerInfo[] =
      controller.connectedControllers && controller.connectedControllers.length > 0
        ? controller.connectedControllers
        : controller.connected
          ? [
              {
                id: "primary-controller",
                slot: 1,
                name: controller.name || "Controller",
                controllerType: controller.controllerType,
                isDualsense: controller.isDualsense,
                connectionType: controller.connectionType,
                remoteSource: controller.remoteSource ?? null,
                batteryPercent:
                  controller.batteryState === "unknown" ? null : controller.batteryPercent,
                charging: controller.charging,
                batteryState: controller.batteryState,
                lightbarColor: controller.lightbarColor || "#0070d1",
              },
            ]
          : [];

    const merged = [...nativeList];
    for (const gp of extraGamepads) {
      if (isTauriRuntime() && gp.isDualsense) continue;
      if (merged.some((m) => m.name.toLowerCase() === gp.name.toLowerCase())) continue;
      merged.push({ ...gp, slot: merged.length + 1 });
    }
    return merged;
  }, [controller, extraGamepads]);

  const sparkCpuTemp = React.useMemo(
    () => buildMiniSparkline(telemetryHistory.slice(-120), (p) => p.cpuTempC, 25, 95, 220, 32),
    [telemetryHistory],
  );
  const sparkGpuTemp = React.useMemo(
    () => buildMiniSparkline(telemetryHistory.slice(-120), (p) => p.gpuTempC, 25, 95, 220, 32),
    [telemetryHistory],
  );

  // Auto-load live gaming news & official HD trailers when Dashboard opens (skipped when suspended in-game)
  useEffect(() => {
    if (!isSuspendedForGame && w.showNews && news.length === 0 && !newsLoading) {
      void fetchNews();
    }
    if (!isSuspendedForGame && w.showNews && trailers.length === 0 && !trailersLoading) {
      void fetchTrailers();
    }
  }, [
    isSuspendedForGame,
    w.showNews,
    news.length,
    newsLoading,
    fetchNews,
    trailers.length,
    trailersLoading,
    fetchTrailers,
  ]);

  const visibleGames = React.useMemo(
    () => sortGamesByMostRecentlyLaunched(games.filter((g) => !g.hidden)),
    [games],
  );
  const recentGames = visibleGames.slice(0, 8);
  const totalGamesPlaytimeMins = React.useMemo(
    () => games.reduce((acc, g) => acc + (g.playtimeMinutes || 0), 0),
    [games],
  );
  const effectiveLifetimePlaytimeMins = Math.max(
    telemetry?.lifetimePlaytimeMinutes ?? 0,
    totalGamesPlaytimeMins,
  );
  const allDrives = systemInfo?.drives ?? [];
  const drivesPerPage = (settings.appearance?.uiScale || "small") === "largest" ? 3 : 4;
  const totalStoragePages = Math.max(1, Math.ceil(allDrives.length / drivesPerPage));
  const safeStoragePage = storagePage % totalStoragePages;
  const pagedDrives = allDrives.slice(
    safeStoragePage * drivesPerPage,
    safeStoragePage * drivesPerPage + drivesPerPage,
  );
  const totalStorageGb = allDrives.reduce((a, d) => a + d.totalGb, 0);
  const totalStorageFreeGb = allDrives.reduce((a, d) => a + d.availableGb, 0);

  // Auto-fade to next Storage & Drives page every 7s when there are more drives than fit cleanly!
  useEffect(() => {
    if (totalStoragePages <= 1 || storageHover || isSuspendedForGame) return;
    const id = window.setInterval(() => {
      setStoragePage((p) => (p + 1) % totalStoragePages);
    }, 7000);
    return () => clearInterval(id);
  }, [totalStoragePages, storageHover, isSuspendedForGame]);

  // Auto-fade to next Controller page every 5.5s whenever 3+ controllers are connected (P1/P2 -> P3/P4...)!
  const ctrlsPerPage = 2;
  const totalCtrlPages = Math.max(1, Math.ceil(connectedControllers.length / ctrlsPerPage));
  const safeCtrlPage = ctrlPage % totalCtrlPages;
  const pagedControllers = connectedControllers.slice(
    safeCtrlPage * ctrlsPerPage,
    safeCtrlPage * ctrlsPerPage + ctrlsPerPage,
  );
  useEffect(() => {
    if (totalCtrlPages <= 1 || ctrlHover || isSuspendedForGame) return;
    const id = window.setInterval(() => {
      setCtrlPage((p) => (p + 1) % totalCtrlPages);
    }, 5500);
    return () => clearInterval(id);
  }, [totalCtrlPages, ctrlHover, isSuspendedForGame]);
  const gpuStyle = gpuVendorStyle(telemetry?.gpuVendor);
  const vramPct =
    telemetry?.gpuVramTotalMb && telemetry?.gpuVramUsedMb != null
      ? Math.min(100, (telemetry.gpuVramUsedMb / telemetry.gpuVramTotalMb) * 100)
      : null;

  const [nowTick, setNowTick] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNowTick(new Date()), 60_000);
    return () => clearInterval(id);
  }, []);

  const smartGreeting = getSmartGreeting(settings.language, nowTick);

  const toggleWidget = (key: keyof typeof w) => {
    ps5Audio.playSelect();
    void updateSettings({
      widgets: { ...w, [key]: !w[key] },
    });
  };

  // Ultra-lightweight static Dashboard view while a game is running so GPU/CPU load stays near 0%
  if (isSuspendedForGame && runningGame) {
    return (
      <div
        ref={scrollRef}
        className="flex-1 flex items-center justify-center pb-20 px-6"
      >
        <div className="w-full max-w-2xl rounded-3xl bg-[#0d1220] border border-emerald-400/30 p-8 text-center space-y-5">
          <div className="inline-flex items-center gap-2 px-4 py-1.5 rounded-full bg-emerald-500/20 border border-emerald-400/35 text-emerald-300 text-xs font-semibold">
            <Zap className="w-3.5 h-3.5" />
            <span>{t.performance.activeBannerTitle}</span>
          </div>
          <div>
            <h2 className="text-2xl font-semibold text-white">{runningGame.title}</h2>
            <p className="text-sm text-white/60 mt-2 leading-relaxed">
              {t.performance.activeBannerDesc}
            </p>
          </div>
          <div className="flex items-center justify-center gap-3 flex-wrap pt-2">
            <button
              onClick={() => void returnToGame()}
              className="h-11 px-6 rounded-full bg-white text-slate-950 font-semibold text-sm flex items-center gap-2 hover:bg-sky-100 cursor-pointer"
            >
              <Play className="w-4 h-4 fill-current" />
              <span>{t.controlCenter.returnToGame}</span>
            </button>
            <button
              onClick={() => openSettingsCategory("performance")}
              className="h-11 px-5 rounded-full bg-white/10 hover:bg-white/20 border border-white/15 text-white text-sm font-medium flex items-center gap-2 cursor-pointer"
            >
              <SlidersHorizontal className="w-4 h-4" />
              <span>{t.settings.categories.performance}</span>
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <motion.div
      ref={scrollRef}
      initial={{ opacity: 0, y: 14 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: -10 }}
      transition={{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }}
      className="flex-1 overflow-y-auto no-scrollbar pb-16 pt-1 px-1 xl:px-2 space-y-3"
    >
      {/* Dashboard Header Bar — Ultra-Clean Single Row, Zero Wasted Space */}
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <div className="space-y-0.5">
          <div className="flex items-center gap-2.5 flex-wrap">
            <h2 className="text-xl xl:text-2xl font-semibold tracking-tight text-white">
              {smartGreeting.headline},{" "}
              <span className="text-sky-300">{settings.userName}</span>
            </h2>
            <span
              className={`inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full border text-[11px] font-semibold ${smartGreeting.badgeStyle}`}
            >
              <span>{smartGreeting.badgeEmoji}</span>
              <span>{smartGreeting.badgeLabel}</span>
            </span>
            <span className="hidden 2xl:inline text-xs text-white/65 font-medium">
              • {smartGreeting.quip}
            </span>
          </div>
          <div className="flex items-center gap-1.5 flex-wrap pt-0.5 text-[11px] tabular-nums">
            <span className="px-2.5 py-0.5 rounded-full bg-white/[0.07] border border-white/10 text-white/75 font-medium">
              PrimeStation v1.2.4
            </span>
            {telemetry && (
              <span className="px-2.5 py-0.5 rounded-full bg-white/[0.07] border border-white/10 text-white/75">
                {settings.language === "hu" ? "PC üzemidő" : "PC Uptime"}:{" "}
                <strong className="text-white">
                  {formatDurationSeconds(telemetry.uptimeSeconds, settings.language)}
                </strong>
              </span>
            )}
            {telemetry && (
              <span className="px-2.5 py-0.5 rounded-full bg-sky-500/12 border border-sky-400/25 text-sky-200 flex items-center gap-1">
                <Clock className="w-3 h-3 text-sky-300" />
                <span>
                  {t.widgets.totalUptime}:{" "}
                  <strong className="text-white">
                    {formatDurationSeconds(
                      telemetry.lifetimeUptimeSeconds ?? telemetry.uptimeSeconds,
                      settings.language,
                    )}
                  </strong>
                </span>
              </span>
            )}
            <span className="px-2.5 py-0.5 rounded-full bg-emerald-500/12 border border-emerald-400/25 text-emerald-200 flex items-center gap-1">
              <Gamepad2 className="w-3 h-3 text-emerald-300" />
              <span>
                {t.widgets.totalPlaytime}:{" "}
                <strong className="text-white">
                  {formatDurationMinutes(effectiveLifetimePlaytimeMins, settings.language)}
                </strong>
              </span>
            </span>
            <span className="px-2.5 py-0.5 rounded-full bg-white/[0.07] border border-white/10 text-white/75">
              <strong className="text-white">{visibleGames.length}</strong>{" "}
              {t.library.installedCount}
            </span>
          </div>
        </div>

        <div className="flex items-center gap-2 flex-wrap">
          {/* Live Hardware Changed Sofa Assistant Pill */}
          {hardwareHistory?.latestChange && (
            <button
              onClick={() => {
                ps5Audio.playSelect();
                openHardwareChangeModal();
              }}
              className="h-9 px-3.5 rounded-full bg-emerald-500/20 hover:bg-emerald-500 border border-emerald-400/50 text-emerald-100 hover:text-white text-xs font-bold flex items-center gap-1.5 transition cursor-pointer"
            >
              <Sparkles className="w-3.5 h-3.5" />
              <span>
                {settings.language === "hu" ? "Hardverváltozás!" : "Hardware Changed!"}
              </span>
            </button>
          )}

          {/* Instant 1-Click Live Update Ready Pill */}
          {updateInfo?.updateAvailable && (
            <button
              onClick={() => {
                ps5Audio.playSelect();
                setUpdateModalOpen(true);
              }}
              className="h-9 px-3.5 rounded-full bg-sky-500/25 hover:bg-sky-500 border border-sky-400/55 text-sky-100 hover:text-white text-xs font-bold flex items-center gap-1.5 transition cursor-pointer animate-pulse"
            >
              <Download className="w-3.5 h-3.5" />
              <span>
                {settings.language === "hu"
                  ? `Frissítés #${updateInfo.latestBuildNumber || ""}`
                  : `Update #${updateInfo.latestBuildNumber || ""}`}
              </span>
            </button>
          )}

          {/* Quick Live Network Pill */}
          <button
            onClick={() => {
              ps5Audio.playSelect();
              openSettingsCategory("network");
            }}
            className="h-9 px-3.5 rounded-full bg-white/[0.08] hover:bg-white/[0.16] border border-white/12 text-xs font-semibold text-white/90 flex items-center gap-2 transition cursor-pointer"
          >
            {networkStatus?.connectionType === "ethernet" ? (
              <Network className="w-3.5 h-3.5 text-emerald-300" />
            ) : networkStatus?.connected === false ? (
              <WifiOff className="w-3.5 h-3.5 text-rose-400" />
            ) : (
              <Wifi className="w-3.5 h-3.5 text-sky-300" />
            )}
            <span>
              {networkStatus?.connected
                ? networkStatus.ssid || networkStatus.interfaceName || t.settings.networkConnected
                : t.settings.networkDisconnected}
            </span>
            {networkStatus?.ipAddress && (
              <span className="text-white/45 font-mono text-[10px] hidden md:inline">
                {networkStatus.ipAddress}
              </span>
            )}
          </button>

          <button
            onClick={() => {
              ps5Audio.playSelect();
              setEditing((e) => !e);
            }}
            className={`h-9 px-4 rounded-full text-xs font-semibold flex items-center gap-2 transition cursor-pointer ${
              editing
                ? "bg-white text-slate-950 ps5-focus-ring"
                : "bg-white/[0.1] hover:bg-white/[0.18] border border-white/15 text-white"
            }`}
          >
            <SlidersHorizontal className="w-3.5 h-3.5" />
            <span>{editing ? t.common.done : t.dashboard.customize}</span>
          </button>
        </div>
      </div>

      {/* Inline PS5 Welcome Hub Widget Customizer */}
      {editing && (
        <motion.div
          initial={{ opacity: 0, y: -8 }}
          animate={{ opacity: 1, y: 0 }}
          className="ps5-glass rounded-3xl p-5 border border-sky-400/30 space-y-4"
        >
          <div>
            <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold mb-2.5">
              {t.dashboard.tilesSection}
            </p>
            <div className="flex flex-wrap gap-2">
              {(
                [
                  ["showPerformance", t.dashboard.performanceTile],
                  ["showStorage", t.dashboard.storageTile],
                  ["showController", t.dashboard.controllerTile],
                  ["showTorrents", t.dashboard.torrentsTile],
                  ["showTrophies", settings.language === "hu" ? "Trófeák" : "Trophies"],
                  ["showRecentGames", t.dashboard.recentGamesTile],
                  ["showNews", t.dashboard.newsTile],
                ] as const
              ).map(([key, label]) => {
                const isOn = key === "showTrophies" ? w.showTrophies !== false : Boolean(w[key]);
                return (
                  <button
                    key={key}
                    onClick={() =>
                      void updateSettings({
                        widgets: { ...w, [key]: !isOn },
                      })
                    }
                    className={`px-4 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                      isOn
                        ? "bg-sky-500 text-white shadow"
                        : "bg-white/10 text-white/60 hover:bg-white/18"
                    }`}
                  >
                    {isOn ? "✓ " : "+ "}
                    {label}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="border-t border-white/10 pt-3">
            <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold mb-2.5">
              {t.dashboard.topBarPinsSection}
            </p>
            <div className="flex flex-wrap gap-2">
              {(
                [
                  ["topBarCpuTemp", t.dashboard.pinCpuTemp],
                  ["topBarGpuTemp", t.dashboard.pinGpuTemp],
                  ["topBarRam", t.dashboard.pinRam],
                  ["topBarTorrentSpeed", t.dashboard.pinTorrent],
                ] as const
              ).map(([key, label]) => (
                <button
                  key={key}
                  onClick={() => toggleWidget(key)}
                  className={`px-4 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                    w[key]
                      ? "bg-white text-slate-950 shadow"
                      : "bg-white/10 text-white/60 hover:bg-white/18"
                  }`}
                >
                  {w[key] ? "✓ " : "+ "}
                  {label}
                </button>
              ))}
            </div>
          </div>
        </motion.div>
      )}

      {/* Next-Gen Console Bento Grid — Balanced Single-Screen Architecture (Zero Dead Voids, Full Unclipped Quick Launch!) */}
      <div className="grid grid-cols-12 gap-3.5">
        {/* 1. COMPACT LUXURY HARDWARE THERMALS & GPU TILE (5 COLS) */}
        {w.showPerformance && (
          <motion.div
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.25, delay: 0.02 }}
            className="col-span-12 lg:col-span-5 ps5-glass ps5-card-sheen rounded-[22px] p-4 flex flex-col justify-between gap-2.5"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 min-w-0">
                <Activity className="w-4 h-4 text-sky-400 shrink-0" />
                <h3 className="text-sm font-semibold text-white truncate">
                  {t.dashboard.performanceTile}
                </h3>
              </div>
              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  setTelemetryHistoryOpen(true);
                }}
                className="px-2.5 py-1 rounded-full bg-sky-500/20 hover:bg-sky-500 border border-sky-400/35 text-sky-100 hover:text-white text-[10px] font-semibold flex items-center gap-1 transition cursor-pointer shrink-0"
              >
                <TrendingUp className="w-3 h-3" />
                <span>{t.dashboard.historyGraphBtn}</span>
              </button>
            </div>

            {/* CPU & RAM side-by-side */}
            <div className="grid grid-cols-2 gap-2.5">
              {/* CPU */}
              <div className="rounded-xl bg-white/[0.045] border border-white/8 p-3 space-y-1.5">
                <div className="flex items-center justify-between text-[11px]">
                  <span className="text-white/60 flex items-center gap-1 font-medium">
                    <Cpu className="w-3 h-3 text-sky-400" />
                    CPU
                  </span>
                  <span
                    title={telemetry?.cpuTempSource || undefined}
                    className={`font-bold tabular-nums flex items-center gap-0.5 ${tempColor(telemetry?.cpuTempC ?? null)}`}
                  >
                    <Thermometer className="w-3 h-3" />
                    {telemetry?.cpuTempC != null ? `${Math.round(telemetry.cpuTempC)}°C` : "—"}
                  </span>
                </div>
                <div className="flex items-baseline justify-between gap-1.5">
                  <p className="text-xl font-semibold text-white tabular-nums">
                    {telemetry ? `${Math.round(telemetry.cpuUsagePercent)}%` : "—"}
                  </p>
                  {(telemetry?.cpuBoostClockMhz || telemetry?.cpuClockMhz) && (
                    <span className="text-[11px] font-bold text-cyan-300 tabular-nums flex items-center gap-0.5">
                      <Gauge className="w-3 h-3 text-cyan-400" />
                      {((telemetry.cpuBoostClockMhz ?? telemetry.cpuClockMhz ?? 0) / 1000).toFixed(2)}{" "}
                      GHz
                    </span>
                  )}
                </div>
                <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-sky-500 to-cyan-300 transition-all duration-500"
                    style={{ width: `${Math.min(100, telemetry?.cpuUsagePercent ?? 0)}%` }}
                  />
                </div>
                {telemetry?.cpuCoreClocksMhz && telemetry.cpuCoreClocksMhz.length > 0 && (
                  <div
                    className="flex items-end gap-[2px] h-3 pt-0.5"
                    title={telemetry.cpuCoreClocksMhz
                      .map((m, i) => `Core ${i}: ${(m / 1000).toFixed(2)} GHz`)
                      .join(" • ")}
                  >
                    {(() => {
                      const peakRef = Math.max(
                        telemetry.cpuBoostClockMhz ?? 0,
                        telemetry.cpuBaseClockMhz ? telemetry.cpuBaseClockMhz * 1.25 : 4500,
                        3000,
                      );
                      return telemetry.cpuCoreClocksMhz.slice(0, 20).map((mhz, idx) => {
                        const hPct = Math.max(20, Math.min(100, (mhz / peakRef) * 100));
                        const isBoosting =
                          telemetry.cpuBaseClockMhz != null && mhz > telemetry.cpuBaseClockMhz + 150;
                        return (
                          <span
                            key={idx}
                            className={`flex-1 rounded-t-sm transition-all duration-300 ${
                              isBoosting ? "bg-cyan-300/90" : "bg-sky-400/55"
                            }`}
                            style={{ height: `${hPct}%` }}
                          />
                        );
                      });
                    })()}
                  </div>
                )}
                {telemetry?.cpuTempC == null && telemetry?.cpuSensorHint && (
                  <button
                    onClick={() => void handleActivateCpuSensor()}
                    disabled={installingSensor}
                    className="w-full px-2 py-1 rounded-lg bg-sky-500/20 hover:bg-sky-500 border border-sky-400/40 text-sky-100 hover:text-white text-[10px] font-semibold transition cursor-pointer disabled:opacity-50 truncate"
                  >
                    {installingSensor
                      ? settings.language === "hu"
                        ? "Telepítés..."
                        : "Installing..."
                      : telemetry.cpuSensorHint === "need_admin"
                        ? settings.language === "hu"
                          ? "Admin mód (CPU °C)"
                          : "Admin Mode (CPU °C)"
                        : settings.language === "hu"
                          ? "Ryzen szenzor telepítés"
                          : "Install CPU Sensor"}
                  </button>
                )}
              </div>

              {/* RAM */}
              <div className="rounded-xl bg-white/[0.045] border border-white/8 p-3 flex flex-col justify-between gap-1.5">
                <div className="flex items-center justify-between text-[11px]">
                  <span className="text-white/60 flex items-center gap-1 font-medium">
                    <MemoryStick className="w-3 h-3 text-emerald-400" />
                    RAM
                  </span>
                  <span className="text-emerald-300 font-bold tabular-nums">
                    {telemetry ? `${Math.round(telemetry.ramPercent)}%` : "—"}
                  </span>
                </div>
                <p className="text-lg font-semibold text-white tabular-nums">
                  {telemetry ? `${telemetry.ramUsedGb} / ${telemetry.ramTotalGb} GB` : "—"}
                </p>
                <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-emerald-500 to-teal-300 transition-all duration-500"
                    style={{ width: `${Math.min(100, telemetry?.ramPercent ?? 0)}%` }}
                  />
                </div>
                <p className="text-[10px] text-white/45 truncate">
                  {systemInfo?.cpuBrand || "System Memory"}
                </p>
              </div>
            </div>

            {/* Dedicated Rich GPU Card (NVIDIA / AMD Radeon / Intel / Apple Metal) */}
            <div className="rounded-xl bg-white/[0.05] border border-white/10 p-3 space-y-2">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 min-w-0">
                  <Flame className={`w-3.5 h-3.5 shrink-0 ${gpuStyle.iconColor}`} />
                  <span
                    className={`px-1.5 py-0.5 rounded border text-[9px] font-bold uppercase tracking-wider shrink-0 ${gpuStyle.badgeBg}`}
                  >
                    {gpuStyle.label}
                  </span>
                  <span className="text-xs font-semibold text-white truncate">
                    {telemetry?.gpuName || "Graphics Adapter"}
                  </span>
                </div>
                <div className="flex items-center gap-2 shrink-0 tabular-nums text-xs">
                  {telemetry?.gpuUsagePercent != null && (
                    <span className="font-bold text-white">
                      {Math.round(telemetry.gpuUsagePercent)}%
                    </span>
                  )}
                  <span
                    className={`font-bold flex items-center gap-0.5 ${tempColor(telemetry?.gpuTempC ?? null)}`}
                  >
                    <Thermometer className="w-3 h-3" />
                    {telemetry?.gpuTempC != null ? `${Math.round(telemetry.gpuTempC)}°C` : "—"}
                  </span>
                </div>
              </div>

              {(telemetry?.gpuUsagePercent != null || vramPct != null) && (
                <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                  <div
                    className={`h-full rounded-full bg-gradient-to-r ${gpuStyle.barGrad} transition-all duration-500`}
                    style={{
                      width: `${Math.min(100, telemetry?.gpuUsagePercent ?? vramPct ?? 0)}%`,
                    }}
                  />
                </div>
              )}

              <div className="flex flex-wrap items-center gap-1.5 text-[10px] tabular-nums">
                {telemetry?.gpuVramTotalMb ? (
                  <span className="px-2 py-0.5 rounded-md bg-black/35 border border-white/10 text-white/85">
                    VRAM{" "}
                    {telemetry.gpuVramUsedMb != null
                      ? `${(telemetry.gpuVramUsedMb / 1024).toFixed(1)}/`
                      : ""}
                    {(telemetry.gpuVramTotalMb / 1024).toFixed(0)} GB
                  </span>
                ) : null}
                {telemetry?.gpuClockMhz != null && (
                  <span className="px-2 py-0.5 rounded-md bg-black/35 border border-white/10 text-sky-200 flex items-center gap-1">
                    <Gauge className="w-2.5 h-2.5" />
                    {telemetry.gpuClockMhz} MHz
                  </span>
                )}
                {telemetry?.gpuPowerW != null && (
                  <span className="px-2 py-0.5 rounded-md bg-black/35 border border-white/10 text-amber-200 flex items-center gap-1">
                    <Zap className="w-2.5 h-2.5" />
                    {telemetry.gpuPowerW.toFixed(0)} W
                  </span>
                )}
                {(telemetry?.gpuFanRpm != null || telemetry?.gpuFanPercent != null) && (
                  <span className="px-2 py-0.5 rounded-md bg-black/35 border border-white/10 text-cyan-200 flex items-center gap-1">
                    <Fan className="w-2.5 h-2.5" />
                    {telemetry.gpuFanRpm != null && telemetry.gpuFanRpm > 0
                      ? `${telemetry.gpuFanRpm} RPM`
                      : telemetry.gpuFanPercent != null
                        ? `${telemetry.gpuFanPercent}%`
                        : "0 RPM"}
                  </span>
                )}
                {telemetry?.gpuDriver && (
                  <span className="px-2 py-0.5 rounded-md bg-black/35 border border-white/10 text-white/60">
                    Driver {telemetry.gpuDriver}
                  </span>
                )}
              </div>
            </div>

            {/* Unified Compact Thermal Sensors + Top Process + 1-Hour Sparkline Button */}
            <button
              onClick={() => {
                ps5Audio.playSelect();
                setTelemetryHistoryOpen(true);
              }}
              className="w-full rounded-xl bg-black/35 hover:bg-white/[0.08] border border-white/10 hover:border-sky-400/40 px-3 py-2 flex items-center justify-between gap-3 transition cursor-pointer text-left"
            >
              <div className="min-w-0 flex items-center gap-2 flex-wrap text-[10px] tabular-nums">
                {telemetry?.sensors &&
                  telemetry.sensors.slice(0, 2).map((s) => (
                    <span
                      key={s.label}
                      className="px-2 py-0.5 rounded bg-white/[0.06] border border-white/8 text-white/75"
                    >
                      {s.label.replace(/\s*\(.*?\)/g, "")}:{" "}
                      <strong className={tempColor(s.tempC)}>{Math.round(s.tempC)}°C</strong>
                    </span>
                  ))}
                {telemetry?.topGpuProcess && (
                  <span className="px-2 py-0.5 rounded bg-emerald-500/12 border border-emerald-400/25 text-emerald-200 truncate max-w-[140px]">
                    {telemetry.topGpuProcess.name}{" "}
                    {telemetry.topGpuProcess.vramMb ? `${telemetry.topGpuProcess.vramMb}MB` : ""}
                  </span>
                )}
              </div>
              <svg viewBox="0 0 220 32" className="w-28 h-6 shrink-0 overflow-visible">
                <line
                  x1="0"
                  x2="220"
                  y1="16"
                  y2="16"
                  stroke="rgba(255,255,255,0.08)"
                  strokeDasharray="3 3"
                />
                {sparkCpuTemp && (
                  <path
                    d={sparkCpuTemp}
                    fill="none"
                    stroke="#38bdf8"
                    strokeWidth="2"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                )}
                {sparkGpuTemp && (
                  <path
                    d={sparkGpuTemp}
                    fill="none"
                    stroke="#fb923c"
                    strokeWidth="2"
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                )}
              </svg>
            </button>
          </motion.div>
        )}

        {/* 2. STORAGE & DRIVES TILE (4 COLS — TOP-ALIGNED, COMPACT, FADE PAGINATION!) */}
        {w.showStorage && (
          <motion.div
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.25, delay: 0.05 }}
            onMouseEnter={() => setStorageHover(true)}
            onMouseLeave={() => setStorageHover(false)}
            className="col-span-12 md:col-span-6 lg:col-span-4 ps5-glass ps5-card-sheen rounded-[22px] p-4 flex flex-col justify-start gap-2.5"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 min-w-0">
                <HardDrive className="w-4 h-4 text-amber-300 shrink-0" />
                <h3 className="text-sm font-semibold text-white truncate">
                  {t.dashboard.storageTile}
                </h3>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                {totalStoragePages > 1 && (
                  <>
                    <button
                      onClick={() => {
                        ps5Audio.playMove();
                        setStoragePage((p) => (p - 1 + totalStoragePages) % totalStoragePages);
                      }}
                      aria-label="Previous storage page"
                      className="w-5 h-5 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                    >
                      <ChevronLeft className="w-3 h-3" />
                    </button>
                    <span className="text-[10px] font-bold text-amber-200 tabular-nums px-0.5">
                      {safeStoragePage + 1}/{totalStoragePages}
                    </span>
                    <button
                      onClick={() => {
                        ps5Audio.playMove();
                        setStoragePage((p) => (p + 1) % totalStoragePages);
                      }}
                      aria-label="Next storage page"
                      className="w-5 h-5 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                    >
                      <ChevronRight className="w-3 h-3" />
                    </button>
                  </>
                )}
                <span className="px-2 py-0.5 rounded-full bg-white/10 text-[10px] font-semibold text-white/80 tabular-nums">
                  {allDrives.length}
                </span>
              </div>
            </div>

            <div className="flex-1 flex flex-col justify-start">
              <AnimatePresence mode="wait">
                <motion.div
                  key={`storage-page-${safeStoragePage}`}
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.22, ease: "easeOut" }}
                  className="space-y-2"
                >
                  {pagedDrives.map((drv) => {
                    const used = Math.max(0, drv.totalGb - drv.availableGb);
                    const pct = drv.totalGb > 0 ? (used / drv.totalGb) * 100 : 0;
                    return (
                      <div
                        key={drv.mountPoint}
                        className="rounded-xl bg-white/[0.045] border border-white/8 px-3 py-1.5 space-y-1"
                      >
                        <div className="flex items-center justify-between text-[11px] gap-2">
                          <span className="font-semibold text-white/95 truncate">
                            {drv.name}
                          </span>
                          <span className="text-sky-300 font-semibold tabular-nums shrink-0">
                            {drv.availableGb.toFixed(1)} GB {t.widgets.free}
                          </span>
                        </div>
                        <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                          <div
                            className={`h-full rounded-full transition-all duration-500 ${
                              pct > 88 ? "bg-rose-400" : pct > 72 ? "bg-amber-300" : "bg-sky-400"
                            }`}
                            style={{ width: `${Math.min(100, pct)}%` }}
                          />
                        </div>
                        <div className="flex items-center justify-between text-[10px] text-white/50 tabular-nums">
                          <span>{drv.mountPoint}</span>
                          <span>
                            {used.toFixed(0)} / {drv.totalGb.toFixed(0)} GB ({Math.round(pct)}%)
                          </span>
                        </div>
                      </div>
                    );
                  })}
                  {/* Fixed-height invisible slots so paging NEVER resizes the card or jumps the UI */}
                  {totalStoragePages > 1 &&
                    Array.from({
                      length: Math.max(0, drivesPerPage - pagedDrives.length),
                    }).map((_, idx) => (
                      <div
                        key={`storage-pad-${idx}`}
                        aria-hidden="true"
                        className="rounded-xl border border-transparent px-3 py-1.5 space-y-1 invisible pointer-events-none select-none"
                      >
                        <div className="flex items-center justify-between text-[11px] gap-2">
                          <span>-</span>
                          <span>0 GB</span>
                        </div>
                        <div className="h-1.5 rounded-full" />
                        <div className="flex items-center justify-between text-[10px]">
                          <span>-</span>
                          <span>0 / 0 GB</span>
                        </div>
                      </div>
                    ))}
                </motion.div>
              </AnimatePresence>
            </div>

            {allDrives.length > 0 && (
              <div className="mt-auto pt-2 border-t border-white/10 flex items-center justify-between gap-2 text-[11px] tabular-nums">
                <span className="text-white/55">
                  {settings.language === "hu" ? "Összes szabad" : "Total Free"}
                </span>
                <span className="font-semibold text-amber-200">
                  {totalStorageFreeGb >= 1024
                    ? `${(totalStorageFreeGb / 1024).toFixed(2)} TB`
                    : `${totalStorageFreeGb.toFixed(0)} GB`}{" "}
                  <span className="text-white/45 font-normal">
                    /{" "}
                    {totalStorageGb >= 1024
                      ? `${(totalStorageGb / 1024).toFixed(1)} TB`
                      : `${totalStorageGb.toFixed(0)} GB`}
                  </span>
                </span>
              </div>
            )}
          </motion.div>
        )}

        {/* 3. RIGHT STACK (3 COLS): COMPACT CONTROLLER + ULTRA-COMPACT PRIMETORRENT MINI-CARD! */}
        {(w.showController || w.showTorrents) && (
          <div className="col-span-12 md:col-span-6 lg:col-span-3 flex flex-col gap-3">
            {w.showController && (
              <motion.div
                initial={{ opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.25, delay: 0.08 }}
                onMouseEnter={() => setCtrlHover(true)}
                onMouseLeave={() => setCtrlHover(false)}
                className="ps5-glass ps5-card-sheen rounded-[22px] p-3.5 flex flex-col justify-start gap-2.5"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    {inputGlyphs === "xbox" ? (
                      <XboxControllerIcon className="w-5 h-4 text-emerald-400 shrink-0" />
                    ) : (
                      <DualSenseIcon className="w-5 h-4 text-sky-300 shrink-0" />
                    )}
                    <h3 className="text-sm font-semibold text-white truncate">
                      {t.dashboard.controllerTile}
                    </h3>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    {totalCtrlPages > 1 && (
                      <button
                        onClick={() => {
                          ps5Audio.playMove();
                          setCtrlPage((p) => (p + 1) % totalCtrlPages);
                        }}
                        className="px-2 py-0.5 rounded-full bg-sky-500/20 hover:bg-sky-500/35 border border-sky-400/35 text-[10px] font-bold text-sky-100 tabular-nums cursor-pointer transition"
                        title={settings.language === "hu" ? "Következő oldal" : "Next page"}
                      >
                        {safeCtrlPage + 1}/{totalCtrlPages}
                      </button>
                    )}
                    <span className="px-2 py-0.5 rounded-full bg-white/10 text-[10px] font-semibold text-sky-200 tabular-nums">
                      {connectedControllers.length}
                    </span>
                  </div>
                </div>

                {connectedControllers.length > 0 ? (
                  <>
                    <div className="relative min-h-[5.5rem]">
                      <AnimatePresence mode="wait">
                        <motion.div
                          key={`ctrl-page-${safeCtrlPage}`}
                          initial={{ opacity: 0, y: 4 }}
                          animate={{ opacity: 1, y: 0 }}
                          exit={{ opacity: 0, y: -4 }}
                          transition={{ duration: 0.24 }}
                          className="flex flex-col gap-2"
                        >
                          {pagedControllers.map((ctrl, idx) => {
                            const slotNum = ctrl.slot || safeCtrlPage * ctrlsPerPage + idx + 1;
                            const primaryMode = settings.dualsense.primaryControllerMode ?? "both";
                            const controlsUi =
                              primaryMode === "both" ||
                              primaryMode === `p${slotNum}` ||
                              (primaryMode === "p2" && connectedControllers.length < 2 && slotNum === 1);
                        const connLabel =
                          ctrl.connectionType === "wireless_adapter"
                            ? "ADAPTER"
                            : ctrl.connectionType.toUpperCase();
                        const isXboxCtrl = ctrl.controllerType === "xbox";
                        const isLow =
                          !ctrl.charging &&
                          ctrl.batteryPercent != null &&
                          ctrl.batteryPercent <= 20 &&
                          ctrl.batteryPercent > 10;
                        const isCrit =
                          !ctrl.charging &&
                          ctrl.batteryPercent != null &&
                          ctrl.batteryPercent <= 10;
                        return (
                          <div
                            key={ctrl.id}
                            className={`px-2.5 py-2 rounded-xl border space-y-1.5 transition ${
                              isCrit
                                ? "bg-rose-500/14 border-rose-400/50"
                                : isLow
                                  ? "bg-amber-500/12 border-amber-400/40"
                                  : controlsUi
                                    ? "bg-white/[0.06] border-white/14"
                                    : "bg-white/[0.03] border-white/8 opacity-75"
                            }`}
                          >
                            <div className="flex items-center justify-between gap-1.5">
                              <div className="flex items-center gap-1.5 min-w-0">
                                <span
                                  className="w-2 h-2 rounded-full shrink-0"
                                  style={{
                                    backgroundColor: ctrl.lightbarColor || "#0070d1",
                                    boxShadow: `0 0 8px ${ctrl.lightbarColor || "#0070d1"}`,
                                  }}
                                />
                                <span className="text-[9px] font-bold px-1 py-0.5 rounded bg-white/10 text-white/90 shrink-0">
                                  P{slotNum}
                                </span>
                                <p className="text-[11px] font-semibold text-white/95 truncate">
                                  {ctrl.name}
                                </p>
                              </div>
                              {ctrl.remoteSource ? (
                                <RemoteControllerBadge remoteSource={ctrl.remoteSource} compact />
                              ) : (
                                <span
                                  className={`px-1.5 py-0.5 rounded-full text-[8px] font-bold uppercase shrink-0 ${
                                    isXboxCtrl
                                      ? "bg-emerald-500/20 text-emerald-200 border border-emerald-400/35"
                                      : "bg-white/10 text-sky-200"
                                  }`}
                                >
                                  {connLabel}
                                </span>
                              )}
                            </div>

                            <div className="flex items-center justify-between gap-2">
                              {ctrl.remoteSource ? (
                                <span className="text-[10px] text-white/65 font-medium">
                                  {ctrl.remoteSource === "appletv"
                                    ? "Moonlight"
                                    : ctrl.remoteSource === "web"
                                      ? "Web Companion"
                                      : ctrl.remoteSource}
                                </span>
                              ) : ctrl.batteryPercent != null ? (
                                <ControllerBatteryBadge
                                  percent={ctrl.batteryPercent}
                                  charging={ctrl.charging}
                                  batteryState={ctrl.batteryState}
                                />
                              ) : (
                                <span className="text-[10px] text-white/50">Gamepad</span>
                              )}
                              <span className="text-[10px] font-medium flex items-center gap-1 shrink-0">
                                {ctrl.remoteSource ? (
                                  <span className="text-sky-300 font-semibold">
                                    {settings.language === "hu" ? "Távoli" : "Remote"}
                                  </span>
                                ) : ctrl.charging ? (
                                  <>
                                    <Zap className="w-2.5 h-2.5 text-emerald-400" />
                                    <span className="text-emerald-300">
                                      {ctrl.batteryState === "full"
                                        ? ctrl.connectionType === "usb"
                                          ? "USB"
                                          : t.dashboard.batteryFull
                                        : t.controlCenter.charging}
                                    </span>
                                  </>
                                ) : isCrit ? (
                                  <span className="text-rose-300 font-bold animate-pulse">
                                    {t.dashboard.batteryCriticalBadge}
                                  </span>
                                ) : isLow ? (
                                  <span className="text-amber-300 font-semibold">
                                    {t.dashboard.batteryLowBadge}
                                  </span>
                                ) : (
                                  <span className="text-white/60">{t.dashboard.onBattery}</span>
                                )}
                              </span>
                            </div>
                          </div>
                        );
                      })}
                        </motion.div>
                      </AnimatePresence>
                    </div>

                    {/* True Live Native vs ViGEmBus Status Pill */}
                    {(() => {
                      const isHu = settings.language === "hu";
                      const vMode = settings.dualsense.vigemActivationMode || "on_demand";
                      const activeTx = Boolean(controller.translationActive);
                      const statusText = activeTx
                        ? isHu
                          ? "Aktív (ViGEmBus)"
                          : "Active (ViGEmBus)"
                        : vMode === "disabled" || !settings.dualsense.inputTranslationEnabled
                          ? isHu
                            ? "Kizárólag natív"
                            : "Native Only"
                          : isHu
                            ? "Natív (Játékhoz készen)"
                            : "Native (On-Demand)";
                      return (
                        <div className="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg bg-white/[0.04] border border-white/8 text-[10px]">
                          <span className="text-white/50">
                            {isHu ? "Bevitel mód" : "Input Mode"}
                          </span>
                          <span
                            className={`font-semibold ${
                              activeTx
                                ? "text-amber-300"
                                : "text-emerald-300"
                            }`}
                          >
                            {statusText}
                          </span>
                        </div>
                      );
                    })()}

                    <div className="flex items-center justify-between gap-2 pt-0.5">
                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          openSettingsCategory("bluetooth");
                        }}
                        className="px-2.5 py-1 rounded-full bg-white/10 hover:bg-white/20 text-[10px] font-semibold text-sky-200 transition cursor-pointer"
                      >
                        Bluetooth
                      </button>
                      <button
                        onClick={() => {
                          ps5Audio.playLaunch();
                          if (isTauriRuntime()) void api.triggerDualSenseHaptic(140, 120, 200);
                        }}
                        className="px-2.5 py-1 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-[10px] font-semibold transition cursor-pointer"
                      >
                        {t.dashboard.testHaptics}
                      </button>
                    </div>
                  </>
                ) : (
                  <div className="flex flex-col items-center text-center py-2 gap-1.5">
                    <Gamepad2 className="w-7 h-7 text-white/25" />
                    <p className="text-[11px] text-white/55">
                      {t.dashboard.connectControllerHint}
                    </p>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        openSettingsCategory("bluetooth");
                      }}
                      className="px-3 py-1 rounded-full bg-sky-500/25 hover:bg-sky-500/40 border border-sky-400/35 text-sky-100 text-[10px] font-semibold cursor-pointer"
                    >
                      {t.settings.bluetoothPairNew}
                    </button>
                  </div>
                )}
              </motion.div>
            )}

            {/* 4. ULTRA-COMPACT PRIMETORRENT MINI-CARD (ZERO WASTED SPACE!) */}
            {w.showTorrents && (() => {
              const isHu = settings.language === "hu";
              const downloadingList = transmission.torrents.filter(
                (x) => x.status === 2 || x.status === 3 || x.status === 4,
              );
              const seedingList = transmission.torrents.filter(
                (x) => x.status === 5 || x.status === 6,
              );
              const topItem = downloadingList[0] ?? seedingList[0] ?? null;

              return (
                <motion.div
                  initial={{ opacity: 0, y: 10 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{ duration: 0.25, delay: 0.1 }}
                  className="ps5-glass ps5-card-sheen rounded-[22px] p-3.5 flex flex-col justify-between gap-2 flex-1"
                >
                  <div
                    data-spatial-row="true"
                    className="flex items-center justify-between gap-2"
                  >
                    <div className="flex items-center gap-2 min-w-0">
                      <Download className="w-4 h-4 text-rose-400 shrink-0" />
                      <div className="min-w-0">
                        <h3 className="text-sm font-semibold text-white leading-tight">
                          PrimeTorrent
                        </h3>
                        <p className="text-[9px] font-mono text-sky-300/80 truncate">
                          ↓{downloadingList.length} • ↑{seedingList.length} • :
                          {transmission.listenPort || 6881}
                        </p>
                      </div>
                    </div>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        setActiveScreen("torrents");
                      }}
                      className="px-2.5 py-1 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-[10px] font-semibold transition cursor-pointer shrink-0"
                    >
                      {t.common.open}
                    </button>
                  </div>

                  <div className="grid grid-cols-2 gap-2">
                    <div className="rounded-xl bg-white/[0.05] border border-white/8 px-2.5 py-1.5 flex items-center justify-between">
                      <div className="min-w-0">
                        <p className="text-[9px] text-white/50">{isHu ? "Letöltés" : "DL"}</p>
                        <p className="text-xs font-bold text-sky-300 tabular-nums truncate">
                          {formatSpeed(transmission.downloadSpeed)}
                        </p>
                      </div>
                      <ArrowDown className="w-3.5 h-3.5 text-sky-400/75 shrink-0" />
                    </div>
                    <div
                      className={`rounded-xl px-2.5 py-1.5 flex items-center justify-between border ${
                        seedingList.length > 0 || transmission.uploadSpeed > 0
                          ? "bg-emerald-500/12 border-emerald-400/35"
                          : "bg-white/[0.05] border-white/8"
                      }`}
                    >
                      <div className="min-w-0">
                        <p className="text-[9px] text-white/50">{isHu ? "Feltöltés" : "UL"}</p>
                        <p className="text-xs font-bold text-emerald-300 tabular-nums truncate">
                          {formatSpeed(transmission.uploadSpeed)}
                        </p>
                      </div>
                      <ArrowUp className="w-3.5 h-3.5 text-emerald-400/80 shrink-0" />
                    </div>
                  </div>

                  {topItem ? (
                    <div className="space-y-1">
                      <div className="flex items-center justify-between gap-2 text-[10px]">
                        <span className="text-white/80 truncate">{topItem.name}</span>
                        <span className="font-bold text-sky-300 tabular-nums shrink-0">
                          {Math.round(topItem.percentDone * 100)}%
                        </span>
                      </div>
                      <div className="h-1 rounded-full bg-white/10 overflow-hidden">
                        <div
                          className={`h-full rounded-full ${
                            topItem.status === 5 || topItem.status === 6
                              ? "bg-emerald-400"
                              : "bg-sky-400"
                          }`}
                          style={{ width: `${Math.round(topItem.percentDone * 100)}%` }}
                        />
                      </div>
                    </div>
                  ) : (
                    <p className="text-[10px] text-white/45 truncate font-mono">
                      {transmission.downloadDir || settings.transmission.downloadDir}
                    </p>
                  )}
                </motion.div>
              );
            })()}
          </div>
        )}

        {/* 5. FULL-WIDTH TROPHIES SHOWCASE WIDGET (Default: ON!) */}
        {w.showTrophies !== false && settings.trophies?.enabled !== false && (
          <motion.div
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.25, delay: 0.11 }}
            className="col-span-12 ps5-glass ps5-card-sheen rounded-[22px] p-4 flex flex-col gap-3"
          >
            <div data-spatial-row="true" className="flex items-center justify-between gap-3 flex-wrap">
              <div className="flex items-center gap-2.5 min-w-0">
                <Trophy className="w-4 h-4 text-amber-300 shrink-0" />
                <h3 className="text-sm font-semibold text-white">
                  {settings.language === "hu" ? "Trófeák" : "Trophies"}
                </h3>
                <span className="px-2.5 py-0.5 rounded-full bg-amber-400/18 border border-amber-300/35 text-amber-200 text-[10px] font-bold tabular-nums">
                  {trophySummary.unlocked}
                  {trophySummary.total > 0 ? ` / ${trophySummary.total}` : ""}
                </span>
                <div className="hidden sm:flex items-center gap-2.5 text-[11px] font-bold tabular-nums ml-1">
                  <span className="text-sky-200">💎 {trophySummary.platinum}</span>
                  <span className="text-amber-300">🥇 {trophySummary.gold}</span>
                  <span className="text-slate-200">🥈 {trophySummary.silver}</span>
                  <span className="text-orange-300">🥉 {trophySummary.bronze}</span>
                </div>
              </div>
              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  openTrophyModal("__all__", false);
                }}
                className="px-3.5 py-1.5 rounded-full bg-amber-400/20 hover:bg-amber-400 text-amber-100 hover:text-slate-950 border border-amber-300/40 text-[11px] font-bold transition cursor-pointer shrink-0"
              >
                {settings.language === "hu" ? "Teljes trófealista" : "Open Trophy List"}
              </button>
            </div>

            {trophySummary.list.length > 0 ? (
              <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
                {trophySummary.list.slice(0, 3).map((tp) => {
                  const pct = tp.total > 0 ? Math.round((tp.unlocked / tp.total) * 100) : 0;
                  return (
                    <button
                      key={tp.gameId}
                      onClick={() => {
                        ps5Audio.playSelect();
                        openTrophyModal(tp.gameId, false);
                      }}
                      className="rounded-2xl bg-white/[0.05] hover:bg-white/[0.11] border border-white/10 hover:border-amber-300/45 px-3.5 py-2.5 text-left transition cursor-pointer space-y-1.5"
                    >
                      <div className="flex items-center justify-between gap-2 text-xs">
                        <span className="font-semibold text-white truncate">{tp.gameTitle}</span>
                        <span className="text-amber-300 font-bold tabular-nums shrink-0">
                          {tp.unlocked}/{tp.total} ({pct}%)
                        </span>
                      </div>
                      <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                        <div
                          className="h-full rounded-full bg-gradient-to-r from-amber-400 to-yellow-300"
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                    </button>
                  );
                })}
              </div>
            ) : (
              <p className="text-xs text-white/55">
                {settings.language === "hu"
                  ? "Indíts el egy játékot, és a PrimeStation automatikusan figyeli a megszerzett trófeákat. Kattints a Teljes trófealista gombra a részletekért."
                  : "Launch a game and PrimeStation will automatically track unlocked trophies. Click Open Trophy List to browse."}
              </p>
            )}
          </motion.div>
        )}

        {/* 6. FULL-WIDTH QUICK LAUNCH SHELF (12 COLS — 100% FITS ABOVE BOTTOM BAR ON 1080p/1440p/4K!) */}
        {w.showRecentGames && (
          <motion.div
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.25, delay: 0.12 }}
            className="col-span-12 ps5-glass ps5-card-sheen rounded-[22px] p-4 flex flex-col justify-start gap-2.5"
          >
            <div
              data-spatial-row="true"
              className="flex items-center justify-between gap-3"
            >
              <div className="flex items-center gap-2">
                <Gamepad2 className="w-4 h-4 text-sky-400" />
                <h3 className="text-sm font-semibold text-white">
                  {t.dashboard.recentGamesTile}
                </h3>
                <span className="text-[10px] text-white/45 hidden sm:inline">
                  • {visibleGames.length} {t.library.installedCount}
                </span>
              </div>
              <div className="flex items-center gap-2">
                <button
                  onClick={() => void scanLibrary()}
                  className="px-3 py-1 rounded-full bg-white/10 hover:bg-white/20 text-[11px] font-medium flex items-center gap-1.5 cursor-pointer transition"
                >
                  <RefreshCw className={`w-3 h-3 ${isScanning ? "animate-spin" : ""}`} />
                  <span>{t.home.scanNow}</span>
                </button>
                <button
                  onClick={onOpenExePicker}
                  className="px-3 py-1 rounded-full bg-sky-500/25 hover:bg-sky-500/35 border border-sky-400/35 text-sky-100 text-[11px] font-medium flex items-center gap-1.5 cursor-pointer transition"
                >
                  <FolderPlus className="w-3 h-3" />
                  <span>+ .exe</span>
                </button>
              </div>
            </div>

            {recentGames.length === 0 ? (
              <div className="flex flex-col items-center justify-center py-4 text-center gap-1">
                <p className="text-sm text-white/75 font-medium">{t.dashboard.noGamesYet}</p>
                <p className="text-xs text-white/50 max-w-md">{t.dashboard.noGamesHint}</p>
              </div>
            ) : (
              <div className="grid grid-cols-4 md:grid-cols-6 xl:grid-cols-8 gap-2.5">
                {recentGames.map((g) => {
                  const cover =
                    resolveAssetUrl(g.tilePath) ||
                    resolveAssetUrl(g.coverPath) ||
                    resolveAssetUrl(g.heroPath);
                  return (
                    <button
                      key={g.id}
                      onClick={() => void launchGame(g.id)}
                      className="group relative aspect-square w-full rounded-2xl overflow-hidden border border-white/14 hover:border-white/80 hover:-translate-y-0.5 transition-all duration-200 cursor-pointer text-left shadow-lg"
                      style={{
                        background: `linear-gradient(145deg, ${g.accentColor}88, #080d1a)`,
                      }}
                    >
                      {cover ? (
                        <img
                          src={cover}
                          alt={g.title}
                          className="w-full h-full object-cover object-center"
                          draggable={false}
                        />
                      ) : (
                        <div className="w-full h-full flex items-center justify-center p-2 text-center">
                          <span className="text-[11px] font-semibold text-white">{g.title}</span>
                        </div>
                      )}
                      <span className="pointer-events-none absolute inset-0 rounded-[inherit] ring-1 ring-inset ring-white/18 bg-gradient-to-b from-white/10 via-transparent to-black/88" />
                      <div className="absolute inset-x-0 bottom-0 p-2 flex flex-col gap-0.5">
                        <span className="text-[11px] font-semibold text-white line-clamp-1 drop-shadow">
                          {g.title}
                        </span>
                        {g.playtimeMinutes > 0 && (
                          <span className="text-[9px] text-sky-200/85 font-medium tabular-nums">
                            {formatDurationMinutes(g.playtimeMinutes, settings.language)}
                          </span>
                        )}
                      </div>
                      <div className="absolute inset-0 bg-black/30 opacity-0 group-hover:opacity-100 flex items-center justify-center transition">
                        <span className="w-8 h-8 rounded-full bg-white text-slate-950 flex items-center justify-center shadow-lg">
                          <Play className="w-3.5 h-3.5 fill-current ml-0.5" />
                        </span>
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </motion.div>
        )}

        {/* 6. OFFICIAL GAME TRAILERS & EDITORIAL GAMING NEWS HUB */}
        {w.showNews && (() => {
          const isHu = settings.language === "hu";
          const trailerTracks = trailers.map((tr) => ({
            id: tr.id,
            title: tr.gameTitle,
            subtitle: tr.trailerTitle,
            streamUrl: tr.streamUrl,
            thumbnail: tr.thumbnail,
            badge:
              tr.source === "Upcoming"
                ? isHu
                  ? "Közelgő"
                  : "Upcoming"
                : tr.source === "NewRelease"
                  ? isHu
                    ? "Új megjelenés"
                    : "New Release"
                  : tr.source === "Library"
                    ? isHu
                      ? "Könyvtáradból"
                      : "In Your Library"
                    : isHu
                      ? "Kiemelt"
                      : "Featured",
          }));

          const sourceAccent = (src: string) => {
            const s = src.toLowerCase();
            if (s.includes("esport")) return "from-amber-600/55 via-orange-950/80 to-slate-950";
            if (s.includes("pc guru") || s.includes("pcguru"))
              return "from-rose-600/55 via-red-950/80 to-slate-950";
            if (s.includes("gamestar")) return "from-orange-600/55 via-amber-950/80 to-slate-950";
            if (s.includes("ign")) return "from-red-600/55 via-rose-950/80 to-slate-950";
            if (s.includes("gamepod")) return "from-emerald-600/55 via-teal-950/80 to-slate-950";
            return "from-sky-600/55 via-indigo-950/80 to-slate-950";
          };

          return (
            <motion.div
              initial={{ opacity: 0, y: 12 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.28, delay: 0.16 }}
              className="col-span-12 space-y-3.5"
            >
              {/* 6A. OFFICIAL HD GAME TRAILERS SHOWCASE (Plays in Native Controller Video Player!) */}
              <div className="ps5-glass ps5-card-sheen rounded-[24px] p-5 space-y-3.5">
                <div
                  data-spatial-row="true"
                  className="flex items-center justify-between gap-3 flex-wrap"
                >
                  <div className="flex items-center gap-2.5">
                    <Film className="w-5 h-5 text-sky-400" />
                    <h3 className="text-base font-semibold text-white">
                      {isHu
                        ? "Új és Közelgő Játék Előzetesek"
                        : "New & Upcoming Game Trailers"}
                    </h3>
                    {trailers.length > 0 && (
                      <span className="px-2 py-0.5 rounded-full bg-sky-500/20 border border-sky-400/35 text-sky-200 text-[10px] font-bold">
                        HD • PrimeVideo
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-2">
                    {trailerTracks.length > 0 && (
                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          openVideoPlayer(trailerTracks, 0);
                        }}
                        className="px-3.5 py-1.5 rounded-full bg-white text-slate-950 hover:bg-sky-200 text-xs font-bold flex items-center gap-1.5 cursor-pointer transition"
                      >
                        <Play className="w-3.5 h-3.5 fill-current" />
                        <span>{isHu ? "Összes lejátszása" : "Play All"}</span>
                      </button>
                    )}
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        void fetchTrailers();
                      }}
                      className="px-3.5 py-1.5 rounded-full bg-white/10 hover:bg-white/20 text-xs font-medium flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <RefreshCw className={`w-3.5 h-3.5 ${trailersLoading ? "animate-spin" : ""}`} />
                      <span>{t.common.refresh}</span>
                    </button>
                  </div>
                </div>

                {trailers.length === 0 ? (
                  <p className="text-xs text-white/50 py-2">
                    {trailersLoading
                      ? t.common.loading
                      : isHu
                        ? "Előzetesek betöltése a Steam és könyvtárad alapján..."
                        : "Loading official HD game trailers..."}
                  </p>
                ) : (
                  <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3.5">
                    {trailers.slice(0, 8).map((tr, idx) => {
                      const thumbSrc = resolveAssetUrl(tr.thumbnail) || tr.thumbnail;
                      const thumbBroken = Boolean(failedThumbIds[`tr-${tr.id}`]);
                      return (
                        <button
                          key={tr.id}
                          onClick={() => {
                            ps5Audio.playSelect();
                            openVideoPlayer(trailerTracks, idx);
                          }}
                          className="group relative aspect-video rounded-2xl overflow-hidden border border-white/14 hover:border-sky-400/80 bg-slate-950 text-left shadow-xl transition-all duration-200 cursor-pointer"
                        >
                          {thumbSrc && !thumbBroken ? (
                            <img
                              src={thumbSrc}
                              alt={tr.gameTitle}
                              referrerPolicy="no-referrer"
                              onError={() =>
                                setFailedThumbIds((prev) => ({ ...prev, [`tr-${tr.id}`]: true }))
                              }
                              className="w-full h-full object-cover group-hover:scale-105 transition duration-500"
                              draggable={false}
                            />
                          ) : (
                            <div className="w-full h-full bg-gradient-to-br from-sky-700/45 via-indigo-950 to-slate-950 flex items-center justify-center">
                              <Film className="w-10 h-10 text-sky-300/40" />
                            </div>
                          )}
                          <div className="absolute inset-0 bg-gradient-to-t from-black/92 via-black/25 to-black/25" />

                          {/* Top Source & HD Badges */}
                          <div className="absolute top-2.5 inset-x-2.5 flex items-center justify-between gap-2">
                            <span
                              className={`px-2 py-0.5 rounded-md text-[10px] font-bold uppercase tracking-wider backdrop-blur border ${
                                tr.source === "Upcoming"
                                  ? "bg-violet-500/35 border-violet-400/55 text-violet-100"
                                  : tr.source === "NewRelease"
                                    ? "bg-emerald-500/30 border-emerald-400/50 text-emerald-100"
                                    : "bg-black/70 border-white/18 text-sky-200"
                              }`}
                            >
                              {tr.source === "Upcoming"
                                ? isHu
                                  ? "Közelgő"
                                  : "Upcoming"
                                : tr.source === "NewRelease"
                                  ? isHu
                                    ? "Új játék"
                                    : "New Release"
                                  : isHu
                                    ? "Kiemelt"
                                    : "Featured"}
                            </span>
                            <span className="px-1.5 py-0.5 rounded bg-black/70 border border-white/15 text-[9px] font-extrabold text-white/90">
                              HD
                            </span>
                          </div>

                          {/* Center Play Disc */}
                          <div className="absolute inset-0 flex items-center justify-center">
                            <span className="w-12 h-12 rounded-full bg-white/90 group-hover:bg-sky-400 text-slate-950 group-hover:text-white flex items-center justify-center shadow-[0_8px_30px_rgba(0,0,0,0.7)] group-hover:scale-110 transition">
                              <Play className="w-5 h-5 fill-current ml-0.5" />
                            </span>
                          </div>

                          {/* Bottom Title Scrim */}
                          <div className="absolute inset-x-0 bottom-0 p-3 space-y-0.5">
                            <p className="text-sm font-bold text-white truncate drop-shadow">
                              {tr.gameTitle}
                            </p>
                            <p className="text-[11px] text-white/70 truncate">
                              {tr.trailerTitle}
                            </p>
                          </div>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              {/* 6B. EDITORIAL GAMING & ESPORTS NEWS MAGAZINE (Guaranteed Visuals + Portal Filters!) */}
              <div className="ps5-glass ps5-card-sheen rounded-[24px] p-5 space-y-3.5">
                <div
                  data-spatial-row="true"
                  className="flex items-center justify-between gap-3 flex-wrap"
                >
                  <div className="flex items-center gap-2.5">
                    <Newspaper className="w-5 h-5 text-sky-400" />
                    <h3 className="text-base font-semibold text-white">
                      {t.dashboard.newsTile}
                    </h3>
                  </div>
                  <div className="flex items-center gap-2 flex-wrap">
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        openSettingsCategory("news");
                      }}
                      className="px-3.5 py-1.5 rounded-full bg-sky-500/20 hover:bg-sky-500/35 border border-sky-400/35 text-sky-100 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <SlidersHorizontal className="w-3.5 h-3.5" />
                      <span>{t.settings.newsCustomizeBtn}</span>
                    </button>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        setFailedThumbIds({});
                        void fetchNews();
                      }}
                      className="px-3.5 py-1.5 rounded-full bg-white/10 hover:bg-white/20 text-xs font-medium flex items-center gap-1.5 cursor-pointer"
                    >
                      <RefreshCw className={`w-3.5 h-3.5 ${newsLoading ? "animate-spin" : ""}`} />
                      <span>{t.common.refresh}</span>
                    </button>
                  </div>
                </div>

                {/* Portal Filter Chips */}
                {newsSources.length > 1 && (
                  <div
                    data-spatial-row="true"
                    className="flex items-center gap-2 overflow-x-auto no-scrollbar pb-1"
                  >
                    <button
                      onClick={() => {
                        ps5Audio.playTab();
                        setNewsSourceFilter("all");
                      }}
                      className={`px-3.5 py-1.5 rounded-full text-xs font-semibold shrink-0 transition cursor-pointer ${
                        newsSourceFilter === "all"
                          ? "bg-white text-slate-950"
                          : "bg-white/8 text-white/70 hover:bg-white/16 hover:text-white"
                      }`}
                    >
                      {t.common.all} ({news.length})
                    </button>
                    {newsSources.map((src) => (
                      <button
                        key={src}
                        onClick={() => {
                          ps5Audio.playTab();
                          setNewsSourceFilter(src);
                        }}
                        className={`px-3.5 py-1.5 rounded-full text-xs font-semibold shrink-0 transition cursor-pointer ${
                          newsSourceFilter === src
                            ? "bg-sky-500 text-white"
                            : "bg-white/8 text-white/70 hover:bg-white/16 hover:text-white"
                        }`}
                      >
                        {src}
                      </button>
                    ))}
                  </div>
                )}

                {filteredNews.length === 0 ? (
                  <p className="text-xs text-white/50 py-4">
                    {newsLoading ? t.common.loading : t.dashboard.newsEmpty}
                  </p>
                ) : (
                  <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-4">
                    {filteredNews.slice(0, 12).map((article, idx) => {
                      const isLead = idx === 0 && filteredNews.length >= 4;
                      const imgSrc = article.imageUrl
                        ? resolveAssetUrl(article.imageUrl) || article.imageUrl
                        : null;
                      const imgBroken = Boolean(failedThumbIds[`art-${article.id}`]);
                      const hasValidImg = Boolean(imgSrc && !imgBroken);

                      if (isLead) {
                        return (
                          <button
                            key={article.id}
                            onClick={() => openBrowserWithUrl(article.url)}
                            className="group relative md:col-span-2 min-h-[16rem] rounded-2xl overflow-hidden border border-white/14 hover:border-sky-400/75 text-left flex flex-col justify-end shadow-xl transition cursor-pointer"
                          >
                            {hasValidImg ? (
                              <img
                                src={imgSrc!}
                                alt={article.title}
                                referrerPolicy="no-referrer"
                                onError={() =>
                                  setFailedThumbIds((prev) => ({
                                    ...prev,
                                    [`art-${article.id}`]: true,
                                  }))
                                }
                                className="absolute inset-0 w-full h-full object-cover group-hover:scale-105 transition duration-700"
                                draggable={false}
                              />
                            ) : (
                              <div
                                className={`absolute inset-0 bg-gradient-to-br ${sourceAccent(article.source)} flex items-center justify-center`}
                              >
                                <Newspaper className="w-16 h-16 text-white/15" />
                              </div>
                            )}
                            <div className="absolute inset-0 bg-gradient-to-t from-black/95 via-black/55 to-black/15" />
                            <div className="relative z-10 p-5 space-y-2">
                              <div className="flex items-center gap-2">
                                <span className="px-2.5 py-0.5 rounded-md bg-sky-500/85 text-white text-[10px] font-extrabold uppercase tracking-wider shadow">
                                  {article.source}
                                </span>
                                {article.publishedAt && (
                                  <span className="text-[11px] text-white/70 font-medium">
                                    {article.publishedAt}
                                  </span>
                                )}
                              </div>
                              <p className="text-lg xl:text-xl font-bold text-white leading-snug line-clamp-2 group-hover:text-sky-200 transition drop-shadow">
                                {article.title}
                              </p>
                              {article.summary && (
                                <p className="text-xs text-white/75 line-clamp-2 leading-relaxed max-w-2xl">
                                  {article.summary}
                                </p>
                              )}
                            </div>
                          </button>
                        );
                      }

                      return (
                        <button
                          key={article.id}
                          onClick={() => openBrowserWithUrl(article.url)}
                          className="group rounded-2xl overflow-hidden bg-white/[0.05] hover:bg-white/[0.11] border border-white/12 hover:border-sky-400/60 text-left flex flex-col transition cursor-pointer shadow-lg"
                        >
                          <div className="aspect-[16/9] w-full overflow-hidden bg-slate-950 relative shrink-0">
                            {hasValidImg ? (
                              <img
                                src={imgSrc!}
                                alt={article.title}
                                referrerPolicy="no-referrer"
                                onError={() =>
                                  setFailedThumbIds((prev) => ({
                                    ...prev,
                                    [`art-${article.id}`]: true,
                                  }))
                                }
                                className="w-full h-full object-cover group-hover:scale-105 transition duration-500"
                                draggable={false}
                              />
                            ) : (
                              <div
                                className={`w-full h-full bg-gradient-to-br ${sourceAccent(article.source)} flex flex-col items-center justify-center gap-1.5`}
                              >
                                <Newspaper className="w-8 h-8 text-white/30" />
                                <span className="text-[10px] font-bold uppercase tracking-widest text-white/45">
                                  {article.source}
                                </span>
                              </div>
                            )}
                            <div className="absolute inset-0 bg-gradient-to-t from-black/65 via-transparent to-transparent" />
                            <span className="absolute top-2.5 left-2.5 px-2.5 py-0.5 rounded-md bg-black/75 backdrop-blur border border-white/15 text-[10px] font-bold text-sky-200 uppercase tracking-wider">
                              {article.source}
                            </span>
                            {article.publishedAt && (
                              <span className="absolute bottom-2 right-2.5 text-[10px] font-medium text-white/80 drop-shadow">
                                {article.publishedAt}
                              </span>
                            )}
                          </div>
                          <div className="p-3.5 flex-1 flex flex-col justify-between gap-1.5">
                            <p className="text-sm font-semibold text-white leading-snug line-clamp-2 group-hover:text-sky-200 transition">
                              {article.title}
                            </p>
                            {article.summary && (
                              <p className="text-[11px] text-white/55 line-clamp-2 leading-relaxed">
                                {article.summary}
                              </p>
                            )}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            </motion.div>
          );
        })()}
      </div>
    </motion.div>
  );
};
