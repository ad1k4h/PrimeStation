import React from "react";
import { Globe } from "lucide-react";
import appleLogo from "../assets/apple-logo.png";

interface RemoteControllerBadgeProps {
  remoteSource?: string | null;
  compact?: boolean;
  darkLogo?: boolean;
}

export const RemoteControllerBadge: React.FC<RemoteControllerBadgeProps> = ({
  remoteSource,
  compact = false,
  darkLogo = false,
}) => {
  if (!remoteSource) return null;

  if (remoteSource === "appletv") {
    return (
      <span
        className={`inline-flex items-center gap-1 rounded-full font-bold shrink-0 border ${
          compact
            ? "px-1.5 py-0.5 text-[8px] bg-white/15 border-white/30 text-white"
            : "px-2 py-0.5 text-[10px] bg-white/14 border-white/28 text-white"
        }`}
        title="Apple TV (Moonlight)"
      >
        <img
          src={appleLogo}
          alt="Apple TV"
          className={`${compact ? "w-2.5 h-2.5" : "w-3 h-3"} object-contain shrink-0 ${
            darkLogo ? "" : "brightness-0 invert"
          }`}
        />
        <span>Apple TV</span>
      </span>
    );
  }

  if (remoteSource === "web") {
    return (
      <span
        className={`inline-flex items-center gap-1 rounded-full font-bold shrink-0 border ${
          compact
            ? "px-1.5 py-0.5 text-[8px] bg-cyan-500/20 border-cyan-400/40 text-cyan-200"
            : "px-2 py-0.5 text-[10px] bg-cyan-500/18 border-cyan-400/40 text-cyan-200"
        }`}
        title="Web Companion"
      >
        <Globe className={`${compact ? "w-2.5 h-2.5" : "w-3 h-3"} shrink-0`} />
        <span>Web</span>
      </span>
    );
  }

  return (
    <span
      className={`inline-flex items-center gap-1 rounded-full font-bold shrink-0 border ${
        compact
          ? "px-1.5 py-0.5 text-[8px] bg-violet-500/20 border-violet-400/40 text-violet-200"
          : "px-2 py-0.5 text-[10px] bg-violet-500/18 border-violet-400/40 text-violet-200"
      }`}
    >
      <span>{remoteSource}</span>
    </span>
  );
};
