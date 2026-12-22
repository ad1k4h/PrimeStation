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

  // Next-gen PS5 silky volumetric light ribbons + multi-depth golden-sapphire bokeh stardust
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

    const particles = Array.from({ length: 64 }, (_, i) => {
      const depth = i % 3 === 0 ? 1.5 : i % 3 === 1 ? 1.0 : 0.6;
      return {
        x: Math.random() * width,
        y: Math.random() * height,
        r: (0.8 + Math.random() * 2.5) * depth,
        vx: (Math.random() - 0.5) * 0.24 * depth,
        vy: (-0.07 - Math.random() * 0.26) * depth,
        phase: Math.random() * Math.PI * 2,
        warm: i % 3 === 0,
        bokeh: i % 7 === 0,
      };
    });

    const render = (t: number) => {
      ctx.clearRect(0, 0, width, height);

      // Subtle fluid PS5 volumetric silk ribbons when no hero photo dominates
      if (!heroUrl) {
        for (let r = 0; r < 3; r++) {
          ctx.beginPath();
          const baseY = height * (0.38 + r * 0.16);
          const amp = 34 + r * 14;
          const speed = 0.00032 + r * 0.00011;
          ctx.moveTo(0, baseY);
          for (let x = 0; x <= width; x += 60) {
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
          if (r === 0) {
            grad.addColorStop(0, "rgba(56, 189, 248, 0.065)");
            grad.addColorStop(0.55, "rgba(0, 112, 209, 0.025)");
            grad.addColorStop(1, "rgba(5, 7, 14, 0)");
          } else if (r === 1) {
            grad.addColorStop(0, "rgba(255, 220, 165, 0.042)");
            grad.addColorStop(0.5, "rgba(99, 102, 241, 0.022)");
            grad.addColorStop(1, "rgba(5, 7, 14, 0)");
          } else {
            grad.addColorStop(0, "rgba(125, 211, 252, 0.05)");
            grad.addColorStop(1, "rgba(5, 7, 14, 0)");
          }
          ctx.fillStyle = grad;
          ctx.fill();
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
        const alpha = p.bokeh ? 0.05 + 0.09 * twinkle : 0.14 + 0.3 * twinkle;
        const radius = p.bokeh ? p.r * 3.6 : p.r;

        if (p.bokeh) {
          const g = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, radius);
          g.addColorStop(
            0,
            p.warm
              ? `rgba(255, 224, 174, ${alpha.toFixed(3)})`
              : `rgba(125, 211, 252, ${alpha.toFixed(3)})`,
          );
          g.addColorStop(1, "rgba(0,0,0,0)");
          ctx.fillStyle = g;
          ctx.beginPath();
          ctx.arc(p.x, p.y, radius, 0, Math.PI * 2);
          ctx.fill();
        } else {
          ctx.beginPath();
          ctx.arc(p.x, p.y, radius, 0, Math.PI * 2);
          ctx.fillStyle = p.warm
            ? `rgba(255, 228, 184, ${alpha.toFixed(3)})`
            : `rgba(154, 214, 255, ${alpha.toFixed(3)})`;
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
  }, [paused, heroUrl]);

  return (
    <div className="fixed inset-0 z-0 overflow-hidden pointer-events-none bg-[#05070e]">
      {/* Dynamic full-bleed cross-fading HD Hero Artwork with slow Ken Burns breath */}
      <AnimatePresence mode="sync">
        {heroUrl ? (
          <motion.div
            key={heroUrl}
            initial={{ opacity: 0, scale: 1.08 }}
            animate={{ opacity: dimmed ? 0.26 : 0.76, scale: 1.01 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.85, ease: [0.22, 1, 0.36, 1] }}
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
              background: `radial-gradient(ellipse 92% 72% at 74% 24%, ${accentColor}4d 0%, transparent 62%), radial-gradient(ellipse 80% 62% at 18% 82%, #1e3a8a60 0%, transparent 60%), linear-gradient(155deg, #050914 0%, #0c162d 46%, #03050c 100%)`,
            }}
          />
        )}
      </AnimatePresence>

      {/* Breathing Dynamic Accent Color Glow Wash */}
      <motion.div
        animate={{ opacity: [0.65, 1, 0.65] }}
        transition={{ duration: 6.5, repeat: Infinity, ease: "easeInOut" }}
        className="absolute inset-0 transition-colors duration-700"
        style={{
          background: `radial-gradient(circle at 78% 18%, ${accentColor}38 0%, transparent 55%)`,
        }}
      />

      {/* Cinematic PS5 multi-directional contrast gradients */}
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(180deg, rgba(5,7,14,0.72) 0%, rgba(5,7,14,0.16) 28%, rgba(5,7,14,0.44) 62%, rgba(5,7,14,0.96) 100%)",
        }}
      />
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(90deg, rgba(5,7,14,0.88) 0%, rgba(5,7,14,0.4) 45%, rgba(5,7,14,0.12) 100%)",
        }}
      />

      {/* Volumetric light ribbons + bokeh dust canvas */}
      <canvas ref={canvasRef} className="absolute inset-0 w-full h-full opacity-85" />
    </div>
  );
};
