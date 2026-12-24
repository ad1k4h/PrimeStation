import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Check,
  CheckSquare,
  Download,
  FileText,
  FolderOpen,
  HardDrive,
  Loader2,
  Square,
  X,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
  resetSpatialMemory,
} from "../input/spatialNav";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { TorrentInspectInfo } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

function formatFileSize(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let val = bytes;
  let u = 0;
  while (val >= 1024 && u < units.length - 1) {
    val /= 1024;
    u += 1;
  }
  return `${val.toFixed(u >= 2 ? 2 : 0)} ${units[u]}`;
}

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
  const isHu = settings.language === "hu";
  const modalRef = useRef<HTMLDivElement | null>(null);

  const folders = useMemo(() => {
    const def = settings.transmission.downloadDir || transmission.downloadDir;
    const saved = settings.transmission.downloadDirs ?? [];
    return Array.from(new Set([def, ...saved].filter((d): d is string => Boolean(d && d.trim()))));
  }, [settings.transmission.downloadDir, settings.transmission.downloadDirs, transmission.downloadDir]);

  const defaultDir =
    settings.transmission.downloadDir || transmission.downloadDir || folders[0] || "";

  const [selectedDir, setSelectedDir] = useState<string>(defaultDir);
  const [inspectInfo, setInspectInfo] = useState<TorrentInspectInfo | null>(null);
  const [inspectLoading, setInspectLoading] = useState(false);
  const [selectedFiles, setSelectedFiles] = useState<Set<number>>(new Set());

  // Inspect .torrent metadata immediately when a .torrent file arrives (from nCore/Browser or + .torrent!)
  useEffect(() => {
    if (!pending) {
      setInspectInfo(null);
      setSelectedFiles(new Set());
      return;
    }
    setSelectedDir(defaultDir);

    if (pending.kind === "file" && isTauriRuntime()) {
      setInspectLoading(true);
      setInspectInfo(null);
      void api
        .transmissionInspectTorrentFile(pending.value)
        .then((info) => {
          setInspectInfo(info);
          setSelectedFiles(new Set(info.files.map((f) => f.index)));
        })
        .catch(() => {
          setInspectInfo(null);
          setSelectedFiles(new Set());
        })
        .finally(() => {
          setInspectLoading(false);
        });
    } else {
      setInspectInfo(null);
      setInspectLoading(false);
      setSelectedFiles(new Set());
    }
  }, [pending, defaultDir]);

  useEffect(() => {
    if (pending && !fileBrowser) {
      window.setTimeout(() => {
        resetSpatialMemory(modalRef.current);
        focusFirstIn(modalRef.current);
      }, 60);
    }
  }, [pending, fileBrowser, inspectLoading]);

  const selectedBytes = useMemo(() => {
    if (!inspectInfo) return 0;
    return inspectInfo.files
      .filter((f) => selectedFiles.has(f.index))
      .reduce((acc, f) => acc + f.size, 0);
  }, [inspectInfo, selectedFiles]);

  const toggleFile = (idx: number) => {
    ps5Audio.playMove();
    setSelectedFiles((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });
  };

  const handleStartDownload = useCallback(() => {
    if (!pending) return;
    const dir = selectedDir || defaultDir;
    const onlyFiles =
      inspectInfo && inspectInfo.files.length > 0
        ? inspectInfo.files
            .filter((f) => selectedFiles.has(f.index))
            .map((f) => f.index)
        : undefined;
    if (inspectInfo && inspectInfo.files.length > 0 && (!onlyFiles || onlyFiles.length === 0)) {
      ps5Audio.playError();
      return;
    }
    ps5Audio.playLaunch();
    // Pass undefined when ALL files are selected so librqbit downloads cleanly without unnecessary filter overhead
    const filteredOnly =
      onlyFiles && inspectInfo && onlyFiles.length < inspectInfo.files.length
        ? onlyFiles
        : undefined;
    void confirmImport(dir, filteredOnly);
  }, [pending, selectedDir, defaultDir, inspectInfo, selectedFiles, confirmImport]);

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
        if (action === "r2" || action === "options") {
          handleStartDownload();
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(modalRef.current, action);
        } else if (action === "cross") {
          activateSpatialFocus(modalRef.current);
        }
        return true;
      },
      [closeModal, handleStartDownload],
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

  const hasFilePicker = Boolean(inspectInfo && inspectInfo.files.length > 0);
  const canStart = !hasFilePicker || selectedFiles.size > 0;

  return (
    <AnimatePresence>
      {pending && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={closeModal}
          className="fixed inset-0 z-[136] bg-black/78 backdrop-blur-xl flex items-center justify-center p-6"
        >
          <motion.div
            ref={modalRef}
            initial={{ scale: 0.93, y: 20 }}
            animate={{ scale: 1, y: 0 }}
            exit={{ scale: 0.93, y: 20 }}
            onClick={(e) => e.stopPropagation()}
            className={`w-full ${
              hasFilePicker ? "max-w-5xl" : "max-w-2xl"
            } max-h-[88vh] flex flex-col ps5-glass rounded-[32px] p-7 gap-5 border border-sky-400/30 shadow-[0_24px_80px_rgba(0,0,0,0.92)]`}
          >
            {/* Header */}
            <div className="flex items-start justify-between gap-4 shrink-0">
              <div className="flex items-center gap-3.5 min-w-0">
                <div className="w-12 h-12 rounded-2xl bg-sky-500/25 border border-sky-400/40 flex items-center justify-center text-sky-300 shrink-0">
                  <Download className="w-6 h-6" />
                </div>
                <div className="min-w-0">
                  <h2 className="text-2xl font-semibold text-white truncate">
                    {inspectInfo?.name || t.torrents.chooseDestTitle}
                  </h2>
                  <p className="text-xs text-white/60 mt-0.5">
                    {hasFilePicker
                      ? isHu
                        ? "Válaszd ki, mely fájlokat és melyik mappába szeretnéd letölteni"
                        : "Choose which files to download and where to save them"
                      : t.torrents.chooseDestSubtitle}
                  </p>
                  <p className="text-[11px] font-mono text-sky-300/85 truncate mt-0.5">
                    {pending.label}
                  </p>
                  {selectedDir && (
                    <p className="text-[11px] font-mono text-emerald-300/85 truncate mt-0.5">
                      →{" "}
                      {selectedDir.replace(/[\\/]+$/, "")}
                      {selectedDir.includes("\\") ? "\\" : "/"}
                      {(inspectInfo?.name || pending.label)
                        .replace(/\.(iso|torrent|rar|zip|7z)$/i, "")
                        .replace(/[<>:"/\\|?*]/g, "_")
                        .slice(0, 64)}
                      {selectedDir.includes("\\") ? "\\" : "/"}
                    </p>
                  )}
                </div>
              </div>
              <button
                data-ctrl-skip="true"
                onClick={closeModal}
                className="w-10 h-10 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer shrink-0"
              >
                <X className="w-5 h-5" />
              </button>
            </div>

            {/* Body: Destination Folders + Selective Torrent File Picker */}
            <div
              className={`flex-1 min-h-0 grid gap-5 ${
                hasFilePicker ? "grid-cols-1 lg:grid-cols-12" : "grid-cols-1"
              }`}
            >
              {/* Left Column: Destination Folder Selector */}
              <div
                className={`${
                  hasFilePicker ? "lg:col-span-5" : ""
                } flex flex-col min-h-0 space-y-2.5`}
              >
                <p className="text-xs uppercase tracking-[0.18em] text-sky-300 font-semibold px-1">
                  {isHu ? "Mentés helye (Mappa)" : "Download Destination"}
                </p>

                <div className="flex-1 overflow-y-auto no-scrollbar space-y-2 p-2 max-h-[340px]">
                  {folders.map((dir) => {
                    const isDef = dir === defaultDir;
                    const isPicked = dir === selectedDir;
                    const freeStr = findFreeSpace(dir);
                    return (
                      <button
                        key={dir}
                        onClick={() => {
                          ps5Audio.playSelect();
                          setSelectedDir(dir);
                          if (!hasFilePicker) {
                            void confirmImport(dir);
                          }
                        }}
                        className={`w-full p-3.5 rounded-2xl border flex items-center justify-between gap-3 text-left transition cursor-pointer ${
                          isPicked
                            ? "bg-sky-500/22 border-sky-400/70 text-white"
                            : "bg-white/[0.06] hover:bg-white/12 border-white/12 text-white/85"
                        }`}
                      >
                        <div className="flex items-center gap-3 min-w-0">
                          <HardDrive className="w-5 h-5 text-sky-400 shrink-0" />
                          <div className="min-w-0">
                            <div className="flex items-center gap-2">
                              <span className="text-xs font-mono font-semibold truncate">
                                {dir}
                              </span>
                              {isDef && (
                                <span className="px-2 py-0.5 rounded-full bg-sky-500/25 text-sky-200 text-[10px] font-bold shrink-0">
                                  {t.torrents.defaultFolderBadge}
                                </span>
                              )}
                            </div>
                            {freeStr && (
                              <p className="text-[11px] text-white/55 mt-0.5 tabular-nums">
                                {freeStr}
                              </p>
                            )}
                          </div>
                        </div>
                        {isPicked && <Check className="w-4 h-4 text-sky-300 shrink-0" />}
                      </button>
                    );
                  })}

                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      openFileBrowser({
                        title: t.torrents.browseOtherFolder,
                        mode: "folder",
                        onSelect: (pickedDir) => {
                          setSelectedDir(pickedDir);
                          if (!hasFilePicker) {
                            void confirmImport(pickedDir);
                          }
                        },
                      });
                    }}
                    className="w-full p-3.5 rounded-2xl bg-white/10 hover:bg-white hover:text-slate-950 border border-white/15 text-white text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer"
                  >
                    <FolderOpen className="w-4 h-4" />
                    <span>{t.torrents.browseOtherFolder}</span>
                  </button>
                </div>
              </div>

              {/* Right Column: Selective File Checklist (Mit szeretnél letölteni?) */}
              {inspectLoading ? (
                <div className="lg:col-span-7 flex flex-col items-center justify-center gap-3 p-8 rounded-2xl bg-white/[0.04] border border-white/10">
                  <Loader2 className="w-8 h-8 text-sky-400 animate-spin" />
                  <p className="text-sm text-white/75">
                    {isHu ? "Torrent tartalmának olvasása..." : "Reading torrent contents..."}
                  </p>
                </div>
              ) : (
                hasFilePicker &&
                inspectInfo && (
                  <div className="lg:col-span-7 flex flex-col min-h-0 space-y-2.5">
                    <div className="flex items-center justify-between gap-2 px-1 flex-wrap">
                      <div>
                        <p className="text-xs uppercase tracking-[0.18em] text-sky-300 font-semibold">
                          {isHu ? "Letöltendő fájlok" : "Files to Download"} (
                          {selectedFiles.size}/{inspectInfo.files.length})
                        </p>
                        <p className="text-[11px] text-white/60 tabular-nums mt-0.5">
                          {formatFileSize(selectedBytes)} / {formatFileSize(inspectInfo.totalBytes)}{" "}
                          {isHu ? "kiválasztva" : "selected"}
                        </p>
                      </div>
                      <div className="flex items-center gap-2">
                        <button
                          onClick={() => {
                            ps5Audio.playSelect();
                            setSelectedFiles(new Set(inspectInfo.files.map((f) => f.index)));
                          }}
                          className="px-3 py-1.5 rounded-full bg-white/10 hover:bg-white/20 text-[11px] font-semibold text-white cursor-pointer transition"
                        >
                          {isHu ? "Összes" : "Select All"}
                        </button>
                        <button
                          onClick={() => {
                            ps5Audio.playBack();
                            setSelectedFiles(new Set());
                          }}
                          className="px-3 py-1.5 rounded-full bg-white/8 hover:bg-white/18 text-[11px] font-semibold text-white/80 cursor-pointer transition"
                        >
                          {isHu ? "Egyik sem" : "None"}
                        </button>
                      </div>
                    </div>

                    <div className="flex-1 overflow-y-auto no-scrollbar space-y-1.5 p-2 rounded-2xl bg-black/35 border border-white/10 max-h-[340px]">
                      {inspectInfo.files.map((f) => {
                        const checked = selectedFiles.has(f.index);
                        return (
                          <button
                            key={f.index}
                            onClick={() => toggleFile(f.index)}
                            className={`w-full px-3.5 py-2.5 rounded-xl border flex items-center justify-between gap-3 text-left transition cursor-pointer ${
                              checked
                                ? "bg-sky-500/14 border-sky-400/35 text-white"
                                : "bg-white/[0.03] border-white/8 text-white/45 hover:bg-white/[0.08]"
                            }`}
                          >
                            <div className="flex items-center gap-2.5 min-w-0">
                              {checked ? (
                                <CheckSquare className="w-4 h-4 text-sky-400 shrink-0" />
                              ) : (
                                <Square className="w-4 h-4 text-white/35 shrink-0" />
                              )}
                              <FileText className="w-3.5 h-3.5 opacity-60 shrink-0" />
                              <span className="text-xs font-mono truncate">{f.path}</span>
                            </div>
                            <span className="text-[11px] tabular-nums opacity-75 shrink-0">
                              {formatFileSize(f.size)}
                            </span>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                )
              )}
            </div>

            {/* Footer Actions */}
            <div className="flex items-center justify-between gap-3 pt-3 border-t border-white/10 shrink-0">
              <div className="flex items-center gap-2 text-xs text-white/55">
                <PSButtonGlyph button="r2" />
                <span>{isHu ? "Gyors indítás" : "Quick Start"}</span>
              </div>
              <div className="flex items-center gap-3">
                <button
                  onClick={closeModal}
                  className="h-12 px-6 rounded-2xl bg-white/10 hover:bg-white/20 text-white text-sm font-semibold transition cursor-pointer"
                >
                  {t.common.cancel}
                </button>
                <button
                  disabled={!canStart}
                  onClick={handleStartDownload}
                  className={`h-12 px-7 rounded-2xl font-semibold text-sm flex items-center gap-2.5 transition cursor-pointer ${
                    canStart
                      ? "bg-white text-slate-950 hover:bg-sky-100 shadow-lg"
                      : "bg-white/15 text-white/40 cursor-not-allowed"
                  }`}
                >
                  <Download className="w-4 h-4" />
                  <span>
                    {isHu ? "Letöltés indítása" : "Start Download"}
                    {hasFilePicker ? ` (${formatFileSize(selectedBytes)})` : ""}
                  </span>
                </button>
              </div>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
