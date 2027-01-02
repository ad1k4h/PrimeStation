import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { ArrowUp, Check, FileCode2, Folder, FolderPlus, HardDrive } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { controllerBus, useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { FsEntry } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

export const FileBrowserModal: React.FC = () => {
  const req = usePrimeStore((s) => s.fileBrowser);
  const close = usePrimeStore((s) => s.closeFileBrowser);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const settings = usePrimeStore((s) => s.settings);
  const t = getTranslations(settings.language);
  const isHu = settings.language === "hu";

  const [currentPath, setCurrentPath] = useState("");
  const [entries, setEntries] = useState<FsEntry[]>([]);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [loading, setLoading] = useState(false);
  const listScrollRef = useRef<HTMLDivElement | null>(null);
  const rowRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const lastMouse = useRef({ x: -1, y: -1 });
  const lastScrollTs = useRef(0);

  useEffect(() => {
    const el = rowRefs.current[selectedIdx];
    if (!el) return;
    const now = performance.now();
    const rapid = now - lastScrollTs.current < 260;
    lastScrollTs.current = now;
    el.scrollIntoView({ behavior: rapid ? "auto" : "smooth", block: "nearest" });
  }, [selectedIdx, entries]);

  useEffect(() => {
    return controllerBus.subscribeSticks((st) => {
      if (!req || !listScrollRef.current) return;
      if (Math.abs(st.ry) > 0.36 && Math.abs(st.ry) > Math.abs(st.rx) * 1.15) {
        listScrollRef.current.scrollTop += st.ry * 20;
      }
    });
  }, [req]);

  const loadDir = useCallback(
    async (path?: string) => {
      if (!isTauriRuntime()) {
        setEntries([]);
        return;
      }
      setLoading(true);
      try {
        const [resolved, list] = await api.listDirectory(path, req?.extensionFilter);
        setCurrentPath(resolved);
        setEntries(list);
        setSelectedIdx(0);
      } catch (e) {
        console.error("listDirectory error:", e);
      } finally {
        setLoading(false);
      }
    },
    [req?.extensionFilter],
  );

  useEffect(() => {
    if (req) {
      void loadDir(req.initialPath);
    }
  }, [req, loadDir]);

  const goUp = useCallback(() => {
    if (!currentPath) return;
    const normalized = currentPath.replace(/\\/g, "/").replace(/\/+$/, "");
    const idx = normalized.lastIndexOf("/");
    if (idx <= 0) {
      // On Windows drive root like "C:", return to drive list
      if (/^[A-Za-z]:$/.test(normalized)) {
        void loadDir(undefined);
      } else {
        void loadDir("/");
      }
      return;
    }
    const parent = normalized.slice(0, idx);
    void loadDir(/^[A-Za-z]:$/.test(parent) ? `${parent}\\` : parent);
  }, [currentPath, loadDir]);

  const confirmEntry = useCallback(
    (entry?: FsEntry) => {
      if (!req) return;
      if (!entry) return;
      if (entry.isDir) {
        ps5Audio.playSelect();
        void loadDir(entry.path);
      } else if (req.mode === "file") {
        ps5Audio.playSelect();
        const cb = req.onSelect;
        close();
        cb(entry.path);
      }
    },
    [req, loadDir, close],
  );

  const selectCurrentFolder = useCallback(() => {
    if (!req || req.mode !== "folder" || !currentPath) return;
    ps5Audio.playSelect();
    const cb = req.onSelect;
    close();
    cb(currentPath);
  }, [req, currentPath, close]);

  const promptCreateFolder = useCallback(() => {
    if (!req || req.mode !== "folder" || !currentPath || !isTauriRuntime()) return;
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title: isHu ? "Új mappa létrehozása" : "Create New Folder",
      initialValue: "",
      placeholder: isHu ? "pl. PrimeStationVault" : "e.g. PrimeStationVault",
      onSubmit: async (rawName) => {
        const clean = rawName.trim();
        if (!clean) return;
        try {
          const createdPath = await api.createDirectory(currentPath, clean);
          ps5Audio.playSelect();
          pushToast({
            title: isHu ? "Új mappa létrehozva" : "Folder Created",
            subtitle: createdPath,
            kind: "success",
          });
          await loadDir(createdPath);
        } catch (e) {
          ps5Audio.playBack();
          pushToast({
            title: isHu ? "Mappa létrehozási hiba" : "Could Not Create Folder",
            subtitle: String(e),
            kind: "warning",
          });
        }
      },
    });
  }, [req, currentPath, isHu, openVirtualKeyboard, pushToast, loadDir]);

  useConsoleInput(
    90,
    Boolean(req),
    useCallback(
      (action) => {
        if (!req) return false;
        if (action === "circle") {
          ps5Audio.playBack();
          close();
          return true;
        }
        if (action === "square") {
          ps5Audio.playBack();
          goUp();
          return true;
        }
        if (action === "r1" && req.mode === "folder" && currentPath) {
          promptCreateFolder();
          return true;
        }
        if (action === "triangle" && req.mode === "folder") {
          selectCurrentFolder();
          return true;
        }
        if (action === "up") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.max(0, i - 1));
        } else if (action === "down") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.min(Math.max(0, entries.length - 1), i + 1));
        } else if (action === "cross") {
          confirmEntry(entries[selectedIdx]);
        }
        return true;
      },
      [req, currentPath, entries, selectedIdx, close, goUp, promptCreateFolder, selectCurrentFolder, confirmEntry],
    ),
  );

  return (
    <AnimatePresence>
      {req && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={close}
          className="fixed inset-0 z-[165] bg-black/70 backdrop-blur-xl flex items-center justify-center p-10"
        >
          <motion.div
            initial={{ scale: 0.94, opacity: 0 }}
            animate={{ scale: 1, opacity: 1 }}
            exit={{ scale: 0.94, opacity: 0 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-3xl h-[78vh] ps5-glass rounded-[32px] p-7 flex flex-col"
          >
            <div className="flex items-center justify-between gap-4 mb-4">
              <div className="min-w-0">
                <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold">
                  {req.title}
                </p>
                <p className="text-sm text-white/75 font-mono truncate mt-1">
                  {currentPath || "Drives"}
                </p>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                <button
                  onClick={goUp}
                  className="h-10 px-4 rounded-full bg-white/10 hover:bg-white/20 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                >
                  <PSButtonGlyph button="square" />
                  <ArrowUp className="w-3.5 h-3.5" />
                  <span>{t.fileBrowser.upOneLevel}</span>
                </button>
                {req.mode === "folder" && currentPath && (
                  <button
                    onClick={promptCreateFolder}
                    className="h-10 px-4 rounded-full bg-sky-500/20 hover:bg-sky-500/35 border border-sky-400/40 text-sky-100 text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                  >
                    <PSButtonGlyph button="r1" />
                    <FolderPlus className="w-3.5 h-3.5" />
                    <span>{isHu ? "Új mappa" : "New Folder"}</span>
                  </button>
                )}
                {req.mode === "folder" && currentPath && (
                  <button
                    onClick={selectCurrentFolder}
                    className="h-10 px-5 rounded-full bg-white text-slate-950 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                  >
                    <PSButtonGlyph button="triangle" />
                    <Check className="w-4 h-4" />
                    <span>{t.fileBrowser.selectThisFolder}</span>
                  </button>
                )}
              </div>
            </div>

            <div ref={listScrollRef} className="flex-1 overflow-y-auto no-scrollbar space-y-1.5 p-3">
              {loading ? (
                <div className="h-full flex items-center justify-center text-sm text-white/50">
                  {t.common.loading}
                </div>
              ) : entries.length === 0 ? (
                <div className="h-full flex items-center justify-center text-sm text-white/50">
                  {t.fileBrowser.emptyDir}
                </div>
              ) : (
                entries.map((entry, idx) => {
                  const focused = idx === selectedIdx;
                  return (
                    <button
                      key={entry.path}
                      ref={(el) => {
                        rowRefs.current[idx] = el;
                      }}
                      onMouseMove={(e) => {
                        if (
                          Math.abs(e.clientX - lastMouse.current.x) > 4 ||
                          Math.abs(e.clientY - lastMouse.current.y) > 4
                        ) {
                          lastMouse.current = { x: e.clientX, y: e.clientY };
                          if (selectedIdx !== idx) setSelectedIdx(idx);
                        }
                      }}
                      onClick={() => confirmEntry(entry)}
                      className={`w-full px-4 py-3 rounded-2xl flex items-center gap-3.5 text-left transition cursor-pointer ${
                        focused
                          ? "bg-white text-slate-950 font-semibold ps5-focus-ring"
                          : "bg-white/6 text-white/85 hover:bg-white/14"
                      }`}
                    >
                      {!currentPath ? (
                        <HardDrive className="w-4 h-4 shrink-0 text-sky-400" />
                      ) : entry.isDir ? (
                        <Folder className="w-4 h-4 shrink-0 text-amber-300" />
                      ) : (
                        <FileCode2 className="w-4 h-4 shrink-0 text-emerald-400" />
                      )}
                      <span className="text-sm truncate flex-1">{entry.name}</span>
                      {!entry.isDir && entry.size > 0 && (
                        <span className="text-xs opacity-60 tabular-nums">
                          {(entry.size / (1024 * 1024)).toFixed(1)} MB
                        </span>
                      )}
                    </button>
                  );
                })
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
