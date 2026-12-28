import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertTriangle,
  Camera,
  CheckCircle2,
  Download,
  Film,
  Gamepad2,
  Info,
  Trophy,
} from "lucide-react";
import { usePrimeStore } from "../store/usePrimeStore";

/**
 * Unified Animated Console Slide-In Notification Toast System:
 * Strictly displays ONE sleek frosted-glass sliding toast at a time (FIFO queue + dedupe),
 * plus smooth live hold-progress when holding 3s controller shortcuts (Mouse Mode / Takeover),
 * and a shimmering PlayStation / Xbox Guide button hint on Trophy unlocks!
 */
export const ToastContainer: React.FC = () => {
  const toasts = usePrimeStore((s) => s.toasts);
  const holdProgress = usePrimeStore((s) => s.holdProgress);
  const lang = usePrimeStore((s) => s.settings.language);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const browserRunning = usePrimeStore((s) => s.browserRunning);

  // While the native child WebView2 browser sits on top of the viewport, suppress main-window
  // background toasts so they NEVER peek/flicker behind the browser pane!
  if (activeScreen === "browser" && browserRunning) {
    return null;
  }

  const activeToast = toasts[0] ?? null;
  const showHold = Boolean(holdProgress?.active);
  const isXbox = inputGlyphs === "xbox";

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
              toast.kind === "trophy"
                ? Trophy
                : toast.kind === "screenshot"
                  ? Camera
                  : toast.kind === "replay"
                    ? Film
                    : toast.kind === "success"
                      ? CheckCircle2
                      : toast.kind === "warning"
                        ? AlertTriangle
                        : toast.kind === "download"
                          ? Download
                          : toast.kind === "controller"
                            ? Gamepad2
                            : Info;

            const styles =
              toast.kind === "trophy"
                ? toast.tier === "platinum"
                  ? {
                      bar: "from-sky-300 via-indigo-300 to-cyan-200",
                      badge: "bg-sky-400/25 text-sky-200 border-sky-300/50",
                      tag: lang === "hu" ? "TRÓFEA MEGSZEREZVE" : "TROPHY UNLOCKED",
                    }
                  : toast.tier === "gold"
                    ? {
                        bar: "from-amber-300 via-yellow-400 to-orange-400",
                        badge: "bg-amber-400/25 text-amber-200 border-amber-300/50",
                        tag: lang === "hu" ? "TRÓFEA MEGSZEREZVE" : "TROPHY UNLOCKED",
                      }
                    : toast.tier === "silver"
                      ? {
                          bar: "from-slate-200 via-slate-300 to-sky-200",
                          badge: "bg-slate-300/20 text-slate-100 border-slate-200/45",
                          tag: lang === "hu" ? "TRÓFEA MEGSZEREZVE" : "TROPHY UNLOCKED",
                        }
                      : {
                          bar: "from-amber-500 via-orange-400 to-amber-300",
                          badge: "bg-orange-500/20 text-orange-200 border-orange-400/45",
                          tag: lang === "hu" ? "TRÓFEA MEGSZEREZVE" : "TROPHY UNLOCKED",
                        }
                : toast.kind === "screenshot"
                  ? {
                      bar: "from-sky-400 to-cyan-300",
                      badge: "bg-sky-500/22 text-sky-200 border-sky-400/40",
                      tag: lang === "hu" ? "RÖGZÍTÉS" : "CAPTURE",
                    }
                  : toast.kind === "replay"
                    ? {
                        bar: "from-fuchsia-400 to-violet-400",
                        badge: "bg-fuchsia-500/22 text-fuchsia-200 border-fuchsia-400/40",
                        tag: "INSTANT REPLAY",
                      }
                    : toast.kind === "success"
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

                <div className="pl-5 pr-4 py-3.5">
                  <div className="flex items-center gap-3.5">
                    <div
                      className={`w-11 h-11 rounded-2xl border flex items-center justify-center shrink-0 ${styles.badge}`}
                    >
                      <Icon className="w-5 h-5" />
                    </div>

                    <div className="min-w-0 flex-1">
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-[10px] font-bold tracking-[0.16em] text-white/45 uppercase truncate">
                          {styles.tag}
                        </span>
                        <span className="text-[10px] text-white/40 shrink-0">
                          {lang === "hu" ? "Értesítés" : "Notification"}
                        </span>
                      </div>
                      <p className="text-sm font-semibold text-white truncate mt-0.5">
                        {toast.title}
                      </p>
                      {toast.subtitle && (
                        <p className="text-xs text-white/65 truncate mt-0.5">{toast.subtitle}</p>
                      )}
                    </div>
                  </div>

                  {/* Shimmering PS / Xbox Guide Prompt on Trophy Unlocks */}
                  {toast.showGuideHint && (
                    <div className="mt-2 pt-2 border-t border-white/10 flex items-center gap-2">
                      <motion.span
                        animate={{
                          boxShadow: isXbox
                            ? [
                                "0 0 0px rgba(52,211,153,0.0)",
                                "0 0 14px rgba(52,211,153,0.9)",
                                "0 0 4px rgba(52,211,153,0.35)",
                              ]
                            : [
                                "0 0 0px rgba(56,189,248,0.0)",
                                "0 0 14px rgba(56,189,248,0.95)",
                                "0 0 4px rgba(56,189,248,0.35)",
                              ],
                          scale: [1, 1.09, 1],
                        }}
                        transition={{ duration: 1.5, repeat: Infinity, ease: "easeInOut" }}
                        className={`relative overflow-hidden inline-flex items-center justify-center w-6 h-6 rounded-full border shrink-0 ${
                          isXbox
                            ? "bg-emerald-500/25 border-emerald-300/80 text-emerald-200"
                            : "bg-sky-500/25 border-sky-300/80 text-white"
                        }`}
                      >
                        <motion.span
                          animate={{ x: ["-140%", "180%"] }}
                          transition={{
                            duration: 1.6,
                            repeat: Infinity,
                            repeatDelay: 0.5,
                            ease: "easeInOut",
                          }}
                          className="pointer-events-none absolute inset-y-0 w-3 -skew-x-12 bg-gradient-to-r from-transparent via-white/75 to-transparent"
                        />
                        {isXbox ? (
                          <svg
                            viewBox="0 0 16 16"
                            className="w-3.5 h-3.5 relative z-10"
                            fill="none"
                            stroke="currentColor"
                            strokeWidth="1.9"
                            strokeLinecap="round"
                          >
                            <circle cx="8" cy="8" r="6" strokeOpacity="0.7" />
                            <path d="M4.8 4.8C6.6 6.1 9.4 9.5 11.2 11.4M11.2 4.8C9.4 6.1 6.6 9.5 4.8 11.4" />
                          </svg>
                        ) : (
                          <svg
                            viewBox="0 0 16 16"
                            className="w-3.5 h-3.5 relative z-10"
                            fill="none"
                            stroke="currentColor"
                            strokeWidth="1.75"
                            strokeLinecap="round"
                            strokeLinejoin="round"
                          >
                            <path d="M7.5 12.5V3.5L10.8 4.7C11.9 5.1 12.2 6.5 11.2 7.3L7.5 9.2" />
                            <path d="M3 10.6C4.2 11.5 6.2 11.6 7.5 10.9" />
                            <path d="M8.8 10.7C10.4 10.1 12.3 10.2 13.2 11.1" />
                          </svg>
                        )}
                      </motion.span>
                      <span className="text-[11px] font-semibold text-white/85 truncate">
                        {lang === "hu" ? "Nyomd meg a trófealistához" : "Press to view Trophies"}
                      </span>
                    </div>
                  )}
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
