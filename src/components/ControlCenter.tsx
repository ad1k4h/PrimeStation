import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  AlertTriangle,
  Bell,
  Bookmark,
  Check,
  CheckCircle2,
  Disc3,
  Download,
  Film,
  Gamepad2,
  Gauge,
  Globe,
  HardDriveDownload,
  Headphones,
  Home,
  Info,
  LayoutDashboard,
  Layers,
  LogOut,
  Maximize2,
  Mic,
  MicOff,
  Minimize2,
  Monitor,
  Moon,
  MoreHorizontal,
  Network,
  Play,
  Power,
  RotateCcw,
  Settings,
  Square,
  Trophy,
  Tv,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
  X,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusPreferredIn,
  getCurrentSpatialFocus,
  moveSpatialFocus,
  resetSpatialMemory,
} from "../input/spatialNav";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { BrandIcon } from "./BrandIcons";
import { DualSenseIcon, PSButtonGlyph, XboxControllerIcon } from "./PS5Icons";
import { RemoteControllerBadge } from "./RemoteControllerBadge";
import { ControllerBatteryBadge, formatSpeed } from "./TopBar";

type DockId =
  | "home"
  | "widgets"
  | "switcher"
  | "bookmarks"
  | "downloads"
  | "notifications"
  | "sound"
  | "controller"
  | "appletv"
  | "settings"
  | "power";

type PowerActionType = "standby" | "hibernate" | "restart" | "shutdown";

