import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  AlertTriangle,
  Bell,
  Bookmark,
  CheckCircle2,
  Download,
  Gamepad2,
  Globe,
  HardDriveDownload,
  Heart,
  Home,
  Info,
  LayoutDashboard,
  Layers,
  Maximize2,
  Minimize2,
  Moon,
  Network,
  Play,
  Power,
  RotateCcw,
  Settings,
  Square,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
} from "../input/spatialNav";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { BrandIcon } from "./BrandIcons";
import { DualSenseIcon } from "./PS5Icons";
import { ControllerBatteryBadge, formatSpeed } from "./TopBar";

type DockId =
  | "home"
  | "widgets"
  | "bookmarks"
  | "switcher"
  | "notifications"
  | "downloads"
  | "sound"
  | "controller"
  | "donate"
  | "settings"
  | "power";

type PowerActionType = "standby" | "hibernate" | "restart" | "shutdown";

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
  const summonedInGame = usePrimeStore((s) => s.controlCenterSummonedInGame);
  const setOpen = usePrimeStore((s) => s.setControlCenterOpen);
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openSettingsCategory = usePrimeStore((s) => s.openSettingsCategory);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const setDonateModalOpen = usePrimeStore((s) => s.setDonateModalOpen);
  const bookmarks = usePrimeStore((s) => s.bookmarks);
  const controller = usePrimeStore((s) => s.controller);
  const transmission = usePrimeStore((s) => s.transmission);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const networkStatus = usePrimeStore((s) => s.networkStatus);
  const systemAudio = usePrimeStore((s) => s.systemAudio);
  const pollSystemAudio = usePrimeStore((s) => s.pollSystemAudio);
  const setSystemVolume = usePrimeStore((s) => s.setSystemVolume);
  const setSystemMuted = usePrimeStore((s) => s.setSystemMuted);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const stopRunningGame = usePrimeStore((s) => s.stopRunningGame);
  const notifications = usePrimeStore((s) => s.notifications);
  const clearNotifications = usePrimeStore((s) => s.clearNotifications);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const addGameModalOpen = usePrimeStore((s) => s.addGameModalOpen);

  const t = getTranslations(settings.language);
  const [dockIdx, setDockIdx] = useState(0);
  const [focusArea, setFocusArea] = useState<"dock" | "panel">("dock");
  const [expandedPanel, setExpandedPanel] = useState<DockId | null>(null);
  const [powerConfirm, setPowerConfirm] = useState<PowerActionType | null>(null);
  const panelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (open) {
      setFocusArea("dock");
      void pollSystemAudio();
    } else {
      clearSpatialFocus(panelRef.current);
    }
  }, [open, pollSystemAudio]);

  useEffect(() => {
    if (!open) return;
    if (focusArea === "panel") {
      window.setTimeout(() => focusFirstIn(panelRef.current), 45);
    } else {
      clearSpatialFocus(panelRef.current);
    }
  }, [open, focusArea, expandedPanel, powerConfirm]);

  const dockItems: Array<{
    id: DockId;
    label: string;
    icon: React.ComponentType<{ className?: string }>;
    badge?: number;
  }> = [
    { id: "home", label: t.controlCenter.home, icon: Home },
    { id: "widgets", label: t.controlCenter.dashboard, icon: LayoutDashboard },
    { id: "bookmarks", label: t.controlCenter.browser, icon: Globe },
    { id: "downloads", label: t.controlCenter.downloads, icon: Download, badge: transmission.activeCount || undefined },
    { id: "notifications", label: t.controlCenter.notifications, icon: Bell, badge: notifications.length || undefined },
    { id: "switcher", label: t.controlCenter.switcher, icon: Layers },
    { id: "sound", label: t.controlCenter.sound, icon: Volume2 },
    { id: "controller", label: t.controlCenter.controller, icon: Gamepad2 },
    { id: "donate", label: t.controlCenter.donate, icon: Heart },
    { id: "settings", label: t.common.settings, icon: Settings },
    { id: "power", label: t.controlCenter.power, icon: Power },
  ];

  const handleDismissOverlay = useCallback(() => {
    setExpandedPanel(null);
    setPowerConfirm(null);
    if (summonedInGame && runningGame) {
      void returnToGame();
    } else {
      setOpen(false);
    }
  }, [summonedInGame, runningGame, returnToGame, setOpen]);

  const activateDock = useCallback(
    (id: DockId) => {
      ps5Audio.playSelect();
      if (id === "home") {
        setExpandedPanel(null);
        setOpen(false);
        setActiveScreen("home");
        return;
      }
      if (id === "widgets") {
        setExpandedPanel(null);
        setOpen(false);
        usePrimeStore.getState().setHomeTab("games");
        usePrimeStore.getState().setSelectedRibbonIndex(0);
        setActiveScreen("home");
        return;
      }
      if (id === "downloads") {
        setExpandedPanel(null);
        setOpen(false);
        setActiveScreen("torrents");
        return;
      }
      if (id === "donate") {
        setExpandedPanel(null);
        setDonateModalOpen(true);
        return;
      }
      if (id === "settings") {
        setExpandedPanel(null);
        setOpen(false);
        setActiveScreen("settings");
        return;
      }
      setExpandedPanel((prev) => {
        const next = prev === id ? null : id;
        setFocusArea(next ? "panel" : "dock");
        return next;
      });
    },
    [setOpen, setActiveScreen, setDonateModalOpen],
  );

  useConsoleInput(
    60,
    open && !virtualKeyboard && !fileBrowser && !addGameModalOpen,
    useCallback(
      (action) => {
        if (action === "ps") {
          handleDismissOverlay();
          return true;
        }

        if (focusArea === "panel") {
          if (action === "circle") {
            ps5Audio.playBack();
            if (powerConfirm) {
              setPowerConfirm(null);
            } else if (expandedPanel) {
              setExpandedPanel(null);
              setFocusArea("dock");
            } else {
              setFocusArea("dock");
            }
            return true;
          }
          if (action === "up" || action === "down" || action === "left" || action === "right") {
            const res = moveSpatialFocus(panelRef.current, action);
            if (res === "edge" && action === "down") {
              ps5Audio.playMove();
              setFocusArea("dock");
            }
          } else if (action === "cross") {
            activateSpatialFocus(panelRef.current);
          }
          return true;
        }

        // focusArea === "dock"
        if (action === "circle") {
          if (powerConfirm) {
            ps5Audio.playBack();
            setPowerConfirm(null);
          } else if (expandedPanel) {
            ps5Audio.playBack();
            setExpandedPanel(null);
          } else {
            handleDismissOverlay();
          }
          return true;
        }
        if (action === "up") {
          ps5Audio.playMove();
          setFocusArea("panel");
        } else if (action === "left") {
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
      [focusArea, powerConfirm, expandedPanel, dockItems, dockIdx, handleDismissOverlay, activateDock],
    ),
  );

  const renderNotifIcon = (kind: string) => {
    if (kind === "success") return <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />;
    if (kind === "download") return <Download className="w-4 h-4 text-sky-400 shrink-0" />;
    if (kind === "warning") return <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />;
    if (kind === "controller") return <Gamepad2 className="w-4 h-4 text-sky-300 shrink-0" />;
    return <Info className="w-4 h-4 text-sky-300 shrink-0" />;
  };

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={handleDismissOverlay}
          className="fixed inset-0 z-[100] bg-gradient-to-t from-black/88 via-black/62 to-black/30 backdrop-blur-xl flex flex-col justify-end items-center pb-7 px-8"
        >
          {/* Bottom Slide-Up Overlay Sheet Container */}
          <motion.div
            ref={panelRef}
            initial={{ y: 90, opacity: 0 }}
            animate={{ y: 0, opacity: 1 }}
            exit={{ y: 90, opacity: 0 }}
            transition={{ type: "spring", stiffness: 320, damping: 30 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-5xl mb-5 flex flex-col items-center gap-3.5"
          >
            {/* 1. RUNNING GAME IN-GAME ACTION BAR */}
            {runningGame && (
              <div className="w-full ps5-glass rounded-3xl px-6 py-4 border border-emerald-400/30 flex items-center justify-between gap-4 flex-wrap">
                <div className="flex items-center gap-3.5 min-w-0">
                  <span className="w-3 h-3 rounded-full bg-emerald-400 animate-pulse shrink-0" />
                  <div className="min-w-0">
                    <p className="text-[11px] uppercase tracking-[0.2em] text-emerald-300 font-semibold">
                      {t.common.playing}
                    </p>
                    <p className="text-lg font-semibold text-white truncate">{runningGame.title}</p>
                  </div>
                </div>

                <div className="flex items-center gap-2.5 flex-wrap">
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      void returnToGame();
                    }}
                    className="h-11 px-5 rounded-full bg-white hover:bg-sky-100 text-slate-950 text-sm font-semibold flex items-center gap-2 transition cursor-pointer shadow-lg"
                  >
                    <Play className="w-4 h-4 fill-current" />
                    <span>{t.controlCenter.returnToGame}</span>
                  </button>

                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setExpandedPanel(null);
                      setOpen(false);
                      setActiveScreen("home");
                    }}
                    className="h-11 px-5 rounded-full bg-white/12 hover:bg-white/22 border border-white/15 text-white text-sm font-medium flex items-center gap-2 transition cursor-pointer"
                  >
                    <Home className="w-4 h-4" />
                    <span>{t.controlCenter.returnToPrimeStation}</span>
                  </button>

                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      void stopRunningGame();
                      setOpen(false);
                    }}
                    className="h-11 px-5 rounded-full bg-rose-500/85 hover:bg-rose-500 text-white text-sm font-semibold flex items-center gap-2 transition cursor-pointer"
                  >
                    <Square className="w-3.5 h-3.5 fill-current" />
                    <span>{t.common.stopGame}</span>
                  </button>
                </div>
              </div>
            )}

            {/* 2. EXPANDED PANEL FOR SELECTED DOCK ICON */}
            <AnimatePresence mode="wait">
              {expandedPanel === "bookmarks" && (
                <motion.div
                  key="panel-bookmarks"
                  initial={{ opacity: 0, y: 20, scale: 0.97 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 12, scale: 0.97 }}
                  className="w-full max-w-3xl ps5-glass rounded-3xl p-6 space-y-4"
                >
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2.5">
                      <Bookmark className="w-5 h-5 text-sky-400" />
                      <h3 className="text-lg font-semibold text-white">
                        {t.controlCenter.quickBookmarks}
                      </h3>
                    </div>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        setExpandedPanel(null);
                        setOpen(false);
                        setActiveScreen("browser");
                      }}
                      className="px-4 py-2 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-2 cursor-pointer hover:bg-sky-100 transition"
                    >
                      <Globe className="w-4 h-4" />
                      <span>{t.media.openBrowser}</span>
                    </button>
                  </div>

                  <div className="grid grid-cols-3 sm:grid-cols-4 gap-3 max-h-[260px] overflow-y-auto no-scrollbar">
                    {bookmarks.map((bm) => (
                      <button
                        key={bm.id}
                        onClick={() => {
                          setExpandedPanel(null);
                          openBrowserWithUrl(bm.url);
                        }}
                        className="p-3.5 rounded-2xl bg-white/[0.07] hover:bg-white/[0.18] border border-white/12 hover:border-sky-400/50 transition flex items-center gap-3 text-left cursor-pointer"
                      >
                        <div
                          className="w-10 h-10 rounded-xl flex items-center justify-center shrink-0 border border-white/15"
                          style={{ background: `linear-gradient(145deg, ${bm.accent || "#0070d1"}cc, #0a1020)` }}
                        >
                          <BrandIcon idOrUrl={bm.url || bm.id} className="w-6 h-6" />
                        </div>
                        <div className="min-w-0">
                          <p className="text-sm font-semibold text-white truncate">{bm.title}</p>
                          <p className="text-[10px] text-white/50 truncate">
                            {bm.url.replace(/^https?:\/\/(www\.)?/, "")}
                          </p>
                        </div>
                      </button>
                    ))}
                  </div>
                </motion.div>
              )}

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
                          setExpandedPanel(null);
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
                    <h3 className="text-lg font-semibold text-white">
                      {t.controlCenter.notifications}
                    </h3>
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
                        <div
                          key={n.id}
                          className="p-3.5 rounded-xl bg-white/[0.07] border border-white/10 flex items-start gap-3"
                        >
                          <div className="mt-0.5">{renderNotifIcon(n.kind)}</div>
                          <div className="min-w-0 flex-1">
                            <p className="text-sm font-medium text-white">{n.title}</p>
                            {n.subtitle && (
                              <p className="text-xs text-white/60 mt-0.5">{n.subtitle}</p>
                            )}
                          </div>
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
                  {/* Real System Master Volume & Mute */}
                  {systemAudio && (
                    <div className="pb-4 border-b border-white/10 space-y-3">
                      <div className="flex items-center justify-between gap-3">
                        <span className="text-sm font-semibold text-white flex items-center gap-2">
                          {systemAudio.muted ? (
                            <VolumeX className="w-4 h-4 text-rose-400" />
                          ) : (
                            <Volume2 className="w-4 h-4 text-sky-400" />
                          )}
                          {t.controlCenter.systemMasterVolume}
                        </span>
                        <div className="flex items-center gap-2.5">
                          <span className="text-sky-300 font-semibold text-sm tabular-nums">
                            {systemAudio.muted ? "Muted" : `${systemAudio.volumePercent}%`}
                          </span>
                          <button
                            onClick={() => void setSystemMuted(!systemAudio.muted)}
                            className={`px-3 py-1 rounded-full text-xs font-semibold cursor-pointer transition ${
                              systemAudio.muted
                                ? "bg-rose-500 text-white"
                                : "bg-white/10 text-white/80 hover:bg-white/20"
                            }`}
                          >
                            {systemAudio.muted ? t.common.on : t.common.off}
                          </button>
                        </div>
                      </div>
                      <input
                        type="range"
                        min={0}
                        max={100}
                        value={systemAudio.volumePercent}
                        onChange={(e) => void setSystemVolume(Number(e.target.value))}
                        className="w-full accent-sky-400"
                      />
                    </div>
                  )}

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
                  className="w-full max-w-xl ps5-glass rounded-3xl p-6 space-y-3"
                >
                  <h3 className="text-lg font-semibold text-white mb-1">
                    {t.controlCenter.powerTitle}
                  </h3>

                  {powerConfirm ? (
                    <div className="space-y-4 py-2">
                      <p className="text-sm text-white/85">
                        {t.controlCenter.confirmPower}{" "}
                        <span className="font-semibold text-sky-300">
                          (
                          {powerConfirm === "standby"
                            ? t.controlCenter.sleepPc
                            : powerConfirm === "hibernate"
                              ? t.controlCenter.hibernatePc
                              : powerConfirm === "restart"
                                ? t.controlCenter.restartPc
                                : t.controlCenter.shutdownPc}
                          )
                        </span>
                      </p>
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
                      {/* 4 Native Windows PC Power States: Standby, Hibernate, Restart, Shut Down */}
                      <div className="grid grid-cols-2 gap-2.5">
                        <button
                          onClick={() => setPowerConfirm("standby")}
                          className="px-4 py-3.5 rounded-2xl bg-amber-500/15 text-amber-100 border border-amber-400/25 hover:bg-amber-400 hover:text-slate-950 transition flex items-center gap-3 text-sm font-semibold cursor-pointer"
                        >
                          <Moon className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.sleepPc}</span>
                        </button>
                        <button
                          onClick={() => setPowerConfirm("hibernate")}
                          className="px-4 py-3.5 rounded-2xl bg-indigo-500/18 text-indigo-100 border border-indigo-400/30 hover:bg-indigo-400 hover:text-slate-950 transition flex items-center gap-3 text-sm font-semibold cursor-pointer"
                        >
                          <HardDriveDownload className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.hibernatePc}</span>
                        </button>
                        <button
                          onClick={() => setPowerConfirm("restart")}
                          className="px-4 py-3.5 rounded-2xl bg-sky-500/18 text-sky-100 border border-sky-400/30 hover:bg-sky-400 hover:text-slate-950 transition flex items-center gap-3 text-sm font-semibold cursor-pointer"
                        >
                          <RotateCcw className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.restartPc}</span>
                        </button>
                        <button
                          onClick={() => setPowerConfirm("shutdown")}
                          className="px-4 py-3.5 rounded-2xl bg-rose-500/18 text-rose-100 border border-rose-400/30 hover:bg-rose-500 hover:text-white transition flex items-center gap-3 text-sm font-semibold cursor-pointer"
                        >
                          <Power className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.shutdownPc}</span>
                        </button>
                      </div>

                      <div className="grid grid-cols-2 gap-2.5 pt-2 border-t border-white/10">
                        <button
                          onClick={() => {
                            if (isTauriRuntime()) void api.minimizeApp();
                            setOpen(false);
                          }}
                          className="px-4 py-3 rounded-2xl bg-white/8 hover:bg-white hover:text-slate-950 transition flex items-center gap-2.5 text-xs font-medium cursor-pointer"
                        >
                          <Minimize2 className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.minimizeDesktop}</span>
                        </button>
                        <button
                          onClick={() => {
                            if (isTauriRuntime()) void api.exitApp();
                            else setOpen(false);
                          }}
                          className="px-4 py-3 rounded-2xl bg-white/8 hover:bg-white hover:text-slate-950 transition flex items-center gap-2.5 text-xs font-medium cursor-pointer"
                        >
                          <Power className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.exitApp}</span>
                        </button>
                      </div>
                    </>
                  )}
                </motion.div>
              )}
            </AnimatePresence>

            {/* 3. DEFAULT OVERLAY OVERVIEW: RECENT NOTIFICATIONS + QUICK BROWSER/BOOKMARKS + TELEMETRY */}
            {!expandedPanel && (
              <div className="w-full space-y-3">
                {/* Live Recent Notifications Strip inside Overlay */}
                {notifications.length > 0 && (
                  <div className="ps5-glass rounded-3xl px-5 py-3.5 flex items-center justify-between gap-4">
                    <div className="flex items-center gap-3 min-w-0 flex-1 overflow-x-auto no-scrollbar">
                      <Bell className="w-4 h-4 text-sky-400 shrink-0" />
                      <div className="flex items-center gap-3 min-w-0">
                        {notifications.slice(0, 2).map((n) => (
                          <div
                            key={n.id}
                            className="px-3.5 py-1.5 rounded-2xl bg-white/[0.07] border border-white/10 flex items-center gap-2 shrink-0 max-w-[340px]"
                          >
                            {renderNotifIcon(n.kind)}
                            <span className="text-xs font-semibold text-white truncate">
                              {n.title}
                            </span>
                            {n.subtitle && (
                              <span className="text-[11px] text-white/55 truncate">
                                • {n.subtitle}
                              </span>
                            )}
                          </div>
                        ))}
                      </div>
                    </div>
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        setExpandedPanel("notifications");
                      }}
                      className="text-xs text-sky-300 hover:text-white font-semibold shrink-0 cursor-pointer"
                    >
                      {t.controlCenter.notifications} ({notifications.length})
                    </button>
                  </div>
                )}

                {/* Quick Browser & Bookmarks Strip (e.g. PrimeBrowser + nCore + YouTube...) */}
                <div className="ps5-glass rounded-3xl px-5 py-3.5 flex items-center gap-2.5 overflow-x-auto no-scrollbar">
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setOpen(false);
                      setActiveScreen("browser");
                    }}
                    className="h-10 px-4 rounded-2xl bg-sky-500/25 hover:bg-sky-500/40 border border-sky-400/40 text-sky-100 text-xs font-semibold flex items-center gap-2 shrink-0 transition cursor-pointer"
                  >
                    <Globe className="w-4 h-4" />
                    <span>{t.browser.title}</span>
                  </button>

                  {bookmarks.slice(0, 8).map((bm) => (
                    <button
                      key={bm.id}
                      onClick={() => openBrowserWithUrl(bm.url)}
                      className="h-10 px-3.5 rounded-2xl bg-white/[0.08] hover:bg-white hover:text-slate-950 border border-white/12 text-white text-xs font-medium flex items-center gap-2 shrink-0 transition cursor-pointer"
                    >
                      <BrandIcon idOrUrl={bm.url || bm.id} className="w-4 h-4 shrink-0" />
                      <span className="max-w-[120px] truncate">{bm.title}</span>
                    </button>
                  ))}
                </div>

                {/* Quick Telemetry Pill Row */}
                <div className="flex items-center gap-3 flex-wrap justify-center">
                  {telemetry && (
                    <div className="ps5-glass rounded-2xl px-4 py-2 flex items-center gap-3 text-xs tabular-nums">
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
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setOpen(false);
                      setActiveScreen("torrents");
                    }}
                    className="ps5-glass rounded-2xl px-4 py-2 flex items-center gap-3 text-xs hover:border-sky-400/50 transition cursor-pointer"
                  >
                    <Download className="w-4 h-4 text-sky-400" />
                    <span className="text-white/60">PrimeTorrent</span>
                    <span className="font-semibold text-white">
                      {transmission.connected
                        ? `${formatSpeed(transmission.downloadSpeed)} • ${transmission.activeCount}`
                        : t.media.offline}
                    </span>
                  </button>
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setOpen(false);
                      openSettingsCategory("network");
                    }}
                    className="ps5-glass rounded-2xl px-4 py-2 flex items-center gap-2.5 text-xs hover:border-sky-400/50 transition cursor-pointer"
                  >
                    {networkStatus?.connectionType === "ethernet" ? (
                      <Network className="w-4 h-4 text-emerald-300" />
                    ) : networkStatus?.connected === false ? (
                      <WifiOff className="w-4 h-4 text-rose-400" />
                    ) : (
                      <Wifi className="w-4 h-4 text-sky-300" />
                    )}
                    <span className="font-semibold text-white">
                      {networkStatus?.connected
                        ? networkStatus.ssid || networkStatus.interfaceName || "Online"
                        : t.settings.networkDisconnected}
                    </span>
                  </button>
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      setOpen(false);
                      openSettingsCategory("bluetooth");
                    }}
                    className="ps5-glass rounded-2xl px-4 py-2 flex items-center gap-3 text-xs hover:border-sky-400/50 transition cursor-pointer"
                  >
                    <DualSenseIcon className="w-5 h-4 text-sky-300" />
                    {controller.connected ? (
                      <ControllerBatteryBadge
                        percent={controller.batteryPercent}
                        charging={controller.charging}
                        batteryState={controller.batteryState}
                      />
                    ) : (
                      <span className="font-semibold text-white/65">Bluetooth / Gamepad</span>
                    )}
                  </button>
                </div>
              </div>
            )}
          </motion.div>

          {/* Iconic PS5 Bottom Frosted Overlay Dock */}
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
              const isFocused = focusArea === "dock" && idx === dockIdx;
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
                        : item.id === "power"
                          ? "text-rose-300 hover:bg-rose-500/25"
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
          <p className="mt-2.5 text-xs font-medium text-white/85 tracking-wide">
            {dockItems[dockIdx]?.label}
          </p>
          <p className="mt-0.5 text-[11px] text-white/40 tracking-wide">
            {t.controlCenter.holdPsHint} • PrimeStation v1.0.0 • PrimeStation 2027 © Adam &quot;ad1k4h&quot; Kecskes
          </p>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
