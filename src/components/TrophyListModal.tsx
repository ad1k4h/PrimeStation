import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { CheckCircle2, Lock, Sparkles, Trophy, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
} from "../input/spatialNav";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { GameTrophyProgress } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

function tierMeta(tier: string, isHu: boolean) {
  switch (tier) {
    case "platinum":
      return {
        label: isHu ? "Platina" : "Platinum",
        icon: "💎",
        badge: "bg-sky-400/20 border-sky-300/50 text-sky-200",
        ring: "border-sky-300/45 bg-gradient-to-r from-sky-500/20 via-indigo-500/15 to-transparent",
      };
    case "gold":
      return {
        label: isHu ? "Arany" : "Gold",
        icon: "🥇",
        badge: "bg-amber-400/20 border-amber-300/50 text-amber-200",
        ring: "border-amber-300/45 bg-gradient-to-r from-amber-500/20 via-yellow-500/12 to-transparent",
      };
    case "silver":
      return {
        label: isHu ? "Ezüst" : "Silver",
        icon: "🥈",
        badge: "bg-slate-300/20 border-slate-200/45 text-slate-100",
        ring: "border-slate-200/35 bg-gradient-to-r from-slate-300/15 via-slate-400/8 to-transparent",
      };
    default:
      return {
        label: isHu ? "Bronz" : "Bronze",
        icon: "🥉",
        badge: "bg-orange-500/20 border-orange-400/45 text-orange-200",
        ring: "border-orange-400/35 bg-gradient-to-r from-orange-500/18 via-amber-600/10 to-transparent",
      };
  }
}

/**
 * Full-Featured Console Trophy List Modal:
 * - Opens automatically when pressing the PS / Xbox Guide button after a Trophy notification,
 *   or anytime from a Game's Trophy Card or Control Center!
 * - Prominently highlights the LATEST unlocked trophy at the top with tier glow + unlock time.
 * - Full breakdown (Platinum / Gold / Silver / Bronze) + filterable list (All / Unlocked / Locked).
 * - 100% 2D D-Pad navigable.
 */
