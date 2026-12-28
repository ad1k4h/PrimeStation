import React, { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, Camera, CheckCircle2, Film, Trophy } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { OsdToastPayload } from "../types";

/**
 * Shimmering PlayStation or Xbox Guide Button Glyph rendered inside Trophy notifications
 * (matching the user's active controller family!).
 */
const ShimmerGuideBadge: React.FC<{ family: string; isHu: boolean }> = ({ family, isHu }) => {
  const isXbox = family === "xbox";
  return (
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
          transition={{ duration: 1.6, repeat: Infinity, repeatDelay: 0.5, ease: "easeInOut" }}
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
        {isHu ? "Nyomd meg a trófealistához" : "Press to view Trophies"}
      </span>
    </div>
  );
};

/**
 * Transparent Topmost Click-Through In-Game Toast OSD Window (`#/toast-osd`).
 * Renders PrimeStation's EXACT frosted-glass animated slide-in notification directly over
 * fullscreen games (Screenshots, Instant Replay, Trophy unlocks).
 */
export const ToastOsdWindow: React.FC = () => {
  const [toast, setToast] = useState<OsdToastPayload | null>(null);

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";

    let hideTimer: number | null = null;
    let lastShownId = 0;
    const schedule = (payload: OsdToastPayload) => {
      if (payload.id <= lastShownId) return;
      lastShownId = payload.id;
      setToast(payload);
      if (hideTimer !== null) window.clearTimeout(hideTimer);
      hideTimer = window.setTimeout(() => {
        setToast(null);
      }, Math.max(2200, payload.durationMs || 3600));
    };

    // Fetch latest queued toast immediately on first mount in case emit raced window init!
    void invoke<OsdToastPayload | null>("get_latest_osd_toast_cmd")
      .then((latest) => {
        if (latest) schedule(latest);
      })
      .catch(() => {});

    let unlisten: (() => void) | null = null;
    void listen<OsdToastPayload>("osd-toast", (ev) => {
      if (ev.payload) schedule(ev.payload);
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (hideTimer !== null) window.clearTimeout(hideTimer);
      if (unlisten) unlisten();
    };
  }, []);

  const isHu = toast?.language === "hu";

  const visual = (() => {
    if (!toast) return null;
    if (toast.kind === "trophy") {
      const tier = toast.tier || "bronze";
      if (tier === "platinum") {
        return {
          Icon: Trophy,
          bar: "from-sky-300 via-indigo-300 to-cyan-200",
          badge: "bg-sky-400/25 text-sky-200 border-sky-300/50",
        };
      }
      if (tier === "gold") {
        return {
          Icon: Trophy,
          bar: "from-amber-300 via-yellow-400 to-orange-400",
          badge: "bg-amber-400/25 text-amber-200 border-amber-300/50",
        };
      }
      if (tier === "silver") {
        return {
          Icon: Trophy,
          bar: "from-slate-200 via-slate-300 to-sky-200",
          badge: "bg-slate-300/20 text-slate-100 border-slate-200/45",
        };
      }
      return {
        Icon: Trophy,
        bar: "from-amber-500 via-orange-400 to-amber-300",
        badge: "bg-orange-500/20 text-orange-200 border-orange-400/45",
      };
    }
    if (toast.kind === "screenshot") {
      return {
        Icon: Camera,
        bar: "from-sky-400 to-cyan-300",
        badge: "bg-sky-500/22 text-sky-200 border-sky-400/40",
      };
    }
    if (toast.kind === "replay") {
      return {
        Icon: Film,
        bar: "from-fuchsia-400 to-violet-400",
        badge: "bg-fuchsia-500/22 text-fuchsia-200 border-fuchsia-400/40",
      };
    }
    if (toast.kind === "warning") {
      return {
        Icon: AlertTriangle,
        bar: "from-amber-400 to-orange-500",
        badge: "bg-amber-500/20 text-amber-300 border-amber-400/35",
      };
    }
    return {
      Icon: CheckCircle2,
      bar: "from-emerald-400 to-teal-400",
      badge: "bg-emerald-500/20 text-emerald-300 border-emerald-400/35",
    };
  })();

  return (
    <div className="w-screen h-screen bg-transparent overflow-hidden p-1.5 pointer-events-none select-none flex items-start justify-end">
      <AnimatePresence mode="wait">
        {toast && visual && (
          <motion.div
            key={toast.id}
            initial={{ opacity: 0, x: 430, scale: 0.96 }}
            animate={{ opacity: 1, x: 0, scale: 1 }}
            exit={{ opacity: 0, x: 430, scale: 0.96 }}
            transition={{ duration: 0.36, ease: [0.16, 1, 0.3, 1] }}
            className="w-full relative overflow-hidden rounded-[22px] bg-[#0b101d]/95 backdrop-blur-2xl border border-white/18"
          >
            {/* Left Glowing Console Accent Bar */}
            <div
              className={`absolute left-0 top-0 bottom-0 w-1.5 bg-gradient-to-b ${visual.bar}`}
            />

            <div className="pl-5 pr-4 py-3.5">
              <div className="flex items-center gap-3.5">
                <div
                  className={`w-11 h-11 rounded-2xl border flex items-center justify-center shrink-0 ${visual.badge}`}
                >
                  <visual.Icon className="w-5 h-5" />
                </div>

                <div className="min-w-0 flex-1">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[10px] font-bold tracking-[0.16em] text-white/50 uppercase truncate">
                      {toast.tag}
                    </span>
                    <span className="text-[10px] text-white/40 shrink-0">PrimeStation</span>
                  </div>
                  <p className="text-sm font-semibold text-white truncate mt-0.5">{toast.title}</p>
                  {toast.subtitle && (
                    <p className="text-xs text-white/68 truncate mt-0.5">{toast.subtitle}</p>
                  )}
                </div>
              </div>

              {toast.showGuideHint && (
                <ShimmerGuideBadge family={toast.glyphFamily} isHu={Boolean(isHu)} />
              )}
            </div>

            {/* Smooth auto-dismiss countdown progress rail */}
            <motion.div
              key={`rail-${toast.id}`}
              initial={{ scaleX: 1 }}
              animate={{ scaleX: 0 }}
              transition={{ duration: (toast.durationMs || 3600) / 1000, ease: "linear" }}
              style={{ transformOrigin: "left" }}
              className={`h-[2.5px] w-full bg-gradient-to-r ${visual.bar} opacity-80`}
            />
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};
