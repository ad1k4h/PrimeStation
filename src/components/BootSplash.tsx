import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { usePrimeStore } from "../store/usePrimeStore";

interface BootSplashProps {
  onFinish: () => void;
}

/**
 * PrimeStation 2026 4K Dual-Act Cinematic Boot Sequence:
 * - Act 1 (0.0s – 4.7s): Pure luminous 4K white stage with sculpted "ad1k4h" serif wordmark,
 *   2026 prismatic molten-gold twin-triangle diamond emblem & soaring remastered cathedral synth swell.
 * - Act 2 (4.8s – 9.6s): Pure OLED obsidian 4K stage with 3D isometric PrimeStation P-S monolith,
 *   shimmering crystal bell arpeggio & "Engineered by Adam 'ad1k4h' Kecskes" credits.
 * Pure native 4K vector SVG + HiDPI Canvas (razor-sharp at 3840x2160).
 */
export const BootSplash: React.FC<BootSplashProps> = ({ onFinish }) => {
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const onFinishRef = useRef(onFinish);
  const finishedRef = useRef(false);
  onFinishRef.current = onFinish;

  const [act, setAct] = useState<1 | 2>(1);

  const appVersion = systemInfo?.appVersion || "1.1.0";
  const buildNumber = systemInfo?.buildNumber ?? 0;
  const buildSha = systemInfo?.buildSha && systemInfo.buildSha !== "local" ? systemInfo.buildSha : "";
  const buildText =
    buildNumber > 0
      ? `Build #${buildNumber}${buildSha ? ` • ${buildSha}` : ""}`
      : "Dev Build";

  const finishOnce = () => {
    if (finishedRef.current) return;
    finishedRef.current = true;
    onFinishRef.current();
  };

  useEffect(() => {
    ps5Audio.playStartupAct1();

    const tAct2 = window.setTimeout(() => {
      setAct(2);
      ps5Audio.playStartupAct2();
    }, 4800);

    const tEnd = window.setTimeout(() => {
      finishOnce();
    }, 9600);

    return () => {
      clearTimeout(tAct2);
      clearTimeout(tEnd);
    };
  }, []);

  // Boot intro is strictly NON-skippable: capture & swallow ALL controller & keyboard actions until finished!
  useConsoleInput(120, true, () => true);

  // HiDPI 4K Ambient Caustics (Act 1: luminous prismatic air, Act 2: deep cosmic dust)
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let w = window.innerWidth;
    let h = window.innerHeight;
    const resize = () => {
      const dpr = Math.min(window.devicePixelRatio || 1, 3);
      w = window.innerWidth;
      h = window.innerHeight;
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    resize();
    window.addEventListener("resize", resize);

    const motes = Array.from({ length: 72 }, (_, i) => ({
      x: Math.random() * w,
      y: Math.random() * h,
      r: 0.9 + Math.random() * 2.2,
      vx: (Math.random() - 0.5) * 0.28,
      vy: -0.15 - Math.random() * 0.35,
      phase: Math.random() * Math.PI * 2,
      gold: i % 2 === 0,
    }));

    let rafId = 0;
    const start = performance.now();

    const draw = (now: number) => {
      const elapsed = (now - start) * 0.001;
      ctx.clearRect(0, 0, w, h);

      if (act === 1) {
        // Subtle 2026 warm prismatic radial bloom behind the white-stage golden diamond
        const grad = ctx.createRadialGradient(
          w * 0.5,
          h * 0.5,
          10,
          w * 0.5,
          h * 0.5,
          Math.max(w, h) * 0.48,
        );
        grad.addColorStop(0, "rgba(251, 191, 36, 0.16)");
        grad.addColorStop(0.45, "rgba(56, 189, 248, 0.06)");
        grad.addColorStop(1, "rgba(255, 255, 255, 0)");
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, w, h);
      } else {
        // Deep OLED cosmic starfield & sapphire-crimson volumetric aura for Act 2
        const grad = ctx.createRadialGradient(
          w * 0.5,
          h * 0.44,
          12,
          w * 0.5,
          h * 0.46,
          Math.max(w, h) * 0.52,
        );
        grad.addColorStop(0, "rgba(0, 112, 209, 0.24)");
        grad.addColorStop(0.4, "rgba(225, 29, 72, 0.09)");
        grad.addColorStop(1, "rgba(2, 3, 8, 0)");
        ctx.fillStyle = grad;
        ctx.fillRect(0, 0, w, h);

        for (const m of motes) {
          m.x += m.vx;
          m.y += m.vy;
          if (m.y < -15) {
            m.y = h + 15;
            m.x = Math.random() * w;
          }
          const alpha = 0.14 + 0.34 * (0.5 + 0.5 * Math.sin(elapsed * 2 + m.phase));
          ctx.beginPath();
          ctx.arc(m.x, m.y, m.r, 0, Math.PI * 2);
          ctx.fillStyle = m.gold
            ? `rgba(253, 224, 155, ${alpha.toFixed(3)})`
            : `rgba(125, 211, 252, ${alpha.toFixed(3)})`;
          ctx.fill();
        }
      }

      rafId = requestAnimationFrame(draw);
    };
    rafId = requestAnimationFrame(draw);

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("resize", resize);
    };
  }, [act]);

  return (
    <motion.div
      initial={{ opacity: 1 }}
      exit={{ opacity: 0, scale: 1.03 }}
      transition={{ duration: 0.75, ease: [0.22, 1, 0.36, 1] }}
      className={`fixed inset-0 z-[200] flex flex-col items-center justify-center overflow-hidden select-none transition-colors duration-700 ${
        act === 1 ? "bg-[#f8fafd]" : "bg-[#020308]"
      }`}
    >
      <canvas ref={canvasRef} className="absolute inset-0 w-full h-full pointer-events-none" />

      <AnimatePresence mode="wait">
        {act === 1 ? (
          /* ================================================================ */
          /* ACT 1: 2026 4K "ad1k4h INTERACTIVE ENTERTAINMENT" DIAMOND STAGE  */
          /* ================================================================ */
          <motion.div
            key="boot-act-1"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0, scale: 0.94 }}
            transition={{ duration: 0.55, ease: [0.22, 1, 0.36, 1] }}
            className="relative z-10 flex flex-col items-center justify-center select-none"
          >
            {/* Top Sculpted Serif Wordmark: ad1k4h */}
            <motion.h1
              initial={{ opacity: 0, y: -18, letterSpacing: "0.34em" }}
              animate={{ opacity: 1, y: 0, letterSpacing: "0.18em" }}
              transition={{ duration: 1.1, ease: [0.22, 1, 0.36, 1] }}
              className="text-5xl md:text-6xl font-black text-[#00328f] mb-6"
              style={{
                fontFamily: '"Georgia", "Times New Roman", serif',
                textShadow: "0 4px 24px rgba(0, 50, 143, 0.16)",
              }}
            >
              ad1k4h
            </motion.h1>

            {/* 2026 4K Modernized Prismatic Twin-Triangle Diamond Emblem */}
            <motion.div
              initial={{ scale: 0.42, opacity: 0, rotate: -12 }}
              animate={{ scale: 1, opacity: 1, rotate: 0 }}
              transition={{ duration: 1.35, ease: [0.16, 1, 0.3, 1] }}
              className="relative w-56 h-56 md:w-64 md:h-64 flex items-center justify-center"
            >
              <svg
                viewBox="0 0 240 240"
                fill="none"
                className="w-full h-full drop-shadow-[0_24px_45px_rgba(234,88,12,0.28)]"
              >
                <defs>
                  <linearGradient id="goldLeft" x1="30" y1="120" x2="120" y2="22" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#ea580c" />
                    <stop offset="52%" stopColor="#f59e0b" />
                    <stop offset="100%" stopColor="#fef08a" />
                  </linearGradient>
                  <linearGradient id="goldRight" x1="210" y1="120" x2="120" y2="218" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#dc2626" />
                    <stop offset="48%" stopColor="#f59e0b" />
                    <stop offset="100%" stopColor="#fde047" />
                  </linearGradient>
                  <linearGradient id="innerTop" x1="90" y1="88" x2="120" y2="120" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#dc2626" />
                    <stop offset="100%" stopColor="#facc15" />
                  </linearGradient>
                  <linearGradient id="innerBot" x1="150" y1="152" x2="120" y2="120" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#b91c1c" />
                    <stop offset="100%" stopColor="#fbbf24" />
                  </linearGradient>
                  <linearGradient id="prismRim" x1="20" y1="20" x2="220" y2="220" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="rgba(255,255,255,0.9)" />
                    <stop offset="50%" stopColor="rgba(254,240,138,0.4)" />
                    <stop offset="100%" stopColor="rgba(255,255,255,0.75)" />
                  </linearGradient>
                </defs>

                {/* Left Golden-Amber Prism Half */}
                <motion.polygon
                  points="120,16 16,120 120,224"
                  fill="url(#goldLeft)"
                  initial={{ x: -24, opacity: 0 }}
                  animate={{ x: 0, opacity: 1 }}
                  transition={{ duration: 1.0, delay: 0.15, ease: [0.22, 1, 0.36, 1] }}
                />

                {/* Right Molten-Gold Prism Half */}
                <motion.polygon
                  points="120,16 224,120 120,224"
                  fill="url(#goldRight)"
                  initial={{ x: 24, opacity: 0 }}
                  animate={{ x: 0, opacity: 1 }}
                  transition={{ duration: 1.0, delay: 0.15, ease: [0.22, 1, 0.36, 1] }}
                />

                {/* Inner Sculpted Twin Crimson-Gold Triangles (Classic Homage in 2026 Vector Precision) */}
                <motion.polygon
                  points="120,56 76,88 120,132"
                  fill="url(#innerTop)"
                  initial={{ scale: 0.4, opacity: 0 }}
                  animate={{ scale: 1, opacity: 1 }}
                  transition={{ duration: 0.9, delay: 0.55, ease: [0.22, 1, 0.36, 1] }}
                />
                <motion.polygon
                  points="120,184 164,152 120,108"
                  fill="url(#innerBot)"
                  initial={{ scale: 0.4, opacity: 0 }}
                  animate={{ scale: 1, opacity: 1 }}
                  transition={{ duration: 0.9, delay: 0.55, ease: [0.22, 1, 0.36, 1] }}
                />

                {/* Crisp 4K Specular Diamond Rim */}
                <polygon
                  points="120,18 222,120 120,222 18,120"
                  stroke="url(#prismRim)"
                  strokeWidth="2.5"
                  fill="none"
                />
              </svg>
            </motion.div>

            {/* Bottom Caption: INTERACTIVE ENTERTAINMENT */}
            <motion.div
              initial={{ opacity: 0, y: 16 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.95, delay: 0.7, ease: [0.22, 1, 0.36, 1] }}
              className="mt-7 text-center"
            >
              <p className="text-2xl md:text-3xl font-light tracking-[0.22em] text-[#00328f] uppercase">
                INTERACTIVE
              </p>
              <p className="text-base md:text-lg font-medium tracking-[0.28em] text-[#00328f]/90 uppercase mt-0.5">
                ENTERTAINMENT <span className="text-[10px] align-top">TM</span>
              </p>
            </motion.div>
          </motion.div>
        ) : (
          /* ================================================================ */
          /* ACT 2: 2026 4K DEEP OBSIDIAN "PrimeStation" 3D MONOLITH STAGE    */
          /* ================================================================ */
          <motion.div
            key="boot-act-2"
            initial={{ opacity: 0, scale: 0.94 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.7, ease: [0.22, 1, 0.36, 1] }}
            className="relative z-10 flex flex-col items-center justify-center select-none"
          >
            {/* 2026 4K 3D Isometric Sculpted PrimeStation P + Prismatic Ribbon Emblem */}
            <motion.div
              initial={{ scale: 0.78, opacity: 0, y: 12 }}
              animate={{ scale: 1, opacity: 1, y: 0 }}
              transition={{ duration: 1.0, ease: [0.16, 1, 0.3, 1] }}
              className="relative w-64 h-56 md:w-72 md:h-60 flex items-center justify-center"
            >
              <svg
                viewBox="0 0 280 230"
                fill="none"
                className="w-full h-full drop-shadow-[0_22px_60px_rgba(0,112,209,0.45)]"
              >
                <defs>
                  <linearGradient id="ps26Red" x1="115" y1="22" x2="178" y2="185" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#ff2e4c" />
                    <stop offset="55%" stopColor="#ef192c" />
                    <stop offset="100%" stopColor="#b91c1c" />
                  </linearGradient>
                  <linearGradient id="ps26Gold" x1="38" y1="145" x2="128" y2="175" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#facc15" />
                    <stop offset="100%" stopColor="#f59e0b" />
                  </linearGradient>
                  <linearGradient id="ps26Teal" x1="72" y1="125" x2="215" y2="168" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#14b8a6" />
                    <stop offset="100%" stopColor="#06b6d4" />
                  </linearGradient>
                  <linearGradient id="ps26Blue" x1="158" y1="132" x2="242" y2="160" gradientUnits="userSpaceOnUse">
                    <stop offset="0%" stopColor="#38bdf8" />
                    <stop offset="100%" stopColor="#1d4ed8" />
                  </linearGradient>
                </defs>

                {/* Floor Sweeping 3D Isometric Prismatic S-Base (Left Golden Loop -> Teal Mid -> Sapphire Right) */}
                <motion.path
                  d="M116 140 L54 160 C34 166 36 184 62 190 C84 195 104 190 120 184 L120 166 L76 180 C66 183 58 178 66 174 L116 157 Z"
                  fill="url(#ps26Gold)"
                  initial={{ opacity: 0, x: -24 }}
                  animate={{ opacity: 1, x: 0 }}
                  transition={{ duration: 0.85, delay: 0.25, ease: [0.22, 1, 0.36, 1] }}
                />
                <motion.path
                  d="M78 134 L118 122 L118 140 L84 151 Z"
                  fill="url(#ps26Teal)"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  transition={{ duration: 0.7, delay: 0.3 }}
                />
                <motion.path
                  d="M158 158 L216 140 C240 133 248 152 222 164 L162 186 L162 168 L206 153 C216 149 212 143 200 147 L158 161 Z"
                  fill="url(#ps26Blue)"
                  initial={{ opacity: 0, x: 24 }}
                  animate={{ opacity: 1, x: 0 }}
                  transition={{ duration: 0.85, delay: 0.32, ease: [0.22, 1, 0.36, 1] }}
                />
                <motion.path
                  d="M158 184 L218 162 L212 178 L158 196 Z"
                  fill="url(#ps26Teal)"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  transition={{ duration: 0.75, delay: 0.38 }}
                />

                {/* Bold Standing 3D Isometric Crimson-Ruby 'P' Monolith */}
                <motion.path
                  d="M122 22 L152 32 C188 44 198 72 194 102 C190 130 170 144 152 138 L152 72 C152 62 146 57 139 55 L139 194 L122 188 Z"
                  fill="url(#ps26Red)"
                  initial={{ y: -26, opacity: 0 }}
                  animate={{ y: 0, opacity: 1 }}
                  transition={{ duration: 0.9, delay: 0.1, ease: [0.16, 1, 0.3, 1] }}
                />
                {/* Crisp 4K Specular Rim Highlight on the 'P' */}
                <path
                  d="M124 25 L150 34 C182 44 192 69 189 96"
                  stroke="rgba(255,255,255,0.48)"
                  strokeWidth="2.5"
                  strokeLinecap="round"
                  fill="none"
                />
              </svg>
            </motion.div>

            {/* PrimeStation Wordmark */}
            <motion.div
              initial={{ opacity: 0, y: 14 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.8, delay: 0.45, ease: [0.22, 1, 0.36, 1] }}
              className="mt-2 text-center"
            >
              <h2 className="text-4xl md:text-5xl font-semibold tracking-[0.06em] text-white">
                Prime<span className="text-sky-300 font-bold">Station</span>
                <span className="text-xs font-normal text-white/60 align-top ml-1">TM</span>
              </h2>
            </motion.div>

            {/* Authentic Classic Credits Typography (Updated to Adam "ad1k4h" Kecskes!) */}
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              transition={{ duration: 0.9, delay: 0.85 }}
              className="mt-7 text-center space-y-1.5"
            >
              <p className="text-sm tracking-[0.24em] text-white/85 uppercase">
                Engineered by
              </p>
              <p className="text-base md:text-lg tracking-[0.16em] text-white font-medium">
                Adam &quot;ad1k4h&quot; Kecskes
              </p>
              <p className="text-xs tracking-[0.34em] text-sky-300/85 pt-3 uppercase">
                PrimeStation 2027 • v{appVersion}
              </p>
              <p className="text-[11px] font-mono tracking-[0.26em] text-white/55 pt-1 uppercase">
                {buildText}
              </p>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Crisp Build Watermark visible across the full unskippable intro */}
      <div
        className={`absolute bottom-7 right-9 text-[11px] font-mono tracking-[0.18em] uppercase select-none ${
          act === 1 ? "text-slate-900/45" : "text-white/40"
        }`}
      >
        v{appVersion} • {buildText}
      </div>
    </motion.div>
  );
};
