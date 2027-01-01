import React, { useCallback, useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Camera,
  ChevronLeft,
  ChevronRight,
  Cloud,
  Film,
  Loader2,
  Play,
  Trash2,
  X,
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { CapturedMediaItem, Game } from "../types";
import { formatBitrate } from "./TopBar";

interface GameMediaGalleryProps {
  game: Game;
}

/**
 * Per-Game Media Gallery (Médiatár) on the Game Hub page:
 * - Shows saved 4K Screenshots and Instant Replay clips for this game.
 * - Seamlessly previews & plays media even when offloaded to Save Vault (Samba / FTP / Google Drive)
 *   and deleted locally to save SSD space!
 */
export const GameMediaGallery: React.FC<GameMediaGalleryProps> = ({ game }) => {
  const settings = usePrimeStore((s) => s.settings);
  const capturedMedia = usePrimeStore((s) => s.capturedMedia);
  const capturedMediaLoading = usePrimeStore((s) => s.capturedMediaLoading);
  const vaultMediaOnline = usePrimeStore((s) => s.vaultMediaOnline);
  const loadCapturedMedia = usePrimeStore((s) => s.loadCapturedMedia);
  const deleteCapturedMedia = usePrimeStore((s) => s.deleteCapturedMedia);
  const openVideoPlayer = usePrimeStore((s) => s.openVideoPlayer);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const vaultTransfer = usePrimeStore((s) => s.vaultTransfer);

  const isHu = settings.language === "hu";
  const [viewerItem, setViewerItem] = useState<CapturedMediaItem | null>(null);
  const [viewerUrl, setViewerUrl] = useState<string | null>(null);
  const [viewerLoading, setViewerLoading] = useState(false);

  useEffect(() => {
    void loadCapturedMedia(game.id);
  }, [game.id, loadCapturedMedia]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    void listen("captured-media-updated", () => {
      void api.listCapturedMedia(null).then((all) => {
        usePrimeStore.setState({ capturedMedia: all });
      });
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const items = useMemo(
    () => capturedMedia.filter((m) => m.gameId === game.id),
    [capturedMedia, game.id],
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
          const playableVideos = items.filter(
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
    [isHu, pushToast, items, openVideoPlayer],
  );

  const stepViewer = useCallback(
    (delta: number) => {
      if (!viewerItem || items.length <= 1) return;
      const idx = items.findIndex((x) => x.id === viewerItem.id);
      if (idx < 0) return;
      const next = items[(idx + delta + items.length) % items.length];
      if (next) void openViewer(next);
    },
    [viewerItem, items, openViewer],
  );

  useConsoleInput(
    80,
    Boolean(viewerItem),
    useCallback(
      (action) => {
        if (!viewerItem) return false;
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
      },
      [viewerItem, stepViewer, deleteCapturedMedia],
    ),
  );

  return (
    <div className="ps5-glass rounded-3xl p-6 space-y-4">
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <div>
          <h3 className="text-lg font-semibold text-white flex items-center gap-2">
            <Camera className="w-5 h-5 text-sky-400" />
            <span>
              {isHu
                ? `Médiatár — Saját Screenshotok & Replay klipek (${items.length})`
                : `Media Gallery — Captured Screenshots & Replays (${items.length})`}
            </span>
          </h3>
          <p className="text-xs text-white/55 mt-0.5">
            {isHu
              ? "Játék közben Share/Create rövid nyomás = 4K Screenshot • Hosszú nyomás = Instant Replay klip."
              : "In-game Share/Create short press = 4K Screenshot • Long press = Instant Replay clip."}
          </p>
        </div>

        {/* Non-blocking Vault Preloader / Local Fallback Badge */}
        {capturedMediaLoading ? (
          <span className="inline-flex items-center gap-2 px-3 py-1.5 rounded-full bg-sky-500/15 border border-sky-400/35 text-xs font-semibold text-sky-200 shrink-0">
            <Loader2 className="w-3.5 h-3.5 animate-spin text-sky-400" />
            <span>{isHu ? "Betöltés..." : "Loading..."}</span>
          </span>
        ) : vaultMediaOnline === false ? (
          <span className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full bg-amber-500/15 border border-amber-400/35 text-[11px] font-semibold text-amber-200 shrink-0">
            <Cloud className="w-3.5 h-3.5 text-amber-300" />
            <span>{isHu ? "Helyi mód (Vault offline)" : "Local Fallback (Vault Offline)"}</span>
          </span>
        ) : null}
      </div>

      {items.length === 0 ? (
        <div className="rounded-2xl bg-black/25 border border-white/8 p-5 text-xs text-white/50 text-center flex items-center justify-center gap-2">
          {capturedMediaLoading ? (
            <>
              <Loader2 className="w-4 h-4 animate-spin text-sky-400" />
              <span className="text-sky-200 font-semibold">
                {isHu ? "Betöltés a Save Vault tárhelyről..." : "Loading from Save Vault..."}
              </span>
            </>
          ) : (
            <span>
              {isHu
                ? "Még nincs mentett screenshot vagy Instant Replay klip ehhez a játékhoz."
                : "No screenshots or Instant Replay clips captured for this game yet."}
            </span>
          )}
        </div>
      ) : (
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-3.5">
          {items.map((item) => {
            const preview = resolveAssetUrl(item.thumbPath) || resolveAssetUrl(item.localPath);
            const isVideo = item.kind === "video";
            const isCloudOffloaded = !item.localPath && Boolean(item.remoteRef);
            return (
              <div
                key={item.id}
                className="group relative rounded-2xl overflow-hidden bg-black/50 border border-white/12 hover:border-white/55 transition"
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
                      <span className="w-10 h-10 rounded-full bg-white/90 text-slate-950 flex items-center justify-center shadow-lg">
                        <Play className="w-4 h-4 fill-current ml-0.5" />
                      </span>
                    </span>
                  )}
                  <span className="absolute top-2 left-2 px-2 py-0.5 rounded-full bg-black/75 text-[10px] font-bold text-white flex items-center gap-1">
                    {isVideo ? <Film className="w-3 h-3 text-fuchsia-300" /> : <Camera className="w-3 h-3 text-sky-300" />}
                    <span>
                      {isVideo
                        ? `${item.durationSecs ?? 30}s`
                        : item.width && item.height
                          ? `${item.width}×${item.height}`
                          : "PNG"}
                    </span>
                  </span>
                  {isCloudOffloaded && (
                    <span
                      title={item.remoteRef ?? ""}
                      className="absolute top-2 right-2 px-2 py-0.5 rounded-full bg-sky-500/85 text-[9px] font-extrabold text-white uppercase flex items-center gap-1"
                    >
                      <Cloud className="w-3 h-3" />
                      <span>{item.remoteBackend || "Vault"}</span>
                    </span>
                  )}
                </button>
                <div className="px-2.5 py-2 flex items-center justify-between gap-2 bg-black/60">
                  <span className="text-[10px] text-white/65 truncate">
                    {new Date(item.createdAt).toLocaleString()}
                  </span>
                  <button
                    onClick={() => void deleteCapturedMedia(item.id)}
                    title={isHu ? "Törlés" : "Delete"}
                    className="p-1 rounded-lg hover:bg-rose-500/30 text-white/55 hover:text-rose-300 cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* True Edge-to-Edge Fullscreen Media Viewer / Replay Player */}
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
                    {isHu ? "Betöltés a Save Vault tárhelyről..." : "Streaming from Save Vault..."}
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

            <div className="fixed top-0 inset-x-0 z-[190] px-6 py-4 bg-gradient-to-b from-black/80 via-black/40 to-transparent flex items-center justify-between gap-4">
              <div className="min-w-0">
                <p className="text-sm font-bold text-white truncate">
                  {viewerItem.gameTitle}
                  {items.length > 1 && (
                    <span className="ml-2 text-xs font-semibold text-white/60 tabular-nums">
                      ({items.findIndex((x) => x.id === viewerItem.id) + 1} / {items.length})
                    </span>
                  )}
                </p>
                <p className="text-xs text-white/60 truncate">
                  {viewerItem.fileName}
                  {viewerItem.remoteBackend ? ` • Save Vault (${viewerItem.remoteBackend})` : ""}
                </p>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                {items.length > 1 && (
                  <>
                    <button
                      onClick={() => stepViewer(-1)}
                      className="w-10 h-10 rounded-full bg-white/15 hover:bg-white hover:text-slate-950 text-white flex items-center justify-center cursor-pointer transition"
                    >
                      <ChevronLeft className="w-5 h-5" />
                    </button>
                    <button
                      onClick={() => stepViewer(1)}
                      className="w-10 h-10 rounded-full bg-white/15 hover:bg-white hover:text-slate-950 text-white flex items-center justify-center cursor-pointer transition"
                    >
                      <ChevronRight className="w-5 h-5" />
                    </button>
                  </>
                )}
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
    </div>
  );
};
