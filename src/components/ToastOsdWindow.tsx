import React, { useEffect, useState } from "react";
import { AnimatePresence } from "framer-motion";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { OsdToastPayload } from "../types";
import { PrimeToastCard } from "./PrimeToastCard";

/**
 * Transparent Topmost Click-Through Shadowless In-Game Toast OSD Window (`#/toast-osd`).
 * Renders the EXACT same `<PrimeToastCard />` component used inside PrimeStation's main UI —
 * zero drop shadow, zero rectangular window artifacts, instant 0ms slide-in over fullscreen games!
 */
export const ToastOsdWindow: React.FC = () => {
  const [toast, setToast] = useState<OsdToastPayload | null>(null);

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    const root = document.getElementById("root");
    if (root) root.style.background = "transparent";

    let hideTimer: number | null = null;
    let lastShownId = 0;
    const schedule = (payload: OsdToastPayload) => {
      if (payload.id <= lastShownId) return;
      lastShownId = payload.id;
      setToast(payload);
      if (hideTimer !== null) window.clearTimeout(hideTimer);
      hideTimer = window.setTimeout(() => {
        setToast(null);
      }, Math.max(2200, payload.durationMs || 3600));
    };

    void invoke<OsdToastPayload | null>("get_latest_osd_toast_cmd")
      .then((latest) => {
        if (latest) schedule(latest);
      })
      .catch(() => {});

    let unlisten: (() => void) | null = null;
    void listen<OsdToastPayload>("osd-toast", (ev) => {
      if (ev.payload) schedule(ev.payload);
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (hideTimer !== null) window.clearTimeout(hideTimer);
      if (unlisten) unlisten();
    };
  }, []);

  return (
    <div className="w-screen h-screen bg-transparent overflow-hidden p-0 pointer-events-none select-none flex items-start justify-end">
      <div className="w-[405px]">
        <AnimatePresence mode="wait">
          {toast && (
            <PrimeToastCard
              key={toast.id}
              id={toast.id}
              title={toast.title}
              subtitle={toast.subtitle}
              kind={toast.kind}
              tier={toast.tier}
              showGuideHint={toast.showGuideHint}
              glyphFamily={toast.glyphFamily}
              language={toast.language}
              durationSec={(toast.durationMs || 3600) / 1000}
              tagOverride={toast.tag || undefined}
            />
          )}
        </AnimatePresence>
      </div>
    </div>
  );
};
