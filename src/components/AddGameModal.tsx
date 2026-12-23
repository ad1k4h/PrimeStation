import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check, Database, FolderOpen, Gamepad2, Keyboard, Sparkles, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { activateSpatialFocus, focusFirstIn, moveSpatialFocus } from "../input/spatialNav";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { MetadataCandidate } from "../types";

function guessTitleFromExePath(exePath: string): string {
  if (!exePath) return "";
  const normalized = exePath.replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  const fileName = parts[parts.length - 1] ?? "";
  let stem = fileName.replace(/\.(exe|app|lnk|bat|cmd)$/i, "");

  // If executable has a generic launcher name (e.g. shipping/win64/game), prefer parent folder name
  const lower = stem.toLowerCase();
  if (
    parts.length >= 2 &&
    (lower === "game" ||
      lower === "launcher" ||
      lower === "start" ||
      lower.includes("win64-shipping") ||
      lower.includes("shipping"))
  ) {
    for (let i = parts.length - 2; i >= 0; i--) {
      const seg = parts[i];
      const segL = seg.toLowerCase();
      if (!["bin", "binaries", "win64", "win32", "x64", "x86", "shipping"].includes(segL)) {
        stem = seg;
        break;
      }
    }
  }

  return stem
    // Split CamelCase (e.g. DyingLightGame_TheBeast_x64_rwdi -> Dying Light Game The Beast)
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
    .replace(/[-_.]+/g, " ")
    .replace(
      /\b(win64|win32|x64|x86|shipping|rwdi|dx11|dx12|vulkan|retail|game|repack|fitgirl|dodi|rune|codex|elamigos|tenoke|flt)\b/gi,
      "",
    )
    .replace(/\s+/g, " ")
    .trim();
}

