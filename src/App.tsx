import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, MotionConfig } from "framer-motion";
import { AddGameModal } from "./components/AddGameModal";
import { AmbientBackdrop } from "./components/AmbientBackdrop";
import { BootSplash } from "./components/BootSplash";
import { BrowserScreen } from "./components/BrowserScreen";
import { ControlCenter } from "./components/ControlCenter";
import { DonateModal } from "./components/DonateModal";
import { FileBrowserModal } from "./components/FileBrowserModal";
import { GameErrorModal } from "./components/GameErrorModal";
import { GameLaunchOverlay } from "./components/GameLaunchOverlay";
import { GameLibraryScreen } from "./components/GameLibraryScreen";
import { GameOptionsModal } from "./components/GameOptionsModal";
import { HardwareUpgradeModal } from "./components/HardwareUpgradeModal";
import { HomeScreen } from "./components/HomeScreen";
import { MetadataPickerModal } from "./components/MetadataPickerModal";
import { OnboardingWizard } from "./components/OnboardingWizard";
import { SearchOverlay } from "./components/SearchOverlay";
import { SettingsScreen } from "./components/SettingsScreen";
import { TelemetryHistoryModal } from "./components/TelemetryHistoryModal";
import { TileCropEditorModal } from "./components/TileCropEditorModal";
import { ExePickerModal } from "./components/ExePickerModal";
import { FeatureSetupModal } from "./components/FeatureSetupModal";
import { MediaGalleryScreen } from "./components/MediaGalleryScreen";
import { OledBurnInOverlay } from "./components/OledBurnInOverlay";
import { ProfileSwitcherModal } from "./components/ProfileSwitcherModal";
import { ProfileSyncOverlay } from "./components/ProfileSyncOverlay";
import { ToastContainer } from "./components/ToastContainer";
import { TrophyListModal } from "./components/TrophyListModal";
import { TorrentDestModal } from "./components/TorrentDestModal";
import { TransmissionScreen } from "./components/TransmissionScreen";
import { UpdateModal } from "./components/UpdateModal";
import { VideoPlayerModal } from "./components/VideoPlayerModal";
import { VirtualKeyboard } from "./components/VirtualKeyboard";
import { ps5Audio } from "./audio/ps5Audio";
import { getTranslations } from "./i18n";
import {
  controllerBus,
  formatHoldSeconds,
  formatMouseModeCombo,
  startGlobalControllerListeners,
  useConsoleInput,
} from "./input/controllerEngine";
import { api, isTauriRuntime, safeListen } from "./lib/tauri";
import { usePrimeStore } from "./store/usePrimeStore";
import type {
  BrowserTorrentDownloadedPayload,
  ControllerBatteryAlertPayload,
  ControllerChargerPayload,
  ControllerHoldProgressPayload,
  ControllerStatus,
  ControllerTakeoverPayload,
  Game,
  GameErrorDialogPayload,
  HardwareChangeEvent,
  InputGlyphFamily,
  RunningGameInfo,
} from "./types";

