import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ChevronDown,
  Clock,
  FolderPlus,
  Gamepad2,
  Grid2x2,
  MoreHorizontal,
  Play,
  RefreshCw,
  Sparkles,
  Square,
  Star,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { Game } from "../types";
import { BottomHintBar } from "./BottomHintBar";
import { BrandIcon } from "./BrandIcons";
import { SourceBadge } from "./PS5Icons";
import { formatSpeed, TopBar } from "./TopBar";
import { WidgetsDock } from "./WidgetsDock";

type RibbonItem =
  | { kind: "library" }
  | { kind: "game"; game: Game }
  | { kind: "add" };

type MediaTile = {
  id: string;
  title: string;
  subtitle: string;
  accent: string;
  kind: "browser" | "transmission" | "webapp";
  url?: string;
};

export const HomeScreen: React.FC<{
  onBackgroundChange: (heroUrl: string | null, accent: string) => void;
}> = ({ onBackgroundChange }) => {
  const settings = usePrimeStore((s) => s.settings);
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
  const scanLibrary = usePrimeStore((s) => s.scanLibrary);
  const loadShowcaseLibrary = usePrimeStore((s) => s.loadShowcaseLibrary);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const addGameFromExe = usePrimeStore((s) => s.addGameFromExe);
  const launchGame = usePrimeStore((s) => s.launchGame);
  const stopRunningGame = usePrimeStore((s) => s.stopRunningGame);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const transmission = usePrimeStore((s) => s.transmission);
  const syncAccentToDualSense = usePrimeStore((s) => s.syncAccentToDualSense);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const gameOptionsGameId = usePrimeStore((s) => s.gameOptionsGameId);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);

  const t = getTranslations(settings.language);
  const visibleGames = useMemo(() => games.filter((g) => !g.hidden), [games]);

  const ribbonItems = useMemo<RibbonItem[]>(() => {
    const items: RibbonItem[] = [{ kind: "library" }];
    visibleGames.forEach((g) => items.push({ kind: "game", game: g }));
    items.push({ kind: "add" });
    return items;
  }, [visibleGames]);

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
        accent: "#ef4444",
        kind: "transmission",
      },
    ];
    bookmarks.slice(0, 6).forEach((bm) => {
      base.push({
        id: bm.id,
        title: bm.title,
        subtitle: bm.url,
        accent: bm.accent || "#38bdf8",
        kind: "webapp",
        url: bm.url,
      });
    });
    return base;
  }, [bookmarks, t]);

  const [focusZone, setFocusZone] = useState<"topbar" | "ribbon" | "hero" | "hub">("ribbon");
  const [topBarIndex, setTopBarIndex] = useState(0);
  const [heroBtnIndex, setHeroBtnIndex] = useState(0);
  const [lightboxUrl, setLightboxUrl] = useState<string | null>(null);
  const ribbonScrollRef = useRef<HTMLDivElement | null>(null);

  const clampedGameIdx = Math.max(0, Math.min(selectedRibbonIndex, ribbonItems.length - 1));
  const activeRibbonItem = ribbonItems[clampedGameIdx] ?? ribbonItems[0];
  const activeGame = activeRibbonItem?.kind === "game" ? activeRibbonItem.game : null;

  const clampedMediaIdx = Math.max(0, Math.min(selectedMediaIndex, mediaTiles.length - 1));
  const activeMediaTile = mediaTiles[clampedMediaIdx] ?? mediaTiles[0];

  // Sync dynamic PS5 Hero Artwork & DualSense Lightbar color whenever focused tile changes
  useEffect(() => {
    if (homeTab === "games") {
      if (activeGame) {
        const heroUrl =
          resolveAssetUrl(activeGame.heroPath) ||
          resolveAssetUrl(activeGame.coverPath) ||
          activeGame.screenshots[0] ||
          null;
        const accent = activeGame.accentColor || "#0070d1";
        onBackgroundChange(heroUrl, accent);
        syncAccentToDualSense(accent);
      } else {
        onBackgroundChange(null, "#0070d1");
        syncAccentToDualSense("#0070d1");
      }
    } else if (activeMediaTile) {
      onBackgroundChange(null, activeMediaTile.accent);
      syncAccentToDualSense(activeMediaTile.accent);
    }
  }, [homeTab, activeGame, activeMediaTile, onBackgroundChange, syncAccentToDualSense]);

  // Smoothly scroll focused tile into iconic left-anchored PS5 view
  useEffect(() => {
    const container = ribbonScrollRef.current;
    if (!container) return;
    const idx = homeTab === "games" ? clampedGameIdx : clampedMediaIdx;
    const el = container.children[idx] as HTMLElement | undefined;
    if (el) {
      el.scrollIntoView({ behavior: "smooth", inline: "center", block: "nearest" });
    }
  }, [clampedGameIdx, clampedMediaIdx, homeTab]);

  const handleOpenExePicker = useCallback(() => {
    openFileBrowser({
      title: t.home.addExe,
      mode: "file",
      extensionFilter: "exe",
      onSelect: (path) => {
        void addGameFromExe(path);
      },
    });
  }, [openFileBrowser, t.home.addExe, addGameFromExe]);

  const activateFocusedItem = useCallback(() => {
    ps5Audio.playSelect();
    if (homeTab === "media") {
      if (!activeMediaTile) return;
      if (activeMediaTile.kind === "browser") {
        setActiveScreen("browser");
      } else if (activeMediaTile.kind === "transmission") {
        setActiveScreen("torrents");
      } else if (activeMediaTile.url) {
        openBrowserWithUrl(activeMediaTile.url);
      }
      return;
    }

    if (activeRibbonItem.kind === "library") {
      setActiveScreen("library");
      return;
    }
    if (activeRibbonItem.kind === "add") {
      if (heroBtnIndex === 1) handleOpenExePicker();
      else if (heroBtnIndex === 2) void loadShowcaseLibrary();
      else void scanLibrary();
      return;
    }
    if (activeGame) {
      if (heroBtnIndex === 1) {
        setGameOptionsGameId(activeGame.id);
      } else if (runningGame?.gameId === activeGame.id) {
        void stopRunningGame();
      } else {
        void launchGame(activeGame.id);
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
    handleOpenExePicker,
    loadShowcaseLibrary,
    scanLibrary,
    setGameOptionsGameId,
    stopRunningGame,
    launchGame,
  ]);

  const isInputActive =
    activeScreen === "home" &&
    !controlCenterOpen &&
    !gameOptionsGameId &&
    !virtualKeyboard &&
    !fileBrowser;

  const handleInput = useCallback(
    (action: string) => {
      if (lightboxUrl) {
        if (action === "circle" || action === "cross") {
          ps5Audio.playBack();
          setLightboxUrl(null);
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

      if (focusZone === "topbar") {
        if (action === "left") {
          ps5Audio.playMove();
          setTopBarIndex((i) => Math.max(0, i - 1));
        } else if (action === "right") {
          ps5Audio.playMove();
          setTopBarIndex((i) => Math.min(2, i + 1));
        } else if (action === "down" || action === "circle") {
          ps5Audio.playMove();
          setFocusZone("ribbon");
        } else if (action === "cross") {
          ps5Audio.playSelect();
          if (topBarIndex === 0) setActiveScreen("search");
          else if (topBarIndex === 1) setActiveScreen("settings");
          else usePrimeStore.getState().setControlCenterOpen(true);
        }
        return true;
      }

      if (focusZone === "hub") {
        if (action === "up" || action === "circle") {
          ps5Audio.playBack();
          setFocusZone("hero");
        }
        return true;
      }

      if (focusZone === "hero") {
        const maxBtn = activeRibbonItem.kind === "add" ? 2 : activeGame ? 1 : 0;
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
        setFocusZone("hero");
      } else if (action === "cross") {
        activateFocusedItem();
      }
      return true;
    },
    [
      lightboxUrl,
      focusZone,
      topBarIndex,
      homeTab,
      activeGame,
      activeRibbonItem,
      clampedGameIdx,
      clampedMediaIdx,
      ribbonItems.length,
      mediaTiles.length,
      setHomeTab,
      setActiveScreen,
      setGameOptionsGameId,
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

  return (
    <div className="relative z-10 flex flex-col h-full w-full overflow-hidden">
      <TopBar focusedZone={focusZone} topBarIndex={topBarIndex} />

      {/* Main Scrollable Stage (glides cleanly between Home Hero and Game Hub) */}
      <div className="flex-1 relative overflow-hidden">
        <motion.div
          animate={{ y: focusZone === "hub" ? "-74vh" : "0vh" }}
          transition={{ duration: 0.55, ease: [0.22, 1, 0.36, 1] }}
          className="h-[180vh] w-full flex flex-col"
        >
          {/* ============================================================== */}
          {/* ABOVE THE FOLD: PS5 RIBBON + HERO STAGE */}
          {/* ============================================================== */}
          <div className="h-[88vh] flex flex-col justify-between px-10 pb-14">
            {/* Horizontal PS5 Squircle Tile Ribbon */}
            <div className="pt-3">
              <div
                ref={ribbonScrollRef}
                className="flex items-center gap-4 overflow-x-auto no-scrollbar py-5 px-2"
              >
                {homeTab === "games"
                  ? ribbonItems.map((item, idx) => {
                      const isSelected = idx === clampedGameIdx;
                      const isRing = isSelected && focusZone === "ribbon";

                      if (item.kind === "library") {
                        return (
                          <button
                            key="tile-library"
                            onClick={() => {
                              setSelectedRibbonIndex(idx);
                              setFocusZone("ribbon");
                              ps5Audio.playSelect();
                              setActiveScreen("library");
                            }}
                            onMouseEnter={() => {
                              if (clampedGameIdx !== idx) {
                                ps5Audio.playMove();
                                setSelectedRibbonIndex(idx);
                              }
                            }}
                            className={`relative shrink-0 rounded-[20px] flex flex-col items-center justify-center gap-2 transition-all duration-300 cursor-pointer ${
                              isSelected ? "w-[126px] h-[126px]" : "w-[96px] h-[96px] opacity-75 hover:opacity-100"
                            } ${
                              isRing
                                ? "ps5-focus-ring bg-gradient-to-br from-sky-500/45 to-indigo-900/80"
                                : "bg-white/10 border border-white/15 backdrop-blur-md"
                            }`}
                          >
                            <Grid2x2 className={isSelected ? "w-10 h-10 text-white" : "w-8 h-8 text-white/80"} />
                            <span className="text-[11px] font-medium text-white/90 px-2 truncate max-w-full">
                              {visibleGames.length}
                            </span>
                          </button>
                        );
                      }

                      if (item.kind === "add") {
                        return (
                          <button
                            key="tile-add"
                            onClick={() => {
                              setSelectedRibbonIndex(idx);
                              setFocusZone("hero");
                              ps5Audio.playMove();
                            }}
                            onMouseEnter={() => {
                              if (clampedGameIdx !== idx) {
                                ps5Audio.playMove();
                                setSelectedRibbonIndex(idx);
                              }
                            }}
                            className={`relative shrink-0 rounded-[20px] flex flex-col items-center justify-center gap-1.5 transition-all duration-300 cursor-pointer ${
                              isSelected ? "w-[126px] h-[126px]" : "w-[96px] h-[96px] opacity-75 hover:opacity-100"
                            } ${
                              isRing
                                ? "ps5-focus-ring bg-gradient-to-br from-emerald-500/40 to-sky-900/75"
                                : "bg-white/10 border border-white/15 backdrop-blur-md"
                            }`}
                          >
                            <FolderPlus className={isSelected ? "w-10 h-10 text-white" : "w-8 h-8 text-white/80"} />
                            <span className="text-[10px] font-semibold tracking-wider uppercase text-white/85">
                              + EXE
                            </span>
                          </button>
                        );
                      }

                      const g = item.game;
                      const coverUrl = resolveAssetUrl(g.coverPath) || resolveAssetUrl(g.heroPath);
                      const isRunningThis = runningGame?.gameId === g.id;

                      return (
                        <button
                          key={g.id}
                          onClick={() => {
                            if (idx === clampedGameIdx) {
                              void launchGame(g.id);
                            } else {
                              ps5Audio.playMove();
                              setSelectedRibbonIndex(idx);
                              setFocusZone("ribbon");
                            }
                          }}
                          onMouseEnter={() => {
                            if (clampedGameIdx !== idx) {
                              ps5Audio.playMove();
                              setSelectedRibbonIndex(idx);
                            }
                          }}
                          className={`relative shrink-0 rounded-[20px] overflow-hidden transition-all duration-300 cursor-pointer ${
                            isSelected ? "w-[126px] h-[126px]" : "w-[96px] h-[96px] opacity-80 hover:opacity-100"
                          } ${isRing ? "ps5-focus-ring" : "border border-white/15"}`}
                          style={{
                            background: `linear-gradient(145deg, ${g.accentColor}88, #0b1120)`,
                          }}
                        >
                          {coverUrl ? (
                            <img
                              src={coverUrl}
                              alt={g.title}
                              className="w-full h-full object-cover"
                              draggable={false}
                            />
                          ) : (
                            <div className="w-full h-full flex flex-col items-center justify-center p-2 text-center">
                              <Gamepad2 className="w-7 h-7 text-white/80 mb-1" />
                              <span className="text-[11px] font-semibold text-white line-clamp-2 leading-tight">
                                {g.title}
                              </span>
                            </div>
                          )}
                          {g.favorite && (
                            <span className="absolute top-2 right-2 w-5 h-5 rounded-full bg-black/55 backdrop-blur flex items-center justify-center">
                              <Star className="w-3 h-3 text-amber-300 fill-amber-300" />
                            </span>
                          )}
                          {isRunningThis && (
                            <span className="absolute bottom-1.5 inset-x-1.5 py-0.5 rounded-full bg-emerald-500/90 text-[9px] font-bold uppercase tracking-wider text-slate-950 text-center">
                              {t.common.playing}
                            </span>
                          )}
                        </button>
                      );
                    })
                  : mediaTiles.map((tile, idx) => {
                      const isSelected = idx === clampedMediaIdx;
                      const isRing = isSelected && focusZone === "ribbon";
                      const iconKey =
                        tile.kind === "browser"
                          ? "prime-browser"
                          : tile.kind === "transmission"
                            ? "primetorrent"
                            : tile.url || tile.id;

                      return (
                        <button
                          key={tile.id}
                          onClick={() => {
                            setSelectedMediaIndex(idx);
                            if (tile.kind === "browser") setActiveScreen("browser");
                            else if (tile.kind === "transmission") setActiveScreen("torrents");
                            else if (tile.url) openBrowserWithUrl(tile.url);
                          }}
                          onMouseEnter={() => {
                            if (clampedMediaIdx !== idx) {
                              ps5Audio.playMove();
                              setSelectedMediaIndex(idx);
                            }
                          }}
                          className={`relative shrink-0 rounded-[20px] flex flex-col items-center justify-center gap-2 px-2 transition-all duration-300 cursor-pointer ${
                            isSelected ? "w-[132px] h-[132px]" : "w-[104px] h-[104px] opacity-82 hover:opacity-100"
                          } ${isRing ? "ps5-focus-ring" : "border border-white/15"}`}
                          style={{
                            background: `linear-gradient(145deg, ${tile.accent}cc 0%, #0a1020 100%)`,
                          }}
                        >
                          <BrandIcon
                            idOrUrl={iconKey}
                            className={isSelected ? "w-12 h-12 drop-shadow-md" : "w-9 h-9 drop-shadow"}
                          />
                          <span className="text-[11px] font-semibold text-white/95 leading-tight text-center max-w-full truncate">
                            {tile.title}
                          </span>
                          {tile.kind === "transmission" && transmission.activeCount > 0 && (
                            <span className="absolute top-2 right-2 px-1.5 py-0.5 rounded-full bg-white text-slate-950 text-[10px] font-bold">
                              {transmission.activeCount}
                            </span>
                          )}
                        </button>
                      );
                    })}
              </div>

              {/* Active Game / Media Label + Live Customizable Hardware Telemetry Widgets */}
              <div className="flex items-center justify-between gap-6 pl-2">
                <div className="h-7 flex items-center gap-3 shrink-0">
                  <span className="text-sm font-medium text-white/90 tracking-wide">
                    {homeTab === "media"
                      ? activeMediaTile?.title
                      : activeRibbonItem.kind === "library"
                        ? t.home.gameLibrary
                        : activeRibbonItem.kind === "add"
                          ? t.home.addGameTile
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

              <div className="mt-2 pl-1">
                <WidgetsDock />
              </div>
            </div>

            {/* Bottom Hero Content Stage */}
            <AnimatePresence mode="wait">
              {homeTab === "media" && activeMediaTile ? (
                <motion.div
                  key={`media-${activeMediaTile.id}`}
                  initial={{ opacity: 0, y: 18 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -12 }}
                  transition={{ duration: 0.3 }}
                  className="flex items-end justify-between gap-10 pb-4"
                >
                  <div className="max-w-2xl">
                    <div className="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-white/10 border border-white/15 text-xs font-medium text-sky-200 mb-4">
                      {activeMediaTile.kind === "transmission"
                        ? transmission.connected
                          ? `${t.media.connected} • ${transmission.version}`
                          : t.media.offline
                        : t.tabs.media}
                    </div>
                    <h2 className="text-5xl font-semibold tracking-tight text-white">
                      {activeMediaTile.title}
                    </h2>
                    <p className="mt-3 text-base text-white/75 leading-relaxed">
                      {activeMediaTile.subtitle}
                    </p>

                    <div className="mt-7 flex items-center gap-4">
                      <button
                        onClick={activateFocusedItem}
                        className={`ps5-pill-btn h-13 px-9 rounded-full font-semibold text-base flex items-center gap-2.5 cursor-pointer ${
                          focusZone === "hero"
                            ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                            : "bg-white/92 text-slate-950 hover:bg-white"
                        }`}
                      >
                        <Play className="w-4 h-4 fill-current" />
                        {activeMediaTile.kind === "browser"
                          ? t.media.openBrowser
                          : activeMediaTile.kind === "transmission"
                            ? t.media.openTransmission
                            : t.media.launchApp}
                      </button>
                    </div>
                  </div>

                  {activeMediaTile.kind === "transmission" && (
                    <div className="ps5-glass rounded-3xl p-6 w-[330px] space-y-3">
                      <div className="flex items-center justify-between text-sm">
                        <span className="text-white/60">{t.torrents.downloadSpeed}</span>
                        <span className="font-semibold text-sky-300 tabular-nums">
                          {formatSpeed(transmission.downloadSpeed)}
                        </span>
                      </div>
                      <div className="flex items-center justify-between text-sm">
                        <span className="text-white/60">{t.torrents.uploadSpeed}</span>
                        <span className="font-semibold text-emerald-300 tabular-nums">
                          {formatSpeed(transmission.uploadSpeed)}
                        </span>
                      </div>
                      <div className="flex items-center justify-between text-sm">
                        <span className="text-white/60">{t.torrents.active}</span>
                        <span className="font-semibold text-white">
                          {transmission.activeCount} {t.media.activeTransfers}
                        </span>
                      </div>
                    </div>
                  )}
                </motion.div>
              ) : activeRibbonItem.kind === "game" && activeGame ? (
                <motion.div
                  key={`game-${activeGame.id}`}
                  initial={{ opacity: 0, y: 18 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -12 }}
                  transition={{ duration: 0.32 }}
                  className="flex items-end justify-between gap-10 pb-2"
                >
                  {/* Left: Game Logo, Description, PS5 Pill Play + Options */}
                  <div className="max-w-2xl">
                    <div className="flex items-center gap-3 mb-4">
                      <SourceBadge source={activeGame.source} />
                      {activeGame.releaseDate && (
                        <span className="text-xs text-white/65">{activeGame.releaseDate}</span>
                      )}
                      {activeGame.metacritic && (
                        <span className="px-2 py-0.5 rounded-md bg-emerald-500/20 border border-emerald-400/40 text-emerald-300 text-xs font-bold">
                          MC {activeGame.metacritic}
                        </span>
                      )}
                    </div>

                    {resolveAssetUrl(activeGame.logoPath) ? (
                      <img
                        src={resolveAssetUrl(activeGame.logoPath)!}
                        alt={activeGame.title}
                        className="max-h-28 max-w-[440px] object-contain object-left drop-shadow-[0_10px_28px_rgba(0,0,0,0.85)]"
                        draggable={false}
                      />
                    ) : (
                      <h2 className="text-5xl font-bold tracking-tight text-white drop-shadow-[0_6px_24px_rgba(0,0,0,0.8)]">
                        {activeGame.title}
                      </h2>
                    )}

                    <p className="mt-4 text-[15px] text-white/80 leading-relaxed line-clamp-2 max-w-xl">
                      {localizedShortDesc(activeGame)}
                    </p>

                    <div className="mt-7 flex items-center gap-4">
                      <button
                        onClick={() => {
                          if (runningGame?.gameId === activeGame.id) {
                            void stopRunningGame();
                          } else {
                            void launchGame(activeGame.id);
                          }
                        }}
                        className={`ps5-pill-btn h-13 px-10 rounded-full font-semibold text-base flex items-center gap-2.5 cursor-pointer ${
                          focusZone === "hero" && heroBtnIndex === 0
                            ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                            : "bg-white/92 text-slate-950 hover:bg-white"
                        }`}
                      >
                        {runningGame?.gameId === activeGame.id ? (
                          <>
                            <Square className="w-4 h-4 fill-current" />
                            {t.common.stopGame}
                          </>
                        ) : (
                          <>
                            <Play className="w-4 h-4 fill-current" />
                            {t.common.play}
                          </>
                        )}
                      </button>

                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          setGameOptionsGameId(activeGame.id);
                        }}
                        aria-label={t.common.options}
                        className={`ps5-pill-btn w-13 h-13 rounded-full flex items-center justify-center cursor-pointer ${
                          focusZone === "hero" && heroBtnIndex === 1
                            ? "bg-white text-slate-950 ps5-focus-ring scale-110"
                            : "bg-white/14 text-white border border-white/20 hover:bg-white/24 backdrop-blur-md"
                        }`}
                      >
                        <MoreHorizontal className="w-5 h-5" />
                      </button>

                      <button
                        onClick={() => {
                          ps5Audio.playTab();
                          setFocusZone("hub");
                        }}
                        className="ml-3 flex items-center gap-1.5 text-xs text-white/60 hover:text-white transition cursor-pointer"
                      >
                        <ChevronDown className="w-4 h-4 animate-bounce" />
                        <span>{t.home.hubPrompt}</span>
                      </button>
                    </div>
                  </div>

                  {/* Right: Iconic PS5 Floating Activity & Metadata Card */}
                  <div className="ps5-glass rounded-3xl p-5 w-[330px] shrink-0 space-y-4">
                    <div className="flex items-center justify-between">
                      <div className="flex items-center gap-2 text-xs uppercase tracking-widest text-white/55">
                        <Clock className="w-3.5 h-3.5 text-sky-300" />
                        <span>{t.home.playtime}</span>
                      </div>
                      <span className="text-base font-semibold text-white">
                        {formatPlaytime(activeGame.playtimeMinutes)}
                      </span>
                    </div>

                    {activeGame.developer && (
                      <div className="flex items-center justify-between text-xs border-t border-white/10 pt-3">
                        <span className="text-white/55">{t.home.developer}</span>
                        <span className="text-white/90 font-medium truncate max-w-[190px]">
                          {activeGame.developer}
                        </span>
                      </div>
                    )}

                    {activeGame.genres.length > 0 && (
                      <div className="flex flex-wrap gap-1.5 pt-1">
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
                /* Library / Empty Welcome / Add Game Hero */
                <motion.div
                  key={`util-${activeRibbonItem.kind}`}
                  initial={{ opacity: 0, y: 18 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -12 }}
                  transition={{ duration: 0.3 }}
                  className="max-w-3xl pb-4"
                >
                  <div className="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-sky-500/18 border border-sky-400/35 text-xs font-medium text-sky-200 mb-4">
                    <Sparkles className="w-3.5 h-3.5" />
                    <span>PrimeStation Console OS</span>
                  </div>
                  <h2 className="text-5xl font-semibold tracking-tight text-white">
                    {visibleGames.length === 0
                      ? t.home.welcomeTitle
                      : activeRibbonItem.kind === "library"
                        ? t.home.gameLibrary
                        : t.home.addGameTile}
                  </h2>
                  <p className="mt-3 text-base text-white/75 leading-relaxed max-w-2xl">
                    {visibleGames.length === 0
                      ? t.home.welcomeSubtitle
                      : activeRibbonItem.kind === "library"
                        ? t.home.gameLibraryDesc
                        : t.home.addGameDesc}
                  </p>

                  <div className="mt-7 flex flex-wrap items-center gap-3.5">
                    {activeRibbonItem.kind === "library" && visibleGames.length > 0 ? (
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
                    ) : (
                      <>
                        <button
                          onClick={() => void scanLibrary()}
                          className={`ps5-pill-btn h-13 px-8 rounded-full font-semibold text-sm flex items-center gap-2.5 cursor-pointer ${
                            focusZone === "hero" && heroBtnIndex === 0
                              ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                              : "bg-white/92 text-slate-950 hover:bg-white"
                          }`}
                        >
                          <RefreshCw className={`w-4 h-4 ${isScanning ? "animate-spin" : ""}`} />
                          {t.home.scanNow}
                        </button>

                        <button
                          onClick={handleOpenExePicker}
                          className={`ps5-pill-btn h-13 px-7 rounded-full font-semibold text-sm flex items-center gap-2.5 cursor-pointer ${
                            focusZone === "hero" && heroBtnIndex === 1
                              ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                              : "bg-white/14 text-white border border-white/20 hover:bg-white/22 backdrop-blur-md"
                          }`}
                        >
                          <FolderPlus className="w-4 h-4" />
                          {t.home.addExe}
                        </button>

                        <button
                          onClick={() => void loadShowcaseLibrary()}
                          className={`ps5-pill-btn h-13 px-7 rounded-full font-semibold text-sm flex items-center gap-2.5 cursor-pointer ${
                            focusZone === "hero" && heroBtnIndex === 2
                              ? "bg-white text-slate-950 ps5-focus-ring scale-105"
                              : "bg-sky-500/20 text-sky-200 border border-sky-400/35 hover:bg-sky-500/30 backdrop-blur-md"
                          }`}
                        >
                          <Sparkles className="w-4 h-4" />
                          {t.home.loadShowcase}
                        </button>
                      </>
                    )}
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </div>

          {/* ============================================================== */}
          {/* BELOW THE FOLD: PS5 GAME HUB (Details, Path, HD Screenshots) */}
          {/* ============================================================== */}
          {homeTab === "games" && activeGame && (
            <div className="h-[88vh] px-10 pt-8 pb-16 overflow-y-auto no-scrollbar">
              <div className="ps5-glass rounded-[32px] p-8 space-y-7 max-w-6xl">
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

                {activeGame.screenshots.length > 0 && (
                  <div className="space-y-3">
                    <h4 className="text-sm font-semibold uppercase tracking-widest text-white/60">
                      {t.home.screenshots}
                    </h4>
                    <div className="grid grid-cols-3 gap-4">
                      {activeGame.screenshots.slice(0, 6).map((shot, i) => (
                        <button
                          key={shot}
                          onClick={() => {
                            ps5Audio.playSelect();
                            setLightboxUrl(shot);
                          }}
                          className="group relative aspect-video rounded-2xl overflow-hidden border border-white/12 hover:border-white/50 transition cursor-pointer"
                        >
                          <img
                            src={shot}
                            alt={`${activeGame.title} screenshot ${i + 1}`}
                            className="w-full h-full object-cover group-hover:scale-105 transition duration-500"
                          />
                        </button>
                      ))}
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

      <BottomHintBar
        hints={[
          { button: "cross", label: activeGame ? t.common.play : t.hints.select },
          ...(activeGame ? [{ button: "options" as const, label: t.hints.options }] : []),
          { button: "ps", label: t.hints.controlCenter },
        ]}
      />
    </div>
  );
};
