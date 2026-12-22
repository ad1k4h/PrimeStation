import React, { useEffect, useRef } from "react";
import { AnimatePresence, motion } from "framer-motion";

interface AmbientBackdropProps {
  heroUrl: string | null;
  accentColor: string;
  dimmed?: boolean;
  paused?: boolean;
}

export const AmbientBackdrop: React.FC<AmbientBackdropProps> = ({
  heroUrl,
  accentColor,
  dimmed = false,
  paused = false,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  // Subtle PS5 golden-blue floating light dust particles
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || paused) return;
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

    const particles = Array.from({ length: 42 }, (_, i) => ({
      x: Math.random() * width,
      y: Math.random() * height,
      r: 0.9 + Math.random() * 2.4,
      vx: (Math.random() - 0.5) * 0.22,
      vy: -0.08 - Math.random() * 0.24,
      phase: Math.random() * Math.PI * 2,
      warm: i % 3 === 0,
    }));

    const render = (t: number) => {
      ctx.clearRect(0, 0, width, height);
      for (const p of particles) {
        p.x += p.vx + Math.sin(t * 0.0004 + p.phase) * 0.12;
        p.y += p.vy;
        if (p.y < -20) {
          p.y = height + 20;
          p.x = Math.random() * width;
        }
        if (p.x < -20) p.x = width + 20;
        if (p.x > width + 20) p.x = -20;

        const alpha = 0.12 + 0.24 * (0.5 + 0.5 * Math.sin(t * 0.0012 + p.phase));
        ctx.beginPath();
        ctx.arc(p.x, p.y, p.r, 0, Math.PI * 2);
        ctx.fillStyle = p.warm
          ? `rgba(255, 226, 178, ${alpha.toFixed(3)})`
          : `rgba(148, 210, 255, ${alpha.toFixed(3)})`;
        ctx.fill();
      }
      rafId = requestAnimationFrame(render);
    };
    rafId = requestAnimationFrame(render);

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("resize", onResize);
    };
  }, [paused]);

  return (
    <div className="fixed inset-0 z-0 overflow-hidden pointer-events-none bg-[#05070e]">
      {/* Dynamic full-bleed cross-fading HD Hero Artwork */}
      <AnimatePresence mode="sync">
        {heroUrl ? (
          <motion.div
            key={heroUrl}
            initial={{ opacity: 0, scale: 1.06 }}
            animate={{ opacity: dimmed ? 0.26 : 0.72, scale: 1.0 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.75, ease: [0.22, 1, 0.36, 1] }}
            className="absolute inset-0 bg-cover bg-center"
            style={{ backgroundImage: `url("${heroUrl}")` }}
          />
        ) : (
          <motion.div
            key="default-ps5-wave"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.7 }}
            className="absolute inset-0"
            style={{
              background: `radial-gradient(ellipse 90% 70% at 72% 28%, ${accentColor}44 0%, transparent 62%), radial-gradient(ellipse 80% 60% at 20% 82%, #1e3a8a55 0%, transparent 60%), linear-gradient(155deg, #060a16 0%, #0b1326 48%, #04060d 100%)`,
            }}
          />
        )}
      </AnimatePresence>

      {/* Dynamic Accent Color Glow Wash */}
      <div
        className="absolute inset-0 transition-all duration-700"
        style={{
          background: `radial-gradient(circle at 78% 18%, ${accentColor}30 0%, transparent 52%)`,
        }}
      />

      {/* Cinematic PS5 multi-directional contrast gradients */}
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(180deg, rgba(5,7,14,0.72) 0%, rgba(5,7,14,0.18) 28%, rgba(5,7,14,0.45) 62%, rgba(5,7,14,0.96) 100%)",
        }}
      />
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(90deg, rgba(5,7,14,0.88) 0%, rgba(5,7,14,0.42) 45%, rgba(5,7,14,0.12) 100%)",
        }}
      />

      {/* Floating bokeh light dust canvas */}
      <canvas
        ref={canvasRef}
        className="absolute inset-0 w-full h-full opacity-75"
      />
    </div>
  );
};
