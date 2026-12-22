import React from "react";
import { PSButtonGlyph, type PSButtonType } from "./PS5Icons";

export interface HintItem {
  button: PSButtonType;
  label: string;
}

export const BottomHintBar: React.FC<{ hints: HintItem[] }> = ({ hints }) => {
  return (
    <div className="fixed bottom-5 right-9 z-30 flex items-center gap-5 px-4 py-2 rounded-full bg-black/45 backdrop-blur-xl border border-white/10 pointer-events-none">
      {hints.map((h, i) => (
        <div key={`${h.button}-${i}`} className="flex items-center gap-2 text-xs text-white/85">
          <PSButtonGlyph button={h.button} />
          <span className="font-medium tracking-wide">{h.label}</span>
        </div>
      ))}
    </div>
  );
};
