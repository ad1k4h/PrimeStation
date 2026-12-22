import React, { useCallback, useEffect, useMemo, useRef } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Download, FolderOpen, HardDrive, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { activateSpatialFocus, focusFirstIn, moveSpatialFocus } from "../input/spatialNav";
import { usePrimeStore } from "../store/usePrimeStore";

export const TorrentDestModal: React.FC = () => {
  const pending = usePrimeStore((s) => s.pendingTorrentImport);
  const closeModal = usePrimeStore((s) => s.closeTorrentImportModal);
  const confirmImport = usePrimeStore((s) => s.confirmTorrentImport);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const settings = usePrimeStore((s) => s.settings);
  const transmission = usePrimeStore((s) => s.transmission);
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);

  const t = getTranslations(settings.language);
  const modalRef = useRef<HTMLDivElement | null>(null);

  const folders = useMemo(() => {
    const def = settings.transmission.downloadDir || transmission.downloadDir;
    const saved = settings.transmission.downloadDirs ?? [];
    return Array.from(new Set([def, ...saved].filter((d): d is string => Boolean(d && d.trim()))));
  }, [settings.transmission.downloadDir, settings.transmission.downloadDirs, transmission.downloadDir]);

  const defaultDir = settings.transmission.downloadDir || transmission.downloadDir || folders[0] || "";

  useEffect(() => {
    if (pending && !fileBrowser) {
      window.setTimeout(() => focusFirstIn(modalRef.current), 50);
    }
  }, [pending, fileBrowser]);

  useConsoleInput(
    86,
    Boolean(pending) && !fileBrowser && !virtualKeyboard,
    useCallback(
      (action) => {
        if (action === "circle") {
          ps5Audio.playBack();
          closeModal();
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(modalRef.current, action);
        } else if (action === "cross") {
          activateSpatialFocus(modalRef.current);
        }
        return true;
      },
      [closeModal],
    ),
  );

  const findFreeSpace = (dirPath: string): string | null => {
    const drives = systemInfo?.drives ?? [];
    const normalized = dirPath.toLowerCase();
    let bestMatch: { len: number; free: number } | null = null;
    for (const drv of drives) {
      const mp = drv.mountPoint.toLowerCase();
      if (normalized.startsWith(mp) && (!bestMatch || mp.length > bestMatch.len)) {
        bestMatch = { len: mp.length, free: drv.availableGb };
      }
    }
    return bestMatch ? `${bestMatch.free} GB ${t.widgets.free}` : null;
  };

  return (
    <AnimatePresence>
      {pending && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={closeModal}
          className="fixed inset-0 z-[136] bg-black/75 backdrop-blur-xl flex items-center justify-center p-8"
        >
          <motion.div
            ref={modalRef}
            initial={{ scale: 0.92, y: 20 }}
            animate={{ scale: 1, y: 0 }}
            exit={{ scale: 0.92, y: 20 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-2xl ps5-glass rounded-[32px] p-8 space-y-5 border border-sky-400/30 shadow-[0_24px_80px_rgba(0,0,0,0.9)]"
          >
            <div className="flex items-start justify-between gap-4">
              <div className="flex items-center gap-3.5 min-w-0">
                <div className="w-12 h-12 rounded-2xl bg-sky-500/25 border border-sky-400/40 flex items-center justify-center text-sky-300 shrink-0">
                  <Download className="w-6 h-6" />
                </div>
                <div className="min-w-0">
                  <h2 className="text-2xl font-semibold text-white">{t.torrents.chooseDestTitle}</h2>
                  <p className="text-xs text-white/60 mt-1">{t.torrents.chooseDestSubtitle}</p>
                  <p className="text-[11px] font-mono text-sky-300/85 truncate mt-1">
                    {pending.label}
                  </p>
                </div>
              </div>
              <button
                onClick={closeModal}
                className="w-10 h-10 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer shrink-0"
              >
                <X className="w-5 h-5" />
              </button>
            </div>

            <div className="space-y-2.5 max-h-[320px] overflow-y-auto no-scrollbar">
              {folders.map((dir) => {
                const isDef = dir === defaultDir;
                const freeStr = findFreeSpace(dir);
                return (
                  <button
                    key={dir}
                    onClick={() => {
                      ps5Audio.playSelect();
                      void confirmImport(dir);
                    }}
                    className="w-full p-4 rounded-2xl bg-white/[0.07] hover:bg-white hover:text-slate-950 border border-white/12 flex items-center justify-between gap-4 text-left transition cursor-pointer group"
                  >
                    <div className="flex items-center gap-3.5 min-w-0">
                      <HardDrive className="w-5 h-5 text-sky-400 group-hover:text-sky-600 shrink-0" />
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="text-sm font-mono font-semibold truncate">{dir}</span>
                          {isDef && (
                            <span className="px-2 py-0.5 rounded-full bg-sky-500/25 group-hover:bg-sky-600 group-hover:text-white text-sky-200 text-[10px] font-bold shrink-0">
                              {t.torrents.defaultFolderBadge}
                            </span>
                          )}
                        </div>
                        {freeStr && (
                          <p className="text-[11px] opacity-65 mt-0.5 tabular-nums">{freeStr}</p>
                        )}
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>

            <div className="flex items-center gap-3 pt-2 border-t border-white/10">
              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  openFileBrowser({
                    title: t.torrents.browseOtherFolder,
                    mode: "folder",
                    onSelect: (pickedDir) => {
                      void confirmImport(pickedDir);
                    },
                  });
                }}
                className="flex-1 h-12 rounded-2xl bg-white/12 hover:bg-white hover:text-slate-950 text-white text-sm font-semibold flex items-center justify-center gap-2 transition cursor-pointer"
              >
                <FolderOpen className="w-4 h-4" />
                <span>{t.torrents.browseOtherFolder}</span>
              </button>
              <button
                onClick={closeModal}
                className="h-12 px-6 rounded-2xl bg-white/8 hover:bg-white/20 text-white text-sm font-semibold transition cursor-pointer"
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
