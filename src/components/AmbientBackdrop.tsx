import React, { useEffect, useRef } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";

interface AmbientBackdropProps {
  heroUrl: string | null;
  accentColor: string;
  dimmed?: boolean;
  paused?: boolean;
  ultraLight?: boolean;
}

export interface WallpaperPresetDef {
  id: string;
  nameEn: string;
  nameHu: string;
  gradient: string;
  ribbonColors: [string, string, string];
  particleWarm: string;
  particleCool: string;
  preview: string;
}

export const WALLPAPER_PRESETS: WallpaperPresetDef[] = [
  {
    id: "ps5_cobalt",
    nameEn: "Prime Classic Cobalt",
    nameHu: "Prime Klasszikus Kobalt",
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
    gradient:
      "radial-gradient(ellipse 88% 68% at 75% 22%, rgba(245,180,65,0.36) 0%, transparent 62%), radial-gradient(ellipse 75% 60% at 18% 82%, rgba(120,75,22,0.38) 0%, transparent 60%), linear-gradient(155deg, #0b0906 0%, #1a140b 48%, #060504 100%)",
    ribbonColors: ["rgba(251,191,36,0.085)", "rgba(255,240,200,0.05)", "rgba(217,119,6,0.06)"],
    particleWarm: "255, 224, 140",
    particleCool: "255, 244, 214",
    preview: "linear-gradient(135deg, #d97706 0%, #261a0a 65%, #090705 100%)",
  },
  {
    id: "cyber_neon",
    nameEn: "Cyber Neon Wave",
    nameHu: "Cyber Neon Hullám",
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
    gradient:
      "radial-gradient(ellipse 70% 55% at 75% 20%, rgba(148,163,184,0.12) 0%, transparent 60%), linear-gradient(160deg, #020306 0%, #070a10 52%, #000000 100%)",
    ribbonColors: ["rgba(148,163,184,0.04)", "rgba(255,255,255,0.025)", "rgba(100,116,139,0.03)"],
    particleWarm: "226, 232, 240",
    particleCool: "148, 163, 184",
    preview: "linear-gradient(135deg, #1e293b 0%, #090d16 55%, #000000 100%)",
  },
];

