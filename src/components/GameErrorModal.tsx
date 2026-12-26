import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertOctagon,
  CheckCircle2,
  FolderOpen,
  Gamepad2,
  Loader2,
  Play,
  Power,
  ShieldAlert,
  Sparkles,
  Wrench,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusPreferredIn,
  moveSpatialFocus,
  resetSpatialMemory,
} from "../input/spatialNav";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { GameRepairAction } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

/**
 * Embedded PlayStation-Style Game Error & 1-Click Auto-Repair Modal:
 * - Replaces ugly floating Windows `#32770` System Error / missing-DLL / Crash dialogs
 *   directly inside PrimeStation's full-screen 4K console UI!
 * - 100% controller-navigable (D-Pad / Left Stick + Cross/A).
 * - Runs intelligent 1-click official fixes (AMD AGS SDK, VC++ 2015–2022, DirectX, .NET,
 *   OpenAL, PhysX, local DLL copy, bundled _CommonRedist, Defender exclusions) and lets
 *   the user click the native dialog button (OK), relaunch, or cleanly terminate the game
 *   along with EVERY subprocess and Windows error popup!
 */
export const GameErrorModal: React.FC = () => {
  const dialogs = usePrimeStore((s) => s.gameErrorDialogs);
  const dismissLocal = usePrimeStore((s) => s.dismissGameErrorDialog);
  const clearAllDialogs = usePrimeStore((s) => s.clearGameErrorDialogs);
  const games = usePrimeStore((s) => s.games);
  const settings = usePrimeStore((s) => s.settings);
  const stopRunningGame = usePrimeStore((s) => s.stopRunningGame);
  const launchGame = usePrimeStore((s) => s.launchGame);
  const openSettingsCategory = usePrimeStore((s) => s.openSettingsCategory);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const activeDialog = dialogs[0] ?? null;
  const isHu = settings.language === "hu";
  const t = getTranslations(settings.language);
  const containerRef = useRef<HTMLDivElement | null>(null);

  const [repairingId, setRepairingId] = useState<string | null>(null);
  const [repairFeedback, setRepairFeedback] = useState<{
    ok: boolean;
    text: string;
    canRetry: boolean;
  } | null>(null);

  const matchedGame = activeDialog
    ? games.find((g) => g.id === activeDialog.gameId) ?? null
    : null;
  const coverUrl = resolveAssetUrl(matchedGame?.coverPath) || resolveAssetUrl(matchedGame?.heroPath);

  useEffect(() => {
    setRepairingId(null);
    setRepairFeedback(null);
    if (activeDialog) {
      ps5Audio.playError();
      const id = window.setTimeout(() => {
        resetSpatialMemory(containerRef.current);
        focusPreferredIn(containerRef.current);
      }, 60);
      return () => window.clearTimeout(id);
    } else {
      clearSpatialFocus(containerRef.current);
    }
  }, [activeDialog?.id]);

  // Refocus the Retry button smoothly after an automated repair succeeds!
  useEffect(() => {
    if (repairFeedback?.ok && repairFeedback.canRetry) {
      const id = window.setTimeout(() => {
        resetSpatialMemory(containerRef.current);
        focusPreferredIn(containerRef.current);
      }, 60);
      return () => window.clearTimeout(id);
    }
  }, [repairFeedback]);

  const handleCloseAllAndStop = useCallback(async () => {
    if (repairingId) return;
    ps5Audio.playBack();
    clearAllDialogs();
    await stopRunningGame();
  }, [repairingId, clearAllDialogs, stopRunningGame]);

  const handleRespondNativeButton = useCallback(
    async (ctrlId: number) => {
      if (!activeDialog || repairingId) return;
      ps5Audio.playSelect();
      const hwnd = activeDialog.hwnd;
      dismissLocal(hwnd);
      if (isTauriRuntime()) {
        await api.respondGameErrorDialog(hwnd, ctrlId).catch(() => {});
      }
      // If this was the last error dialog:
      // - During startup ("launching"), cleanly stop the failed launch & all subprocesses.
      // - Mid-game ("running"), seamlessly hand focus right back to the running game!
      const st = usePrimeStore.getState();
      if (st.gameErrorDialogs.length === 0) {
        if (st.runningGame?.phase === "launching") {
          await stopRunningGame();
        } else if (st.runningGame && !st.controlCenterOpen && !st.inGameUiUnlocked) {
          await st.returnToGame();
        }
      }
    },
    [activeDialog, repairingId, dismissLocal, stopRunningGame],
  );

  const handleRetryGame = useCallback(async () => {
    if (!activeDialog || repairingId) return;
    const gid = activeDialog.gameId;
    ps5Audio.playLaunch();
    clearAllDialogs();
    await stopRunningGame();
    window.setTimeout(() => {
      void launchGame(gid);
    }, 350);
  }, [activeDialog, repairingId, clearAllDialogs, stopRunningGame, launchGame]);

  const handleRunRepair = useCallback(
    async (act: GameRepairAction) => {
      if (!activeDialog || repairingId) return;
      ps5Audio.playSelect();

      if (act.kind === "open_drivers") {
        clearAllDialogs();
        await stopRunningGame();
        openSettingsCategory("system");
        return;
      }

      if (!isTauriRuntime()) {
        setRepairFeedback({
          ok: true,
          text: isHu ? "Előnézeti mód — Windows-on automatikusan telepíti." : "Preview mode — auto-installs on Windows.",
          canRetry: true,
        });
        return;
      }

      setRepairingId(act.id);
      setRepairFeedback(null);
      try {
        // First dismiss the hidden Windows error dialog (keeping our modal open!) so any locked EXE/DLL handle releases!
        await api.respondGameErrorDialog(activeDialog.hwnd, 1, true).catch(() => {});
        const res = await api.executeGameRepair(act.kind, act.payload, act.targetPath);
        const msg = isHu ? res.messageHu : res.messageEn;
        setRepairFeedback({
          ok: res.success,
          text: msg,
          canRetry: res.shouldRetryLaunch,
        });
        pushToast({
          title: isHu ? "Automatikus javítás kész!" : "Auto-Repair Complete!",
          subtitle: msg,
          kind: "success",
        });
      } catch (e) {
        const errTxt = String(e);
        setRepairFeedback({
          ok: false,
          text: errTxt,
          canRetry: false,
        });
        pushToast({
          title: isHu ? "Javítás sikertelen" : "Auto-Repair Failed",
          subtitle: errTxt,
          kind: "warning",
        });
      } finally {
        setRepairingId(null);
      }
    },
    [activeDialog, repairingId, isHu, clearAllDialogs, stopRunningGame, openSettingsCategory, pushToast],
  );

  // Priority 98: highest modal priority on top of GameLaunchOverlay & everything else!
  useConsoleInput(
    98,
    Boolean(activeDialog),
    useCallback(
      (action) => {
        if (repairingId) return true;
        if (action === "circle") {
          void handleCloseAllAndStop();
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(containerRef.current, action);
          return true;
        }
        if (action === "cross") {
          activateSpatialFocus(containerRef.current);
          return true;
        }
        return true;
      },
      [repairingId, handleCloseAllAndStop],
    ),
  );

  return (
    <AnimatePresence>
      {activeDialog && (
        <motion.div
          key="ps5-game-error-modal"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[195] bg-black/84 backdrop-blur-2xl flex items-center justify-center p-6 xl:p-10"
        >
          <motion.div
            ref={containerRef}
            initial={{ scale: 0.93, y: 20, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.95, y: 12, opacity: 0 }}
            transition={{ type: "spring", stiffness: 320, damping: 28 }}
            className="w-full max-w-3xl max-h-[90vh] overflow-y-auto no-scrollbar ps5-glass rounded-[30px] border border-rose-400/40 p-6 xl:p-7 shadow-[0_32px_96px_rgba(0,0,0,0.92)] space-y-5"
          >
            {/* Header with Game Cover + Embedded Windows System Error Badge */}
            <div className="flex items-start gap-4">
              <div className="w-16 h-20 rounded-2xl overflow-hidden bg-rose-500/15 border border-white/15 flex items-center justify-center shrink-0 shadow-lg">
                {coverUrl ? (
                  <img
                    src={coverUrl}
                    alt={activeDialog.gameTitle}
                    className="w-full h-full object-cover"
                  />
                ) : (
                  <Gamepad2 className="w-7 h-7 text-rose-300" />
                )}
              </div>

              <div className="min-w-0 flex-1 space-y-1.5">
                <div className="flex items-center gap-2 flex-wrap">
                  <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full bg-rose-500/22 border border-rose-400/45 text-rose-200 text-[10px] font-bold uppercase tracking-wider">
                    <AlertOctagon className="w-3 h-3" />
                    <span>{isHu ? "Beágyazott rendszerhiba" : "Embedded System Error"}</span>
                  </span>
                  {activeDialog.diagnosis.missingFile && (
                    <span className="px-2.5 py-0.5 rounded-full bg-amber-500/22 border border-amber-400/45 text-amber-200 text-[11px] font-mono font-bold">
                      {activeDialog.diagnosis.missingFile}
                    </span>
                  )}
                  {activeDialog.diagnosis.errorCode && (
                    <span className="px-2.5 py-0.5 rounded-full bg-amber-500/22 border border-amber-400/45 text-amber-200 text-[11px] font-mono font-bold">
                      {activeDialog.diagnosis.errorCode}
                    </span>
                  )}
                  {dialogs.length > 1 && (
                    <span className="px-2 py-0.5 rounded-full bg-white/10 text-white/70 text-[10px] font-semibold">
                      1 / {dialogs.length}
                    </span>
                  )}
                </div>

                <h2 className="text-xl xl:text-2xl font-semibold text-white truncate">
                  {activeDialog.gameTitle}
                </h2>
                <p className="text-xs font-mono text-rose-200/80 truncate">
                  {activeDialog.dialogTitle}
                </p>
              </div>
            </div>

            {/* Verbatim Intercepted Windows Error Text */}
            <div className="p-4 rounded-2xl bg-black/55 border border-rose-400/25 text-sm text-white/90 font-mono leading-relaxed whitespace-pre-line">
              {activeDialog.message}
            </div>

            {/* Smart Diagnosis + 1-Click Automated Repair Solutions */}
            <div className="p-4 rounded-2xl bg-gradient-to-br from-sky-500/14 via-indigo-500/10 to-black/45 border border-sky-400/30 space-y-3.5">
              <div className="flex items-start gap-2.5">
                <Sparkles className="w-4 h-4 text-sky-300 shrink-0 mt-0.5" />
                <div>
                  <p className="text-xs font-bold uppercase tracking-wider text-sky-300">
                    {isHu
                      ? "PrimeStation Automatikus Diagnózis és Megoldás"
                      : "PrimeStation Smart Diagnosis & Auto-Fix"}
                  </p>
                  <p className="text-sm text-white/88 mt-1 leading-relaxed">
                    {isHu
                      ? activeDialog.diagnosis.summaryHu
                      : activeDialog.diagnosis.summaryEn}
                  </p>
                </div>
              </div>

              {/* Repair Feedback Banner */}
              {repairFeedback && (
                <div
                  className={`p-3.5 rounded-xl border flex items-center gap-2.5 text-xs font-semibold ${
                    repairFeedback.ok
                      ? "bg-emerald-500/18 border-emerald-400/45 text-emerald-100"
                      : "bg-rose-500/18 border-rose-400/45 text-rose-100"
                  }`}
                >
                  {repairFeedback.ok ? (
                    <CheckCircle2 className="w-4 h-4 text-emerald-300 shrink-0" />
                  ) : (
                    <ShieldAlert className="w-4 h-4 text-rose-300 shrink-0" />
                  )}
                  <span>{repairFeedback.text}</span>
                </div>
              )}

              {/* 1-Click Repair Action Cards */}
              {activeDialog.diagnosis.actions.length > 0 && (
                <div className="space-y-2">
                  {activeDialog.diagnosis.actions.map((act, idx) => {
                    const isBusy = repairingId === act.id;
                    const isRec = act.recommended && !repairFeedback?.canRetry;
                    return (
                      <button
                        key={act.id}
                        data-default-focus={isRec && idx === 0 ? "true" : undefined}
                        disabled={Boolean(repairingId)}
                        onClick={() => void handleRunRepair(act)}
                        className={`w-full p-3.5 rounded-2xl border text-left flex items-center justify-between gap-3 transition cursor-pointer disabled:opacity-55 ${
                          act.recommended
                            ? "bg-sky-500/22 hover:bg-sky-500/35 border-sky-400/50 text-white"
                            : "bg-white/[0.06] hover:bg-white/[0.14] border-white/12 text-white/90"
                        }`}
                      >
                        <div className="flex items-start gap-3 min-w-0">
                          <div className="w-9 h-9 rounded-xl bg-black/35 border border-white/15 flex items-center justify-center shrink-0">
                            {isBusy ? (
                              <Loader2 className="w-4 h-4 text-sky-300 animate-spin" />
                            ) : act.kind === "reveal_folder" ? (
                              <FolderOpen className="w-4 h-4 text-sky-300" />
                            ) : (
                              <Wrench className="w-4 h-4 text-emerald-300" />
                            )}
                          </div>
                          <div className="min-w-0">
                            <p className="text-sm font-semibold text-white leading-snug">
                              {isBusy
                                ? isHu
                                  ? "Telepítés és javítás folyamatban..."
                                  : "Downloading & repairing..."
                                : isHu
                                  ? act.labelHu
                                  : act.labelEn}
                            </p>
                            <p className="text-[11px] text-white/60 mt-0.5 leading-snug">
                              {isHu ? act.descHu : act.descEn}
                            </p>
                          </div>
                        </div>
                        {act.recommended && !isBusy && (
                          <span className="px-2.5 py-1 rounded-full bg-emerald-400 text-slate-950 text-[10px] font-extrabold uppercase shrink-0">
                            {isHu ? "Ajánlott" : "Auto-Fix"}
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>

            {/* Mirrored Native Windows Dialog Buttons + Retry + Full Process-Tree Termination */}
            <div
              data-spatial-row="true"
              className="flex items-center justify-between gap-2.5 flex-wrap pt-1"
            >
              <div className="flex items-center gap-2 flex-wrap">
                {activeDialog.buttons.map((btn) => (
                  <button
                    key={`${btn.ctrlId}-${btn.label}`}
                    disabled={Boolean(repairingId)}
                    onClick={() => void handleRespondNativeButton(btn.ctrlId)}
                    className="h-11 px-5 rounded-2xl bg-white/12 hover:bg-white hover:text-slate-950 border border-white/18 text-white text-sm font-semibold transition cursor-pointer disabled:opacity-50"
                  >
                    {btn.label}
                  </button>
                ))}
              </div>

              <div className="flex items-center gap-2.5 flex-wrap">
                <button
                  data-default-focus={repairFeedback?.canRetry ? "true" : undefined}
                  disabled={Boolean(repairingId)}
                  onClick={() => void handleRetryGame()}
                  className={`h-11 px-5 rounded-2xl text-sm font-semibold flex items-center gap-2 transition cursor-pointer disabled:opacity-50 ${
                    repairFeedback?.canRetry
                      ? "bg-emerald-400 hover:bg-emerald-300 text-slate-950 font-bold"
                      : "bg-sky-500/25 hover:bg-sky-500 border border-sky-400/45 text-white"
                  }`}
                >
                  <Play className="w-4 h-4 fill-current" />
                  <span>{isHu ? "Játék újraindítása" : "Retry Launch"}</span>
                </button>

                <button
                  disabled={Boolean(repairingId)}
                  onClick={() => void handleCloseAllAndStop()}
                  className="h-11 px-5 rounded-2xl bg-rose-500/22 hover:bg-rose-500 border border-rose-400/45 text-rose-100 hover:text-white text-sm font-semibold flex items-center gap-2 transition cursor-pointer disabled:opacity-50"
                >
                  <Power className="w-4 h-4" />
                  <span>
                    {isHu ? "Bezárás (összes folyamat)" : "Close App & Subprocesses"}
                  </span>
                </button>
              </div>
            </div>

            <div className="flex items-center justify-center gap-5 text-[11px] text-white/50 pt-1 border-t border-white/10">
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="dpad" />
                <span>{isHu ? "Navigáció" : "Navigate"}</span>
              </span>
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="cross" />
                <span>{t.hints.select}</span>
              </span>
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="circle" />
                <span>{isHu ? "Bezárás" : "Close All"}</span>
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