interface RunningAppCard {
  id: string;
  kind: "game" | "browser" | "installer";
  title: string;
  subtitle: string;
  coverUrl?: string | null;
  faviconUrl?: string;
}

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
  const controlCenterInitialPanel = usePrimeStore((s) => s.controlCenterInitialPanel);
  const clearControlCenterInitialPanel = usePrimeStore((s) => s.clearControlCenterInitialPanel);
  const setOpen = usePrimeStore((s) => s.setControlCenterOpen);
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openSettingsCategory = usePrimeStore((s) => s.openSettingsCategory);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const games = usePrimeStore((s) => s.games);
  const bookmarks = usePrimeStore((s) => s.bookmarks);
  const controller = usePrimeStore((s) => s.controller);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const transmission = usePrimeStore((s) => s.transmission);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const networkStatus = usePrimeStore((s) => s.networkStatus);
  const systemAudio = usePrimeStore((s) => s.systemAudio);
  const pollSystemAudio = usePrimeStore((s) => s.pollSystemAudio);
  const setSystemVolume = usePrimeStore((s) => s.setSystemVolume);
  const setSystemMuted = usePrimeStore((s) => s.setSystemMuted);
  const setDefaultAudioOutput = usePrimeStore((s) => s.setDefaultAudioOutput);
  const toggleSystemMicMute = usePrimeStore((s) => s.toggleSystemMicMute);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const runningInstaller = usePrimeStore((s) => s.runningInstaller);
  const browserRunning = usePrimeStore((s) => s.browserRunning);
  const browserCurrentUrl = usePrimeStore((s) => s.browserCurrentUrl);
  const closeBrowserApp = usePrimeStore((s) => s.closeBrowserApp);
  const stopRunningInstaller = usePrimeStore((s) => s.stopRunningInstaller);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const unlockPrimeStationInGame = usePrimeStore((s) => s.unlockPrimeStationInGame);
  const stopRunningGame = usePrimeStore((s) => s.stopRunningGame);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const openTrophyModal = usePrimeStore((s) => s.openTrophyModal);
  const notifications = usePrimeStore((s) => s.notifications);
  const clearNotifications = usePrimeStore((s) => s.clearNotifications);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const addGameModalOpen = usePrimeStore((s) => s.addGameModalOpen);
  const pendingTorrentImport = usePrimeStore((s) => s.pendingTorrentImport);
  const inGameOverlayBackdrop = usePrimeStore((s) => s.inGameOverlayBackdrop);

  const activeRunningGameObj = useMemo(
    () => (runningGame ? games.find((g) => g.id === runningGame.gameId) ?? null : null),
    [runningGame, games],
  );
  const overlayGameBackdropUrl =
    inGameOverlayBackdrop ||
    resolveAssetUrl(activeRunningGameObj?.heroPath) ||
    resolveAssetUrl(activeRunningGameObj?.coverPath);

  const t = getTranslations(settings.language);
  const [dockIdx, setDockIdx] = useState(0);
  const [focusArea, setFocusArea] = useState<"dock" | "panel">("dock");
  const [expandedPanel, setExpandedPanel] = useState<DockId | null>(null);
  const [powerConfirm, setPowerConfirm] = useState<PowerActionType | null>(null);
  const [appMenuTarget, setAppMenuTarget] = useState<RunningAppCard | null>(null);
  const [appMenuIdx, setAppMenuIdx] = useState(0);
  const [atvStatus, setAtvStatus] = useState<import("../types").AppleTvStreamStatus | null>(null);
  const [atvBusy, setAtvBusy] = useState(false);

  const refreshAtvOverlay = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      setAtvStatus(await api.getAppleTvStreamStatus());
    } catch {
      // ignore
    }
  }, []);

  const toggleAtvOverlay = useCallback(async () => {
    if (atvBusy || !isTauriRuntime()) return;
    ps5Audio.playSelect();
    setAtvBusy(true);
    try {
      if (atvStatus?.running) {
        const st = await api.stopAppleTvStream();
        setAtvStatus(st);
        pushToast({
          title: settings.language === "hu" ? "Apple TV Host leállítva" : "Apple TV Host Stopped",
          kind: "info",
        });
      } else {
        const st = await api.startAppleTvStream();
        setAtvStatus(st);
        pushToast({
          title: settings.language === "hu" ? "Apple TV Host elindult!" : "Apple TV Host Running!",
          subtitle: st.lanIp ? `Moonlight • ${st.lanIp}` : undefined,
          kind: "success",
        });
      }
    } catch (e) {
      pushToast({
        title: settings.language === "hu" ? "Apple TV Host hiba" : "Apple TV Host Error",
        subtitle: String(e),
        kind: "warning",
      });
    } finally {
      setAtvBusy(false);
    }
  }, [atvBusy, atvStatus, pushToast, settings.language]);

  const pairAtvPinOverlay = useCallback(() => {
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title:
        settings.language === "hu"
          ? "Apple TV 4 jegyű Moonlight PIN"
          : "Apple TV 4-Digit Moonlight PIN",
      initialValue: "",
      placeholder: "1234",
      mode: "text",
      onSubmit: async (pin) => {
        setAtvBusy(true);
        try {
          const st = await api.pairAppleTvPin(pin, "Apple TV");
          setAtvStatus(st);
          pushToast({
            title:
              settings.language === "hu"
                ? "Apple TV sikeresen párosítva!"
                : "Apple TV Paired!",
            kind: "success",
          });
        } catch (e) {
          pushToast({
            title:
              settings.language === "hu" ? "PIN párosítás sikertelen" : "PIN Pairing Failed",
            subtitle: String(e),
            kind: "warning",
          });
        } finally {
          setAtvBusy(false);
        }
      },
    });
  }, [openVirtualKeyboard, pushToast, settings.language]);

  const panelRef = useRef<HTMLDivElement | null>(null);
  const expandedPanelRef = useRef<HTMLDivElement | null>(null);
  const wasOpenRef = useRef(false);

  // Build authentic PS5 list of all live apps spawned by PrimeStation!
  const runningApps = useMemo<RunningAppCard[]>(() => {
    const list: RunningAppCard[] = [];
    if (runningGame) {
      const matched = games.find((g) => g.id === runningGame.gameId);
      list.push({
        id: `game:${runningGame.gameId}`,
        kind: "game",
        title: runningGame.title,
        subtitle: t.common.playing,
        coverUrl: resolveAssetUrl(matched?.coverPath) || resolveAssetUrl(matched?.heroPath),
      });
    }
    if (browserRunning) {
      let host = t.browser.title;
      try {
        if (browserCurrentUrl) host = new URL(browserCurrentUrl).hostname.replace(/^www\./, "");
      } catch {
        // keep default
      }
      list.push({
        id: "app:browser",
        kind: "browser",
        title: t.browser.title,
        subtitle: host,
        faviconUrl: browserCurrentUrl || "prime-browser",
      });
    }
    if (runningInstaller) {
      list.push({
        id: `installer:${runningInstaller.gameId}`,
        kind: "installer",
        title: runningInstaller.title,
        subtitle: "ISO Installer",
      });
    }
    return list;
  }, [runningGame, games, browserRunning, browserCurrentUrl, runningInstaller, t]);

  useEffect(() => {
    const justOpened = open && !wasOpenRef.current;
    wasOpenRef.current = open;
    if (open) {
      if (controlCenterInitialPanel === "power") {
        setExpandedPanel("power");
        setFocusArea("panel");
        setPowerConfirm(null);
        const pIdx = dockItems.findIndex((d) => d.id === "power");
        if (pIdx >= 0) setDockIdx(pIdx);
        clearControlCenterInitialPanel();
      } else if (justOpened) {
        setFocusArea(runningApps.length > 0 ? "panel" : "dock");
      }
      if (justOpened) {
        setAppMenuTarget(null);
        void pollSystemAudio();
        void usePrimeStore.getState().pollTelemetry();
        void refreshAtvOverlay();
      }
    } else {
      clearSpatialFocus(panelRef.current);
      setAppMenuTarget(null);
      setExpandedPanel(null);
      setPowerConfirm(null);
    }
  }, [open, controlCenterInitialPanel, clearControlCenterInitialPanel, pollSystemAudio]);

  useEffect(() => {
    if (!open || appMenuTarget) return;
    if (focusArea === "panel") {
      const applyFocus = () => {
        if (!panelRef.current) return;
        const scope = expandedPanel ? expandedPanelRef.current : null;
        resetSpatialMemory(panelRef.current);
        focusPreferredIn(panelRef.current, scope);
      };
      const t1 = window.setTimeout(applyFocus, 35);
      // Secondary verification after Framer Motion enters (only if target not already focused)
      const t2 = window.setTimeout(() => {
        if (!panelRef.current) return;
        const cur = getCurrentSpatialFocus(panelRef.current);
        const scope = expandedPanel ? expandedPanelRef.current : null;
        if (!cur || (scope && !scope.contains(cur))) {
          applyFocus();
        }
      }, 150);
      return () => {
        clearTimeout(t1);
        clearTimeout(t2);
      };
    } else {
      clearSpatialFocus(panelRef.current);
    }
  }, [open, focusArea, expandedPanel, powerConfirm, appMenuTarget]);

  const dockItems: Array<{
    id: DockId;
    label: string;
    icon: React.ComponentType<{ className?: string }>;
    badge?: number;
  }> = [
    { id: "home", label: t.controlCenter.home, icon: Home },
    { id: "widgets", label: t.controlCenter.dashboard, icon: LayoutDashboard },
    { id: "switcher", label: t.controlCenter.switcher, icon: Layers, badge: runningApps.length || undefined },
    { id: "bookmarks", label: t.controlCenter.browser, icon: Globe },
    { id: "downloads", label: t.controlCenter.downloads, icon: Download, badge: transmission.activeCount || undefined },
    { id: "notifications", label: t.controlCenter.notifications, icon: Bell, badge: notifications.length || undefined },
    { id: "sound", label: t.controlCenter.sound, icon: Volume2 },
    { id: "controller", label: t.controlCenter.controller, icon: Gamepad2 },
    {
      id: "appletv",
      label: "Apple TV",
      icon: Tv,
      badge: atvStatus?.running ? 1 : undefined,
    },
    { id: "settings", label: t.common.settings, icon: Settings },
    { id: "power", label: t.controlCenter.power, icon: Power },
  ];

  const handleDismissOverlay = useCallback(() => {
    setExpandedPanel(null);
    setPowerConfirm(null);
    setAppMenuTarget(null);
    if (summonedInGame && runningGame) {
      void returnToGame();
    } else {
      setOpen(false);
    }
  }, [summonedInGame, runningGame, returnToGame, setOpen]);

  const resumeRunningApp = useCallback(
    (app: RunningAppCard) => {
      ps5Audio.playSelect();
      setAppMenuTarget(null);
      setExpandedPanel(null);
      if (app.kind === "game") {
        void returnToGame();
      } else if (app.kind === "browser") {
        setOpen(false);
        setActiveScreen("browser");
      } else {
        setOpen(false);
      }
    },
    [returnToGame, setOpen, setActiveScreen],
  );

  const closeRunningApp = useCallback(
    async (app: RunningAppCard) => {
      ps5Audio.playBack();
      setAppMenuTarget(null);
      if (app.kind === "game") {
        await stopRunningGame();
        pushToast({ title: t.toasts.appClosed, subtitle: app.title, kind: "info" });
      } else if (app.kind === "browser") {
        await closeBrowserApp();
        pushToast({ title: t.browser.browserClosed, kind: "info" });
      } else if (app.kind === "installer") {
        await stopRunningInstaller();
        pushToast({ title: t.toasts.appClosed, subtitle: app.title, kind: "info" });
      }
    },
    [stopRunningGame, closeBrowserApp, stopRunningInstaller, pushToast, t],
  );

  const activateDock = useCallback(
    (id: DockId) => {
      ps5Audio.playSelect();
      if (id === "home") {
        setExpandedPanel(null);
        if (runningGame) unlockPrimeStationInGame();
        else setOpen(false);
        setActiveScreen("home");
        return;
      }
      if (id === "widgets") {
        setExpandedPanel(null);
        if (runningGame) unlockPrimeStationInGame();
        else setOpen(false);
        usePrimeStore.getState().setHomeTab("games");
        usePrimeStore.getState().setSelectedRibbonIndex(0);
        setActiveScreen("home");
        return;
      }
      if (id === "downloads") {
        setExpandedPanel(null);
        if (runningGame) unlockPrimeStationInGame();
        else setOpen(false);
        setActiveScreen("torrents");
        return;
      }
      if (id === "settings") {
        setExpandedPanel(null);
        if (runningGame) unlockPrimeStationInGame();
        else setOpen(false);
        setActiveScreen("settings");
        return;
      }
      setExpandedPanel((prev) => {
        const next = prev === id ? null : id;
        setFocusArea(next ? "panel" : "dock");
        return next;
      });
    },
    [setOpen, setActiveScreen, runningGame, unlockPrimeStationInGame],
  );

  useConsoleInput(
    60,
    open && !virtualKeyboard && !fileBrowser && !addGameModalOpen && !pendingTorrentImport,
    useCallback(
      (action) => {
        if (action === "ps") {
          handleDismissOverlay();
          return true;
        }

        // Authentic PS5 App Options Submenu (OPTIONS on a running app -> Close Application!)
        if (appMenuTarget) {
          if (action === "circle" || action === "options") {
            ps5Audio.playBack();
            setAppMenuTarget(null);
          } else if (action === "up" || action === "down") {
            ps5Audio.playMove();
            setAppMenuIdx((i) => (i === 0 ? 1 : 0));
          } else if (action === "cross") {
            if (appMenuIdx === 0) resumeRunningApp(appMenuTarget);
            else void closeRunningApp(appMenuTarget);
          }
          return true;
        }

        // OPTIONS pressed on any running app card (or when running apps exist) -> open Close App menu!
        if (action === "options" && runningApps.length > 0) {
          const focusedEl = getCurrentSpatialFocus(panelRef.current);
          const focusedAppId = focusedEl?.getAttribute("data-running-app-id");
          const matched =
            runningApps.find((a) => a.id === focusedAppId) ?? runningApps[0];
          if (matched) {
            ps5Audio.playSelect();
            setAppMenuIdx(1); // Highlight "Close Application" immediately like PS5!
            setAppMenuTarget(matched);
            return true;
          }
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
      [
        appMenuTarget,
        appMenuIdx,
        runningApps,
        resumeRunningApp,
        closeRunningApp,
        focusArea,
        powerConfirm,
        expandedPanel,
        dockItems,
        dockIdx,
        handleDismissOverlay,
        activateDock,
      ],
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
          transition={{ duration: 0.16 }}
          onClick={handleDismissOverlay}
          className={`fixed inset-0 z-[100] flex flex-col justify-end items-center pb-7 px-8 overflow-hidden ${
            summonedInGame && runningGame
              ? "bg-gradient-to-t from-black/82 via-black/30 to-black/22"
              : "bg-gradient-to-t from-black/88 via-black/60 to-black/28 backdrop-blur-xl"
          }`}
        >
          {/* Blurred Live Game Frame Backdrop (with automatic blurred game hero fallback — ZERO solid black screen!) */}
          {summonedInGame && runningGame && overlayGameBackdropUrl && (
            <div className="pointer-events-none fixed inset-0 -z-10 overflow-hidden bg-[#040710]">
              <img
                src={overlayGameBackdropUrl}
                alt={runningGame.title}
                className="w-full h-full object-cover scale-[1.06] blur-[18px] brightness-[0.56] saturate-[1.14]"
                draggable={false}
              />
              <div className="absolute inset-0 bg-gradient-to-t from-black/84 via-black/32 to-black/24" />
            </div>
          )}
          {/* Floating Live-Game Status Badge when Overlay floats directly over the paused game! */}
          {summonedInGame && runningGame && (
            <div
              onClick={(e) => e.stopPropagation()}
              className="fixed top-5 right-7 z-[105] flex items-center gap-2.5 px-4 py-2 rounded-full bg-black/68 border border-white/18 backdrop-blur-md shadow-2xl text-xs"
            >
              <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
              <span className="font-semibold text-white max-w-[240px] truncate">
                {runningGame.title}
              </span>
              <span className="text-white/55">•</span>
              <span className="text-sky-200 flex items-center gap-1.5">
                <PSButtonGlyph button="circle" />
                <span>{t.controlCenter.returnToGame}</span>
              </span>
            </div>
          )}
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
            {/* 1. AUTHENTIC PS5 RUNNING APPLICATIONS BAR (Game, PrimeBrowser, ISO Installer) */}
            {runningApps.length > 0 && expandedPanel !== "switcher" && (
              <div
                data-spatial-row="true"
                className="w-full ps5-glass rounded-3xl px-5 py-4 border border-sky-400/25 space-y-2.5"
              >
                <div className="flex items-center justify-between text-xs">
                  <span className="uppercase tracking-[0.2em] text-sky-300 font-semibold flex items-center gap-2">
                    <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse" />
                    {t.controlCenter.runningApps} ({runningApps.length})
                  </span>
                  <span className="text-white/55 flex items-center gap-1.5">
                    <PSButtonGlyph button="options" />
                    <span>{t.controlCenter.pressOptionsToClose}</span>
                  </span>
                </div>

                <div className="flex items-center gap-3 overflow-x-auto no-scrollbar py-0.5">
                  {runningApps.map((app) => (
                    <div
                      key={app.id}
                      className="flex items-center gap-2 rounded-2xl bg-white/[0.08] border border-white/14 p-2 pr-2.5 shrink-0 min-w-[260px] max-w-[340px]"
                    >
                      <button
                        data-running-app-id={app.id}
                        onClick={() => resumeRunningApp(app)}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          setAppMenuIdx(1);
                          setAppMenuTarget(app);
                        }}
                        className="flex items-center gap-3 flex-1 min-w-0 text-left rounded-xl p-1 hover:bg-white/10 transition cursor-pointer"
                      >
                        <div className="w-12 h-12 rounded-xl overflow-hidden bg-sky-500/20 border border-white/15 flex items-center justify-center shrink-0">
                          {app.coverUrl ? (
                            <img src={app.coverUrl} alt={app.title} className="w-full h-full object-cover" />
                          ) : app.kind === "browser" ? (
                            <BrandIcon idOrUrl={app.faviconUrl || "prime-browser"} className="w-7 h-7" />
                          ) : app.kind === "installer" ? (
                            <Disc3 className="w-6 h-6 text-indigo-300 animate-spin" />
                          ) : (
                            <Gamepad2 className="w-6 h-6 text-sky-300" />
                          )}
                        </div>
                        <div className="min-w-0 flex-1">
                          <p className="text-sm font-semibold text-white truncate">{app.title}</p>
                          <p className="text-[11px] text-emerald-300 truncate">{app.subtitle}</p>
                        </div>
                      </button>

                      <button
                        data-running-app-id={app.id}
                        onClick={() => {
                          ps5Audio.playSelect();
                          setAppMenuIdx(1);
                          setAppMenuTarget(app);
                        }}
                        title={t.controlCenter.closeApp}
                        className="w-9 h-9 rounded-xl bg-white/10 hover:bg-rose-500 text-white/80 hover:text-white flex items-center justify-center transition cursor-pointer shrink-0"
                      >
                        <MoreHorizontal className="w-4 h-4" />
                      </button>
                    </div>
                  ))}

                  {runningGame && (
                    <button
                      onClick={() => {
                        setExpandedPanel(null);
                        unlockPrimeStationInGame();
                        setActiveScreen("home");
                      }}
                      className="h-14 px-4 rounded-2xl bg-white/10 hover:bg-white hover:text-slate-950 border border-white/15 text-xs font-semibold flex items-center gap-2 shrink-0 transition cursor-pointer"
                    >
                      <Home className="w-4 h-4" />
                      <span>{t.controlCenter.returnToPrimeStation}</span>
                    </button>
                  )}
                </div>
              </div>
            )}

            {/* 2. EXPANDED PANEL FOR SELECTED DOCK ICON */}
            <div ref={expandedPanelRef} className="w-full flex justify-center">
            <AnimatePresence>
              {expandedPanel === "switcher" && (
                <motion.div
                  key="panel-switcher"
                  initial={{ opacity: 0, y: 20, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 12, scale: 0.96 }}
                  className="w-full max-w-3xl ps5-glass rounded-3xl p-6 space-y-4"
                >
                  <div className="flex items-center justify-between">
                    <h3 className="text-lg font-semibold text-white flex items-center gap-2">
                      <Layers className="w-5 h-5 text-sky-400" />
                      <span>{t.controlCenter.runningApps}</span>
                    </h3>
                    <span className="text-xs text-white/55 flex items-center gap-1.5">
                      <PSButtonGlyph button="options" />
                      <span>{t.controlCenter.pressOptionsToClose}</span>
                    </span>
                  </div>

                  {runningApps.length === 0 ? (
                    <p className="text-sm text-white/50 text-center py-4">
                      {t.controlCenter.noRunningApps}
                    </p>
                  ) : (
                    <div className="space-y-2.5">
                      {runningApps.map((app) => (
                        <div
                          key={app.id}
                          className="p-3.5 rounded-2xl bg-white/[0.07] border border-white/12 flex items-center justify-between gap-4"
                        >
                          <button
                            data-running-app-id={app.id}
                            onClick={() => resumeRunningApp(app)}
                            className="flex items-center gap-3.5 flex-1 min-w-0 text-left rounded-xl p-1 cursor-pointer"
                          >
                            <div className="w-12 h-12 rounded-xl overflow-hidden bg-sky-500/20 border border-white/15 flex items-center justify-center shrink-0">
                              {app.coverUrl ? (
                                <img src={app.coverUrl} alt={app.title} className="w-full h-full object-cover" />
                              ) : app.kind === "browser" ? (
                                <BrandIcon idOrUrl={app.faviconUrl || "prime-browser"} className="w-7 h-7" />
                              ) : (
                                <Gamepad2 className="w-6 h-6 text-sky-300" />
                              )}
                            </div>
                            <div className="min-w-0">
                              <p className="text-base font-semibold text-white truncate">{app.title}</p>
                              <p className="text-xs text-emerald-300 truncate">{app.subtitle}</p>
                            </div>
                          </button>

                          <div className="flex items-center gap-2 shrink-0">
                            <button
                              data-running-app-id={app.id}
                              onClick={() => resumeRunningApp(app)}
                              className="h-9 px-4 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                            >
                              <Play className="w-3.5 h-3.5 fill-current" />
                              <span>{t.controlCenter.switchToApp}</span>
                            </button>
                            <button
                              data-running-app-id={app.id}
                              onClick={() => void closeRunningApp(app)}
                              className="h-9 px-4 rounded-full bg-rose-500/25 hover:bg-rose-500 border border-rose-400/40 text-rose-100 hover:text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                            >
                              <Square className="w-3 h-3 fill-current" />
                              <span>{t.controlCenter.closeApp}</span>
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}

                  {/* Quick Screen Switcher Shortcuts */}
                  <div className="grid grid-cols-3 sm:grid-cols-7 gap-2.5 pt-2 border-t border-white/10">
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
                          className="p-3 rounded-2xl bg-white/8 hover:bg-white hover:text-slate-950 transition flex flex-col items-center gap-1.5 cursor-pointer"
                        >
                          <Icon className="w-5 h-5" />
                          <span className="text-[11px] font-medium truncate max-w-full">
                            {entry.label}
                          </span>
                        </button>
                      );
                    })}
                    {settings.trophies?.enabled !== false && (
                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          setExpandedPanel(null);
                          openTrophyModal(runningGame?.gameId ?? null, Boolean(summonedInGame));
                        }}
                        className="p-3 rounded-2xl bg-amber-400/16 border border-amber-300/30 text-amber-200 hover:bg-amber-300 hover:text-slate-950 transition flex flex-col items-center gap-1.5 cursor-pointer"
                      >
                        <Trophy className="w-5 h-5" />
                        <span className="text-[11px] font-semibold truncate max-w-full">
                          {settings.language === "hu" ? "Trófeák" : "Trophies"}
                        </span>
                      </button>
                    )}
                    <button
                      onClick={() => {
                        const next = !settings.startFullscreen;
                        void updateSettings({ startFullscreen: next });
                        if (isTauriRuntime()) void api.setFullscreen(next);
                      }}
                      className="p-3 rounded-2xl bg-white/8 hover:bg-white hover:text-slate-950 transition flex flex-col items-center gap-1.5 cursor-pointer"
                    >
                      {settings.startFullscreen ? (
                        <Minimize2 className="w-5 h-5" />
                      ) : (
                        <Maximize2 className="w-5 h-5" />
                      )}
                      <span className="text-[11px] font-medium truncate max-w-full">
                        {t.controlCenter.toggleFullscreen}
                      </span>
                    </button>
                  </div>
                </motion.div>
              )}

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
                    <div className="flex items-center gap-2">
                      {browserRunning && (
                        <button
                          onClick={() => void closeBrowserApp()}
                          className="px-3.5 py-2 rounded-full bg-rose-500/20 hover:bg-rose-500 border border-rose-400/35 text-rose-100 hover:text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                        >
                          <Power className="w-3.5 h-3.5" />
                          <span>{t.browser.closeBrowser}</span>
                        </button>
                      )}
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
                  </div>

                  <div className="grid grid-cols-3 sm:grid-cols-4 gap-3 max-h-[260px] overflow-y-auto no-scrollbar p-2">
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
                          style={{
                            background: `linear-gradient(145deg, ${bm.accent || "#0070d1"}cc, #0a1020)`,
                          }}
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
                  {systemAudio && (
                    <div className="pb-4 border-b border-white/10 space-y-3.5">
                      {/* Quick 1-Click Audio Output Switcher (TV HDMI <-> Headset <-> Speakers) */}
                      {systemAudio.devices && systemAudio.devices.length > 0 && (
                        <div className="space-y-2">
                          <div className="flex items-center justify-between gap-2">
                            <span className="text-xs font-bold uppercase tracking-wider text-sky-300 flex items-center gap-1.5">
                              <Headphones className="w-3.5 h-3.5" />
                              <span>
                                {settings.language === "hu"
                                  ? "Hangkimenet váltása (TV / Headset)"
                                  : "Quick Audio Output Switcher"}
                              </span>
                            </span>
                            <button
                              onClick={() => {
                                ps5Audio.playSelect();
                                void pollSystemAudio();
                              }}
                              className="text-[11px] text-white/55 hover:text-white cursor-pointer"
                            >
                              ↻
                            </button>
                          </div>
                          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                            {systemAudio.devices.map((dev) => (
                              <button
                                key={dev.id}
                                onClick={() => {
                                  ps5Audio.playSelect();
                                  void setDefaultAudioOutput(dev.id);
                                }}
                                className={`px-3.5 py-2.5 rounded-2xl border text-left text-xs font-semibold flex items-center justify-between gap-2 transition cursor-pointer ${
                                  dev.isDefault
                                    ? "bg-emerald-500/20 border-emerald-400/55 text-emerald-100"
                                    : "bg-white/[0.06] border-white/12 text-white/80 hover:bg-white/16 hover:text-white"
                                }`}
                              >
                                <span className="truncate">{dev.name}</span>
                                {dev.isDefault && (
                                  <Check className="w-4 h-4 text-emerald-300 shrink-0" />
                                )}
                              </button>
                            ))}
                          </div>
                        </div>
                      )}

                      <div className="flex items-center justify-between gap-3 pt-1">
                        <span className="text-sm font-semibold text-white flex items-center gap-2">
                          {systemAudio.muted ? (
                            <VolumeX className="w-4 h-4 text-rose-400" />
                          ) : (
                            <Volume2 className="w-4 h-4 text-sky-400" />
                          )}
                          {t.controlCenter.systemMasterVolume}
                        </span>
                        <div className="flex items-center gap-2">
                          <span className="text-sky-300 font-semibold text-sm tabular-nums">
                            {systemAudio.muted
                              ? settings.language === "hu"
                                ? "Némítva"
                                : "Muted"
                              : `${systemAudio.volumePercent}%`}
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
                          <button
                            onClick={() => {
                              ps5Audio.playSelect();
                              void toggleSystemMicMute();
                            }}
                            title={
                              settings.language === "hu"
                                ? "Mikrofon némítás (DualSense Mute gombbal is szinkronban)"
                                : "Toggle Microphone Mute (synced with DualSense Mute button)"
                            }
                            className={`px-3 py-1 rounded-full text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition ${
                              systemAudio.micMuted
                                ? "bg-amber-500 text-slate-950"
                                : "bg-white/10 text-white/85 hover:bg-white/20"
                            }`}
                          >
                            {systemAudio.micMuted ? (
                              <MicOff className="w-3.5 h-3.5" />
                            ) : (
                              <Mic className="w-3.5 h-3.5 text-emerald-300" />
                            )}
                            <span>
                              {systemAudio.micMuted
                                ? settings.language === "hu"
                                  ? "Mic némítva"
                                  : "Mic Muted"
                                : settings.language === "hu"
                                  ? "Mic aktív"
                                  : "Mic Live"}
                            </span>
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
                      <span className="text-white/85 flex items-center gap-1.5">
                        <Gamepad2 className="w-4 h-4 text-sky-300" />
                        <span>
                          {settings.language === "hu"
                            ? "Kontroller hangszóró (DualSense / DualShock)"
                            : "Controller Speaker (DualSense / DualShock)"}
                        </span>
                      </span>
                      <span className="text-sky-300 font-semibold tabular-nums">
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
                        if (isTauriRuntime()) void api.setControllerSpeakerVolume(v, true);
                        ps5Audio.playMove();
                        void updateSettings({
                          dualsense: { ...settings.dualsense, speakerVolume: v },
                        });
                      }}
                      className="w-full accent-sky-400"
                    />
                  </div>

                  <div className="flex items-center justify-between">
                    <span className="text-sm text-white/85">{t.controlCenter.uiSoundsEnabled}</span>
                    <button
                      onClick={() =>
                        void updateSettings({
                          uiSoundsEnabled: !(settings.uiSoundsEnabled ?? true),
                        })
                      }
                      className={`px-4 py-1.5 rounded-full text-xs font-semibold cursor-pointer transition ${
                        (settings.uiSoundsEnabled ?? true)
                          ? "bg-sky-500 text-white"
                          : "bg-white/10 text-white/65"
                      }`}
                    >
                      {(settings.uiSoundsEnabled ?? true) ? t.common.on : t.common.off}
                    </button>
                  </div>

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
                      <div
                        className={`w-12 h-12 rounded-2xl border flex items-center justify-center ${
                          inputGlyphs === "xbox"
                            ? "bg-emerald-500/20 border-emerald-400/35 text-emerald-300"
                            : "bg-sky-500/20 border-sky-400/35 text-sky-300"
                        }`}
                      >
                        {inputGlyphs === "xbox" ? (
                          <XboxControllerIcon className="w-7 h-5" />
                        ) : (
                          <DualSenseIcon className="w-7 h-5" />
                        )}
                      </div>
                      <div>
                        <div className="flex items-center gap-2 flex-wrap">
                          <p className="text-base font-semibold text-white">
                            {controller.connected
                              ? controller.name
                              : t.controlCenter.controllerDisconnected}
                          </p>
                          {controller.connected && controller.remoteSource && (
                            <RemoteControllerBadge remoteSource={controller.remoteSource} />
                          )}
                        </div>
                        <p className="text-xs text-white/60">
                          {controller.connected
                            ? controller.remoteSource === "appletv"
                              ? "Apple TV • Moonlight"
                              : controller.remoteSource === "web"
                                ? "Web Companion"
                                : `${
                                    controller.connectionType === "wireless_adapter"
                                      ? "XBOX ADAPTER"
                                      : controller.connectionType.toUpperCase()
                                  } • ${t.controlCenter.battery} ${controller.batteryPercent}%`
                            : t.controlCenter.gamepadFallbackHint}
                        </p>
                      </div>
                    </div>

                    {controller.connected && !controller.remoteSource && (
                      <div className="px-3 py-1.5 rounded-full bg-white/10">
                        <ControllerBatteryBadge
                          percent={controller.batteryPercent}
                          charging={controller.charging}
                          batteryState={controller.batteryState}
                        />
                      </div>
                    )}
                  </div>

                  {controller.connectedControllers && controller.connectedControllers.length >= 2 && (
                    <div className="space-y-2">
                      {controller.connectedControllers.map((ctrl, idx) => (
                        <div
                          key={ctrl.id}
                          className="px-3.5 py-2 rounded-xl bg-white/[0.06] border border-white/10 flex items-center justify-between gap-3 text-xs"
                        >
                          <div className="flex items-center gap-2 min-w-0">
                            <span
                              className="w-2.5 h-2.5 rounded-full shrink-0"
                              style={{
                                backgroundColor: ctrl.lightbarColor || "#0070d1",
                                boxShadow: `0 0 8px ${ctrl.lightbarColor || "#0070d1"}`,
                              }}
                            />
                            <span className="font-bold text-white/70">P{idx + 1}</span>
                            <span className="text-white font-semibold truncate">{ctrl.name}</span>
                            {ctrl.remoteSource && (
                              <RemoteControllerBadge remoteSource={ctrl.remoteSource} compact />
                            )}
                          </div>
                          {!ctrl.remoteSource && ctrl.batteryPercent != null && (
                            <ControllerBatteryBadge
                              percent={ctrl.batteryPercent}
                              charging={ctrl.charging}
                              batteryState={ctrl.batteryState}
                            />
                          )}
                        </div>
                      ))}

                      <div className="flex items-center justify-between gap-2 pt-1">
                        <span className="text-[11px] text-white/60 font-medium">
                          {settings.language === "hu" ? "UI vezérlés:" : "UI Control:"}
                        </span>
                        <div className="flex items-center gap-1.5 flex-wrap">
                          {(
                            [
                              ["both", settings.language === "hu" ? "Mind" : "All"],
                              ...controller.connectedControllers.slice(0, 4).map((_, i) => [
                                `p${i + 1}`,
                                `P${i + 1}`,
                              ]),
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
                              className={`px-3 py-1 rounded-full text-[11px] font-semibold cursor-pointer transition ${
                                (settings.dualsense.primaryControllerMode ?? "both") === mode
                                  ? "bg-white text-slate-950"
                                  : "bg-white/10 text-white/75 hover:bg-white/20"
                              }`}
                            >
                              {label}
                            </button>
                          ))}
                        </div>
                      </div>
                    </div>
                  )}

                  {/* DualSense / DualShock Built-in Speaker Volume (Default 50%) */}
                  <div className="p-3.5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-2">
                    <div className="flex items-center justify-between text-xs">
                      <span className="text-white/85 font-semibold flex items-center gap-1.5">
                        <Volume2 className="w-3.5 h-3.5 text-sky-300" />
                        <span>
                          {settings.language === "hu"
                            ? "Kontroller hangszóró hangerő"
                            : "Controller Speaker Volume"}
                        </span>
                      </span>
                      <span className="text-sky-300 font-bold tabular-nums">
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
                        if (isTauriRuntime()) void api.setControllerSpeakerVolume(v, true);
                        ps5Audio.playMove();
                        void updateSettings({
                          dualsense: { ...settings.dualsense, speakerVolume: v },
                        });
                      }}
                      className="w-full accent-sky-400"
                    />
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

              {expandedPanel === "appletv" && (
                <motion.div
                  ref={expandedPanelRef}
                  key="appletv"
                  initial={{ opacity: 0, y: 18, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 14, scale: 0.96 }}
                  className="ps5-glass rounded-3xl p-5 space-y-4 shadow-2xl"
                >
                  <div className="flex items-center justify-between gap-3">
                    <div className="flex items-center gap-2.5 min-w-0">
                      <Tv className="w-5 h-5 text-sky-400 shrink-0" />
                      <div className="min-w-0">
                        <p className="text-sm font-bold text-white truncate">
                          Apple TV / Moonlight Host
                        </p>
                        <p className="text-xs text-white/60 truncate">
                          {atvStatus?.running
                            ? `${atvStatus.hostName} • ${atvStatus.lanIp} • ${atvStatus.activeEncoder}`
                            : settings.language === "hu"
                              ? "Zéró késleltetésű 4K60/120 Apple TV stream + kontroller"
                              : "Zero-latency 4K60/120 Apple TV stream + controller"}
                        </p>
                      </div>
                    </div>
                    <span
                      className={`px-2.5 py-1 rounded-full text-[11px] font-bold shrink-0 ${
                        atvStatus?.running
                          ? "bg-emerald-500/25 text-emerald-200 border border-emerald-400/40"
                          : "bg-white/10 text-white/65"
                      }`}
                    >
                      {atvStatus?.running
                        ? settings.language === "hu"
                          ? "● FUT"
                          : "● LIVE"
                        : settings.language === "hu"
                          ? "○ KI"
                          : "○ OFF"}
                    </span>
                  </div>

                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                    <button
                      disabled={atvBusy}
                      onClick={() => void toggleAtvOverlay()}
                      className={`py-3 px-4 rounded-2xl text-xs font-extrabold cursor-pointer transition disabled:opacity-50 ${
                        atvStatus?.running
                          ? "bg-rose-500/25 hover:bg-rose-500/40 border border-rose-400/45 text-rose-100"
                          : "bg-emerald-400 hover:bg-emerald-300 text-slate-950"
                      }`}
                    >
                      {atvBusy
                        ? "..."
                        : atvStatus?.running
                          ? settings.language === "hu"
                            ? "⏹ Apple TV Host leállítása"
                            : "⏹ Stop Apple TV Host"
                          : settings.language === "hu"
                            ? "▶ Apple TV Host indítása"
                            : "▶ Start Apple TV Host"}
                    </button>

                    <button
                      disabled={atvBusy || !atvStatus?.running}
                      onClick={pairAtvPinOverlay}
                      className="py-3 px-4 rounded-2xl bg-sky-500/25 hover:bg-sky-500/35 border border-sky-400/45 text-sky-100 text-xs font-extrabold cursor-pointer transition disabled:opacity-40"
                    >
                      {settings.language === "hu"
                        ? "🔗 4 jegyű Apple TV PIN"
                        : "🔗 Pair 4-Digit Apple TV PIN"}
                    </button>
                  </div>

                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      if (runningGame) unlockPrimeStationInGame();
                      else setOpen(false);
                      openSettingsCategory("web_portal");
                    }}
                    className="w-full py-2.5 rounded-2xl bg-white/10 hover:bg-white hover:text-slate-950 text-white text-xs font-bold cursor-pointer transition"
                  >
                    {settings.language === "hu"
                      ? "⚙ Teljes Apple TV és Streaming beállítások"
                      : "⚙ Full Apple TV & Streaming Settings"}
                  </button>
                </motion.div>
              )}

              {expandedPanel === "power" && (
                <motion.div
                  key="panel-power"
                  initial={{ opacity: 0, y: 20, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 12, scale: 0.96 }}
                  className="w-full max-w-xl ps5-glass rounded-3xl p-6 space-y-4"
                >
                  <div className="flex items-center justify-between gap-3">
                    <h3 className="text-lg font-semibold text-white flex items-center gap-2.5">
                      <Power className="w-5 h-5 text-rose-400" />
                      <span>{t.controlCenter.powerTitle}</span>
                    </h3>
                    <button
                      data-ctrl-skip="true"
                      onClick={handleDismissOverlay}
                      aria-label={t.common.close}
                      className="w-8 h-8 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center text-white/80 hover:text-white transition cursor-pointer"
                    >
                      <X className="w-4 h-4" />
                    </button>
                  </div>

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
                          data-default-focus="true"
                          onClick={() => {
                            const act = powerConfirm;
                            setPowerConfirm(null);
                            setOpen(false);
                            if (act) void usePrimeStore.getState().exitAppWithBackup(act);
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
                      {/* Primary PrimeStation Logout (Switch Profile), App Exit & Minimize Controls */}
                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          void usePrimeStore.getState().logoutToProfilePicker();
                        }}
                        className="w-full px-4 py-3.5 rounded-2xl bg-sky-500/20 text-sky-100 border border-sky-400/40 hover:bg-sky-400 hover:text-slate-950 transition flex items-center justify-between gap-3 text-sm font-semibold cursor-pointer"
                      >
                        <span className="flex items-center gap-3">
                          <LogOut className="w-4 h-4 shrink-0" />
                          <span>
                            {settings.language === "hu"
                              ? "Kijelentkezés / Profilváltás (Mentések mentése)"
                              : "Sign Out / Switch Profile (Backup Saves)"}
                          </span>
                        </span>
                        <span className="text-xs opacity-75">{settings.userName}</span>
                      </button>

                      <div className="grid grid-cols-2 gap-2.5">
                        <button
                          onClick={() => {
                            if (isTauriRuntime()) void usePrimeStore.getState().exitAppWithBackup();
                            else setOpen(false);
                          }}
                          className="px-4 py-3.5 rounded-2xl bg-rose-500/22 text-rose-100 border border-rose-400/40 hover:bg-rose-500 hover:text-white transition flex items-center gap-3 text-sm font-semibold cursor-pointer"
                        >
                          <LogOut className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.exitApp}</span>
                        </button>
                        <button
                          onClick={() => {
                            if (isTauriRuntime()) void api.minimizeApp();
                            setOpen(false);
                          }}
                          className="px-4 py-3.5 rounded-2xl bg-white/10 hover:bg-white hover:text-slate-950 border border-white/15 transition flex items-center gap-3 text-sm font-semibold cursor-pointer"
                        >
                          <Minimize2 className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.minimizeDesktop}</span>
                        </button>
                      </div>

                      {/* PC System Power Controls */}
                      <div className="grid grid-cols-2 gap-2.5 pt-3 border-t border-white/10">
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
                          data-default-focus="true"
                          onClick={() => setPowerConfirm("shutdown")}
                          className="px-4 py-3.5 rounded-2xl bg-rose-500/15 text-rose-100 border border-rose-400/25 hover:bg-rose-500 hover:text-white transition flex items-center gap-3 text-sm font-semibold cursor-pointer"
                        >
                          <Power className="w-4 h-4 shrink-0" />
                          <span>{t.controlCenter.shutdownPc}</span>
                        </button>
                      </div>
                    </>
                  )}
                </motion.div>
              )}
            </AnimatePresence>
            </div>

            {/* 3. DEFAULT OVERLAY OVERVIEW: RECENT NOTIFICATIONS + ENRICHED CPU/GPU/VRAM & DIAGNOSTIC OVERLAY TOGGLE */}
            {!expandedPanel && (
              <div className="w-full space-y-3">
                {notifications.length > 0 && (
                  <div
                    data-spatial-row="true"
                    className="ps5-glass rounded-3xl px-5 py-3.5 flex items-center justify-between gap-4"
                  >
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

                {/* Enriched Live CPU / GPU / VRAM Bar + 1-Click Diagnostic Overlay Checkbox */}
                <div
                  data-spatial-row="true"
                  className="ps5-glass rounded-3xl px-5 py-3 flex items-center justify-between gap-3 flex-wrap"
                >
                  <div className="flex items-center gap-3 flex-wrap text-xs tabular-nums">
                    <Activity className="w-4 h-4 text-emerald-400 shrink-0" />
                    <div className="flex items-center gap-1.5">
                      <span className="text-sky-300 font-semibold">CPU</span>
                      <span className="font-semibold text-white">
                        {telemetry ? `${Math.round(telemetry.cpuUsagePercent)}%` : "—"}
                        {telemetry?.cpuTempC != null ? ` • ${Math.round(telemetry.cpuTempC)}°C` : ""}
                      </span>
                    </div>

                    <span className="text-white/25">|</span>

                    <div className="flex items-center gap-1.5">
                      <span className="text-emerald-300 font-semibold">GPU</span>
                      <span className="font-semibold text-white">
                        {telemetry?.gpuUsagePercent != null
                          ? `${Math.round(telemetry.gpuUsagePercent)}%`
                          : "—"}
                        {telemetry?.gpuTempC != null ? ` • ${Math.round(telemetry.gpuTempC)}°C` : ""}
                      </span>
                    </div>

                    {telemetry?.gpuVramTotalMb != null && telemetry.gpuVramTotalMb > 0 && (
                      <>
                        <span className="text-white/25">|</span>
                        <div className="flex items-center gap-1.5">
                          <span className="text-amber-300 font-semibold">VRAM</span>
                          <span className="font-semibold text-white">
                            {telemetry.gpuVramUsedMb ?? 0} / {telemetry.gpuVramTotalMb} MB
                          </span>
                        </div>
                      </>
                    )}
                  </div>

                  {/* Instant Replay DVR + Diagnostic Overlay (OSD) 1-Click Checkboxes + Settings Shortcut */}
                  <div className="flex items-center gap-2 flex-wrap shrink-0">
                    {(() => {
                      const cap = settings.capture;
                      const dvrOn = Boolean(cap?.instantReplayEnabled);
                      const isHu = settings.language === "hu";
                      const dur = cap?.replayDurationSecs ?? 30;
                      return (
                        <button
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              capture: {
                                ...(settings.capture ?? {
                                  screenshotEnabled: true,
                                  screenshotResolution: "native",
                                  screenshotFormat: "png",
                                  screenshotJpgQuality: 92,
                                  instantReplayEnabled: false,
                                  replayDurationSecs: 30,
                                  replayQuality: "1080p60",
                                  replayBitrateMbps: 0,
                                  replayCacheMode: "disk",
                                  replayCacheMaxMb: 512,
                                  replayEncoder: "auto",
                                  replayCodec: "h264",
                                  replayPreset: "fast",
                                  replayRateControl: "cbr",
                                  mediaDir: "",
                                  autoUploadToVault: false,
                                  deleteLocalAfterUpload: false,
                                }),
                                instantReplayEnabled: !dvrOn,
                              },
                            });
                          }}
                          className={`h-9 px-3.5 rounded-2xl border text-xs font-semibold flex items-center gap-2.5 transition cursor-pointer ${
                            dvrOn
                              ? "bg-fuchsia-500/22 border-fuchsia-400/55 text-fuchsia-100 hover:bg-fuchsia-500/32"
                              : "bg-white/[0.07] border-white/15 text-white/80 hover:bg-white/16 hover:text-white"
                          }`}
                        >
                          <span
                            className={`w-4 h-4 rounded-md border flex items-center justify-center transition ${
                              dvrOn
                                ? "bg-fuchsia-400 border-fuchsia-300 text-slate-950"
                                : "bg-black/40 border-white/35 text-transparent"
                            }`}
                          >
                            <Check className="w-3 h-3 stroke-[3]" />
                          </span>
                          <Film className="w-3.5 h-3.5 text-fuchsia-300" />
                          <span>{isHu ? "Instant Replay DVR" : "Instant Replay DVR"}</span>
                          <span className="px-1.5 py-0.5 rounded-md bg-black/35 text-[10px] text-white/75">
                            {dvrOn ? (isHu ? `BE • ${dur}mp` : `ON • ${dur}s`) : isHu ? "KI" : "OFF"}
                          </span>
                        </button>
                      );
                    })()}

                    {(() => {
                      const diag = settings.diagnosticOverlay;
                      const isOn = Boolean(diag?.enabled);
                      const isHu = settings.language === "hu";
                      const modeTag =
                        diag?.mode === "discreet"
                          ? isHu
                            ? "Diszkrét"
                            : "Discreet"
                          : diag?.mode === "detailed"
                            ? isHu
                              ? "Részletes"
                              : "Detailed"
                            : isHu
                              ? "Normál"
                              : "Normal";
                      return (
                        <button
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              diagnosticOverlay: {
                                ...(settings.diagnosticOverlay ?? {
                                  enabled: false,
                                  mode: "normal",
                                  position: "top_left",
                                  discreetLayout: "horizontal",
                                  scale: 1.0,
                                  bgColor: "#060912",
                                  bgOpacity: 42,
                                  visibility: "always",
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
                                }),
                                enabled: !isOn,
                              },
                            });
                          }}
                          className={`h-9 px-3.5 rounded-2xl border text-xs font-semibold flex items-center gap-2.5 transition cursor-pointer ${
                            isOn
                              ? "bg-emerald-500/22 border-emerald-400/55 text-emerald-100 hover:bg-emerald-500/32"
                              : "bg-white/[0.07] border-white/15 text-white/80 hover:bg-white/16 hover:text-white"
                          }`}
                        >
                          <span
                            className={`w-4 h-4 rounded-md border flex items-center justify-center transition ${
                              isOn
                                ? "bg-emerald-400 border-emerald-300 text-slate-950"
                                : "bg-black/40 border-white/35 text-transparent"
                            }`}
                          >
                            <Check className="w-3 h-3 stroke-[3]" />
                          </span>
                          <Gauge className="w-3.5 h-3.5 text-sky-300" />
                          <span>
                            {isHu ? "Diagnosztikus Overlay" : "Diagnostic Overlay"}
                          </span>
                          <span className="px-1.5 py-0.5 rounded-md bg-black/35 text-[10px] text-white/75">
                            {modeTag}
                          </span>
                        </button>
                      );
                    })()}

                    <button
                      disabled={atvBusy}
                      onClick={() => void toggleAtvOverlay()}
                      className={`h-9 px-3.5 rounded-2xl border text-xs font-semibold flex items-center gap-2 transition cursor-pointer disabled:opacity-50 ${
                        atvStatus?.running
                          ? "bg-sky-500/25 border-sky-400/55 text-sky-100 hover:bg-sky-500/35"
                          : "bg-white/[0.07] border-white/15 text-white/80 hover:bg-white/16 hover:text-white"
                      }`}
                    >
                      <Tv className="w-3.5 h-3.5 text-sky-300" />
                      <span>Apple TV</span>
                      <span className="px-1.5 py-0.5 rounded-md bg-black/35 text-[10px] text-white/80">
                        {atvBusy
                          ? "..."
                          : atvStatus?.running
                            ? settings.language === "hu"
                              ? "BE"
                              : "ON"
                            : settings.language === "hu"
                              ? "KI"
                              : "OFF"}
                      </span>
                    </button>

                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        if (runningGame) unlockPrimeStationInGame();
                        else setOpen(false);
                        openSettingsCategory("overlay");
                      }}
                      title={
                        settings.language === "hu"
                          ? "Diagnosztikus Overlay testreszabása"
                          : "Customize Diagnostic Overlay"
                      }
                      className="w-9 h-9 rounded-2xl bg-white/[0.08] hover:bg-white hover:text-slate-950 border border-white/14 text-white/80 flex items-center justify-center transition cursor-pointer"
                    >
                      <Settings className="w-4 h-4" />
                    </button>
                  </div>
                </div>

                <div
                  data-spatial-row="true"
                  className="flex items-center gap-3 flex-wrap justify-center"
                >
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      if (runningGame) unlockPrimeStationInGame();
                      else setOpen(false);
                      setActiveScreen("torrents");
                    }}
                    className="ps5-glass rounded-2xl px-4 py-2 flex items-center gap-3 text-xs hover:border-sky-400/50 transition cursor-pointer"
                  >
                    <Download className="w-4 h-4 text-sky-400" />
                    <span className="text-white/60">PrimeTorrent</span>
                    <span className="font-semibold text-white tabular-nums">
                      {transmission.connected
                        ? `↓ ${formatSpeed(transmission.downloadSpeed)} • ↑ ${formatSpeed(transmission.uploadSpeed)} • ${transmission.activeCount}`
                        : t.media.offline}
                    </span>
                  </button>
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      if (runningGame) unlockPrimeStationInGame();
                      else setOpen(false);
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
                      if (runningGame) unlockPrimeStationInGame();
                      else setOpen(false);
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
            {t.controlCenter.holdPsHint} • PrimeStation v1.1.0 • PrimeStation 2027 © Adam &quot;ad1k4h&quot; Kecskes
          </p>

          {/* Authentic PS5 Floating OPTIONS Context Menu for Closing a Running Application */}
          <AnimatePresence>
            {appMenuTarget && (
              <motion.div
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                onClick={(e) => {
                  e.stopPropagation();
                  setAppMenuTarget(null);
                }}
                className="fixed inset-0 z-[120] bg-black/55 backdrop-blur-md flex items-center justify-center p-6"
              >
                <motion.div
                  initial={{ scale: 0.9, y: 16 }}
                  animate={{ scale: 1, y: 0 }}
                  exit={{ scale: 0.9, y: 16 }}
                  onClick={(e) => e.stopPropagation()}
                  className="w-full max-w-sm ps5-glass rounded-3xl p-6 space-y-4 border border-white/20 shadow-[0_24px_80px_rgba(0,0,0,0.9)]"
                >
                  <div className="flex items-center justify-between gap-3">
                    <div className="min-w-0">
                      <p className="text-[11px] uppercase tracking-[0.2em] text-sky-300 font-semibold">
                        {t.common.options}
                      </p>
                      <h3 className="text-lg font-semibold text-white truncate mt-0.5">
                        {appMenuTarget.title}
                      </h3>
                    </div>
                    <button
                      onClick={() => setAppMenuTarget(null)}
                      className="w-8 h-8 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center cursor-pointer"
                    >
                      <X className="w-4 h-4" />
                    </button>
                  </div>

                  <div className="space-y-2">
                    <button
                      onMouseEnter={() => setAppMenuIdx(0)}
                      onClick={() => resumeRunningApp(appMenuTarget)}
                      className={`w-full px-4 py-3.5 rounded-2xl flex items-center gap-3 text-sm font-semibold transition cursor-pointer ${
                        appMenuIdx === 0
                          ? "bg-white text-slate-950 ps5-focus-ring"
                          : "bg-white/8 text-white/85 hover:bg-white/15"
                      }`}
                    >
                      <Play className="w-4 h-4 fill-current" />
                      <span>{t.controlCenter.switchToApp}</span>
                    </button>
                    <button
                      onMouseEnter={() => setAppMenuIdx(1)}
                      onClick={() => void closeRunningApp(appMenuTarget)}
                      className={`w-full px-4 py-3.5 rounded-2xl flex items-center gap-3 text-sm font-semibold transition cursor-pointer ${
                        appMenuIdx === 1
                          ? "bg-rose-500 text-white ps5-focus-ring"
                          : "bg-rose-500/18 text-rose-200 hover:bg-rose-500/30"
                      }`}
                    >
                      <Power className="w-4 h-4" />
                      <span>{t.controlCenter.closeApp}</span>
                    </button>
                  </div>
                </motion.div>
              </motion.div>
            )}
          </AnimatePresence>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
