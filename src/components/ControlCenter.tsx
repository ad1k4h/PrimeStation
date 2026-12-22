import React, { useCallback, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  Bell,
  Download,
  Gamepad2,
  Globe,
  Heart,
  Home,
  LayoutDashboard,
  Layers,
  Maximize2,
  Minimize2,
  Moon,
  Power,
  RotateCcw,
  Settings,
  Square,
  Volume2,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { DualSenseIcon } from "./PS5Icons";
import { ControllerBatteryBadge, formatSpeed } from "./TopBar";

type DockId =
  | "home"
  | "switcher"
  | "notifications"
  | "downloads"
  | "browser"
  | "widgets"
  | "sound"
  | "controller"
  | "donate"
  | "settings"
  | "power";

const LIGHTBAR_SWATCHES = [
  "#0070d1",
  "#38bdf8",
  "#a855f7",
  "#ec4899",
  "#ef4444",
  "#f59e0b",
  "#10b981",
  "#ffffff",
];

export const ControlCenter: React.FC = () => {
  const open = usePrimeStore((s) => s.controlCenterOpen);
  const setOpen = usePrimeStore((s) => s.setControlCenterOpen);
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const setDonateModalOpen = usePrimeStore((s) => s.setDonateModalOpen);
  const controller = usePrimeStore((s) => s.controller);
  const transmission = usePrimeStore((s) => s.transmission);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const stopRunningGame = usePrimeStore((s) => s.stopRunningGame);
  const notifications = usePrimeStore((s) => s.notifications);
  const clearNotifications = usePrimeStore((s) => s.clearNotifications);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);

  const t = getTranslations(settings.language);
  const [dockIdx, setDockIdx] = useState(0);
  const [expandedPanel, setExpandedPanel] = useState<DockId | null>(null);
  const [powerConfirm, setPowerConfirm] = useState<"sleep" | "restart" | "shutdown" | null>(null);

  const dockItems: Array<{ id: DockId; label: string; icon: React.ComponentType<{ className?: string }>; badge?: number }> = [
    { id: "home", label: t.controlCenter.home, icon: Home },
    { id: "widgets", label: t.controlCenter.dashboard, icon: LayoutDashboard },
    { id: "switcher", label: t.controlCenter.switcher, icon: Layers },
    { id: "notifications", label: t.controlCenter.notifications, icon: Bell, badge: notifications.length || undefined },
    { id: "downloads", label: t.controlCenter.downloads, icon: Download, badge: transmission.activeCount || undefined },
    { id: "browser", label: t.controlCenter.browser, icon: Globe },
    { id: "sound", label: t.controlCenter.sound, icon: Volume2 },
    { id: "controller", label: t.controlCenter.controller, icon: Gamepad2 },
    { id: "donate", label: t.controlCenter.donate, icon: Heart },
    { id: "settings", label: t.common.settings, icon: Settings },
    { id: "power", label: t.controlCenter.power, icon: Power },
  ];

  const activateDock = useCallback(
    (id: DockId) => {
      ps5Audio.playSelect();
      if (id === "home") {
        setOpen(false);
        setActiveScreen("home");
        return;
      }
      if (id === "widgets") {
        setOpen(false);
        usePrimeStore.getState().setHomeTab("games");
        usePrimeStore.getState().setSelectedRibbonIndex(0);
        setActiveScreen("home");
        return;
      }
      if (id === "downloads") {
        setOpen(false);
        setActiveScreen("torrents");
        return;
      }
      if (id === "browser") {
        setOpen(false);
        setActiveScreen("browser");
        return;
      }
      if (id === "donate") {
        setDonateModalOpen(true);
        return;
      }
      if (id === "settings") {
        setOpen(false);
        setActiveScreen("settings");
        return;
      }
      setExpandedPanel((prev) => (prev === id ? null : id));
    },
    [setOpen, setActiveScreen, setDonateModalOpen],
  );

  useConsoleInput(
    60,
    open && !virtualKeyboard && !fileBrowser,
    useCallback(
      (action) => {
        if (action === "circle" || action === "ps") {
          if (powerConfirm) {
            ps5Audio.playBack();
            setPowerConfirm(null);
          } else if (expandedPanel) {
            ps5Audio.playBack();
            setExpandedPanel(null);
          } else {
            setOpen(false);
          }
          return true;
        }
        if (action === "left") {
          ps5Audio.playMove();
          setDockIdx((i) => (i - 1 + dockItems.length) % dockItems.length);
        } else if (action === "right") {
          ps5Audio.playMove();
          setDockIdx((i) => (i + 1) % dockItems.length);
        } else if (action === "cross") {
          const item = dockItems[dockIdx];
          if (item) activateDock(item.id);
        }
        return true;
      },
      [powerConfirm, expandedPanel, dockItems, dockIdx, setOpen, activateDock],
    ),
  );

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => setOpen(false)}
          className="fixed inset-0 z-[100] bg-black/55 backdrop-blur-xl flex flex-col justify-end items-center pb-9 px-8"
        >
          {/* Floating Contextual Cards / Expanded Drawer */}
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-4xl mb-6 flex flex-col items-center gap-4"
          >
            {/* Active Game Switcher Card */}
            {runningGame && (
              <motion.div
                initial={{ opacity: 0, y: 14 }}
                animate={{ opacity: 1, y: 0 }}
                className="w-full ps5-glass rounded-3xl p-5 flex items-center justify-between"
              >
                <div>
                  <p className="text-xs uppercase tracking-widest text-emerald-300 font-semibold">
                    {t.common.playing}
                  </p>
                  <p className="text-lg font-semibold text-white mt-0.5">{runningGame.title}</p>
                </div>
                <button
                  onClick={() => {
                    ps5Audio.playSelect();
                    void stopRunningGame();
                    setOpen(false);
                  }}
                  className="px-5 py-2.5 rounded-full bg-rose-500 hover:bg-rose-400 text-white text-sm font-semibold flex items-center gap-2 cursor-pointer"
                >
                  <Square className="w-3.5 h-3.5 fill-current" />
                  {t.common.stopGame}
                </button>
              </motion.div>
            )}

            {/* Expanded Panel for Selected Control Center Item */}
            <AnimatePresence mode="wait">
              {expandedPanel === "switcher" && (
                <motion.div
                  key="panel-switcher"
                  initial={{ opacity: 0, y: 20, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 12, scale: 0.96 }}
                  className="w-full max-w-2xl ps5-glass rounded-3xl p-6 grid grid-cols-3 gap-3"
                >
                  {[
                    { label: t.controlCenter.home, screen: "home" as const, icon: Home },
                    { label: t.library.title, screen: "library" as const, icon: Layers },
                    { label: t.browser.title, screen: "browser" as const, icon: Globe },
                    { label: t.torrents.title, screen: "torrents" as const, icon: Download },
                    { label: t.common.settings, screen: "settings" as const, icon: Settings },
                  ].map((entry) => {
                    const Icon = entry.icon;
                    return (
                      <button
                        key={entry.screen}
                        onClick={() => {
                          ps5Audio.playSelect();
                          setActiveScreen(entry.screen);
                        }}
                        className="p-4 rounded-2xl bg-white/8 hover:bg-white hover:text-slate-950 transition flex flex-col items-center gap-2 cursor-pointer"
                      >
                        <Icon className="w-6 h-6" />
                        <span className="text-sm font-medium">{entry.label}</span>
                      </button>
                    );
                  })}
                  <button
                    onClick={() => {
                      const next = !settings.startFullscreen;
                      void updateSettings({ startFullscreen: next });
                      if (isTauriRuntime()) void api.setFullscreen(next);
                    }}
                    className="p-4 rounded-2xl bg-white/8 hover:bg-white hover:text-slate-950 transition flex flex-col items-center gap-2 cursor-pointer"
                  >
                    {settings.startFullscreen ? (
                      <Minimize2 className="w-6 h-6" />
                    ) : (
                      <Maximize2 className="w-6 h-6" />
                    )}
                    <span className="text-sm font-medium">{t.controlCenter.toggleFullscreen}</span>
                  </button>
                </motion.div>
              )}

              {expandedPanel === "notifications" && (
                <motion.div
                  key="panel-notifs"
                  initial={{ opacity: 0, y: 20, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 12, scale: 0.96 }}
                  className="w-full max-w-xl ps5-glass rounded-3xl p-6 max-h-[340px] flex flex-col"
                >
                  <div className="flex items-center justify-between mb-4">
                    <h3 className="text-lg font-semibold text-white">{t.controlCenter.notifications}</h3>
                    {notifications.length > 0 && (
                      <button
                        onClick={clearNotifications}
                        className="text-xs text-sky-300 hover:text-white cursor-pointer"
                      >
                        {t.controlCenter.clearAll}
                      </button>
                    )}
                  </div>
                  <div className="flex-1 overflow-y-auto no-scrollbar space-y-2">
                    {notifications.length === 0 ? (
                      <p className="text-sm text-white/50 text-center py-8">
                        {t.controlCenter.noNotifications}
                      </p>
                    ) : (
                      notifications.map((n) => (
                        <div key={n.id} className="p-3 rounded-xl bg-white/6 border border-white/8">
                          <p className="text-sm font-medium text-white">{n.title}</p>
                          {n.subtitle && (
                            <p className="text-xs text-white/60 mt-0.5">{n.subtitle}</p>
                          )}
                        </div>
                      ))
                    )}
                  </div>
                </motion.div>
              )}

              {expandedPanel === "sound" && (
                <motion.div
                  key="panel-sound"
                  initial={{ opacity: 0, y: 20, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 12, scale: 0.96 }}
                  className="w-full max-w-xl ps5-glass rounded-3xl p-6 space-y-5"
                >
                  <div>
                    <div className="flex justify-between text-sm mb-2">
                      <span className="text-white/85">{t.controlCenter.soundVolume}</span>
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

                  <div className="flex items-center justify-between">
                    <span className="text-sm text-white/85">{t.controlCenter.ambientAudio}</span>
                    <button
                      onClick={() =>
                        void updateSettings({
                          ambientMusicEnabled: !settings.ambientMusicEnabled,
                        })
                      }
                      className={`px-4 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                        settings.ambientMusicEnabled
                          ? "bg-sky-500 text-white"
                          : "bg-white/10 text-white/65"
                      }`}
                    >
                      {settings.ambientMusicEnabled ? t.common.on : t.common.off}
                    </button>
                  </div>

                  <div>
                    <div className="flex justify-between text-sm mb-2">
                      <span className="text-white/85">{t.controlCenter.ambientVolume}</span>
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
                </motion.div>
              )}

              {expandedPanel === "controller" && (
                <motion.div
                  key="panel-dualsense"
                  initial={{ opacity: 0, y: 20, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 12, scale: 0.96 }}
                  className="w-full max-w-xl ps5-glass rounded-3xl p-6 space-y-5"
                >
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-3">
                      <div className="w-12 h-12 rounded-2xl bg-sky-500/20 border border-sky-400/35 flex items-center justify-center text-sky-300">
                        <DualSenseIcon className="w-7 h-5" />
                      </div>
                      <div>
                        <p className="text-base font-semibold text-white">
                          {controller.connected
                            ? controller.name
                            : t.controlCenter.controllerDisconnected}
                        </p>
                        <p className="text-xs text-white/60">
                          {controller.connected
                            ? `${controller.connectionType.toUpperCase()} • ${t.controlCenter.battery} ${controller.batteryPercent}%`
                            : t.controlCenter.gamepadFallbackHint}
                        </p>
                      </div>
                    </div>

                    {controller.connected && (
                      <div className="px-3 py-1.5 rounded-full bg-white/10">
                        <ControllerBatteryBadge
                          percent={controller.batteryPercent}
                          charging={controller.charging}
                          batteryState={controller.batteryState}
                        />
                      </div>
                    )}
                  </div>

                  {/* Quick Lightbar Color Swatches */}
                  <div>
                    <p className="text-xs uppercase tracking-widest text-white/55 mb-2.5">
                      {t.controlCenter.lightbarColor}
                    </p>
                    <div className="flex items-center gap-2.5 flex-wrap">
                      {LIGHTBAR_SWATCHES.map((hex) => (
                        <button
                          key={hex}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              dualsense: {
                                ...settings.dualsense,
                                lightbarMode: "custom",
                                lightbarColor: hex,
                              },
                            });
                            if (isTauriRuntime()) void api.setDualSenseLightbar(hex);
                          }}
                          className="w-8 h-8 rounded-full border-2 border-white/30 hover:scale-110 transition cursor-pointer"
                          style={{ backgroundColor: hex }}
                        />
                      ))}
                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            dualsense: {
                              ...settings.dualsense,
                              lightbarMode: "game_sync",
                            },
                          });
                        }}
                        className={`px-3 py-1.5 rounded-full text-xs font-semibold cursor-pointer ${
                          settings.dualsense.lightbarMode === "game_sync"
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80"
                        }`}
                      >
                        Auto Sync
                      </button>
                    </div>
                  </div>

                  <button
                    onClick={() => {
                      ps5Audio.playLaunch();
                      if (isTauriRuntime()) {
                        void api.triggerDualSenseHaptic(160, 140, 260);
                      }
                    }}
                    className="w-full py-3 rounded-2xl bg-sky-500/25 hover:bg-sky-500/35 border border-sky-400/40 text-sky-100 text-sm font-semibold cursor-pointer transition"
                  >
                    {t.controlCenter.testRumble}
                  </button>
                </motion.div>
              )}

              {expandedPanel === "power" && (
                <motion.div
                  key="panel-power"
                  initial={{ opacity: 0, y: 20, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 12, scale: 0.96 }}
                  className="w-full max-w-lg ps5-glass rounded-3xl p-6 space-y-2.5"
                >
                  <h3 className="text-lg font-semibold text-white mb-3">
                    {t.controlCenter.powerTitle}
                  </h3>

                  {powerConfirm ? (
                    <div className="space-y-4 py-2">
                      <p className="text-sm text-white/80">{t.controlCenter.confirmPower}</p>
                      <div className="flex gap-3">
                        <button
                          onClick={() => {
                            if (isTauriRuntime()) void api.systemPower(powerConfirm);
                            setPowerConfirm(null);
                            setOpen(false);
                          }}
                          className="flex-1 py-3 rounded-2xl bg-rose-500 hover:bg-rose-400 text-white font-semibold cursor-pointer"
                        >
                          {t.common.confirm}
                        </button>
                        <button
                          onClick={() => setPowerConfirm(null)}
                          className="flex-1 py-3 rounded-2xl bg-white/10 hover:bg-white/20 text-white font-semibold cursor-pointer"
                        >
                          {t.common.cancel}
                        </button>
                      </div>
                    </div>
                  ) : (
                    <>
                      <button
                        onClick={() => {
                          if (isTauriRuntime()) void api.minimizeApp();
                          setOpen(false);
                        }}
                        className="w-full px-4 py-3 rounded-2xl bg-white/8 hover:bg-white hover:text-slate-950 transition flex items-center gap-3 text-sm font-medium cursor-pointer"
                      >
                        <Minimize2 className="w-4 h-4" />
                        {t.controlCenter.minimizeDesktop}
                      </button>
                      <button
                        onClick={() => {
                          if (isTauriRuntime()) void api.exitApp();
                          else setOpen(false);
                        }}
                        className="w-full px-4 py-3 rounded-2xl bg-white/8 hover:bg-white hover:text-slate-950 transition flex items-center gap-3 text-sm font-medium cursor-pointer"
                      >
                        <Power className="w-4 h-4" />
                        {t.controlCenter.exitApp}
                      </button>
                      <button
                        onClick={() => setPowerConfirm("sleep")}
                        className="w-full px-4 py-3 rounded-2xl bg-white/8 hover:bg-amber-400 hover:text-slate-950 transition flex items-center gap-3 text-sm font-medium cursor-pointer"
                      >
                        <Moon className="w-4 h-4" />
                        {t.controlCenter.sleepPc}
                      </button>
                      <button
                        onClick={() => setPowerConfirm("restart")}
                        className="w-full px-4 py-3 rounded-2xl bg-white/8 hover:bg-sky-400 hover:text-slate-950 transition flex items-center gap-3 text-sm font-medium cursor-pointer"
                      >
                        <RotateCcw className="w-4 h-4" />
                        {t.controlCenter.restartPc}
                      </button>
                      <button
                        onClick={() => setPowerConfirm("shutdown")}
                        className="w-full px-4 py-3 rounded-2xl bg-rose-500/15 text-rose-200 hover:bg-rose-500 hover:text-white transition flex items-center gap-3 text-sm font-medium cursor-pointer"
                      >
                        <Power className="w-4 h-4" />
                        {t.controlCenter.shutdownPc}
                      </button>
                    </>
                  )}
                </motion.div>
              )}
            </AnimatePresence>

            {/* Quick Telemetry Pill Row (when no sub-panel open) */}
            {!expandedPanel && (
              <div className="flex items-center gap-3 flex-wrap justify-center">
                {telemetry && (
                  <div className="ps5-glass rounded-2xl px-4 py-2.5 flex items-center gap-3 text-xs tabular-nums">
                    <Activity className="w-4 h-4 text-emerald-400" />
                    <span className="text-white/60">CPU</span>
                    <span className="font-semibold text-white">
                      {Math.round(telemetry.cpuUsagePercent)}%
                      {telemetry.cpuTempC != null ? ` • ${Math.round(telemetry.cpuTempC)}°C` : ""}
                    </span>
                    {telemetry.gpuTempC != null && (
                      <>
                        <span className="text-white/30">|</span>
                        <span className="text-white/60">GPU</span>
                        <span className="font-semibold text-violet-300">
                          {Math.round(telemetry.gpuTempC)}°C
                        </span>
                      </>
                    )}
                  </div>
                )}
                <div className="ps5-glass rounded-2xl px-4 py-2.5 flex items-center gap-3 text-xs">
                  <Download className="w-4 h-4 text-sky-400" />
                  <span className="text-white/60">PrimeTorrent</span>
                  <span className="font-semibold text-white">
                    {transmission.connected
                      ? `${formatSpeed(transmission.downloadSpeed)} • ${transmission.activeCount}`
                      : t.media.offline}
                  </span>
                </div>
                <div className="ps5-glass rounded-2xl px-4 py-2.5 flex items-center gap-3 text-xs">
                  <DualSenseIcon className="w-5 h-4 text-sky-300" />
                  {controller.connected ? (
                    <ControllerBatteryBadge
                      percent={controller.batteryPercent}
                      charging={controller.charging}
                      batteryState={controller.batteryState}
                    />
                  ) : (
                    <span className="font-semibold text-white/65">Gamepad Ready</span>
                  )}
                </div>
              </div>
            )}
          </div>

          {/* Iconic PS5 Bottom Frosted Control Center Dock */}
          <motion.div
            initial={{ y: 70, opacity: 0 }}
            animate={{ y: 0, opacity: 1 }}
            exit={{ y: 70, opacity: 0 }}
            transition={{ type: "spring", stiffness: 360, damping: 30 }}
            onClick={(e) => e.stopPropagation()}
            className="ps5-glass rounded-full px-5 py-3 flex items-center gap-2.5 shadow-[0_20px_60px_rgba(0,0,0,0.85)]"
          >
            {dockItems.map((item, idx) => {
              const Icon = item.icon;
              const isFocused = idx === dockIdx;
              const isExpanded = expandedPanel === item.id;
              return (
                <button
                  key={item.id}
                  onMouseEnter={() => setDockIdx(idx)}
                  onClick={() => activateDock(item.id)}
                  title={item.label}
                  className={`relative w-12 h-12 rounded-full flex items-center justify-center transition-all duration-200 cursor-pointer ${
                    isFocused
                      ? "bg-white text-slate-950 ps5-focus-ring scale-115"
                      : isExpanded
                        ? "bg-sky-500/25 text-sky-200 border border-sky-400/40"
                        : item.id === "donate"
                          ? "text-rose-300 hover:bg-rose-500/20"
                          : "text-white/80 hover:bg-white/12 hover:text-white"
                  }`}
                >
                  <Icon className="w-5 h-5" />
                  {item.badge !== undefined && item.badge > 0 && (
                    <span className="absolute -top-0.5 -right-0.5 min-w-[18px] h-[18px] px-1 rounded-full bg-sky-500 text-white text-[10px] font-bold flex items-center justify-center">
                      {item.badge}
                    </span>
                  )}
                </button>
              );
            })}
          </motion.div>
          <p className="mt-3 text-xs font-medium text-white/80 tracking-wide">
            {dockItems[dockIdx]?.label}
          </p>
          <p className="mt-1 text-[11px] text-white/40 tracking-wide">
            PrimeStation v1.0.0 • PrimeStation 2027 © Adam &quot;ad1k4h&quot; Kecskes
          </p>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
