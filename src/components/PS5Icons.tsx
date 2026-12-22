import React from "react";
import type { GameSource } from "../types";

export const PrimeLogo: React.FC<{ className?: string }> = ({ className = "w-7 h-7" }) => (
  <svg viewBox="0 0 80 80" fill="none" className={className}>
    <defs>
      <linearGradient id="psGrad" x1="12" y1="10" x2="68" y2="70" gradientUnits="userSpaceOnUse">
        <stop stopColor="#ffffff" />
        <stop offset="0.55" stopColor="#bae6fd" />
        <stop offset="1" stopColor="#38bdf8" />
      </linearGradient>
    </defs>
    <path
      d="M40 6L70 23V57L40 74L10 57V23L40 6Z"
      stroke="rgba(125, 211, 252, 0.45)"
      strokeWidth="2.4"
    />
    <path
      d="M24 62V19H43.5C52.8 19 58.5 24.4 58.5 32.8C58.5 41.2 52.8 46.6 43.5 46.6H24"
      stroke="url(#psGrad)"
      strokeWidth="6.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
    <path
      d="M41 48L60 62"
      stroke="#38bdf8"
      strokeWidth="6"
      strokeLinecap="round"
    />
  </svg>
);

export const DualSenseIcon: React.FC<{ className?: string }> = ({ className = "w-5 h-5" }) => (
  <svg viewBox="0 0 28 20" fill="none" className={className}>
    <path
      d="M8.5 3.5C5.2 3.5 3.3 6.2 2.4 10.6C1.7 14.1 2.2 17.5 4.4 17.8C6 18 7.4 16.4 8.6 14.3C9.3 13.1 10.2 12.6 11.4 12.6H16.6C17.8 12.6 18.7 13.1 19.4 14.3C20.6 16.4 22 18 23.6 17.8C25.8 17.5 26.3 14.1 25.6 10.6C24.7 6.2 22.8 3.5 19.5 3.5H8.5Z"
      stroke="currentColor"
      strokeWidth="1.65"
      strokeLinejoin="round"
    />
    <path d="M11 3.8H17L16.3 8.2H11.7L11 3.8Z" stroke="currentColor" strokeWidth="1.2" opacity="0.7" />
    <circle cx="20.4" cy="7.5" r="0.9" fill="currentColor" />
    <circle cx="22.1" cy="9.2" r="0.9" fill="currentColor" />
    <circle cx="18.7" cy="9.2" r="0.9" fill="currentColor" />
    <circle cx="20.4" cy="10.9" r="0.9" fill="currentColor" />
    <path d="M7.5 7.3V10.7M5.8 9H9.2" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
  </svg>
);

export type PSButtonType =
  | "cross"
  | "circle"
  | "square"
  | "triangle"
  | "l1"
  | "r1"
  | "l2"
  | "r2"
  | "ps"
  | "options"
  | "dpad";

export const PSButtonGlyph: React.FC<{ button: PSButtonType; size?: "sm" | "md" }> = ({
  button,
  size = "sm",
}) => {
  const circleCls =
    size === "sm"
      ? "w-5 h-5 text-[10px]"
      : "w-6 h-6 text-[11px]";

  if (button === "cross") {
    return (
      <span
        className={`inline-flex items-center justify-center rounded-full bg-white/14 border border-white/25 text-sky-300 font-bold ${circleCls}`}
      >
        <svg viewBox="0 0 16 16" className="w-3 h-3" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
          <path d="M4 4L12 12M12 4L4 12" />
        </svg>
      </span>
    );
  }
  if (button === "circle") {
    return (
      <span
        className={`inline-flex items-center justify-center rounded-full bg-white/14 border border-white/25 text-rose-300 ${circleCls}`}
      >
        <svg viewBox="0 0 16 16" className="w-3 h-3" fill="none" stroke="currentColor" strokeWidth="2.1">
          <circle cx="8" cy="8" r="4.5" />
        </svg>
      </span>
    );
  }
  if (button === "square") {
    return (
      <span
        className={`inline-flex items-center justify-center rounded-full bg-white/14 border border-white/25 text-fuchsia-300 ${circleCls}`}
      >
        <svg viewBox="0 0 16 16" className="w-3 h-3" fill="none" stroke="currentColor" strokeWidth="2.1">
          <rect x="4" y="4" width="8" height="8" rx="1" />
        </svg>
      </span>
    );
  }
  if (button === "triangle") {
    return (
      <span
        className={`inline-flex items-center justify-center rounded-full bg-white/14 border border-white/25 text-emerald-300 ${circleCls}`}
      >
        <svg viewBox="0 0 16 16" className="w-3 h-3" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinejoin="round">
          <path d="M8 3.5L12.6 11.8H3.4L8 3.5Z" />
        </svg>
      </span>
    );
  }

  const pillMap: Record<string, string> = {
    l1: "L1",
    r1: "R1",
    l2: "L2",
    r2: "R2",
    ps: "PS",
    options: "≡",
    dpad: "✛",
  };

  return (
    <span className="inline-flex items-center justify-center px-1.5 h-5 min-w-[24px] rounded-md bg-white/14 border border-white/25 text-[10px] font-semibold tracking-wider text-white/90">
      {pillMap[button] ?? button.toUpperCase()}
    </span>
  );
};

export const SourceBadge: React.FC<{ source: GameSource; compact?: boolean }> = ({
  source,
  compact = false,
}) => {
  const styles: Record<GameSource, { label: string; cls: string }> = {
    steam: { label: "STEAM", cls: "bg-sky-500/20 text-sky-200 border-sky-400/35" },
    epic: { label: "EPIC", cls: "bg-zinc-200/15 text-zinc-100 border-zinc-300/30" },
    gog: { label: "GOG", cls: "bg-purple-500/20 text-purple-200 border-purple-400/35" },
    xbox: { label: "XBOX", cls: "bg-emerald-500/20 text-emerald-200 border-emerald-400/35" },
    ubisoft: { label: "UBISOFT", cls: "bg-blue-500/20 text-blue-200 border-blue-400/35" },
    ea: { label: "EA", cls: "bg-red-500/20 text-red-200 border-red-400/35" },
    standalone: { label: "PC", cls: "bg-white/15 text-white border-white/30" },
  };
  const info = styles[source] ?? styles.standalone;
  return (
    <span
      className={`inline-flex items-center font-semibold tracking-[0.14em] border rounded-md backdrop-blur-md ${info.cls} ${
        compact ? "px-1.5 py-0.5 text-[9px]" : "px-2.5 py-0.5 text-[10px]"
      }`}
    >
      {info.label}
    </span>
  );
};
