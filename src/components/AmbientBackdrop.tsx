import React, { useEffect, useRef } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { controllerBus } from "../input/controllerEngine";
import { getCurrentSeason } from "../lib/greetings";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";

interface AmbientBackdropProps {
  showHero?: boolean;
  dimmed?: boolean;
  paused?: boolean;
  ultraLight?: boolean;
}

export interface WallpaperPresetDef {
  id: string;
  nameEn: string;
  nameHu: string;
  tag?: string;
  liveScene?:
    | "silk"
    | "cyber_rain"
    | "aurora"
    | "sakura_flow"
    | "esports_rgb"
    | "cosmic_warp"
    | "ocean_glow"
    | "ember_forge"
    | "synthwave_sun"
    | "matrix_code"
    | "solar_corona"
    | "glacial_frost"
    | "blood_eclipse"
    | "vapor_dream"
    | "nebula_prism"
    | "starlight_gold";
  accentDefault?: string;
  gradient: string;
  ribbonColors: [string, string, string];
  particleWarm: string;
  particleCool: string;
  preview: string;
}

export const LIVE_WALLPAPER_PRESETS: WallpaperPresetDef[] = [
  {
    id: "live_ps5_silk",
    nameEn: "Liquid Silk 4K (Live)",
    nameHu: "Folyékony Selyem 4K (Mozgó)",
    tag: "Live",
    liveScene: "silk",
    accentDefault: "#38bdf8",
    gradient:
      "radial-gradient(ellipse 92% 72% at 72% 24%, rgba(14,165,233,0.45) 0%, transparent 62%), radial-gradient(ellipse 80% 64% at 18% 82%, rgba(37,99,235,0.48) 0%, transparent 60%), linear-gradient(155deg, #040814 0%, #0a1834 50%, #02050c 100%)",
    ribbonColors: ["rgba(56,189,248,0.16)", "rgba(129,140,248,0.12)", "rgba(224,242,254,0.09)"],
    particleWarm: "224, 242, 254",
    particleCool: "56, 189, 248",
    preview: "linear-gradient(135deg, #0ea5e9 0%, #1d4ed8 50%, #020617 100%)",
  },
  {
    id: "live_cyber_rain",
    nameEn: "Cyberpunk Neon Rain (Live)",
    nameHu: "Cyberpunk Neon Eső (Mozgó)",
    tag: "Live",
    liveScene: "cyber_rain",
    accentDefault: "#ec4899",
    gradient:
      "radial-gradient(ellipse 88% 65% at 76% 20%, rgba(236,72,153,0.42) 0%, transparent 60%), radial-gradient(ellipse 82% 62% at 22% 82%, rgba(6,182,212,0.40) 0%, transparent 60%), linear-gradient(155deg, #090416 0%, #14082c 50%, #03050e 100%)",
    ribbonColors: ["rgba(236,72,153,0.15)", "rgba(34,211,238,0.13)", "rgba(168,85,247,0.11)"],
    particleWarm: "244, 114, 182",
    particleCool: "34, 211, 238",
    preview: "linear-gradient(135deg, #ec4899 0%, #31105f 50%, #06b6d4 100%)",
  },
  {
    id: "live_aurora_4k",
    nameEn: "Northern Aurora 4K (Live)",
    nameHu: "Északi Fény 4K (Mozgó)",
    tag: "Live",
    liveScene: "aurora",
    accentDefault: "#10b981",
    gradient:
      "radial-gradient(ellipse 90% 68% at 68% 18%, rgba(16,185,129,0.42) 0%, transparent 62%), radial-gradient(ellipse 80% 60% at 24% 80%, rgba(56,189,248,0.34) 0%, transparent 62%), linear-gradient(155deg, #020e0e 0%, #071e26 50%, #02060c 100%)",
    ribbonColors: ["rgba(16,185,129,0.18)", "rgba(56,189,248,0.13)", "rgba(167,139,250,0.11)"],
    particleWarm: "110, 231, 183",
    particleCool: "125, 211, 252",
    preview: "linear-gradient(135deg, #10b981 0%, #0e7490 50%, #1e1b4b 100%)",
  },
  {
    id: "live_sakura_pink",
    nameEn: "Sakura Pink Flow (Live)",
    nameHu: "Sakura Pink Szirom (Mozgó)",
    tag: "Live",
    liveScene: "sakura_flow",
    accentDefault: "#f472b6",
    gradient:
      "radial-gradient(ellipse 90% 68% at 76% 20%, rgba(244,114,182,0.48) 0%, transparent 60%), radial-gradient(ellipse 82% 65% at 18% 82%, rgba(192,132,252,0.42) 0%, transparent 60%), linear-gradient(155deg, #190818 0%, #2c1030 50%, #0d0512 100%)",
    ribbonColors: ["rgba(244,114,182,0.17)", "rgba(251,207,232,0.12)", "rgba(192,132,252,0.12)"],
    particleWarm: "251, 207, 232",
    particleCool: "244, 114, 182",
    preview: "linear-gradient(135deg, #f472b6 0%, #a21caf 50%, #1e0a24 100%)",
  },
  {
    id: "live_esports_rgb",
    nameEn: "Esports RGB Matrix (Live)",
    nameHu: "Esport RGB Mátrix (Mozgó)",
    tag: "Live",
    liveScene: "esports_rgb",
    accentDefault: "#22d3ee",
    gradient:
      "radial-gradient(ellipse 86% 64% at 78% 18%, rgba(34,211,238,0.38) 0%, transparent 60%), radial-gradient(ellipse 78% 60% at 18% 82%, rgba(168,85,247,0.40) 0%, transparent 60%), linear-gradient(155deg, #060814 0%, #10142a 50%, #04050c 100%)",
    ribbonColors: ["rgba(34,211,238,0.15)", "rgba(168,85,247,0.14)", "rgba(132,204,22,0.11)"],
    particleWarm: "163, 230, 53",
    particleCool: "34, 211, 238",
    preview: "linear-gradient(135deg, #22d3ee 0%, #7c3aed 50%, #84cc16 100%)",
  },
  {
    id: "live_cosmic_warp",
    nameEn: "Cosmic Warp 4K (Live)",
    nameHu: "Kozmikus Warp 4K (Mozgó)",
    tag: "Live",
    liveScene: "cosmic_warp",
    accentDefault: "#a855f7",
    gradient:
      "radial-gradient(ellipse 88% 70% at 50% 45%, rgba(124,58,237,0.36) 0%, transparent 64%), radial-gradient(ellipse 76% 60% at 22% 78%, rgba(59,130,246,0.32) 0%, transparent 62%), linear-gradient(155deg, #05030e 0%, #110a28 50%, #020308 100%)",
    ribbonColors: ["rgba(167,139,250,0.14)", "rgba(96,165,250,0.12)", "rgba(232,121,249,0.10)"],
    particleWarm: "233, 213, 255",
    particleCool: "147, 197, 253",
    preview: "linear-gradient(135deg, #7c3aed 0%, #1e1b4b 52%, #020617 100%)",
  },
  {
    id: "live_ocean_glow",
    nameEn: "Bioluminescent Ocean (Live)",
    nameHu: "Mélytengeri Fény (Mozgó)",
    tag: "Live",
    liveScene: "ocean_glow",
    accentDefault: "#06b6d4",
    gradient:
      "radial-gradient(ellipse 90% 68% at 72% 18%, rgba(6,182,212,0.44) 0%, transparent 62%), radial-gradient(ellipse 80% 62% at 20% 84%, rgba(29,78,216,0.46) 0%, transparent 60%), linear-gradient(155deg, #020a14 0%, #061c2e 50%, #01050c 100%)",
    ribbonColors: ["rgba(34,211,238,0.16)", "rgba(56,189,248,0.12)", "rgba(59,130,246,0.10)"],
    particleWarm: "165, 243, 252",
    particleCool: "56, 189, 248",
    preview: "linear-gradient(135deg, #06b6d4 0%, #0c4a6e 54%, #020617 100%)",
  },
  {
    id: "live_ember_forge",
    nameEn: "Ember Forge 4K (Live)",
    nameHu: "Parázs Kohó 4K (Mozgó)",
    tag: "Live",
    liveScene: "ember_forge",
    accentDefault: "#f97316",
    gradient:
      "radial-gradient(ellipse 86% 65% at 74% 80%, rgba(249,115,22,0.46) 0%, transparent 58%), radial-gradient(ellipse 75% 60% at 22% 88%, rgba(220,38,38,0.40) 0%, transparent 60%), linear-gradient(155deg, #100503 0%, #220b05 50%, #070303 100%)",
    ribbonColors: ["rgba(251,146,60,0.16)", "rgba(239,68,68,0.12)", "rgba(250,204,21,0.09)"],
    particleWarm: "253, 186, 116",
    particleCool: "251, 113, 133",
    preview: "linear-gradient(135deg, #f97316 0%, #991b1b 54%, #090303 100%)",
  },
  {
    id: "live_synthwave_sun",
    nameEn: "Synthwave Sunset Grid (Live)",
    nameHu: "Synthwave Naplemente (Mozgó)",
    tag: "Live",
    liveScene: "synthwave_sun",
    accentDefault: "#f43f5e",
    gradient:
      "radial-gradient(ellipse 80% 60% at 50% 42%, rgba(244,63,94,0.42) 0%, transparent 62%), radial-gradient(ellipse 85% 58% at 50% 88%, rgba(168,85,247,0.44) 0%, transparent 60%), linear-gradient(180deg, #0b041c 0%, #24083a 52%, #080416 100%)",
    ribbonColors: ["rgba(244,63,94,0.18)", "rgba(251,146,60,0.14)", "rgba(168,85,247,0.14)"],
    particleWarm: "253, 186, 116",
    particleCool: "232, 121, 249",
    preview: "linear-gradient(135deg, #fb923c 0%, #e11d48 46%, #3b0764 100%)",
  },
  {
    id: "live_matrix_code",
    nameEn: "Matrix Digital Rain (Live)",
    nameHu: "Matrix Digitális Eső (Mozgó)",
    tag: "Live",
    liveScene: "matrix_code",
    accentDefault: "#10b981",
    gradient:
      "radial-gradient(ellipse 86% 65% at 50% 25%, rgba(16,185,129,0.28) 0%, transparent 62%), linear-gradient(180deg, #020a05 0%, #05180d 55%, #010603 100%)",
    ribbonColors: ["rgba(16,185,129,0.16)", "rgba(52,211,153,0.11)", "rgba(34,197,94,0.09)"],
    particleWarm: "110, 231, 183",
    particleCool: "16, 185, 129",
    preview: "linear-gradient(135deg, #10b981 0%, #064e3b 52%, #020804 100%)",
  },
  {
    id: "live_solar_corona",
    nameEn: "Solar Flare Corona (Live)",
    nameHu: "Napkitörés Korona (Mozgó)",
    tag: "Live",
    liveScene: "solar_corona",
    accentDefault: "#f59e0b",
    gradient:
      "radial-gradient(ellipse 75% 65% at 72% 32%, rgba(245,158,11,0.45) 0%, transparent 62%), radial-gradient(ellipse 75% 60% at 22% 78%, rgba(234,88,12,0.34) 0%, transparent 60%), linear-gradient(155deg, #100802 0%, #241304 50%, #080402 100%)",
    ribbonColors: ["rgba(251,191,36,0.17)", "rgba(249,115,22,0.13)", "rgba(254,240,138,0.10)"],
    particleWarm: "254, 240, 138",
    particleCool: "251, 146, 60",
    preview: "linear-gradient(135deg, #facc15 0%, #ea580c 52%, #1c0b03 100%)",
  },
  {
    id: "live_glacial_frost",
    nameEn: "Glacial Crystal Frost (Live)",
    nameHu: "Jégkristály Zúzmara (Mozgó)",
    tag: "Live",
    liveScene: "glacial_frost",
    accentDefault: "#38bdf8",
    gradient:
      "radial-gradient(ellipse 90% 68% at 72% 18%, rgba(125,211,252,0.40) 0%, transparent 62%), radial-gradient(ellipse 80% 64% at 22% 84%, rgba(56,189,248,0.34) 0%, transparent 60%), linear-gradient(155deg, #040d18 0%, #0b2238 50%, #030912 100%)",
    ribbonColors: ["rgba(186,230,253,0.16)", "rgba(56,189,248,0.13)", "rgba(224,242,254,0.10)"],
    particleWarm: "240, 249, 255",
    particleCool: "125, 211, 252",
    preview: "linear-gradient(135deg, #bae6fd 0%, #0284c7 52%, #082f49 100%)",
  },
  {
    id: "live_blood_eclipse",
    nameEn: "Crimson Eclipse (Live)",
    nameHu: "Vörös Napfogyatkozás (Mozgó)",
    tag: "Live",
    liveScene: "blood_eclipse",
    accentDefault: "#e11d48",
    gradient:
      "radial-gradient(ellipse 75% 65% at 50% 42%, rgba(225,29,72,0.40) 0%, transparent 62%), linear-gradient(155deg, #0c0206 0%, #1f060e 52%, #050103 100%)",
    ribbonColors: ["rgba(244,63,94,0.18)", "rgba(190,18,60,0.13)", "rgba(251,113,133,0.10)"],
    particleWarm: "253, 164, 175",
    particleCool: "225, 29, 72",
    preview: "linear-gradient(135deg, #f43f5e 0%, #881337 52%, #090205 100%)",
  },
  {
    id: "live_vapor_dream",
    nameEn: "Vaporwave Dream Orbs (Live)",
    nameHu: "Vaporwave Pasztell Gömbök (Mozgó)",
    tag: "Live",
    liveScene: "vapor_dream",
    accentDefault: "#e879f9",
    gradient:
      "radial-gradient(ellipse 88% 66% at 74% 22%, rgba(232,121,249,0.42) 0%, transparent 60%), radial-gradient(ellipse 82% 62% at 22% 80%, rgba(56,189,248,0.40) 0%, transparent 60%), linear-gradient(155deg, #120822 0%, #241042 50%, #080d1e 100%)",
    ribbonColors: ["rgba(232,121,249,0.16)", "rgba(56,189,248,0.14)", "rgba(249,168,212,0.12)"],
    particleWarm: "245, 208, 254",
    particleCool: "125, 211, 252",
    preview: "linear-gradient(135deg, #f0abfc 0%, #8b5cf6 48%, #0ea5e9 100%)",
  },
  {
    id: "live_nebula_prism",
    nameEn: "Prismatic Deep Nebula (Live)",
    nameHu: "Prizma Ködfelhő 4K (Mozgó)",
    tag: "Live",
    liveScene: "nebula_prism",
    accentDefault: "#8b5cf6",
    gradient:
      "radial-gradient(ellipse 85% 65% at 68% 26%, rgba(139,92,246,0.44) 0%, transparent 62%), radial-gradient(ellipse 80% 62% at 28% 76%, rgba(14,165,233,0.38) 0%, transparent 60%), linear-gradient(155deg, #060412 0%, #130b2c 50%, #030612 100%)",
    ribbonColors: ["rgba(167,139,250,0.16)", "rgba(56,189,248,0.13)", "rgba(244,114,182,0.11)"],
    particleWarm: "221, 214, 254",
    particleCool: "125, 211, 252",
    preview: "linear-gradient(135deg, #8b5cf6 0%, #0ea5e9 52%, #ec4899 100%)",
  },
  {
    id: "live_starlight_gold",
    nameEn: "Luxury Gold Starlight (Live)",
    nameHu: "Arany Csillagpor 4K (Mozgó)",
    tag: "Live",
    liveScene: "starlight_gold",
    accentDefault: "#fbbf24",
    gradient:
      "radial-gradient(ellipse 88% 68% at 72% 22%, rgba(251,191,36,0.40) 0%, transparent 62%), radial-gradient(ellipse 78% 62% at 22% 84%, rgba(161,98,7,0.40) 0%, transparent 60%), linear-gradient(155deg, #0c0904 0%, #1e1608 50%, #060402 100%)",
    ribbonColors: ["rgba(251,191,36,0.16)", "rgba(254,240,138,0.11)", "rgba(217,119,6,0.10)"],
    particleWarm: "254, 240, 138",
    particleCool: "251, 191, 36",
    preview: "linear-gradient(135deg, #fde047 0%, #b45309 54%, #120c04 100%)",
  },
];

