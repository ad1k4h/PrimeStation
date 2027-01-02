import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowLeft,
  Camera,
  ChevronLeft,
  ChevronRight,
  Cloud,
  Database,
  Film,
  FolderOpen,
  HardDrive,
  Loader2,
  Play,
  RotateCcw,
  Shield,
  Trash2,
  X,
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
} from "../input/spatialNav";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { CapturedMediaItem, SavedGameBackupEntry, SystemBackupEntry } from "../types";
import { BottomHintBar } from "./BottomHintBar";
import { formatBitrate } from "./TopBar";

/**
 * Full-Screen Console Media Gallery (Saját Médiatár) accessible from the Media Tab:
 * - Browse ALL saved 4K Screenshots & Instant Replay clips across all games.
 * - Filter by Game (All / per-game chips) AND by Type (All / Screenshots / Videos).
 * - Streams/fetches offloaded Save Vault media on demand cleanly!
 * - 100% 2D D-Pad navigable.
 */
export const MediaGalleryScreen: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const capturedMedia = usePrimeStore((s) => s.capturedMedia);
  const capturedMediaLoading = usePrimeStore((s) => s.capturedMediaLoading);
  const vaultMediaOnline = usePrimeStore((s) => s.vaultMediaOnline);
  const loadCapturedMedia = usePrimeStore((s) => s.loadCapturedMedia);
  const deleteCapturedMedia = usePrimeStore((s) => s.deleteCapturedMedia);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const videoPlayer = usePrimeStore((s) => s.videoPlayer);
  const openVideoPlayer = usePrimeStore((s) => s.openVideoPlayer);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const vaultTransfer = usePrimeStore((s) => s.vaultTransfer);

  const isHu = settings.language === "hu";
  const [selectedGameId, setSelectedGameId] = useState<string>("all");
  const [kindFilter, setKindFilter] = useState<"all" | "screenshot" | "video" | "saves" | "backups">("all");
  const [savedBackups, setSavedBackups] = useState<SavedGameBackupEntry[]>([]);
  const [systemBackups, setSystemBackups] = useState<SystemBackupEntry[]>([]);
  const [savesLoading, setSavesLoading] = useState(false);
  const [backingUpConfig, setBackingUpConfig] = useState(false);
  const [restoringConfig, setRestoringConfig] = useState(false);
  const [restoringSaveId, setRestoringSaveId] = useState<string | null>(null);
  const [confirmRestoreEntry, setConfirmRestoreEntry] = useState<SavedGameBackupEntry | null>(null);
  const [viewerItem, setViewerItem] = useState<CapturedMediaItem | null>(null);
  const [viewerUrl, setViewerUrl] = useState<string | null>(null);
  const [viewerLoading, setViewerLoading] = useState(false);
  const containerRef = useRef<HTMLDivElement | null>(null);

  const loadSavedBackups = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setSavesLoading(true);
    try {
      const [list, sysList] = await Promise.all([
        api.listSavedGameBackups(),
        api.listSystemBackups(),
      ]);
      setSavedBackups(list);
      setSystemBackups(sysList);
    } catch {
      setSavedBackups([]);
      setSystemBackups([]);
    } finally {
      setSavesLoading(false);
    }
  }, []);

  const triggerConfigBackupNow = useCallback(async () => {
    if (!isTauriRuntime() || backingUpConfig) return;
    ps5Audio.playSelect();
    setBackingUpConfig(true);
    try {
      const rec = await api.backupPrimeStationVault();
      pushToast({
        title: isHu ? "PrimeStation Backup elkészült!" : "PrimeStation Backup Created!",
        subtitle: rec.gameTitle || rec.backend,
        kind: "success",
      });
      await loadSavedBackups();
    } catch (e) {
      pushToast({
        title: isHu ? "Backup hiba" : "Backup Failed",
        subtitle: String(e),
        kind: "warning",
      });
    } finally {
      setBackingUpConfig(false);
    }
  }, [backingUpConfig, isHu, pushToast, loadSavedBackups]);

  const triggerConfigRestoreNow = useCallback(async () => {
    if (!isTauriRuntime() || restoringConfig) return;
    ps5Audio.playSelect();
    setRestoringConfig(true);
    try {
      const restored = await api.restorePrimeStationVault();
      usePrimeStore.setState({ settings: restored });
      pushToast({
        title: isHu ? "PrimeStation Konfig visszaállítva!" : "PrimeStation Config Restored!",
        subtitle: isHu
          ? "Beállítások, könyvtár és trófeák frissítve."
          : "Settings, library, and trophies refreshed.",
        kind: "success",
      });
    } catch (e) {
      pushToast({
        title: isHu ? "Konfig visszaállítási hiba" : "Config Restore Failed",
        subtitle: String(e),
        kind: "warning",
      });
    } finally {
      setRestoringConfig(false);
    }
  }, [restoringConfig, isHu, pushToast]);

  useEffect(() => {
    void loadCapturedMedia(null);
    void loadSavedBackups();
    const id = window.setTimeout(() => focusFirstIn(containerRef.current, false), 80);
    return () => window.clearTimeout(id);
  }, [loadCapturedMedia, loadSavedBackups]);

  // Refresh media list automatically whenever background NAS/Vault thumbnail hydration finishes!
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    void listen("captured-media-updated", () => {
      void api.listCapturedMedia(null).then((items) => {
        usePrimeStore.setState({ capturedMedia: items });
      });
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const executeSaveRestore = useCallback(
    async (entry: SavedGameBackupEntry) => {
      if (!isTauriRuntime()) return;
      setRestoringSaveId(entry.id);
      try {
        let restoredPath = "";
        if (entry.storageKind === "vault") {
          restoredPath = await api.restoreGameSavesVault(entry.gameId);
        } else if (entry.storageKind === "safety") {
          restoredPath = await api.restoreSafetySave(entry.gameId);
        } else {
          restoredPath = await api.restoreProfilePoolSave(entry.gameId);
        }
        pushToast({
          title: isHu ? "Játékmentés visszaállítva!" : "Game Save Restored!",
          subtitle: `${entry.gameTitle} → ${restoredPath}`,
          kind: "success",
        });
        void loadSavedBackups();
      } catch (e) {
        pushToast({
          title: isHu ? "Mentés visszaállítási hiba" : "Save Restore Failed",
          subtitle: String(e),
          kind: "warning",
        });
      } finally {
        setRestoringSaveId(null);
        setConfirmRestoreEntry(null);
      }
    },
    [isHu, pushToast, loadSavedBackups],
  );

  const gameChips = useMemo(() => {
    const map = new Map<string, { id: string; title: string; count: number }>();
    for (const item of capturedMedia) {
      const ex = map.get(item.gameId);
      if (ex) {
        ex.count += 1;
      } else {
        map.set(item.gameId, { id: item.gameId, title: item.gameTitle, count: 1 });
      }
    }
    return Array.from(map.values()).sort((a, b) => b.count - a.count);
  }, [capturedMedia]);

  const gameSavesOnly = useMemo(
    () => savedBackups.filter((s) => s.storageKind !== "safety"),
    [savedBackups],
  );

  const safetySnapshotsOnly = useMemo(
    () => savedBackups.filter((s) => s.storageKind === "safety"),
    [savedBackups],
  );

  const filteredSaves = useMemo(
    () =>
      gameSavesOnly.filter((s) => selectedGameId === "all" || s.gameId === selectedGameId),
    [gameSavesOnly, selectedGameId],
  );

  const filtered = useMemo(
    () =>
      capturedMedia.filter((m) => {
        if (selectedGameId !== "all" && m.gameId !== selectedGameId) return false;
        if (
          kindFilter !== "all" &&
          kindFilter !== "saves" &&
          kindFilter !== "backups" &&
          m.kind !== kindFilter
        ) {
          return false;
        }
        return true;
      }),
    [capturedMedia, selectedGameId, kindFilter],
  );

  const openViewer = useCallback(
    async (item: CapturedMediaItem) => {
      ps5Audio.playSelect();

      // Videos open directly in PrimeStation's native controller-first VideoPlayerModal (same player as Trailers!)
      if (item.kind === "video") {
        let resolvedUrl = item.localPath ? resolveAssetUrl(item.localPath) : null;
        if (!resolvedUrl && isTauriRuntime()) {
          setViewerItem(item);
          setViewerUrl(null);
          setViewerLoading(true);
          try {
            const localCached = await api.resolveCapturedMediaPath(item.id);
            resolvedUrl = resolveAssetUrl(localCached);
          } catch (e) {
            pushToast({
              title: isHu ? "Save Vault letöltési hiba" : "Save Vault Fetch Error",
              subtitle: String(e),
              kind: "warning",
            });
          } finally {
            setViewerLoading(false);
            setViewerItem(null);
          }
        }
        if (resolvedUrl) {
          const playableVideos = filtered.filter(
            (m) => m.kind === "video" && (m.id === item.id || Boolean(m.localPath)),
          );
          const tracks = playableVideos.map((v) => ({
            id: v.id,
            title: v.gameTitle,
            subtitle: v.fileName,
            streamUrl:
              v.id === item.id
                ? resolvedUrl!
                : resolveAssetUrl(v.localPath) || resolvedUrl!,
            thumbnail: resolveAssetUrl(v.thumbPath) || undefined,
            badge: "Instant Replay",
          }));
          const startIdx = Math.max(
            0,
            tracks.findIndex((tr) => tr.id === item.id),
          );
          openVideoPlayer(tracks, startIdx);
        }
        return;
      }

      // Screenshots open in edge-to-edge fullscreen photo viewer
      setViewerItem(item);
      setViewerUrl(null);
      if (item.localPath) {
        setViewerUrl(resolveAssetUrl(item.localPath));
        return;
      }
      if (!isTauriRuntime()) {
        setViewerUrl(resolveAssetUrl(item.thumbPath));
        return;
      }
      setViewerLoading(true);
      try {
        const localCached = await api.resolveCapturedMediaPath(item.id);
        setViewerUrl(resolveAssetUrl(localCached));
      } catch (e) {
        pushToast({
          title: isHu ? "Save Vault letöltési hiba" : "Save Vault Fetch Error",
          subtitle: String(e),
          kind: "warning",
        });
        setViewerUrl(resolveAssetUrl(item.thumbPath));
      } finally {
        setViewerLoading(false);
      }
    },
    [isHu, pushToast, filtered, openVideoPlayer],
  );

  const stepViewer = useCallback(
    (delta: number) => {
      if (!viewerItem || filtered.length <= 1) return;
      const idx = filtered.findIndex((x) => x.id === viewerItem.id);
      if (idx < 0) return;
      const next = filtered[(idx + delta + filtered.length) % filtered.length];
      if (next) void openViewer(next);
    },
    [viewerItem, filtered, openViewer],
  );

  useConsoleInput(
    10,
    activeScreen === "media_gallery" && !controlCenterOpen && !videoPlayer,
    useCallback(
      (action) => {
        if (viewerItem) {
          if (action === "circle") {
            ps5Audio.playBack();
            setViewerItem(null);
            return true;
          }
          if (action === "left") {
            stepViewer(-1);
            return true;
          }
          if (action === "right") {
            stepViewer(1);
            return true;
          }
          if (action === "square") {
            ps5Audio.playBack();
            void deleteCapturedMedia(viewerItem.id);
            setViewerItem(null);
            return true;
          }
          return true;
        }
        if (action === "circle") {
          ps5Audio.playBack();
          setActiveScreen("home");
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(containerRef.current, action);
          return true;
        }
        if (action === "cross") {
          activateSpatialFocus(containerRef.current);
          return true;
        }
        return true;
      },
      [viewerItem, stepViewer, deleteCapturedMedia, setActiveScreen],
    ),
  );

  return (
    <motion.div
      ref={containerRef}
      initial={{ opacity: 0, y: 12 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 10 }}
      transition={{ duration: 0.2 }}
      className="relative z-20 flex flex-col h-full w-full overflow-hidden px-6 xl:px-10 pt-5 pb-14 gap-4"
    >
      {/* Header */}
      <div className="flex items-center justify-between gap-4 flex-wrap shrink-0">
        <div className="flex items-center gap-3.5">
          <button
            onClick={() => {
              ps5Audio.playBack();
              setActiveScreen("home");
            }}
            className="w-10 h-10 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
          >
            <ArrowLeft className="w-5 h-5" />
          </button>
          <div>
            <p className="text-xs uppercase tracking-[0.22em] text-sky-300 font-bold">
              PrimeStation • {isHu ? "Média" : "Media"}
            </p>
            <h1 className="text-2xl xl:text-3xl font-bold text-white">
              {kindFilter === "saves"
                ? isHu
                  ? `Játékmentések (${filteredSaves.length})`
                  : `Game Saves (${filteredSaves.length})`
                : kindFilter === "backups"
                  ? isHu
                    ? `Rendszer- és Biztonsági Backupok (${systemBackups.length + safetySnapshotsOnly.length})`
                    : `System & Safety Backups (${systemBackups.length + safetySnapshotsOnly.length})`
                  : isHu
                    ? `Saját Médiatár (${filtered.length})`
                    : `Media Gallery (${filtered.length})`}
            </h1>
          </div>
        </div>

        {/* Type filter */}
        <div className="flex items-center gap-2 flex-wrap">
          {(
            [
              { id: "all", hu: "Összes", en: "All" },
              { id: "screenshot", hu: "Screenshotok", en: "Screenshots" },
              { id: "video", hu: "Replay Videók", en: "Replay Clips" },
              {
                id: "saves",
                hu: `Mentések (${gameSavesOnly.length})`,
                en: `Game Saves (${gameSavesOnly.length})`,
              },
              {
                id: "backups",
                hu: `Backupok (${systemBackups.length + safetySnapshotsOnly.length})`,
                en: `Backups (${systemBackups.length + safetySnapshotsOnly.length})`,
              },
            ] as const
          ).map((f) => (
            <button
              key={f.id}
              onClick={() => {
                ps5Audio.playTab();
                setKindFilter(f.id);
                if (f.id === "saves" || f.id === "backups") void loadSavedBackups();
              }}
              className={`px-4 py-2 rounded-full text-xs font-bold transition cursor-pointer ${
                kindFilter === f.id
                  ? "bg-white text-slate-950"
                  : "bg-white/10 text-white/80 hover:bg-white/20"
              }`}
            >
              {isHu ? f.hu : f.en}
            </button>
          ))}
        </div>
      </div>

      {/* Per-Game Filter Strip (hidden on System Backups tab) */}
      {kindFilter !== "backups" && (
        <div className="flex items-center gap-2 overflow-x-auto no-scrollbar py-1 px-1 shrink-0">
          <button
            data-default-focus="true"
            onClick={() => {
              ps5Audio.playTab();
              setSelectedGameId("all");
            }}
            className={`px-4 py-2 rounded-full text-xs font-bold shrink-0 transition cursor-pointer ${
              selectedGameId === "all"
                ? "bg-sky-400 text-slate-950"
                : "bg-white/10 text-white/80 hover:bg-white/20"
            }`}
          >
            {isHu ? `Összes játék (${capturedMedia.length})` : `All Games (${capturedMedia.length})`}
          </button>
          {gameChips.map((g) => (
            <button
              key={g.id}
              onClick={() => {
                ps5Audio.playTab();
                setSelectedGameId(g.id);
              }}
              className={`px-4 py-2 rounded-full text-xs font-semibold shrink-0 transition cursor-pointer ${
                selectedGameId === g.id
                  ? "bg-sky-400 text-slate-950 font-bold"
                  : "bg-white/10 text-white/80 hover:bg-white/20"
              }`}
            >
              {g.title} ({g.count})
            </button>
          ))}
        </div>
      )}

      {/* Non-blocking Save Vault Preloader / Local Fallback Indicator */}
      {(capturedMediaLoading || vaultMediaOnline === false) && (
        <div className="flex items-center gap-2.5 px-1 shrink-0">
          {capturedMediaLoading && (
            <div className="inline-flex items-center gap-2 px-3.5 py-1.5 rounded-full bg-sky-500/15 border border-sky-400/35 text-xs font-semibold text-sky-200">
              <Loader2 className="w-3.5 h-3.5 animate-spin text-sky-400" />
              <span>
                {isHu ? "Betöltés a Save Vault tárhelyről..." : "Loading from Save Vault..."}
              </span>
            </div>
          )}
          {!capturedMediaLoading && vaultMediaOnline === false && (
            <div className="inline-flex items-center gap-2 px-3.5 py-1.5 rounded-full bg-amber-500/15 border border-amber-400/35 text-xs font-semibold text-amber-200">
              <Cloud className="w-3.5 h-3.5 text-amber-300" />
              <span>
                {isHu
                  ? "Save Vault nem elérhető — helyi mappa tartalma megjelenítve"
                  : "Save Vault unreachable — showing local fallback folder"}
              </span>
            </div>
          )}
        </div>
      )}

      {/* Main Grid (Media OR Game Saves OR System & Safety Backups) */}
      <div className="flex-1 min-h-0 overflow-y-auto no-scrollbar px-2 py-2">
        {kindFilter === "backups" ? (
          <div className="space-y-6 pb-4">
            <div className="rounded-2xl bg-gradient-to-r from-sky-500/15 via-indigo-500/10 to-black/40 border border-sky-400/30 p-4 flex items-center justify-between gap-4 flex-wrap">
              <div>
                <h2 className="text-base font-bold text-white flex items-center gap-2">
                  <Database className="w-4 h-4 text-sky-300" />
                  <span>
                    {isHu
                      ? "PrimeStation Rendszer- és Biztonsági Backupok"
                      : "PrimeStation System & Safety Backups"}
                  </span>
                </h2>
                <p className="text-xs text-white/65 mt-0.5">
                  {isHu
                    ? "Külön áttekintve: PrimeStation beállítások, könyvtár, trófeák, profilok és automatikus visszaállítás előtti _safety mentések."
                    : "Shown separately: PrimeStation config, library, trophies, profiles, and automatic pre-restore _safety snapshots."}
                </p>
              </div>
              <div className="flex items-center gap-2">
                <button
                  disabled={backingUpConfig}
                  onClick={() => void triggerConfigBackupNow()}
                  className="h-9 px-4 rounded-xl bg-sky-400 hover:bg-sky-300 text-slate-950 text-xs font-bold flex items-center gap-1.5 cursor-pointer transition disabled:opacity-50"
                >
                  <Cloud className="w-3.5 h-3.5" />
                  <span>
                    {backingUpConfig
                      ? isHu
                        ? "Mentés..."
                        : "Backing up..."
                      : isHu
                        ? "Konfig Backup most"
                        : "Backup Config Now"}
                  </span>
                </button>
                <button
                  disabled={restoringConfig || systemBackups.length === 0}
                  onClick={() => void triggerConfigRestoreNow()}
                  className="h-9 px-4 rounded-xl bg-white/10 hover:bg-white hover:text-slate-950 text-white text-xs font-bold flex items-center gap-1.5 cursor-pointer transition disabled:opacity-40"
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                  <span>
                    {restoringConfig
                      ? isHu
                        ? "Visszaállítás..."
                        : "Restoring..."
                      : isHu
                        ? "Konfig visszaállítása"
                        : "Restore Config"}
                  </span>
                </button>
              </div>
            </div>

            {/* Section 1: PrimeStation Config / Profile System Backups */}
            <div className="space-y-3">
              <p className="text-xs uppercase tracking-[0.18em] font-bold text-sky-300">
                {isHu
                  ? `Rendszer & Konfiguráció Backupok (${systemBackups.length})`
                  : `System & Configuration Backups (${systemBackups.length})`}
              </p>
              {systemBackups.length === 0 ? (
                <div className="rounded-2xl bg-black/40 border border-white/10 p-6 text-center text-sm text-white/60">
                  {isHu
                    ? "Még nincs mentett PrimeStation konfiguráció backup. Használd a fenti „Konfig Backup most” gombot!"
                    : "No PrimeStation configuration backups yet. Use the Backup Config Now button above!"}
                </div>
              ) : (
                <div className="grid grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-4">
                  {systemBackups.map((b) => {
                    const isVault = b.storageKind === "vault";
                    const sizeText =
                      b.sizeBytes >= 1024 * 1024
                        ? `${(b.sizeBytes / (1024 * 1024)).toFixed(1)} MB`
                        : `${Math.max(1, Math.round(b.sizeBytes / 1024))} KB`;
                    return (
                      <div
                        key={b.id}
                        className="rounded-2xl bg-black/50 border border-white/12 hover:border-sky-400/45 p-4 flex flex-col gap-3 transition"
                      >
                        <div className="flex items-start justify-between gap-2">
                          <div className="min-w-0">
                            <h3 className="text-sm font-bold text-white truncate">{b.title}</h3>
                            <p className="text-[11px] text-white/60 mt-0.5">
                              {b.profileId} • {b.fileCount} {isHu ? "fájl" : "files"} • {sizeText} •{" "}
                              {new Date(b.updatedAt).toLocaleString()}
                            </p>
                          </div>
                          <span
                            className={`px-2 py-0.5 rounded-full text-[10px] font-bold border shrink-0 flex items-center gap-1 ${
                              isVault
                                ? "bg-sky-500/20 text-sky-200 border-sky-400/40"
                                : "bg-emerald-500/20 text-emerald-200 border-emerald-400/40"
                            }`}
                          >
                            {isVault ? <Cloud className="w-3 h-3" /> : <HardDrive className="w-3 h-3" />}
                            <span>{isVault ? `Vault (${b.backend.toUpperCase()})` : isHu ? "Helyi Vault" : "Local Vault"}</span>
                          </span>
                        </div>
                        <p className="text-[10px] font-mono text-white/45 truncate" title={b.backupPath}>
                          {b.backupPath}
                        </p>
                        {b.includedFiles.length > 0 && (
                          <div className="flex flex-wrap gap-1.5">
                            {b.includedFiles.map((fn) => (
                              <span
                                key={fn}
                                className="px-2 py-0.5 rounded-md bg-white/[0.06] border border-white/10 text-[10px] font-mono text-white/75"
                              >
                                {fn}
                              </span>
                            ))}
                          </div>
                        )}
                        <div className="flex items-center gap-2 pt-1 mt-auto">
                          <button
                            onClick={() => {
                              ps5Audio.playSelect();
                              if (isTauriRuntime()) void api.revealPath(b.backupPath);
                            }}
                            className="flex-1 h-9 px-3 rounded-xl bg-white/10 hover:bg-white hover:text-slate-950 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition"
                          >
                            <FolderOpen className="w-3.5 h-3.5" />
                            <span>{isHu ? "Mappa megnyitása" : "Open Folder"}</span>
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            {/* Section 2: Automatic _safety Snapshots */}
            <div className="space-y-3">
              <p className="text-xs uppercase tracking-[0.18em] font-bold text-amber-300">
                {isHu
                  ? `Automatikus Biztonsági Pillanatképek (_safety) (${safetySnapshotsOnly.length})`
                  : `Automatic Safety Snapshots (_safety) (${safetySnapshotsOnly.length})`}
              </p>
              {safetySnapshotsOnly.length === 0 ? (
                <div className="rounded-2xl bg-black/40 border border-white/10 p-6 text-center text-sm text-white/55">
                  {isHu
                    ? "Még nincs _safety pillanatkép — minden játékmentés-visszaállítás előtt automatikusan készül ide biztonsági másolat."
                    : "No _safety snapshots yet — automatically created before every game save restore."}
                </div>
              ) : (
                <div className="grid grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-4">
                  {safetySnapshotsOnly.map((entry) => {
                    const sizeText =
                      entry.sizeBytes >= 1024 * 1024
                        ? `${(entry.sizeBytes / (1024 * 1024)).toFixed(1)} MB`
                        : `${Math.max(1, Math.round(entry.sizeBytes / 1024))} KB`;
                    return (
                      <div
                        key={entry.id}
                        className="rounded-2xl bg-black/50 border border-amber-400/25 hover:border-amber-400/55 p-4 flex flex-col gap-3 transition"
                      >
                        <div className="flex items-start justify-between gap-2">
                          <div className="min-w-0">
                            <h3 className="text-sm font-bold text-white truncate">
                              {entry.gameTitle}
                            </h3>
                            <p className="text-[11px] text-white/60 mt-0.5">
                              {entry.fileCount} {isHu ? "fájl" : "files"} • {sizeText} •{" "}
                              {new Date(entry.updatedAt).toLocaleString()}
                            </p>
                          </div>
                          <span className="px-2 py-0.5 rounded-full text-[10px] font-bold border bg-amber-500/20 text-amber-200 border-amber-400/40 shrink-0 flex items-center gap-1">
                            <Shield className="w-3 h-3" />
                            <span>_safety</span>
                          </span>
                        </div>
                        <div className="flex items-center gap-2 pt-1 mt-auto">
                          <button
                            onClick={() => {
                              ps5Audio.playSelect();
                              if (isTauriRuntime()) void api.revealPath(entry.backupPath);
                            }}
                            className="flex-1 h-9 px-3 rounded-xl bg-white/10 hover:bg-white hover:text-slate-950 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition"
                          >
                            <FolderOpen className="w-3.5 h-3.5" />
                            <span>{isHu ? "Mappa megnyitása" : "Open Folder"}</span>
                          </button>
                          <button
                            disabled={restoringSaveId === entry.id}
                            onClick={() => {
                              ps5Audio.playSelect();
                              setConfirmRestoreEntry(entry);
                            }}
                            className="flex-1 h-9 px-3 rounded-xl bg-amber-500/20 hover:bg-amber-400 text-amber-100 hover:text-slate-950 border border-amber-400/40 text-xs font-bold flex items-center justify-center gap-1.5 cursor-pointer transition disabled:opacity-50"
                          >
                            <RotateCcw className="w-3.5 h-3.5" />
                            <span>{isHu ? "Visszaállítás" : "Restore"}</span>
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        ) : kindFilter === "saves" ? (
          savesLoading && filteredSaves.length === 0 ? (
            <div className="h-full ps5-glass rounded-3xl p-10 flex flex-col items-center justify-center text-center gap-3">
              <Loader2 className="w-12 h-12 text-sky-400 animate-spin" />
              <h3 className="text-xl font-bold text-white">
                {isHu ? "Mentések keresése..." : "Scanning Game Saves..."}
              </h3>
            </div>
          ) : filteredSaves.length === 0 ? (
            <div className="h-full ps5-glass rounded-3xl p-10 flex flex-col items-center justify-center text-center gap-3">
              <HardDrive className="w-14 h-14 text-sky-400/60" />
              <h3 className="text-xl font-bold text-white">
                {isHu ? "Még nincs elmentett játékmentés" : "No Saved Game Backups Yet"}
              </h3>
              <p className="text-sm text-white/60 max-w-xl leading-relaxed">
                {isHu
                  ? "A játékmentések nyers, tömörítetlen fájlszinten jelennek meg itt (Helyi profil adattár, Save Vault NAS és Biztonsági mentések). A Beállítások → Save Vault menüben vagy egy játék opcióiban készíthetsz biztonsági mentést."
                  : "Raw, uncompressed file-level game save backups (Local Profile Pool, Save Vault NAS, and Safety Snapshots) appear here. Enable or trigger a backup from Settings → Save Vault."}
              </p>
            </div>
          ) : (
            <div className="grid grid-cols-1 lg:grid-cols-2 xl:grid-cols-3 gap-4">
              {filteredSaves.map((entry) => {
                const cover = resolveAssetUrl(entry.coverPath);
                const sizeText =
                  entry.sizeBytes >= 1024 * 1024
                    ? `${(entry.sizeBytes / (1024 * 1024)).toFixed(1)} MB`
                    : `${Math.max(1, Math.round(entry.sizeBytes / 1024))} KB`;
                const badgeCls =
                  entry.storageKind === "vault"
                    ? "bg-sky-500/20 text-sky-200 border-sky-400/40"
                    : entry.storageKind === "safety"
                      ? "bg-amber-500/20 text-amber-200 border-amber-400/40"
                      : "bg-emerald-500/20 text-emerald-200 border-emerald-400/40";
                const badgeLabel =
                  entry.storageKind === "vault"
                    ? `Vault (${entry.backend.toUpperCase()})`
                    : entry.storageKind === "safety"
                      ? isHu
                        ? "Biztonsági (_safety)"
                        : "Safety Snapshot"
                      : isHu
                        ? "Helyi Profil"
                        : "Local Profile";
                return (
                  <div
                    key={entry.id}
                    className="rounded-2xl bg-black/50 border border-white/12 hover:border-sky-400/45 p-4 flex flex-col gap-3 transition"
                  >
                    <div className="flex items-start gap-3">
                      <div className="w-14 h-14 rounded-xl overflow-hidden bg-slate-900 border border-white/10 shrink-0 flex items-center justify-center">
                        {cover ? (
                          <img src={cover} alt="" className="w-full h-full object-cover" />
                        ) : (
                          <HardDrive className="w-6 h-6 text-sky-300/70" />
                        )}
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center justify-between gap-2">
                          <h3 className="text-sm font-bold text-white truncate">
                            {entry.gameTitle}
                          </h3>
                          <span
                            className={`px-2 py-0.5 rounded-full text-[10px] font-bold border shrink-0 flex items-center gap-1 ${badgeCls}`}
                          >
                            {entry.storageKind === "vault" ? (
                              <Cloud className="w-3 h-3" />
                            ) : entry.storageKind === "safety" ? (
                              <Shield className="w-3 h-3" />
                            ) : (
                              <HardDrive className="w-3 h-3" />
                            )}
                            <span>{badgeLabel}</span>
                          </span>
                        </div>
                        <p className="text-[11px] text-white/60 mt-0.5">
                          {entry.fileCount} {isHu ? "fájl" : "files"} • {sizeText} •{" "}
                          {new Date(entry.updatedAt).toLocaleString()}
                        </p>
                        {entry.sourceDir && (
                          <p
                            className="text-[10px] font-mono text-white/45 truncate mt-1"
                            title={entry.sourceDir}
                          >
                            {entry.sourceDir}
                          </p>
                        )}
                      </div>
                    </div>

                    {entry.sampleFiles.length > 0 && (
                      <div className="flex flex-wrap gap-1.5">
                        {entry.sampleFiles.slice(0, 6).map((fn) => (
                          <span
                            key={fn}
                            className="px-2 py-0.5 rounded-md bg-white/[0.06] border border-white/10 text-[10px] font-mono text-white/75 truncate max-w-[190px]"
                          >
                            {fn}
                          </span>
                        ))}
                        {entry.fileCount > entry.sampleFiles.length && (
                          <span className="px-2 py-0.5 rounded-md bg-white/[0.06] text-[10px] text-white/50">
                            +{entry.fileCount - entry.sampleFiles.length}
                          </span>
                        )}
                      </div>
                    )}

                    <div className="flex items-center gap-2 pt-1 mt-auto">
                      <button
                        onClick={() => {
                          ps5Audio.playSelect();
                          if (isTauriRuntime()) void api.revealPath(entry.backupPath);
                        }}
                        className="flex-1 h-9 px-3 rounded-xl bg-white/10 hover:bg-white hover:text-slate-950 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition"
                      >
                        <FolderOpen className="w-3.5 h-3.5" />
                        <span>{isHu ? "Mappa megnyitása" : "Open Folder"}</span>
                      </button>
                      <button
                        disabled={restoringSaveId === entry.id}
                        onClick={() => {
                          ps5Audio.playSelect();
                          setConfirmRestoreEntry(entry);
                        }}
                        className="flex-1 h-9 px-3 rounded-xl bg-sky-500/20 hover:bg-sky-400 text-sky-100 hover:text-slate-950 border border-sky-400/40 text-xs font-bold flex items-center justify-center gap-1.5 cursor-pointer transition disabled:opacity-50"
                      >
                        <RotateCcw className="w-3.5 h-3.5" />
                        <span>
                          {restoringSaveId === entry.id
                            ? isHu
                              ? "Visszaállítás..."
                              : "Restoring..."
                            : isHu
                              ? "Visszaállítás"
                              : "Restore"}
                        </span>
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          )
        ) : filtered.length === 0 ? (
          <div className="h-full ps5-glass rounded-3xl p-10 flex flex-col items-center justify-center text-center gap-3">
            {capturedMediaLoading ? (
              <>
                <Loader2 className="w-12 h-12 text-sky-400 animate-spin" />
                <h3 className="text-xl font-bold text-white">
                  {isHu ? "Betöltés..." : "Loading..."}
                </h3>
                <p className="text-sm text-white/60 max-w-lg">
                  {isHu
                    ? "A Save Vault tárhely anyagainak frissítése folyamatban a háttérben..."
                    : "Fetching fresh screenshots & clips from your Save Vault in the background..."}
                </p>
              </>
            ) : (
              <>
                <Camera className="w-14 h-14 text-sky-400/60" />
                <h3 className="text-xl font-bold text-white">
                  {isHu ? "A Médiatár jelenleg üres" : "Your Media Gallery is empty"}
                </h3>
                <p className="text-sm text-white/60 max-w-lg">
                  {isHu
                    ? "Játék közben nyomd meg röviden a Share / Create gombot 4K screenshothoz, vagy tartsd lenyomva Instant Replay videóhoz!"
                    : "Press Share / Create briefly during gameplay for a 4K screenshot, or hold it to save an Instant Replay clip!"}
                </p>
              </>
            )}
          </div>
        ) : (
          <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5 gap-4">
            {filtered.map((item) => {
              const preview = resolveAssetUrl(item.thumbPath) || resolveAssetUrl(item.localPath);
              const isVideo = item.kind === "video";
              const isCloudOffloaded = !item.localPath && Boolean(item.remoteRef);
              return (
                <div
                  key={item.id}
                  className="group relative rounded-2xl overflow-hidden bg-black/50 border border-white/12 hover:border-white/55 transition flex flex-col"
                >
                  <button
                    onClick={() => void openViewer(item)}
                    className="w-full aspect-video relative block cursor-pointer overflow-hidden"
                  >
                    {preview ? (
                      <img
                        src={preview}
                        alt={item.fileName}
                        className="w-full h-full object-cover group-hover:scale-105 transition duration-300"
                      />
                    ) : (
                      <div className="w-full h-full flex items-center justify-center bg-slate-900 text-sky-300">
                        {isVideo ? <Film className="w-8 h-8" /> : <Camera className="w-8 h-8" />}
                      </div>
                    )}
                    {isVideo && (
                      <span className="absolute inset-0 flex items-center justify-center bg-black/30">
                        <span className="w-11 h-11 rounded-full bg-white/90 text-slate-950 flex items-center justify-center shadow-lg">
                          <Play className="w-4 h-4 fill-current ml-0.5" />
                        </span>
                      </span>
                    )}
                    <span className="absolute top-2 left-2 px-2 py-0.5 rounded-full bg-black/75 text-[10px] font-bold text-white flex items-center gap-1">
                      {isVideo ? (
                        <Film className="w-3 h-3 text-fuchsia-300" />
                      ) : (
                        <Camera className="w-3 h-3 text-sky-300" />
                      )}
                      <span>
                        {isVideo
                          ? `${item.durationSecs ?? 30}s`
                          : item.width && item.height
                            ? `${item.width}×${item.height}`
                            : "PNG"}
                      </span>
                    </span>
                    {isCloudOffloaded && (
                      <span className="absolute top-2 right-2 px-2 py-0.5 rounded-full bg-sky-500/90 text-[9px] font-extrabold text-white uppercase flex items-center gap-1">
                        <Cloud className="w-3 h-3" />
                        <span>{item.remoteBackend || "Vault"}</span>
                      </span>
                    )}
                  </button>
                  <div className="px-3 py-2 flex items-center justify-between gap-2 bg-black/65">
                    <div className="min-w-0">
                      <p className="text-xs font-semibold text-white truncate">{item.gameTitle}</p>
                      <p className="text-[10px] text-white/50 truncate">
                        {new Date(item.createdAt).toLocaleString()}
                      </p>
                    </div>
                    <button
                      onClick={() => void deleteCapturedMedia(item.id)}
                      title={isHu ? "Törlés" : "Delete"}
                      className="p-1.5 rounded-lg hover:bg-rose-500/30 text-white/55 hover:text-rose-300 cursor-pointer shrink-0"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Restore Game Save Confirmation Dialog */}
      <AnimatePresence>
        {confirmRestoreEntry && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setConfirmRestoreEntry(null)}
            className="fixed inset-0 z-[260] bg-black/80 backdrop-blur-xl flex items-center justify-center p-6"
          >
            <motion.div
              initial={{ scale: 0.94, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              exit={{ scale: 0.94, opacity: 0 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-lg rounded-3xl ps5-glass border border-white/15 p-6 space-y-4"
            >
              <h3 className="text-lg font-bold text-white">
                {isHu ? "Játékmentés visszaállítása?" : "Restore Game Save?"}
              </h3>
              <p className="text-xs text-white/75 leading-relaxed">
                {isHu
                  ? `A(z) "${confirmRestoreEntry.gameTitle}" jelenlegi élő mentéséről automatikusan készül egy időbélyegzett biztonsági másolat (_safety), mielőtt a kiválasztott ${confirmRestoreEntry.fileCount} nyers mentésfájl visszaírásra kerülne.`
                  : `A timestamped safety backup (_safety) of "${confirmRestoreEntry.gameTitle}"'s current live save will be created automatically before restoring these ${confirmRestoreEntry.fileCount} raw save files.`}
              </p>
              {confirmRestoreEntry.sourceDir && (
                <p className="text-[11px] font-mono text-sky-200/80 bg-black/40 border border-white/10 rounded-xl px-3 py-2 break-all">
                  {confirmRestoreEntry.sourceDir}
                </p>
              )}
              <div className="flex items-center justify-end gap-2.5 pt-2">
                <button
                  onClick={() => {
                    ps5Audio.playBack();
                    setConfirmRestoreEntry(null);
                  }}
                  className="px-5 py-2.5 rounded-full bg-white/10 hover:bg-white/20 text-xs font-bold text-white cursor-pointer"
                >
                  {isHu ? "Mégse" : "Cancel"}
                </button>
                <button
                  disabled={restoringSaveId !== null}
                  onClick={() => void executeSaveRestore(confirmRestoreEntry)}
                  className="px-5 py-2.5 rounded-full bg-sky-400 hover:bg-sky-300 text-slate-950 text-xs font-extrabold cursor-pointer disabled:opacity-50"
                >
                  {isHu ? "Visszaállítás indítása" : "Restore Save Files"}
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* True Edge-to-Edge Fullscreen Viewer (4K Photos & Instant Replay Clips) */}
      <AnimatePresence>
        {viewerItem && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[185] w-screen h-screen bg-black flex items-center justify-center overflow-hidden"
          >
            {viewerLoading ? (
              <div className="flex flex-col items-center gap-4 text-white/90 w-full max-w-md px-6">
                <div className="relative w-16 h-16 rounded-3xl bg-sky-500/18 border border-sky-400/40 flex items-center justify-center shadow-[0_0_32px_rgba(56,189,248,0.35)]">
                  <Loader2 className="w-9 h-9 animate-spin text-sky-400" />
                </div>
                <div className="text-center space-y-1">
                  <p className="text-base font-bold text-white">
                    {isHu ? "Betöltés a Save Vault tárhelyről..." : "Loading from Save Vault..."}
                  </p>
                  <p className="text-xs font-mono text-sky-300 tabular-nums">
                    {vaultTransfer?.active
                      ? `${formatBitrate(vaultTransfer.bitsPerSec)} • ${vaultTransfer.percent}%`
                      : isHu
                        ? "Kapcsolódás a tárhelyhez..."
                        : "Connecting to Vault..."}
                  </p>
                </div>
                <div className="w-full h-2 rounded-full bg-white/12 overflow-hidden">
                  <div
                    className={`h-full rounded-full bg-gradient-to-r from-sky-400 to-cyan-300 transition-all duration-150 ${
                      vaultTransfer?.active && vaultTransfer.percent > 0 ? "" : "w-1/3 animate-pulse"
                    }`}
                    style={
                      vaultTransfer?.active && vaultTransfer.percent > 0
                        ? { width: `${vaultTransfer.percent}%` }
                        : undefined
                    }
                  />
                </div>
              </div>
            ) : viewerItem.kind === "video" && viewerUrl ? (
              <video
                src={viewerUrl}
                controls
                autoPlay
                className="w-screen h-screen object-contain bg-black"
              />
            ) : viewerUrl ? (
              <img
                src={viewerUrl}
                alt={viewerItem.fileName}
                className="w-screen h-screen object-contain select-none"
                draggable={false}
              />
            ) : null}

            {/* Floating Fullscreen Top Overlay Bar */}
            <div className="fixed top-0 inset-x-0 z-[190] px-6 py-4 bg-gradient-to-b from-black/80 via-black/40 to-transparent flex items-center justify-between gap-4">
              <div className="min-w-0">
                <p className="text-sm font-bold text-white truncate">
                  {viewerItem.gameTitle}
                  {filtered.length > 1 && (
                    <span className="ml-2 text-xs font-semibold text-white/60 tabular-nums">
                      ({filtered.findIndex((x) => x.id === viewerItem.id) + 1} / {filtered.length})
                    </span>
                  )}
                </p>
                <p className="text-xs text-white/60 truncate">
                  {viewerItem.fileName}
                  {viewerItem.remoteBackend ? ` • Save Vault (${viewerItem.remoteBackend})` : ""}
                </p>
              </div>

              <div className="flex items-center gap-2 shrink-0">
                {filtered.length > 1 && (
                  <>
                    <button
                      onClick={() => stepViewer(-1)}
                      className="w-10 h-10 rounded-full bg-white/15 hover:bg-white hover:text-slate-950 text-white flex items-center justify-center cursor-pointer transition"
                      aria-label="Previous"
                    >
                      <ChevronLeft className="w-5 h-5" />
                    </button>
                    <button
                      onClick={() => stepViewer(1)}
                      className="w-10 h-10 rounded-full bg-white/15 hover:bg-white hover:text-slate-950 text-white flex items-center justify-center cursor-pointer transition"
                      aria-label="Next"
                    >
                      <ChevronRight className="w-5 h-5" />
                    </button>
                  </>
                )}
                <button
                  onClick={() => {
                    void deleteCapturedMedia(viewerItem.id);
                    setViewerItem(null);
                  }}
                  className="px-4 h-10 rounded-full bg-rose-500/30 hover:bg-rose-500 text-rose-100 hover:text-white text-xs font-bold flex items-center gap-1.5 cursor-pointer transition"
                >
                  <Trash2 className="w-4 h-4" />
                  <span>{isHu ? "Törlés" : "Delete"}</span>
                </button>
                <button
                  onClick={() => setViewerItem(null)}
                  className="w-10 h-10 rounded-full bg-white/15 hover:bg-white hover:text-slate-950 text-white flex items-center justify-center cursor-pointer transition"
                >
                  <X className="w-5 h-5" />
                </button>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      <BottomHintBar
        hints={[
          { button: "dpad", label: isHu ? "Navigálás" : "Navigate" },
          { button: "cross", label: isHu ? "Megnyitás" : "Open" },
          { button: "circle", label: isHu ? "Vissza" : "Back" },
        ]}
      />
    </motion.div>
  );
};
