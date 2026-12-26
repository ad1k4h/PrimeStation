import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { motion } from "framer-motion";
import { ArrowLeft, FolderPlus, Gamepad2, Play, Power, RefreshCw, Square, Star } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { controllerBus, useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
} from "../input/spatialNav";
import { analyzeGamePerformance, fpsColorClass } from "../lib/perfStats";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { BottomHintBar } from "./BottomHintBar";
import { PSButtonGlyph, SourceBadge } from "./PS5Icons";

const FILTERS = ["all", "favorites", "steam", "epic", "gog", "xbox", "standalone"] as const;
type FilterKey = (typeof FILTERS)[number];

const COLS = 5;

export const GameLibraryScreen: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const games = usePrimeStore((s) => s.games);
  const hardwareHistory = usePrimeStore((s) => s.hardwareHistory);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const launchGame = usePrimeStore((s) => s.launchGame);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const stopRunningGame = usePrimeStore((s) => s.stopRunningGame);
  const setGameOptionsGameId = usePrimeStore((s) => s.setGameOptionsGameId);
  const scanLibrary = usePrimeStore((s) => s.scanLibrary);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const openAddGameModal = usePrimeStore((s) => s.openAddGameModal);
  const openPowerMenu = usePrimeStore((s) => s.openPowerMenu);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const addGameModalOpen = usePrimeStore((s) => s.addGameModalOpen);
  const gameOptionsGameId = usePrimeStore((s) => s.gameOptionsGameId);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);

  const t = getTranslations(settings.language);
  const [focusZone, setFocusZone] = useState<"header" | "grid">("grid");
  const [filterIdx, setFilterIdx] = useState(0);
  const [focusedIdx, setFocusedIdx] = useState(0);
  const headerRef = useRef<HTMLDivElement | null>(null);
  const gridScrollRef = useRef<HTMLDivElement | null>(null);
  const cardRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const lastMousePos = useRef<{ x: number; y: number }>({ x: -1, y: -1 });
  const lastScrollTs = useRef(0);

  const filterKey: FilterKey = FILTERS[filterIdx];

  const filtered = useMemo(() => {
    const visible = games.filter((g) => !g.hidden);
    if (filterKey === "all") return visible;
    if (filterKey === "favorites") return visible.filter((g) => g.favorite);
    return visible.filter((g) => g.source === filterKey);
  }, [games, filterKey]);

  const clampedIdx = Math.max(0, Math.min(focusedIdx, Math.max(0, filtered.length - 1)));

  const handleAddExe = useCallback(() => {
    openAddGameModal();
  }, [openAddGameModal]);

  const isActive =
    activeScreen === "library" &&
    !controlCenterOpen &&
    !addGameModalOpen &&
    !gameOptionsGameId &&
    !virtualKeyboard &&
    !fileBrowser;

  // Automatically scroll the focused game card into view (instant on rapid hold, smooth on single tap!)
  useEffect(() => {
    const el = cardRefs.current[clampedIdx];
    if (el) {
      const now = performance.now();
      const rapid = now - lastScrollTs.current < 260;
      lastScrollTs.current = now;
      el.scrollIntoView({ behavior: rapid ? "auto" : "smooth", block: "nearest", inline: "nearest" });
    }
  }, [clampedIdx, filterIdx]);

  // Right Stick smooth vertical scrolling across the Game Library grid (high deadzone prevents stick-drift self-scroll!)
  useEffect(() => {
    return controllerBus.subscribeSticks((st) => {
      if (!isActive || !gridScrollRef.current) return;
      if (Math.abs(st.ry) > 0.36 && Math.abs(st.ry) > Math.abs(st.rx) * 1.15) {
        gridScrollRef.current.scrollTop += st.ry * 22;
      }
    });
  }, [isActive]);

  useEffect(() => {
    if (filtered.length === 0 && focusZone === "grid") {
      setFocusZone("header");
    }
  }, [filtered.length, focusZone]);

  useEffect(() => {
    if (focusZone === "header" && isActive) {
      focusFirstIn(headerRef.current, true);
    } else {
      clearSpatialFocus(headerRef.current);
    }
  }, [focusZone, isActive]);

  useConsoleInput(
    10,
    isActive,
    useCallback(
      (action) => {
        if (action === "circle") {
          ps5Audio.playBack();
          if (focusZone === "header" && filtered.length > 0) {
            setFocusZone("grid");
          } else {
            setActiveScreen("home");
          }
          return true;
        }
        if (action === "l1") {
          ps5Audio.playTab();
          setFilterIdx((i) => (i - 1 + FILTERS.length) % FILTERS.length);
          setFocusedIdx(0);
          return true;
        }
        if (action === "r1") {
          ps5Audio.playTab();
          setFilterIdx((i) => (i + 1) % FILTERS.length);
          setFocusedIdx(0);
          return true;
        }
        if (action === "triangle") {
          ps5Audio.playSelect();
          void scanLibrary();
          return true;
        }
        if (action === "square") {
          ps5Audio.playSelect();
          handleAddExe();
          return true;
        }

        if (focusZone === "header") {
          if (action === "left" || action === "right") {
            moveSpatialFocus(headerRef.current, action);
          } else if (action === "down" && filtered.length > 0) {
            ps5Audio.playMove();
            setFocusZone("grid");
          } else if (action === "cross") {
            activateSpatialFocus(headerRef.current);
          }
          return true;
        }

        if (filtered.length === 0) return true;

        if (action === "right") {
          ps5Audio.playMove();
          setFocusedIdx((i) => Math.min(filtered.length - 1, i + 1));
        } else if (action === "left") {
          ps5Audio.playMove();
          setFocusedIdx((i) => Math.max(0, i - 1));
        } else if (action === "down") {
          ps5Audio.playMove();
          setFocusedIdx((i) => Math.min(filtered.length - 1, i + COLS));
        } else if (action === "up") {
          ps5Audio.playMove();
          if (clampedIdx < COLS) {
            setFocusZone("header");
          } else {
            setFocusedIdx((i) => Math.max(0, i - COLS));
          }
        } else if (action === "cross") {
          const g = filtered[clampedIdx];
          if (g) {
            if (runningGame?.gameId === g.id) void returnToGame();
            else void launchGame(g.id);
          }
        } else if (action === "options") {
          const g = filtered[clampedIdx];
          if (g) {
            ps5Audio.playSelect();
            setGameOptionsGameId(g.id);
          }
        }
        return true;
      },
      [
        focusZone,
        filtered,
        clampedIdx,
        setActiveScreen,
        scanLibrary,
        handleAddExe,
        launchGame,
        runningGame,
        returnToGame,
        setGameOptionsGameId,
      ],
    ),
  );

  return (
    <motion.div
      initial={{ opacity: 0, y: 18 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 14 }}
      className="relative z-20 flex flex-col h-full w-full px-10 pt-7 pb-16"
    >
      {/* Header */}
      <div ref={headerRef} className="flex items-center justify-between mb-5 px-2 py-2 rounded-2xl">
        <div className="flex items-center gap-4">
          <button
            onClick={() => {
              ps5Audio.playBack();
              setActiveScreen("home");
            }}
            className="w-11 h-11 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center transition cursor-pointer"
          >
            <ArrowLeft className="w-5 h-5" />
          </button>
          <div>
            <h1 className="text-3xl font-semibold tracking-tight text-white">
              {t.library.title}
            </h1>
            <p className="text-xs text-white/55 mt-0.5">
              {filtered.length} {t.library.installedCount}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-3">
          {runningGame && (
            <>
              <button
                onClick={() => void returnToGame()}
                className="h-11 px-5 rounded-full bg-emerald-400 hover:bg-emerald-300 text-slate-950 text-sm font-semibold flex items-center gap-2 transition cursor-pointer shadow-lg"
              >
                <Play className="w-4 h-4 fill-current" />
                <span className="max-w-[180px] truncate">{t.controlCenter.returnToGame}</span>
              </button>
              <button
                onClick={() => void stopRunningGame()}
                className="h-11 px-4 rounded-full bg-rose-500/22 hover:bg-rose-500 border border-rose-400/40 text-rose-100 hover:text-white text-sm font-semibold flex items-center gap-2 transition cursor-pointer"
              >
                <Square className="w-3.5 h-3.5 fill-current" />
                <span>{t.common.stopGame}</span>
              </button>
            </>
          )}

          <button
            onClick={() => void scanLibrary()}
            className="h-11 px-5 rounded-full bg-white/10 hover:bg-white/20 border border-white/15 text-sm font-medium flex items-center gap-2 transition cursor-pointer"
          >
            <PSButtonGlyph button="triangle" />
            <RefreshCw className={`w-4 h-4 ${isScanning ? "animate-spin" : ""}`} />
            <span>{t.library.scanAll}</span>
          </button>

          <button
            onClick={handleAddExe}
            className="h-11 px-5 rounded-full bg-sky-500/25 hover:bg-sky-500/35 border border-sky-400/40 text-sky-100 text-sm font-medium flex items-center gap-2 transition cursor-pointer"
          >
            <PSButtonGlyph button="square" />
            <FolderPlus className="w-4 h-4" />
            <span>{t.library.addExe}</span>
          </button>

          <button
            onClick={() => openPowerMenu()}
            title={`${t.controlCenter.powerTitle} (${t.controlCenter.exitApp})`}
            className="w-11 h-11 rounded-full bg-white/10 hover:bg-rose-500 text-white border border-white/15 hover:border-rose-400/60 flex items-center justify-center transition cursor-pointer"
          >
            <Power className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Platform Filter Tabs */}
      <div className="flex items-center gap-2.5 mb-7">
        <PSButtonGlyph button="l1" />
        <div className="flex items-center gap-2 overflow-x-auto no-scrollbar">
          {FILTERS.map((key, idx) => (
            <button
              key={key}
              onClick={() => {
                ps5Audio.playTab();
                setFilterIdx(idx);
                setFocusedIdx(0);
              }}
              className={`px-4 py-2 rounded-full text-sm font-medium transition cursor-pointer ${
                idx === filterIdx
                  ? "bg-white text-slate-950 font-semibold shadow-lg"
                  : "bg-white/8 text-white/70 hover:bg-white/15 hover:text-white"
              }`}
            >
              {t.library.sources[key]}
            </button>
          ))}
        </div>
        <PSButtonGlyph button="r1" />
      </div>

      {/* Game Grid */}
      <div ref={gridScrollRef} className="flex-1 overflow-y-auto no-scrollbar p-4">
        {filtered.length === 0 ? (
          <div className="h-full flex flex-col items-center justify-center text-center ps5-glass rounded-3xl p-12">
            <Gamepad2 className="w-14 h-14 text-white/30 mb-4" />
            <h3 className="text-xl font-semibold text-white">{t.library.emptyTitle}</h3>
            <p className="text-sm text-white/60 mt-2 max-w-md">{t.library.emptyHint}</p>
          </div>
        ) : (
          <div className="grid grid-cols-5 gap-5 pb-24 px-2">
            {filtered.map((game, idx) => {
              const isFocused = focusZone === "grid" && idx === clampedIdx;
              const isRunningThis = runningGame?.gameId === game.id;
              const cover = resolveAssetUrl(game.coverPath) || resolveAssetUrl(game.heroPath);
              const perf = analyzeGamePerformance(game, hardwareHistory);

              return (
                <button
                  key={game.id}
                  ref={(el) => {
                    cardRefs.current[idx] = el;
                  }}
                  onMouseMove={(e) => {
                    // Only switch focus on genuine mouse movement so scrolling cards under a stationary cursor never hijacks controller focus!
                    if (
                      Math.abs(e.clientX - lastMousePos.current.x) > 4 ||
                      Math.abs(e.clientY - lastMousePos.current.y) > 4
                    ) {
                      lastMousePos.current = { x: e.clientX, y: e.clientY };
                      if (clampedIdx !== idx) setFocusedIdx(idx);
                    }
                  }}
                  onClick={() => {
                    if (isRunningThis) void returnToGame();
                    else void launchGame(game.id);
                  }}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setGameOptionsGameId(game.id);
                  }}
                  className={`group relative aspect-[2/3] rounded-2xl overflow-hidden text-left transition-all duration-250 cursor-pointer ${
                    isFocused
                      ? "ps5-focus-ring scale-[1.03] z-10"
                      : "border border-white/12 opacity-85 hover:opacity-100"
                  }`}
                  style={{
                    background: `linear-gradient(155deg, ${game.accentColor}88 0%, #090e1d 100%)`,
                  }}
                >
                  {isRunningThis && (
                    <div className="absolute top-2.5 left-2.5 z-20 px-2.5 py-1 rounded-full bg-emerald-400 text-slate-950 text-[10px] font-bold uppercase tracking-wider flex items-center gap-1.5 shadow-lg">
                      <span className="w-1.5 h-1.5 rounded-full bg-slate-950 animate-pulse" />
                      <span>{settings.language === "hu" ? "FUT • Visszalépés" : "RUNNING • Resume"}</span>
                    </div>
                  )}
                  {cover ? (
                    <img
                      src={cover}
                      alt={game.title}
                      className="w-full h-full object-cover"
                      draggable={false}
                    />
                  ) : (
                    <div className="w-full h-full flex flex-col items-center justify-center p-4 text-center">
                      <Gamepad2 className="w-10 h-10 text-white/60 mb-3" />
                      <span className="text-sm font-semibold text-white">{game.title}</span>
                    </div>
                  )}

                  <div className="absolute inset-x-0 bottom-0 p-3.5 bg-gradient-to-t from-black/95 via-black/65 to-transparent">
                    <div className="flex items-center justify-between mb-1 gap-1.5">
                      <SourceBadge source={game.source} compact />
                      <div className="flex items-center gap-1.5">
                        {perf.displayPerf && (
                          <span
                            className={`px-1.5 py-0.5 rounded bg-black/75 border border-white/15 text-[10px] font-bold tabular-nums ${fpsColorClass(perf.displayPerf.avgFps)}`}
                          >
                            {Math.round(perf.displayPerf.avgFps)} FPS
                            {perf.gain
                              ? ` (${perf.gain.avgPct >= 0 ? "+" : ""}${perf.gain.avgPct}%)`
                              : ""}
                          </span>
                        )}
                        {game.favorite && (
                          <Star className="w-3.5 h-3.5 text-amber-300 fill-amber-300" />
                        )}
                      </div>
                    </div>
                    <p className="text-sm font-semibold text-white truncate">{game.title}</p>
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </div>

      <BottomHintBar
        hints={[
          {
            button: "cross",
            label:
              filtered[clampedIdx] && runningGame?.gameId === filtered[clampedIdx].id
                ? t.controlCenter.returnToGame
                : t.common.play,
          },
          { button: "options", label: t.hints.options },
          { button: "triangle", label: t.library.scanAll },
          { button: "circle", label: t.hints.back },
        ]}
      />
    </motion.div>
  );
};
