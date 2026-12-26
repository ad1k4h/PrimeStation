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
  ExternalLink,
  Fan,
  Flame,
  FolderPlus,
  Gamepad2,
  Gauge,
  HardDrive,
  Heart,
  MemoryStick,
  Network,
  Newspaper,
  Play,
  RefreshCw,
  SlidersHorizontal,
  Thermometer,
  TrendingUp,
  Wifi,
  WifiOff,
  Zap,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { getSmartGreeting } from "../lib/greetings";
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
  const launchGame = usePrimeStore((s) => s.launchGame);
  const scanLibrary = usePrimeStore((s) => s.scanLibrary);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openSettingsCategory = usePrimeStore((s) => s.openSettingsCategory);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const setDonateModalOpen = usePrimeStore((s) => s.setDonateModalOpen);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const pushToast = usePrimeStore((s) => s.pushToast);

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
  const [installingSensor, setInstallingSensor] = useState(false);
  const [storagePage, setStoragePage] = useState(0);
  const [storageHover, setStorageHover] = useState(false);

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

  // Auto-load live gaming news when Dashboard opens or language changes (skipped when suspended in-game)
  useEffect(() => {
    if (!isSuspendedForGame && w.showNews && news.length === 0 && !newsLoading) {
      void fetchNews();
    }
  }, [isSuspendedForGame, w.showNews, news.length, newsLoading, fetchNews]);

  const visibleGames = games.filter((g) => !g.hidden);
  const recentGames = visibleGames.slice(0, 6);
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
      className="flex-1 overflow-y-auto no-scrollbar pb-20 pt-2 px-1 xl:px-2 space-y-4"
    >
      {/* Dashboard Header Bar — Compact, Informative & Zero Wasted Space */}
      <div className="flex items-center justify-between gap-4 flex-wrap">
        <div className="space-y-1">
          <div className="flex items-center gap-2.5 flex-wrap">
            <h2 className="text-2xl xl:text-3xl font-semibold tracking-tight text-white">
              {smartGreeting.headline},{" "}
              <span className="text-sky-300">{settings.userName}</span>
            </h2>
            <span
              className={`inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full border text-xs font-semibold ${smartGreeting.badgeStyle}`}
            >
              <span>{smartGreeting.badgeEmoji}</span>
              <span>{smartGreeting.badgeLabel}</span>
            </span>
          </div>
          <p className="text-xs xl:text-sm text-white/75 font-medium">{smartGreeting.quip}</p>
          <div className="flex items-center gap-2 flex-wrap pt-0.5 text-[11px] tabular-nums">
            <span className="px-2.5 py-0.5 rounded-full bg-white/[0.07] border border-white/10 text-white/75 font-medium">
              PrimeStation v1.0.0
            </span>
            {telemetry && (
              <span className="px-2.5 py-0.5 rounded-full bg-white/[0.07] border border-white/10 text-white/75">
                {t.widgets.uptime}:{" "}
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

        <div className="flex items-center gap-2.5 flex-wrap">
          {/* Quick Live Network Pill */}
          <button
            onClick={() => {
              ps5Audio.playSelect();
              openSettingsCategory("network");
            }}
            className="h-10 px-4 rounded-full bg-white/[0.08] hover:bg-white/[0.16] border border-white/12 text-xs font-semibold text-white/90 flex items-center gap-2 transition cursor-pointer"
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
              setDonateModalOpen(true);
            }}
            className="h-10 px-4 rounded-full bg-white/[0.08] hover:bg-white/[0.16] border border-white/12 text-xs font-semibold text-white/90 flex items-center gap-2 transition cursor-pointer"
          >
            <Heart className="w-3.5 h-3.5 text-rose-400 fill-rose-400" />
            <span>{t.donate.buttonShort}</span>
          </button>

          <button
            onClick={() => {
              ps5Audio.playSelect();
              setEditing((e) => !e);
            }}
            className={`h-10 px-5 rounded-full text-xs font-semibold flex items-center gap-2 transition cursor-pointer ${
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
                  ["showRecentGames", t.dashboard.recentGamesTile],
                  ["showNews", t.dashboard.newsTile],
                ] as const
              ).map(([key, label]) => (
                <button
                  key={key}
                  onClick={() => toggleWidget(key)}
                  className={`px-4 py-2 rounded-full text-xs font-semibold transition cursor-pointer ${
                    w[key]
                      ? "bg-sky-500 text-white shadow"
                      : "bg-white/10 text-white/60 hover:bg-white/18"
                  }`}
                >
                  {w[key] ? "✓ " : "+ "}
                  {label}
                </button>
              ))}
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

      {/* PS5 Welcome Hub Rich Bento Grid */}
      <div className="grid grid-cols-12 gap-4">
        {/* 1. DETAILED HARDWARE THERMALS & GPU (NVIDIA / AMD RADEON / APPLE METAL) TILE */}
        {w.showPerformance && (
          <motion.div
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.28, delay: 0.03 }}
            className="col-span-12 lg:col-span-6 ps5-glass ps5-card-sheen rounded-[24px] p-5 space-y-3.5"
          >
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <div className="flex items-center gap-2.5 min-w-0">
                <Activity className="w-5 h-5 text-sky-400 shrink-0" />
                <h3 className="text-base font-semibold text-white">
                  {t.dashboard.performanceTile}
                </h3>
              </div>
              <div className="flex items-center gap-2">
                <span className="text-[11px] text-white/45 truncate max-w-[170px] hidden xl:inline">
                  {systemInfo?.cpuBrand || "System Telemetry"}
                </span>
                <button
                  onClick={() => {
                    ps5Audio.playSelect();
                    setTelemetryHistoryOpen(true);
                  }}
                  className="px-3 py-1 rounded-full bg-sky-500/20 hover:bg-sky-500 border border-sky-400/35 text-sky-100 hover:text-white text-[11px] font-semibold flex items-center gap-1.5 transition cursor-pointer shrink-0"
                >
                  <TrendingUp className="w-3.5 h-3.5" />
                  <span>{t.dashboard.historyGraphBtn}</span>
                </button>
              </div>
            </div>

            {/* CPU & RAM side-by-side */}
            <div className="grid grid-cols-2 gap-3.5">
              {/* CPU */}
              <div className="rounded-2xl bg-white/[0.05] border border-white/8 p-4 space-y-2">
                <div className="flex items-center justify-between text-xs">
                  <span className="text-white/60 flex items-center gap-1.5 font-medium">
                    <Cpu className="w-3.5 h-3.5 text-sky-400" />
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
                <div className="flex items-baseline justify-between gap-2">
                  <p className="text-2xl font-semibold text-white tabular-nums">
                    {telemetry ? `${Math.round(telemetry.cpuUsagePercent)}%` : "—"}
                  </p>
                  {(telemetry?.cpuBoostClockMhz || telemetry?.cpuClockMhz) && (
                    <span className="text-xs font-bold text-cyan-300 tabular-nums flex items-center gap-1">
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
                {/* Compact Live Per-Core Clock Spectrum + Avg / Boost MHz */}
                {(telemetry?.cpuClockMhz || (telemetry?.cpuCoreClocksMhz && telemetry.cpuCoreClocksMhz.length > 0)) && (
                  <div className="pt-0.5 space-y-1.5">
                    <div className="flex items-center justify-between text-[10px] text-white/55 tabular-nums">
                      <span>
                        {t.dashboard.cpuClockAvg}:{" "}
                        <strong className="text-white/85">
                          {telemetry.cpuClockMhz != null
                            ? `${(telemetry.cpuClockMhz / 1000).toFixed(2)} GHz`
                            : "—"}
                        </strong>
                      </span>
                      {telemetry.cpuBaseClockMhz != null && (
                        <span>
                          {t.dashboard.cpuClockBase}: {(telemetry.cpuBaseClockMhz / 1000).toFixed(2)} GHz
                        </span>
                      )}
                    </div>
                    {telemetry.cpuCoreClocksMhz && telemetry.cpuCoreClocksMhz.length > 0 && (
                      <div
                        className="flex items-end gap-[2px] h-3.5"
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
                          return telemetry.cpuCoreClocksMhz.slice(0, 24).map((mhz, idx) => {
                            const hPct = Math.max(18, Math.min(100, (mhz / peakRef) * 100));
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
                  </div>
                )}
                {telemetry?.cpuTempC == null && telemetry?.cpuSensorHint && (
                  <button
                    onClick={() => void handleActivateCpuSensor()}
                    disabled={installingSensor}
                    className="w-full mt-1 px-2.5 py-1.5 rounded-xl bg-sky-500/20 hover:bg-sky-500 border border-sky-400/40 text-sky-100 hover:text-white text-[11px] font-semibold transition cursor-pointer disabled:opacity-50 truncate"
                  >
                    {installingSensor
                      ? settings.language === "hu"
                        ? "Szenzor telepítése..."
                        : "Installing sensor..."
                      : telemetry.cpuSensorHint === "need_admin"
                        ? settings.language === "hu"
                          ? "Admin mód (CPU °C aktiválás)"
                          : "Admin Mode (Enable CPU °C)"
                        : settings.language === "hu"
                          ? "CPU szenzor telepítése (Ryzen)"
                          : "Install CPU Sensor (Ryzen)"}
                  </button>
                )}
              </div>

              {/* RAM */}
              <div className="rounded-2xl bg-white/[0.05] border border-white/8 p-4 space-y-2">
                <div className="flex items-center justify-between text-xs">
                  <span className="text-white/60 flex items-center gap-1.5 font-medium">
                    <MemoryStick className="w-3.5 h-3.5 text-emerald-400" />
                    RAM
                  </span>
                  <span className="text-emerald-300 font-bold tabular-nums">
                    {telemetry ? `${Math.round(telemetry.ramPercent)}%` : "—"}
                  </span>
                </div>
                <p className="text-xl font-semibold text-white tabular-nums">
                  {telemetry ? `${telemetry.ramUsedGb} / ${telemetry.ramTotalGb} GB` : "—"}
                </p>
                <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-emerald-500 to-teal-300 transition-all duration-500"
                    style={{ width: `${Math.min(100, telemetry?.ramPercent ?? 0)}%` }}
                  />
                </div>
              </div>
            </div>

            {/* Dedicated Rich GPU Card (NVIDIA / AMD Radeon / Intel / Apple Metal) */}
            <div className="rounded-2xl bg-white/[0.055] border border-white/10 p-4 space-y-3">
              <div className="flex items-center justify-between gap-3">
                <div className="flex items-center gap-2 min-w-0">
                  <Flame className={`w-4 h-4 shrink-0 ${gpuStyle.iconColor}`} />
                  <span
                    className={`px-2 py-0.5 rounded-md border text-[10px] font-bold uppercase tracking-wider shrink-0 ${gpuStyle.badgeBg}`}
                  >
                    {gpuStyle.label}
                  </span>
                  <span className="text-xs font-semibold text-white truncate">
                    {telemetry?.gpuName || "Graphics Adapter"}
                  </span>
                </div>

                <div className="flex items-center gap-3 shrink-0 tabular-nums text-xs">
                  {telemetry?.gpuUsagePercent != null && (
                    <span className="font-bold text-white">
                      {Math.round(telemetry.gpuUsagePercent)}%
                    </span>
                  )}
                  <span
                    className={`font-bold flex items-center gap-0.5 ${tempColor(telemetry?.gpuTempC ?? null)}`}
                  >
                    <Thermometer className="w-3.5 h-3.5" />
                    {telemetry?.gpuTempC != null ? `${Math.round(telemetry.gpuTempC)}°C` : "—"}
                  </span>
                </div>
              </div>

              {/* GPU Load or VRAM Progress Bar */}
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

              {/* GPU Metrics Chips: VRAM, Clock MHz, Power W, Fan %, Driver / Metal */}
              <div className="flex flex-wrap items-center gap-2 text-[11px] tabular-nums">
                {telemetry?.gpuVramTotalMb ? (
                  <span className="px-2.5 py-1 rounded-lg bg-black/35 border border-white/10 text-white/85">
                    VRAM{" "}
                    {telemetry.gpuVramUsedMb != null
                      ? `${(telemetry.gpuVramUsedMb / 1024).toFixed(1)} / `
                      : ""}
                    {(telemetry.gpuVramTotalMb / 1024).toFixed(0)} GB
                  </span>
                ) : null}
                {telemetry?.gpuClockMhz != null && (
                  <span className="px-2.5 py-1 rounded-lg bg-black/35 border border-white/10 text-sky-200 flex items-center gap-1">
                    <Gauge className="w-3 h-3" />
                    {telemetry.gpuClockMhz} MHz
                  </span>
                )}
                {telemetry?.gpuPowerW != null && (
                  <span className="px-2.5 py-1 rounded-lg bg-black/35 border border-white/10 text-amber-200 flex items-center gap-1">
                    <Zap className="w-3 h-3" />
                    {telemetry.gpuPowerW.toFixed(0)} W
                  </span>
                )}
                {(telemetry?.gpuFanRpm != null || telemetry?.gpuFanPercent != null) && (
                  <span className="px-2.5 py-1 rounded-lg bg-black/35 border border-white/10 text-cyan-200 flex items-center gap-1">
                    <Fan className="w-3 h-3" />
                    {telemetry.gpuFanRpm != null && telemetry.gpuFanRpm > 0
                      ? `${telemetry.gpuFanRpm} RPM`
                      : telemetry.gpuFanPercent != null
                        ? `${telemetry.gpuFanPercent}%`
                        : "0 RPM"}
                    {telemetry.gpuFanRpm != null &&
                      telemetry.gpuFanRpm > 0 &&
                      telemetry.gpuFanPercent != null && (
                        <span className="text-white/50">({telemetry.gpuFanPercent}%)</span>
                      )}
                  </span>
                )}
                {telemetry?.gpuDriver && (
                  <span className="px-2.5 py-1 rounded-lg bg-black/35 border border-white/10 text-white/60">
                    {telemetry.gpuDriver}
                  </span>
                )}
              </div>
            </div>

            {/* Live Fan Speeds (RPM) Strip */}
            {telemetry?.fans && telemetry.fans.length > 0 && (
              <div className="flex flex-wrap gap-2">
                {telemetry.fans.slice(0, 6).map((f) => (
                  <span
                    key={f.label}
                    className="px-2.5 py-1 rounded-lg bg-cyan-500/10 border border-cyan-400/20 text-[11px] flex items-center gap-1.5 tabular-nums"
                  >
                    <Fan className="w-3 h-3 text-cyan-300 shrink-0" />
                    <span className="text-white/65 truncate max-w-[110px]">{f.label}</span>
                    <span className="font-semibold text-cyan-200">
                      {f.rpm > 0 ? `${f.rpm} RPM` : f.percent != null ? `${f.percent}%` : "0 RPM"}
                    </span>
                  </span>
                ))}
              </div>
            )}

            {/* Live Top CPU & GPU / VRAM Process Activity Strip (click to inspect & close processes!) */}
            {(telemetry?.topCpuProcess || telemetry?.topGpuProcess) && (
              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  setTelemetryHistoryOpen(true);
                }}
                className="w-full rounded-2xl bg-white/[0.045] hover:bg-white/[0.09] border border-white/10 hover:border-sky-400/35 px-3.5 py-2.5 flex items-center justify-between gap-3 flex-wrap text-left transition cursor-pointer"
              >
                <div className="flex items-center gap-2.5 flex-wrap text-[11px] tabular-nums min-w-0">
                  {telemetry.topCpuProcess && (
                    <span
                      className={`px-2.5 py-1 rounded-lg border flex items-center gap-1.5 ${
                        telemetry.topCpuProcess.cpuPercent >= 50
                          ? "bg-rose-500/18 border-rose-400/40 text-rose-200"
                          : "bg-sky-500/12 border-sky-400/25 text-sky-200"
                      }`}
                    >
                      <Cpu className="w-3 h-3 shrink-0" />
                      <span className="font-semibold truncate max-w-[135px]">
                        {telemetry.topCpuProcess.name}
                      </span>
                      <span className="font-bold">
                        {telemetry.topCpuProcess.cpuPercent.toFixed(0)}%
                      </span>
                    </span>
                  )}
                  {telemetry.topGpuProcess && (
                    <span className="px-2.5 py-1 rounded-lg bg-emerald-500/12 border border-emerald-400/25 text-emerald-200 flex items-center gap-1.5">
                      <Flame className="w-3 h-3 shrink-0" />
                      <span className="font-semibold truncate max-w-[135px]">
                        {telemetry.topGpuProcess.name}
                      </span>
                      {telemetry.topGpuProcess.gpuPercent != null && (
                        <span className="font-bold">
                          {telemetry.topGpuProcess.gpuPercent.toFixed(0)}%
                        </span>
                      )}
                      {telemetry.topGpuProcess.vramMb != null && telemetry.topGpuProcess.vramMb > 0 && (
                        <span className="text-white/75">
                          {telemetry.topGpuProcess.vramMb >= 1024
                            ? `${(telemetry.topGpuProcess.vramMb / 1024).toFixed(1)} GB`
                            : `${telemetry.topGpuProcess.vramMb} MB`}
                        </span>
                      )}
                    </span>
                  )}
                </div>
                <span className="text-[11px] font-semibold text-sky-300 shrink-0">
                  {settings.language === "hu" ? "Folyamatok →" : "Processes →"}
                </span>
              </button>
            )}

            {/* Individual Live Thermal Sensors Strip */}
            {telemetry && telemetry.sensors.length > 0 && (
              <div className="flex flex-wrap gap-2">
                {telemetry.sensors.slice(0, 5).map((s) => (
                  <span
                    key={s.label}
                    className="px-2.5 py-1 rounded-lg bg-black/35 border border-white/8 text-[11px] flex items-center gap-1.5"
                  >
                    <span className="text-white/55 truncate max-w-[115px]">{s.label}</span>
                    <span className={`font-semibold tabular-nums ${tempColor(s.tempC)}`}>
                      {Math.round(s.tempC)}°C
                    </span>
                  </span>
                ))}
              </div>
            )}

            {/* Live 1-Hour Thermal Trend Sparkline Preview (click / press X to open full interactive graph!) */}
            <button
              onClick={() => {
                ps5Audio.playSelect();
                setTelemetryHistoryOpen(true);
              }}
              className="w-full rounded-2xl bg-black/30 hover:bg-white/[0.08] border border-white/10 hover:border-sky-400/40 px-4 py-2.5 flex items-center justify-between gap-4 transition cursor-pointer text-left"
            >
              <div className="space-y-0.5 shrink-0">
                <p className="text-[11px] font-semibold text-white/90 flex items-center gap-1.5">
                  <TrendingUp className="w-3.5 h-3.5 text-sky-400" />
                  <span>{t.dashboard.historyTitle}</span>
                </p>
                <p className="text-[10px] text-white/50 flex items-center gap-2.5">
                  <span className="flex items-center gap-1 text-sky-300">
                    <span className="w-2 h-0.5 rounded-full bg-sky-400" />
                    CPU °C
                  </span>
                  <span className="flex items-center gap-1 text-orange-300">
                    <span className="w-2 h-0.5 rounded-full bg-orange-400" />
                    GPU °C
                  </span>
                </p>
              </div>
              <svg viewBox="0 0 220 32" className="w-44 h-8 shrink-0 overflow-visible">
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

        {/* 2. STORAGE & DRIVES TILE (TOP-ALIGNED IMMEDIATELY BELOW HEADER + SMOOTH FADE PAGINATION!) */}
        {w.showStorage && (
          <motion.div
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.28, delay: 0.06 }}
            onMouseEnter={() => setStorageHover(true)}
            onMouseLeave={() => setStorageHover(false)}
            className="col-span-12 md:col-span-6 lg:col-span-3 ps5-glass ps5-card-sheen rounded-[24px] p-5 flex flex-col justify-start gap-3"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 min-w-0">
                <HardDrive className="w-5 h-5 text-amber-300 shrink-0" />
                <h3 className="text-base font-semibold text-white truncate">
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
                      className="w-6 h-6 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                    >
                      <ChevronLeft className="w-3.5 h-3.5" />
                    </button>
                    <span className="text-[10px] font-bold text-amber-200 tabular-nums px-1">
                      {safeStoragePage + 1}/{totalStoragePages}
                    </span>
                    <button
                      onClick={() => {
                        ps5Audio.playMove();
                        setStoragePage((p) => (p + 1) % totalStoragePages);
                      }}
                      aria-label="Next storage page"
                      className="w-6 h-6 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                    >
                      <ChevronRight className="w-3.5 h-3.5" />
                    </button>
                  </>
                )}
                <span className="px-2 py-0.5 rounded-full bg-white/10 text-[10px] font-semibold text-white/80 tabular-nums">
                  {allDrives.length}
                </span>
              </div>
            </div>

            {/* First drive begins IMMEDIATELY below the header; smooth opacity fade when paged */}
            <div className="flex-1 flex flex-col justify-start">
              <AnimatePresence mode="wait">
                <motion.div
                  key={`storage-page-${safeStoragePage}`}
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.24, ease: "easeOut" }}
                  className="space-y-2.5"
                >
                  {pagedDrives.map((drv) => {
                    const used = Math.max(0, drv.totalGb - drv.availableGb);
                    const pct = drv.totalGb > 0 ? (used / drv.totalGb) * 100 : 0;
                    return (
                      <div
                        key={drv.mountPoint}
                        className="rounded-xl bg-white/[0.045] border border-white/8 px-3 py-2 space-y-1.5"
                      >
                        <div className="flex items-center justify-between text-xs gap-2">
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
                </motion.div>
              </AnimatePresence>
            </div>

            {/* Aggregate Total Storage Summary cleanly anchored at bottom */}
            {allDrives.length > 0 && (
              <div className="mt-auto pt-2.5 border-t border-white/10 flex items-center justify-between gap-2 text-[11px] tabular-nums">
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

        {/* 3. DUALSENSE / DUALSHOCK / XBOX CONTROLLER BATTERY TILE (TOP-TO-BOTTOM + ZERO EMPTY VOID!) */}
        {w.showController && (
          <motion.div
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.28, delay: 0.09 }}
            className="col-span-12 md:col-span-6 lg:col-span-3 ps5-glass ps5-card-sheen rounded-[24px] p-5 flex flex-col justify-start gap-3"
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 min-w-0">
                {inputGlyphs === "xbox" ? (
                  <XboxControllerIcon className="w-6 h-5 text-emerald-400 shrink-0" />
                ) : (
                  <DualSenseIcon className="w-6 h-5 text-sky-300 shrink-0" />
                )}
                <h3 className="text-base font-semibold text-white truncate">
                  {t.dashboard.controllerTile}
                </h3>
              </div>
              <span className="px-2 py-0.5 rounded-full bg-white/10 text-[10px] font-semibold text-sky-200 tabular-nums shrink-0">
                {connectedControllers.length}
              </span>
            </div>

            {connectedControllers.length > 0 ? (
              <>
                {/* Connected controllers stacked cleanly TOP-TO-BOTTOM right beneath the header */}
                <div className="flex-1 flex flex-col gap-2.5 justify-start">
                  {connectedControllers.map((ctrl, idx) => {
                    const slotNum = idx + 1;
                    const primaryMode = settings.dualsense.primaryControllerMode ?? "both";
                    const controlsUi =
                      primaryMode === "both" ||
                      (primaryMode === "p1" && slotNum === 1) ||
                      (primaryMode === "p2" &&
                        (connectedControllers.length >= 2 ? slotNum === 2 : slotNum === 1)) ||
                      (primaryMode === "p3" &&
                        (connectedControllers.length >= 3 ? slotNum === 3 : slotNum === 1)) ||
                      (primaryMode === "p4" &&
                        (connectedControllers.length >= 4 ? slotNum === 4 : slotNum === 1));
                    const connLabel =
                      ctrl.connectionType === "wireless_adapter"
                        ? "XBOX ADAPTER"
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
                        className={`p-3 rounded-2xl border space-y-2 transition ${
                          isCrit
                            ? "bg-rose-500/14 border-rose-400/50"
                            : isLow
                              ? "bg-amber-500/12 border-amber-400/40"
                              : controlsUi
                                ? "bg-white/[0.065] border-white/15"
                                : "bg-white/[0.03] border-white/8 opacity-75"
                        }`}
                      >
                        <div className="flex items-center justify-between gap-2">
                          <div className="flex items-center gap-2 min-w-0">
                            <span
                              className="w-2.5 h-2.5 rounded-full shrink-0 shadow"
                              style={{
                                backgroundColor: ctrl.lightbarColor || "#0070d1",
                                boxShadow: `0 0 8px ${ctrl.lightbarColor || "#0070d1"}`,
                              }}
                            />
                            <span
                              className="text-[10px] font-bold shrink-0 px-1.5 py-0.5 rounded bg-white/10 text-white/90"
                              style={{ borderLeft: `2px solid ${ctrl.lightbarColor || "#0070d1"}` }}
                            >
                              P{slotNum}
                            </span>
                            <p className="text-xs font-semibold text-white/95 truncate">
                              {ctrl.name}
                            </p>
                          </div>
                          <div className="flex items-center gap-1 shrink-0">
                            {connectedControllers.length >= 2 && controlsUi && (
                              <span className="px-1.5 py-0.5 rounded-full bg-emerald-500/20 border border-emerald-400/35 text-[9px] font-bold text-emerald-300">
                                UI
                              </span>
                            )}
                            <span
                              className={`px-2 py-0.5 rounded-full text-[9px] font-bold uppercase tracking-wider ${
                                isXboxCtrl
                                  ? "bg-emerald-500/20 text-emerald-200 border border-emerald-400/35"
                                  : "bg-white/10 text-sky-200"
                              }`}
                            >
                              {connLabel}
                            </span>
                          </div>
                        </div>

                        <div className="flex items-center justify-between gap-2">
                          {ctrl.batteryPercent != null ? (
                            <ControllerBatteryBadge
                              percent={ctrl.batteryPercent}
                              charging={ctrl.charging}
                              batteryState={ctrl.batteryState}
                            />
                          ) : (
                            <span className="text-[11px] text-white/50">
                              {isXboxCtrl
                                ? "Xbox Wireless"
                                : ctrl.controllerType === "dualshock4"
                                  ? "DUALSHOCK 4"
                                  : ctrl.controllerType === "dualsense" ||
                                      ctrl.controllerType === "dualsense_edge"
                                    ? "DualSense"
                                    : "Gamepad"}
                            </span>
                          )}
                          <span className="text-[11px] font-medium flex items-center gap-1 shrink-0">
                            {ctrl.charging ? (
                              <>
                                <Zap className="w-3 h-3 text-emerald-400" />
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
                              <span className="text-white/65">{t.dashboard.onBattery}</span>
                            )}
                          </span>
                        </div>
                      </div>
                    );
                  })}
                </div>

                {/* Quick Primary UI Controller Switcher (Both / P1..PN) + Takeover Keystroke Hint */}
                {connectedControllers.length >= 2 && (
                  <div className="space-y-1.5 pt-0.5">
                    <div className="flex items-center justify-between gap-1.5 flex-wrap">
                      <span className="text-[10px] font-semibold text-white/55 uppercase tracking-wider">
                        {settings.language === "hu" ? "Vezérlés:" : "Control:"}
                      </span>
                      <div className="flex items-center gap-1 flex-wrap">
                        {(
                          [
                            ["both", settings.language === "hu" ? "Mind" : "All"],
                            ...connectedControllers.slice(0, 4).map((_, i) => [
                              `p${i + 1}`,
                              `P${i + 1}`,
                            ]),
                          ] as Array<["both" | "p1" | "p2" | "p3" | "p4", string]>
                        ).map(([mode, label]) => {
                          const active =
                            (settings.dualsense.primaryControllerMode ?? "both") === mode;
                          return (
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
                              className={`px-2 py-0.5 rounded-full text-[10px] font-bold transition cursor-pointer ${
                                active
                                  ? "bg-white text-slate-950"
                                  : "bg-white/10 text-white/70 hover:bg-white/20"
                              }`}
                            >
                              {label}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                    <p className="text-[10px] text-white/45 leading-snug">
                      {settings.language === "hu"
                        ? `Átvétel: D-Pad Fel + ${inputGlyphs === "xbox" ? "LT + RT" : "L2 + R2"} (3 mp)`
                        : `Takeover: D-Pad Up + ${inputGlyphs === "xbox" ? "LT + RT" : "L2 + R2"} (3s)`}
                    </p>
                  </div>
                )}

                {/* Informative Input Status Card when 1 controller is connected (eliminates empty middle void!) */}
                {connectedControllers.length === 1 && (
                  <div className="rounded-2xl bg-white/[0.04] border border-white/8 p-3 space-y-2 text-[11px]">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-white/50">
                        {settings.language === "hu" ? "Gombkiosztás" : "Button Prompts"}
                      </span>
                      <span className="font-semibold text-white">
                        {inputGlyphs === "xbox" ? "Xbox (A/B/X/Y)" : "PlayStation (✕/○/□/△)"}
                      </span>
                    </div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-white/50">
                        {settings.language === "hu" ? "Bemenet-átfordítás" : "Input Translation"}
                      </span>
                      <span
                        className={`font-semibold ${
                          settings.dualsense.inputTranslationEnabled
                            ? "text-emerald-300"
                            : "text-white/45"
                        }`}
                      >
                        {settings.dualsense.inputTranslationEnabled
                          ? settings.language === "hu"
                            ? "Aktív (ViGEmBus)"
                            : "Active (ViGEmBus)"
                          : settings.language === "hu"
                            ? "Kikapcsolva"
                            : "Off"}
                      </span>
                    </div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-white/50">
                        {settings.language === "hu" ? "Haptika & R2/L2" : "Haptics & Triggers"}
                      </span>
                      <span className="font-semibold text-sky-200">
                        {settings.dualsense.hapticsEnabled
                          ? settings.language === "hu"
                            ? "Bekapcsolva"
                            : "Enabled"
                          : settings.language === "hu"
                            ? "Kikapcsolva"
                            : "Off"}
                      </span>
                    </div>
                  </div>
                )}

                {/* Action bar neatly pinned at the bottom */}
                <div className="flex items-center justify-between gap-2 mt-auto pt-2 border-t border-white/10">
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      openSettingsCategory("bluetooth");
                    }}
                    className="px-3 py-1.5 rounded-full bg-white/10 hover:bg-white/20 text-[11px] font-semibold text-sky-200 transition cursor-pointer"
                  >
                    Bluetooth
                  </button>
                  <button
                    onClick={() => {
                      ps5Audio.playLaunch();
                      if (isTauriRuntime()) void api.triggerDualSenseHaptic(140, 120, 200);
                    }}
                    className="px-3.5 py-1.5 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-[11px] font-semibold transition cursor-pointer"
                  >
                    {t.dashboard.testHaptics}
                  </button>
                </div>
              </>
            ) : (
              <div className="flex-1 flex flex-col justify-start items-center text-center pt-4 gap-2.5">
                <Gamepad2 className="w-9 h-9 text-white/25" />
                <p className="text-xs text-white/55">
                  {t.dashboard.connectControllerHint}
                </p>
                <button
                  onClick={() => {
                    ps5Audio.playSelect();
                    openSettingsCategory("bluetooth");
                  }}
                  className="px-3.5 py-1.5 rounded-full bg-sky-500/25 hover:bg-sky-500/40 border border-sky-400/35 text-sky-100 text-[11px] font-semibold cursor-pointer"
                >
                  {t.settings.bluetoothPairNew}
                </button>
              </div>
            )}
          </motion.div>
        )}

        {/* 4. PRIMETORRENT LIVE ACTIVITY TILE (DOWNLOADING + SEEDING + UPLOAD SPEED!) */}
        {w.showTorrents && (() => {
          const isHu = settings.language === "hu";
          const downloadingList = transmission.torrents.filter(
            (x) => x.status === 2 || x.status === 3 || x.status === 4,
          );
          const seedingList = transmission.torrents.filter(
            (x) => x.status === 5 || x.status === 6,
          );
          // Show active downloads AND active seeded torrents together (up to 4 rows) so seeded
          // torrents and their live upload speeds are ALWAYS visible on the Dashboard widget!
          const prioritized = [
            ...downloadingList,
            ...seedingList,
            ...transmission.torrents.filter((x) => x.status === 0),
          ].slice(0, 4);

          return (
            <motion.div
              initial={{ opacity: 0, y: 12 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.28, delay: 0.12 }}
              className="col-span-12 lg:col-span-5 ps5-glass ps5-card-sheen rounded-[24px] p-5 flex flex-col justify-start gap-3"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2.5 min-w-0">
                  <Download className="w-5 h-5 text-rose-400 shrink-0" />
                  <div className="min-w-0">
                    <h3 className="text-base font-semibold text-white">PrimeTorrent</h3>
                    <p className="text-[10px] font-mono text-sky-300/85 truncate">
                      Port {transmission.listenPort || 6881} • ↓ {downloadingList.length}{" "}
                      {isHu ? "letöltés" : "dl"} • ↑ {seedingList.length}{" "}
                      {isHu ? "seedelve" : "seeding"}
                    </p>
                  </div>
                </div>
                <button
                  onClick={() => {
                    ps5Audio.playSelect();
                    setActiveScreen("torrents");
                  }}
                  className="px-3.5 py-1.5 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-xs font-semibold transition cursor-pointer shrink-0"
                >
                  {t.common.open}
                </button>
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div className="rounded-2xl bg-white/[0.05] border border-white/8 p-3.5 flex items-center justify-between">
                  <div>
                    <p className="text-[11px] text-white/55">{t.torrents.downloadSpeed}</p>
                    <p className="text-lg font-semibold text-sky-300 tabular-nums">
                      {formatSpeed(transmission.downloadSpeed)}
                    </p>
                  </div>
                  <ArrowDown className="w-5 h-5 text-sky-400/70" />
                </div>
                <div
                  className={`rounded-2xl p-3.5 flex items-center justify-between border transition ${
                    seedingList.length > 0 || transmission.uploadSpeed > 0
                      ? "bg-emerald-500/12 border-emerald-400/35"
                      : "bg-white/[0.05] border-white/8"
                  }`}
                >
                  <div>
                    <p className="text-[11px] text-white/60">
                      {t.torrents.uploadSpeed}
                      {seedingList.length > 0 ? ` (${seedingList.length})` : ""}
                    </p>
                    <p className="text-lg font-semibold text-emerald-300 tabular-nums">
                      {formatSpeed(transmission.uploadSpeed)}
                    </p>
                  </div>
                  <ArrowUp className="w-5 h-5 text-emerald-400/85" />
                </div>
              </div>

              {prioritized.length > 0 ? (
                <div className="space-y-2.5">
                  {prioritized.map((item) => {
                    const pct = Math.round(item.percentDone * 100);
                    const isSeeding = item.status === 5 || item.status === 6;
                    const isPaused = item.status === 0;
                    return (
                      <div key={item.id} className="space-y-1">
                        <div className="flex items-center justify-between gap-2 text-xs">
                          <div className="flex items-center gap-1.5 min-w-0">
                            <span
                              className={`px-1.5 py-0.5 rounded text-[9px] font-bold uppercase shrink-0 ${
                                isSeeding
                                  ? "bg-emerald-500/20 text-emerald-300 border border-emerald-400/35"
                                  : isPaused
                                    ? "bg-amber-500/20 text-amber-200 border border-amber-400/30"
                                    : "bg-sky-500/20 text-sky-200 border border-sky-400/35"
                              }`}
                            >
                              {isSeeding
                                ? "SEED"
                                : isPaused
                                  ? isHu
                                    ? "SZÜNET"
                                    : "PAUSED"
                                  : `${pct}%`}
                            </span>
                            <span className="text-white/85 truncate">{item.name}</span>
                          </div>
                          <span className="text-[11px] font-semibold tabular-nums shrink-0 flex items-center gap-1.5">
                            {isSeeding ? (
                              <span className="text-emerald-300">
                                ↑ {formatSpeed(item.rateUpload)}
                              </span>
                            ) : (
                              <>
                                <span className="text-sky-300">
                                  ↓ {formatSpeed(item.rateDownload)}
                                </span>
                                {item.rateUpload > 0 && (
                                  <span className="text-emerald-300/90">
                                    ↑ {formatSpeed(item.rateUpload)}
                                  </span>
                                )}
                              </>
                            )}
                          </span>
                        </div>
                        <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                          <div
                            className={`h-full rounded-full ${
                              isSeeding
                                ? "bg-emerald-400"
                                : isPaused
                                  ? "bg-amber-400/65"
                                  : "bg-sky-400"
                            }`}
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              ) : (
                <p className="text-xs text-white/50 truncate font-mono mt-auto pt-2 border-t border-white/10">
                  {t.torrents.downloadDir}:{" "}
                  {transmission.downloadDir || settings.transmission.downloadDir}
                </p>
              )}
            </motion.div>
          );
        })()}

        {/* 5. QUICK RESUME / RECENT GAMES TILE */}
        {w.showRecentGames && (
          <motion.div
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.28, delay: 0.15 }}
            className="col-span-12 lg:col-span-7 ps5-glass ps5-card-sheen rounded-[24px] p-5 flex flex-col justify-start gap-3.5"
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2.5">
                <Gamepad2 className="w-5 h-5 text-sky-400" />
                <h3 className="text-base font-semibold text-white">
                  {t.dashboard.recentGamesTile}
                </h3>
              </div>
              <div className="flex items-center gap-2">
                <button
                  onClick={() => void scanLibrary()}
                  className="px-3.5 py-1.5 rounded-full bg-white/10 hover:bg-white/20 text-xs font-medium flex items-center gap-1.5 cursor-pointer"
                >
                  <RefreshCw className={`w-3.5 h-3.5 ${isScanning ? "animate-spin" : ""}`} />
                  <span>{t.home.scanNow}</span>
                </button>
                <button
                  onClick={onOpenExePicker}
                  className="px-3.5 py-1.5 rounded-full bg-sky-500/25 hover:bg-sky-500/35 border border-sky-400/35 text-sky-100 text-xs font-medium flex items-center gap-1.5 cursor-pointer"
                >
                  <FolderPlus className="w-3.5 h-3.5" />
                  <span>+ .exe</span>
                </button>
              </div>
            </div>

            {recentGames.length === 0 ? (
              <div className="flex-1 flex flex-col items-center justify-center py-6 text-center gap-2">
                <p className="text-sm text-white/75 font-medium">{t.dashboard.noGamesYet}</p>
                <p className="text-xs text-white/50 max-w-md">{t.dashboard.noGamesHint}</p>
              </div>
            ) : (
              <div className="grid grid-cols-3 sm:grid-cols-4 xl:grid-cols-6 gap-2.5">
                {recentGames.map((g) => {
                  const cover = resolveAssetUrl(g.coverPath) || resolveAssetUrl(g.heroPath);
                  return (
                    <button
                      key={g.id}
                      onClick={() => void launchGame(g.id)}
                      className="group relative aspect-[3/4] rounded-2xl overflow-hidden border border-white/14 hover:border-white/75 hover:scale-[1.03] transition cursor-pointer text-left shadow-lg"
                      style={{
                        background: `linear-gradient(145deg, ${g.accentColor}88, #080d1a)`,
                      }}
                    >
                      {cover ? (
                        <img
                          src={cover}
                          alt={g.title}
                          className="w-full h-full object-cover"
                          draggable={false}
                        />
                      ) : (
                        <div className="w-full h-full flex items-center justify-center p-2 text-center">
                          <span className="text-xs font-semibold text-white">{g.title}</span>
                        </div>
                      )}
                      <span className="pointer-events-none absolute inset-0 rounded-[inherit] ring-1 ring-inset ring-white/18 bg-gradient-to-b from-white/12 via-transparent to-black/85" />
                      <div className="absolute inset-x-0 bottom-0 p-2 flex flex-col gap-0.5">
                        <span className="text-[11px] font-semibold text-white line-clamp-1">
                          {g.title}
                        </span>
                        {g.playtimeMinutes > 0 && (
                          <span className="text-[9px] text-sky-200/85 font-medium tabular-nums">
                            {formatDurationMinutes(g.playtimeMinutes, settings.language)}
                          </span>
                        )}
                      </div>
                      <div className="absolute inset-0 bg-black/30 opacity-0 group-hover:opacity-100 flex items-center justify-center transition">
                        <span className="w-9 h-9 rounded-full bg-white text-slate-950 flex items-center justify-center shadow-lg">
                          <Play className="w-4 h-4 fill-current ml-0.5" />
                        </span>
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </motion.div>
        )}

        {/* 6. LIVE GAMER & ESPORTS NEWS HUB TILE (Esport1, PC Guru, GameStar, IGN, PC Gamer, Custom RSS) */}
        {w.showNews && (
          <motion.div
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.28, delay: 0.18 }}
            className="col-span-12 ps5-glass rounded-[24px] p-5 space-y-3.5"
          >
            <div className="flex items-center justify-between gap-3 flex-wrap">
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
                    void fetchNews();
                  }}
                  className="px-3.5 py-1.5 rounded-full bg-white/10 hover:bg-white/20 text-xs font-medium flex items-center gap-1.5 cursor-pointer"
                >
                  <RefreshCw className={`w-3.5 h-3.5 ${newsLoading ? "animate-spin" : ""}`} />
                  <span>{t.common.refresh}</span>
                </button>
              </div>
            </div>

            {/* Interactive Portal Filter Chips (All / Esport1 / PC Guru / GameStar / IGN / etc.) */}
            {newsSources.length > 1 && (
              <div className="flex items-center gap-2 overflow-x-auto no-scrollbar pb-1">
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
                {filteredNews.slice(0, 12).map((article, idx) => (
                  <button
                    key={article.id}
                    onClick={() => openBrowserWithUrl(article.url)}
                    className={`group rounded-2xl overflow-hidden bg-white/[0.05] hover:bg-white/[0.11] border border-white/10 hover:border-sky-400/50 text-left flex flex-col transition cursor-pointer ${
                      idx === 0 && filteredNews.length >= 4 ? "md:col-span-2" : ""
                    }`}
                  >
                    {article.imageUrl ? (
                      <div
                        className={`${
                          idx === 0 && filteredNews.length >= 4 ? "h-48" : "h-32"
                        } w-full overflow-hidden bg-black/40 relative`}
                      >
                        <img
                          src={resolveAssetUrl(article.imageUrl) || article.imageUrl}
                          alt={article.title}
                          className="w-full h-full object-cover group-hover:scale-105 transition duration-500"
                          draggable={false}
                        />
                        <span className="absolute top-2.5 left-2.5 px-2.5 py-0.5 rounded-md bg-black/75 backdrop-blur border border-white/15 text-[10px] font-bold text-sky-200 uppercase tracking-wider">
                          {article.source}
                        </span>
                      </div>
                    ) : (
                      <div className="px-4 pt-3.5 flex items-center justify-between">
                        <span className="px-2.5 py-0.5 rounded-md bg-sky-500/20 text-[10px] font-bold text-sky-200 uppercase tracking-wider">
                          {article.source}
                        </span>
                        <ExternalLink className="w-3.5 h-3.5 text-white/35" />
                      </div>
                    )}
                    <div className="p-4 flex-1 flex flex-col justify-between gap-2">
                      <p
                        className={`${
                          idx === 0 && filteredNews.length >= 4 ? "text-base" : "text-sm"
                        } font-semibold text-white leading-snug line-clamp-2 group-hover:text-sky-200 transition`}
                      >
                        {article.title}
                      </p>
                      {article.summary && (
                        <p className="text-[11px] text-white/55 line-clamp-2 leading-relaxed">
                          {article.summary}
                        </p>
                      )}
                      {article.publishedAt && (
                        <p className="text-[10px] text-white/40 pt-1">{article.publishedAt}</p>
                      )}
                    </div>
                  </button>
                ))}
              </div>
            )}
          </motion.div>
        )}
      </div>
    </motion.div>
  );
};
