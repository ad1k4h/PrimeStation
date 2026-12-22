import React, { useCallback, useEffect, useState } from "react";
import { AnimatePresence, MotionConfig } from "framer-motion";
import { AddGameModal } from "./components/AddGameModal";
import { AmbientBackdrop } from "./components/AmbientBackdrop";
import { BootSplash } from "./components/BootSplash";
import { BrowserScreen } from "./components/BrowserScreen";
import { ControlCenter } from "./components/ControlCenter";
import { DonateModal } from "./components/DonateModal";
import { FileBrowserModal } from "./components/FileBrowserModal";
import { GameLibraryScreen } from "./components/GameLibraryScreen";
import { GameOptionsModal } from "./components/GameOptionsModal";
import { HomeScreen } from "./components/HomeScreen";
import { SearchOverlay } from "./components/SearchOverlay";
import { SettingsScreen } from "./components/SettingsScreen";
import { ToastContainer } from "./components/ToastContainer";
import { TorrentDestModal } from "./components/TorrentDestModal";
import { TransmissionScreen } from "./components/TransmissionScreen";
import { VirtualKeyboard } from "./components/VirtualKeyboard";
import { getTranslations } from "./i18n";
import {
  controllerBus,
  startGlobalControllerListeners,
  useConsoleInput,
} from "./input/controllerEngine";
import { api, isTauriRuntime, safeListen } from "./lib/tauri";
import { usePrimeStore } from "./store/usePrimeStore";
import type { ControllerStatus, Game, RunningGameInfo } from "./types";

