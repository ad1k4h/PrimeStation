import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { controllerBus, useConsoleInput } from "../input/controllerEngine";
import { usePrimeStore } from "../store/usePrimeStore";

/**
 * OLED Burn-in Protection Overlay:
 * - Default OFF (opt-in via First-Run / Patch Setup or Settings).
 * - Never activates while a game is running (`!runningGame`).
 * - After `idleMinutes` of zero controller/mouse/keyboard activity in the menu,
 *   either softly dims the screen or enters a true-black shifting clock screensaver
 *   to protect 4K OLED TVs from static UI burn-in.
 * - Wakes instantaneously on any controller button, stick, mouse move, or keypress!
 */
export const OledBurnInOverlay: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const bootComplete = usePrimeStore((s) => s.bootComplete);

  const cfg = settings.oledProtection;
  const enabled = Boolean(cfg?.enabled && bootComplete && !runningGame);
  const idleMs = Math.max(1, cfg?.idleMinutes ?? 5) * 60_000;
  const mode = cfg?.mode ?? "screensaver";
  const dimOpacity = Math.max(30, Math.min(96, cfg?.dimOpacity ?? 84)) / 100;
  const pixelShift = cfg?.pixelShift ?? true;

  const [sleeping, setSleeping] = useState(false);
  const [clockPos, setClockPos] = useState({ x: 50, y: 50 });
  const [timeStr, setTimeStr] = useState("");
  const lastActivityRef = useRef<number>(Date.now());

  const wake = useCallback(() => {
    lastActivityRef.current = Date.now();
    setSleeping((was) => (was ? false : was));
  }, []);

  // Reset cleanly whenever disabled or a game starts
  useEffect(() => {
    if (!enabled) {
      setSleeping(false);
      lastActivityRef.current = Date.now();
      return;
    }

    const onDomActivity = () => {
      lastActivityRef.current = Date.now();
      setSleeping(false);
    };

    window.addEventListener("mousemove", onDomActivity, { passive: true });
    window.addEventListener("mousedown", onDomActivity, { passive: true });
    window.addEventListener("keydown", onDomActivity, { passive: true });
    window.addEventListener("wheel", onDomActivity, { passive: true });

    // Also track DualSense/Xbox button & stick input from controllerBus!
    const unsubAction = controllerBus.subscribe(0, () => {
      lastActivityRef.current = Date.now();
      return false;
    });
    const unsubStick = controllerBus.subscribeSticks((st) => {
      if (Math.abs(st.lx) > 0.25 || Math.abs(st.ly) > 0.25 || st.l2 > 0.25 || st.r2 > 0.25) {
        lastActivityRef.current = Date.now();
        setSleeping(false);
      }
    });

    const timer = window.setInterval(() => {
      if (Date.now() - lastActivityRef.current >= idleMs) {
        setSleeping(true);
      }
    }, 3000);

    return () => {
      window.removeEventListener("mousemove", onDomActivity);
      window.removeEventListener("mousedown", onDomActivity);
      window.removeEventListener("keydown", onDomActivity);
      window.removeEventListener("wheel", onDomActivity);
      unsubAction();
      unsubStick();
      window.clearInterval(timer);
    };
  }, [enabled, idleMs]);

  // Consume the wake button press cleanly at top priority (120) so waking never accidentally clicks UI!
  useConsoleInput(
    120,
    sleeping,
    useCallback(() => {
      wake();
      return true;
    }, [wake]),
  );

  // Update OLED clock & gently shift position every 15s to prevent static pixel wear
  useEffect(() => {
    if (!sleeping) return;
    const tick = () => {
      const now = new Date();
      setTimeStr(
        now.toLocaleTimeString(settings.language === "hu" ? "hu-HU" : "en-US", {
          hour: "2-digit",
          minute: "2-digit",
          hour12: !(settings.appearance?.clock24h ?? true),
        }),
      );
      if (pixelShift) {
        setClockPos({
          x: 18 + Math.round(Math.random() * 64),
          y: 22 + Math.round(Math.random() * 56),
        });
      }
    };
    tick();
    const id = window.setInterval(tick, 15_000);
    return () => window.clearInterval(id);
  }, [sleeping, pixelShift, settings.language, settings.appearance?.clock24h]);

  return (
    <AnimatePresence>
      {sleeping && (
        <motion.div
          key="oled-saver"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.7 }}
          onClick={wake}
          className="fixed inset-0 z-[200] select-none cursor-none"
          style={{
            backgroundColor:
              mode === "screensaver" ? "#000000" : `rgba(0, 0, 0, ${dimOpacity})`,
          }}
        >
          {mode === "screensaver" && (
            <motion.div
              animate={{
                left: `${clockPos.x}%`,
                top: `${clockPos.y}%`,
              }}
              transition={{ duration: 2.2, ease: "easeInOut" }}
              className="absolute -translate-x-1/2 -translate-y-1/2 text-center pointer-events-none"
            >
              <p className="text-5xl font-extralight tracking-[0.14em] text-white/25 tabular-nums">
                {timeStr}
              </p>
              <p className="text-[11px] uppercase tracking-[0.36em] text-sky-300/22 mt-2 font-semibold">
                PrimeStation • OLED Care
              </p>
            </motion.div>
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
};