export const WALLPAPER_PRESETS: WallpaperPresetDef[] = [
  {
    id: "ps5_cobalt",
    nameEn: "Prime Classic Cobalt",
    nameHu: "Prime Klasszikus Kobalt",
    accentDefault: "#0070d1",
    gradient:
      "radial-gradient(ellipse 92% 72% at 74% 24%, rgba(0,112,209,0.42) 0%, transparent 62%), radial-gradient(ellipse 80% 62% at 18% 82%, rgba(30,58,138,0.46) 0%, transparent 60%), linear-gradient(155deg, #050914 0%, #0c162d 46%, #03050c 100%)",
    ribbonColors: ["rgba(56,189,248,0.08)", "rgba(255,220,165,0.05)", "rgba(125,211,252,0.06)"],
    particleWarm: "255, 228, 184",
    particleCool: "154, 214, 255",
    preview: "linear-gradient(135deg, #0070d1 0%, #0b1530 65%, #040712 100%)",
  },
  {
    id: "ps5_gold",
    nameEn: "Prime Heritage Gold",
    nameHu: "Prime Arany Kiadás",
    accentDefault: "#f59e0b",
    gradient:
      "radial-gradient(ellipse 88% 68% at 75% 22%, rgba(245,180,65,0.36) 0%, transparent 62%), radial-gradient(ellipse 75% 60% at 18% 82%, rgba(120,75,22,0.38) 0%, transparent 60%), linear-gradient(155deg, #0b0906 0%, #1a140b 48%, #060504 100%)",
    ribbonColors: ["rgba(251,191,36,0.085)", "rgba(255,240,200,0.05)", "rgba(217,119,6,0.06)"],
    particleWarm: "255, 224, 140",
    particleCool: "255, 244, 214",
    preview: "linear-gradient(135deg, #d97706 0%, #261a0a 65%, #090705 100%)",
  },
  {
    id: "sakura_rose",
    nameEn: "🌸 Sakura Rose Blossom",
    nameHu: "🌸 Sakura Rózsaszirom",
    tag: "Girly",
    accentDefault: "#f472b6",
    gradient:
      "radial-gradient(ellipse 90% 68% at 76% 20%, rgba(244,114,182,0.44) 0%, transparent 60%), radial-gradient(ellipse 82% 65% at 18% 82%, rgba(192,132,252,0.38) 0%, transparent 60%), linear-gradient(155deg, #160916 0%, #28102b 48%, #0e0612 100%)",
    ribbonColors: ["rgba(244,114,182,0.10)", "rgba(251,207,232,0.07)", "rgba(192,132,252,0.07)"],
    particleWarm: "251, 207, 232",
    particleCool: "244, 114, 182",
    preview: "linear-gradient(135deg, #f472b6 0%, #701a75 55%, #1e0922 100%)",
  },
  {
    id: "cotton_candy",
    nameEn: "🎀 Cotton Candy Pastel",
    nameHu: "🎀 Vattacukor Pasztell",
    tag: "Girly",
    accentDefault: "#e879f9",
    gradient:
      "radial-gradient(ellipse 88% 68% at 78% 18%, rgba(232,121,249,0.38) 0%, transparent 60%), radial-gradient(ellipse 85% 65% at 22% 84%, rgba(56,189,248,0.34) 0%, transparent 60%), radial-gradient(ellipse 65% 50% at 50% 45%, rgba(249,168,212,0.22) 0%, transparent 60%), linear-gradient(155deg, #130b20 0%, #221236 48%, #0c0d1f 100%)",
    ribbonColors: ["rgba(249,168,212,0.10)", "rgba(125,211,252,0.08)", "rgba(216,180,254,0.08)"],
    particleWarm: "253, 213, 236",
    particleCool: "165, 243, 252",
    preview: "linear-gradient(135deg, #f9a8d4 0%, #a855f7 52%, #38bdf8 100%)",
  },
  {
    id: "velvet_berry",
    nameEn: "💖 Velvet Berry Glam",
    nameHu: "💖 Bársony Bogyó Glam",
    tag: "Girly",
    accentDefault: "#ec4899",
    gradient:
      "radial-gradient(ellipse 88% 65% at 74% 22%, rgba(236,72,153,0.44) 0%, transparent 60%), radial-gradient(ellipse 78% 60% at 20% 82%, rgba(251,146,60,0.26) 0%, transparent 60%), linear-gradient(155deg, #180614 0%, #2f0b24 48%, #0c040b 100%)",
    ribbonColors: ["rgba(236,72,153,0.10)", "rgba(253,186,116,0.06)", "rgba(244,63,94,0.07)"],
    particleWarm: "254, 215, 170",
    particleCool: "249, 168, 212",
    preview: "linear-gradient(135deg, #ec4899 0%, #831843 58%, #1a0613 100%)",
  },
  {
    id: "diamond_rose",
    nameEn: "💎 Diamond Ice Rose",
    nameHu: "💎 Gyémánt Jégrózsa",
    tag: "Girly",
    accentDefault: "#f9a8d4",
    gradient:
      "radial-gradient(ellipse 90% 65% at 72% 18%, rgba(249,168,212,0.36) 0%, transparent 60%), radial-gradient(ellipse 80% 60% at 22% 84%, rgba(224,242,254,0.28) 0%, transparent 60%), linear-gradient(155deg, #120d1a 0%, #231830 48%, #0b0a14 100%)",
    ribbonColors: ["rgba(251,207,232,0.095)", "rgba(224,242,254,0.08)", "rgba(216,180,254,0.07)"],
    particleWarm: "253, 242, 248",
    particleCool: "224, 242, 254",
    preview: "linear-gradient(135deg, #fbcfe8 0%, #c084fc 48%, #1e1b4b 100%)",
  },
  {
    id: "peach_cream",
    nameEn: "🍑 Peach Sunset Cream",
    nameHu: "🍑 Barack Krém Naplemente",
    tag: "Girly",
    accentDefault: "#fb923c",
    gradient:
      "radial-gradient(ellipse 88% 66% at 74% 20%, rgba(251,146,60,0.40) 0%, transparent 60%), radial-gradient(ellipse 82% 62% at 20% 82%, rgba(244,114,182,0.34) 0%, transparent 60%), linear-gradient(155deg, #1a0c0e 0%, #2e1518 48%, #0e0709 100%)",
    ribbonColors: ["rgba(253,186,116,0.095)", "rgba(251,207,232,0.075)", "rgba(252,165,165,0.06)"],
    particleWarm: "254, 215, 170",
    particleCool: "251, 207, 232",
    preview: "linear-gradient(135deg, #fdba74 0%, #f472b6 54%, #3b0f1b 100%)",
  },
  {
    id: "lavender_mist",
    nameEn: "🦋 Lavender Dream Mist",
    nameHu: "🦋 Levendula Álom",
    tag: "Girly",
    accentDefault: "#c084fc",
    gradient:
      "radial-gradient(ellipse 88% 68% at 74% 20%, rgba(192,132,252,0.42) 0%, transparent 62%), radial-gradient(ellipse 80% 60% at 22% 82%, rgba(129,140,248,0.36) 0%, transparent 60%), linear-gradient(155deg, #0e091b 0%, #1d1236 48%, #070511 100%)",
    ribbonColors: ["rgba(216,180,254,0.095)", "rgba(165,180,252,0.08)", "rgba(249,168,212,0.06)"],
    particleWarm: "233, 213, 255",
    particleCool: "199, 210, 254",
    preview: "linear-gradient(135deg, #d8b4fe 0%, #7c3aed 55%, #1e1b4b 100%)",
  },
  {
    id: "christmas_hearth",
    nameEn: "🎄 Christmas Hearth Gold",
    nameHu: "🎄 Karácsonyi Arany & Fenyő",
    tag: "Seasonal",
    accentDefault: "#ef4444",
    gradient:
      "radial-gradient(ellipse 88% 66% at 76% 20%, rgba(220,38,38,0.38) 0%, transparent 60%), radial-gradient(ellipse 82% 62% at 20% 82%, rgba(21,128,61,0.38) 0%, transparent 60%), radial-gradient(ellipse 55% 45% at 50% 48%, rgba(251,191,36,0.16) 0%, transparent 60%), linear-gradient(155deg, #07120c 0%, #17120e 50%, #090506 100%)",
    ribbonColors: ["rgba(251,191,36,0.09)", "rgba(248,113,113,0.07)", "rgba(74,222,128,0.06)"],
    particleWarm: "254, 240, 138",
    particleCool: "254, 226, 226",
    preview: "linear-gradient(135deg, #dc2626 0%, #d97706 48%, #14532d 100%)",
  },
  {
    id: "esports_volt",
    nameEn: "🎮 Esports Volt Lime",
    nameHu: "🎮 Esport Volt Lime",
    accentDefault: "#84cc16",
    gradient:
      "radial-gradient(ellipse 85% 64% at 78% 18%, rgba(132,204,22,0.34) 0%, transparent 60%), radial-gradient(ellipse 75% 60% at 20% 82%, rgba(6,182,212,0.28) 0%, transparent 60%), linear-gradient(155deg, #060b07 0%, #0e1810 48%, #040709 100%)",
    ribbonColors: ["rgba(163,230,53,0.09)", "rgba(34,211,238,0.06)", "rgba(255,255,255,0.04)"],
    particleWarm: "217, 249, 157",
    particleCool: "103, 232, 249",
    preview: "linear-gradient(135deg, #84cc16 0%, #14532d 55%, #090d11 100%)",
  },
  {
    id: "abyssal_ocean",
    nameEn: "🌊 Abyssal Deep Ocean",
    nameHu: "🌊 Mélytengeri Óceán",
    accentDefault: "#06b6d4",
    gradient:
      "radial-gradient(ellipse 90% 68% at 72% 20%, rgba(6,182,212,0.40) 0%, transparent 62%), radial-gradient(ellipse 80% 62% at 20% 84%, rgba(29,78,216,0.44) 0%, transparent 60%), linear-gradient(155deg, #020a14 0%, #071c2e 48%, #02060c 100%)",
    ribbonColors: ["rgba(34,211,238,0.095)", "rgba(56,189,248,0.075)", "rgba(59,130,246,0.06)"],
    particleWarm: "165, 243, 252",
    particleCool: "125, 211, 252",
    preview: "linear-gradient(135deg, #06b6d4 0%, #0c4a6e 55%, #020617 100%)",
  },
  {
    id: "magma_forge",
    nameEn: "🌋 Magma Obsidian Forge",
    nameHu: "🌋 Magma Obszidián",
    accentDefault: "#f97316",
    gradient:
      "radial-gradient(ellipse 86% 65% at 76% 24%, rgba(249,115,22,0.44) 0%, transparent 58%), radial-gradient(ellipse 75% 60% at 18% 84%, rgba(220,38,38,0.38) 0%, transparent 60%), linear-gradient(155deg, #100604 0%, #210b06 48%, #060404 100%)",
    ribbonColors: ["rgba(251,146,60,0.095)", "rgba(239,68,68,0.075)", "rgba(250,204,21,0.05)"],
    particleWarm: "253, 186, 116",
    particleCool: "252, 165, 165",
    preview: "linear-gradient(135deg, #f97316 0%, #991b1b 55%, #0c0404 100%)",
  },
  {
    id: "tokyo_rain",
    nameEn: "🌌 Tokyo Rain Midnight",
    nameHu: "🌌 Tokió Éjféli Eső",
    accentDefault: "#38bdf8",
    gradient:
      "radial-gradient(ellipse 84% 64% at 78% 18%, rgba(244,63,94,0.34) 0%, transparent 58%), radial-gradient(ellipse 82% 62% at 20% 82%, rgba(56,189,248,0.38) 0%, transparent 60%), linear-gradient(155deg, #070818 0%, #121536 48%, #04050e 100%)",
    ribbonColors: ["rgba(56,189,248,0.09)", "rgba(244,63,94,0.075)", "rgba(167,139,250,0.065)"],
    particleWarm: "253, 164, 175",
    particleCool: "125, 211, 252",
    preview: "linear-gradient(135deg, #38bdf8 0%, #312e81 52%, #be123c 100%)",
  },
  {
    id: "winter_frost",
    nameEn: "❄️ Winter Holiday Frost",
    nameHu: "❄️ Téli Ünnepi Zúzmara",
    tag: "Seasonal",
    accentDefault: "#38bdf8",
    gradient:
      "radial-gradient(ellipse 90% 68% at 75% 18%, rgba(125,211,252,0.38) 0%, transparent 62%), radial-gradient(ellipse 75% 58% at 18% 82%, rgba(225,29,72,0.22) 0%, transparent 58%), linear-gradient(155deg, #050d1a 0%, #0d1f38 48%, #040812 100%)",
    ribbonColors: ["rgba(186,230,253,0.095)", "rgba(255,255,255,0.06)", "rgba(251,113,133,0.05)"],
    particleWarm: "255, 241, 242",
    particleCool: "224, 242, 254",
    preview: "linear-gradient(135deg, #7dd3fc 0%, #1e3a5f 55%, #3b0a18 100%)",
  },
  {
    id: "sunset_synth",
    nameEn: "🌅 Sunset Synthwave",
    nameHu: "🌅 Naplemente Synthwave",
    accentDefault: "#fb7185",
    gradient:
      "radial-gradient(ellipse 85% 65% at 75% 22%, rgba(251,113,133,0.42) 0%, transparent 60%), radial-gradient(ellipse 80% 60% at 22% 82%, rgba(99,102,241,0.42) 0%, transparent 60%), linear-gradient(155deg, #14081e 0%, #24103a 48%, #070615 100%)",
    ribbonColors: ["rgba(251,146,60,0.09)", "rgba(244,114,182,0.08)", "rgba(56,189,248,0.07)"],
    particleWarm: "253, 186, 116",
    particleCool: "165, 180, 252",
    preview: "linear-gradient(135deg, #fb923c 0%, #db2777 50%, #312e81 100%)",
  },
  {
    id: "spring_meadow",
    nameEn: "🌿 Spring Blossom Glow",
    nameHu: "🌿 Tavaszi Virágzás",
    tag: "Seasonal",
    accentDefault: "#34d399",
    gradient:
      "radial-gradient(ellipse 88% 66% at 74% 20%, rgba(52,211,153,0.34) 0%, transparent 60%), radial-gradient(ellipse 78% 60% at 20% 82%, rgba(244,114,182,0.28) 0%, transparent 60%), linear-gradient(155deg, #051311 0%, #0d2621 48%, #070d12 100%)",
    ribbonColors: ["rgba(110,231,183,0.085)", "rgba(251,207,232,0.06)", "rgba(56,189,248,0.05)"],
    particleWarm: "251, 207, 232",
    particleCool: "167, 243, 208",
    preview: "linear-gradient(135deg, #34d399 0%, #065f46 55%, #4a1533 100%)",
  },
  {
    id: "autumn_amber",
    nameEn: "🍂 Autumn Amber Drift",
    nameHu: "🍂 Őszi Borostyán",
    tag: "Seasonal",
    accentDefault: "#f97316",
    gradient:
      "radial-gradient(ellipse 88% 68% at 74% 22%, rgba(249,115,22,0.38) 0%, transparent 60%), radial-gradient(ellipse 78% 62% at 20% 82%, rgba(185,28,28,0.34) 0%, transparent 60%), linear-gradient(155deg, #140905 0%, #271208 48%, #090504 100%)",
    ribbonColors: ["rgba(251,146,60,0.09)", "rgba(252,211,77,0.06)", "rgba(239,68,68,0.06)"],
    particleWarm: "253, 186, 116",
    particleCool: "252, 165, 165",
    preview: "linear-gradient(135deg, #f97316 0%, #7c2d12 58%, #1c0805 100%)",
  },
  {
    id: "cyber_neon",
    nameEn: "Cyber Neon Wave",
    nameHu: "Cyber Neon Hullám",
    accentDefault: "#ec4899",
    gradient:
      "radial-gradient(ellipse 85% 65% at 78% 20%, rgba(236,72,153,0.38) 0%, transparent 60%), radial-gradient(ellipse 80% 60% at 22% 80%, rgba(6,182,212,0.36) 0%, transparent 60%), linear-gradient(155deg, #0b0518 0%, #160a2c 48%, #050712 100%)",
    ribbonColors: ["rgba(236,72,153,0.085)", "rgba(34,211,238,0.07)", "rgba(168,85,247,0.065)"],
    particleWarm: "244, 114, 182",
    particleCool: "34, 211, 238",
    preview: "linear-gradient(135deg, #ec4899 0%, #3b0764 55%, #06b6d4 100%)",
  },
  {
    id: "aurora_emerald",
    nameEn: "Northern Aurora",
    nameHu: "Északi Fény (Aurora)",
    accentDefault: "#10b981",
    gradient:
      "radial-gradient(ellipse 90% 65% at 68% 18%, rgba(16,185,129,0.38) 0%, transparent 62%), radial-gradient(ellipse 80% 60% at 20% 80%, rgba(56,189,248,0.32) 0%, transparent 62%), linear-gradient(155deg, #031110 0%, #071f24 48%, #03070c 100%)",
    ribbonColors: ["rgba(16,185,129,0.095)", "rgba(56,189,248,0.07)", "rgba(139,92,246,0.055)"],
    particleWarm: "110, 231, 183",
    particleCool: "125, 211, 252",
    preview: "linear-gradient(135deg, #10b981 0%, #0c353a 60%, #040911 100%)",
  },
  {
    id: "crimson_eclipse",
    nameEn: "Crimson Eclipse",
    nameHu: "Karmazsin Napfogyatkozás",
    accentDefault: "#e11d48",
    gradient:
      "radial-gradient(ellipse 85% 65% at 75% 24%, rgba(225,29,72,0.4) 0%, transparent 60%), radial-gradient(ellipse 75% 60% at 18% 82%, rgba(234,88,12,0.32) 0%, transparent 60%), linear-gradient(155deg, #120509 0%, #200a10 48%, #070406 100%)",
    ribbonColors: ["rgba(244,63,94,0.09)", "rgba(251,146,60,0.06)", "rgba(190,18,60,0.06)"],
    particleWarm: "253, 186, 116",
    particleCool: "251, 113, 133",
    preview: "linear-gradient(135deg, #e11d48 0%, #3b0a14 60%, #090406 100%)",
  },
  {
    id: "cosmic_nebula",
    nameEn: "Deep Space Nebula",
    nameHu: "Kozmikus Köd",
    accentDefault: "#a855f7",
    gradient:
      "radial-gradient(ellipse 88% 70% at 70% 24%, rgba(124,58,237,0.42) 0%, transparent 62%), radial-gradient(ellipse 80% 62% at 22% 78%, rgba(59,130,246,0.36) 0%, transparent 62%), linear-gradient(155deg, #080514 0%, #140d2e 48%, #04050c 100%)",
    ribbonColors: ["rgba(167,139,250,0.085)", "rgba(96,165,250,0.065)", "rgba(232,121,249,0.055)"],
    particleWarm: "216, 180, 254",
    particleCool: "147, 197, 253",
    preview: "linear-gradient(135deg, #7c3aed 0%, #1e1b4b 60%, #050712 100%)",
  },
  {
    id: "obsidian_minimal",
    nameEn: "Pure Obsidian OLED",
    nameHu: "Tiszta Obszidián OLED",
    accentDefault: "#e2e8f0",
    gradient:
      "radial-gradient(ellipse 70% 55% at 75% 20%, rgba(148,163,184,0.12) 0%, transparent 60%), linear-gradient(160deg, #020306 0%, #070a10 52%, #000000 100%)",
    ribbonColors: ["rgba(148,163,184,0.04)", "rgba(255,255,255,0.025)", "rgba(100,116,139,0.03)"],
    particleWarm: "226, 232, 240",
    particleCool: "148, 163, 184",
    preview: "linear-gradient(135deg, #1e293b 0%, #090d16 55%, #000000 100%)",
  },
];

