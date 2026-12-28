import React from "react";
import { resolveAssetUrl } from "../lib/tauri";

export interface AvatarPreset {
  id: string;
  labelEn: string;
  labelHu: string;
  bg: string;
  ring: string;
  svg: React.ReactNode;
}

/** 16 bespoke console-grade metallic/neon SVG avatar portraits */
export const AVATAR_PRESETS: AvatarPreset[] = [
  {
    id: "av_cyber_visor",
    labelEn: "Cyber Visor",
    labelHu: "Cyber Visor",
    bg: "linear-gradient(135deg, #0ea5e9 0%, #1d4ed8 55%, #020617 100%)",
    ring: "#38bdf8",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <circle cx="32" cy="30" r="17" fill="rgba(255,255,255,0.14)" stroke="#e0f2fe" strokeWidth="2" />
        <path d="M16 28 Q32 22 48 28 L45 36 Q32 39 19 36 Z" fill="#38bdf8" stroke="#fff" strokeWidth="1.8" />
        <path d="M22 31 H42" stroke="#ffffff" strokeWidth="2.2" strokeLinecap="round" />
        <path d="M22 50 C25 43 39 43 42 50" stroke="#7dd3fc" strokeWidth="2.5" fill="none" strokeLinecap="round" />
      </svg>
    ),
  },
  {
    id: "av_neon_wolf",
    labelEn: "Neon Wolf",
    labelHu: "Neon Farkas",
    bg: "linear-gradient(135deg, #6366f1 0%, #312e81 55%, #090d1f 100%)",
    ring: "#818cf8",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M17 16 L25 25 L32 22 L39 25 L47 16 L45 36 L32 50 L19 36 Z" fill="rgba(224,231,255,0.18)" stroke="#e0e7ff" strokeWidth="2" strokeLinejoin="round" />
        <path d="M24 31 L29 33 L24 35 Z M40 31 L35 33 L40 35 Z" fill="#38bdf8" />
        <path d="M29 41 L32 45 L35 41 Z" fill="#fff" />
      </svg>
    ),
  },
  {
    id: "av_samurai",
    labelEn: "Crimson Ronin",
    labelHu: "Vörös Ronin",
    bg: "linear-gradient(135deg, #f43f5e 0%, #881337 58%, #120409 100%)",
    ring: "#fb7185",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M14 26 L32 14 L50 26 L46 31 L32 23 L18 31 Z" fill="#fda4af" />
        <path d="M26 14 L32 21 L38 14" stroke="#fde047" strokeWidth="2.5" fill="none" strokeLinecap="round" />
        <path d="M20 33 H44 L40 47 L32 51 L24 47 Z" fill="rgba(255,255,255,0.14)" stroke="#fff" strokeWidth="2" />
        <path d="M25 38 H39" stroke="#fb7185" strokeWidth="2.5" strokeLinecap="round" />
      </svg>
    ),
  },
  {
    id: "av_dragon",
    labelEn: "Solar Dragon",
    labelHu: "Arany Sárkány",
    bg: "linear-gradient(135deg, #f59e0b 0%, #b45309 55%, #1c0f04 100%)",
    ring: "#fbbf24",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M16 20 L26 24 L32 14 L38 24 L48 20 L42 36 L32 50 L22 36 Z" fill="rgba(254,240,138,0.2)" stroke="#fef08a" strokeWidth="2" strokeLinejoin="round" />
        <path d="M24 31 L29 34 M40 31 L35 34" stroke="#fff" strokeWidth="2.4" strokeLinecap="round" />
        <circle cx="32" cy="39" r="3" fill="#fde047" />
      </svg>
    ),
  },
  {
    id: "av_sakura",
    labelEn: "Sakura Blossom",
    labelHu: "Sakura Szirom",
    bg: "linear-gradient(135deg, #f472b6 0%, #9d174d 58%, #1e0717 100%)",
    ring: "#f9a8d4",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        {[0, 72, 144, 216, 288].map((deg) => (
          <ellipse
            key={deg}
            cx="32"
            cy="20"
            rx="6.5"
            ry="11"
            fill="rgba(253,242,248,0.82)"
            transform={`rotate(${deg} 32 32)`}
          />
        ))}
        <circle cx="32" cy="32" r="5" fill="#fbbf24" stroke="#fff" strokeWidth="1.5" />
      </svg>
    ),
  },
  {
    id: "av_astronaut",
    labelEn: "Void Explorer",
    labelHu: "Űrutazó",
    bg: "linear-gradient(135deg, #06b6d4 0%, #0f172a 65%, #020617 100%)",
    ring: "#22d3ee",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <circle cx="32" cy="30" r="16" fill="#e2e8f0" />
        <ellipse cx="32" cy="30" rx="11.5" ry="9.5" fill="#0f172a" stroke="#38bdf8" strokeWidth="2" />
        <path d="M25 27 Q31 23 38 27" stroke="#7dd3fc" strokeWidth="2" fill="none" strokeLinecap="round" />
        <path d="M18 51 C21 44 43 44 46 51" fill="#cbd5e1" />
      </svg>
    ),
  },
  {
    id: "av_apex_crown",
    labelEn: "Apex Crown",
    labelHu: "Királyi Korona",
    bg: "linear-gradient(135deg, #a855f7 0%, #581c87 58%, #0e041a 100%)",
    ring: "#c084fc",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M14 44 L18 22 L28 32 L32 17 L36 32 L46 22 L50 44 Z" fill="rgba(250,204,21,0.28)" stroke="#fde047" strokeWidth="2.4" strokeLinejoin="round" />
        <rect x="16" y="45" width="32" height="5" rx="2.5" fill="#fde047" />
        <circle cx="32" cy="17" r="2.5" fill="#fff" />
      </svg>
    ),
  },
  {
    id: "av_phantom_fox",
    labelEn: "Phantom Fox",
    labelHu: "Fantom Róka",
    bg: "linear-gradient(135deg, #fb923c 0%, #c2410c 56%, #180904 100%)",
    ring: "#fdba74",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M16 16 L28 24 H36 L48 16 L46 37 L32 50 L18 37 Z" fill="rgba(255,237,213,0.2)" stroke="#ffedd5" strokeWidth="2" strokeLinejoin="round" />
        <path d="M18 37 L32 49 L46 37 L38 35 L32 41 L26 35 Z" fill="rgba(255,255,255,0.85)" />
        <circle cx="26" cy="31" r="2.2" fill="#fff" />
        <circle cx="38" cy="31" r="2.2" fill="#fff" />
      </svg>
    ),
  },
  {
    id: "av_emerald_viper",
    labelEn: "Emerald Viper",
    labelHu: "Smaragd Vipera",
    bg: "linear-gradient(135deg, #10b981 0%, #065f46 58%, #02120d 100%)",
    ring: "#34d399",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M32 13 L48 25 L43 44 L32 52 L21 44 L16 25 Z" fill="rgba(167,243,208,0.16)" stroke="#6ee7b7" strokeWidth="2.2" strokeLinejoin="round" />
        <path d="M23 28 L30 33 L24 34 Z M41 28 L34 33 L40 34 Z" fill="#fef08a" />
        <path d="M32 41 V49 M32 47 L29 51 M32 47 L35 51" stroke="#fb7185" strokeWidth="2" strokeLinecap="round" />
      </svg>
    ),
  },
  {
    id: "av_drift_racer",
    labelEn: "GT Racer",
    labelHu: "GT Versenyző",
    bg: "linear-gradient(135deg, #ef4444 0%, #1e293b 60%, #020617 100%)",
    ring: "#f87171",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M16 34 C16 20 24 14 34 14 C44 14 49 21 49 32 L46 46 H20 Z" fill="rgba(255,255,255,0.16)" stroke="#fff" strokeWidth="2" />
        <path d="M28 24 H48 L46 34 H26 Z" fill="#38bdf8" stroke="#fff" strokeWidth="1.5" />
        <path d="M18 40 H46" stroke="#ef4444" strokeWidth="3" />
      </svg>
    ),
  },
  {
    id: "av_knight",
    labelEn: "Paladin Helm",
    labelHu: "Lovag Sisak",
    bg: "linear-gradient(135deg, #64748b 0%, #1e293b 58%, #020617 100%)",
    ring: "#cbd5e1",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M20 18 L32 12 L44 18 V40 L32 52 L20 40 Z" fill="rgba(226,232,240,0.2)" stroke="#e2e8f0" strokeWidth="2.2" />
        <path d="M24 29 H40 M32 23 V44" stroke="#38bdf8" strokeWidth="2.8" strokeLinecap="round" />
      </svg>
    ),
  },
  {
    id: "av_starlight_cat",
    labelEn: "Starlight Cat",
    labelHu: "Csillag Cica",
    bg: "linear-gradient(135deg, #e879f9 0%, #701a75 58%, #15051b 100%)",
    ring: "#f0abfc",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M18 17 L26 24 H38 L46 17 V38 C46 46 39 50 32 50 C25 50 18 46 18 38 Z" fill="rgba(250,232,255,0.22)" stroke="#fae8ff" strokeWidth="2" strokeLinejoin="round" />
        <circle cx="26" cy="34" r="2.6" fill="#fef08a" />
        <circle cx="38" cy="34" r="2.6" fill="#fef08a" />
        <path d="M29 40 Q32 43 35 40" stroke="#f9a8d4" strokeWidth="2" fill="none" strokeLinecap="round" />
      </svg>
    ),
  },
  {
    id: "av_frost_owl",
    labelEn: "Arctic Owl",
    labelHu: "Jég Bagoly",
    bg: "linear-gradient(135deg, #38bdf8 0%, #0c4a6e 58%, #04121f 100%)",
    ring: "#7dd3fc",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M18 22 C18 15 46 15 46 22 L44 44 L32 51 L20 44 Z" fill="rgba(224,242,254,0.2)" stroke="#e0f2fe" strokeWidth="2" />
        <circle cx="26" cy="30" r="5" fill="#0c4a6e" stroke="#7dd3fc" strokeWidth="2" />
        <circle cx="38" cy="30" r="5" fill="#0c4a6e" stroke="#7dd3fc" strokeWidth="2" />
        <circle cx="26" cy="30" r="2" fill="#fef08a" />
        <circle cx="38" cy="30" r="2" fill="#fef08a" />
        <path d="M30 37 L32 41 L34 37 Z" fill="#fbbf24" />
      </svg>
    ),
  },
  {
    id: "av_volt_bolt",
    labelEn: "Esports Volt",
    labelHu: "Esport Villám",
    bg: "linear-gradient(135deg, #84cc16 0%, #14532d 58%, #041008 100%)",
    ring: "#a3e635",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M36 12 L19 35 H31 L27 52 L45 29 H33 Z" fill="#d9f99d" stroke="#fff" strokeWidth="2" strokeLinejoin="round" />
      </svg>
    ),
  },
  {
    id: "av_phoenix",
    labelEn: "Solar Phoenix",
    labelHu: "Főnix",
    bg: "linear-gradient(135deg, #f97316 0%, #be123c 58%, #1a0409 100%)",
    ring: "#fb923c",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M12 24 C20 20 26 24 32 32 C38 24 44 20 52 24 C48 34 40 40 32 50 C24 40 16 34 12 24 Z" fill="rgba(254,215,170,0.26)" stroke="#fed7aa" strokeWidth="2" strokeLinejoin="round" />
        <path d="M32 14 L36 25 L32 32 L28 25 Z" fill="#fde047" />
      </svg>
    ),
  },
  {
    id: "av_obsidian_panther",
    labelEn: "Obsidian Panther",
    labelHu: "Obszidián Párduc",
    bg: "linear-gradient(135deg, #334155 0%, #0f172a 60%, #000000 100%)",
    ring: "#94a3b8",
    svg: (
      <svg viewBox="0 0 64 64" className="w-full h-full">
        <path d="M17 19 L25 23 H39 L47 19 L46 39 L32 50 L18 39 Z" fill="rgba(148,163,184,0.22)" stroke="#e2e8f0" strokeWidth="2" strokeLinejoin="round" />
        <path d="M23 32 L29 34 M41 32 L35 34" stroke="#38bdf8" strokeWidth="2.8" strokeLinecap="round" />
        <path d="M28 42 H36" stroke="#94a3b8" strokeWidth="2" strokeLinecap="round" />
      </svg>
    ),
  },
];

