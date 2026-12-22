import React, { useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { PSButtonGlyph } from "./PS5Icons";

interface BootSplashProps {
  onFinish: () => void;
}

/**
 * PlayStation 5–inspired cinematic boot sequence:
 * 1. Flowing sapphire & gold bokeh particle wave on 60 FPS Canvas
 * 2. Sculpted PrimeStation Logo animated vector stroke reveal + light flare sweep
 * 3. Iconic rising PS5 harmonic chord + v1.0.0 badge + creator copyright signature
 */
export const BootSplash: React.FC<BootSplashProps> = ({ onFinish }) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [stage, setStage] = useState<0 | 1 | 2>(0);

  useEffect(() => {
    ps5Audio.playStartup();
    const t1 = window.setTimeout(() => setStage(1), 550);
    const t2 = window.setTimeout(() => setStage(2), 1450);
    const tEnd = window.setTimeout(() => onFinish(), 3900);
    return () => {
      clearTimeout(t1);
      clearTimeout(t2);
      clearTimeout(tEnd);
    };
  }, [onFinish]);

  useConsoleInput(120, true, (action) => {
    if (action === "cross" || action === "circle" || action === "ps") {
      onFinish();
    }
    return true;
  });

  // Flowing golden-blue PS5 boot stardust wave
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let rafId = 0;
    const w = (canvas.width = window.innerWidth);
    const h = (canvas.height = window.innerHeight);

    const sparks = Array.from({ length: 130 }, (_, i) => ({
      x: Math.random() * w,
      y: h * 0.5 + (Math.random() - 0.5) * h * 0.65,
      r: 0.8 + Math.random() * 2.8,
      speed: 0.6 + Math.random() * 1.8,
      amp: 24 + Math.random() * 68,
      phase: Math.random() * Math.PI * 2,
      gold: i % 3 === 0,
    }));

    const start = performance.now();
    const draw = (now: number) => {
      const elapsed = (now - start) * 0.001;
      ctx.clearRect(0, 0, w, h);

      // Soft sweeping PS5 ribbon aura
      const grad = ctx.createRadialGradient(
        w * 0.5 + Math.sin(elapsed * 0.7) * 80,
        h * 0.48,
        10,
        w * 0.5,
        h * 0.5,
        Math.max(w, h) * 0.62,
      );
      grad.addColorStop(0, "rgba(0, 112, 209, 0.34)");
      grad.addColorStop(0.35, "rgba(56, 189, 248, 0.14)");
      grad.addColorStop(0.62, "rgba(251, 191, 36, 0.08)");
      grad.addColorStop(1, "rgba(4, 6, 13, 0)");
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, w, h);

      for (const s of sparks) {
        s.x += s.speed * (1.2 + Math.sin(elapsed * 1.4 + s.phase) * 0.3);
        if (s.x > w + 20) s.x = -20;
        const yOff = Math.sin(s.x * 0.0045 + elapsed * 1.5 + s.phase) * s.amp;
        const alpha = (0.2 + 0.55 * (0.5 + 0.5 * Math.sin(elapsed * 2.4 + s.phase))) * Math.min(1, elapsed * 1.1);

        ctx.beginPath();
        ctx.arc(s.x, s.y + yOff, s.r, 0, Math.PI * 2);
        ctx.fillStyle = s.gold
          ? `rgba(253, 224, 155, ${alpha.toFixed(3)})`
          : `rgba(125, 211, 252, ${alpha.toFixed(3)})`;
        ctx.fill();
      }

      rafId = requestAnimationFrame(draw);
    };
    rafId = requestAnimationFrame(draw);

    return () => cancelAnimationFrame(rafId);
  }, []);

  return (
    <motion.div
      initial={{ opacity: 1 }}
      exit={{ opacity: 0, scale: 1.05 }}
      transition={{ duration: 0.75, ease: [0.22, 1, 0.36, 1] }}
      onClick={onFinish}
      className="fixed inset-0 z-[200] flex flex-col items-center justify-center bg-[#03050b] overflow-hidden cursor-pointer"
    >
      <canvas ref={canvasRef} className="absolute inset-0 w-full h-full" />

      {/* Horizontal prismatic light-streak flare */}
      <motion.div
        initial={{ scaleX: 0, opacity: 0 }}
        animate={{ scaleX: [0, 1.2, 0.4], opacity: [0, 0.9, 0] }}
        transition={{ duration: 2.3, delay: 0.25, ease: "easeInOut" }}
        className="absolute w-[82vw] h-[2px] bg-gradient-to-r from-transparent via-sky-200 to-transparent shadow-[0_0_28px_rgba(125,211,252,0.95)]"
      />

      {/* Sculpted Animated PrimeStation Emblem */}
      <div className="relative z-10 flex flex-col items-center">
        <motion.div
          initial={{ scale: 0.72, opacity: 0 }}
          animate={{ scale: 1, opacity: 1 }}
          transition={{ duration: 1.0, ease: [0.22, 1, 0.36, 1] }}
          className="relative w-32 h-32 rounded-[34px] flex items-center justify-center bg-gradient-to-b from-white/[0.09] to-white/[0.02] border border-white/18 shadow-[0_0_90px_rgba(0,112,209,0.58)] backdrop-blur-xl"
        >
          {/* Outer rotating orbital ring */}
          <motion.div
            animate={{ rotate: 360 }}
            transition={{ duration: 14, repeat: Infinity, ease: "linear" }}
            className="absolute -inset-3 rounded-[40px] border border-sky-400/25"
          />

          <svg viewBox="0 0 80 80" fill="none" className="w-22 h-22">
            <defs>
              <linearGradient id="bootMonolith" x1="12" y1="10" x2="68" y2="70" gradientUnits="userSpaceOnUse">
                <stop stopColor="#ffffff" />
                <stop offset="0.55" stopColor="#bae6fd" />
                <stop offset="1" stopColor="#38bdf8" />
              </linearGradient>
            </defs>
            {/* Outer geometric diamond-shield frame */}
            <motion.path
              d="M40 6L70 23V57L40 74L10 57V23L40 6Z"
              stroke="rgba(125, 211, 252, 0.35)"
              strokeWidth="2"
              initial={{ pathLength: 0, opacity: 0 }}
              animate={{ pathLength: 1, opacity: 1 }}
              transition={{ duration: 1.15, ease: "easeInOut" }}
            />
            {/* Bold iconic P monolith */}
            <motion.path
              d="M24 62V19H43.5C52.8 19 58.5 24.4 58.5 32.8C58.5 41.2 52.8 46.6 43.5 46.6H24"
              stroke="url(#bootMonolith)"
              strokeWidth="6.6"
              strokeLinecap="round"
              strokeLinejoin="round"
              initial={{ pathLength: 0 }}
              animate={{ pathLength: 1 }}
              transition={{ duration: 1.05, delay: 0.15, ease: [0.22, 1, 0.36, 1] }}
            />
            {/* Signature PS5 blue sweeping energy slash */}
            <motion.path
              d="M41 48L60 62"
              stroke="#38bdf8"
              strokeWidth="6"
              strokeLinecap="round"
              initial={{ pathLength: 0, opacity: 0 }}
              animate={{ pathLength: 1, opacity: 1 }}
              transition={{ duration: 0.65, delay: 0.75, ease: "easeOut" }}
            />
          </svg>
        </motion.div>

        {/* Wordmark + v1.0.0 */}
        <motion.div
          initial={{ opacity: 0, y: 20, letterSpacing: "0.45em" }}
          animate={
            stage >= 1
              ? { opacity: 1, y: 0, letterSpacing: "0.26em" }
              : { opacity: 0, y: 20 }
          }
          transition={{ duration: 0.85, ease: [0.22, 1, 0.36, 1] }}
          className="mt-8 text-center"
        >
          <h1 className="text-4xl md:text-5xl font-light text-white uppercase">
            Prime<span className="font-semibold text-sky-300">Station</span>
          </h1>
          <div className="mt-3 flex items-center justify-center gap-3">
            <span className="text-[11px] tracking-[0.42em] uppercase text-sky-100/70">
              Beyond Console Gaming
            </span>
            <span className="px-2.5 py-0.5 rounded-full bg-sky-500/20 border border-sky-400/40 text-[10px] font-semibold tracking-widest text-sky-200">
              v1.0.0
            </span>
          </div>
        </motion.div>
      </div>

      {/* Bottom copyright & skip hint */}
      <motion.div
        initial={{ opacity: 0 }}
        animate={{ opacity: stage >= 2 ? 0.72 : 0 }}
        transition={{ duration: 0.6 }}
        className="absolute bottom-9 inset-x-0 flex flex-col items-center gap-2.5"
      >
        <p className="text-xs tracking-[0.16em] text-white/75">
          PrimeStation 2027 © Adam &quot;ad1k4h&quot; Kecskes
        </p>
        <div className="flex items-center gap-2 text-[11px] text-white/45">
          <PSButtonGlyph button="cross" />
          <span>Skip</span>
        </div>
      </motion.div>
    </motion.div>
  );
};