export const AmbientBackdrop: React.FC<AmbientBackdropProps> = ({
  showHero = true,
  dimmed = false,
  paused = false,
  ultraLight = false,
}) => {
  const appearance = usePrimeStore((s) => s.settings.appearance);
  const backdropHero = usePrimeStore((s) => s.backdropHero);
  const backdropAccent = usePrimeStore((s) => s.backdropAccent);
  const heroUrl = showHero ? backdropHero : null;
  const heroUrlRef = useRef<string | null>(heroUrl);
  heroUrlRef.current = heroUrl;
  const accentColor = backdropAccent || "#0070d1";
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  const preset =
    LIVE_WALLPAPER_PRESETS.find((p) => p.id === appearance?.wallpaperPreset) ??
    WALLPAPER_PRESETS.find((p) => p.id === appearance?.wallpaperPreset) ??
    WALLPAPER_PRESETS[0];
  const liveScene = preset.liveScene;
  const customWallpaperUrl =
    appearance?.wallpaperPreset === "custom" && appearance.customWallpaperPath
      ? resolveAssetUrl(appearance.customWallpaperPath)
      : null;
  const hasCustomWallpaper = Boolean(customWallpaperUrl);

  const effectiveImageUrl = heroUrl || customWallpaperUrl;
  const rawAnimStyle = appearance?.animationStyle || "silk_waves";
  const animStyle = (() => {
    if (rawAnimStyle !== "auto_seasonal") return rawAnimStyle;
    const s = getCurrentSeason();
    if (s === "winter") return "winter_snow";
    if (s === "spring") return "sakura_petals";
    if (s === "autumn") return "autumn_leaves";
    return "stardust";
  })();

  const speedMult =
    appearance?.animationSpeed === "low"
      ? 0.45
      : appearance?.animationSpeed === "high"
        ? 1.75
        : 1.0;
  const particleCount =
    appearance?.particleDensity === "off"
      ? 0
      : appearance?.particleDensity === "low"
        ? 18
        : appearance?.particleDensity === "high"
          ? 64
          : 38;

  // High-efficiency GPU-friendly Ambient Canvas Engine:
  // - Renders at scaled 0.5x internal resolution (max 960x540 -> 16x fewer pixels at 4K, identical smooth glow!)
  // - Capped at 30 FPS & yields automatically during active D-Pad/Stick navigation so browsing stays locked 60-144 FPS!
  // - Pre-rendered radial glow sprites eliminate per-frame createRadialGradient allocations!
  // - heroUrl is read via ref so switching games NEVER destroys/recreates the canvas!
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || paused || ultraLight || hasCustomWallpaper || (!liveScene && animStyle === "none")) {
      if (canvas) {
        const ctx = canvas.getContext("2d");
        ctx?.clearRect(0, 0, canvas.width, canvas.height);
      }
      return;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    // Pre-render soft radial glow sprite once per theme (10x faster than createRadialGradient per particle!)
    const makeGlowSprite = (rgb: string) => {
      const off = document.createElement("canvas");
      off.width = 32;
      off.height = 32;
      const octx = off.getContext("2d");
      if (octx) {
        const g = octx.createRadialGradient(16, 16, 0, 16, 16, 16);
        g.addColorStop(0, `rgba(${rgb}, 1)`);
        g.addColorStop(1, `rgba(${rgb}, 0)`);
        octx.fillStyle = g;
        octx.fillRect(0, 0, 32, 32);
      }
      return off;
    };
    const warmSprite = makeGlowSprite(preset.particleWarm);
    const coolSprite = makeGlowSprite(preset.particleCool);
    const snowSprite = makeGlowSprite("225, 244, 255");

    let rafId = 0;
    const calcSize = () => {
      const w = Math.max(480, Math.min(960, Math.round(window.innerWidth * 0.5)));
      const h = Math.max(270, Math.min(540, Math.round(window.innerHeight * 0.5)));
      return { w, h };
    };
    let { w: width, h: height } = calcSize();
    canvas.width = width;
    canvas.height = height;

    const onResize = () => {
      const next = calcSize();
      width = canvas.width = next.w;
      height = canvas.height = next.h;
    };
    window.addEventListener("resize", onResize);

    const isFallingMode =
      animStyle === "winter_snow" ||
      animStyle === "sakura_petals" ||
      animStyle === "autumn_leaves";

    const particles = Array.from({ length: particleCount }, (_, i) => {
      const depth = i % 3 === 0 ? 1.4 : i % 3 === 1 ? 1.0 : 0.65;
      return {
        x: Math.random() * width,
        y: Math.random() * height,
        r: (isFallingMode ? 1.3 + Math.random() * 2.2 : 0.7 + Math.random() * 1.7) * depth,
        vx: (isFallingMode ? 0.14 + Math.random() * 0.28 : (Math.random() - 0.5) * 0.22) * depth * speedMult,
        vy: (isFallingMode ? 0.32 + Math.random() * 0.52 : -0.07 - Math.random() * 0.22) * depth * speedMult,
        phase: Math.random() * Math.PI * 2,
        rot: Math.random() * Math.PI * 2,
        vrot: (Math.random() - 0.5) * 0.03 * speedMult,
        warm: i % 3 === 0,
        bokeh: i % 5 === 0,
        tintIdx: i % 3,
      };
    });

    let lastDraw = 0;

    const render = (rawT: number) => {
      rafId = requestAnimationFrame(render);

      // Yield GPU frame budget cleanly during rapid D-Pad / Stick navigation & cap at 30 FPS!
      if (rawT - lastDraw < 33) return;
      if (rawT - controllerBus.getLastNavTime() < 220) return;
      lastDraw = rawT;

      const t = rawT * speedMult;
      ctx.clearRect(0, 0, width, height);

      if (!heroUrlRef.current) {
        if (liveScene === "cyber_rain") {
          // Animated diagonal neon cyberpunk rain streaks + atmospheric glow bands
          for (let b = 0; b < 3; b++) {
            const bx = width * (0.2 + b * 0.3) + Math.sin(t * 0.0004 + b * 2) * 80;
            ctx.fillStyle = preset.ribbonColors[b];
            ctx.beginPath();
            ctx.ellipse(bx, height * 0.45, 160, height * 0.55, 0.25, 0, Math.PI * 2);
            ctx.fill();
          }
          ctx.lineWidth = 1.25;
          for (let i = 0; i < 42; i++) {
            const seed = (i * 197.3) % 1000;
            const speed = 0.26 + (i % 5) * 0.08;
            const y = ((t * speed + seed * 3) % (height + 120)) - 60;
            const x = ((seed * 1.9 + y * 0.22) % (width + 80)) - 40;
            const len = 24 + (i % 4) * 14;
            ctx.strokeStyle =
              i % 2 === 0 ? "rgba(34,211,238,0.34)" : "rgba(244,114,182,0.30)";
            ctx.beginPath();
            ctx.moveTo(x, y);
            ctx.lineTo(x + len * 0.22, y + len);
            ctx.stroke();
          }
        } else if (liveScene === "cosmic_warp") {
          // 3D Starfield Warp Speed radiating smoothly from horizon center
          const cx = width * 0.5;
          const cy = height * 0.46;
          for (let b = 0; b < 3; b++) {
            const ang = t * 0.00025 + b * 2.1;
            ctx.fillStyle = preset.ribbonColors[b];
            ctx.beginPath();
            ctx.ellipse(
              cx + Math.cos(ang) * 90,
              cy + Math.sin(ang) * 55,
              180 + b * 35,
              110 + b * 20,
              ang,
              0,
              Math.PI * 2,
            );
            ctx.fill();
          }
          for (let i = 0; i < 72; i++) {
            const angle = (i * 2.39996) % (Math.PI * 2);
            const z = 1 - (((t * 0.00022 + i / 72) % 1));
            const dist = (1 - z) * Math.max(width, height) * 0.65;
            const x1 = cx + Math.cos(angle) * dist;
            const y1 = cy + Math.sin(angle) * dist;
            const x2 = cx + Math.cos(angle) * Math.max(0, dist - (1 - z) * 24);
            const y2 = cy + Math.sin(angle) * Math.max(0, dist - (1 - z) * 24);
            ctx.strokeStyle =
              i % 3 === 0
                ? `rgba(216,180,254,${(1 - z) * 0.65})`
                : `rgba(186,230,253,${(1 - z) * 0.65})`;
            ctx.lineWidth = 0.8 + (1 - z) * 1.4;
            ctx.beginPath();
            ctx.moveTo(x2, y2);
            ctx.lineTo(x1, y1);
            ctx.stroke();
          }
        } else if (liveScene === "ocean_glow") {
          // Flowing bioluminescent underwater caustic rays
          for (let r = 0; r < 5; r++) {
            const xTop = width * (0.12 + r * 0.2) + Math.sin(t * 0.00045 + r * 1.5) * 45;
            ctx.fillStyle = preset.ribbonColors[r % 3];
            ctx.beginPath();
            ctx.moveTo(xTop - 25, 0);
            ctx.lineTo(xTop + 25, 0);
            ctx.lineTo(xTop + 145, height);
            ctx.lineTo(xTop - 75, height);
            ctx.closePath();
            ctx.fill();
          }
        } else if (liveScene === "ember_forge") {
          // Warm volcanic magma wave glow at base + rising glowing embers
          for (let r = 0; r < 3; r++) {
            ctx.beginPath();
            const baseY = height * (0.64 + r * 0.1);
            ctx.moveTo(0, baseY);
            for (let x = 0; x <= width; x += 48) {
              const y = baseY + Math.sin(x * 0.005 + t * (0.0005 + r * 0.0002) + r * 2) * 24;
              ctx.lineTo(x, y);
            }
            ctx.lineTo(width, height);
            ctx.lineTo(0, height);
            ctx.closePath();
            ctx.fillStyle = preset.ribbonColors[r];
            ctx.fill();
          }
        } else if (liveScene === "synthwave_sun") {
          // Retro Synthwave Horizon Sun with glowing scanlines + perspective laser floor
          const cx = width * 0.5;
          const sunY = height * 0.44;
          const sunR = Math.min(width, height) * 0.22;
          const sunGrad = ctx.createLinearGradient(cx, sunY - sunR, cx, sunY + sunR);
          sunGrad.addColorStop(0, "rgba(253,224,71,0.72)");
          sunGrad.addColorStop(0.55, "rgba(244,63,94,0.68)");
          sunGrad.addColorStop(1, "rgba(168,85,247,0.52)");
          ctx.fillStyle = sunGrad;
          ctx.beginPath();
          ctx.arc(cx, sunY, sunR, 0, Math.PI * 2);
          ctx.fill();
          // Horizontal scanline slices across lower sun
          ctx.fillStyle = "#160626";
          for (let s = 0; s < 6; s++) {
            const sy = sunY + s * (sunR * 0.15) + ((t * 0.015) % (sunR * 0.15));
            ctx.fillRect(cx - sunR - 4, sy, sunR * 2 + 8, 2.2 + s * 0.9);
          }
          const horizonY = height * 0.56;
          const scroll = ((t * 0.045) % 60) / 60;
          ctx.strokeStyle = "rgba(232,121,249,0.28)";
          ctx.lineWidth = 1.2;
          for (let i = 0; i < 12; i++) {
            const p = (i + scroll) / 12;
            const y = horizonY + Math.pow(p, 2.15) * (height - horizonY);
            ctx.beginPath();
            ctx.moveTo(0, y);
            ctx.lineTo(width, y);
            ctx.stroke();
          }
          for (let i = -9; i <= 9; i++) {
            ctx.beginPath();
            ctx.moveTo(cx + i * 16, horizonY);
            ctx.lineTo(cx + i * 115, height);
            ctx.stroke();
          }
        } else if (liveScene === "matrix_code") {
          // Crisp falling emerald Matrix streams
          ctx.font = "bold 11px monospace";
          const cols = Math.floor(width / 18);
          for (let c = 0; c < cols; c++) {
            const speed = 0.075 + ((c * 37) % 10) * 0.014;
            const headY = ((t * speed + c * 93) % (height + 160)) - 80;
            for (let k = 0; k < 7; k++) {
              const y = headY - k * 14;
              if (y < -14 || y > height + 14) continue;
              const ch = String.fromCharCode(0x30a0 + ((c * 13 + k * 7 + Math.floor(t / 120)) % 90));
              ctx.fillStyle =
                k === 0
                  ? "rgba(209,250,229,0.82)"
                  : `rgba(16,185,129,${Math.max(0.06, 0.55 - k * 0.075)})`;
              ctx.fillText(ch, c * 18 + 4, y);
            }
          }
        } else if (liveScene === "solar_corona" || liveScene === "blood_eclipse") {
          // Radiant Eclipse / Solar Corona glowing ring with animated plasma tendrils
          const cx = liveScene === "solar_corona" ? width * 0.68 : width * 0.5;
          const cy = height * 0.44;
          const r = Math.min(width, height) * 0.21;
          for (let k = 0; k < 5; k++) {
            const ang = t * (0.00035 + k * 0.00008) * (k % 2 === 0 ? 1 : -1) + k * 1.3;
            ctx.strokeStyle = preset.ribbonColors[k % 3];
            ctx.lineWidth = 10 + k * 5;
            ctx.beginPath();
            ctx.arc(
              cx + Math.cos(ang) * 8,
              cy + Math.sin(ang) * 6,
              r + 12 + k * 9 + Math.sin(t * 0.001 + k) * 5,
              ang,
              ang + Math.PI * 1.25,
            );
            ctx.stroke();
          }
          ctx.fillStyle = liveScene === "blood_eclipse" ? "rgba(6,1,3,0.92)" : "rgba(254,240,138,0.22)";
          ctx.beginPath();
          ctx.arc(cx, cy, r, 0, Math.PI * 2);
          ctx.fill();
        } else if (liveScene === "glacial_frost") {
          // Shimmering crystalline ice facets + diagonal arctic light shafts
          for (let b = 0; b < 4; b++) {
            const bx = width * (0.15 + b * 0.24) + Math.sin(t * 0.0003 + b) * 45;
            ctx.fillStyle = preset.ribbonColors[b % 3];
            ctx.beginPath();
            ctx.moveTo(bx, 0);
            ctx.lineTo(bx + 70, 0);
            ctx.lineTo(bx - 40, height);
            ctx.lineTo(bx - 110, height);
            ctx.closePath();
            ctx.fill();
          }
          for (let d = 0; d < 18; d++) {
            const dx = ((d * 83.7 + t * 0.015) % (width + 40)) - 20;
            const dy = ((d * 57.3 + t * 0.025) % (height + 40)) - 20;
            const sz = 4 + (d % 4) * 2.5;
            ctx.strokeStyle = `rgba(224,242,254,${0.25 + 0.25 * Math.sin(t * 0.002 + d)})`;
            ctx.lineWidth = 1;
            ctx.beginPath();
            ctx.moveTo(dx, dy - sz);
            ctx.lineTo(dx + sz, dy);
            ctx.lineTo(dx, dy + sz);
            ctx.lineTo(dx - sz, dy);
            ctx.closePath();
            ctx.stroke();
          }
        } else if (liveScene === "vapor_dream" || liveScene === "nebula_prism" || liveScene === "starlight_gold") {
          // Multi-layered floating holographic orbs + flowing silk nebula clouds
          for (let b = 0; b < 5; b++) {
            const ox = width * (0.16 + b * 0.18) + Math.sin(t * (0.00035 + b * 0.00006) + b * 1.7) * 65;
            const oy = height * (0.34 + (b % 3) * 0.18) + Math.cos(t * 0.00042 + b * 1.2) * 38;
            ctx.fillStyle = preset.ribbonColors[b % 3];
            ctx.beginPath();
            ctx.ellipse(ox, oy, 115 + b * 22, 85 + b * 14, t * 0.0002 + b, 0, Math.PI * 2);
            ctx.fill();
          }
        } else if (liveScene === "esports_rgb" || animStyle === "grid_pulse") {
          const horizonY = height * 0.54;
          const scroll = ((t * 0.042) % 60) / 60;
          const hue = Math.floor((t * 0.02) % 360);
          ctx.strokeStyle = liveScene === "esports_rgb"
            ? `hsla(${hue}, 90%, 62%, 0.24)`
            : `rgba(${preset.particleCool}, 0.12)`;
          ctx.lineWidth = liveScene === "esports_rgb" ? 1.25 : 1;
          for (let i = 0; i < 12; i++) {
            const p = (i + scroll) / 12;
            const y = horizonY + Math.pow(p, 2.2) * (height - horizonY);
            ctx.beginPath();
            ctx.moveTo(0, y);
            ctx.lineTo(width, y);
            ctx.stroke();
          }
          const cx = width * 0.5;
          for (let i = -8; i <= 8; i++) {
            ctx.beginPath();
            ctx.moveTo(cx + i * 18, horizonY);
            ctx.lineTo(cx + i * 110, height);
            ctx.stroke();
          }
        } else if (liveScene === "aurora" || animStyle === "aurora") {
          for (let b = 0; b < 4; b++) {
            const centerX = width * (0.18 + b * 0.24) + Math.sin(t * 0.00032 + b * 1.4) * 85;
            const w = 125 + b * 32;
            ctx.fillStyle = preset.ribbonColors[b % 3];
            ctx.beginPath();
            ctx.ellipse(
              centerX,
              height * 0.42 + Math.cos(t * 0.00038 + b) * 26,
              w,
              height * 0.48,
              Math.sin(t * 0.00024 + b) * 0.38,
              0,
              Math.PI * 2,
            );
            ctx.fill();
          }
        } else if (liveScene === "silk" || liveScene === "sakura_flow" || animStyle === "silk_waves") {
          for (let r = 0; r < 3; r++) {
            ctx.beginPath();
            const baseY = height * (0.36 + r * 0.16);
            const amp = 22 + r * 10;
            const speed = 0.00038 + r * 0.00014;
            ctx.moveTo(0, baseY);
            for (let x = 0; x <= width; x += 48) {
              const y =
                baseY +
                Math.sin(x * 0.0045 + t * speed + r * 1.9) * amp +
                Math.cos(x * 0.0022 - t * speed * 0.7) * (amp * 0.45);
              ctx.lineTo(x, y);
            }
            ctx.lineTo(width, height);
            ctx.lineTo(0, height);
            ctx.closePath();
            ctx.fillStyle = preset.ribbonColors[r];
            ctx.fill();
          }
        }
      }

      // Particles: Snowflakes / Sakura Petals / Autumn Leaves / Ambient Bokeh Stardust
      for (const p of particles) {
        p.x += p.vx + Math.sin(t * 0.0006 + p.phase) * (isFallingMode ? 0.3 : 0.14);
        p.y += p.vy;
        p.rot += p.vrot;

        if (isFallingMode) {
          if (p.y > height + 20) {
            p.y = -18;
            p.x = Math.random() * width;
          }
        } else if (p.y < -20) {
          p.y = height + 20;
          p.x = Math.random() * width;
        }
        if (p.x < -20) p.x = width + 20;
        if (p.x > width + 20) p.x = -20;

        if (animStyle === "winter_snow") {
          const alpha = 0.28 + 0.42 * (0.5 + 0.5 * Math.sin(t * 0.001 + p.phase));
          const sz = p.r * 3.4;
          ctx.globalAlpha = alpha;
          ctx.drawImage(snowSprite, p.x - sz * 0.5, p.y - sz * 0.5, sz, sz);
        } else if (animStyle === "sakura_petals") {
          ctx.globalAlpha = 0.55;
          ctx.save();
          ctx.translate(p.x, p.y);
          ctx.rotate(p.rot);
          ctx.fillStyle = p.tintIdx === 0 ? "#fbcfe8" : p.tintIdx === 1 ? "#f472b6" : "#ffe4e6";
          ctx.beginPath();
          ctx.ellipse(0, 0, p.r * 1.5, p.r * 0.78, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        } else if (animStyle === "autumn_leaves") {
          ctx.globalAlpha = 0.52;
          ctx.save();
          ctx.translate(p.x, p.y);
          ctx.rotate(p.rot);
          ctx.fillStyle = p.tintIdx === 0 ? "#fb923c" : p.tintIdx === 1 ? "#f59e0b" : "#ef4444";
          ctx.beginPath();
          ctx.ellipse(0, 0, p.r * 1.7, p.r * 0.85, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        } else {
          const twinkle = 0.5 + 0.5 * Math.sin(t * 0.0013 + p.phase);
          const alpha = p.bokeh ? 0.09 + 0.14 * twinkle : 0.18 + 0.34 * twinkle;
          const sz = p.bokeh ? p.r * 7.6 : p.r * 2.8;
          ctx.globalAlpha = alpha;
          ctx.drawImage(p.warm ? warmSprite : coolSprite, p.x - sz * 0.5, p.y - sz * 0.5, sz, sz);
        }
      }
      ctx.globalAlpha = 1;
    };
    rafId = requestAnimationFrame(render);

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("resize", onResize);
    };
  }, [paused, ultraLight, hasCustomWallpaper, animStyle, liveScene, speedMult, particleCount, preset]);

  const effectiveAccent = heroUrl ? accentColor : appearance?.accentColor || accentColor;

  if (ultraLight) {
    return <div className="fixed inset-0 z-0 overflow-hidden pointer-events-none bg-[#05070e]" />;
  }

  return (
    <div className="fixed inset-0 z-0 overflow-hidden pointer-events-none bg-[#05070e]">
      <AnimatePresence mode="sync">
        {effectiveImageUrl ? (
          <motion.div
            key={effectiveImageUrl}
            initial={{ opacity: 0 }}
            animate={{ opacity: dimmed ? 0.28 : 0.78 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.34, ease: "easeOut" }}
            className="absolute inset-0 bg-cover bg-center will-change-[opacity]"
            style={{ backgroundImage: `url("${effectiveImageUrl}")` }}
          />
        ) : (
          <motion.div
            key={`preset-${preset.id}`}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.35 }}
            className="absolute inset-0"
            style={{ background: preset.gradient }}
          />
        )}
      </AnimatePresence>

      {/* Steady Dynamic Accent Color Glow Wash */}
      <div
        className="absolute inset-0 transition-colors duration-700"
        style={{
          background: `radial-gradient(circle at 78% 18%, ${effectiveAccent}34 0%, transparent 56%)`,
        }}
      />

      {/* Cinematic contrast gradients */}
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(180deg, rgba(5,7,14,0.7) 0%, rgba(5,7,14,0.16) 28%, rgba(5,7,14,0.44) 62%, rgba(5,7,14,0.96) 100%)",
        }}
      />
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(90deg, rgba(5,7,14,0.86) 0%, rgba(5,7,14,0.38) 45%, rgba(5,7,14,0.12) 100%)",
        }}
      />

      {!hasCustomWallpaper && (
        <canvas ref={canvasRef} className="absolute inset-0 w-full h-full opacity-85" />
      )}
    </div>
  );
};
