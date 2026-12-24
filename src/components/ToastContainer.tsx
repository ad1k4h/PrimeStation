import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, CheckCircle2, Download, Gamepad2, Info } from "lucide-react";
import { usePrimeStore } from "../store/usePrimeStore";

/**
 * Unified Animated Console Slide-In Notification Toast System:
 * Strictly displays ONE sleek frosted-glass sliding toast at a time (FIFO queue + dedupe),
 * plus smooth live hold-progress when holding 3s controller shortcuts (Mouse Mode / Takeover).
 */
export const ToastContainer: React.FC = () => {
  const toasts = usePrimeStore((s) => s.toasts);
  const holdProgress = usePrimeStore((s) => s.holdProgress);
  const lang = usePrimeStore((s) => s.settings.language);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const browserRunning = usePrimeStore((s) => s.browserRunning);

  // While the native child WebView2 browser sits on top of the viewport, suppress main-window
  // background toasts so they NEVER peek/flicker behind the browser pane!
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
            className="ps-toast-anim relative overflow-hidden rounded-[22px] bg-[#0b101d]/94 backdrop-blur-2xl border border-cyan-400/35 shadow-[0_18px_52px_rgba(0,0,0,0.78)]"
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
          (() => {
            const toast = activeToast;
            const Icon =
              toast.kind === "success"
                ? CheckCircle2
                : toast.kind === "warning"
                  ? AlertTriangle
                  : toast.kind === "download"
                    ? Download
                    : toast.kind === "controller"
                      ? Gamepad2
                      : Info;

            const styles =
              toast.kind === "success"
                ? {
                    bar: "from-emerald-400 to-teal-400",
                    badge: "bg-emerald-500/20 text-emerald-300 border-emerald-400/35",
                    tag: lang === "hu" ? "KÉSZ" : "COMPLETE",
                  }
                : toast.kind === "warning"
                  ? {
                      bar: "from-amber-400 to-orange-500",
                      badge: "bg-amber-500/20 text-amber-300 border-amber-400/35",
                      tag: lang === "hu" ? "FIGYELMEZTETÉS" : "ALERT",
                    }
                  : toast.kind === "download"
                    ? {
                        bar: "from-sky-400 to-indigo-400",
                        badge: "bg-sky-500/20 text-sky-300 border-sky-400/35",
                        tag: "PRIMETORRENT",
                      }
                    : toast.kind === "controller"
                      ? {
                          bar: "from-violet-400 to-sky-400",
                          badge: "bg-violet-500/20 text-violet-200 border-violet-400/35",
                          tag: lang === "hu" ? "KONTROLLER" : "CONTROLLER",
                        }
                      : {
                          bar: "from-sky-400 to-cyan-300",
                          badge: "bg-white/12 text-sky-200 border-white/20",
                          tag: "PRIMESTATION",
                        };

            return (
              <motion.div
                key={toast.id}
                initial={{ opacity: 0, x: 420, scale: 0.96 }}
                animate={{ opacity: 1, x: 0, scale: 1 }}
                exit={{ opacity: 0, x: 420, scale: 0.96 }}
                transition={{ duration: 0.4, ease: [0.16, 1, 0.3, 1] }}
                className="ps-toast-anim relative overflow-hidden rounded-[22px] bg-[#0b101d]/94 backdrop-blur-2xl border border-white/16 shadow-[0_18px_52px_rgba(0,0,0,0.78)]"
              >
                {/* Left Glowing Console Accent Bar */}
                <div
                  className={`absolute left-0 top-0 bottom-0 w-1.5 bg-gradient-to-b ${styles.bar}`}
                />

                <div className="pl-5 pr-4 py-3.5 flex items-center gap-3.5">
                  <div
                    className={`w-11 h-11 rounded-2xl border flex items-center justify-center shrink-0 ${styles.badge}`}
                  >
                    <Icon className="w-5 h-5" />
                  </div>

                  <div className="min-w-0 flex-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[10px] font-bold tracking-[0.16em] text-white/45 uppercase">
                        {styles.tag}
                      </span>
                      <span className="text-[10px] text-white/40">
                        {lang === "hu" ? "Értesítés" : "Notification"}
                      </span>
                    </div>
                    <p className="text-sm font-semibold text-white truncate mt-0.5">{toast.title}</p>
                    {toast.subtitle && (
                      <p className="text-xs text-white/65 truncate mt-0.5">{toast.subtitle}</p>
                    )}
                  </div>
                </div>

                {/* Smooth auto-dismiss countdown progress rail */}
                <motion.div
                  initial={{ scaleX: 1 }}
                  animate={{ scaleX: 0 }}
                  transition={{ duration: 4.1, ease: "linear" }}
                  style={{ transformOrigin: "left" }}
                  className={`h-[2.5px] w-full bg-gradient-to-r ${styles.bar} opacity-75`}
                />
              </motion.div>
            );
          })()
        ) : null}
      </AnimatePresence>
    </div>
  );
};