export const AmbientBackdrop: React.FC<AmbientBackdropProps> = ({
  heroUrl,
  accentColor,
  dimmed = false,
  paused = false,
  ultraLight = false,
}) => {
  const appearance = usePrimeStore((s) => s.settings.appearance);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  const preset =
    WALLPAPER_PRESETS.find((p) => p.id === appearance?.wallpaperPreset) ?? WALLPAPER_PRESETS[0];
  const customWallpaperUrl =
    appearance?.wallpaperPreset === "custom" && appearance.customWallpaperPath
      ? resolveAssetUrl(appearance.customWallpaperPath)
      : null;

  const effectiveImageUrl = heroUrl || customWallpaperUrl;
  const animStyle = appearance?.animationStyle || "silk_waves";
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
        ? 24
        : appearance?.particleDensity === "high"
          ? 96
          : 58;

  // Dynamic Animated Canvas Engine (Silk Waves / Aurora / Stardust / Grid Pulse / Off)
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || paused || ultraLight || animStyle === "none") {
      if (canvas) {
        const ctx = canvas.getContext("2d");
        ctx?.clearRect(0, 0, canvas.width, canvas.height);
      }
      return;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let rafId = 0;
    let width = (canvas.width = window.innerWidth);
    let height = (canvas.height = window.innerHeight);

    const onResize = () => {
      width = canvas.width = window.innerWidth;
      height = canvas.height = window.innerHeight;
    };
    window.addEventListener("resize", onResize);

    const particles = Array.from({ length: particleCount }, (_, i) => {
      const depth = i % 3 === 0 ? 1.5 : i % 3 === 1 ? 1.0 : 0.6;
      return {
        x: Math.random() * width,
        y: Math.random() * height,
        r: (0.8 + Math.random() * 2.5) * depth,
        vx: (Math.random() - 0.5) * 0.24 * depth * speedMult,
        vy: (-0.07 - Math.random() * 0.26) * depth * speedMult,
        phase: Math.random() * Math.PI * 2,
        warm: i % 3 === 0,
        bokeh: i % 6 === 0,
      };
    });

    const render = (rawT: number) => {
      const t = rawT * speedMult;
      ctx.clearRect(0, 0, width, height);

      if (!heroUrl) {
        if (animStyle === "silk_waves") {
          for (let r = 0; r < 3; r++) {
            ctx.beginPath();
            const baseY = height * (0.36 + r * 0.16);
            const amp = 36 + r * 15;
            const speed = 0.00034 + r * 0.00012;
            ctx.moveTo(0, baseY);
            for (let x = 0; x <= width; x += 55) {
              const y =
                baseY +
                Math.sin(x * 0.0024 + t * speed + r * 1.9) * amp +
                Math.cos(x * 0.0012 - t * speed * 0.7) * (amp * 0.45);
              ctx.lineTo(x, y);
            }
            ctx.lineTo(width, height);
            ctx.lineTo(0, height);
            ctx.closePath();
            const grad = ctx.createLinearGradient(0, baseY - amp, 0, height);
            grad.addColorStop(0, preset.ribbonColors[r]);
            grad.addColorStop(1, "rgba(5, 7, 14, 0)");
            ctx.fillStyle = grad;
            ctx.fill();
          }
        } else if (animStyle === "aurora") {
          for (let b = 0; b < 4; b++) {
            ctx.beginPath();
            const centerX = width * (0.18 + b * 0.24) + Math.sin(t * 0.00028 + b * 1.4) * 140;
            const topY = height * 0.05;
            const botY = height * 0.85;
            const w = 220 + b * 55;
            const grad = ctx.createLinearGradient(centerX - w, topY, centerX + w, botY);
            grad.addColorStop(0, "rgba(0,0,0,0)");
            grad.addColorStop(0.5, preset.ribbonColors[b % 3]);
            grad.addColorStop(1, "rgba(0,0,0,0)");
            ctx.fillStyle = grad;
            ctx.beginPath();
            ctx.ellipse(
              centerX,
              height * 0.42 + Math.cos(t * 0.00035 + b) * 45,
              w,
              height * 0.46,
              Math.sin(t * 0.0002 + b) * 0.35,
              0,
              Math.PI * 2,
            );
            ctx.fill();
          }
        } else if (animStyle === "grid_pulse") {
          const horizonY = height * 0.54;
          const scroll = ((t * 0.035) % 60) / 60;
          ctx.strokeStyle = `rgba(${preset.particleCool}, 0.12)`;
          ctx.lineWidth = 1;
          for (let i = 0; i < 14; i++) {
            const p = (i + scroll) / 14;
            const y = horizonY + Math.pow(p, 2.2) * (height - horizonY);
            ctx.beginPath();
            ctx.moveTo(0, y);
            ctx.lineTo(width, y);
            ctx.stroke();
          }
          const cx = width * 0.5;
          for (let i = -9; i <= 9; i++) {
            ctx.beginPath();
            ctx.moveTo(cx + i * 32, horizonY);
            ctx.lineTo(cx + i * 210, height);
            ctx.stroke();
          }
        }
      }

      // Multi-depth glowing bokeh & stardust particles
      for (const p of particles) {
        p.x += p.vx + Math.sin(t * 0.00042 + p.phase) * 0.16;
        p.y += p.vy;
        if (p.y < -30) {
          p.y = height + 30;
          p.x = Math.random() * width;
        }
        if (p.x < -30) p.x = width + 30;
        if (p.x > width + 30) p.x = -30;

        const twinkle = 0.5 + 0.5 * Math.sin(t * 0.0013 + p.phase);
        const alpha = p.bokeh ? 0.05 + 0.1 * twinkle : 0.14 + 0.32 * twinkle;
        const radius = p.bokeh ? p.r * 3.8 : p.r;
        const rgb = p.warm ? preset.particleWarm : preset.particleCool;

        if (p.bokeh) {
          const g = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, radius);
          g.addColorStop(0, `rgba(${rgb}, ${alpha.toFixed(3)})`);
          g.addColorStop(1, "rgba(0,0,0,0)");
          ctx.fillStyle = g;
          ctx.beginPath();
          ctx.arc(p.x, p.y, radius, 0, Math.PI * 2);
          ctx.fill();
        } else {
          ctx.beginPath();
          ctx.arc(p.x, p.y, radius, 0, Math.PI * 2);
          ctx.fillStyle = `rgba(${rgb}, ${alpha.toFixed(3)})`;
          ctx.fill();
        }
      }
      rafId = requestAnimationFrame(render);
    };
    rafId = requestAnimationFrame(render);

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("resize", onResize);
    };
  }, [paused, ultraLight, heroUrl, animStyle, speedMult, particleCount, preset]);

  const effectiveAccent = heroUrl ? accentColor : appearance?.accentColor || accentColor;

  // Ultra-low-overhead static backdrop while a game runs or Eco Mode is active (zero canvas/GPU shader work)
  if (ultraLight) {
    return <div className="fixed inset-0 z-0 overflow-hidden pointer-events-none bg-[#05070e]" />;
  }

  return (
    <div className="fixed inset-0 z-0 overflow-hidden pointer-events-none bg-[#05070e]">
      <AnimatePresence mode="sync">
        {effectiveImageUrl ? (
          <motion.div
            key={effectiveImageUrl}
            initial={{ opacity: 0, scale: 1.07 }}
            animate={{ opacity: dimmed ? 0.28 : 0.78, scale: 1.01 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.85, ease: [0.22, 1, 0.36, 1] }}
            className="absolute inset-0 bg-cover bg-center"
            style={{ backgroundImage: `url("${effectiveImageUrl}")` }}
          />
        ) : (
          <motion.div
            key={`preset-${preset.id}`}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.65 }}
            className="absolute inset-0"
            style={{ background: preset.gradient }}
          />
        )}
      </AnimatePresence>

      {/* Steady Dynamic Accent Color Glow Wash (no repetitive flashing) */}
      <div
        className="absolute inset-0 transition-colors duration-700"
        style={{
          background: `radial-gradient(circle at 78% 18%, ${effectiveAccent}34 0%, transparent 56%)`,
        }}
      />

      {/* Cinematic PS5 multi-directional contrast gradients */}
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

      <canvas ref={canvasRef} className="absolute inset-0 w-full h-full opacity-85" />
    </div>
  );
};