export function App() {
  const initialize = usePrimeStore((s) => s.initialize);
  const initialized = usePrimeStore((s) => s.initialized);
  const bootComplete = usePrimeStore((s) => s.bootComplete);
  const setBootComplete = usePrimeStore((s) => s.setBootComplete);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const gameErrorDialogs = usePrimeStore((s) => s.gameErrorDialogs);
  const runningInstaller = usePrimeStore((s) => s.runningInstaller);
  const stopRunningInstaller = usePrimeStore((s) => s.stopRunningInstaller);
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const inGameUiUnlocked = usePrimeStore((s) => s.inGameUiUnlocked);
  const [desktopMouse, setDesktopMouse] = useState<{ active: boolean; forced: boolean }>({
    active: false,
    forced: false,
  });
  const [physicalMouseVisible, setPhysicalMouseVisible] = useState(false);
  const desktopMouseActiveRef = useRef(false);
  const physicalMouseVisibleRef = useRef(false);
  const physicalAutoHidRef = useRef(false);
  const runningInstallerRef = useRef(false);
  const inGameLockedRef = useRef(false);
  const cursorAutoHideRef = useRef(true);
  const cursorAutoHideMsRef = useRef(3000);
  const mouseAnchorRef = useRef<{ x: number; y: number } | null>(null);
  const mouseHideTimerRef = useRef<number | null>(null);
  const suppressPhysicalMouseUntilRef = useRef<number>(Date.now() + 1400);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const openInGameOverlay = usePrimeStore((s) => s.openInGameOverlay);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const setControlCenterOpen = usePrimeStore((s) => s.setControlCenterOpen);
  const trophyModalOpen = usePrimeStore((s) => s.trophyModalOpen);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const settings = usePrimeStore((s) => s.settings);
  const t = getTranslations(settings.language);

  const handleBootFinish = useCallback(() => {
    setBootComplete(true);
  }, [setBootComplete]);

  const perf = settings.performance;
  const isGameLaunching = Boolean(runningGame && runningGame.phase === "launching");
  const isGameActiveRunning = Boolean(runningGame && runningGame.phase === "running");
  const hasGameError = gameErrorDialogs.length > 0;
  // Keep PrimeStation input UNLOCKED during "launching", "closing", Trophy Modal, AND embedded Game Error Modals!
  const inGameLocked =
    isGameActiveRunning && !controlCenterOpen && !trophyModalOpen && !inGameUiUnlocked && !hasGameError;
  // TRUE TRANSPARENT IN-GAME OVERLAY:
  // When a game is running and the user opens the Overlay (Control Center / Trophy Modal) WITHOUT explicitly
  // returning to PrimeStation's full UI, keep PrimeStation's background 100% transparent so the
  // ACTUAL PAUSED GAME remains crystal-clear right behind the floating overlay!
  const isTransparentInGameOverlay = Boolean(
    isGameActiveRunning && !inGameUiUnlocked && !hasGameError,
  );
  const inGameLowPower = inGameLocked && (perf?.gameModeEnabled ?? true);
  // TRUE ZERO-CPU / ZERO-GPU IN-GAME UI HIBERNATION:
  // While a game is visibly running in front of PrimeStation (including while the transparent
  // In-Game Overlay is floating over the live game!), keep the heavy backdrop & HomeScreen unmounted!
  const hibernateUiInGame =
    (inGameLowPower && (perf?.suspendDashboardInGame ?? true)) || isTransparentInGameOverlay;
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
      ap.glassBlur === "subtle" ? "10px" : ap.glassBlur === "frosted" ? "24px" : "16px",
    );
    root.dataset.cardSheen = ap.enableCardSheen ? "on" : "off";
    root.dataset.focusPulse = ap.enableFocusPulse ? "on" : "off";
    root.dataset.uiScale = ap.uiScale || "small";
    root.dataset.perfNoAnim = disableAnimations ? "on" : "off";
    root.dataset.perfNoBlur = disableBlur ? "on" : "off";
  }, [settings.appearance, disableAnimations, disableBlur]);

  // STRICT In-Game Input Lockout + Rust DualSense/process priority synchronization:
  // While a game is running and the user hasn't summoned the PS Long-Press Overlay or returned to PrimeStation,
  // PrimeStation ignores ALL controller & keyboard input!
  useEffect(() => {
    controllerBus.setInGameInputLocked(inGameLocked);
    controllerBus.setInGameLowPower(
      inGameLowPower && (perf?.reduceControllerPollingInGame ?? true),
    );
    if (isTauriRuntime() && isGameActiveRunning) {
      void api.setInGameOverlayActive(!inGameLocked);
    }
  }, [inGameLocked, inGameLowPower, isGameActiveRunning, perf]);

  // Sync customizable Mouse Mode shortcut (combo + hold seconds) to Web Gamepad fallback
  useEffect(() => {
    controllerBus.setMouseModeShortcut(
      settings.dualsense.mouseModeCombo,
      settings.dualsense.mouseModeHoldSeconds,
    );
  }, [settings.dualsense.mouseModeCombo, settings.dualsense.mouseModeHoldSeconds]);

  // Automatic Monitor Resolution Change -> Live HiDPI Lanczos3 Tile Re-Conversion!
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let lastKey = `${Math.round(window.screen.width * (window.devicePixelRatio || 1))}x${Math.round(window.screen.height * (window.devicePixelRatio || 1))}`;
    let timer: number | null = null;
    const onResize = () => {
      const physW = Math.round(window.screen.width * (window.devicePixelRatio || 1));
      const physH = Math.round(window.screen.height * (window.devicePixelRatio || 1));
      const key = `${physW}x${physH}`;
      if (key === lastKey || physW < 1280 || physH < 720) return;
      lastKey = key;
      if (timer !== null) window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        void api.rebuildGameTiles(physW, physH, false);
      }, 900);
    };
    window.addEventListener("resize", onResize);
    return () => {
      if (timer !== null) window.clearTimeout(timer);
      window.removeEventListener("resize", onResize);
    };
  }, []);

  // Boot PrimeStation store & backend sync
  useEffect(() => {
    void initialize();
  }, [initialize]);

  const cursorAutoHide = settings.cursorAutoHide ?? true;
  const cursorAutoHideMs = Math.max(1, settings.cursorAutoHideSeconds ?? 3) * 1000;

  useEffect(() => {
    cursorAutoHideRef.current = cursorAutoHide;
    cursorAutoHideMsRef.current = cursorAutoHideMs;
    runningInstallerRef.current = Boolean(runningInstaller);
    inGameLockedRef.current = inGameLocked;
    if (!cursorAutoHide && mouseHideTimerRef.current !== null) {
      window.clearTimeout(mouseHideTimerRef.current);
      mouseHideTimerRef.current = null;
    }
  }, [cursorAutoHide, cursorAutoHideMs, runningInstaller, inGameLocked]);

  // Physical Mouse Auto-Show on Move + Configurable Idle Auto-Hide (Default 3 Seconds):
  // Moving the REAL physical mouse reveals the cursor immediately (independently of Controller
  // Mouse Mode!); after `cursorAutoHideSeconds` (default 3s) of stillness, it cleanly fades away
  // in place without jumping the pointer! Uses an anchor-distance check so both 1000Hz gaming mice
  // (tiny 1px frames accumulating) work smoothly AND synthetic ±1px wake nudges never reset the timer!
  useEffect(() => {
    const clearTimer = () => {
      if (mouseHideTimerRef.current !== null) {
        window.clearTimeout(mouseHideTimerRef.current);
        mouseHideTimerRef.current = null;
      }
    };

    const scheduleAutoHide = () => {
      clearTimer();
      mouseHideTimerRef.current = window.setTimeout(() => {
        mouseHideTimerRef.current = null;
        if (
          !cursorAutoHideRef.current ||
          desktopMouseActiveRef.current ||
          runningInstallerRef.current
        ) {
          return;
        }
        suppressPhysicalMouseUntilRef.current = Date.now() + 450;
        physicalAutoHidRef.current = true;
        physicalMouseVisibleRef.current = false;
        setPhysicalMouseVisible(false);
        document.documentElement.classList.add("ps5-cursor-hidden");
        if (isTauriRuntime()) {
          // park = false -> hide invisibly right where the pointer rests (zero jump on next move!)
          void api.setCursorVisible(false, false);
        }
      }, cursorAutoHideMsRef.current);
    };

    const wakePhysicalMouse = () => {
      if (
        !cursorAutoHideRef.current ||
        desktopMouseActiveRef.current ||
        runningInstallerRef.current ||
        inGameLockedRef.current
      ) {
        return;
      }
      physicalAutoHidRef.current = false;
      if (!physicalMouseVisibleRef.current) {
        physicalMouseVisibleRef.current = true;
        setPhysicalMouseVisible(true);
        document.documentElement.classList.remove("ps5-cursor-hidden");
        if (isTauriRuntime()) {
          void api.setCursorVisible(true, false);
        }
      }
      scheduleAutoHide();
    };

    const onMouseMove = (e: MouseEvent) => {
      if (
        !cursorAutoHideRef.current ||
        desktopMouseActiveRef.current ||
        runningInstallerRef.current ||
        inGameLockedRef.current
      ) {
        return;
      }
      const now = Date.now();
      if (now < suppressPhysicalMouseUntilRef.current) {
        mouseAnchorRef.current = { x: e.clientX, y: e.clientY };
        return;
      }
      const anchor = mouseAnchorRef.current;
      if (!anchor) {
        mouseAnchorRef.current = { x: e.clientX, y: e.clientY };
        wakePhysicalMouse();
        return;
      }
      const dist = Math.hypot(e.clientX - anchor.x, e.clientY - anchor.y);
      const threshold = physicalMouseVisibleRef.current ? 3 : 5;
      if (dist < threshold) {
        return;
      }
      // Update anchor ONLY once real travel exceeds threshold (handles 1000Hz mice smoothly!)
      mouseAnchorRef.current = { x: e.clientX, y: e.clientY };
      wakePhysicalMouse();
    };

    const onMouseInteract = () => {
      if (Date.now() < suppressPhysicalMouseUntilRef.current) return;
      wakePhysicalMouse();
    };

    window.addEventListener("mousemove", onMouseMove, { passive: true });
    window.addEventListener("mousedown", onMouseInteract, { passive: true });
    window.addEventListener("wheel", onMouseInteract, { passive: true });
    return () => {
      clearTimer();
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mousedown", onMouseInteract);
      window.removeEventListener("wheel", onMouseInteract);
    };
  }, []);

  // Unified Cursor Policy:
  // - Always visible if user disabled Cursor Auto-Hide, OR Controller Mouse Mode is active,
  //   OR an ISO installer is running, OR the physical mouse was moved within the last N seconds.
  // - Otherwise cleanly hidden (in-place on physical mouse 3s idle, corner-parked on startup /
  //   Control Center close / Controller Mouse Mode exit / game exit!).
  useEffect(() => {
    const prevDesktopMouse = desktopMouseActiveRef.current;
    desktopMouseActiveRef.current = desktopMouse.active;
    if (prevDesktopMouse && !desktopMouse.active) {
      // Just exited Controller Mouse Mode -> suppress synthetic park mousemove & hide immediately
      suppressPhysicalMouseUntilRef.current = Date.now() + 700;
      physicalAutoHidRef.current = false;
      physicalMouseVisibleRef.current = false;
      setPhysicalMouseVisible(false);
    }
    const showCursor =
      !cursorAutoHide ||
      Boolean(runningInstaller || desktopMouse.active || physicalMouseVisible);
    document.documentElement.classList.toggle("ps5-cursor-hidden", !showCursor);
    if (isTauriRuntime()) {
      if (showCursor) {
        void api.setCursorVisible(true, false);
      } else {
        const shouldPark = !physicalAutoHidRef.current;
        if (shouldPark) {
          suppressPhysicalMouseUntilRef.current = Date.now() + 650;
        }
        void api.setCursorVisible(false, shouldPark);
        if (shouldPark && !controlCenterOpen) {
          const tId = window.setTimeout(() => {
            if (
              !desktopMouseActiveRef.current &&
              !physicalMouseVisibleRef.current &&
              cursorAutoHideRef.current
            ) {
              suppressPhysicalMouseUntilRef.current = Date.now() + 450;
              void api.setCursorVisible(false, true);
            }
          }, 220);
          return () => window.clearTimeout(tId);
        }
      }
    }
  }, [runningInstaller, desktopMouse.active, controlCenterOpen, cursorAutoHide, physicalMouseVisible]);

  // Forward uncaught frontend errors & promise rejections into local diagnostic log (`primestation.log`)
  useEffect(() => {
    if (!isTauriRuntime()) return;
    const onErr = (ev: ErrorEvent) => {
      void api.logFrontendEvent(
        "ERROR",
        "frontend",
        `${ev.message} (${ev.filename}:${ev.lineno}:${ev.colno})`,
      );
    };
    const onRej = (ev: PromiseRejectionEvent) => {
      void api.logFrontendEvent("ERROR", "frontend", `Unhandled rejection: ${String(ev.reason)}`);
    };
    window.addEventListener("error", onErr);
    window.addEventListener("unhandledrejection", onRej);
    return () => {
      window.removeEventListener("error", onErr);
      window.removeEventListener("unhandledrejection", onRej);
    };
  }, []);

  // Global DualSense HID + Web Gamepad API + Keyboard listeners + Tauri backend event streams
  useEffect(() => {
    const stopControllers = startGlobalControllerListeners((connected, name) => {
      // In native Tauri mode, Rust's HID + XInput daemon is the single source of truth — never let
      // Web Gamepad API overwrite `connectedControllers` or wipe DualSense/DS4/Xbox entries!
      if (isTauriRuntime()) return;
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

    void safeListen<void>("capture-screenshot-request", () => {
      void usePrimeStore.getState().captureScreenshot();
    }).then((u) => unlisteners.push(u));

    void safeListen<void>("capture-replay-request", () => {
      void usePrimeStore.getState().saveInstantReplay();
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("capture-replay-error", (err) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      const msg =
        err === "FFMPEG_MISSING"
          ? isHu
            ? "Hiányzik az FFmpeg — telepítsd a Beállítások → Driverek vagy Rögzítés menüben."
            : "FFmpeg is not installed — install it in Settings → Drivers or Capture."
          : err;
      st.pushToast({
        title: "Instant Replay",
        subtitle: msg,
        kind: "warning",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<import("./types").CapturedMediaItem>("media-captured", (item) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      st.pushCapturedMedia(item);
      // When a game is running (or PrimeStation is in the background), `toast_osd` ALREADY displayed
      // the instant 0ms pixel-identical toast over the game — do NOT queue a duplicate delayed toast!
      if (st.runningGame || document.hidden) return;
      ps5Audio.playSelect();
      st.pushToast({
        title:
          item.kind === "video"
            ? isHu
              ? `Instant Replay mentve (${item.durationSecs ?? 30} mp)`
              : `Instant Replay Saved (${item.durationSecs ?? 30}s)`
            : isHu
              ? "Screenshot mentve"
              : "Screenshot Saved",
        subtitle: item.remoteBackend
          ? `${item.gameTitle} • Save Vault (${item.remoteBackend.toUpperCase()})`
          : item.gameTitle,
        kind: item.kind === "video" ? "replay" : "screenshot",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<import("./types").TrophyUnlockEvent>("trophy-unlocked", (ev) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      st.setLastUnlockedTrophy(ev);
      if (st.settings.trophies?.enabled === false) return;
      if (st.settings.trophies?.soundEnabled !== false) {
        ps5Audio.playSelect();
      }
      if (st.settings.trophies?.showToast !== false) {
        const tierLabel =
          ev.trophy.tier === "platinum"
            ? isHu
              ? "Platina"
              : "Platinum"
            : ev.trophy.tier === "gold"
              ? isHu
                ? "Arany"
                : "Gold"
              : ev.trophy.tier === "silver"
                ? isHu
                  ? "Ezüst"
                  : "Silver"
                : isHu
                  ? "Bronz"
                  : "Bronze";
        st.pushToast({
          title: ev.trophy.title,
          subtitle: `${tierLabel} • ${ev.gameTitle} (${ev.totalUnlocked}/${ev.totalCount})`,
          kind: "trophy",
          tier: ev.trophy.tier,
          showGuideHint: true,
          gameId: ev.gameId,
        });
      }
      void st.loadGameTrophies(ev.gameId);
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("open-trophy-modal", (gameId) => {
      usePrimeStore.getState().openTrophyModal(gameId || null, true);
    }).then((u) => unlisteners.push(u));

    void safeListen<import("./types").VaultTransferProgress>("vault-transfer-progress", (ev) => {
      usePrimeStore.getState().setVaultTransfer(ev?.active ? ev : null);
    }).then((u) => unlisteners.push(u));

    void safeListen<import("./types").ProfileSyncProgressEvent>("profile-sync-progress", (ev) => {
      usePrimeStore.getState().setProfileSyncState(ev?.active ? ev : null);
    }).then((u) => unlisteners.push(u));

    void safeListen<{ backend?: string; reason?: string }>("vault-connection-lost", () => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      st.pushToast({
        title: isHu ? "Save Vault kapcsolat megszakadt" : "Save Vault Connection Lost",
        subtitle: isHu
          ? "A távoli médiatár nem érhető el — a helyi mappát használjuk tartalékként."
          : "Remote media storage is unreachable — falling back to your local folder.",
        kind: "warning",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<{ backend?: string; pendingCount?: number }>(
      "vault-connection-restored",
      (ev) => {
        const st = usePrimeStore.getState();
        const isHu = st.settings.language === "hu";
        const pending = ev?.pendingCount ?? 0;
        st.pushToast({
          title: isHu ? "Save Vault kapcsolat helyreállt" : "Save Vault Reconnected",
          subtitle:
            pending > 0
              ? isHu
                ? `${pending} helyben tárolt média automatikus feltöltése indult...`
                : `Automatically uploading ${pending} pending local capture(s)...`
              : isHu
                ? "A távoli médiatár újra elérhető."
                : "Remote media storage is back online.",
          kind: "success",
        });
      },
    ).then((u) => unlisteners.push(u));

    void safeListen<{ uploadedCount?: number; deletedLocal?: boolean }>(
      "vault-media-synced",
      (ev) => {
        const st = usePrimeStore.getState();
        const isHu = st.settings.language === "hu";
        const count = ev?.uploadedCount ?? 0;
        void st.loadCapturedMedia();
        if (count <= 0) return;
        st.pushToast({
          title: isHu ? "Save Vault média szinkronizálva" : "Save Vault Media Synced",
          subtitle: ev?.deletedLocal
            ? isHu
              ? `${count} fájl feltöltve és helyben felszabadítva.`
              : `${count} file(s) uploaded and cleaned up locally.`
            : isHu
              ? `${count} helyi fájl sikeresen feltöltve.`
              : `${count} local file(s) uploaded successfully.`,
          kind: "success",
        });
      },
    ).then((u) => unlisteners.push(u));

    let lastWebEventKey = "";
    let lastWebEventAt = 0;
    void safeListen<{ title?: string; subtitle?: string; kind?: string; osdShown?: boolean }>(
      "web-portal-event",
      (ev) => {
        const st = usePrimeStore.getState();
        // Deduplicate emit_to("main") + broadcast emit()
        const key = `${ev?.title ?? ""}|${ev?.subtitle ?? ""}|${ev?.kind ?? ""}`;
        const now = Date.now();
        if (key === lastWebEventKey && now - lastWebEventAt < 400) return;
        lastWebEventKey = key;
        lastWebEventAt = now;
        // Skip in-app duplicate ONLY when a game is running or PrimeStation is minimized AND toast_osd already displayed it
        if (ev?.osdShown && (st.runningGame || document.hidden)) return;
        const kind = (ev?.kind as "info" | "success" | "warning" | "screenshot" | "replay") || "info";
        if (kind === "warning") ps5Audio.playBack();
        else ps5Audio.playSelect();
        st.pushToast({
          title: ev?.title || "PrimeStation Web Portal",
          subtitle: ev?.subtitle || "",
          kind,
        });
      },
    ).then((u) => unlisteners.push(u));

    void safeListen<boolean>("mic-mute-changed", (muted) => {
      const st = usePrimeStore.getState();
      usePrimeStore.setState((s) => ({
        systemAudio: s.systemAudio ? { ...s.systemAudio, micMuted: muted } : s.systemAudio,
      }));
      if (st.runningGame || document.hidden) return;
      const isHu = st.settings.language === "hu";
      st.pushToast({
        title: muted
          ? isHu
            ? "Mikrofon némítva"
            : "Microphone Muted"
          : isHu
            ? "Mikrofon aktív"
            : "Microphone Active",
        subtitle: isHu
          ? "Windows / Discord mikrofon + DualSense LED szinkronizálva"
          : "Windows / Discord mic + DualSense LED synced",
        kind: muted ? "warning" : "success",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<import("./types").SaveBackupRecord>("vault-backup-completed", (rec) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      void st.loadVaultRecords();
      st.pushToast({
        title: isHu ? "☁️ Save Vault mentés kész" : "☁️ Save Vault Backup Complete",
        subtitle: `${rec.gameTitle || rec.kind} (${rec.backend.toUpperCase()})`,
        kind: "info",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<ControllerStatus>("dualsense-status", (status) => {
      const prevCtrl = usePrimeStore.getState().controller;
      const prevIds = new Set((prevCtrl.connectedControllers ?? []).map((c) => c.id));
      const prevConnected = prevCtrl.connected;
      controllerBus.setNativeDualSenseActive(status.connected);
      usePrimeStore.getState().setController(status);
      const t = getTranslations(usePrimeStore.getState().settings.language);
      if (status.connected && !prevConnected) {
        usePrimeStore.getState().pushToast({
          title: t.toasts.controllerConnected,
          subtitle:
            status.batteryState !== "unknown"
              ? `${status.name} • ${status.batteryPercent}%`
              : status.name,
          kind: "controller",
        });
      } else if (status.connected && status.connectedControllers) {
        const newlyJoined = status.connectedControllers.find((c) => !prevIds.has(c.id));
        if (newlyJoined && prevIds.size > 0) {
          usePrimeStore.getState().pushToast({
            title: `${t.toasts.controllerConnected} (P${newlyJoined.slot})`,
            subtitle:
              newlyJoined.batteryPercent != null
                ? `${newlyJoined.name} • ${newlyJoined.batteryPercent}%`
                : newlyJoined.name,
            kind: "controller",
          });
        }
      }
    }).then((u) => unlisteners.push(u));

    void safeListen<InputGlyphFamily>("controller-glyph-family", (family) => {
      if (family === "xbox" || family === "playstation") {
        usePrimeStore.getState().setInputGlyphs(family);
      }
    }).then((u) => unlisteners.push(u));

    void safeListen<ControllerTakeoverPayload>("controller-takeover", (ev) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      ps5Audio.playSelect();
      if (ev.glyphFamily === "xbox" || ev.glyphFamily === "playstation") {
        st.setInputGlyphs(ev.glyphFamily);
      }
      if (ev.mode === "p1" || ev.mode === "p2" || ev.mode === "p3" || ev.mode === "p4") {
        void st.updateSettings({
          dualsense: {
            ...st.settings.dualsense,
            primaryControllerMode: ev.mode,
          },
        });
      }
      st.pushToast({
        title: isHu
          ? `Irányítás átvéve (P${ev.slot})`
          : `UI Control Taken (P${ev.slot})`,
        subtitle: ev.controllerName,
        kind: "controller",
      });
    }).then((u) => {
      unlisteners.push(u);
      // Immediately pull live Rust controller snapshot AFTER listener registration so we NEVER
      // miss a controller that connected during the ~50-400ms WebView2 startup race!
      if (isTauriRuntime()) {
        void api
          .getControllerStatus()
          .then((st) => {
            controllerBus.setNativeDualSenseActive(st.connected);
            usePrimeStore.getState().setController(st);
          })
          .catch(() => {});
      }
    });

    void safeListen<ControllerBatteryAlertPayload>("dualsense-battery-alert", (alert) => {
      const st = usePrimeStore.getState();
      const t = getTranslations(st.settings.language);
      ps5Audio.playError();
      if (alert.level === "critical") {
        st.pushToast({
          title: `${t.toasts.controllerBatteryCritical} (${alert.percent}%)`,
          subtitle: `${alert.controllerName} • ${t.toasts.controllerBatteryCriticalSub}`,
          kind: "warning",
        });
      } else {
        st.pushToast({
          title: `${t.toasts.controllerBatteryLow} (${alert.percent}%)`,
          subtitle: `${alert.controllerName} • ${t.toasts.controllerBatteryLowSub}`,
          kind: "warning",
        });
      }
    }).then((u) => unlisteners.push(u));

    void safeListen<ControllerChargerPayload>("dualsense-charger-connected", (ev) => {
      const st = usePrimeStore.getState();
      const t = getTranslations(st.settings.language);
      ps5Audio.playToast();
      st.pushToast({
        title: `${t.toasts.controllerChargerConnected} (${ev.percent}%)`,
        subtitle: `${ev.controllerName} • ${t.toasts.controllerChargerConnectedSub}`,
        kind: "success",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<RunningGameInfo>("game-started", (info) => {
      usePrimeStore.getState().setRunningGame(info);
    }).then((u) => unlisteners.push(u));

    void safeListen<RunningGameInfo>("game-window-ready", (info) => {
      usePrimeStore.getState().setRunningGame(info);
    }).then((u) => unlisteners.push(u));

    void safeListen<RunningGameInfo>("game-closing", (info) => {
      usePrimeStore.getState().setRunningGame(info);
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("game-exited", () => {
      const st = usePrimeStore.getState();
      st.setRunningGame(null);
      if (!desktopMouseActiveRef.current && (st.settings.cursorAutoHide ?? true)) {
        suppressPhysicalMouseUntilRef.current = Date.now() + 700;
        physicalAutoHidRef.current = false;
        physicalMouseVisibleRef.current = false;
        setPhysicalMouseVisible(false);
        document.documentElement.classList.add("ps5-cursor-hidden");
        if (isTauriRuntime()) void api.setCursorVisible(false, true);
      }
      // Track completed game sessions & gently show Support prompt every 10th close
      // ("Maybe Later" snoozes +10 closes; "I Already Supported" snoozes +100 closes)
      const nextClosed = (st.settings.supportGamesClosedCount ?? 0) + 1;
      const nextPromptAt = Math.max(10, st.settings.supportPromptNextAt ?? 10);
      void st.updateSettings({
        supportGamesClosedCount: nextClosed,
        supportPromptNextAt: nextPromptAt,
      });
      if (nextClosed >= nextPromptAt) {
        window.setTimeout(() => {
          const latest = usePrimeStore.getState();
          if (
            !latest.runningGame &&
            !latest.donateModalOpen &&
            !latest.onboardingOpen &&
            !latest.featureSetupOpen
          ) {
            latest.setDonateModalOpen(true, "prompt");
          }
        }, 1400);
      }
      if (st.settings.autoCheckUpdates) {
        window.setTimeout(() => void usePrimeStore.getState().checkForUpdates(true, false), 2500);
      }
    }).then((u) => unlisteners.push(u));

    void safeListen<HardwareChangeEvent>("hardware-changed", (ev) => {
      usePrimeStore.getState().onHardwareChanged(ev);
    }).then((u) => unlisteners.push(u));

    void safeListen<GameErrorDialogPayload>("game-error-dialog", (payload) => {
      usePrimeStore.getState().pushGameErrorDialog(payload);
    }).then((u) => unlisteners.push(u));

    void safeListen<number>("game-error-dismissed", (hwnd) => {
      usePrimeStore.getState().dismissGameErrorDialog(hwnd);
    }).then((u) => unlisteners.push(u));

    void safeListen<void>("game-error-cleared", () => {
      usePrimeStore.getState().clearGameErrorDialogs();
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
      st.setActiveScreen("torrents");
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

    void safeListen<BrowserTorrentDownloadedPayload>("browser-torrent-downloaded", (payload) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      // Switch cleanly to PrimeTorrent & open the selective File + Folder Import Picker!
      st.setActiveScreen("torrents");
      st.pushToast({
        title: isHu ? "Torrent fájl fogadva" : "Torrent file received",
        subtitle: payload.filename.replace(/^dl_\d+_/, ""),
        kind: "download",
      });
      st.requestTorrentImport({
        kind: "file",
        value: payload.path,
        label: payload.filename.replace(/^dl_\d+_/, ""),
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<BrowserTorrentDownloadedPayload>("browser-file-downloaded", (payload) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      st.pushToast({
        title: isHu ? "Letöltés kész" : "Download finished",
        subtitle: payload.filename.replace(/^dl_\d+_/, ""),
        kind: "success",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("browser-credential-saved", (host) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      st.pushToast({
        title: isHu ? "Bejelentkezés elmentve" : "Login saved",
        subtitle: host,
        kind: "success",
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

    void safeListen<{ mode: string; gameTitle: string }>(
      "controller-translation-changed",
      (ev) => {
        if (!ev || ev.mode === "none") return;
        const st = usePrimeStore.getState();
        const isHu = st.settings.language === "hu";
        st.pushToast({
          title:
            ev.mode === "ps_to_xbox"
              ? isHu
                ? "DualSense / DS4 → Virtuális Xbox 360 aktív"
                : "DualSense / DS4 → Virtual Xbox 360 Active"
              : isHu
                ? "Xbox → Virtuális DUALSHOCK 4 aktív"
                : "Xbox → Virtual DUALSHOCK 4 Active",
          subtitle: ev.gameTitle || undefined,
          kind: "controller",
        });
      },
    ).then((u) => unlisteners.push(u));

    void safeListen<ControllerHoldProgressPayload>("controller-hold-progress", (payload) => {
      usePrimeStore.getState().setHoldProgress(payload);
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("vigembus-missing", (gameTitle) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      st.pushToast({
        title: isHu
          ? "ViGEmBus driver szükséges a kontroller-átfordításhoz"
          : "ViGEmBus Driver Required for Controller Translation",
        subtitle: isHu
          ? `${gameTitle} • Telepítsd 1 kattintással: Beállítások → Vezérlők és Bevitel`
          : `${gameTitle} • Install with 1 click in Settings → Controllers & Input`,
        kind: "warning",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<string>("controller-translation-error", (err) => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      st.pushToast({
        title: isHu ? "Kontroller-átfordítás hiba" : "Controller Translation Error",
        subtitle: err,
        kind: "warning",
      });
    }).then((u) => unlisteners.push(u));

    void safeListen<boolean>("physical-mouse-visible", (visible) => {
      physicalAutoHidRef.current = !visible;
      physicalMouseVisibleRef.current = visible;
      setPhysicalMouseVisible(visible);
      document.documentElement.classList.toggle("ps5-cursor-hidden", !visible);
    }).then((u) => unlisteners.push(u));

    void safeListen<string | null>("in-game-overlay-backdrop", (url) => {
      usePrimeStore.getState().setInGameOverlayBackdrop(url ?? null);
    }).then((u) => unlisteners.push(u));

    void safeListen<boolean>("ps-long-overlay", () => {
      usePrimeStore.getState().openInGameOverlay();
    }).then((u) => unlisteners.push(u));

    void safeListen<{ active: boolean; forced: boolean }>(
      "desktop-mouse-mode-changed",
      (payload) => {
        desktopMouseActiveRef.current = payload.active;
        if (payload.active) {
          // Immediately reveal OS + WebView cursor synchronously BEFORE React re-renders!
          document.documentElement.classList.remove("ps5-cursor-hidden");
          if (isTauriRuntime()) void api.setCursorVisible(true);
        }
        setDesktopMouse(payload);
        const st = usePrimeStore.getState();
        const isHu = st.settings.language === "hu";
        const comboStr = formatMouseModeCombo(
          st.settings.dualsense.mouseModeCombo,
          st.settings.language,
          st.inputGlyphs,
        );
        const holdStr = formatHoldSeconds(
          st.settings.dualsense.mouseModeHoldSeconds,
          st.settings.language,
        );
        const isXboxGlyph = st.inputGlyphs === "xbox";
        if (payload.active) {
          st.pushToast({
            title: isHu
              ? payload.forced
                ? "Egér mód aktív (Forced)"
                : "Egér mód aktív"
              : payload.forced
                ? "Mouse Mode Active (Forced)"
                : "Mouse Mode Active",
            subtitle: isHu
              ? `Karok = Egér • ${isXboxGlyph ? "A/RT" : "✕/R2"} = Klikk • ${comboStr} (${holdStr}) = Ki`
              : `Sticks = Cursor • ${isXboxGlyph ? "A/RT" : "✕/R2"} = Click • ${comboStr} (${holdStr}) = Off`,
            kind: "controller",
          });
        } else {
          st.pushToast({
            title: isHu ? "Kontroller mód aktív" : "Controller Mode Active",
            subtitle: isHu
              ? `Teljes konzol irányítás visszaállítva • ${comboStr} (${holdStr}) = Egér mód`
              : `Console navigation restored • ${comboStr} (${holdStr}) = Mouse Mode`,
            kind: "controller",
          });
        }
      },
    ).then((u) => unlisteners.push(u));

    void safeListen<boolean>("desktop-mouse-uipi-blocked", () => {
      const st = usePrimeStore.getState();
      const isHu = st.settings.language === "hu";
      st.pushToast({
        title: isHu
          ? "Admin telepítő blokkolja az egérvezérlést (Windows UIPI)"
          : "Admin installer blocking mouse input (Windows UIPI)",
        subtitle: isHu
          ? "Indítsd újra a PrimeStationt Rendszergazdaként a Beállításokban vagy az ISO ablakban!"
          : "Restart PrimeStation as Administrator from Settings or the ISO modal!",
        kind: "warning",
      });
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
      desktopMouseActiveRef.current = false;
      setDesktopMouse({ active: false, forced: false });
      if (st.settings.cursorAutoHide ?? true) {
        suppressPhysicalMouseUntilRef.current = Date.now() + 700;
        physicalAutoHidRef.current = false;
        physicalMouseVisibleRef.current = false;
        setPhysicalMouseVisible(false);
        document.documentElement.classList.add("ps5-cursor-hidden");
        if (isTauriRuntime()) void api.setCursorVisible(false, true);
      }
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

    const isInGameSilent = () => {
      const st = usePrimeStore.getState();
      return Boolean(
        st.runningGame &&
          st.runningGame.phase !== "launching" &&
          !st.controlCenterOpen &&
          !st.inGameUiUnlocked,
      );
    };

    // Periodic background PrimeTorrent telemetry & completion poller (100% silent while in-game!)
    let txTick = 0;
    const txTimer = window.setInterval(() => {
      txTick += 1;
      if (isInGameSilent()) return;
      const st = usePrimeStore.getState();
      const pf = st.settings.performance;
      if (st.runningGame && !st.controlCenterOpen && pf?.gameModeEnabled) {
        if (pf.pauseTorrentsInGame) return;
        if (pf.reduceTorrentPollingInGame && txTick % 6 !== 0) return;
      }
      void st.pollTransmission();
    }, 4000);

    // Live hardware CPU/GPU temperature & RAM telemetry poller (2.5s; 100% suspended while in-game!)
    const telTimer = window.setInterval(() => {
      if (isInGameSilent()) return;
      const st = usePrimeStore.getState();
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

    // Live network status poller (8s; 100% suspended while in-game!)
    const netTimer = window.setInterval(() => {
      if (isInGameSilent()) return;
      void usePrimeStore.getState().pollNetwork();
    }, 8000);

    // One-time silent background driver check (NVIDIA / AMD / ViGEmBus / PlayStation Accessories / PawnIO)
    // 14s after startup when autoCheckUpdates is enabled on Windows and no game is active!
    const driverStartupTimer = window.setTimeout(() => {
      const st = usePrimeStore.getState();
      if (
        st.settings.autoCheckUpdates &&
        st.systemInfo?.platform === "windows" &&
        !st.runningGame &&
        st.driverUpdates.length === 0
      ) {
        void st.checkDriverUpdates(true);
      }
    }, 14_000);

    // Fast live GitHub update check every 2 minutes (uses ETag HTTP 304 -> 0 API rate-limit cost!)
    // Notifies mid-session the moment a new build ships!
    const updTimer = window.setInterval(() => {
      const st = usePrimeStore.getState();
      if (!st.runningGame && st.settings.autoCheckUpdates && !st.updateModalOpen) {
        void st.checkForUpdates(true, false);
      }
    }, 2 * 60 * 1000);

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
      clearInterval(updTimer);
      clearTimeout(driverStartupTimer);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("dragover", preventNav);
      window.removeEventListener("drop", preventNav);
    };
  }, []);

  // Global PS / Xbox Guide Button -> Jump to Trophy List if a Trophy toast is visible,
  // otherwise toggle Control Center (or In-Game Overlay when a game is running!)
  useConsoleInput(
    55,
    bootComplete,
    useCallback(
      (action) => {
        if (action === "ps") {
          const st = usePrimeStore.getState();
          const activeToast = st.toasts[0];
          if (activeToast?.kind === "trophy" && !st.trophyModalOpen) {
            ps5Audio.playSelect();
            st.openTrophyModal(activeToast.gameId ?? null, false);
            return true;
          }
          if (runningGame && !controlCenterOpen) {
            openInGameOverlay();
          } else {
            setControlCenterOpen(!controlCenterOpen);
          }
          return true;
        }
        return false;
      },
      [runningGame, controlCenterOpen, openInGameOverlay, setControlCenterOpen],
    ),
  );

  return (
    <MotionConfig reducedMotion={disableAnimations ? "always" : "user"}>
      <div
        className={`relative w-screen h-screen overflow-hidden text-white ${
          isTransparentInGameOverlay ? "bg-transparent" : "bg-[#05070e]"
        }`}
      >
        {/* Living Hero Art + Bokeh Ambient Canvas — completely unmounted during in-game hibernation (0% GPU!) */}
        {!hibernateUiInGame && (
          <AmbientBackdrop
            showHero={activeScreen === "home"}
            dimmed={activeScreen !== "home" || controlCenterOpen}
            paused={disableAnimations || isGameActiveRunning || isGameLaunching || activeScreen === "browser"}
            ultraLight={disableAnimations}
          />
        )}

      {/* Cold Boot Splash Sequence (startup controlled by store init; also supports Settings 4K preview) */}
      <AnimatePresence>
        {initialized && !bootComplete && <BootSplash onFinish={handleBootFinish} />}
      </AnimatePresence>

      {/* Active Console Screen — completely unmounted while a game runs in foreground so WebView2 uses ~0% CPU/GPU! */}
      {initialized && !hibernateUiInGame && (
        <AnimatePresence mode="wait">
          {activeScreen === "home" && <HomeScreen key="screen-home" />}
          {activeScreen === "library" && <GameLibraryScreen key="screen-library" />}
          {activeScreen === "browser" && <BrowserScreen key="screen-browser" />}
          {activeScreen === "torrents" && <TransmissionScreen key="screen-torrents" />}
          {activeScreen === "media_gallery" && <MediaGalleryScreen key="screen-media-gallery" />}
          {activeScreen === "settings" && <SettingsScreen key="screen-settings" />}
          {activeScreen === "search" && <SearchOverlay key="screen-search" />}
        </AnimatePresence>
      )}

      {/* Overlays & Modals */}
      <ControlCenter />
      <TrophyListModal />
      <GameErrorModal />
      <HardwareUpgradeModal />
      {!hibernateUiInGame && (
        <>
          <UpdateModal />
          <AddGameModal />
          <TorrentDestModal />
          <DonateModal />
          <TelemetryHistoryModal />
          <GameOptionsModal />
          <TileCropEditorModal />
          <ExePickerModal />
          <FeatureSetupModal />
          <ProfileSwitcherModal />
          <GameLaunchOverlay />
          <VideoPlayerModal />
          <MetadataPickerModal />
          <OnboardingWizard />
          <FileBrowserModal />
          <VirtualKeyboard />
        </>
      )}
      <ProfileSyncOverlay />
      <ToastContainer />
      <OledBurnInOverlay />

      {/* Note: During active gameplay without Control Center open, PrimeStation stays cleanly transparent
          behind the running game (zero opaque lock screen flash when summoning the In-Game Overlay!).
          "Return to Game" now lives directly inside TopBar so D-Pad Up -> Left/Right reaches it natively! */}

      {/* Active ISO Installer / 3-Second Touchpad Forced Controller-Mouse Guide Banner */}
      {(runningInstaller || desktopMouse.active) && !controlCenterOpen && (
        <div className="fixed bottom-12 left-1/2 -translate-x-1/2 z-[112] flex items-center gap-3 px-5 py-2.5 rounded-full bg-[#091124]/95 border border-cyan-400/55 shadow-[0_12px_40px_rgba(0,0,0,0.85)] max-w-[95vw]">
          <span className="w-2.5 h-2.5 rounded-full bg-cyan-400 animate-pulse shrink-0" />
          <span className="text-xs font-semibold text-white truncate">
            {(() => {
              const comboStr = formatMouseModeCombo(
                settings.dualsense.mouseModeCombo,
                settings.language,
                inputGlyphs,
              );
              const holdStr = formatHoldSeconds(
                settings.dualsense.mouseModeHoldSeconds,
                settings.language,
              );
              const isXb = inputGlyphs === "xbox";
              return desktopMouse.forced
                ? settings.language === "hu"
                  ? `FORCED Egér mód • Karok = Egér • ${isXb ? "A/RT" : "✕/R2"} = Bal klikk • ${isXb ? "X/LT" : "□/L2"} = Jobb • ${isXb ? "Y" : "△"} = Enter • ${comboStr} (${holdStr}) = Ki`
                  : `FORCED Mouse Mode • Sticks = Cursor • ${isXb ? "A/RT" : "✕/R2"} = Left • ${isXb ? "X/LT" : "□/L2"} = Right • ${isXb ? "Y" : "△"} = Enter • ${comboStr} (${holdStr}) = Off`
                : `${runningInstaller?.title || "Setup"} • ${
                    settings.language === "hu"
                      ? `Kontroller Egér aktív • Karok = Egér • ${isXb ? "A/RT" : "✕/R2"} = Klikk • ${comboStr} (${holdStr}) = Forced mód`
                      : `Controller Mouse Active • Sticks = Cursor • ${isXb ? "A/RT" : "✕/R2"} = Click • ${comboStr} (${holdStr}) = Forced`
                  }`;
            })()}
          </span>
          {!systemInfo?.isElevated && systemInfo?.platform === "windows" && (
            <button
              onClick={() => isTauriRuntime() && void api.restartAsAdmin()}
              className="px-3 py-1 rounded-full bg-amber-400/25 hover:bg-amber-400 border border-amber-400/50 text-amber-100 hover:text-slate-950 text-[11px] font-semibold cursor-pointer transition shrink-0"
            >
              {settings.language === "hu" ? "Admin mód" : "Run as Admin"}
            </button>
          )}
          <button
            onClick={() => isTauriRuntime() && void api.minimizeApp()}
            className="px-3 py-1 rounded-full bg-sky-500/25 hover:bg-sky-500 border border-sky-400/45 text-sky-100 hover:text-white text-[11px] font-semibold cursor-pointer transition shrink-0"
          >
            {settings.language === "hu" ? "Tálcára" : "Minimize"}
          </button>
          {desktopMouse.forced && (
            <button
              onClick={() => isTauriRuntime() && void api.setForcedMouseMode(false)}
              className="px-3 py-1 rounded-full bg-white/15 hover:bg-white text-white hover:text-slate-950 text-[11px] font-semibold cursor-pointer transition shrink-0"
            >
              {settings.language === "hu" ? "Kontroller mód" : "Controller Mode"}
            </button>
          )}
          {runningInstaller && (
            <button
              onClick={() => void stopRunningInstaller()}
              className="px-3 py-1 rounded-full bg-rose-500/25 hover:bg-rose-500 border border-rose-400/45 text-rose-100 hover:text-white text-[11px] font-semibold cursor-pointer transition shrink-0"
            >
              {settings.language === "hu" ? "Leállítás" : "Stop"}
            </button>
          )}
        </div>
      )}
      </div>
    </MotionConfig>
  );
}

export default App;
