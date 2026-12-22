import React, { useEffect, useState } from "react";
import { motion } from "framer-motion";
import {
  Activity,
  ArrowDown,
  ArrowUp,
  Cpu,
  Download,
  ExternalLink,
  Flame,
  FolderPlus,
  Gamepad2,
  HardDrive,
  Heart,
  MemoryStick,
  Newspaper,
  Play,
  RefreshCw,
  SlidersHorizontal,
  Thermometer,
  Zap,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { DualSenseIcon } from "./PS5Icons";
import { ControllerBatteryBadge, formatSpeed } from "./TopBar";

function tempColor(c: number | null): string {
  if (c === null) return "text-white/55";
  if (c >= 82) return "text-rose-400";
  if (c >= 68) return "text-amber-300";
  return "text-emerald-300";
}

function formatUptime(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  return h > 0 ? `${h}h ${m}m` : `${m}m`;
}

export const DashboardHub: React.FC<{
  onOpenExePicker: () => void;
}> = ({ onOpenExePicker }) => {
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const controller = usePrimeStore((s) => s.controller);
  const transmission = usePrimeStore((s) => s.transmission);
  const games = usePrimeStore((s) => s.games);
  const news = usePrimeStore((s) => s.news);
  const newsLoading = usePrimeStore((s) => s.newsLoading);
  const fetchNews = usePrimeStore((s) => s.fetchNews);
  const launchGame = usePrimeStore((s) => s.launchGame);
  const scanLibrary = usePrimeStore((s) => s.scanLibrary);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const setDonateModalOpen = usePrimeStore((s) => s.setDonateModalOpen);

  const t = getTranslations(settings.language);
  const w = settings.widgets;
  const [editing, setEditing] = useState(false);

  // Auto-load live gaming news when Dashboard opens or language changes
  useEffect(() => {
    if (w.showNews && news.length === 0 && !newsLoading) {
      void fetchNews();
    }
  }, [w.showNews, news.length, newsLoading, fetchNews]);

  const visibleGames = games.filter((g) => !g.hidden);
  const recentGames = visibleGames.slice(0, 5);

  const greeting = (() => {
    const hr = new Date().getHours();
    if (settings.language === "hu") {
      if (hr < 12) return "Jó reggelt";
      if (hr < 18) return "Szép napot";
      return "Jó estét";
    }
    if (hr < 12) return "Good morning";
    if (hr < 18) return "Good afternoon";
    return "Good evening";
  })();

  const toggleWidget = (key: keyof typeof w) => {
    ps5Audio.playSelect();
    void updateSettings({
      widgets: { ...w, [key]: !w[key] },
    });
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: 16 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: -12 }}
      transition={{ duration: 0.32 }}
      className="flex-1 overflow-y-auto no-scrollbar pb-16 pt-2 space-y-5"
    >
      {/* Dashboard Header Bar */}
      <div className="flex items-center justify-between gap-4">
        <div>
          <h2 className="text-3xl font-semibold tracking-tight text-white">
            {greeting}, <span className="text-sky-300">{settings.userName}</span>
          </h2>
          <p className="text-xs text-white/55 mt-1 flex items-center gap-3">
            <span>PrimeStation v1.0.0</span>
            {telemetry && (
              <span>
                • {t.widgets.uptime}: {formatUptime(telemetry.uptimeSeconds)}
              </span>
            )}
            <span>• {visibleGames.length} {t.library.installedCount}</span>
          </p>
        </div>

        <div className="flex items-center gap-2.5">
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
          initial={{ opacity: 0, height: 0 }}
          animate={{ opacity: 1, height: "auto" }}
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
        {/* 1. DETAILED HARDWARE THERMALS & PERFORMANCE TILE */}
        {w.showPerformance && (
          <div className="col-span-12 lg:col-span-6 ps5-glass rounded-[28px] p-6 space-y-5">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2.5">
                <Activity className="w-5 h-5 text-sky-400" />
                <h3 className="text-base font-semibold text-white">
                  {t.dashboard.performanceTile}
                </h3>
              </div>
              <span className="text-[11px] text-white/50 truncate max-w-[260px]">
                {systemInfo?.cpuBrand || "System Telemetry"}
              </span>
            </div>

            <div className="grid grid-cols-3 gap-3.5">
              {/* CPU */}
              <div className="rounded-2xl bg-white/[0.05] border border-white/8 p-4 space-y-2">
                <div className="flex items-center justify-between text-xs">
                  <span className="text-white/60 flex items-center gap-1.5 font-medium">
                    <Cpu className="w-3.5 h-3.5 text-sky-400" />
                    CPU
                  </span>
                  <span className={`font-bold tabular-nums flex items-center gap-0.5 ${tempColor(telemetry?.cpuTempC ?? null)}`}>
                    <Thermometer className="w-3 h-3" />
                    {telemetry?.cpuTempC != null ? `${Math.round(telemetry.cpuTempC)}°C` : "—"}
                  </span>
                </div>
                <p className="text-2xl font-semibold text-white tabular-nums">
                  {telemetry ? `${Math.round(telemetry.cpuUsagePercent)}%` : "—"}
                </p>
                <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                  <div
                    className="h-full rounded-full bg-sky-400 transition-all duration-500"
                    style={{ width: `${Math.min(100, telemetry?.cpuUsagePercent ?? 0)}%` }}
                  />
                </div>
              </div>

              {/* GPU */}
              <div className="rounded-2xl bg-white/[0.05] border border-white/8 p-4 space-y-2">
                <div className="flex items-center justify-between text-xs">
                  <span className="text-white/60 flex items-center gap-1.5 font-medium">
                    <Flame className="w-3.5 h-3.5 text-violet-400" />
                    GPU
                  </span>
                  <span className={`font-bold tabular-nums flex items-center gap-0.5 ${tempColor(telemetry?.gpuTempC ?? null)}`}>
                    <Thermometer className="w-3 h-3" />
                    {telemetry?.gpuTempC != null ? `${Math.round(telemetry.gpuTempC)}°C` : "—"}
                  </span>
                </div>
                <p className="text-2xl font-semibold text-white tabular-nums">
                  {telemetry?.gpuUsagePercent != null
                    ? `${Math.round(telemetry.gpuUsagePercent)}%`
                    : telemetry?.gpuTempC != null
                      ? `${Math.round(telemetry.gpuTempC)}°C`
                      : "Active"}
                </p>
                <p className="text-[10px] text-white/50 truncate tabular-nums">
                  {telemetry?.gpuVramTotalMb
                    ? `VRAM ${((telemetry.gpuVramUsedMb ?? 0) / 1024).toFixed(1)} / ${(telemetry.gpuVramTotalMb / 1024).toFixed(0)} GB`
                    : telemetry?.gpuName || "Integrated / System GPU"}
                </p>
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
                  {telemetry ? `${telemetry.ramUsedGb} GB` : "—"}
                </p>
                <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                  <div
                    className="h-full rounded-full bg-emerald-400 transition-all duration-500"
                    style={{ width: `${Math.min(100, telemetry?.ramPercent ?? 0)}%` }}
                  />
                </div>
                <p className="text-[10px] text-white/45 tabular-nums">
                  / {telemetry?.ramTotalGb ?? 0} GB
                </p>
              </div>
            </div>

            {/* Individual Live Thermal Sensors Strip */}
            {telemetry && telemetry.sensors.length > 0 && (
              <div className="flex flex-wrap gap-2 pt-1">
                {telemetry.sensors.slice(0, 6).map((s) => (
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
          </div>
        )}

        {/* 2. STORAGE & DRIVES TILE */}
        {w.showStorage && (
          <div className="col-span-12 md:col-span-6 lg:col-span-3 ps5-glass rounded-[28px] p-6 flex flex-col justify-between space-y-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <HardDrive className="w-5 h-5 text-amber-300" />
                <h3 className="text-base font-semibold text-white">
                  {t.dashboard.storageTile}
                </h3>
              </div>
              <span className="text-xs text-white/55">{systemInfo?.drives.length ?? 0}</span>
            </div>

            <div className="space-y-3 flex-1">
              {(systemInfo?.drives ?? []).slice(0, 3).map((drv) => {
                const used = Math.max(0, drv.totalGb - drv.availableGb);
                const pct = drv.totalGb > 0 ? (used / drv.totalGb) * 100 : 0;
                return (
                  <div key={drv.mountPoint} className="space-y-1.5">
                    <div className="flex items-center justify-between text-xs">
                      <span className="font-medium text-white/90 truncate max-w-[125px]">
                        {drv.name}
                      </span>
                      <span className="text-sky-300 font-semibold tabular-nums">
                        {drv.availableGb} GB {t.widgets.free}
                      </span>
                    </div>
                    <div className="h-2 rounded-full bg-white/10 overflow-hidden">
                      <div
                        className={`h-full rounded-full transition-all ${
                          pct > 88 ? "bg-rose-400" : pct > 72 ? "bg-amber-300" : "bg-sky-400"
                        }`}
                        style={{ width: `${Math.min(100, pct)}%` }}
                      />
                    </div>
                    <p className="text-[10px] text-white/45 tabular-nums">
                      {used.toFixed(0)} / {drv.totalGb.toFixed(0)} GB ({drv.mountPoint})
                    </p>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* 3. DUALSENSE / DUALSHOCK CONTROLLER BATTERY TILE */}
        {w.showController && (
          <div className="col-span-12 md:col-span-6 lg:col-span-3 ps5-glass rounded-[28px] p-6 flex flex-col justify-between space-y-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2">
                <DualSenseIcon className="w-6 h-5 text-sky-300" />
                <h3 className="text-base font-semibold text-white">
                  {t.dashboard.controllerTile}
                </h3>
              </div>
              {controller.connected && (
                <span className="px-2 py-0.5 rounded-full bg-white/10 text-[10px] font-semibold uppercase tracking-wider text-sky-200">
                  {controller.connectionType}
                </span>
              )}
            </div>

            {controller.connected ? (
              <div className="space-y-3">
                <p className="text-sm font-medium text-white/90 leading-snug">
                  {controller.name}
                </p>

                <div className="p-3.5 rounded-2xl bg-white/[0.06] border border-white/10 flex items-center justify-between">
                  <ControllerBatteryBadge
                    percent={controller.batteryPercent}
                    charging={controller.charging}
                    batteryState={controller.batteryState}
                  />
                  <span className="text-xs font-medium text-white/70 flex items-center gap-1">
                    {controller.charging ? (
                      <>
                        <Zap className="w-3.5 h-3.5 text-emerald-400" />
                        <span className="text-emerald-300">
                          {controller.batteryState === "full"
                            ? t.dashboard.batteryFull
                            : t.controlCenter.charging}
                        </span>
                      </>
                    ) : (
                      <span>{t.dashboard.onBattery}</span>
                    )}
                  </span>
                </div>

                <div className="flex items-center justify-between gap-3">
                  <div className="flex items-center gap-2 text-xs text-white/60">
                    <span
                      className="w-4 h-4 rounded-full ring-2 ring-white/30"
                      style={{ backgroundColor: controller.lightbarColor || "#0070d1" }}
                    />
                    <span>Lightbar</span>
                  </div>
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
              </div>
            ) : (
              <div className="flex-1 flex flex-col justify-center items-center text-center py-3 gap-2">
                <Gamepad2 className="w-9 h-9 text-white/25" />
                <p className="text-xs text-white/55">
                  {t.dashboard.connectControllerHint}
                </p>
              </div>
            )}
          </div>
        )}

        {/* 4. PRIMETORRENT LIVE ACTIVITY TILE */}
        {w.showTorrents && (
          <div className="col-span-12 lg:col-span-5 ps5-glass rounded-[28px] p-6 flex flex-col justify-between space-y-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2.5">
                <Download className="w-5 h-5 text-rose-400" />
                <div>
                  <h3 className="text-base font-semibold text-white">PrimeTorrent</h3>
                  <p className="text-[10px] font-mono text-sky-300/85">
                    {transmission.peerIdentity || "-PS1000- (PrimeStation 1.0.0)"} • Port {transmission.listenPort || 6881}
                  </p>
                </div>
              </div>
              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  setActiveScreen("torrents");
                }}
                className="px-3.5 py-1.5 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-xs font-semibold transition cursor-pointer"
              >
                {t.common.open}
              </button>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="rounded-2xl bg-white/[0.05] p-3.5 flex items-center justify-between">
                <div>
                  <p className="text-[11px] text-white/55">{t.torrents.downloadSpeed}</p>
                  <p className="text-lg font-semibold text-sky-300 tabular-nums">
                    {formatSpeed(transmission.downloadSpeed)}
                  </p>
                </div>
                <ArrowDown className="w-5 h-5 text-sky-400/70" />
              </div>
              <div className="rounded-2xl bg-white/[0.05] p-3.5 flex items-center justify-between">
                <div>
                  <p className="text-[11px] text-white/55">{t.torrents.uploadSpeed}</p>
                  <p className="text-lg font-semibold text-emerald-300 tabular-nums">
                    {formatSpeed(transmission.uploadSpeed)}
                  </p>
                </div>
                <ArrowUp className="w-5 h-5 text-emerald-400/70" />
              </div>
            </div>

            {transmission.torrents.length > 0 ? (
              <div className="space-y-2">
                {transmission.torrents.slice(0, 2).map((item) => {
                  const pct = Math.round(item.percentDone * 100);
                  return (
                    <div key={item.id} className="space-y-1">
                      <div className="flex justify-between text-xs">
                        <span className="text-white/85 truncate pr-2">{item.name}</span>
                        <span className="text-sky-300 font-semibold tabular-nums shrink-0">
                          {pct}%
                        </span>
                      </div>
                      <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                        <div
                          className="h-full rounded-full bg-sky-400"
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <p className="text-xs text-white/50 truncate font-mono">
                {t.torrents.downloadDir}: {transmission.downloadDir || settings.transmission.downloadDir}
              </p>
            )}
          </div>
        )}

        {/* 5. QUICK RESUME / RECENT GAMES TILE */}
        {w.showRecentGames && (
          <div className="col-span-12 lg:col-span-7 ps5-glass rounded-[28px] p-6 flex flex-col justify-between space-y-4">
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
              <div className="grid grid-cols-5 gap-3">
                {recentGames.map((g) => {
                  const cover = resolveAssetUrl(g.coverPath) || resolveAssetUrl(g.heroPath);
                  return (
                    <button
                      key={g.id}
                      onClick={() => void launchGame(g.id)}
                      className="group relative aspect-[3/4] rounded-2xl overflow-hidden border border-white/12 hover:border-white/60 hover:scale-[1.04] transition cursor-pointer text-left"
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
                      <div className="absolute inset-0 bg-gradient-to-t from-black/90 via-transparent to-transparent flex flex-col justify-end p-2.5">
                        <span className="text-[11px] font-semibold text-white line-clamp-1">
                          {g.title}
                        </span>
                      </div>
                      <div className="absolute inset-0 bg-black/35 opacity-0 group-hover:opacity-100 flex items-center justify-center transition">
                        <span className="w-9 h-9 rounded-full bg-white text-slate-950 flex items-center justify-center shadow-lg">
                          <Play className="w-4 h-4 fill-current ml-0.5" />
                        </span>
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        )}

        {/* 6. LIVE GAMING NEWS FEED TILE */}
        {w.showNews && (
          <div className="col-span-12 ps5-glass rounded-[28px] p-6 space-y-4">
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2.5">
                <Newspaper className="w-5 h-5 text-sky-400" />
                <h3 className="text-base font-semibold text-white">
                  {t.dashboard.newsTile}
                </h3>
              </div>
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

            {news.length === 0 ? (
              <p className="text-xs text-white/50 py-4">
                {newsLoading ? t.common.loading : t.dashboard.newsEmpty}
              </p>
            ) : (
              <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-4">
                {news.slice(0, 8).map((article) => (
                  <button
                    key={article.id}
                    onClick={() => openBrowserWithUrl(article.url)}
                    className="group rounded-2xl overflow-hidden bg-white/[0.05] hover:bg-white/[0.11] border border-white/10 hover:border-sky-400/50 text-left flex flex-col transition cursor-pointer"
                  >
                    {article.imageUrl ? (
                      <div className="h-32 w-full overflow-hidden bg-black/40 relative">
                        <img
                          src={article.imageUrl}
                          alt={article.title}
                          className="w-full h-full object-cover group-hover:scale-105 transition duration-500"
                          draggable={false}
                        />
                        <span className="absolute top-2 left-2 px-2 py-0.5 rounded-md bg-black/70 backdrop-blur text-[10px] font-semibold text-sky-200">
                          {article.source}
                        </span>
                      </div>
                    ) : (
                      <div className="px-4 pt-3.5 flex items-center justify-between">
                        <span className="px-2 py-0.5 rounded-md bg-sky-500/20 text-[10px] font-semibold text-sky-200">
                          {article.source}
                        </span>
                        <ExternalLink className="w-3.5 h-3.5 text-white/35" />
                      </div>
                    )}
                    <div className="p-4 flex-1 flex flex-col justify-between gap-2">
                      <p className="text-sm font-semibold text-white leading-snug line-clamp-2 group-hover:text-sky-200 transition">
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
          </div>
        )}
      </div>
    </motion.div>
  );
};