export const TrophyListModal: React.FC = () => {
  const trophyModalOpen = usePrimeStore((s) => s.trophyModalOpen);
  const trophyModalGameId = usePrimeStore((s) => s.trophyModalGameId);
  const closeTrophyModal = usePrimeStore((s) => s.closeTrophyModal);
  const lastUnlockedTrophy = usePrimeStore((s) => s.lastUnlockedTrophy);
  const trophiesByGame = usePrimeStore((s) => s.trophiesByGame);
  const loadGameTrophies = usePrimeStore((s) => s.loadGameTrophies);
  const games = usePrimeStore((s) => s.games);
  const settings = usePrimeStore((s) => s.settings);
  const inGameOverlayBackdrop = usePrimeStore((s) => s.inGameOverlayBackdrop);
  const runningGame = usePrimeStore((s) => s.runningGame);

  const isHu = settings.language === "hu";
  const [allLists, setAllLists] = useState<GameTrophyProgress[]>([]);
  const [selectedGameId, setSelectedGameId] = useState<string>("__all__");
  const [filter, setFilter] = useState<"all" | "unlocked" | "locked">("all");
  const modalRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!trophyModalOpen) return;
    setFilter("all");
    // Dashboard / Media / Control Center (when no specific game requested) ALWAYS opens ALL trophies!
    const initialId =
      trophyModalGameId && trophyModalGameId !== "__all__" ? trophyModalGameId : "__all__";
    setSelectedGameId(initialId);

    if (isTauriRuntime()) {
      void api
        .listAllTrophies()
        .then((list) => {
          setAllLists(list);
        })
        .catch(() => {});
      if (initialId !== "__all__") {
        void loadGameTrophies(initialId);
      } else {
        // Refresh trophies for currently installed games in background so all games are up to date
        for (const g of games.slice(0, 12)) {
          void loadGameTrophies(g.id);
        }
      }
    }
    const id = window.setTimeout(() => focusFirstIn(modalRef.current, false), 90);
    return () => window.clearTimeout(id);
  }, [trophyModalOpen, trophyModalGameId, loadGameTrophies]); // eslint-disable-line react-hooks/exhaustive-deps

  const mergedGamesList = useMemo<GameTrophyProgress[]>(() => {
    const map = new Map<string, GameTrophyProgress>();
    for (const item of allLists) map.set(item.gameId, item);
    for (const item of Object.values(trophiesByGame)) {
      const prev = map.get(item.gameId);
      if (!prev || item.total >= prev.total || item.unlocked >= prev.unlocked) {
        map.set(item.gameId, item);
      }
    }
    return Array.from(map.values()).sort(
      (a, b) =>
        b.unlocked - a.unlocked ||
        b.total - a.total ||
        (b.updatedAt || "").localeCompare(a.updatedAt || ""),
    );
  }, [allLists, trophiesByGame]);

  const isAllMode = selectedGameId === "__all__";

  const activeProgress: GameTrophyProgress | null = useMemo(() => {
    if (isAllMode) {
      if (mergedGamesList.length === 0) return null;
      const combinedTrophies = mergedGamesList.flatMap((g) =>
        g.trophies.map((tr) => ({
          ...tr,
          id: `${g.gameId}::${tr.id}`,
          source: g.gameTitle,
        })),
      );
      combinedTrophies.sort((a, b) => {
        if (a.unlocked !== b.unlocked) return a.unlocked ? -1 : 1;
        return (b.unlockedAt || "").localeCompare(a.unlockedAt || "");
      });
      return {
        gameId: "__all__",
        gameTitle: isHu ? "Összes trófea" : "All Trophies",
        profileId: settings.activeProfileId || "default",
        total: mergedGamesList.reduce((acc, g) => acc + g.total, 0),
        unlocked: mergedGamesList.reduce((acc, g) => acc + g.unlocked, 0),
        bronze: mergedGamesList.reduce((acc, g) => acc + g.bronze, 0),
        silver: mergedGamesList.reduce((acc, g) => acc + g.silver, 0),
        gold: mergedGamesList.reduce((acc, g) => acc + g.gold, 0),
        platinum: mergedGamesList.reduce((acc, g) => acc + g.platinum, 0),
        source: isHu
          ? `${mergedGamesList.length} játék`
          : `${mergedGamesList.length} games`,
        trophies: combinedTrophies,
        updatedAt: "",
      };
    }
    return (
      trophiesByGame[selectedGameId] ||
      mergedGamesList.find((x) => x.gameId === selectedGameId) ||
      null
    );
  }, [isAllMode, selectedGameId, trophiesByGame, mergedGamesList, isHu, settings.activeProfileId]);

  const latestTrophyForGame = useMemo(() => {
    if (
      lastUnlockedTrophy &&
      (isAllMode || !activeProgress || lastUnlockedTrophy.gameId === activeProgress.gameId)
    ) {
      return {
        gameTitle: lastUnlockedTrophy.gameTitle,
        trophy: lastUnlockedTrophy.trophy,
        unlocked: lastUnlockedTrophy.totalUnlocked,
        total: lastUnlockedTrophy.totalCount,
      };
    }
    if (!activeProgress) return null;
    const unlockedItems = activeProgress.trophies.filter((x) => x.unlocked);
    if (unlockedItems.length === 0) return null;
    const sorted = [...unlockedItems].sort((a, b) =>
      (b.unlockedAt || "").localeCompare(a.unlockedAt || ""),
    );
    return {
      gameTitle: isAllMode ? sorted[0].source || activeProgress.gameTitle : activeProgress.gameTitle,
      trophy: sorted[0],
      unlocked: activeProgress.unlocked,
      total: activeProgress.total,
    };
  }, [lastUnlockedTrophy, activeProgress, isAllMode]);

  const filteredTrophies = useMemo(() => {
    if (!activeProgress) return [];
    return activeProgress.trophies.filter((item) => {
      if (filter === "unlocked") return item.unlocked;
      if (filter === "locked") return !item.unlocked;
      return true;
    });
  }, [activeProgress, filter]);

  const activeGameTitle = isAllMode
    ? isHu
      ? "Összes trófea"
      : "All Trophies"
    : activeProgress?.gameTitle ||
      games.find((g) => g.id === selectedGameId)?.title ||
      (isHu ? "Trófeák" : "Trophies");

  useConsoleInput(
    95,
    trophyModalOpen,
    useCallback(
      (action) => {
        if (action === "circle" || action === "ps") {
          ps5Audio.playBack();
          closeTrophyModal();
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(modalRef.current, action);
          return true;
        }
        if (action === "cross") {
          activateSpatialFocus(modalRef.current);
          return true;
        }
        return true;
      },
      [closeTrophyModal],
    ),
  );

  return (
    <AnimatePresence>
      {trophyModalOpen && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.22 }}
          onClick={() => closeTrophyModal()}
          className="fixed inset-0 z-[185] flex items-center justify-center p-6 xl:p-10 bg-black/78 backdrop-blur-2xl"
        >
          {inGameOverlayBackdrop && runningGame && (
            <img
              src={inGameOverlayBackdrop}
              alt=""
              className="pointer-events-none fixed inset-0 w-full h-full object-cover opacity-30 blur-2xl scale-105"
            />
          )}

          <motion.div
            ref={modalRef}
            initial={{ opacity: 0, scale: 0.96, y: 18 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 14 }}
            transition={{ duration: 0.24, ease: [0.16, 1, 0.3, 1] }}
            onClick={(e) => e.stopPropagation()}
            className="relative z-10 w-full max-w-5xl max-h-[88vh] rounded-[30px] bg-[#0a1020]/95 border border-white/16 shadow-[0_28px_90px_rgba(0,0,0,0.85)] flex flex-col overflow-hidden"
          >
            {/* Header */}
            <div className="px-7 pt-6 pb-4 border-b border-white/10 flex items-center justify-between gap-4 shrink-0">
              <div className="flex items-center gap-3.5 min-w-0">
                <div className="w-12 h-12 rounded-2xl bg-amber-400/20 border border-amber-300/45 text-amber-200 flex items-center justify-center shrink-0">
                  <Trophy className="w-6 h-6" />
                </div>
                <div className="min-w-0">
                  <p className="text-[11px] uppercase tracking-[0.2em] text-amber-300 font-bold">
                    PrimeStation • {isHu ? "Trófealista" : "Trophy Collection"}
                  </p>
                  <h2 className="text-2xl font-bold text-white truncate">{activeGameTitle}</h2>
                </div>
              </div>

              <div className="flex items-center gap-3 shrink-0">
                {activeProgress && (
                  <div className="px-4 py-1.5 rounded-full bg-white/8 border border-white/12 text-xs font-bold text-white tabular-nums">
                    {activeProgress.unlocked} / {activeProgress.total} (
                    {activeProgress.total > 0
                      ? Math.round((activeProgress.unlocked / activeProgress.total) * 100)
                      : 0}
                    %)
                  </div>
                )}
                <button
                  onClick={() => {
                    ps5Audio.playBack();
                    closeTrophyModal();
                  }}
                  aria-label={isHu ? "Bezárás" : "Close"}
                  className="w-10 h-10 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 text-white flex items-center justify-center transition cursor-pointer"
                >
                  <X className="w-5 h-5" />
                </button>
              </div>
            </div>

            {/* Game Switcher Chips: All Games + Every Ever-Seen Game with Trophies */}
            {mergedGamesList.length > 0 && (
              <div className="px-7 py-2.5 border-b border-white/8 flex items-center gap-2 overflow-x-auto no-scrollbar shrink-0">
                <button
                  onClick={() => {
                    ps5Audio.playTab();
                    setSelectedGameId("__all__");
                  }}
                  className={`px-3.5 py-1.5 rounded-full text-xs font-semibold shrink-0 transition cursor-pointer ${
                    isAllMode
                      ? "bg-amber-300 text-slate-950 font-bold"
                      : "bg-white/8 text-white/75 hover:bg-white/16"
                  }`}
                >
                  🏆 {isHu ? "Összes játék" : "All Games"} (
                  {mergedGamesList.reduce((acc, g) => acc + g.unlocked, 0)}/
                  {mergedGamesList.reduce((acc, g) => acc + g.total, 0)})
                </button>
                {mergedGamesList.map((g) => (
                  <button
                    key={g.gameId}
                    onClick={() => {
                      ps5Audio.playTab();
                      setSelectedGameId(g.gameId);
                    }}
                    className={`px-3.5 py-1.5 rounded-full text-xs font-semibold shrink-0 transition cursor-pointer ${
                      !isAllMode && selectedGameId === g.gameId
                        ? "bg-amber-300 text-slate-950 font-bold"
                        : "bg-white/8 text-white/75 hover:bg-white/16"
                    }`}
                  >
                    {g.gameTitle} ({g.unlocked}/{g.total})
                  </button>
                ))}
              </div>
            )}

            {/* Main Scrollable Content */}
            <div className="flex-1 min-h-0 overflow-y-auto no-scrollbar px-7 py-5 space-y-5">
              {/* LATEST UNLOCKED TROPHY SPOTLIGHT */}
              {latestTrophyForGame && (() => {
                const tm = tierMeta(latestTrophyForGame.trophy.tier, isHu);
                return (
                  <div className={`rounded-3xl p-5 border ${tm.ring} flex items-center gap-4`}>
                    <div
                      className={`w-16 h-16 rounded-2xl border flex items-center justify-center text-3xl shrink-0 ${tm.badge}`}
                    >
                      {tm.icon}
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full bg-amber-400/20 border border-amber-300/45 text-[10px] font-extrabold uppercase tracking-wider text-amber-200">
                          <Sparkles className="w-3 h-3" />
                          <span>
                            {isHu ? "Legutóbb megszerzett trófea" : "Latest Unlocked Trophy"}
                          </span>
                        </span>
                        <span className={`px-2 py-0.5 rounded-full border text-[10px] font-bold ${tm.badge}`}>
                          {tm.label}
                        </span>
                        {latestTrophyForGame.trophy.unlockedAt && (
                          <span className="text-[11px] text-white/55">
                            {new Date(latestTrophyForGame.trophy.unlockedAt).toLocaleString()}
                          </span>
                        )}
                      </div>
                      <h3 className="text-xl font-bold text-white mt-1.5 truncate">
                        {latestTrophyForGame.trophy.title}
                      </h3>
                      {latestTrophyForGame.trophy.description && (
                        <p className="text-xs text-white/75 mt-1 leading-relaxed">
                          {latestTrophyForGame.trophy.description}
                        </p>
                      )}
                    </div>
                  </div>
                );
              })()}

              {/* Tier Breakdown + Filter Row */}
              {activeProgress && (
                <div className="flex items-center justify-between gap-4 flex-wrap">
                  <div className="flex items-center gap-3 text-xs font-bold tabular-nums">
                    <span className="px-3 py-1.5 rounded-xl bg-sky-500/15 border border-sky-400/30 text-sky-200">
                      💎 {activeProgress.platinum}
                    </span>
                    <span className="px-3 py-1.5 rounded-xl bg-amber-500/15 border border-amber-400/30 text-amber-200">
                      🥇 {activeProgress.gold}
                    </span>
                    <span className="px-3 py-1.5 rounded-xl bg-slate-400/15 border border-slate-300/30 text-slate-100">
                      🥈 {activeProgress.silver}
                    </span>
                    <span className="px-3 py-1.5 rounded-xl bg-orange-500/15 border border-orange-400/30 text-orange-200">
                      🥉 {activeProgress.bronze}
                    </span>
                  </div>

                  <div className="flex items-center gap-2">
                    {(
                      [
                        { id: "all", hu: "Összes", en: "All" },
                        { id: "unlocked", hu: "Megszerzett", en: "Unlocked" },
                        { id: "locked", hu: "Zárolt", en: "Locked" },
                      ] as const
                    ).map((f) => (
                      <button
                        key={f.id}
                        data-default-focus={f.id === "all" ? "true" : undefined}
                        onClick={() => {
                          ps5Audio.playTab();
                          setFilter(f.id);
                        }}
                        className={`px-4 py-1.5 rounded-full text-xs font-bold transition cursor-pointer ${
                          filter === f.id
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/75 hover:bg-white/20"
                        }`}
                      >
                        {isHu ? f.hu : f.en}
                      </button>
                    ))}
                  </div>
                </div>
              )}

              {/* Trophy Items List */}
              {!activeProgress || filteredTrophies.length === 0 ? (
                <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-10 text-center space-y-2">
                  <Trophy className="w-10 h-10 text-amber-300/45 mx-auto" />
                  <p className="text-sm font-semibold text-white">
                    {isAllMode
                      ? isHu
                        ? "Még nincs beolvasott trófea egyetlen játékhoz sem."
                        : "No local trophy data recorded for any game yet."
                      : isHu
                        ? "Ehhez a játékhoz még nincs beolvasott trófea adat."
                        : "No local trophy data found for this game yet."}
                  </p>
                  <p className="text-xs text-white/55 max-w-md mx-auto">
                    {isHu
                      ? "A helyi trófearendszer a játékok helyi achievement fájljait olvassa be — a támogatás játékonként eltérhet."
                      : "Local trophies are read from standard local achievement files — availability depends on the game."}
                  </p>
                </div>
              ) : (
                <div className="grid grid-cols-1 md:grid-cols-2 gap-3 pb-2">
                  {filteredTrophies.map((item) => {
                    const tm = tierMeta(item.tier, isHu);
                    return (
                      <button
                        key={item.id}
                        onClick={() => ps5Audio.playMove()}
                        className={`text-left rounded-2xl p-4 border transition flex items-start gap-3.5 cursor-pointer ${
                          item.unlocked
                            ? "bg-white/[0.06] border-white/15 hover:border-amber-300/60"
                            : "bg-black/30 border-white/8 opacity-65 hover:opacity-90"
                        }`}
                      >
                        <div
                          className={`w-11 h-11 rounded-xl border flex items-center justify-center text-xl shrink-0 ${
                            item.unlocked
                              ? tm.badge
                              : "bg-white/6 border-white/12 text-white/40"
                          }`}
                        >
                          {item.unlocked ? tm.icon : <Lock className="w-4 h-4" />}
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center justify-between gap-2">
                            <p className="text-sm font-bold text-white truncate">{item.title}</p>
                            {item.unlocked && (
                              <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
                            )}
                          </div>
                          {item.description && (
                            <p className="text-xs text-white/65 mt-0.5 line-clamp-2">
                              {item.description}
                            </p>
                          )}
                          <div className="flex items-center gap-2 mt-1.5 text-[10px] text-white/45 flex-wrap">
                            {isAllMode && item.source && (
                              <span className="px-2 py-0.5 rounded-full bg-white/10 text-amber-200/90 font-semibold truncate max-w-[180px]">
                                {item.source}
                              </span>
                            )}
                            <span className="uppercase font-bold">{tm.label}</span>
                            {item.unlockedAt && (
                              <span>• {new Date(item.unlockedAt).toLocaleDateString()}</span>
                            )}
                          </div>
                        </div>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>

            {/* Footer Hints */}
            <div className="px-7 py-3 border-t border-white/10 bg-black/30 flex items-center justify-between text-xs text-white/60 shrink-0">
              <div className="flex items-center gap-4">
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="dpad" />
                  <span>{isHu ? "Görgetés / Szűrés" : "Browse / Filter"}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="circle" />
                  <span>
                    {runningGame
                      ? isHu
                        ? "Vissza a játékba"
                        : "Return to Game"
                      : isHu
                        ? "Bezárás"
                        : "Close"}
                  </span>
                </span>
              </div>
              {activeProgress && (
                <span className="text-[11px] font-mono uppercase text-white/40">
                  {activeProgress.source}
                </span>
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
