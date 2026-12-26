import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { CheckCircle2, Download, RefreshCw, Sparkles, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { usePrimeStore } from "../store/usePrimeStore";
import { ChangelogView } from "./ChangelogView";
import { PrimeLogo, PSButtonGlyph } from "./PS5Icons";

function formatBytesMb(bytes: number): string {
  if (!bytes || bytes <= 0) return "";
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const UpdateModal: React.FC = () => {
  const open = usePrimeStore((s) => s.updateModalOpen);
  const setOpen = usePrimeStore((s) => s.setUpdateModalOpen);
  const updateInfo = usePrimeStore((s) => s.updateInfo);
  const updateProgress = usePrimeStore((s) => s.updateProgress);
  const installUpdateNow = usePrimeStore((s) => s.installUpdateNow);
  const settings = usePrimeStore((s) => s.settings);
  const bootComplete = usePrimeStore((s) => s.bootComplete);
  const runningGame = usePrimeStore((s) => s.runningGame);

  const t = getTranslations(settings.language);
  const [btnIdx, setBtnIdx] = useState(0); // 0 = Install & Restart, 1 = Later
  const [notesFocused, setNotesFocused] = useState(false);
  const notesScrollRef = useRef<HTMLDivElement | null>(null);

  const visible = Boolean(open && bootComplete && !runningGame && updateInfo?.updateAvailable);
  const isInstalling = updateProgress !== null;

  useEffect(() => {
    if (visible) {
      setBtnIdx(0);
      setNotesFocused(false);
    }
  }, [visible]);

  useConsoleInput(
    95,
    visible,
    useCallback(
      (action) => {
        if (isInstalling) return true;
        if (action === "circle") {
          ps5Audio.playBack();
          if (notesFocused) {
            setNotesFocused(false);
          } else {
            setOpen(false);
          }
          return true;
        }
        // L1 / R1 always scrolls the Changelog smoothly from anywhere in UpdateModal!
        if (action === "l1" || action === "l2") {
          notesScrollRef.current?.scrollBy({ top: -140, behavior: "smooth" });
          return true;
        }
        if (action === "r1" || action === "r2") {
          notesScrollRef.current?.scrollBy({ top: 140, behavior: "smooth" });
          return true;
        }
        if (notesFocused) {
          const el = notesScrollRef.current;
          if (action === "up") {
            el?.scrollBy({ top: -85, behavior: "smooth" });
            return true;
          }
          if (action === "down") {
            if (el && el.scrollTop + el.clientHeight >= el.scrollHeight - 8) {
              ps5Audio.playMove();
              setNotesFocused(false);
            } else {
              el?.scrollBy({ top: 85, behavior: "smooth" });
            }
            return true;
          }
          if (action === "cross") {
            ps5Audio.playMove();
            setNotesFocused(false);
            return true;
          }
          return true;
        }
        if (action === "up" && updateInfo?.releaseNotes) {
          ps5Audio.playMove();
          setNotesFocused(true);
          return true;
        }
        if (action === "left") {
          ps5Audio.playMove();
          setBtnIdx(0);
          return true;
        }
        if (action === "right" || action === "down") {
          ps5Audio.playMove();
          setBtnIdx(1);
          return true;
        }
        if (action === "cross") {
          if (btnIdx === 0) {
            ps5Audio.playLaunch();
            void installUpdateNow();
          } else {
            ps5Audio.playBack();
            setOpen(false);
          }
          return true;
        }
        return true;
      },
      [isInstalling, notesFocused, btnIdx, updateInfo?.releaseNotes, installUpdateNow, setOpen],
    ),
  );

  return (
    <AnimatePresence>
      {visible && updateInfo && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => {
            if (!isInstalling) setOpen(false);
          }}
          className="fixed inset-0 z-[185] bg-black/78 backdrop-blur-2xl flex items-center justify-center p-8"
        >
          <motion.div
            initial={{ scale: 0.92, y: 24, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.94, y: 18, opacity: 0 }}
            transition={{ type: "spring", stiffness: 320, damping: 28 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-xl ps5-glass rounded-[32px] p-8 border border-sky-400/35 shadow-[0_32px_90px_rgba(0,0,0,0.82)] space-y-6"
          >
            {/* Header */}
            <div className="flex items-start justify-between gap-4">
              <div className="flex items-center gap-4">
                <div className="w-14 h-14 rounded-2xl bg-sky-500/20 border border-sky-400/40 flex items-center justify-center shrink-0">
                  <PrimeLogo className="w-9 h-9" />
                </div>
                <div>
                  <div className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full bg-emerald-500/20 border border-emerald-400/35 text-emerald-300 text-[11px] font-semibold">
                    <Sparkles className="w-3 h-3" />
                    <span>{t.updaterModal.badge}</span>
                  </div>
                  <h2 className="text-2xl font-semibold text-white mt-1.5">
                    {t.updaterModal.title}
                  </h2>
                </div>
              </div>
              {!isInstalling && (
                <button
                  onClick={() => setOpen(false)}
                  className="w-9 h-9 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center text-white/75 hover:text-white cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              )}
            </div>

            {/* Version Diff Card */}
            <div className="p-4 rounded-2xl bg-black/40 border border-white/10 flex items-center justify-between gap-4 flex-wrap">
              <div className="space-y-0.5">
                <p className="text-[11px] uppercase tracking-wider text-white/45 font-semibold">
                  {t.settings.currentVersion}
                </p>
                <p className="text-sm font-mono text-white/80">
                  v{updateInfo.currentVersion}
                  {updateInfo.currentBuildNumber
                    ? ` • Build #${updateInfo.currentBuildNumber}`
                    : updateInfo.currentBuild
                      ? ` (${updateInfo.currentBuild})`
                      : ""}
                </p>
              </div>
              <span className="text-sky-400 font-bold text-lg">→</span>
              <div className="space-y-0.5 text-right">
                <p className="text-[11px] uppercase tracking-wider text-emerald-300/80 font-semibold">
                  {t.updaterModal.newVersion}
                </p>
                <p className="text-sm font-mono font-semibold text-emerald-300">
                  v{updateInfo.latestVersion}
                  {updateInfo.latestBuildNumber
                    ? ` • Build #${updateInfo.latestBuildNumber}`
                    : updateInfo.latestBuild
                      ? ` (${updateInfo.latestBuild})`
                      : ""}
                </p>
              </div>
            </div>

            {/* Rich Controller-Scrollable Release Notes (Up / L1 / R1 to scroll!) */}
            {updateInfo.releaseNotes && (
              <div
                ref={notesScrollRef}
                onClick={() => setNotesFocused(true)}
                className={`p-4 rounded-2xl bg-black/40 border max-h-56 overflow-y-auto no-scrollbar transition ${
                  notesFocused
                    ? "border-sky-400/80 shadow-[0_0_24px_rgba(56,189,248,0.3)]"
                    : "border-white/12"
                }`}
              >
                <div className="flex items-center justify-between gap-2 mb-2.5">
                  <p className="text-xs font-semibold text-sky-200">
                    {updateInfo.releaseName}
                    {updateInfo.assetSize > 0 ? ` • ${formatBytesMb(updateInfo.assetSize)}` : ""}
                  </p>
                  <span className="text-[10px] text-white/50">
                    {settings.language === "hu" ? "L1 / R1 • Görgetés" : "L1 / R1 • Scroll"}
                  </span>
                </div>
                <ChangelogView notes={updateInfo.releaseNotes} language={settings.language} compact />
              </div>
            )}

            {/* Progress Bar OR Install/Later Buttons */}
            {isInstalling ? (
              <div className="space-y-3 pt-1">
                <div className="flex items-center justify-between text-sm">
                  <span className="text-sky-200 font-semibold flex items-center gap-2">
                    {updateProgress >= 100 ? (
                      <>
                        <CheckCircle2 className="w-4 h-4 text-emerald-400" />
                        <span>{t.updaterModal.installingRestart}</span>
                      </>
                    ) : (
                      <>
                        <RefreshCw className="w-4 h-4 animate-spin text-sky-400" />
                        <span>{t.settings.downloadingUpdate}</span>
                      </>
                    )}
                  </span>
                  <span className="text-sky-300 font-bold tabular-nums">{updateProgress}%</span>
                </div>
                <div className="h-3 rounded-full bg-white/12 overflow-hidden border border-white/10">
                  <motion.div
                    initial={{ width: "2%" }}
                    animate={{ width: `${Math.max(3, updateProgress)}%` }}
                    transition={{ ease: "easeOut", duration: 0.25 }}
                    className="h-full rounded-full bg-gradient-to-r from-sky-400 via-cyan-300 to-emerald-400"
                  />
                </div>
                <p className="text-xs text-white/55 text-center">
                  {t.updaterModal.doNotClose}
                </p>
              </div>
            ) : (
              <div className="space-y-3 pt-1">
                <div className="grid grid-cols-2 gap-3">
                  <button
                    onMouseEnter={() => setBtnIdx(0)}
                    onClick={() => {
                      ps5Audio.playLaunch();
                      void installUpdateNow();
                    }}
                    disabled={!updateInfo.downloadUrl}
                    className={`py-3.5 px-5 rounded-2xl text-sm font-semibold flex items-center justify-center gap-2 transition cursor-pointer disabled:opacity-40 ${
                      btnIdx === 0
                        ? "bg-white text-slate-950 ps5-focus-ring"
                        : "bg-sky-500 hover:bg-sky-400 text-white"
                    }`}
                  >
                    <Download className="w-4 h-4" />
                    <span>{t.updaterModal.installNow}</span>
                  </button>
                  <button
                    onMouseEnter={() => setBtnIdx(1)}
                    onClick={() => {
                      ps5Audio.playBack();
                      setOpen(false);
                    }}
                    className={`py-3.5 px-5 rounded-2xl text-sm font-semibold transition cursor-pointer ${
                      btnIdx === 1
                        ? "bg-white text-slate-950 ps5-focus-ring"
                        : "bg-white/10 hover:bg-white/20 text-white border border-white/15"
                    }`}
                  >
                    {t.updaterModal.later}
                  </button>
                </div>

                <div className="flex items-center justify-center gap-5 text-[11px] text-white/50 pt-1">
                  <span className="flex items-center gap-1.5">
                    <PSButtonGlyph button="cross" />
                    <span>{t.hints.select}</span>
                  </span>
                  <span className="flex items-center gap-1.5">
                    <PSButtonGlyph button="circle" />
                    <span>{t.updaterModal.later}</span>
                  </span>
                </div>
              </div>
            )}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
