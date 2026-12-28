import React, { useCallback, useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Gamepad2, Loader2 } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { PSButtonGlyph } from "./PS5Icons";

/**
 * Fullscreen Console Game Launch Overlay:
 * - Keeps PrimeStation gracefully fullscreen instead of dumping the user to Windows desktop!
 * - Shows "Játék indítása..." / "Launching Game..." with game cover, hero glow, and elapsed timer.
 * - Allows immediate cancellation (Circle ○ or Cancel Launch button) before the game takes over.
 * - Dismisses automatically the instant the game's window pops up ON TOP of PrimeStation!
 */
export const GameLaunchOverlay: React.FC = () => {
  const runningGame = usePrimeStore((s) => s.runningGame);
  const games = usePrimeStore((s) => s.games);
  const settings = usePrimeStore((s) => s.settings);
  const cancelGameLaunch = usePrimeStore((s) => s.cancelGameLaunch);

  const isLaunching = Boolean(runningGame && runningGame.phase === "launching");
  const isClosing = Boolean(runningGame && runningGame.phase === "closing");
  const isVisible = isLaunching || isClosing;
  const game = runningGame ? games.find((g) => g.id === runningGame.gameId) ?? null : null;
  const t = getTranslations(settings.language);
  const isHu = settings.language === "hu";

  const [elapsedSec, setElapsedSec] = useState(0);
  const [cancelling, setCancelling] = useState(false);

  useEffect(() => {
    if (!isVisible) {
      setElapsedSec(0);
      setCancelling(false);
      return;
    }
    const started = Date.now();
    const id = window.setInterval(() => {
      setElapsedSec(Math.floor((Date.now() - started) / 1000));
    }, 500);
    return () => clearInterval(id);
  }, [isVisible, runningGame?.gameId, runningGame?.phase]);

  const handleCancel = useCallback(async () => {
    if (cancelling) return;
    ps5Audio.playBack();
    setCancelling(true);
    try {
      await cancelGameLaunch();
    } finally {
      setCancelling(false);
    }
  }, [cancelling, cancelGameLaunch]);

  // Priority 88: ONLY Cross (X / A) cancels launch or force-closes during closing phase.
  useConsoleInput(
    88,
    isVisible,
    useCallback(
      (action) => {
        if (action === "cross") {
          void handleCancel();
        }
        return true;
      },
      [handleCancel],
    ),
  );

  const heroUrl = resolveAssetUrl(game?.heroPath) || resolveAssetUrl(game?.coverPath);
  const coverUrl = resolveAssetUrl(game?.coverPath);
  const accent = game?.accentColor || "#0070d1";
  const mins = Math.floor(elapsedSec / 60);
  const secs = elapsedSec % 60;
  const timeoutSecs = settings.launchWaitTimeoutSecs ?? 120;
  const limitStr =
    timeoutSecs === 0
      ? "∞"
      : `${Math.floor(timeoutSecs / 60)}:${(timeoutSecs % 60).toString().padStart(2, "0")}`;
  const timerStr = isClosing
    ? `${mins}:${secs.toString().padStart(2, "0")}`
    : `${mins}:${secs.toString().padStart(2, "0")} / ${limitStr}`;

  return (
    <AnimatePresence>
      {isVisible && runningGame && (
        <motion.div
          key="game-launch-overlay"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.25 }}
          className="fixed inset-0 z-[145] bg-[#04070f] flex flex-col items-center justify-center overflow-hidden p-8"
        >
          {/* Subtle atmospheric game hero wash */}
          {heroUrl && (
            <div
              className="absolute inset-0 bg-cover bg-center opacity-28 scale-105 blur-md"
              style={{ backgroundImage: `url("${heroUrl}")` }}
            />
          )}
          <div
            className="absolute inset-0"
            style={{
              background: `radial-gradient(circle at 50% 42%, ${accent}38 0%, rgba(4,7,15,0.86) 58%, rgba(3,5,11,0.98) 100%)`,
            }}
          />

          <motion.div
            initial={{ scale: 0.94, y: 16, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.96, opacity: 0 }}
            transition={{ duration: 0.3, ease: [0.22, 1, 0.36, 1] }}
            className="relative z-10 flex flex-col items-center text-center max-w-xl w-full"
          >
            {/* Cover Art + Animated Console Launch Halo */}
            <div className="relative mb-8">
              <div
                className="absolute -inset-4 rounded-[32px] opacity-60 blur-2xl animate-pulse"
                style={{ backgroundColor: accent }}
              />
              <div className="relative w-44 h-60 rounded-[26px] overflow-hidden border-2 border-white/25 shadow-[0_24px_70px_rgba(0,0,0,0.85)] bg-slate-900/90 flex items-center justify-center">
                {coverUrl ? (
                  <img
                    src={coverUrl}
                    alt={runningGame.title}
                    className="w-full h-full object-cover"
                  />
                ) : (
                  <Gamepad2 className="w-16 h-16 text-sky-300/75" />
                )}
              </div>
            </div>

            {/* Launching / Closing Status Pill */}
            <div className="inline-flex items-center gap-2.5 px-4 py-1.5 rounded-full bg-white/10 border border-white/18 text-sky-200 text-xs font-semibold tracking-[0.14em] uppercase mb-3">
              <Loader2 className="w-3.5 h-3.5 animate-spin text-sky-300" />
              <span>
                {cancelling
                  ? t.launchOverlay.cancelling
                  : isClosing
                    ? isHu
                      ? "Várakozás a program bezárására..."
                      : "Waiting for Game to Close..."
                    : t.launchOverlay.launching}
              </span>
              <span className="font-mono text-white/60 ml-1 tabular-nums">{timerStr}</span>
            </div>

            {/* Game Title */}
            <h1 className="text-4xl md:text-5xl font-semibold tracking-tight text-white drop-shadow-lg">
              {runningGame.title}
            </h1>

            <p className="mt-3 text-sm text-white/65 max-w-md leading-relaxed">
              {isClosing
                ? isHu
                  ? "A háttérfolyamatok leállnak és a mentések szinkronizálódnak — mindjárt visszatér a PrimeStation."
                  : "Finishing background processes & syncing saves — returning to PrimeStation shortly."
                : t.launchOverlay.waitingForWindow}
            </p>

            {/* Sleek Animated Indeterminate Bar */}
            <div className="mt-7 w-72 h-1.5 rounded-full bg-white/12 overflow-hidden">
              <motion.div
                className="h-full w-28 rounded-full"
                style={{
                  background: `linear-gradient(90deg, transparent, ${accent}, #ffffff, ${accent}, transparent)`,
                }}
                animate={{ x: ["-120%", "310%"] }}
                transition={{ duration: 1.45, repeat: Infinity, ease: "easeInOut" }}
              />
            </div>

            {/* Cancel Launch / Force Close Action Button (single controller button glyph!) */}
            <div className="mt-9 flex flex-col items-center">
              <button
                onClick={() => void handleCancel()}
                disabled={cancelling}
                className="ps5-pill-btn ps5-focus-ring h-12 px-7 rounded-full bg-white text-slate-950 hover:bg-rose-500 hover:text-white font-semibold text-sm flex items-center gap-2.5 cursor-pointer disabled:opacity-50 transition"
              >
                <PSButtonGlyph button="cross" />
                <span>
                  {cancelling
                    ? t.launchOverlay.cancelling
                    : isClosing
                      ? isHu
                        ? "Kényszerített bezárás"
                        : "Force Close Now"
                      : t.launchOverlay.cancelLaunch}
                </span>
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
