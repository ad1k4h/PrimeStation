import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  Camera,
  ChevronDown,
  Clock,
  Cpu,
  Film,
  Flame,
  Gamepad2,
  Gauge,
  Grid2x2,
  LayoutDashboard,
  MoreHorizontal,
  Play,
  Plus,
  RefreshCw,
  Square,
  Star,
  Thermometer,
  Trash2,
  TrendingUp,
  Trophy,
  Zap,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { controllerBus, useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
} from "../input/spatialNav";
import {
  analyzeGamePerformance,
  fpsColorClass,
  shortCpuName,
  shortGpuName,
} from "../lib/perfStats";
import { sortGamesByMostRecentlyLaunched } from "../lib/sortGames";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { Game } from "../types";
import { BottomHintBar } from "./BottomHintBar";
import { BrandIcon } from "./BrandIcons";
import { DashboardHub } from "./DashboardHub";
import { GameMediaGallery } from "./GameMediaGallery";
import { SourceBadge } from "./PS5Icons";
import { formatSpeed, TopBar } from "./TopBar";

type RibbonItem =
  | { kind: "dashboard" }
  | { kind: "library" }
  | { kind: "game"; game: Game };

type MediaTile = {
  id: string;
  title: string;
  subtitle: string;
  accent: string;
  kind: "browser" | "transmission" | "media_gallery" | "trophies" | "webapp" | "add_bookmark";
  url?: string;
  custom?: boolean;
};

const BOOKMARK_ACCENTS = [
  "#0070d1",
  "#10b981",
  "#9146ff",
  "#e11d48",
  "#f59e0b",
  "#06b6d4",
  "#6366f1",
];

function techBadgeClass(tag: string): string {
  const l = tag.toLowerCase();
  if (l.includes("dlss") || l.includes("reflex") || l.includes("ray reconstruction")) {
    return "bg-emerald-500/20 border-emerald-400/45 text-emerald-200";
  }
  if (l.includes("fsr")) {
    return "bg-rose-500/20 border-rose-400/45 text-rose-200";
  }
  if (l.includes("xess")) {
    return "bg-cyan-500/20 border-cyan-400/45 text-cyan-200";
  }
  if (l.includes("directstorage")) {
    return "bg-indigo-500/20 border-indigo-400/45 text-indigo-200";
  }
  if (l.includes("dx12") || l.includes("vulkan") || l.includes("dx11") || l.includes("opengl")) {
    return "bg-violet-500/22 border-violet-400/45 text-violet-200";
  }
  return "bg-sky-500/20 border-sky-400/40 text-sky-200";
}

function smoothnessColorClass(score: number): string {
  if (score >= 85) return "text-emerald-300";
  if (score >= 70) return "text-sky-300";
  if (score >= 50) return "text-amber-300";
  return "text-rose-300";
}

function classifyBottleneck(
  gpuPct: number | null | undefined,
  cpuPct: number | null | undefined,
  lang: "en" | "hu",
): { label: string; cls: string } | null {
  if (gpuPct == null || cpuPct == null) return null;
  if (gpuPct >= 90 && cpuPct < 82) {
    return {
      label: lang === "hu" ? "GPU limitált" : "GPU Bound",
      cls: "bg-emerald-500/18 border-emerald-400/40 text-emerald-200",
    };
  }
  if (cpuPct >= 85 && gpuPct < 85) {
    return {
      label: lang === "hu" ? "CPU limitált" : "CPU Bound",
      cls: "bg-amber-500/18 border-amber-400/40 text-amber-200",
    };
  }
  return {
    label: lang === "hu" ? "Kiegyensúlyozott" : "Balanced",
    cls: "bg-sky-500/18 border-sky-400/40 text-sky-200",
  };
}

const FPS_BUCKET_META = [
  { label: "<30", color: "bg-rose-500" },
  { label: "30-59", color: "bg-amber-400" },
  { label: "60-89", color: "bg-sky-400" },
  { label: "90-119", color: "bg-emerald-400" },
  { label: "120+", color: "bg-violet-400" },
] as const;