export const AddGameModal: React.FC = () => {
  const open = usePrimeStore((s) => s.addGameModalOpen);
  const initialExe = usePrimeStore((s) => s.addGameInitialExe);
  const closeAddGameModal = usePrimeStore((s) => s.closeAddGameModal);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openMetadataPicker = usePrimeStore((s) => s.openMetadataPicker);
  const addGameFromExe = usePrimeStore((s) => s.addGameFromExe);
  const settings = usePrimeStore((s) => s.settings);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const metadataPicker = usePrimeStore((s) => s.metadataPicker);

  const t = getTranslations(settings.language);
  const [exePath, setExePath] = useState("");
  const [gameName, setGameName] = useState("");
  const [selectedMatch, setSelectedMatch] = useState<MetadataCandidate | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const modalRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (open) {
      const nextExe = initialExe || "";
      setExePath(nextExe);
      setGameName(nextExe ? guessTitleFromExePath(nextExe) : "");
      setSelectedMatch(null);
      setSubmitting(false);
      window.setTimeout(() => focusFirstIn(modalRef.current), 60);
    }
  }, [open, initialExe]);

  const handlePickExe = useCallback(() => {
    ps5Audio.playSelect();
    openFileBrowser({
      title: t.addGame.selectExe,
      mode: "file",
      extensionFilter: "exe",
      onSelect: (picked) => {
        setExePath(picked);
        setSelectedMatch(null);
        setGameName((prev) => (prev.trim() ? prev : guessTitleFromExePath(picked)));
      },
    });
  }, [openFileBrowser, t.addGame.selectExe]);

  const handleOpenDbPicker = useCallback(() => {
    ps5Audio.playSelect();
    openMetadataPicker({
      initialQuery: gameName.trim() || guessTitleFromExePath(exePath),
      onSelectCandidate: (cand) => {
        setSelectedMatch(cand);
        setGameName(cand.title);
      },
    });
  }, [openMetadataPicker, gameName, exePath]);

  const handleSubmit = useCallback(async () => {
    if (!exePath.trim() || submitting) return;
    ps5Audio.playSelect();
    setSubmitting(true);
    try {
      await addGameFromExe(exePath.trim(), gameName.trim() || undefined, selectedMatch);
      closeAddGameModal();
    } finally {
      setSubmitting(false);
    }
  }, [exePath, gameName, selectedMatch, submitting, addGameFromExe, closeAddGameModal]);

  useConsoleInput(
    82,
    open && !virtualKeyboard && !fileBrowser && !metadataPicker,
    useCallback(
      (action) => {
        if (action === "circle") {
          ps5Audio.playBack();
          closeAddGameModal();
          return true;
        }
        if (action === "square") {
          handlePickExe();
          return true;
        }
        if (action === "triangle") {
          ps5Audio.playSelect();
          openVirtualKeyboard({
            title: t.addGame.nameLabel,
            initialValue: gameName,
            placeholder: t.addGame.namePlaceholder,
            onSubmit: (v) => setGameName(v.trim()),
          });
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(modalRef.current, action);
          return true;
        }
        if (action === "r2") {
          if (exePath.trim()) void handleSubmit();
          else handlePickExe();
          return true;
        }
        if (action === "cross") {
          if (!activateSpatialFocus(modalRef.current)) {
            if (exePath.trim()) void handleSubmit();
            else handlePickExe();
          }
          return true;
        }
        return true;
      },
      [
        closeAddGameModal,
        handlePickExe,
        openVirtualKeyboard,
        t.addGame.nameLabel,
        t.addGame.namePlaceholder,
        gameName,
        exePath,
        handleSubmit,
      ],
    ),
  );

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={closeAddGameModal}
          className="fixed inset-0 z-[132] bg-black/75 backdrop-blur-xl flex items-center justify-center p-8"
        >
          <motion.div
            ref={modalRef}
            initial={{ scale: 0.92, y: 20 }}
            animate={{ scale: 1, y: 0 }}
            exit={{ scale: 0.92, y: 20 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-2xl ps5-glass rounded-[32px] p-8 space-y-6 border border-white/15 shadow-[0_24px_80px_rgba(0,0,0,0.85)]"
          >
            <div className="flex items-start justify-between gap-4">
              <div className="flex items-center gap-3.5">
                <div className="w-12 h-12 rounded-2xl bg-sky-500/20 border border-sky-400/35 flex items-center justify-center text-sky-300 shrink-0">
                  <Gamepad2 className="w-6 h-6" />
                </div>
                <div>
                  <h2 className="text-2xl font-semibold text-white">{t.addGame.title}</h2>
                  <p className="text-xs text-white/60 mt-1 leading-relaxed max-w-lg">
                    {t.addGame.subtitle}
                  </p>
                </div>
              </div>
              <button
                onClick={closeAddGameModal}
                className="w-10 h-10 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer shrink-0"
              >
                <X className="w-5 h-5" />
              </button>
            </div>

            {/* Step 1: Select Executable (.exe) */}
            <div className="space-y-2">
              <label className="text-xs font-semibold uppercase tracking-wider text-sky-300 block">
                1. {t.addGame.exeLabel}
              </label>
              <div className="p-4 rounded-2xl bg-black/45 border border-white/15 flex items-center justify-between gap-4">
                <div className="min-w-0 flex-1">
                  {exePath ? (
                    <p className="text-xs font-mono text-white/90 break-all">{exePath}</p>
                  ) : (
                    <p className="text-sm text-white/45">{t.addGame.noExeSelected}</p>
                  )}
                </div>
                <button
                  onClick={handlePickExe}
                  className="h-10 px-5 rounded-full bg-white text-slate-950 hover:bg-sky-100 text-xs font-semibold flex items-center gap-2 shrink-0 cursor-pointer transition"
                >
                  <FolderOpen className="w-4 h-4" />
                  <span>{exePath ? t.addGame.changeExe : t.addGame.selectExe}</span>
                </button>
              </div>
            </div>

            {/* Step 2: Specify Game Title for Automatic Cover / Icon / Hero / Trailer Lookup */}
            <div className="space-y-2">
              <label className="text-xs font-semibold uppercase tracking-wider text-sky-300 block">
                2. {t.addGame.nameLabel}
              </label>
              <div className="flex gap-2.5 flex-wrap">
                <input
                  type="text"
                  value={gameName}
                  onChange={(e) => {
                    setGameName(e.target.value);
                    setSelectedMatch(null);
                  }}
                  placeholder={t.addGame.namePlaceholder}
                  className="flex-1 min-w-[200px] h-12 px-4 rounded-2xl bg-black/50 border border-white/20 text-sm text-white placeholder:text-white/35 focus:outline-none focus:border-sky-400"
                />
                <button
                  onClick={() =>
                    openVirtualKeyboard({
                      title: t.addGame.nameLabel,
                      initialValue: gameName,
                      placeholder: t.addGame.namePlaceholder,
                      onSubmit: (v) => {
                        setGameName(v.trim());
                        setSelectedMatch(null);
                      },
                    })
                  }
                  className="h-12 px-4 rounded-2xl bg-white/12 hover:bg-white/22 text-white text-xs font-semibold flex items-center gap-2 shrink-0 cursor-pointer transition"
                >
                  <Keyboard className="w-4 h-4" />
                  <span>{t.hints.keyboard}</span>
                </button>
                <button
                  onClick={handleOpenDbPicker}
                  className="h-12 px-4 rounded-2xl bg-sky-500/20 hover:bg-sky-500/35 border border-sky-400/35 text-sky-200 text-xs font-semibold flex items-center gap-2 shrink-0 cursor-pointer transition"
                >
                  <Database className="w-4 h-4" />
                  <span>{t.addGame.searchDbBtn}</span>
                </button>
              </div>
              {selectedMatch && (
                <div className="flex items-center gap-3 px-3.5 py-2.5 rounded-2xl bg-emerald-500/15 border border-emerald-400/35 text-xs text-emerald-200">
                  {selectedMatch.coverUrl && (
                    <img
                      src={resolveAssetUrl(selectedMatch.coverUrl) || selectedMatch.coverUrl}
                      alt={selectedMatch.title}
                      className="w-16 h-8 rounded-lg object-cover border border-white/15 shrink-0"
                    />
                  )}
                  <Check className="w-4 h-4 text-emerald-300 shrink-0" />
                  <div className="min-w-0 flex-1">
                    <span className="font-semibold text-white truncate block">{selectedMatch.title}</span>
                    <span className="text-[11px] text-emerald-200/80 uppercase">
                      {t.addGame.matchedBadge} • {selectedMatch.provider} #{selectedMatch.externalId}
                    </span>
                  </div>
                </div>
              )}
              <p className="text-[11px] text-white/50">{t.addGame.autoHint}</p>
            </div>

            {/* Actions */}
            <div className="flex items-center gap-3 pt-2">
              <button
                onClick={() => void handleSubmit()}
                disabled={!exePath.trim() || submitting}
                className="flex-1 h-12 rounded-2xl bg-white hover:bg-sky-100 text-slate-950 font-semibold text-sm flex items-center justify-center gap-2 disabled:opacity-40 cursor-pointer transition shadow-lg"
              >
                <Sparkles className={`w-4 h-4 ${submitting ? "animate-spin" : ""}`} />
                <span>{submitting ? t.addGame.adding : t.addGame.submit}</span>
              </button>
              <button
                onClick={closeAddGameModal}
                className="h-12 px-6 rounded-2xl bg-white/10 hover:bg-white/20 text-white text-sm font-semibold cursor-pointer transition"
              >
                {t.common.cancel}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
