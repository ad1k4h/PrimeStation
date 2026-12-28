import React, { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Camera, Cloud, Film, Loader2, Play, Trash2, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { CapturedMediaItem, Game } from "../types";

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
  const loadCapturedMedia = usePrimeStore((s) => s.loadCapturedMedia);
  const captureScreenshot = usePrimeStore((s) => s.captureScreenshot);
  const deleteCapturedMedia = usePrimeStore((s) => s.deleteCapturedMedia);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isHu = settings.language === "hu";
  const [viewerItem, setViewerItem] = useState<CapturedMediaItem | null>(null);
  const [viewerUrl, setViewerUrl] = useState<string | null>(null);
  const [viewerLoading, setViewerLoading] = useState(false);

  useEffect(() => {
    void loadCapturedMedia(game.id);
  }, [game.id, loadCapturedMedia]);

  const items = useMemo(
    () => capturedMedia.filter((m) => m.gameId === game.id),
    [capturedMedia, game.id],
  );

  const openViewer = async (item: CapturedMediaItem) => {
    ps5Audio.playSelect();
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
  };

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
        {settings.capture?.screenshotEnabled !== false && (
          <button
            onClick={() => void captureScreenshot(game.id, game.title)}
            className="px-4 py-2 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer"
          >
            <Camera className="w-3.5 h-3.5" />
            <span>{isHu ? "Teszt Screenshot" : "Take Screenshot"}</span>
          </button>
        )}
      </div>

      {items.length === 0 ? (
        <div className="rounded-2xl bg-black/25 border border-white/8 p-5 text-xs text-white/50 text-center">
          {isHu
            ? "Még nincs mentett screenshot vagy Instant Replay klip ehhez a játékhoz."
            : "No screenshots or Instant Replay clips captured for this game yet."}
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

      {/* Fullscreen Media Viewer / Replay Player */}
      <AnimatePresence>
        {viewerItem && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setViewerItem(null)}
            className="fixed inset-0 z-[165] bg-black/92 backdrop-blur-2xl flex items-center justify-center p-6"
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="relative max-w-6xl w-full flex flex-col items-center gap-4"
            >
              <button
                onClick={() => setViewerItem(null)}
                className="self-end w-10 h-10 rounded-full bg-white/15 hover:bg-white/30 text-white flex items-center justify-center cursor-pointer"
              >
                <X className="w-5 h-5" />
              </button>
              {viewerLoading ? (
                <div className="py-24 flex flex-col items-center gap-3 text-white/80">
                  <Loader2 className="w-10 h-10 animate-spin text-sky-400" />
                  <p className="text-sm font-medium">
                    {isHu
                      ? "Betöltés a Save Vault tárhelyről..."
                      : "Streaming from Save Vault..."}
                  </p>
                </div>
              ) : viewerItem.kind === "video" && viewerUrl ? (
                <video
                  src={viewerUrl}
                  controls
                  autoPlay
                  className="max-h-[78vh] w-full rounded-2xl shadow-2xl bg-black"
                />
              ) : viewerUrl ? (
                <img
                  src={viewerUrl}
                  alt={viewerItem.fileName}
                  className="max-h-[78vh] max-w-full rounded-2xl shadow-2xl object-contain"
                />
              ) : null}
              <p className="text-xs text-white/60">
                {viewerItem.gameTitle} • {viewerItem.fileName}
                {viewerItem.remoteBackend ? ` • Save Vault (${viewerItem.remoteBackend})` : ""}
              </p>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};
