import React from "react";
import { motion } from "framer-motion";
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

export interface PrimeToastCardProps {
  id: string | number;
  title: string;
  subtitle?: string;
  kind:
    | "info"
    | "success"
    | "warning"
    | "download"
    | "controller"
    | "trophy"
    | "screenshot"
    | "replay"
    | string;
  tier?: string | null;
  showGuideHint?: boolean;
  glyphFamily?: "playstation" | "xbox" | string;
  language?: "hu" | "en" | string;
  durationSec?: number;
  tagOverride?: string;
}

/**
 * THE SINGLE UNIFIED PRIMESTATION TOAST COMPONENT:
 * Used identically inside PrimeStation's main UI (`ToastContainer`) AND directly over fullscreen
 * games (`ToastOsdWindow`). Zero outer shadow, crisp rounded frosted-glass pill, left glowing bar,
 * rounded icon badge, right "Értesítés" / "Notification" label, and smooth bottom countdown rail.
 */
export const PrimeToastCard: React.FC<PrimeToastCardProps> = ({
  id,
  title,
  subtitle,
  kind,
  tier,
  showGuideHint = false,
  glyphFamily = "playstation",
  language = "hu",
  durationSec = 4.0,
  tagOverride,
}) => {
  const isHu = language === "hu";
  const isXbox = glyphFamily === "xbox";

  const Icon =
    kind === "trophy"
      ? Trophy
      : kind === "screenshot"
        ? Camera
        : kind === "replay"
          ? Film
          : kind === "success"
            ? CheckCircle2
            : kind === "warning"
              ? AlertTriangle
              : kind === "download"
                ? Download
                : kind === "controller"
                  ? Gamepad2
                  : Info;

  const styles =
    kind === "trophy"
      ? tier === "platinum"
        ? {
            bar: "from-sky-300 via-indigo-300 to-cyan-200",
            badge: "bg-sky-500/20 text-sky-200 border-sky-400/40",
            tag: isHu ? "TRÓFEA" : "TROPHY",
          }
        : tier === "gold"
          ? {
              bar: "from-amber-300 via-yellow-400 to-orange-400",
              badge: "bg-amber-500/20 text-amber-200 border-amber-400/40",
              tag: isHu ? "TRÓFEA" : "TROPHY",
            }
          : tier === "silver"
            ? {
                bar: "from-slate-200 via-slate-300 to-sky-200",
                badge: "bg-slate-400/20 text-slate-100 border-slate-300/40",
                tag: isHu ? "TRÓFEA" : "TROPHY",
              }
            : {
                bar: "from-amber-400 to-orange-400",
                badge: "bg-amber-500/20 text-amber-200 border-amber-400/40",
                tag: isHu ? "TRÓFEA" : "TROPHY",
              }
      : kind === "screenshot" || kind === "replay" || kind === "success"
        ? {
            bar: "from-emerald-400 to-teal-400",
            badge: "bg-emerald-500/20 text-emerald-300 border-emerald-400/35",
            tag:
              kind === "screenshot"
                ? isHu
                  ? "KÉSZ"
                  : "SAVED"
                : kind === "replay"
                  ? "INSTANT REPLAY"
                  : isHu
                    ? "KÉSZ"
                    : "COMPLETE",
          }
        : kind === "warning"
          ? {
              bar: "from-amber-400 to-orange-500",
              badge: "bg-amber-500/20 text-amber-300 border-amber-400/35",
              tag: isHu ? "FIGYELMEZTETÉS" : "ALERT",
            }
          : kind === "download"
            ? {
                bar: "from-sky-400 to-indigo-400",
                badge: "bg-sky-500/20 text-sky-300 border-sky-400/35",
                tag: "PRIMETORRENT",
              }
            : kind === "controller"
              ? {
                  bar: "from-violet-400 to-sky-400",
                  badge: "bg-violet-500/20 text-violet-200 border-violet-400/35",
                  tag: isHu ? "KONTROLLER" : "CONTROLLER",
                }
              : {
                  bar: "from-sky-400 to-cyan-300",
                  badge: "bg-white/12 text-sky-200 border-white/20",
                  tag: "PRIMESTATION",
                };

  return (
    <motion.div
      key={id}
      initial={{ opacity: 0, x: 420, scale: 0.96 }}
      animate={{ opacity: 1, x: 0, scale: 1 }}
      exit={{ opacity: 0, x: 420, scale: 0.96 }}
      transition={{ duration: 0.34, ease: [0.16, 1, 0.3, 1] }}
      className="ps-toast-anim relative overflow-hidden rounded-[22px] bg-[#0b101d]/95 border border-white/16"
    >
      {/* Left Glowing Console Accent Bar */}
      <div className={`absolute left-0 top-0 bottom-0 w-1.5 bg-gradient-to-b ${styles.bar}`} />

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
                {tagOverride || styles.tag}
              </span>
              <span className="text-[10px] text-white/40 shrink-0">
                {isHu ? "Értesítés" : "Notification"}
              </span>
            </div>
            <p className="text-sm font-semibold text-white truncate mt-0.5">{title}</p>
            {subtitle && <p className="text-xs text-white/65 truncate mt-0.5">{subtitle}</p>}
          </div>
        </div>

        {/* Shimmering PS / Xbox Guide Prompt on Trophy Unlocks */}
        {showGuideHint && (
          <div className="mt-2 pt-2 border-t border-white/10 flex items-center gap-2">
            <motion.span
              animate={{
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
              {isHu ? "Nyomd meg a trófealistához" : "Press to view Trophies"}
            </span>
          </div>
        )}
      </div>

      {/* Smooth auto-dismiss countdown progress rail */}
      <motion.div
        key={`rail-${id}`}
        initial={{ scaleX: 1 }}
        animate={{ scaleX: 0 }}
        transition={{ duration: durationSec, ease: "linear" }}
        style={{ transformOrigin: "left" }}
        className={`h-[2.5px] w-full bg-gradient-to-r ${styles.bar} opacity-80`}
      />
    </motion.div>
  );
};
