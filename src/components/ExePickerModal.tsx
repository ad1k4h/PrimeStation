import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check, FileCode2, FolderOpen, HelpCircle, Loader2, Sparkles, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { ExeCandidate } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

function formatSize(bytes: number): string {
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
  if (bytes >= 1024 ** 2) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

function fallbackCandidates(paths: string[], current?: string | null): ExeCandidate[] {
  return paths.map((p, idx) => {
    const parts = p.split(/[\\/]/);
    return {
      path: p,
      relativePath: p,
      fileName: parts[parts.length - 1] || p,
      sizeBytes: 0,
      score: 0,
      recommended: idx === 0,
      current: Boolean(current && current.toLowerCase() === p.toLowerCase()),
    };
  });
}

/**
 * "Which file starts the game?" picker.
 * Opens automatically when the scanner found several equally plausible launchers,
 * and manually from the game's Options menu.
 */
export const ExePickerModal: React.FC = () => {
  const exePickerGameId = usePrimeStore((s) => s.exePickerGameId);
  const setExePickerGameId = usePrimeStore((s) => s.setExePickerGameId);
  const snoozeExePicker = usePrimeStore((s) => s.snoozeExePicker);
  const snoozed = usePrimeStore((s) => s.exePickerSnoozed);
  const setGameExecutable = usePrimeStore((s) => s.setGameExecutable);
  const games = usePrimeStore((s) => s.games);
  const settings = usePrimeStore((s) => s.settings);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);

  // Conditions for the automatic prompt
  const bootComplete = usePrimeStore((s) => s.bootComplete);
  const onboardingOpen = usePrimeStore((s) => s.onboardingOpen);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const gameOptionsGameId = usePrimeStore((s) => s.gameOptionsGameId);
  const tileCropGameId = usePrimeStore((s) => s.tileCropGameId);
  const metadataPicker = usePrimeStore((s) => s.metadataPicker);
  const addGameModalOpen = usePrimeStore((s) => s.addGameModalOpen);

  const isHu = settings.language === "hu";
  const game = useMemo(
    () => (exePickerGameId ? games.find((g) => g.id === exePickerGameId) ?? null : null),
    [exePickerGameId, games],
  );

  const [candidates, setCandidates] = useState<ExeCandidate[]>([]);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const rowRefs = useRef<Array<HTMLButtonElement | null>>([]);

  // Auto-open for the first ambiguous game once the UI is idle
  const nextUncertain = useMemo(
    () =>
      games.find(
        (g) => g.exeUncertain && !g.exeConfirmed && !g.hidden && !snoozed.includes(g.id),
      ) ?? null,
    [games, snoozed],
  );
  const uiIdle =
    bootComplete &&
    settings.onboardingCompleted &&
    !onboardingOpen &&
    !runningGame &&
    !isScanning &&
    !gameOptionsGameId &&
    !tileCropGameId &&
    !metadataPicker &&
    !addGameModalOpen &&
    !fileBrowser &&
    !virtualKeyboard;

  useEffect(() => {
    if (exePickerGameId || !uiIdle || !nextUncertain) return;
    const t = window.setTimeout(() => setExePickerGameId(nextUncertain.id), 1400);
    return () => window.clearTimeout(t);
  }, [exePickerGameId, uiIdle, nextUncertain, setExePickerGameId]);

  // Load ranked candidates whenever the picker opens
  useEffect(() => {
    if (!game) {
      setCandidates([]);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setSelectedIdx(0);
    const load = async () => {
      let list: ExeCandidate[] = [];
      try {
        list = isTauriRuntime()
          ? await api.listGameExeCandidates(game.id)
          : fallbackCandidates(game.exeCandidates ?? [], game.executablePath);
      } catch {
        list = fallbackCandidates(game.exeCandidates ?? [], game.executablePath);
      }
      if (cancelled) return;
      setCandidates(list);
      const curIdx = list.findIndex((c) => c.current);
      setSelectedIdx(curIdx >= 0 ? curIdx : 0);
      setLoading(false);
    };
    void load();
    return () => {
      cancelled = true;
    };
  }, [game?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    rowRefs.current[selectedIdx]?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [selectedIdx]);

  const close = useCallback(
    (snooze: boolean) => {
      if (game && snooze) snoozeExePicker(game.id);
      setExePickerGameId(null);
    },
    [game, snoozeExePicker, setExePickerGameId],
  );

  const commit = useCallback(
    async (exePath: string | null) => {
      if (!game || saving) return;
      setSaving(true);
      ps5Audio.playSelect();
      try {
        await setGameExecutable(game.id, exePath);
        const name = exePath ? exePath.split(/[\\/]/).pop() : null;
        pushToast({
          title: isHu ? "Indítófájl beállítva" : "Launcher Set",
          subtitle: name ? `${game.title} • ${name}` : game.title,
          kind: "success",
        });
        setExePickerGameId(null);
      } catch (e) {
        pushToast({
          title: isHu ? "Nem sikerült menteni" : "Could not save",
          subtitle: String(e),
          kind: "warning",
        });
      } finally {
        setSaving(false);
      }
    },
    [game, saving, setGameExecutable, pushToast, isHu, setExePickerGameId],
  );

  const browse = useCallback(() => {
    if (!game) return;
    ps5Audio.playSelect();
    openFileBrowser({
      title: isHu ? "Indítófájl tallózása" : "Browse for Launcher",
      mode: "file",
      extensionFilter: "exe",
      initialPath: game.installDir ?? undefined,
      onSelect: (filePath) => {
        void commit(filePath);
      },
    });
  }, [game, isHu, openFileBrowser, commit]);

  useConsoleInput(
    87,
    Boolean(game) && !fileBrowser && !virtualKeyboard,
    useCallback(
      (action) => {
        if (action === "up") {
          if (candidates.length) {
            ps5Audio.playMove();
            setSelectedIdx((i) => (i - 1 + candidates.length) % candidates.length);
          }
          return true;
        }
        if (action === "down") {
          if (candidates.length) {
            ps5Audio.playMove();
            setSelectedIdx((i) => (i + 1) % candidates.length);
          }
          return true;
        }
        if (action === "cross") {
          const c = candidates[selectedIdx];
          if (c) void commit(c.path);
          return true;
        }
        if (action === "square") {
          browse();
          return true;
        }
        if (action === "triangle") {
          // Keep the current pick and stop asking
          void commit(null);
          return true;
        }
        if (action === "circle") {
          ps5Audio.playBack();
          close(true);
          return true;
        }
        return true;
      },
      [candidates, selectedIdx, commit, browse, close],
    ),
  );

  return (
    <AnimatePresence>
      {game && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => close(true)}
          className="fixed inset-0 z-[138] bg-black/80 backdrop-blur-2xl flex items-center justify-center p-4 sm:p-6"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.95, y: 16 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 12 }}
            transition={{ type: "spring", stiffness: 320, damping: 28 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-3xl max-h-[90vh] flex flex-col rounded-[2rem] border border-white/16 bg-[#070e1f]/95 shadow-[0_32px_90px_rgba(0,0,0,0.88)] p-6 sm:p-8 gap-5"
          >
            {/* Header */}
            <div className="flex items-start justify-between gap-4">
              <div className="flex items-center gap-3 min-w-0">
                <div className="w-11 h-11 rounded-2xl bg-amber-500/20 border border-amber-400/40 flex items-center justify-center text-amber-300 shrink-0">
                  <HelpCircle className="w-5 h-5" />
                </div>
                <div className="min-w-0">
                  <p className="text-xs uppercase tracking-[0.2em] text-amber-300 font-bold">
                    {isHu ? "Melyik fájl indítja a játékot?" : "Which file starts the game?"}
                  </p>
                  <h2 className="text-xl sm:text-2xl font-bold text-white truncate">{game.title}</h2>
                </div>
              </div>
              <button
                onClick={() => close(true)}
                className="w-10 h-10 rounded-full bg-white/10 hover:bg-white/20 text-white flex items-center justify-center cursor-pointer transition shrink-0"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <p className="text-sm text-white/65 leading-relaxed">
              {game.exeUncertain && !game.exeConfirmed
                ? isHu
                  ? "Több indítófájl is szóba jöhet ebben a mappában. Válaszd ki azt, amelyik ténylegesen elindítja a játékot. A választásodat megjegyzem."
                  : "Several executables in this folder could be the launcher. Pick the one that actually starts the game — your choice is remembered."
                : isHu
                  ? "Itt bármikor megváltoztathatod, melyik fájllal induljon a játék."
                  : "Change which executable PrimeStation launches for this game."}
            </p>

            {game.installDir && (
              <p className="text-[11px] font-mono text-white/40 truncate -mt-2">{game.installDir}</p>
            )}

            {/* Candidate list */}
            <div className="flex-1 min-h-0 overflow-y-auto pr-1 space-y-2">
              {loading && (
                <div className="flex items-center gap-2 text-white/60 text-sm py-6 justify-center">
                  <Loader2 className="w-4 h-4 animate-spin" />
                  <span>{isHu ? "Indítófájlok keresése..." : "Looking for executables..."}</span>
                </div>
              )}
              {!loading && candidates.length === 0 && (
                <div className="text-sm text-white/60 py-6 text-center">
                  {isHu
                    ? "Nem találtam futtatható fájlt a mappában. Tallózd ki kézzel."
                    : "No executables found in this folder. Browse for one manually."}
                </div>
              )}
              {!loading &&
                candidates.map((c, idx) => {
                  const active = idx === selectedIdx;
                  return (
                    <button
                      key={c.path}
                      ref={(el) => {
                        rowRefs.current[idx] = el;
                      }}
                      onMouseEnter={() => setSelectedIdx(idx)}
                      onClick={() => void commit(c.path)}
                      className={`w-full text-left rounded-2xl px-4 py-3 border flex items-center gap-3 transition cursor-pointer ${
                        active
                          ? "bg-white text-slate-950 border-white shadow-[0_0_28px_rgba(255,255,255,0.25)] scale-[1.01]"
                          : "bg-white/[0.04] text-white border-white/10 hover:bg-white/[0.08]"
                      }`}
                    >
                      <FileCode2 className={`w-5 h-5 shrink-0 ${active ? "text-sky-600" : "text-sky-300"}`} />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2 flex-wrap">
                          <span className="font-bold text-sm truncate">{c.fileName}</span>
                          {c.recommended && (
                            <span
                              className={`inline-flex items-center gap-1 text-[10px] font-bold uppercase tracking-wider px-2 py-0.5 rounded-full ${
                                active ? "bg-sky-600 text-white" : "bg-sky-500/20 text-sky-200"
                              }`}
                            >
                              <Sparkles className="w-3 h-3" />
                              {isHu ? "Javasolt" : "Suggested"}
                            </span>
                          )}
                          {c.current && (
                            <span
                              className={`text-[10px] font-bold uppercase tracking-wider px-2 py-0.5 rounded-full ${
                                active ? "bg-emerald-600 text-white" : "bg-emerald-500/20 text-emerald-200"
                              }`}
                            >
                              {isHu ? "Jelenlegi" : "Current"}
                            </span>
                          )}
                        </div>
                        <p
                          className={`text-[11px] font-mono truncate ${active ? "text-slate-600" : "text-white/45"}`}
                        >
                          {c.relativePath}
                        </p>
                      </div>
                      {c.sizeBytes > 0 && (
                        <span
                          className={`text-xs tabular-nums shrink-0 ${active ? "text-slate-700" : "text-white/55"}`}
                        >
                          {formatSize(c.sizeBytes)}
                        </span>
                      )}
                      {active && <Check className="w-4 h-4 text-slate-950 shrink-0" />}
                    </button>
                  );
                })}
            </div>

            {/* Mouse-friendly actions */}
            <div className="flex items-center gap-2.5 flex-wrap">
              <button
                onClick={browse}
                className="h-10 px-4 rounded-full bg-white/10 hover:bg-white/20 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
              >
                <FolderOpen className="w-3.5 h-3.5" />
                <span>{isHu ? "Tallózás..." : "Browse..."}</span>
              </button>
              <button
                onClick={() => void commit(null)}
                className="h-10 px-4 rounded-full bg-white/10 hover:bg-white/20 text-white text-xs font-semibold cursor-pointer transition"
              >
                {isHu ? "A jelenlegi jó, ne kérdezz újra" : "Current is fine, don't ask again"}
              </button>
            </div>

            {/* Controller hints */}
            <div className="pt-3 border-t border-white/10 flex items-center flex-wrap gap-x-5 gap-y-2 text-[11px] text-white/65">
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="dpad" size="sm" />
                <span>{isHu ? "Választás" : "Select"}</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="cross" size="sm" />
                <span>{isHu ? "Ezzel induljon" : "Use this"}</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="square" size="sm" />
                <span>{isHu ? "Tallózás" : "Browse"}</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="triangle" size="sm" />
                <span>{isHu ? "Jelenlegi megtartása" : "Keep current"}</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="circle" size="sm" />
                <span>{isHu ? "Később" : "Later"}</span>
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