export const HomeScreen: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const setBackdrop = usePrimeStore((s) => s.setBackdrop);
  const games = usePrimeStore((s) => s.games);
  const bookmarks = usePrimeStore((s) => s.bookmarks);
  const homeTab = usePrimeStore((s) => s.homeTab);
  const setHomeTab = usePrimeStore((s) => s.setHomeTab);
  const selectedRibbonIndex = usePrimeStore((s) => s.selectedRibbonIndex);
  const setSelectedRibbonIndex = usePrimeStore((s) => s.setSelectedRibbonIndex);
  const selectedMediaIndex = usePrimeStore((s) => s.selectedMediaIndex);
  const setSelectedMediaIndex = usePrimeStore((s) => s.setSelectedMediaIndex);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const setGameOptionsGameId = usePrimeStore((s) => s.setGameOptionsGameId);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openAddGameModal = usePrimeStore((s) => s.openAddGameModal);
  const addCustomBookmark = usePrimeStore((s) => s.addCustomBookmark);
  const removeBookmark = usePrimeStore((s) => s.removeBookmark);
  const launchGame = usePrimeStore((s) => s.launchGame);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const stopRunningGame = usePrimeStore((s) => s.stopRunningGame);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const txActiveCount = usePrimeStore((s) => s.transmission.activeCount);
  const txConnected = usePrimeStore((s) => s.transmission.connected);
  const capturedMediaCount = usePrimeStore((s) => s.capturedMedia.length);
  const txDownloadSpeed = usePrimeStore((s) => s.transmission.downloadSpeed);
  const txUploadSpeed = usePrimeStore((s) => s.transmission.uploadSpeed);
  const syncAccentToDualSense = usePrimeStore((s) => s.syncAccentToDualSense);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const donateModalOpen = usePrimeStore((s) => s.donateModalOpen);
  const onboardingOpen = usePrimeStore((s) => s.onboardingOpen);
  const initialized = usePrimeStore((s) => s.initialized);
  const bootComplete = usePrimeStore((s) => s.bootComplete);
  const isOnboardingActive =
    onboardingOpen || (initialized && bootComplete && !settings.onboardingCompleted && !runningGame);
  const telemetryHistoryOpen = usePrimeStore((s) => s.telemetryHistoryOpen);
  const addGameModalOpen = usePrimeStore((s) => s.addGameModalOpen);
  const gameOptionsGameId = usePrimeStore((s) => s.gameOptionsGameId);
  const tileCropGameId = usePrimeStore((s) => s.tileCropGameId);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const videoPlayer = usePrimeStore((s) => s.videoPlayer);
  const openVideoPlayer = usePrimeStore((s) => s.openVideoPlayer);
  const ensureGameVideos = usePrimeStore((s) => s.ensureGameVideos);
  const fetchGameHltb = usePrimeStore((s) => s.fetchGameHltb);
  const loadGameTrophies = usePrimeStore((s) => s.loadGameTrophies);
  const trophiesByGame = usePrimeStore((s) => s.trophiesByGame);
  const trophyModalOpen = usePrimeStore((s) => s.trophyModalOpen);
  const openTrophyModal = usePrimeStore((s) => s.openTrophyModal);
  const hardwareHistory = usePrimeStore((s) => s.hardwareHistory);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const hardwareChangeModalOpen = usePrimeStore((s) => s.hardwareChangeModalOpen);
  const openHardwareChangeModal = usePrimeStore((s) => s.openHardwareChangeModal);

  const t = getTranslations(settings.language);
  // Automatically sort Top Ribbon games strictly by Most Recently Launched (`lastPlayed` desc):
  // 1st game = most recently launched, 2nd = 2nd most recently launched, etc.!
  const visibleGames = useMemo(
    () => sortGamesByMostRecentlyLaunched(games.filter((g) => !g.hidden)),
    [games],
  );

  // Authentic PS5 Ribbon: Dashboard (Welcome Hub) -> Game Library -> Games
  // (Game Scan & Manual Add live cleanly in Settings!)
  const ribbonItems = useMemo<RibbonItem[]>(() => {
    const items: RibbonItem[] = [{ kind: "dashboard" }, { kind: "library" }];
    visibleGames.forEach((g) => items.push({ kind: "game", game: g }));
    return items;
  }, [visibleGames]);

  // Media Ribbon: PrimeBrowser -> PrimeTorrent -> Bookmarks -> + Add Bookmark
  const mediaTiles = useMemo<MediaTile[]>(() => {
    const base: MediaTile[] = [
      {
        id: "prime-browser",
        title: t.media.primeBrowserTitle,
        subtitle: t.media.primeBrowserDesc,
        accent: "#0070d1",
        kind: "browser",
      },
      {
        id: "transmission",
        title: t.media.transmissionTitle,
        subtitle: t.media.transmissionDesc,
        accent: "#e11d48",
        kind: "transmission",
      },
      {
        id: "media-gallery",
        title: settings.language === "hu" ? "Saját Médiatár" : "Media Gallery",
        subtitle:
          settings.language === "hu"
            ? "Mentett 4K screenshotok és Instant Replay klipek játékonkénti bontásban (helyi + Save Vault)."
            : "Browse captured 4K screenshots and Instant Replay clips filtered by game (local + Save Vault).",
        accent: "#8b5cf6",
        kind: "media_gallery",
      },
      {
        id: "trophies",
        title: settings.language === "hu" ? "Trófeák" : "Trophies",
        subtitle:
          settings.language === "hu"
            ? "Megszerzett Platina, Arany, Ezüst és Bronz trófeák teljes listája játékonként."
            : "Browse all unlocked Platinum, Gold, Silver, and Bronze trophies across your games.",
        accent: "#f59e0b",
        kind: "trophies",
      },
    ];
    bookmarks.forEach((bm) => {
      base.push({
        id: bm.id,
        title: bm.title,
        subtitle: bm.url,
        accent: bm.accent || "#38bdf8",
        kind: "webapp",
        url: bm.url,
        custom: bm.custom,
      });
    });
    base.push({
      id: "add-bookmark",
      title: t.media.addBookmarkTile,
      subtitle: t.media.addBookmarkDesc,
      accent: "#0ea5e9",
      kind: "add_bookmark",
    });
    return base;
  }, [bookmarks, t]);

  const [focusZone, setFocusZone] = useState<"topbar" | "ribbon" | "hero" | "dashboard" | "hub">(
    "ribbon",
  );
  const [heroBtnIndex, setHeroBtnIndex] = useState(0);
  const [lightboxUrl, setLightboxUrl] = useState<string | null>(null);

  // Add Media Bookmark Modal state
  const [bookmarkModalOpen, setBookmarkModalOpen] = useState(false);
  const [bmUrl, setBmUrl] = useState("");
  const [bmTitle, setBmTitle] = useState("");
  const [bmAccent, setBmAccent] = useState("#0070d1");

  const topBarRef = useRef<HTMLDivElement | null>(null);
  const stageViewportRef = useRef<HTMLDivElement | null>(null);
  const dashboardScrollRef = useRef<HTMLDivElement | null>(null);
  const hubScrollRef = useRef<HTMLDivElement | null>(null);
  const bookmarkModalRef = useRef<HTMLDivElement | null>(null);
  const ribbonScrollRef = useRef<HTMLDivElement | null>(null);

  const clampedGameIdx = Math.max(0, Math.min(selectedRibbonIndex, ribbonItems.length - 1));
  const activeRibbonItem = ribbonItems[clampedGameIdx] ?? ribbonItems[0];
  const activeGame = activeRibbonItem?.kind === "game" ? activeRibbonItem.game : null;

  const clampedMediaIdx = Math.max(0, Math.min(selectedMediaIndex, mediaTiles.length - 1));
  const activeMediaTile = mediaTiles[clampedMediaIdx] ?? mediaTiles[0];

  // Lazily fetch official HD trailers, HowLongToBeat times, and local Trophies for the highlighted game!
  const requestedVideosRef = useRef<Set<string>>(new Set());
  const requestedHltbRef = useRef<Set<string>>(new Set());
  useEffect(() => {
    if (homeTab !== "games" || !activeGame) return;
    const timers: number[] = [];
    if (
      (!activeGame.videos || activeGame.videos.length === 0) &&
      !requestedVideosRef.current.has(activeGame.id)
    ) {
      requestedVideosRef.current.add(activeGame.id);
      timers.push(
        window.setTimeout(() => {
          void ensureGameVideos(activeGame.id);
        }, 450),
      );
    }
    if (!activeGame.hltb && !requestedHltbRef.current.has(activeGame.id)) {
      requestedHltbRef.current.add(activeGame.id);
      const gid = activeGame.id;
      timers.push(
        window.setTimeout(() => {
          void fetchGameHltb(gid).then((res) => {
            if (!res) {
              // Allow retrying later if HLTB had a transient network failure
              requestedHltbRef.current.delete(gid);
            }
          });
        }, 450),
      );
    }
    if (settings.trophies?.enabled !== false) {
      timers.push(
        window.setTimeout(() => {
          void loadGameTrophies(activeGame.id);
        }, 350),
      );
    }
    return () => timers.forEach((id) => window.clearTimeout(id));
  }, [homeTab, activeGame, ensureGameVideos, fetchGameHltb, loadGameTrophies, settings.trophies?.enabled]);

  const activeGamePerf = useMemo(
    () => (activeGame ? analyzeGamePerformance(activeGame, hardwareHistory) : null),
    [activeGame, hardwareHistory],
  );

  const openGameTrailersInPlayer = useCallback(
    (game: Game, startIndex = 0) => {
      if (!game.videos || game.videos.length === 0) return;
      openVideoPlayer(
        game.videos.map((v, i) => ({
          id: `${game.id}-vid-${i}`,
          title: game.title,
          subtitle: v.title,
          streamUrl: v.url,
          thumbnail: v.thumbnail || game.heroPath || game.coverPath || undefined,
          badge: settings.language === "hu" ? "Előzetes" : "Trailer",
        })),
        startIndex,
      );
    },
    [openVideoPlayer, settings.language],
  );

  // Debounced Hero Artwork & DualSense Lightbar sync:
  // Keeps rapid D-Pad / Stick tile flicking at locked 60–144 FPS with ZERO Bluetooth HID write stalls!
  useEffect(() => {
    let heroUrl: string | null = null;
    let accent = "#0070d1";
    if (homeTab === "games") {
      if (activeGame) {
        heroUrl =
          resolveAssetUrl(activeGame.heroPath) ||
          resolveAssetUrl(activeGame.coverPath) ||
          resolveAssetUrl(activeGame.screenshots[0]) ||
          null;
        accent = activeGame.accentColor || "#0070d1";
      }
    } else if (activeMediaTile) {
      accent = activeMediaTile.accent;
    }

    const bgTimer = window.setTimeout(() => {
      setBackdrop(heroUrl, accent);
    }, 95);
    const ledTimer = window.setTimeout(() => {
      syncAccentToDualSense(accent);
    }, 600);

    return () => {
      clearTimeout(bgTimer);
      clearTimeout(ledTimer);
    };
  }, [homeTab, activeGame, activeMediaTile, setBackdrop, syncAccentToDualSense]);

  const ribbonGlideRaf = useRef<number>(0);
  const ribbonTargetLeft = useRef<number>(0);
  const lastRibbonMouse = useRef({ x: -1, y: -1 });
  const handleRibbonMouseMove = (e: React.MouseEvent, onFocus: () => void) => {
    if (
      Math.abs(e.clientX - lastRibbonMouse.current.x) > 5 ||
      Math.abs(e.clientY - lastRibbonMouse.current.y) > 5
    ) {
      lastRibbonMouse.current = { x: e.clientX, y: e.clientY };
      onFocus();
    }
  };

  // Silky critically-damped GPU exponential-ease camera glide (ZERO bounce, ZERO snapping, 60-144Hz!)
  // Because every tile now keeps a FIXED layout box (scaling purely via GPU transform), tile offsets
  // never shift mid-animation — holding Left/Right glides like native PlayStation 5!
  useEffect(() => {
    const container = ribbonScrollRef.current;
    if (!container) return;
    const idx = homeTab === "games" ? clampedGameIdx : clampedMediaIdx;
    const el = container.children[idx] as HTMLElement | undefined;
    if (!el) return;

    const maxScroll = Math.max(0, container.scrollWidth - container.clientWidth);
    // Anchor focused tile smoothly around 28% from the left (classic PS5 ribbon cadence)
    const desiredAnchor = container.clientWidth * 0.28;
    const elCenter = el.offsetLeft + el.offsetWidth * 0.5;
    ribbonTargetLeft.current = Math.max(0, Math.min(maxScroll, elCenter - desiredAnchor));

    if (ribbonGlideRaf.current) return;

    let lastTs = performance.now();
    const step = (now: number) => {
      const c = ribbonScrollRef.current;
      if (!c) {
        ribbonGlideRaf.current = 0;
        return;
      }
      const dt = Math.min(0.05, Math.max(0.004, (now - lastTs) / 1000));
      lastTs = now;
      const diff = ribbonTargetLeft.current - c.scrollLeft;
      if (Math.abs(diff) < 0.6) {
        c.scrollLeft = ribbonTargetLeft.current;
        ribbonGlideRaf.current = 0;
        return;
      }
      // Critically-damped exponential approach (k = 15): crisp start, butter-smooth landing, 0 overshoot!
      c.scrollLeft += diff * (1 - Math.exp(-15 * dt));
      ribbonGlideRaf.current = requestAnimationFrame(step);
    };
    ribbonGlideRaf.current = requestAnimationFrame(step);
  }, [clampedGameIdx, clampedMediaIdx, homeTab]);

  useEffect(() => {
    return () => {
      if (ribbonGlideRaf.current) {
        cancelAnimationFrame(ribbonGlideRaf.current);
        ribbonGlideRaf.current = 0;
      }
    };
  }, []);

  // Keep spatial focus synchronized when entering/leaving TopBar, Dashboard, Game Hub, or Bookmark Modal
  // CRITICAL SCROLL-UP FIX: Always keep the outer viewport scrollTop pinned to 0 and reset Game Hub
  // scroll cleanly when returning to Ribbon/TopBar so the Top Ribbon tiles NEVER stay clipped off-screen!
  useEffect(() => {
    if (stageViewportRef.current && stageViewportRef.current.scrollTop !== 0) {
      stageViewportRef.current.scrollTop = 0;
    }
    if (focusZone === "topbar") {
      clearSpatialFocus(dashboardScrollRef.current);
      clearSpatialFocus(hubScrollRef.current);
      if (hubScrollRef.current) hubScrollRef.current.scrollTop = 0;
      focusFirstIn(topBarRef.current);
    } else if (focusZone === "dashboard") {
      clearSpatialFocus(topBarRef.current);
      focusFirstIn(dashboardScrollRef.current);
    } else if (focusZone === "hub") {
      clearSpatialFocus(topBarRef.current);
      window.setTimeout(() => {
        if (stageViewportRef.current) stageViewportRef.current.scrollTop = 0;
        focusFirstIn(hubScrollRef.current);
      }, 140);
    } else {
      clearSpatialFocus(topBarRef.current);
      clearSpatialFocus(dashboardScrollRef.current);
      clearSpatialFocus(hubScrollRef.current);
      if (focusZone === "ribbon" && hubScrollRef.current) {
        hubScrollRef.current.scrollTop = 0;
      }
    }
  }, [focusZone]);

  useEffect(() => {
    if (bookmarkModalOpen) {
      window.setTimeout(() => focusFirstIn(bookmarkModalRef.current), 60);
    }
  }, [bookmarkModalOpen]);

  // Right Analog Stick smooth scrolling inside Dashboard & Game Hub
  useEffect(() => {
    return controllerBus.subscribeSticks((st) => {
      if (activeScreen !== "home" || controlCenterOpen || trophyModalOpen || donateModalOpen || isOnboardingActive || telemetryHistoryOpen || addGameModalOpen || gameOptionsGameId || tileCropGameId || virtualKeyboard || fileBrowser || videoPlayer) {
        return;
      }
      if (Math.abs(st.ry) > 0.36 && Math.abs(st.ry) > Math.abs(st.rx) * 1.15) {
        if (homeTab === "games" && activeRibbonItem.kind === "dashboard" && dashboardScrollRef.current) {
          dashboardScrollRef.current.scrollTop += st.ry * 18;
        } else if (focusZone === "hub" && hubScrollRef.current) {
          hubScrollRef.current.scrollTop += st.ry * 18;
        }
      }
    });
  }, [
    activeScreen,
    controlCenterOpen,
    donateModalOpen,
    isOnboardingActive,
    telemetryHistoryOpen,
    addGameModalOpen,
    gameOptionsGameId,
    tileCropGameId,
    virtualKeyboard,
    fileBrowser,
    videoPlayer,
    homeTab,
    activeRibbonItem.kind,
    focusZone,
  ]);

  const handleOpenExePicker = useCallback(() => {
    openAddGameModal();
  }, [openAddGameModal]);

  const openAddBookmarkModal = useCallback(() => {
    ps5Audio.playSelect();
    setBmUrl("");
    setBmTitle("");
    setBmAccent("#0070d1");
    setBookmarkModalOpen(true);
  }, []);

  const submitBookmark = useCallback(async () => {
    if (!bmUrl.trim()) return;
    ps5Audio.playSelect();
    await addCustomBookmark(bmUrl, bmTitle, bmAccent);
    setBookmarkModalOpen(false);
  }, [bmUrl, bmTitle, bmAccent, addCustomBookmark]);

  const activateFocusedItem = useCallback(() => {
    ps5Audio.playSelect();
    if (homeTab === "media") {
      if (!activeMediaTile) return;
      if (activeMediaTile.kind === "browser") {
        setActiveScreen("browser");
      } else if (activeMediaTile.kind === "transmission") {
        setActiveScreen("torrents");
      } else if (activeMediaTile.kind === "media_gallery") {
        setActiveScreen("media_gallery");
      } else if (activeMediaTile.kind === "trophies") {
        openTrophyModal(null, false);
      } else if (activeMediaTile.kind === "add_bookmark") {
        openAddBookmarkModal();
      } else if (activeMediaTile.url) {
        openBrowserWithUrl(activeMediaTile.url);
      }
      return;
    }

    if (activeRibbonItem.kind === "dashboard") {
      return;
    }
    if (activeRibbonItem.kind === "library") {
      setActiveScreen("library");
      return;
    }
    if (activeGame) {
      const isThisRunning = runningGame?.gameId === activeGame.id;
      if (isThisRunning) {
        if (heroBtnIndex === 0) {
          void returnToGame();
        } else if (heroBtnIndex === 1) {
          void stopRunningGame();
        } else if (heroBtnIndex === 2) {
          setGameOptionsGameId(activeGame.id);
        } else if (heroBtnIndex === 3 && activeGame.videos[0]) {
          openGameTrailersInPlayer(activeGame, 0);
        }
      } else {
        if (heroBtnIndex === 1) {
          setGameOptionsGameId(activeGame.id);
        } else if (heroBtnIndex === 2 && activeGame.videos[0]) {
          openGameTrailersInPlayer(activeGame, 0);
        } else {
          void launchGame(activeGame.id);
        }
      }
    }
  }, [
    homeTab,
    activeMediaTile,
    activeRibbonItem,
    activeGame,
    heroBtnIndex,
    runningGame,
    setActiveScreen,
    openBrowserWithUrl,
    openAddBookmarkModal,
    openGameTrailersInPlayer,
    returnToGame,
    stopRunningGame,
    launchGame,
    setGameOptionsGameId,
  ]);

  const isInputActive =
    activeScreen === "home" &&
    !controlCenterOpen &&
    !trophyModalOpen &&
    !donateModalOpen &&
    !isOnboardingActive &&
    !telemetryHistoryOpen &&
    !addGameModalOpen &&
    !gameOptionsGameId &&
    !tileCropGameId &&
    !virtualKeyboard &&
    !fileBrowser &&
    !videoPlayer &&
    !hardwareChangeModalOpen;

  const handleInput = useCallback(
    (action: string) => {
      if (lightboxUrl) {
        if (action === "circle" || action === "cross") {
          ps5Audio.playBack();
          setLightboxUrl(null);
        }
        return true;
      }

      if (bookmarkModalOpen) {
        if (action === "circle") {
          ps5Audio.playBack();
          setBookmarkModalOpen(false);
        } else if (action === "r2") {
          void submitBookmark();
        } else if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(bookmarkModalRef.current, action);
        } else if (action === "cross") {
          activateSpatialFocus(bookmarkModalRef.current);
        }
        return true;
      }

      if (action === "l1") {
        setHomeTab("games");
        setFocusZone("ribbon");
        return true;
      }
      if (action === "r1") {
        setHomeTab("media");
        setFocusZone("ribbon");
        return true;
      }

      if (action === "options" && homeTab === "games" && activeGame) {
        ps5Audio.playSelect();
        setGameOptionsGameId(activeGame.id);
        return true;
      }

      if (action === "options" && homeTab === "media" && activeMediaTile?.custom) {
        ps5Audio.playBack();
        void removeBookmark(activeMediaTile.id);
        setSelectedMediaIndex(Math.max(0, clampedMediaIdx - 1));
        return true;
      }

      if (focusZone === "topbar") {
        if (action === "left" || action === "right") {
          moveSpatialFocus(topBarRef.current, action);
        } else if (action === "down" || action === "circle") {
          ps5Audio.playMove();
          setFocusZone("ribbon");
        } else if (action === "cross") {
          activateSpatialFocus(topBarRef.current);
        }
        return true;
      }

      if (focusZone === "dashboard") {
        if (action === "circle") {
          ps5Audio.playBack();
          dashboardScrollRef.current?.scrollTo({ top: 0, behavior: "smooth" });
          setFocusZone("ribbon");
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          const res = moveSpatialFocus(dashboardScrollRef.current, action);
          if (res === "edge" && action === "up") {
            ps5Audio.playMove();
            dashboardScrollRef.current?.scrollTo({ top: 0, behavior: "smooth" });
            setFocusZone("ribbon");
          }
        } else if (action === "cross") {
          activateSpatialFocus(dashboardScrollRef.current);
        }
        return true;
      }

      if (focusZone === "hub") {
        if (action === "circle") {
          ps5Audio.playBack();
          setFocusZone("hero");
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          const res = moveSpatialFocus(hubScrollRef.current, action);
          if (res === "edge" && action === "up") {
            ps5Audio.playBack();
            setFocusZone("hero");
          }
        } else if (action === "cross") {
          activateSpatialFocus(hubScrollRef.current);
        }
        return true;
      }

      if (focusZone === "hero") {
        const hasVideo = Boolean(activeGame?.videos?.length);
        const isThisRunning = Boolean(activeGame && runningGame?.gameId === activeGame.id);
        const maxBtn = activeGame
          ? isThisRunning
            ? hasVideo
              ? 3
              : 2
            : hasVideo
              ? 2
              : 1
          : 0;
        if (action === "up") {
          ps5Audio.playMove();
          setFocusZone("ribbon");
        } else if (action === "down" && homeTab === "games" && activeGame) {
          ps5Audio.playTab();
          setFocusZone("hub");
        } else if (action === "left") {
          ps5Audio.playMove();
          setHeroBtnIndex((i) => Math.max(0, i - 1));
        } else if (action === "right") {
          ps5Audio.playMove();
          setHeroBtnIndex((i) => Math.min(maxBtn, i + 1));
        } else if (action === "cross") {
          activateFocusedItem();
        } else if (action === "circle") {
          ps5Audio.playBack();
          setFocusZone("ribbon");
        }
        return true;
      }

      // focusZone === "ribbon"
      if (action === "left") {
        ps5Audio.playMove();
        if (homeTab === "games") {
          setSelectedRibbonIndex(Math.max(0, clampedGameIdx - 1));
          setHeroBtnIndex(0);
        } else {
          setSelectedMediaIndex(Math.max(0, clampedMediaIdx - 1));
        }
      } else if (action === "right") {
        ps5Audio.playMove();
        if (homeTab === "games") {
          setSelectedRibbonIndex(Math.min(ribbonItems.length - 1, clampedGameIdx + 1));
          setHeroBtnIndex(0);
        } else {
          setSelectedMediaIndex(Math.min(mediaTiles.length - 1, clampedMediaIdx + 1));
        }
      } else if (action === "up") {
        ps5Audio.playMove();
        setFocusZone("topbar");
      } else if (action === "down") {
        ps5Audio.playMove();
        if (homeTab === "games" && activeRibbonItem.kind === "dashboard") {
          setFocusZone("dashboard");
        } else {
          setFocusZone("hero");
        }
      } else if (action === "cross") {
        if (homeTab === "games" && activeRibbonItem.kind === "dashboard") {
          ps5Audio.playMove();
          setFocusZone("dashboard");
        } else {
          activateFocusedItem();
        }
      }
      return true;
    },
    [
      lightboxUrl,
      bookmarkModalOpen,
      submitBookmark,
      focusZone,
      homeTab,
      activeGame,
      activeMediaTile,
      activeRibbonItem,
      clampedGameIdx,
      clampedMediaIdx,
      ribbonItems.length,
      mediaTiles.length,
      setHomeTab,
      setGameOptionsGameId,
      removeBookmark,
      setSelectedRibbonIndex,
      setSelectedMediaIndex,
      activateFocusedItem,
    ],
  );

  useConsoleInput(10, isInputActive, handleInput);

  const formatPlaytime = (mins: number) => {
    if (mins <= 0) return t.common.never;
    const h = Math.floor(mins / 60);
    const m = mins % 60;
    return h > 0 ? `${h}${t.common.hours} ${m}${t.common.minutes}` : `${m}${t.common.minutes}`;
  };

  const localizedShortDesc = (g: Game) => {
    if (settings.language === "hu" && g.shortDescriptionHu) return g.shortDescriptionHu;
    return g.shortDescriptionEn || g.descriptionEn.slice(0, 180) || t.home.noDescription;
  };

  const localizedFullDesc = (g: Game) => {
    if (settings.language === "hu" && g.descriptionHu) return g.descriptionHu;
    return g.descriptionEn || g.shortDescriptionEn || t.home.noDescription;
  };

  const isDashboardActive = homeTab === "games" && activeRibbonItem.kind === "dashboard";
  const tileSize = settings.appearance?.tileSize || "standard";
  const ribbonAnim = settings.appearance?.ribbonAnimation || "ps5_bounce";
  // Classic clean 1:1 rounded square console tiles — full-bleed real cover art with aspect ratio preserved (`object-cover object-top`)!
  const tileBoxClass =
    tileSize === "compact"
      ? "w-[6.75rem] h-[6.75rem]"
      : tileSize === "large"
        ? "w-[8.75rem] h-[8.75rem]"
        : "w-[7.75rem] h-[7.75rem]";

  const formatDiskSize = (bytes: number | null | undefined) => {
    if (!bytes || bytes <= 0) return null;
    const gb = bytes / (1024 * 1024 * 1024);
    if (gb >= 1) return `${gb.toFixed(gb >= 100 ? 0 : 1)} GB`;
    const mb = bytes / (1024 * 1024);
    return `${Math.round(mb)} MB`;
  };

  const formatLastPlayed = (iso: string | null | undefined) => {
    if (!iso) return null;
    try {
      const d = new Date(iso);
      if (Number.isNaN(d.getTime())) return null;
      return d.toLocaleDateString(settings.language === "hu" ? "hu-HU" : "en-US", {
        month: "short",
        day: "numeric",
      });
    } catch {
      return null;
    }
  };

  return (
    <div className="relative z-10 flex flex-col h-full w-full overflow-hidden">
      <TopBar topBarRef={topBarRef} />

      <div
        ref={stageViewportRef}
        onScroll={(e) => {
          if (e.currentTarget.scrollTop !== 0) {
            e.currentTarget.scrollTop = 0;
          }
        }}
        className="flex-1 relative overflow-hidden"
      >
        <motion.div
          animate={{ y: focusZone === "hub" && activeGame ? "-76vh" : "0vh" }}
          transition={{ duration: 0.45, ease: [0.22, 1, 0.36, 1] }}
          className={activeGame ? "h-[180vh] w-full flex flex-col" : "h-full w-full flex flex-col"}
        >
          {/* ============================================================== */}
          {/* ABOVE THE FOLD: UNOBSTRUCTED 360° HALO RIBBON + CONSOLE STAGE  */}
          {/* ============================================================== */}
          <div
            className={`${
              activeGame ? "h-[88vh]" : "h-full"
            } flex flex-col ${isDashboardActive ? "justify-start" : "justify-between"} px-6 xl:px-10 pb-8 overflow-visible`}
          >
            {/* Horizontal GPU-Composited PS5 Tile Ribbon — ZERO overlap under Games/Media bar, ONLY focused tile pops! */}
            <div className="shrink-0 relative z-20">
              <div
                ref={ribbonScrollRef}
                className="flex items-center gap-2.5 overflow-x-auto no-scrollbar pt-8 pb-8 -mb-5 px-10 -mx-8"
              >
                {homeTab === "games"
                  ? ribbonItems.map((item, idx) => {
                      const isSelected = idx === clampedGameIdx;
                      const isRing = isSelected && focusZone === "ribbon";

                      if (item.kind === "dashboard") {
                        return (
                          <button
                            key="tile-dashboard"
                            data-ribbon-anim={ribbonAnim}
                            onClick={() => {
                              ps5Audio.playMove();
                              setSelectedRibbonIndex(idx);
                              setFocusZone("ribbon");
                            }}
                            onMouseMove={(e) =>
                              handleRibbonMouseMove(e, () => {
                                if (clampedGameIdx !== idx) {
                                  ps5Audio.playMove();
                                  setSelectedRibbonIndex(idx);
                                }
                              })
                            }
                            style={{
                              transform: isSelected
                                ? "translate3d(0, -5px, 0) scale(1)"
                                : "translate3d(0, 0, 0) scale(0.84)",
                              boxShadow: isRing
                                ? "0 0 0 2.5px rgba(255,255,255,0.98), 0 0 24px rgba(56,189,248,0.65), 0 16px 36px -6px rgba(0,112,209,0.85)"
                                : isSelected
                                  ? "0 0 0 1.5px rgba(255,255,255,0.55), 0 12px 28px -8px rgba(0,112,209,0.55)"
                                  : "0 10px 22px -10px rgba(0,0,0,0.72)",
                            }}
                            className={`ps5-ribbon-tile relative shrink-0 ${tileBoxClass} rounded-[1.35rem] flex flex-col items-center justify-center gap-1.5 overflow-hidden cursor-pointer ${
                              isSelected ? "ps5-ribbon-active z-20 opacity-100" : "z-10 opacity-78 hover:opacity-100"
                            } ${
                              isRing
                                ? "bg-gradient-to-br from-[#0ea5e9] via-[#0070d1] to-indigo-950"
                                : "bg-gradient-to-br from-slate-800/85 to-slate-950/90 border border-white/16 backdrop-blur-md"
                            }`}
                          >
                            <span className="pointer-events-none absolute inset-0 rounded-[inherit] ring-1 ring-inset ring-white/24 bg-gradient-to-b from-white/22 via-transparent to-black/35" />
                            <LayoutDashboard className="relative z-10 w-8 h-8 text-white drop-shadow-[0_2px_8px_rgba(0,0,0,0.45)]" />
                            <span className="relative z-10 text-[0.72rem] font-semibold text-white tracking-wide">
                              {t.dashboard.tileTitle}
                            </span>
                          </button>
                        );
                      }

                      if (item.kind === "library") {
                        return (
                          <button
                            key="tile-library"
                            data-ribbon-anim={ribbonAnim}
                            onClick={() => {
                              setSelectedRibbonIndex(idx);
                              setFocusZone("ribbon");
                              ps5Audio.playSelect();
                              setActiveScreen("library");
                            }}
                            onMouseMove={(e) =>
                              handleRibbonMouseMove(e, () => {
                                if (clampedGameIdx !== idx) {
                                  ps5Audio.playMove();
                                  setSelectedRibbonIndex(idx);
                                }
                              })
                            }
                            style={{
                              transform: isSelected
                                ? "translate3d(0, -5px, 0) scale(1)"
                                : "translate3d(0, 0, 0) scale(0.84)",
                              boxShadow: isRing
                                ? "0 0 0 2.5px rgba(255,255,255,0.98), 0 0 24px rgba(99,102,241,0.62), 0 16px 36px -6px rgba(56,189,248,0.78)"
                                : isSelected
                                  ? "0 0 0 1.5px rgba(255,255,255,0.55), 0 12px 28px -8px rgba(56,189,248,0.5)"
                                  : "0 10px 22px -10px rgba(0,0,0,0.72)",
                            }}
                            className={`ps5-ribbon-tile relative shrink-0 ${tileBoxClass} rounded-[1.35rem] flex flex-col items-center justify-center gap-1.5 overflow-hidden cursor-pointer ${
                              isSelected ? "ps5-ribbon-active z-20 opacity-100" : "z-10 opacity-78 hover:opacity-100"
                            } ${
                              isRing
                                ? "bg-gradient-to-br from-sky-500/85 via-indigo-700/90 to-slate-950"
                                : "bg-gradient-to-br from-slate-800/85 to-slate-950/90 border border-white/16 backdrop-blur-md"
                            }`}
                          >
                            <span className="pointer-events-none absolute inset-0 rounded-[inherit] ring-1 ring-inset ring-white/24 bg-gradient-to-b from-white/22 via-transparent to-black/35" />
                            <Grid2x2 className="relative z-10 w-8 h-8 text-white drop-shadow" />
                            <span className="relative z-10 px-2.5 py-0.5 rounded-full bg-black/40 border border-white/15 text-[0.68rem] font-bold text-white tabular-nums">
                              {visibleGames.length}
                            </span>
                          </button>
                        );
                      }

                      const g = item.game;
                      // Prefer monitor-matched HiDPI Lanczos3 square tile PNG (`g.tilePath`) for razor-sharp 4K/1440p clarity!
                      const coverUrl =
                        resolveAssetUrl(g.tilePath) ||
                        resolveAssetUrl(g.coverPath) ||
                        resolveAssetUrl(g.heroPath);
                      const isRunningThis = runningGame?.gameId === g.id;
                      const glowAccent = g.accentColor || "#0070d1";

                      return (
                        <button
                          key={g.id}
                          data-ribbon-anim={ribbonAnim}
                          onClick={() => {
                            if (idx === clampedGameIdx) {
                              void launchGame(g.id);
                            } else {
                              ps5Audio.playMove();
                              setSelectedRibbonIndex(idx);
                              setFocusZone("ribbon");
                            }
                          }}
                          onMouseMove={(e) =>
                            handleRibbonMouseMove(e, () => {
                              if (clampedGameIdx !== idx) {
                                ps5Audio.playMove();
                                setSelectedRibbonIndex(idx);
                              }
                            })
                          }
                          className={`ps5-ribbon-tile relative shrink-0 ${tileBoxClass} rounded-[1.35rem] overflow-hidden cursor-pointer ${
                            isSelected
                              ? "ps5-ribbon-active z-20 opacity-100"
                              : "z-10 opacity-84 hover:opacity-100 border border-white/16"
                          }`}
                          style={{
                            background: `linear-gradient(145deg, ${glowAccent}99, #090e1c)`,
                            transform: isSelected
                              ? "translate3d(0, -5px, 0) scale(1)"
                              : "translate3d(0, 0, 0) scale(0.84)",
                            boxShadow: isRing
                              ? `0 0 0 2.5px rgba(255,255,255,0.98), 0 0 24px ${glowAccent}85, 0 16px 36px -6px ${glowAccent}d5`
                              : isSelected
                                ? `0 0 0 1.5px rgba(255,255,255,0.65), 0 12px 28px -8px ${glowAccent}99`
                                : "0 10px 22px -10px rgba(0,0,0,0.72)",
                          }}
                        >
                          {coverUrl ? (
                            <img
                              src={coverUrl}
                              alt={g.title}
                              loading="eager"
                              decoding="async"
                              className={`w-full h-full object-cover object-center transition-[filter] duration-200 ${
                                isSelected ? "brightness-105 contrast-[1.04]" : "brightness-90"
                              }`}
                              draggable={false}
                            />
                          ) : (
                            <div className="w-full h-full flex flex-col items-center justify-center p-2 text-center">
                              <Gamepad2 className="w-7 h-7 text-white/85 mb-1 drop-shadow" />
                              <span className="text-[0.68rem] font-semibold text-white line-clamp-2 leading-tight">
                                {g.title}
                              </span>
                            </div>
                          )}
                          {/* 4K Specular Top Glass Bevel & Subtle Vignette */}
                          <span className="pointer-events-none absolute inset-0 rounded-[inherit] ring-1 ring-inset ring-white/24 bg-gradient-to-b from-white/18 via-transparent to-black/38" />
                          {g.favorite && (
                            <span className="absolute top-1.5 right-1.5 w-5 h-5 rounded-full bg-black/60 backdrop-blur border border-white/15 flex items-center justify-center shadow">
                              <Star className="w-3 h-3 text-amber-300 fill-amber-300" />
                            </span>
                          )}
                          {isRunningThis && (
                            <span className="absolute bottom-1.5 inset-x-1.5 py-0.5 rounded-full bg-emerald-400 text-[0.55rem] font-extrabold uppercase tracking-wider text-slate-950 text-center shadow-lg">
                              {t.common.playing}
                            </span>
                          )}
                        </button>
                      );
                    })
                  : mediaTiles.map((tile, idx) => {
                      const isSelected = idx === clampedMediaIdx;
                      const isRing = isSelected && focusZone === "ribbon";

                      if (tile.kind === "add_bookmark") {
                        return (
                          <button
                            key={tile.id}
                            data-ribbon-anim={ribbonAnim}
                            onClick={openAddBookmarkModal}
                            onMouseMove={(e) =>
                              handleRibbonMouseMove(e, () => {
                                if (clampedMediaIdx !== idx) {
                                  ps5Audio.playMove();
                                  setSelectedMediaIndex(idx);
                                }
                              })
                            }
                            style={{
                              transform: isSelected
                                ? "translate3d(0, -5px, 0) scale(1)"
                                : "translate3d(0, 0, 0) scale(0.84)",
                              boxShadow: isRing
                                ? "0 0 0 2.5px rgba(255,255,255,0.98), 0 0 24px rgba(56,189,248,0.65), 0 16px 36px -6px rgba(56,189,248,0.75)"
                                : "0 10px 22px -10px rgba(0,0,0,0.7)",
                            }}
                            className={`ps5-ribbon-tile relative shrink-0 ${tileBoxClass} rounded-[1.35rem] flex flex-col items-center justify-center gap-1.5 px-2 overflow-hidden cursor-pointer ${
                              isSelected ? "ps5-ribbon-active z-20 opacity-100" : "z-10 opacity-78 hover:opacity-100"
                            } ${
                              isRing
                                ? "bg-gradient-to-br from-sky-500/60 to-indigo-900/90"
                                : "bg-white/10 border border-dashed border-white/25 backdrop-blur-md"
                            }`}
                          >
                            <Plus className="w-8 h-8 text-white" />
                            <span className="text-[0.65rem] font-semibold text-white/95 text-center leading-tight line-clamp-2">
                              {tile.title}
                            </span>
                          </button>
                        );
                      }

                      const iconKey =
                        tile.kind === "browser"
                          ? "prime-browser"
                          : tile.kind === "transmission"
                            ? "primetorrent"
                            : tile.url || tile.id;

                      return (
                        <button
                          key={tile.id}
                          data-ribbon-anim={ribbonAnim}
                          onClick={() => {
                            setSelectedMediaIndex(idx);
                            if (tile.kind === "browser") setActiveScreen("browser");
                            else if (tile.kind === "transmission") setActiveScreen("torrents");
                            else if (tile.kind === "media_gallery") setActiveScreen("media_gallery");
                            else if (tile.kind === "trophies") openTrophyModal(null, false);
                            else if (tile.url) openBrowserWithUrl(tile.url);
                          }}
                          onMouseMove={(e) =>
                            handleRibbonMouseMove(e, () => {
                              if (clampedMediaIdx !== idx) {
                                ps5Audio.playMove();
                                setSelectedMediaIndex(idx);
                              }
                            })
                          }
                          className={`ps5-ribbon-tile relative shrink-0 ${tileBoxClass} rounded-[1.35rem] flex flex-col items-center justify-center gap-2 px-2 overflow-hidden cursor-pointer ${
                            isSelected
                              ? "ps5-ribbon-active z-20 opacity-100"
                              : "z-10 opacity-84 hover:opacity-100 border border-white/16"
                          }`}
                          style={{
                            background: `linear-gradient(150deg, ${tile.accent}dd 0%, #091020 100%)`,
                            transform: isSelected
                              ? "translate3d(0, -5px, 0) scale(1)"
                              : "translate3d(0, 0, 0) scale(0.84)",
                            boxShadow: isRing
                              ? `0 0 0 2.5px rgba(255,255,255,0.98), 0 0 24px ${tile.accent}80, 0 16px 36px -6px ${tile.accent}d5`
                              : "0 10px 22px -10px rgba(0,0,0,0.72)",
                          }}
                        >
                          <span className="pointer-events-none absolute inset-0 rounded-[inherit] ring-1 ring-inset ring-white/24 bg-gradient-to-b from-white/22 via-transparent to-black/35" />
                          <span className="relative z-10 w-11 h-11 rounded-2xl bg-black/25 backdrop-blur-sm border border-white/15 flex items-center justify-center shadow-inner">
                            {tile.kind === "media_gallery" ? (
                              <Camera className="w-6 h-6 text-white drop-shadow-md" />
                            ) : tile.kind === "trophies" ? (
                              <Trophy className="w-6 h-6 text-amber-200 drop-shadow-md" />
                            ) : (
                              <BrandIcon
                                idOrUrl={iconKey}
                                className="w-7 h-7 drop-shadow-md"
                              />
                            )}
                          </span>
                          <span className="relative z-10 text-[0.7rem] font-semibold text-white/95 leading-tight text-center max-w-full truncate">
                            {tile.title}
                          </span>
                          {tile.kind === "transmission" && txActiveCount > 0 && (
                            <span className="absolute top-1.5 right-1.5 px-1.5 py-0.5 rounded-full bg-white text-slate-950 text-[0.6rem] font-bold shadow">
                              {txActiveCount}
                            </span>
                          )}
                          {tile.kind === "media_gallery" && capturedMediaCount > 0 && (
                            <span className="absolute top-1.5 right-1.5 px-1.5 py-0.5 rounded-full bg-white text-slate-950 text-[0.6rem] font-bold shadow">
                              {capturedMediaCount}
                            </span>
                          )}
                        </button>
                      );
                    })}
              </div>

              {/* Active Tile Label directly under ribbon */}
              <div className="h-5 pl-2 pt-0.5 flex items-center gap-3">
                <span className="text-sm font-semibold text-white/95 tracking-wide drop-shadow">
                  {homeTab === "media"
                    ? activeMediaTile?.title
                    : activeRibbonItem.kind === "dashboard"
                      ? t.dashboard.tileTitle
                      : activeRibbonItem.kind === "library"
                        ? t.home.gameLibrary
                        : activeGame?.title}
                </span>
                {isScanning && (
                  <span className="inline-flex items-center gap-1.5 text-xs text-sky-300 animate-pulse">
                    <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                    {t.home.scanning}
                  </span>
                )}
              </div>
            </div>

            {/* Stage Content: Instant crisp stage switching (ZERO AnimatePresence mode="wait" 300ms exit queue!) */}
            {isDashboardActive ? (
              <DashboardHub
                key="ps5-dashboard-hub"
                scrollRef={dashboardScrollRef}
                onOpenExePicker={handleOpenExePicker}
              />
            ) : homeTab === "media" && activeMediaTile ? (
              <motion.div
                key={`media-${activeMediaTile.id}`}
                initial={{ opacity: 0.35, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.14 }}
                className="flex items-end justify-between gap-10 pb-4"
              >
                  <div className="max-w-2xl">
                    <div className="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-white/10 border border-white/15 text-xs font-medium text-sky-200 mb-4">
                      {activeMediaTile.kind === "transmission"
                        ? txConnected
                          ? t.media.connected
                          : t.media.offline
                        : t.tabs.media}
                    </div>
                    <h2 className="text-5xl font-semibold tracking-tight text-white">
                      {activeMediaTile.title}
                    </h2>
                    <p className="mt-3 text-base text-white/75 leading-relaxed">
                      {activeMediaTile.subtitle}
                    </p>

                    <div className="mt-7 flex items-center gap-3.5">
                      <button
                        onClick={activateFocusedItem}
                        className={`ps5-pill-btn h-13 px-9 rounded-full font-semibold text-base flex items-center gap-2.5 cursor-pointer ${
                          focusZone === "hero"
                            ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                            : "bg-white/92 text-slate-950 hover:bg-white"
                        }`}
                      >
                        {activeMediaTile.kind === "add_bookmark" ? (
                          <>
                            <Plus className="w-5 h-5" />
                            {t.media.addBookmarkTile}
                          </>
                        ) : (
                          <>
                            <Play className="w-4 h-4 fill-current" />
                            {activeMediaTile.kind === "browser"
                              ? t.media.openBrowser
                              : activeMediaTile.kind === "transmission"
                                ? t.media.openTransmission
                                : t.media.launchApp}
                          </>
                        )}
                      </button>

                      {activeMediaTile.custom && (
                        <button
                          onClick={() => {
                            ps5Audio.playBack();
                            void removeBookmark(activeMediaTile.id);
                            setSelectedMediaIndex(Math.max(0, clampedMediaIdx - 1));
                          }}
                          className="h-13 px-6 rounded-full bg-rose-500/20 hover:bg-rose-500 border border-rose-400/35 text-rose-100 hover:text-white text-sm font-semibold flex items-center gap-2 transition cursor-pointer"
                        >
                          <Trash2 className="w-4 h-4" />
                          <span>{t.media.deleteBookmark}</span>
                        </button>
                      )}
                    </div>
                  </div>

                  {activeMediaTile.kind === "transmission" && (
                    <div className="ps5-glass rounded-3xl p-6 w-[340px] space-y-3">
                      <div className="flex items-center justify-between text-sm">
                        <span className="text-white/60">{t.torrents.downloadSpeed}</span>
                        <span className="font-semibold text-sky-300 tabular-nums">
                          {formatSpeed(txDownloadSpeed)}
                        </span>
                      </div>
                      <div className="flex items-center justify-between text-sm">
                        <span className="text-white/60">{t.torrents.uploadSpeed}</span>
                        <span className="font-semibold text-emerald-300 tabular-nums">
                          {formatSpeed(txUploadSpeed)}
                        </span>
                      </div>
                      <div className="flex items-center justify-between text-sm">
                        <span className="text-white/60">{t.torrents.active}</span>
                        <span className="font-semibold text-white">
                          {txActiveCount} {t.media.activeTransfers}
                        </span>
                      </div>
                    </div>
                  )}
                </motion.div>
              ) : activeRibbonItem.kind === "game" && activeGame ? (
                /* PURE, CLEAN PS5 GAME HERO STAGE (NO WIDGET CLUTTER!) */
                <motion.div
                  key={`game-${activeGame.id}`}
                  initial={{ opacity: 0, y: 18 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -12 }}
                  transition={{ duration: 0.32 }}
                  className="flex items-end justify-between gap-10 pb-3"
                >
                  <div className="max-w-2xl">
                    <div className="flex items-center gap-2.5 flex-wrap mb-4">
                      <SourceBadge source={activeGame.source} />
                      {activeGame.releaseDate && (
                        <span className="text-xs text-white/65">{activeGame.releaseDate}</span>
                      )}
                      {activeGame.metacritic && (
                        <span className="px-2 py-0.5 rounded-md bg-emerald-500/20 border border-emerald-400/40 text-emerald-300 text-xs font-bold">
                          MC {activeGame.metacritic}
                        </span>
                      )}
                      {formatDiskSize(activeGame.installSizeBytes) && (
                        <span className="px-2 py-0.5 rounded-md bg-white/10 border border-white/18 text-white/85 text-xs font-semibold tabular-nums">
                          {formatDiskSize(activeGame.installSizeBytes)}
                        </span>
                      )}
                      {formatLastPlayed(activeGame.lastPlayed) && (
                        <span className="px-2 py-0.5 rounded-md bg-white/8 border border-white/12 text-white/70 text-xs">
                          {settings.language === "hu" ? "Utoljára:" : "Last:"}{" "}
                          {formatLastPlayed(activeGame.lastPlayed)}
                        </span>
                      )}
                      {activeGame.videos?.length > 0 && (
                        <span className="px-2 py-0.5 rounded-md bg-sky-500/20 border border-sky-400/35 text-sky-200 text-xs font-medium flex items-center gap-1">
                          <Film className="w-3 h-3" />
                          {activeGame.videos.length}
                        </span>
                      )}
                      {activeGame.hltb &&
                        (activeGame.hltb.mainHours != null ||
                          activeGame.hltb.mainExtraHours != null) && (
                          <span className="px-2.5 py-0.5 rounded-md bg-indigo-500/22 border border-indigo-400/40 text-indigo-100 text-xs font-semibold flex items-center gap-1 tabular-nums">
                            <Clock className="w-3 h-3 text-sky-300" />
                            <span>
                              HLTB{" "}
                              {activeGame.hltb.mainHours != null
                                ? `${activeGame.hltb.mainHours}h`
                                : `${activeGame.hltb.mainExtraHours}h`}
                              {activeGame.hltb.completionistHours != null
                                ? ` / 100%: ${activeGame.hltb.completionistHours}h`
                                : ""}
                            </span>
                          </span>
                        )}
                      {activeGame.controllerSupport === "xbox" && (
                        <span className="px-2.5 py-0.5 rounded-md bg-emerald-500/20 border border-emerald-400/40 text-emerald-200 text-xs font-semibold flex items-center gap-1">
                          <Gamepad2 className="w-3 h-3" />
                          <span>{t.gameOptions.controllerSupportModes.xbox}</span>
                        </span>
                      )}
                      {activeGame.controllerSupport === "playstation" && (
                        <span className="px-2.5 py-0.5 rounded-md bg-sky-500/20 border border-sky-400/40 text-sky-200 text-xs font-semibold flex items-center gap-1">
                          <Gamepad2 className="w-3 h-3" />
                          <span>{t.gameOptions.controllerSupportModes.playstation}</span>
                        </span>
                      )}
                      {/* Detected Graphics API & Upscaler / Tech Stack Pills (DLSS, FSR, XeSS, Reflex, DX12, Vulkan, DirectStorage!) */}
                      {(() => {
                        const apiTag =
                          activeGamePerf?.displayPerf?.graphicsApi || activeGame.graphicsApi;
                        const techSet = new Set<string>();
                        if (apiTag) techSet.add(apiTag);
                        (activeGamePerf?.displayPerf?.detectedTech ?? []).forEach((tg) =>
                          techSet.add(tg),
                        );
                        (activeGame.detectedTech ?? []).forEach((tg) => techSet.add(tg));
                        return Array.from(techSet)
                          .slice(0, 6)
                          .map((tag) => (
                            <span
                              key={tag}
                              className={`px-2 py-0.5 rounded-md border text-[11px] font-bold tracking-tight ${techBadgeClass(tag)}`}
                            >
                              {tag}
                            </span>
                          ));
                      })()}
                    </div>

                    {resolveAssetUrl(activeGame.logoPath) ? (
                      <img
                        src={resolveAssetUrl(activeGame.logoPath)!}
                        alt={activeGame.title}
                        className="max-h-28 max-w-[450px] object-contain object-left drop-shadow-[0_10px_28px_rgba(0,0,0,0.85)]"
                        draggable={false}
                      />
                    ) : (
                      <h2 className="text-5xl font-bold tracking-tight text-white drop-shadow-[0_6px_24px_rgba(0,0,0,0.8)]">
                        {activeGame.title}
                      </h2>
                    )}

                    <p className="mt-3.5 text-[15px] text-white/84 leading-relaxed line-clamp-3 max-w-2xl">
                      {localizedShortDesc(activeGame)}
                    </p>

                    <div className="mt-7 flex items-center gap-3.5 flex-wrap">
                      {runningGame?.gameId === activeGame.id ? (
                        <>
                          {/* Primary: Return to Running Game */}
                          <button
                            onClick={() => void returnToGame()}
                            className={`ps5-pill-btn h-13 px-9 rounded-full font-semibold text-base flex items-center gap-2.5 cursor-pointer ${
                              focusZone === "hero" && heroBtnIndex === 0
                                ? "bg-emerald-400 text-slate-950 ps5-focus-ring scale-105"
                                : "bg-emerald-400/92 text-slate-950 hover:bg-emerald-300"
                            }`}
                          >
                            <Play className="w-4 h-4 fill-current" />
                            <span>{t.controlCenter.returnToGame}</span>
                          </button>

                          {/* Secondary: Stop Running Game */}
                          <button
                            onClick={() => void stopRunningGame()}
                            className={`ps5-pill-btn h-13 px-7 rounded-full font-semibold text-sm flex items-center gap-2 cursor-pointer ${
                              focusZone === "hero" && heroBtnIndex === 1
                                ? "bg-rose-500 text-white ps5-focus-ring scale-105"
                                : "bg-rose-500/22 text-rose-100 border border-rose-400/40 hover:bg-rose-500 hover:text-white"
                            }`}
                          >
                            <Square className="w-4 h-4 fill-current" />
                            <span>{t.common.stopGame}</span>
                          </button>
                        </>
                      ) : (
                        <button
                          onClick={() => void launchGame(activeGame.id)}
                          className={`ps5-pill-btn h-13 px-10 rounded-full font-semibold text-base flex items-center gap-2.5 cursor-pointer ${
                            focusZone === "hero" && heroBtnIndex === 0
                              ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                              : "bg-white/92 text-slate-950 hover:bg-white"
                          }`}
                        >
                          <Play className="w-4 h-4 fill-current" />
                          {t.common.play}
                        </button>
                      )}

                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          setGameOptionsGameId(activeGame.id);
                        }}
                        aria-label={t.common.options}
                        className={`ps5-pill-btn w-13 h-13 rounded-full flex items-center justify-center cursor-pointer ${
                          focusZone === "hero" &&
                          heroBtnIndex === (runningGame?.gameId === activeGame.id ? 2 : 1)
                            ? "bg-white text-slate-950 ps5-focus-ring scale-110"
                            : "bg-white/14 text-white border border-white/20 hover:bg-white/24 backdrop-blur-md"
                        }`}
                      >
                        <MoreHorizontal className="w-5 h-5" />
                      </button>

                      {activeGame.videos && activeGame.videos.length > 0 && (
                        <button
                          onClick={() => {
                            ps5Audio.playSelect();
                            openGameTrailersInPlayer(activeGame, 0);
                          }}
                          className={`ps5-pill-btn h-13 px-6 rounded-full font-semibold text-sm flex items-center gap-2 cursor-pointer ${
                            focusZone === "hero" &&
                            heroBtnIndex === (runningGame?.gameId === activeGame.id ? 3 : 2)
                              ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                              : "bg-white/14 text-white border border-white/20 hover:bg-white/24 backdrop-blur-md"
                          }`}
                        >
                          <Film className="w-4 h-4" />
                          <span>{t.home.watchTrailer}</span>
                        </button>
                      )}

                      <button
                        onClick={() => {
                          ps5Audio.playTab();
                          setFocusZone("hub");
                        }}
                        className="ml-2 flex items-center gap-1.5 text-xs text-white/65 hover:text-white transition cursor-pointer"
                      >
                        <ChevronDown className="w-4 h-4 animate-bounce" />
                        <span>{t.home.hubPrompt}</span>
                      </button>
                    </div>

                    {/* RICH GAME HERO MEDIA & ACTIVITY PREVIEW STRIP (Trailers + Crisp Screenshots right on the main page!) */}
                    {((activeGame.videos && activeGame.videos.length > 0) ||
                      (activeGame.screenshots && activeGame.screenshots.length > 0)) && (
                      <div className="mt-5 flex items-center gap-3 overflow-x-auto no-scrollbar pb-1 max-w-[740px]">
                        {activeGame.videos && activeGame.videos.length > 0 && (
                          <button
                            onClick={() => {
                              ps5Audio.playSelect();
                              openGameTrailersInPlayer(activeGame, 0);
                            }}
                            className="group relative w-44 aspect-video rounded-2xl overflow-hidden border border-sky-400/40 hover:border-white bg-black/50 shrink-0 transition cursor-pointer shadow-lg"
                          >
                            {activeGame.videos[0].thumbnail ? (
                              <img
                                src={activeGame.videos[0].thumbnail}
                                alt={activeGame.videos[0].title}
                                className="w-full h-full object-cover group-hover:scale-105 transition duration-300"
                                draggable={false}
                              />
                            ) : (
                              <div className="w-full h-full bg-slate-900" />
                            )}
                            <div className="absolute inset-0 bg-gradient-to-t from-black/80 via-black/20 to-transparent flex items-center justify-center">
                              <span className="w-9 h-9 rounded-full bg-white/92 text-slate-950 flex items-center justify-center shadow-xl group-hover:scale-110 transition">
                                <Play className="w-4 h-4 fill-current ml-0.5" />
                              </span>
                            </div>
                            <span className="absolute bottom-1.5 left-2 right-2 text-[10px] font-bold text-white truncate drop-shadow flex items-center gap-1">
                              <Film className="w-3 h-3 text-sky-300 shrink-0" />
                              <span className="truncate">
                                {settings.language === "hu" ? "Előzetes" : "Trailer"}
                              </span>
                            </span>
                          </button>
                        )}
                        {(activeGame.screenshots ?? []).slice(0, 3).map((shot, si) => {
                          const sUrl = resolveAssetUrl(shot);
                          if (!sUrl) return null;
                          return (
                            <button
                              key={`${shot}-${si}`}
                              onClick={() => {
                                ps5Audio.playSelect();
                                setLightboxUrl(sUrl);
                              }}
                              className="group relative w-40 aspect-video rounded-2xl overflow-hidden border border-white/18 hover:border-white/80 bg-black/45 shrink-0 transition cursor-pointer shadow-lg"
                            >
                              <img
                                src={sUrl}
                                alt={`${activeGame.title} screenshot ${si + 1}`}
                                className="w-full h-full object-cover group-hover:scale-105 transition duration-300"
                                draggable={false}
                              />
                            </button>
                          );
                        })}
                        <button
                          onClick={() => {
                            ps5Audio.playTab();
                            setFocusZone("hub");
                          }}
                          className="h-[90px] px-4 rounded-2xl bg-white/[0.08] hover:bg-white/[0.16] border border-white/15 text-xs font-semibold text-white/85 flex flex-col items-center justify-center gap-1 shrink-0 transition cursor-pointer"
                        >
                          <ChevronDown className="w-4 h-4 text-sky-300" />
                          <span>{settings.language === "hu" ? "Részletek" : "More"}</span>
                        </button>
                      </div>
                    )}
                  </div>

                  {/* Right: Iconic PS5 Floating Activity, Deep Gamer Telemetry & Hardware Gain Card */}
                  <div className="ps5-glass rounded-3xl p-5 w-[390px] shrink-0 space-y-3">
                    <div className="flex items-center justify-between">
                      <div className="flex items-center gap-2 text-xs uppercase tracking-widest text-white/55">
                        <Clock className="w-3.5 h-3.5 text-sky-300" />
                        <span>{t.home.playtime}</span>
                      </div>
                      <span className="text-base font-semibold text-white">
                        {formatPlaytime(activeGame.playtimeMinutes)}
                      </span>
                    </div>

                    {/* Compact HowLongToBeat Strip directly inside the floating Game Info Card! */}
                    {activeGame.hltb &&
                      (activeGame.hltb.mainHours != null ||
                        activeGame.hltb.mainExtraHours != null ||
                        activeGame.hltb.completionistHours != null) && (
                        <div className="border-t border-white/10 pt-2.5 space-y-1.5">
                          <div className="flex items-center justify-between text-[10px]">
                            <span className="uppercase tracking-wider text-indigo-300 font-bold">
                              HowLongToBeat
                            </span>
                            {activeGame.hltb.mainHours != null && activeGame.hltb.mainHours > 0 && (
                              <span className="text-white/60 tabular-nums">
                                {Math.min(
                                  100,
                                  Math.round(
                                    (activeGame.playtimeMinutes / 60 / activeGame.hltb.mainHours) *
                                      100,
                                  ),
                                )}
                                %
                              </span>
                            )}
                          </div>
                          <div className="grid grid-cols-3 gap-1.5 text-center tabular-nums">
                            <div className="rounded-xl bg-white/[0.06] border border-white/10 py-1.5 px-1">
                              <p className="text-[9px] uppercase text-white/50">
                                {settings.language === "hu" ? "Sztori" : "Main"}
                              </p>
                              <p className="text-xs font-bold text-white mt-0.5">
                                {activeGame.hltb.mainHours != null
                                  ? `${activeGame.hltb.mainHours}h`
                                  : "—"}
                              </p>
                            </div>
                            <div className="rounded-xl bg-white/[0.06] border border-white/10 py-1.5 px-1">
                              <p className="text-[9px] uppercase text-white/50">
                                {settings.language === "hu" ? "+ Extra" : "+ Extra"}
                              </p>
                              <p className="text-xs font-bold text-sky-300 mt-0.5">
                                {activeGame.hltb.mainExtraHours != null
                                  ? `${activeGame.hltb.mainExtraHours}h`
                                  : "—"}
                              </p>
                            </div>
                            <div className="rounded-xl bg-white/[0.06] border border-white/10 py-1.5 px-1">
                              <p className="text-[9px] uppercase text-white/50">100%</p>
                              <p className="text-xs font-bold text-amber-300 mt-0.5">
                                {activeGame.hltb.completionistHours != null
                                  ? `${activeGame.hltb.completionistHours}h`
                                  : "—"}
                              </p>
                            </div>
                          </div>
                        </div>
                      )}

                    {/* Per-Game Recorded Deep Telemetry (Avg / 1% / 0.1% / Peak FPS, Frametime, Smoothness, Thermals, FPS/W & Gain!) */}
                    {activeGamePerf?.displayPerf ? (
                      <div className="border-t border-white/10 pt-3 space-y-2.5">
                        <div className="flex items-center justify-between gap-2 text-[11px]">
                          <span className="flex items-center gap-1.5 uppercase tracking-wider text-sky-300 font-semibold">
                            <Activity className="w-3.5 h-3.5" />
                            <span>
                              {settings.language === "hu" ? "Teljesítmény" : "Performance"}
                            </span>
                          </span>
                          <span className="text-[10px] text-white/55 tabular-nums truncate max-w-[195px]">
                            {shortGpuName(activeGamePerf.displayPerf.gpuName)} •{" "}
                            {activeGamePerf.displayPerf.sessions}{" "}
                            {settings.language === "hu" ? "mérés" : "runs"}
                          </span>
                        </div>

                        <div
                          className={`grid gap-1.5 text-center ${
                            activeGamePerf.displayPerf.maxFps != null
                              ? "grid-cols-4"
                              : "grid-cols-3"
                          }`}
                        >
                          <div className="rounded-xl bg-white/[0.06] border border-white/10 py-2 px-1">
                            <p className="text-[9px] uppercase tracking-wider text-white/50">
                              Avg
                            </p>
                            <p
                              className={`text-base font-bold tabular-nums mt-0.5 ${fpsColorClass(activeGamePerf.displayPerf.avgFps)}`}
                            >
                              {Math.round(activeGamePerf.displayPerf.avgFps)}
                            </p>
                          </div>
                          <div className="rounded-xl bg-white/[0.06] border border-white/10 py-2 px-1">
                            <p className="text-[9px] uppercase tracking-wider text-white/50">
                              1% Low
                            </p>
                            <p
                              className={`text-base font-bold tabular-nums mt-0.5 ${fpsColorClass(activeGamePerf.displayPerf.low1Fps)}`}
                            >
                              {Math.round(activeGamePerf.displayPerf.low1Fps)}
                            </p>
                          </div>
                          <div className="rounded-xl bg-white/[0.06] border border-white/10 py-2 px-1">
                            <p className="text-[9px] uppercase tracking-wider text-white/50">
                              0.1%
                            </p>
                            <p
                              className={`text-base font-bold tabular-nums mt-0.5 ${fpsColorClass(activeGamePerf.displayPerf.low01Fps)}`}
                            >
                              {Math.round(activeGamePerf.displayPerf.low01Fps)}
                            </p>
                          </div>
                          {activeGamePerf.displayPerf.maxFps != null && (
                            <div className="rounded-xl bg-white/[0.06] border border-white/10 py-2 px-1">
                              <p className="text-[9px] uppercase tracking-wider text-white/50">
                                Peak
                              </p>
                              <p className="text-base font-bold tabular-nums mt-0.5 text-violet-300">
                                {Math.round(activeGamePerf.displayPerf.maxFps)}
                              </p>
                            </div>
                          )}
                        </div>

                        {/* Pro Frametime, Frame Pacing Smoothness & Bottleneck Row */}
                        {(activeGamePerf.displayPerf.avgFrametimeMs != null ||
                          activeGamePerf.displayPerf.smoothnessScore != null) && (
                          <div className="flex items-center justify-between gap-2 flex-wrap text-[10px] tabular-nums bg-black/30 rounded-xl px-2.5 py-1.5 border border-white/8">
                            {activeGamePerf.displayPerf.avgFrametimeMs != null && (
                              <span className="text-white/75 flex items-center gap-1">
                                <Gauge className="w-3 h-3 text-sky-300" />
                                <span>
                                  {activeGamePerf.displayPerf.avgFrametimeMs.toFixed(1)}ms
                                  {activeGamePerf.displayPerf.p99FrametimeMs != null && (
                                    <span className="text-white/45">
                                      {" "}
                                      (p99 {activeGamePerf.displayPerf.p99FrametimeMs.toFixed(1)}ms)
                                    </span>
                                  )}
                                </span>
                              </span>
                            )}
                            {activeGamePerf.displayPerf.smoothnessScore != null && (
                              <span
                                className={`font-bold ${smoothnessColorClass(activeGamePerf.displayPerf.smoothnessScore)}`}
                              >
                                {settings.language === "hu" ? "Simaság" : "Pacing"}{" "}
                                {activeGamePerf.displayPerf.smoothnessScore}%
                              </span>
                            )}
                            {(() => {
                              const bn = classifyBottleneck(
                                activeGamePerf.displayPerf.avgGpuUsagePct,
                                activeGamePerf.displayPerf.avgCpuUsagePct,
                                settings.language,
                              );
                              return bn ? (
                                <span
                                  className={`px-1.5 py-0.5 rounded-md border text-[9px] font-bold ${bn.cls}`}
                                >
                                  {bn.label}
                                </span>
                              ) : null;
                            })()}
                          </div>
                        )}

                        {/* Hardware Thermals, Peak VRAM & Power Efficiency (FPS/W) Strip */}
                        {(activeGamePerf.displayPerf.avgGpuTempC != null ||
                          activeGamePerf.displayPerf.avgCpuTempC != null ||
                          activeGamePerf.displayPerf.peakVramMb != null ||
                          activeGamePerf.displayPerf.avgGpuPowerW != null) && (
                          <div className="flex items-center justify-between gap-2 flex-wrap text-[10px] text-white/75 tabular-nums">
                            {activeGamePerf.displayPerf.avgGpuTempC != null && (
                              <span className="flex items-center gap-1">
                                <Thermometer className="w-3 h-3 text-emerald-300" />
                                <span>
                                  GPU {Math.round(activeGamePerf.displayPerf.avgGpuTempC)}°C
                                </span>
                              </span>
                            )}
                            {activeGamePerf.displayPerf.avgCpuTempC != null && (
                              <span className="flex items-center gap-1">
                                <Flame className="w-3 h-3 text-amber-300" />
                                <span>
                                  CPU {Math.round(activeGamePerf.displayPerf.avgCpuTempC)}°C
                                </span>
                              </span>
                            )}
                            {activeGamePerf.displayPerf.peakVramMb != null &&
                              activeGamePerf.displayPerf.peakVramMb > 0 && (
                                <span className="text-sky-200">
                                  VRAM {(activeGamePerf.displayPerf.peakVramMb / 1024).toFixed(1)}GB
                                </span>
                              )}
                            {activeGamePerf.displayPerf.avgGpuPowerW != null &&
                              activeGamePerf.displayPerf.avgGpuPowerW > 10 && (
                                <span className="flex items-center gap-0.5 text-amber-200">
                                  <Zap className="w-3 h-3" />
                                  <span>
                                    {Math.round(activeGamePerf.displayPerf.avgGpuPowerW)}W (
                                    {(
                                      activeGamePerf.displayPerf.avgFps /
                                      activeGamePerf.displayPerf.avgGpuPowerW
                                    ).toFixed(2)}{" "}
                                    FPS/W)
                                  </span>
                                </span>
                              )}
                          </div>
                        )}

                        {/* Hardware Upgrade % Gain Pill */}
                        {activeGamePerf.gain && (
                          <div
                            className={`rounded-xl px-3 py-2 border flex items-center justify-between gap-2 text-[11px] ${
                              activeGamePerf.gain.avgPct >= 0
                                ? "bg-emerald-500/16 border-emerald-400/40 text-emerald-200"
                                : "bg-amber-500/14 border-amber-400/35 text-amber-200"
                            }`}
                          >
                            <div className="flex items-center gap-1.5 min-w-0">
                              <TrendingUp className="w-3.5 h-3.5 shrink-0" />
                              <span className="font-bold tabular-nums truncate">
                                {activeGamePerf.gain.avgPct >= 0 ? "+" : ""}
                                {activeGamePerf.gain.avgPct}% Avg ·{" "}
                                {activeGamePerf.gain.low1Pct >= 0 ? "+" : ""}
                                {activeGamePerf.gain.low1Pct}% 1%
                              </span>
                            </div>
                            <span className="text-[10px] opacity-80 shrink-0 truncate max-w-[120px]">
                              vs {activeGamePerf.gain.previousGpu}
                              {!activeGamePerf.gain.confirmedMultiRun
                                ? settings.language === "hu"
                                  ? " (1 mérés)"
                                  : " (1 run)"
                                : ""}
                            </span>
                          </div>
                        )}

                        {activeGamePerf.isFromPreviousHardware && (
                          <button
                            onClick={() => openHardwareChangeModal()}
                            className="w-full rounded-xl px-3 py-1.5 bg-amber-500/14 hover:bg-amber-500/25 border border-amber-400/35 text-amber-200 text-[10px] font-semibold flex items-center justify-between gap-2 transition cursor-pointer"
                          >
                            <span className="truncate">
                              {settings.language === "hu"
                                ? `Hardverváltozás (${shortGpuName(activeGamePerf.displayPerf.gpuName)} adat)`
                                : `Hardware Changed (${shortGpuName(activeGamePerf.displayPerf.gpuName)} data)`}
                            </span>
                            <span className="shrink-0 underline">
                              {settings.language === "hu" ? "Új mérés" : "Benchmark"}
                            </span>
                          </button>
                        )}
                      </div>
                    ) : (
                      <div className="border-t border-white/10 pt-2.5 flex items-center justify-between text-[11px] text-white/45">
                        <span className="flex items-center gap-1.5">
                          <Activity className="w-3.5 h-3.5 text-sky-400/70" />
                          <span>Avg / 1% / 0.1% / Frametime</span>
                        </span>
                        <span>
                          {settings.language === "hu"
                            ? "Játék után mérve"
                            : "Measured in-game"}
                        </span>
                      </div>
                    )}

                    {activeGame.developer && (
                      <div className="flex items-center justify-between text-xs border-t border-white/10 pt-3">
                        <span className="text-white/55">{t.home.developer}</span>
                        <span className="text-white/90 font-medium truncate max-w-[205px]">
                          {activeGame.developer}
                        </span>
                      </div>
                    )}

                    {activeGame.genres.length > 0 && (
                      <div className="flex flex-wrap gap-1.5 pt-0.5">
                        {activeGame.genres.slice(0, 4).map((genre) => (
                          <span
                            key={genre}
                            className="px-2.5 py-1 rounded-full bg-white/10 text-[11px] text-white/85"
                          >
                            {genre}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                </motion.div>
              ) : (
                /* Game Library Utility Hero */
                <motion.div
                  key={`util-${activeRibbonItem.kind}`}
                  initial={{ opacity: 0, y: 18 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -12 }}
                  transition={{ duration: 0.3 }}
                  className="max-w-3xl pb-6"
                >
                  <h2 className="text-5xl font-semibold tracking-tight text-white">
                    {t.home.gameLibrary}
                  </h2>
                  <p className="mt-3 text-base text-white/75 leading-relaxed max-w-2xl">
                    {t.home.gameLibraryDesc}
                  </p>

                  <div className="mt-7 flex flex-wrap items-center gap-3.5">
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        setActiveScreen("library");
                      }}
                      className={`ps5-pill-btn h-13 px-9 rounded-full font-semibold text-base flex items-center gap-2.5 cursor-pointer ${
                        focusZone === "hero"
                          ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                          : "bg-white/92 text-slate-950 hover:bg-white"
                      }`}
                    >
                      <Grid2x2 className="w-4 h-4" />
                      {t.common.open} ({visibleGames.length})
                    </button>
                  </div>
                </motion.div>
              )}
          </div>

          {/* ============================================================== */}
          {/* BELOW THE FOLD: PS5 GAME HUB (About + TRAILERS + SCREENSHOTS) */}
          {/* ============================================================== */}
          {homeTab === "games" && activeGame && (
            <div
              ref={hubScrollRef}
              className="h-[88vh] px-10 pt-8 pb-16 overflow-y-auto no-scrollbar"
            >
              <div className="ps5-glass rounded-[32px] p-8 space-y-8 max-w-6xl">
                <div className="flex items-start justify-between gap-8">
                  <div className="space-y-3 flex-1">
                    <div className="flex items-center gap-3">
                      <h3 className="text-2xl font-semibold text-white">{t.home.aboutGame}</h3>
                      <SourceBadge source={activeGame.source} />
                    </div>
                    <p className="text-sm text-white/78 leading-relaxed max-w-3xl">
                      {localizedFullDesc(activeGame)}
                    </p>
                  </div>

                  <div className="w-[300px] shrink-0 rounded-2xl bg-white/[0.05] border border-white/10 p-5 space-y-2.5 text-xs">
                    <div className="flex justify-between gap-3">
                      <span className="text-white/50">{t.home.developer}</span>
                      <span className="text-white/90 text-right">{activeGame.developer || t.common.unknown}</span>
                    </div>
                    <div className="flex justify-between gap-3">
                      <span className="text-white/50">{t.home.publisher}</span>
                      <span className="text-white/90 text-right">{activeGame.publisher || t.common.unknown}</span>
                    </div>
                    <div className="flex justify-between gap-3">
                      <span className="text-white/50">{t.home.releaseDate}</span>
                      <span className="text-white/90 text-right">{activeGame.releaseDate || t.common.unknown}</span>
                    </div>
                    {activeGame.executablePath && (
                      <div className="pt-2 border-t border-white/10">
                        <span className="text-white/50 block mb-1">{t.home.installPath}</span>
                        <span className="text-[11px] text-sky-200/85 break-all font-mono">
                          {activeGame.executablePath}
                        </span>
                      </div>
                    )}
                  </div>
                </div>

                {/* HARDWARE BENCHMARK & UPGRADE GAIN BREAKDOWN */}
                {activeGamePerf && activeGamePerf.allProfiles.length > 0 && (
                  <div className="space-y-3">
                    <div className="flex items-center justify-between gap-3 flex-wrap">
                      <h4 className="text-sm font-semibold uppercase tracking-widest text-emerald-300 flex items-center gap-2">
                        <TrendingUp className="w-4 h-4" />
                        <span>
                          {settings.language === "hu"
                            ? "Teljesítmény és Hardver Összehasonlítás"
                            : "Performance & Hardware Benchmarks"}
                        </span>
                      </h4>
                      {activeGamePerf.gain && (
                        <span className="px-3 py-1 rounded-full bg-emerald-500/20 border border-emerald-400/40 text-emerald-200 text-xs font-bold tabular-nums">
                          {activeGamePerf.gain.avgPct >= 0 ? "+" : ""}
                          {activeGamePerf.gain.avgPct}% Avg FPS ·{" "}
                          {activeGamePerf.gain.low1Pct >= 0 ? "+" : ""}
                          {activeGamePerf.gain.low1Pct}% 1% Low ·{" "}
                          {activeGamePerf.gain.low01Pct >= 0 ? "+" : ""}
                          {activeGamePerf.gain.low01Pct}% 0.1% Low
                        </span>
                      )}
                    </div>
                    <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                      {activeGamePerf.allProfiles.map((prof) => {
                        const isCur = prof.profileId === hardwareHistory?.currentProfile?.id;
                        const hwSpec =
                          (isCur
                            ? hardwareHistory?.currentProfile
                            : hardwareHistory?.previousProfiles?.find(
                                (hp) => hp.id === prof.profileId,
                              )) ?? null;
                        const gpuFullName = hwSpec?.gpuName || prof.gpuName;
                        const gpuVramGb =
                          hwSpec?.gpuVramGb && hwSpec.gpuVramGb > 0
                            ? hwSpec.gpuVramGb
                            : isCur && telemetry?.gpuVramTotalMb
                              ? telemetry.gpuVramTotalMb / 1024
                              : null;
                        const ramGb =
                          hwSpec?.ramGb && hwSpec.ramGb > 0
                            ? hwSpec.ramGb
                            : isCur && telemetry?.ramTotalGb
                              ? telemetry.ramTotalGb
                              : null;
                        return (
                          <div
                            key={prof.profileId}
                            className={`rounded-2xl p-4 border space-y-2.5 ${
                              isCur
                                ? "bg-sky-500/12 border-sky-400/40"
                                : "bg-white/[0.04] border-white/10"
                            }`}
                          >
                            <div className="flex items-start justify-between gap-2">
                              <div className="min-w-0 space-y-1">
                                <div className="flex items-center gap-2 min-w-0">
                                  <Flame className="w-4 h-4 text-emerald-300 shrink-0" />
                                  <p className="text-xs font-bold text-white truncate">
                                    {gpuFullName}
                                  </p>
                                </div>
                                <div className="flex items-center gap-2 flex-wrap text-[10px] text-white/65 tabular-nums pl-6">
                                  {gpuVramGb != null && (
                                    <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 border border-emerald-400/30 text-emerald-200 font-semibold">
                                      {gpuVramGb.toFixed(0)} GB VRAM
                                    </span>
                                  )}
                                  {isCur && telemetry?.gpuDriver && (
                                    <span className="px-1.5 py-0.5 rounded bg-white/8 text-white/75">
                                      Driver {telemetry.gpuDriver}
                                    </span>
                                  )}
                                  {isCur && telemetry?.gpuClockMhz != null && telemetry.gpuClockMhz > 0 && (
                                    <span className="text-sky-200">{telemetry.gpuClockMhz} MHz</span>
                                  )}
                                  {prof.avgGpuUsagePct != null && (
                                    <span className="text-emerald-200">
                                      GPU {Math.round(prof.avgGpuUsagePct)}%
                                    </span>
                                  )}
                                </div>
                                <div className="flex items-center gap-1.5 text-[10px] text-white/55 pl-6 truncate">
                                  <Cpu className="w-3 h-3 text-sky-300 shrink-0" />
                                  <span className="truncate">
                                    {shortCpuName(prof.cpuName)}
                                    {ramGb != null ? ` • ${Math.round(ramGb)} GB RAM` : ""}
                                  </span>
                                </div>
                              </div>
                              <span
                                className={`px-2 py-0.5 rounded-full text-[10px] font-bold shrink-0 ${
                                  isCur
                                    ? "bg-sky-400 text-slate-950"
                                    : "bg-white/10 text-white/65"
                                }`}
                              >
                                {isCur
                                  ? settings.language === "hu"
                                    ? "Jelenlegi"
                                    : "Current"
                                  : settings.language === "hu"
                                    ? "Korábbi"
                                    : "Previous"}
                              </span>
                            </div>
                            <div className="grid grid-cols-5 gap-1.5 text-center text-xs tabular-nums">
                              <div className="rounded-xl bg-black/35 py-2 px-1">
                                <span className="text-[9px] text-white/50 block">AVG</span>
                                <strong className={fpsColorClass(prof.avgFps)}>
                                  {Math.round(prof.avgFps)}
                                </strong>
                              </div>
                              <div className="rounded-xl bg-black/35 py-2 px-1">
                                <span className="text-[9px] text-white/50 block">1% LOW</span>
                                <strong className={fpsColorClass(prof.low1Fps)}>
                                  {Math.round(prof.low1Fps)}
                                </strong>
                              </div>
                              <div className="rounded-xl bg-black/35 py-2 px-1">
                                <span className="text-[9px] text-white/50 block">0.1%</span>
                                <strong className={fpsColorClass(prof.low01Fps)}>
                                  {Math.round(prof.low01Fps)}
                                </strong>
                              </div>
                              <div className="rounded-xl bg-black/35 py-2 px-1">
                                <span className="text-[9px] text-white/50 block">PEAK</span>
                                <strong className="text-violet-300">
                                  {prof.maxFps != null ? Math.round(prof.maxFps) : "—"}
                                </strong>
                              </div>
                              <div className="rounded-xl bg-black/35 py-2 px-1">
                                <span className="text-[9px] text-white/50 block">
                                  {settings.language === "hu" ? "MÉRÉS" : "RUNS"}
                                </span>
                                <strong className="text-white">{prof.sessions}×</strong>
                              </div>
                            </div>

                            {/* Deep Frametime, Smoothness, Thermals, VRAM, Power & Bottleneck Grid */}
                            {(prof.avgFrametimeMs != null ||
                              prof.avgGpuTempC != null ||
                              prof.peakVramMb != null ||
                              prof.avgGpuPowerW != null) && (
                              <div className="grid grid-cols-2 sm:grid-cols-4 gap-1.5 text-[10px] tabular-nums">
                                {prof.avgFrametimeMs != null && (
                                  <div className="rounded-lg bg-black/30 px-2 py-1.5 border border-white/8">
                                    <span className="text-[9px] text-white/45 block">
                                      Frametime
                                    </span>
                                    <span className="text-white font-semibold">
                                      {prof.avgFrametimeMs.toFixed(1)}ms
                                      {prof.p99FrametimeMs != null
                                        ? ` / p99 ${prof.p99FrametimeMs.toFixed(1)}`
                                        : ""}
                                    </span>
                                  </div>
                                )}
                                {prof.smoothnessScore != null && (
                                  <div className="rounded-lg bg-black/30 px-2 py-1.5 border border-white/8">
                                    <span className="text-[9px] text-white/45 block">
                                      {settings.language === "hu" ? "Simaság" : "Frame Pacing"}
                                    </span>
                                    <span
                                      className={`font-bold ${smoothnessColorClass(prof.smoothnessScore)}`}
                                    >
                                      {prof.smoothnessScore}%
                                    </span>
                                  </div>
                                )}
                                {(prof.avgGpuTempC != null || prof.avgCpuTempC != null) && (
                                  <div className="rounded-lg bg-black/30 px-2 py-1.5 border border-white/8">
                                    <span className="text-[9px] text-white/45 block">
                                      {settings.language === "hu" ? "Hőfok (Átl/Max)" : "Temps (Avg/Max)"}
                                    </span>
                                    <span className="text-emerald-200 font-semibold">
                                      {prof.avgGpuTempC != null
                                        ? `G ${Math.round(prof.avgGpuTempC)}°`
                                        : ""}
                                      {prof.maxGpuTempC != null
                                        ? `/${Math.round(prof.maxGpuTempC)}°`
                                        : ""}
                                      {prof.avgCpuTempC != null
                                        ? ` · C ${Math.round(prof.avgCpuTempC)}°`
                                        : ""}
                                    </span>
                                  </div>
                                )}
                                {(prof.peakVramMb != null || prof.avgGpuPowerW != null) && (
                                  <div className="rounded-lg bg-black/30 px-2 py-1.5 border border-white/8">
                                    <span className="text-[9px] text-white/45 block">
                                      VRAM / {settings.language === "hu" ? "Hatékonyság" : "Power"}
                                    </span>
                                    <span className="text-amber-200 font-semibold">
                                      {prof.peakVramMb != null && prof.peakVramMb > 0
                                        ? `${(prof.peakVramMb / 1024).toFixed(1)}GB`
                                        : "—"}
                                      {prof.avgGpuPowerW != null && prof.avgGpuPowerW > 10
                                        ? ` · ${Math.round(prof.avgGpuPowerW)}W (${(prof.avgFps / prof.avgGpuPowerW).toFixed(2)} FPS/W)`
                                        : ""}
                                    </span>
                                  </div>
                                )}
                              </div>
                            )}

                            {/* 5-Bucket Color-Coded FPS Distribution Histogram */}
                            {prof.fpsBuckets &&
                              prof.fpsBuckets.length === 5 &&
                              prof.fpsBuckets.some((v) => v > 0) && (
                                <div className="space-y-1.5 pt-0.5">
                                  <div className="flex items-center justify-between text-[10px]">
                                    <span className="text-white/50">
                                      {settings.language === "hu"
                                        ? "FPS eloszlás (játékidő %)"
                                        : "FPS Distribution (% of session)"}
                                    </span>
                                    {(() => {
                                      const bn = classifyBottleneck(
                                        prof.avgGpuUsagePct,
                                        prof.avgCpuUsagePct,
                                        settings.language,
                                      );
                                      return bn ? (
                                        <span
                                          className={`px-2 py-0.5 rounded-full border text-[9px] font-bold ${bn.cls}`}
                                        >
                                          {bn.label}
                                          {prof.avgGpuUsagePct != null && prof.avgCpuUsagePct != null
                                            ? ` (${Math.round(prof.avgGpuUsagePct)}% GPU / ${Math.round(prof.avgCpuUsagePct)}% CPU)`
                                            : ""}
                                        </span>
                                      ) : null;
                                    })()}
                                  </div>
                                  <div className="h-2.5 w-full rounded-full overflow-hidden flex bg-black/50 border border-white/10">
                                    {prof.fpsBuckets.map((pct, bi) =>
                                      pct > 0 ? (
                                        <div
                                          key={bi}
                                          style={{ width: `${pct}%` }}
                                          className={`${FPS_BUCKET_META[bi].color} h-full`}
                                          title={`${FPS_BUCKET_META[bi].label} FPS: ${pct}%`}
                                        />
                                      ) : null,
                                    )}
                                  </div>
                                  <div className="flex items-center justify-between gap-1 text-[9px] text-white/55 tabular-nums flex-wrap">
                                    {prof.fpsBuckets.map((pct, bi) => (
                                      <span key={bi} className="flex items-center gap-1">
                                        <span
                                          className={`w-1.5 h-1.5 rounded-full ${FPS_BUCKET_META[bi].color}`}
                                        />
                                        <span>
                                          {FPS_BUCKET_META[bi].label}: {pct}%
                                        </span>
                                      </span>
                                    ))}
                                  </div>
                                </div>
                              )}

                            {/* Detected Upscalers & Graphics API Badges for this Hardware Run */}
                            {(prof.graphicsApi || (prof.detectedTech && prof.detectedTech.length > 0)) && (
                              <div className="flex items-center gap-1.5 flex-wrap pt-0.5">
                                {prof.graphicsApi && (
                                  <span
                                    className={`px-2 py-0.5 rounded-md border text-[10px] font-bold ${techBadgeClass(prof.graphicsApi)}`}
                                  >
                                    {prof.graphicsApi}
                                  </span>
                                )}
                                {(prof.detectedTech ?? []).map((tag) => (
                                  <span
                                    key={tag}
                                    className={`px-2 py-0.5 rounded-md border text-[10px] font-bold ${techBadgeClass(tag)}`}
                                  >
                                    {tag}
                                  </span>
                                ))}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* HOWLONGTOBEAT + LOCAL TROPHIES ROW */}
                {(activeGame.hltb ||
                  (settings.trophies?.enabled !== false && trophiesByGame[activeGame.id])) && (
                  <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
                    {/* HowLongToBeat Card */}
                    {activeGame.hltb && (
                      <div className="ps5-glass rounded-3xl p-5 space-y-3">
                        <div className="flex items-center justify-between gap-2">
                          <h4 className="text-xs font-bold uppercase tracking-widest text-sky-300 flex items-center gap-2">
                            <Clock className="w-4 h-4" />
                            <span>HowLongToBeat</span>
                          </h4>
                          <span className="text-[11px] text-white/50 truncate">
                            {activeGame.hltb.matchedName}
                          </span>
                        </div>
                        <div className="grid grid-cols-3 gap-2.5 text-center">
                          <div className="rounded-2xl bg-white/[0.05] border border-white/10 p-3">
                            <p className="text-[10px] uppercase text-white/50 font-semibold">
                              {settings.language === "hu" ? "Fő sztori" : "Main Story"}
                            </p>
                            <p className="text-lg font-extrabold text-white mt-0.5 tabular-nums">
                              {activeGame.hltb.mainHours != null
                                ? `${activeGame.hltb.mainHours}h`
                                : "—"}
                            </p>
                          </div>
                          <div className="rounded-2xl bg-white/[0.05] border border-white/10 p-3">
                            <p className="text-[10px] uppercase text-white/50 font-semibold">
                              {settings.language === "hu" ? "Fő + Extra" : "Main + Extra"}
                            </p>
                            <p className="text-lg font-extrabold text-sky-300 mt-0.5 tabular-nums">
                              {activeGame.hltb.mainExtraHours != null
                                ? `${activeGame.hltb.mainExtraHours}h`
                                : "—"}
                            </p>
                          </div>
                          <div className="rounded-2xl bg-white/[0.05] border border-white/10 p-3">
                            <p className="text-[10px] uppercase text-white/50 font-semibold">
                              100%
                            </p>
                            <p className="text-lg font-extrabold text-amber-300 mt-0.5 tabular-nums">
                              {activeGame.hltb.completionistHours != null
                                ? `${activeGame.hltb.completionistHours}h`
                                : "—"}
                            </p>
                          </div>
                        </div>
                        {activeGame.hltb.mainHours && activeGame.hltb.mainHours > 0 && (
                          <div className="space-y-1">
                            <div className="flex justify-between text-[11px] text-white/60 tabular-nums">
                              <span>
                                {settings.language === "hu"
                                  ? "Saját haladás (Fő sztorihoz képest)"
                                  : "Your Progress vs Main Story"}
                              </span>
                              <span className="font-bold text-white">
                                {Math.min(
                                  100,
                                  Math.round(
                                    (activeGame.playtimeMinutes / 60 / activeGame.hltb.mainHours) *
                                      100,
                                  ),
                                )}
                                % ({(activeGame.playtimeMinutes / 60).toFixed(1)}h /{" "}
                                {activeGame.hltb.mainHours}h)
                              </span>
                            </div>
                            <div className="h-2 rounded-full bg-white/10 overflow-hidden">
                              <div
                                className="h-full rounded-full bg-gradient-to-r from-sky-400 to-indigo-400"
                                style={{
                                  width: `${Math.min(
                                    100,
                                    (activeGame.playtimeMinutes / 60 / activeGame.hltb.mainHours) *
                                      100,
                                  )}%`,
                                }}
                              />
                            </div>
                          </div>
                        )}
                      </div>
                    )}

                    {/* Local Trophies Showcase Card */}
                    {settings.trophies?.enabled !== false &&
                      trophiesByGame[activeGame.id] &&
                      (() => {
                        const tp = trophiesByGame[activeGame.id];
                        const pct = tp.total > 0 ? Math.round((tp.unlocked / tp.total) * 100) : 0;
                        return (
                          <div className="ps5-glass rounded-3xl p-5 space-y-3">
                            <div className="flex items-center justify-between gap-2">
                              <h4 className="text-xs font-bold uppercase tracking-widest text-amber-300 flex items-center gap-2">
                                <Trophy className="w-4 h-4" />
                                <span>
                                  {settings.language === "hu" ? "Trófeák" : "Trophies"} ({tp.unlocked}/
                                  {tp.total})
                                </span>
                              </h4>
                              <span className="text-sm font-extrabold text-white tabular-nums">
                                {pct}%
                              </span>
                            </div>
                            <div className="h-2 rounded-full bg-white/10 overflow-hidden">
                              <div
                                className="h-full rounded-full bg-gradient-to-r from-amber-400 to-yellow-300"
                                style={{ width: `${pct}%` }}
                              />
                            </div>
                            <div className="flex items-center gap-4 text-xs font-bold tabular-nums">
                              <span className="text-sky-200">💎 {tp.platinum}</span>
                              <span className="text-amber-300">🥇 {tp.gold}</span>
                              <span className="text-slate-300">🥈 {tp.silver}</span>
                              <span className="text-orange-300">🥉 {tp.bronze}</span>
                              <span className="ml-auto text-[10px] uppercase text-white/45 font-mono">
                                {tp.source}
                              </span>
                            </div>
                            <div className="space-y-1 max-h-24 overflow-y-auto no-scrollbar">
                              {tp.trophies
                                .filter((x) => x.unlocked)
                                .slice(0, 4)
                                .map((trItem) => (
                                  <div
                                    key={trItem.id}
                                    className="text-xs text-white/80 flex items-center gap-2 truncate"
                                  >
                                    <span className="text-amber-300">🏆</span>
                                    <span className="truncate font-medium">{trItem.title}</span>
                                  </div>
                                ))}
                            </div>
                            <button
                              onClick={() => {
                                ps5Audio.playSelect();
                                openTrophyModal(activeGame.id, false);
                              }}
                              className="w-full py-2 rounded-xl bg-amber-400/18 hover:bg-amber-400 text-amber-200 hover:text-slate-950 border border-amber-300/35 text-xs font-bold transition cursor-pointer"
                            >
                              {settings.language === "hu"
                                ? "Teljes trófealista megnyitása"
                                : "View Full Trophy List"}
                            </button>
                          </div>
                        );
                      })()}
                  </div>
                )}

                {/* PER-GAME CAPTURED MEDIA GALLERY (4K Screenshots + Instant Replays + Save Vault Streaming!) */}
                <GameMediaGallery game={activeGame} />

                {/* TRAILERS & VIDEOS SECTION (Right next to Screenshots inside every Game's Hub!) */}
                {activeGame.videos && activeGame.videos.length > 0 && (
                  <div className="space-y-3">
                    <h4 className="text-sm font-semibold uppercase tracking-widest text-sky-300 flex items-center gap-2">
                      <Film className="w-4 h-4" />
                      {t.home.trailers}
                    </h4>
                    <div className="grid grid-cols-3 gap-4">
                      {activeGame.videos.map((vid, i) => (
                        <button
                          key={`${vid.url}-${i}`}
                          onClick={() => {
                            ps5Audio.playSelect();
                            openGameTrailersInPlayer(activeGame, i);
                          }}
                          className="group relative aspect-video rounded-2xl overflow-hidden border border-white/15 hover:border-sky-400/80 transition cursor-pointer text-left"
                        >
                          {vid.thumbnail ? (
                            <img
                              src={vid.thumbnail}
                              alt={vid.title}
                              className="w-full h-full object-cover group-hover:scale-105 transition duration-500"
                            />
                          ) : (
                            <div className="w-full h-full bg-slate-900" />
                          )}
                          <div className="absolute inset-0 bg-black/35 group-hover:bg-black/20 flex items-center justify-center transition">
                            <span className="w-14 h-14 rounded-full bg-white/90 text-slate-950 flex items-center justify-center shadow-2xl group-hover:scale-110 transition">
                              <Play className="w-6 h-6 fill-current ml-0.5" />
                            </span>
                          </div>
                          <div className="absolute inset-x-0 bottom-0 p-3 bg-gradient-to-t from-black/90 to-transparent">
                            <p className="text-xs font-semibold text-white truncate">{vid.title}</p>
                          </div>
                        </button>
                      ))}
                    </div>
                  </div>
                )}

                {/* HD SCREENSHOTS SECTION */}
                {activeGame.screenshots.length > 0 && (
                  <div className="space-y-3">
                    <h4 className="text-sm font-semibold uppercase tracking-widest text-white/60">
                      {t.home.screenshots}
                    </h4>
                    <div className="grid grid-cols-3 gap-4 p-2">
                      {activeGame.screenshots.slice(0, 6).map((shot, i) => {
                        const shotSrc = resolveAssetUrl(shot) || shot;
                        return (
                          <button
                            key={shot}
                            onClick={() => {
                              ps5Audio.playSelect();
                              setLightboxUrl(shotSrc);
                            }}
                            className="group relative aspect-video rounded-2xl overflow-hidden border border-white/12 hover:border-white/50 transition cursor-pointer"
                          >
                            <img
                              src={shotSrc}
                              alt={`${activeGame.title} screenshot ${i + 1}`}
                              className="w-full h-full object-cover group-hover:scale-105 transition duration-500"
                            />
                          </button>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>
            </div>
          )}
        </motion.div>
      </div>

      {/* Full-screen Screenshot Lightbox */}
      <AnimatePresence>
        {lightboxUrl && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setLightboxUrl(null)}
            className="fixed inset-0 z-[150] bg-black/90 backdrop-blur-2xl flex items-center justify-center p-10 cursor-pointer"
          >
            <img
              src={lightboxUrl}
              alt="Screenshot preview"
              className="max-w-full max-h-full rounded-2xl shadow-2xl border border-white/20"
            />
          </motion.div>
        )}
      </AnimatePresence>

      {/* Add Custom Media Bookmark Modal (with live Favicon preview) */}
      <AnimatePresence>
        {bookmarkModalOpen && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setBookmarkModalOpen(false)}
            className="fixed inset-0 z-[125] bg-black/70 backdrop-blur-xl flex items-center justify-center p-8"
          >
            <motion.div
              ref={bookmarkModalRef}
              initial={{ scale: 0.92, y: 20 }}
              animate={{ scale: 1, y: 0 }}
              exit={{ scale: 0.92, y: 20 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-xl ps5-glass rounded-[32px] p-8 space-y-5"
            >
              <div className="flex items-center justify-between">
                <h3 className="text-2xl font-semibold text-white">
                  {t.media.addBookmarkModalTitle}
                </h3>
                <div
                  className="w-16 h-16 rounded-2xl flex items-center justify-center border border-white/20 shadow-lg"
                  style={{ background: `linear-gradient(145deg, ${bmAccent}cc 0%, #0a1020 100%)` }}
                >
                  <BrandIcon idOrUrl={bmUrl || "web"} className="w-10 h-10" />
                </div>
              </div>

              <div className="space-y-3">
                <div>
                  <label className="text-xs text-white/60 block mb-1.5">
                    {t.media.bookmarkUrlLabel}
                  </label>
                  <div className="flex gap-2">
                    <input
                      type="text"
                      value={bmUrl}
                      onChange={(e) => setBmUrl(e.target.value)}
                      placeholder="example.com"
                      className="flex-1 h-12 px-4 rounded-2xl bg-black/50 border border-white/20 text-sm text-white focus:outline-none focus:border-sky-400"
                    />
                    <button
                      onClick={() =>
                        openVirtualKeyboard({
                          title: t.media.bookmarkUrlLabel,
                          initialValue: bmUrl,
                          placeholder: "example.com",
                          mode: "url",
                          onSubmit: (v) => setBmUrl(v.trim()),
                        })
                      }
                      className="px-4 rounded-2xl bg-white/12 hover:bg-white/22 text-xs font-semibold cursor-pointer"
                    >
                      {t.hints.keyboard}
                    </button>
                  </div>
                </div>

                <div>
                  <label className="text-xs text-white/60 block mb-1.5">
                    {t.media.bookmarkTitleLabel}
                  </label>
                  <div className="flex gap-2">
                    <input
                      type="text"
                      value={bmTitle}
                      onChange={(e) => setBmTitle(e.target.value)}
                      placeholder="My Site"
                      className="flex-1 h-12 px-4 rounded-2xl bg-black/50 border border-white/20 text-sm text-white focus:outline-none focus:border-sky-400"
                    />
                    <button
                      onClick={() =>
                        openVirtualKeyboard({
                          title: t.media.bookmarkTitleLabel,
                          initialValue: bmTitle,
                          placeholder: "My Site",
                          onSubmit: (v) => setBmTitle(v.trim()),
                        })
                      }
                      className="px-4 rounded-2xl bg-white/12 hover:bg-white/22 text-xs font-semibold cursor-pointer"
                    >
                      {t.hints.keyboard}
                    </button>
                  </div>
                </div>

                <div>
                  <label className="text-xs text-white/60 block mb-2">
                    {t.media.bookmarkAccentLabel}
                  </label>
                  <div className="flex gap-2.5">
                    {BOOKMARK_ACCENTS.map((c) => (
                      <button
                        key={c}
                        onClick={() => setBmAccent(c)}
                        className={`w-8 h-8 rounded-full transition cursor-pointer ${
                          bmAccent === c ? "ring-3 ring-white scale-110" : "opacity-70 hover:opacity-100"
                        }`}
                        style={{ backgroundColor: c }}
                      />
                    ))}
                  </div>
                </div>
              </div>

              <div className="flex gap-3 pt-2">
                <button
                  onClick={() => void submitBookmark()}
                  disabled={!bmUrl.trim()}
                  className="flex-1 h-12 rounded-2xl bg-white text-slate-950 font-semibold text-sm disabled:opacity-40 cursor-pointer"
                >
                  {t.media.saveBookmark}
                </button>
                <button
                  onClick={() => setBookmarkModalOpen(false)}
                  className="h-12 px-6 rounded-2xl bg-white/10 hover:bg-white/20 text-white text-sm font-semibold cursor-pointer"
                >
                  {t.common.cancel}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      <BottomHintBar
        hints={[
          { button: "cross", label: activeGame ? t.common.play : t.hints.select },
          ...(activeGame ? [{ button: "options" as const, label: t.hints.options }] : []),
          ...(homeTab === "media" && activeMediaTile?.custom
            ? [{ button: "options" as const, label: t.media.deleteBookmark }]
            : []),
          { button: "ps", label: t.hints.controlCenter },
        ]}
      />
    </div>
  );
};
