import React, { useEffect } from "react";
import { motion } from "framer-motion";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { PrimeLogo } from "./PS5Icons";

interface BootSplashProps {
  onFinish: () => void;
}

export const BootSplash: React.FC<BootSplashProps> = ({ onFinish }) => {
  useEffect(() => {
    ps5Audio.playStartup();
    const timer = window.setTimeout(() => {
      onFinish();
    }, 2600);
    return () => clearTimeout(timer);
  }, [onFinish]);

  useConsoleInput(120, true, (action) => {
    if (action === "cross" || action === "circle" || action === "ps") {
      onFinish();
    }
    return true;
  });

  return (
    <motion.div
      initial={{ opacity: 1 }}
      exit={{ opacity: 0, scale: 1.04 }}
      transition={{ duration: 0.65, ease: [0.22, 1, 0.36, 1] }}
      onClick={onFinish}
      className="fixed inset-0 z-[200] flex flex-col items-center justify-center bg-[#04060d] overflow-hidden cursor-pointer"
    >
      {/* Golden-Cobalt PS5 wave aura */}
      <motion.div
        initial={{ opacity: 0, scale: 0.7 }}
        animate={{ opacity: 1, scale: 1.15 }}
        transition={{ duration: 2.2, ease: "easeOut" }}
        className="absolute w-[820px] h-[820px] rounded-full blur-[130px]"
        style={{
          background:
            "radial-gradient(circle, rgba(0,112,209,0.45) 0%, rgba(56,189,248,0.18) 38%, rgba(251,191,36,0.08) 64%, transparent 78%)",
        }}
      />

      {/* Sweeping light beam */}
      <motion.div
        initial={{ x: "-60%", opacity: 0 }}
        animate={{ x: "60%", opacity: [0, 0.55, 0] }}
        transition={{ duration: 2.1, ease: "easeInOut" }}
        className="absolute w-[70vw] h-[2px] bg-gradient-to-r from-transparent via-sky-300 to-transparent blur-[2px]"
      />

      <motion.div
        initial={{ opacity: 0, y: 18, scale: 0.92 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        transition={{ duration: 0.9, ease: [0.22, 1, 0.36, 1] }}
        className="relative flex flex-col items-center gap-5"
      >
        <div className="p-5 rounded-3xl bg-white/[0.04] border border-white/12 shadow-[0_0_60px_rgba(0,112,209,0.45)]">
          <PrimeLogo className="w-20 h-20" />
        </div>
        <div className="text-center">
          <h1 className="text-4xl md:text-5xl font-light tracking-[0.28em] text-white uppercase">
            Prime<span className="font-semibold text-sky-300">Station</span>
          </h1>
          <motion.p
            initial={{ opacity: 0 }}
            animate={{ opacity: 0.65 }}
            transition={{ delay: 0.55, duration: 0.7 }}
            className="mt-2.5 text-xs tracking-[0.42em] uppercase text-sky-100/75"
          >
            Beyond Console Gaming
          </motion.p>
        </div>
      </motion.div>
    </motion.div>
  );
};
