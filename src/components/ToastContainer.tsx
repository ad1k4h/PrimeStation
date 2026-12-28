import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Gamepad2 } from "lucide-react";
import { usePrimeStore } from "../store/usePrimeStore";
import { PrimeToastCard } from "./PrimeToastCard";

/**
 * Unified Animated Console Slide-In Notification Toast System:
 * Uses the SINGLE shared `<PrimeToastCard />` so in-menu and in-game notifications look
 * 100% pixel-for-pixel identical with ZERO drop shadow!
 */
export const ToastContainer: React.FC = () => {
  const toasts = usePrimeStore((s) => s.toasts);
  const holdProgress = usePrimeStore((s) => s.holdProgress);
  const lang = usePrimeStore((s) => s.settings.language);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const browserRunning = usePrimeStore((s) => s.browserRunning);

  if (activeScreen === "browser" && browserRunning) {
    return null;
  }

  const activeToast = toasts[0] ?? null;
  const showHold = Boolean(holdProgress?.active);

  return (
    <div className="fixed top-6 right-7 z-[220] pointer-events-none w-[405px] max-w-[92vw]">
      <AnimatePresence mode="wait">
        {showHold && holdProgress ? (
          <motion.div
            key={`hold-${holdProgress.kind}`}
            initial={{ opacity: 0, x: 420, scale: 0.96 }}
            animate={{ opacity: 1, x: 0, scale: 1 }}
            exit={{ opacity: 0, x: 420, scale: 0.96 }}
            transition={{ duration: 0.3, ease: [0.16, 1, 0.3, 1] }}
            className="ps-toast-anim relative overflow-hidden rounded-[22px] bg-[#0b101d]/95 border border-cyan-400/35"
          >
            <div className="absolute left-0 top-0 bottom-0 w-1.5 bg-gradient-to-b from-cyan-400 to-sky-500" />
            <div className="pl-5 pr-4 py-3.5 flex items-center gap-3.5">
              <div className="w-11 h-11 rounded-2xl border bg-cyan-500/20 text-cyan-200 border-cyan-400/40 flex items-center justify-center shrink-0">
                <Gamepad2 className="w-5 h-5" />
              </div>
              <div className="min-w-0 flex-1">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[10px] font-bold tracking-[0.16em] text-cyan-300/80 uppercase">
                    {lang === "hu" ? "KONTROLLER" : "CONTROLLER"}
                  </span>
                  <span className="text-[11px] font-bold text-cyan-200 tabular-nums">
                    {Math.min(100, Math.max(0, holdProgress.percent))}%
                  </span>
                </div>
                <p className="text-sm font-semibold text-white truncate mt-0.5">
                  {holdProgress.title}
                </p>
                {holdProgress.subtitle && (
                  <p className="text-xs text-white/65 truncate mt-0.5">{holdProgress.subtitle}</p>
                )}
              </div>
            </div>
            <div className="h-[3.5px] w-full bg-white/10">
              <div
                className="h-full bg-gradient-to-r from-cyan-400 to-sky-400 transition-all duration-100"
                style={{ width: `${Math.min(100, Math.max(0, holdProgress.percent))}%` }}
              />
            </div>
          </motion.div>
        ) : activeToast ? (
          <PrimeToastCard
            key={activeToast.id}
            id={activeToast.id}
            title={activeToast.title}
            subtitle={activeToast.subtitle}
            kind={activeToast.kind}
            tier={activeToast.tier}
            showGuideHint={activeToast.showGuideHint}
            glyphFamily={inputGlyphs}
            language={lang}
            durationSec={4.1}
          />
        ) : null}
      </AnimatePresence>
    </div>
  );
};