interface ProfileAvatarProps {
  avatarId?: string | null;
  color?: string;
  customImagePath?: string | null;
  name?: string;
  sizeClass?: string;
  roundedClass?: string;
}

export const ProfileAvatar: React.FC<ProfileAvatarProps> = ({
  avatarId,
  color = "#0070d1",
  customImagePath,
  name = "P",
  sizeClass = "w-10 h-10",
  roundedClass = "rounded-full",
}) => {
  const customUrl = resolveAssetUrl(customImagePath);
  if (customUrl) {
    return (
      <div
        className={`${sizeClass} ${roundedClass} overflow-hidden border border-white/30 shadow-inner shrink-0`}
        style={{ backgroundColor: color }}
      >
        <img src={customUrl} alt={name} className="w-full h-full object-cover" />
      </div>
    );
  }

  const preset = AVATAR_PRESETS.find((p) => p.id === avatarId);
  if (preset) {
    return (
      <div
        className={`${sizeClass} ${roundedClass} relative overflow-hidden border border-white/30 shadow-lg shrink-0 flex items-center justify-center`}
        style={{ background: preset.bg }}
      >
        <div className="w-full h-full p-[10%]">{preset.svg}</div>
        <span className="pointer-events-none absolute inset-0 bg-gradient-to-b from-white/20 via-transparent to-black/25" />
      </div>
    );
  }

  return (
    <div
      className={`${sizeClass} ${roundedClass} relative overflow-hidden border border-white/30 shadow-lg shrink-0 flex items-center justify-center text-white font-bold`}
      style={{
        background: `linear-gradient(135deg, ${color} 0%, #091124 100%)`,
      }}
    >
      <span className="leading-none">{avatarId || name.slice(0, 1).toUpperCase()}</span>
    </div>
  );
};