export function App() {
  const initialize = usePrimeStore((s) => s.initialize);
  const initialized = usePrimeStore((s) => s.initialized);
  const bootComplete = usePrimeStore((s) => s.bootComplete);
  const setBootComplete = usePrimeStore((s) => s.setBootComplete);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const setControlCenterOpen = usePrimeStore((s) => s.setControlCenterOpen);
  const settings = usePrimeStore((s) => s.settings);

  const [bgHero, setBgHero] = useState<string | null>(null);
  const [bgAccent, setBgAccent] = useState<string>("#0070d1");

  const handleBackgroundChange = useCallback((heroUrl: string | null, accent: string) => {
    setBgHero(heroUrl);
    setBgAccent(accent);
  }, []);

  const handleBootFinish = useCallback(() => {
    setBootComplete(true);
  }, [setBootComplete]);

  const perf = settings.performance;
  const inGameLowPower = Boolean(runningGame) && !controlCenterOpen && (perf?.gameModeEnabled ?? true);
  const disableAnimations =
    (inGameLowPower && (perf?.pauseAnimationsInGame ?? true)) || Boolean(perf?.ecoModeAlways);
  const disableBlur =
    (inGameLowPower && (perf?.disableBlurInGame ?? true)) || Boolean(perf?.ecoModeAlways);

  // Apply live Appearance & Game Performance Mode settings globally to CSS root
  useEffect(() => {
    const ap = settings.appearance;
    if (!ap) return;
    const root = document.documentElement;
    root.style.setProperty("--ps-accent", ap.accentColor || "#0070d1");
    root.style.setProperty(
      "--ps-glass-blur",
      ap.glassBlur === "subtle" ? "14px" : ap.glassBlur === "frosted" ? "44px" : "30px",
    );
    root.dataset.cardSheen = ap.enableCardSheen ? "on" : "off";
    root.dataset.focusPulse = ap.enableFocusPulse ? "on" : "off";
    root.dataset.perfNoAnim = disableAnimations ? "on" : "off";
    root.dataset.perfNoBlur = disableBlur ? "on" : "off";
  }, [settings.appearance, disableAnimations, disableBlur]);

  // Synchronize controller engine & Rust DualSense/process priority throttling while a game is running
  useEffect(() => {
    controllerBus.setInGameLowPower(
      inGameLowPower && (perf?.reduceControllerPollingInGame ?? true),
    );
    if (isTauriRuntime() && runningGame) {
      void api.setInGameOverlayActive(controlCenterOpen);
    }
  }, [inGameLowPower, controlCenterOpen, runningGame, perf]);

  // Boot PrimeStation store & backend sync
  useEffect(() => {
    void initialize();
  }, [initialize]);

  // Global DualSense HID + Web Gamepad API + Keyboard listeners + Tauri backend event streams
  useEffect(() => {
    const stopControllers = startGlobalControllerListeners((connected, name) => {
      const store = usePrimeStore.getState();
      if (!store.controller.isDualsense) {
        store.setController({
          connected,
          name: connected ? name : "",
          controllerType: connected ? "gamepad" : "none",
          isDualsense: name.toLowerCase().includes("dualsense") || name.toLowerCase().includes("054c"),
          connectionType: connected ? "gamepad" : "none",
          batteryPercent: 100,
          charging: false,
          batteryState: "unknown",
          lightbarColor: "#0070d1",
        });
      }
    });

    const unlisteners: Array<() => void> = [];

    void safeListen<Game[]>("games-updated", (list) => {
      usePrimeStore.getState().setGames(list);
    }).then((u) => unlisteners.push(u));

    void safeListen<ControllerStatus>("dualsense-status", (status) => {
      const prevConnected = usePrimeStore.getState().controller.connected;
      controllerBus.setNativeDualSenseActive(status.connected);
      usePrimeStore.getState().setController(status);
      if (status.connected && !prevConnected) {
        const t = getTranslations(usePrimeStore.getState().settings.language);
        usePrimeStore.getState().pushToast({
          title: t.toasts.controllerConnected,
          subtitle: `${status.name} • ${status.batteryPercent}%`,
          kind: "controller",
        });
      }
    }).then((u) => unlisteners.push(u));

    void safeListen<RunningGameInfo>("game-started", (info) => {
      usePrimeStore.getState().setRunningGame(info);
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("game-exited", () => {
      usePrimeStore.getState().setRunningGame(null);
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("browser-url-changed", (url) => {
      usePrimeStore.getState().setBrowserCurrentUrl(url);
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("browser-opened", () => {
      usePrimeStore.getState().setBrowserRunning(true);
    }).then((u) => unlisteners.push(u));

    void safeListen<boolean>("browser-closed", () => {
      usePrimeStore.getState().setBrowserRunning(false);
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("browser-magnet", (magnet) => {
      const st = usePrimeStore.getState();
      const t = getTranslations(st.settings.language);
      st.pushToast({
        title: t.browser.magnetIntercepted,
        subtitle: magnet.slice(0, 60),
        kind: "download",
      });
      st.requestTorrentImport({
        kind: "magnet",
        value: magnet,
        label: magnet.slice(0, 80),
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("game-auto-imported", (gameTitle) => {
      const st = usePrimeStore.getState();
      const t = getTranslations(st.settings.language);
      st.pushToast({
        title: t.toasts.autoImported,
        subtitle: gameTitle,
        kind: "success",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<boolean>("ps-long-overlay", () => {
      usePrimeStore.getState().openInGameOverlay();
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("torrent-completed", (torrentName) => {
      const st = usePrimeStore.getState();
      const t = getTranslations(st.settings.language);
      st.pushToast({
        title: t.toasts.torrentCompleted,
        subtitle: torrentName,
        kind: "download",
      });
      void st.pollTransmission();
    }).then((u) => unlisteners.push(u));

    void safeListen<RunningGameInfo>("iso-installer-started", (info) => {
      const st = usePrimeStore.getState();
      const t = getTranslations(st.settings.language);
      st.setRunningInstaller(info);
      st.pushToast({
        title: t.toasts.installerStarted,
        subtitle: info.title,
        kind: "info",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("iso-installer-finished", (isoPath) => {
      const st = usePrimeStore.getState();
      st.setRunningInstaller(null);
      if (isoPath) {
        const t = getTranslations(st.settings.language);
        st.pushToast({
          title: t.toasts.installerFinished,
          subtitle: t.toasts.installerFinishedSub,
          kind: "success",
        });
        st.openAddGameModal();
      }
    }).then((u) => unlisteners.push(u));

    void safeListen<number>("update-download-progress", (pct) => {
      usePrimeStore.getState().setUpdateProgress(pct);
    }).then((u) => unlisteners.push(u));

    // Periodic background PrimeTorrent telemetry & completion poller (respects Game Performance Mode!)
    let txTick = 0;
    const txTimer = window.setInterval(() => {
      txTick += 1;
      const st = usePrimeStore.getState();
      const pf = st.settings.performance;
      if (st.runningGame && !st.controlCenterOpen && pf?.gameModeEnabled) {
        if (pf.pauseTorrentsInGame) return;
        if (pf.reduceTorrentPollingInGame && txTick % 6 !== 0) return;
      }
      void st.pollTransmission();
    }, 4000);

    // Live hardware CPU/GPU temperature & RAM telemetry poller (2.5s; suspended automatically in-game!)
    const telTimer = window.setInterval(() => {
      const st = usePrimeStore.getState();
      const pf = st.settings.performance;
      const suspendInGame =
        Boolean(st.runningGame) &&
        !st.controlCenterOpen &&
        (pf?.gameModeEnabled ?? true) &&
        (pf?.suspendDashboardInGame ?? true);
      if (suspendInGame) return;
      const w = st.settings.widgets;
      const needsTelemetry =
        w.showPerformance ||
        w.topBarCpuTemp ||
        w.topBarGpuTemp ||
        w.topBarRam ||
        st.activeScreen === "settings" ||
        st.controlCenterOpen;
      if (needsTelemetry) {
        void st.pollTelemetry();
      }
    }, 2500);

    // Live network status poller (8s; suspended automatically in-game!)
    const netTimer = window.setInterval(() => {
      const st = usePrimeStore.getState();
      const pf = st.settings.performance;
      const suspendInGame =
        Boolean(st.runningGame) &&
        !st.controlCenterOpen &&
        (pf?.gameModeEnabled ?? true) &&
        (pf?.suspendDashboardInGame ?? true);
      if (!suspendInGame) {
        void st.pollNetwork();
      }
    }, 8000);

    // Prevent accidental WebView reload/back-navigation shortcuts (which could restart the console UI!) + F11 toggle
    const onKey = (e: KeyboardEvent) => {
      if (
        e.key === "F5" ||
        ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r") ||
        (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight"))
      ) {
        e.preventDefault();
        return;
      }
      if (e.key === "F11" && isTauriRuntime()) {
        e.preventDefault();
        const next = !usePrimeStore.getState().settings.startFullscreen;
        void usePrimeStore.getState().updateSettings({ startFullscreen: next });
        void api.setFullscreen(next);
      }
    };
    const preventNav = (e: Event) => e.preventDefault();
    window.addEventListener("keydown", onKey);
    window.addEventListener("dragover", preventNav);
    window.addEventListener("drop", preventNav);

    return () => {
      stopControllers();
      unlisteners.forEach((u) => u());
      clearInterval(txTimer);
      clearInterval(telTimer);
      clearInterval(netTimer);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("dragover", preventNav);
      window.removeEventListener("drop", preventNav);
    };
  }, []);

  // Global PS Button -> Toggle PS5 Control Center from ANY screen!
  useConsoleInput(
    55,
    bootComplete,
    useCallback(
      (action) => {
        if (action === "ps") {
          setControlCenterOpen(!controlCenterOpen);
          return true;
        }
        return false;
      },
      [controlCenterOpen, setControlCenterOpen],
    ),
  );

  return (
    <MotionConfig reducedMotion={disableAnimations ? "always" : "user"}>
      <div className="relative w-screen h-screen overflow-hidden bg-[#05070e] text-white">
        {/* Living Hero Art + Bokeh Ambient Canvas (completely halted during Game Performance Mode / Eco Mode!) */}
        <AmbientBackdrop
          heroUrl={activeScreen === "home" ? bgHero : null}
          accentColor={bgAccent}
          dimmed={activeScreen !== "home" || controlCenterOpen}
          paused={disableAnimations || Boolean(runningGame) || activeScreen === "browser"}
          ultraLight={disableAnimations}
        />

      {/* Cold Boot Splash Sequence (startup controlled by store init; also supports Settings 4K preview) */}
      <AnimatePresence>
        {initialized && !bootComplete && <BootSplash onFinish={handleBootFinish} />}
      </AnimatePresence>

      {/* Active Console Screen */}
      {initialized && (
        <AnimatePresence mode="wait">
          {activeScreen === "home" && (
            <HomeScreen key="screen-home" onBackgroundChange={handleBackgroundChange} />
          )}
          {activeScreen === "library" && <GameLibraryScreen key="screen-library" />}
          {activeScreen === "browser" && <BrowserScreen key="screen-browser" />}
          {activeScreen === "torrents" && <TransmissionScreen key="screen-torrents" />}
          {activeScreen === "settings" && <SettingsScreen key="screen-settings" />}
          {activeScreen === "search" && <SearchOverlay key="screen-search" />}
        </AnimatePresence>
      )}

      {/* Overlays & Modals */}
      <ControlCenter />
      <AddGameModal />
      <TorrentDestModal />
      <DonateModal />
      <GameOptionsModal />
      <FileBrowserModal />
      <VirtualKeyboard />
      <ToastContainer />
      </div>
    </MotionConfig>
  );
}

export default App;
