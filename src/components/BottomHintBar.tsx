import React from "react";
import { usePrimeStore } from "../store/usePrimeStore";
import { PSButtonGlyph, type PSButtonType } from "./PS5Icons";

export interface HintItem {
  button: PSButtonType;
  label: string;
}

export const BottomHintBar: React.FC<{ hints: HintItem[] }> = ({ hints }) => {
  const setControlCenterOpen = usePrimeStore((s) => s.setControlCenterOpen);
  const openPowerMenu = usePrimeStore((s) => s.openPowerMenu);

  return (
    <div className="fixed bottom-5 right-9 z-30 flex items-center gap-4 px-4 py-2 rounded-full bg-black/45 backdrop-blur-xl border border-white/10">
      {hints.map((h, i) =>
        h.button === "ps" ? (
          <button
            key={`${h.button}-${i}`}
            onClick={() => setControlCenterOpen(true)}
            className="flex items-center gap-2 text-xs text-white/90 hover:text-sky-300 transition cursor-pointer"
            title={h.label}
          >
            <PSButtonGlyph button={h.button} />
            <span className="font-medium tracking-wide">{h.label}</span>
          </button>
        ) : (
          <div
            key={`${h.button}-${i}`}
            className="flex items-center gap-2 text-xs text-white/85 pointer-events-none"
          >
            <PSButtonGlyph button={h.button} />
            <span className="font-medium tracking-wide">{h.label}</span>
          </div>
        ),
      )}
      <button
        onClick={() => openPowerMenu()}
        className="pl-3 ml-1 border-l border-white/15 text-xs font-medium text-white/75 hover:text-rose-300 transition cursor-pointer"
        title="Power / Exit"
      >
        ⏻
      </button>
    </div>
  );
};
