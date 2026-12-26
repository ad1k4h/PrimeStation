import React, { useCallback, useEffect, useRef, useState } from "react";
import Hls from "hls.js";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertCircle,
  FastForward,
  Film,
  Gauge,
  Loader2,
  Pause,
  Play,
  Rewind,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { PSButtonGlyph } from "./PS5Icons";

const PLAYBACK_RATES = [0.75, 1, 1.25, 1.5, 2] as const;

function formatTime(secs: number): string {
  if (!Number.isFinite(secs) || secs < 0) return "0:00";
  const total = Math.floor(secs);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}

/**
 * PrimeStation Native 100% Controller-Controlled Video Player:
 * - Adaptive HD streaming via `hls.js` (Steam `.m3u8` trailers) + native MP4/WebM support
 * - Full DualSense / DualShock / Xbox controller transport:
 *     ✕/A = Play/Pause  •  ◀/▶ or L1/R1 = Seek ±10s  •  ▲/▼ = Volume
 *     L2/R2 = Prev/Next Trailer  •  □/X = Mute  •  △/Y = Speed  •  ○/B = Close
 */
export const VideoPlayerModal: React.FC = () => {
  const videoPlayer = usePrimeStore((s) => s.videoPlayer);
  const closeVideoPlayer = usePrimeStore((s) => s.closeVideoPlayer);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const settings = usePrimeStore((s) => s.settings);

  const isHu = settings.language === "hu";
  const isOpen = Boolean(videoPlayer && videoPlayer.tracks.length > 0);

  const [trackIdx, setTrackIdx] = useState(0);
  const [paused, setPaused] = useState(false);
  const [buffering, setBuffering] = useState(true);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [bufferedEnd, setBufferedEnd] = useState(0);
  const [volume, setVolume] = useState(0.85);
  const [muted, setMuted] = useState(false);
  const [rateIdx, setRateIdx] = useState(1); // 1x
  const [qualityLabel, setQualityLabel] = useState<string>("HD");
  const [osdVisible, setOsdVisible] = useState(true);
  const [actionFlash, setActionFlash] = useState<{
    id: number;
    icon: "play" | "pause" | "rw" | "ff" | "vol" | "mute" | "speed";
    label: string;
  } | null>(null);

  const videoRef = useRef<HTMLVideoElement | null>(null);
  const hlsRef = useRef<Hls | null>(null);
  const osdTimerRef = useRef<number | null>(null);
  const flashTimerRef = useRef<number | null>(null);

  const tracks = videoPlayer?.tracks ?? [];
  const safeIdx = Math.max(0, Math.min(trackIdx, Math.max(0, tracks.length - 1)));
  const activeTrack = tracks[safeIdx] ?? null;

  // Sync initial index when opened
  useEffect(() => {
    if (videoPlayer) {
      setTrackIdx(Math.max(0, Math.min(videoPlayer.initialIndex, videoPlayer.tracks.length - 1)));
      setRateIdx(1);
      setErrorMsg(null);
      setOsdVisible(true);
    }
  }, [videoPlayer]);

  // Auto-close video player if a game starts launching & duck ambient audio while open
  useEffect(() => {
    if (runningGame && isOpen) {
      closeVideoPlayer();
      return;
    }
    const perf = settings.performance;
    const muteForGame = Boolean(runningGame) && (!perf?.gameModeEnabled || perf.suspendAudioInGame);
    ps5Audio.setAmbientSuspended(isOpen || muteForGame);
  }, [isOpen, runningGame, settings.performance, closeVideoPlayer]);

  const bumpOsd = useCallback((keepVisible = false) => {
    setOsdVisible(true);
    if (osdTimerRef.current) {
      window.clearTimeout(osdTimerRef.current);
      osdTimerRef.current = null;
    }
    if (!keepVisible) {
      osdTimerRef.current = window.setTimeout(() => {
        if (videoRef.current && !videoRef.current.paused) {
          setOsdVisible(false);
        }
      }, 3400);
    }
  }, []);

  const triggerFlash = useCallback(
    (
      icon: "play" | "pause" | "rw" | "ff" | "vol" | "mute" | "speed",
      label: string,
    ) => {
      setActionFlash({ id: Date.now(), icon, label });
      if (flashTimerRef.current) window.clearTimeout(flashTimerRef.current);
      flashTimerRef.current = window.setTimeout(() => setActionFlash(null), 900);
    },
    [],
  );

  // Attach HLS.js or native HTML5 media stream whenever activeTrack changes
  useEffect(() => {
    if (!isOpen || !activeTrack) return;
    const video = videoRef.current;
    if (!video) return;

    // Clean up previous HLS instance
    if (hlsRef.current) {
      hlsRef.current.destroy();
      hlsRef.current = null;
    }

    setBuffering(true);
    setErrorMsg(null);
    setCurrentTime(0);
    setDuration(0);
    setBufferedEnd(0);
    setQualityLabel("HD");
    bumpOsd(false);

    const url = activeTrack.streamUrl;
    const isHls = url.toLowerCase().includes(".m3u8");

    if (isHls && Hls.isSupported()) {
      const hls = new Hls({
        enableWorker: true,
        lowLatencyMode: false,
        startLevel: -1, // auto-select highest quality supported by bandwidth
        capLevelToPlayerSize: false,
      });
      hlsRef.current = hls;
      hls.loadSource(url);
      hls.attachMedia(video);
      hls.on(Hls.Events.MANIFEST_PARSED, () => {
        // Prefer the crispest HD rendition right away for living-room 4K TVs!
        if (hls.levels.length > 0) {
          const bestIdx = hls.levels.length - 1;
          hls.currentLevel = bestIdx;
          const h = hls.levels[bestIdx]?.height;
          if (h) setQualityLabel(h >= 2160 ? "4K UHD" : `${h}p HD`);
        }
        video.volume = volume;
        video.muted = muted;
        video.playbackRate = PLAYBACK_RATES[rateIdx];
        void video.play().catch(() => setPaused(true));
      });
      hls.on(Hls.Events.LEVEL_SWITCHED, (_ev, data) => {
        const h = hls.levels[data.level]?.height;
        if (h) setQualityLabel(h >= 2160 ? "4K UHD" : `${h}p HD`);
      });
      hls.on(Hls.Events.ERROR, (_ev, data) => {
        if (data.fatal) {
          if (data.type === Hls.ErrorTypes.NETWORK_ERROR) {
            hls.startLoad();
          } else if (data.type === Hls.ErrorTypes.MEDIA_ERROR) {
            hls.recoverMediaError();
          } else {
            setBuffering(false);
            setErrorMsg(
              isHu
                ? "A videó stream nem érhető el jelenleg."
                : "Video stream could not be loaded.",
            );
          }
        }
      });
    } else {
      // Native Safari HLS or direct MP4/WebM playback
      video.src = url;
      video.volume = volume;
      video.muted = muted;
      video.playbackRate = PLAYBACK_RATES[rateIdx];
      void video.play().catch(() => setPaused(true));
    }

    return () => {
      if (hlsRef.current) {
        hlsRef.current.destroy();
        hlsRef.current = null;
      }
      video.pause();
      video.removeAttribute("src");
      video.load();
    };
  }, [isOpen, activeTrack?.id, activeTrack?.streamUrl]);

  // Sync volume/mute/speed cleanly without restarting playback
  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    v.volume = volume;
    v.muted = muted;
    v.playbackRate = PLAYBACK_RATES[rateIdx];
  }, [volume, muted, rateIdx]);

  useEffect(() => {
    return () => {
      if (osdTimerRef.current) window.clearTimeout(osdTimerRef.current);
      if (flashTimerRef.current) window.clearTimeout(flashTimerRef.current);
    };
  }, []);

  const togglePlay = useCallback(() => {
    const v = videoRef.current;
    if (!v) return;
    ps5Audio.playSelect();
    if (v.paused) {
      void v.play();
      setPaused(false);
      triggerFlash("play", isHu ? "Lejátszás" : "Play");
      bumpOsd(false);
    } else {
      v.pause();
      setPaused(true);
      triggerFlash("pause", isHu ? "Szünet" : "Paused");
      bumpOsd(true);
    }
  }, [isHu, triggerFlash, bumpOsd]);

  const seekBy = useCallback(
    (deltaSec: number) => {
      const v = videoRef.current;
      if (!v) return;
      ps5Audio.playMove();
      const maxT = Number.isFinite(v.duration) && v.duration > 0 ? v.duration : 99999;
      const next = Math.max(0, Math.min(maxT, v.currentTime + deltaSec));
      v.currentTime = next;
      setCurrentTime(next);
      triggerFlash(deltaSec < 0 ? "rw" : "ff", `${deltaSec > 0 ? "+" : ""}${deltaSec}s`);
      bumpOsd(v.paused);
    },
    [triggerFlash, bumpOsd],
  );

  const stepVolume = useCallback(
    (delta: number) => {
      ps5Audio.playMove();
      setMuted(false);
      setVolume((prev) => {
        const next = Math.max(0, Math.min(1, Math.round((prev + delta) * 10) / 10));
        triggerFlash("vol", `${Math.round(next * 100)}%`);
        return next;
      });
      bumpOsd(paused);
    },
    [paused, triggerFlash, bumpOsd],
  );

  const toggleMute = useCallback(() => {
    ps5Audio.playMove();
    setMuted((prev) => {
      const next = !prev;
      triggerFlash(next ? "mute" : "vol", next ? (isHu ? "Némítva" : "Muted") : `${Math.round(volume * 100)}%`);
      return next;
    });
    bumpOsd(paused);
  }, [isHu, volume, paused, triggerFlash, bumpOsd]);

  const cycleSpeed = useCallback(() => {
    ps5Audio.playTab();
    setRateIdx((prev) => {
      const next = (prev + 1) % PLAYBACK_RATES.length;
      triggerFlash("speed", `${PLAYBACK_RATES[next]}x`);
      return next;
    });
    bumpOsd(paused);
  }, [paused, triggerFlash, bumpOsd]);

  const prevTrack = useCallback(() => {
    if (tracks.length <= 1) {
      seekBy(-10);
      return;
    }
    ps5Audio.playTab();
    setTrackIdx((i) => (i - 1 + tracks.length) % tracks.length);
  }, [tracks.length, seekBy]);

  const nextTrack = useCallback(() => {
    if (tracks.length <= 1) {
      seekBy(10);
      return;
    }
    ps5Audio.playTab();
    setTrackIdx((i) => (i + 1) % tracks.length);
  }, [tracks.length, seekBy]);

  // Priority 94: full 100% controller ownership while playing trailers/videos!
  useConsoleInput(
    94,
    isOpen,
    useCallback(
      (action) => {
        if (action === "circle") {
          ps5Audio.playBack();
          closeVideoPlayer();
          return true;
        }
        if (action === "cross") {
          togglePlay();
          return true;
        }
        if (action === "left" || action === "l1") {
          seekBy(-10);
          return true;
        }
        if (action === "right" || action === "r1") {
          seekBy(10);
          return true;
        }
        if (action === "up") {
          stepVolume(0.1);
          return true;
        }
        if (action === "down") {
          stepVolume(-0.1);
          return true;
        }
        if (action === "square") {
          toggleMute();
          return true;
        }
        if (action === "triangle") {
          cycleSpeed();
          return true;
        }
        if (action === "l2") {
          prevTrack();
          return true;
        }
        if (action === "r2") {
          nextTrack();
          return true;
        }
        return true;
      },
      [closeVideoPlayer, togglePlay, seekBy, stepVolume, toggleMute, cycleSpeed, prevTrack, nextTrack],
    ),
  );

  const progressPct = duration > 0 ? Math.min(100, (currentTime / duration) * 100) : 0;
  const bufferedPct = duration > 0 ? Math.min(100, (bufferedEnd / duration) * 100) : 0;
  const posterUrl = activeTrack?.thumbnail
    ? resolveAssetUrl(activeTrack.thumbnail) || activeTrack.thumbnail
    : undefined;

  return (
    <AnimatePresence>
      {isOpen && activeTrack && (
        <motion.div
          key="ps5-prime-video-player"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.2 }}
          onMouseMove={() => bumpOsd(paused)}
          className="fixed inset-0 z-[175] bg-black flex items-center justify-center overflow-hidden select-none"
        >
          {/* Full-Viewport Native HTML5 / HLS Video Canvas */}
          <video
            ref={videoRef}
            poster={posterUrl}
            playsInline
            onClick={togglePlay}
            onPlaying={() => {
              setPaused(false);
              setBuffering(false);
            }}
            onPause={() => {
              setPaused(true);
              bumpOsd(true);
            }}
            onWaiting={() => setBuffering(true)}
            onCanPlay={() => setBuffering(false)}
            onLoadedMetadata={(e) => {
              const v = e.currentTarget;
              if (Number.isFinite(v.duration)) setDuration(v.duration);
              if (v.videoHeight) {
                setQualityLabel(v.videoHeight >= 2160 ? "4K UHD" : `${v.videoHeight}p HD`);
              }
            }}
            onTimeUpdate={(e) => {
              const v = e.currentTarget;
              setCurrentTime(v.currentTime);
              if (v.buffered.length > 0) {
                setBufferedEnd(v.buffered.end(v.buffered.length - 1));
              }
            }}
            onEnded={() => {
              if (tracks.length > 1 && safeIdx < tracks.length - 1) {
                setTrackIdx((i) => i + 1);
              } else {
                setPaused(true);
                bumpOsd(true);
              }
            }}
            onError={() => {
              setBuffering(false);
              setErrorMsg(
                isHu
                  ? "A videó lejátszása sikertelen. Próbáld a következő előzetest (R2)."
                  : "Unable to play this video stream. Try the next trailer (R2).",
              );
            }}
            className="w-full h-full object-contain bg-black cursor-pointer"
          />

          {/* Buffering Spinner */}
          {buffering && !errorMsg && (
            <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
              <div className="w-20 h-20 rounded-full bg-black/65 backdrop-blur-xl border border-white/15 flex items-center justify-center shadow-2xl">
                <Loader2 className="w-9 h-9 text-sky-400 animate-spin" />
              </div>
            </div>
          )}

          {/* Error State Overlay */}
          {errorMsg && (
            <div className="absolute inset-0 bg-black/80 backdrop-blur-xl flex flex-col items-center justify-center p-8 text-center gap-4">
              <AlertCircle className="w-12 h-12 text-rose-400" />
              <p className="text-lg font-semibold text-white">{activeTrack.title}</p>
              <p className="text-sm text-white/70 max-w-md">{errorMsg}</p>
              <div className="flex items-center gap-3 pt-2">
                {tracks.length > 1 && (
                  <button
                    onClick={nextTrack}
                    className="h-11 px-6 rounded-full bg-sky-500 text-white font-semibold text-sm flex items-center gap-2 cursor-pointer"
                  >
                    <SkipForward className="w-4 h-4" />
                    <span>{isHu ? "Következő előzetes" : "Next Trailer"}</span>
                  </button>
                )}
                <button
                  onClick={closeVideoPlayer}
                  className="h-11 px-6 rounded-full bg-white text-slate-950 font-semibold text-sm cursor-pointer"
                >
                  {isHu ? "Bezárás" : "Close"}
                </button>
              </div>
            </div>
          )}

          {/* Center Controller Action Flash Pill (Play/Pause/Seek/Volume/Speed) */}
          <AnimatePresence>
            {actionFlash && (
              <motion.div
                key={actionFlash.id}
                initial={{ opacity: 0, scale: 0.85 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 1.08 }}
                transition={{ duration: 0.16 }}
                className="pointer-events-none absolute inset-0 flex items-center justify-center"
              >
                <div className="px-6 py-4 rounded-3xl bg-black/72 backdrop-blur-xl border border-white/20 flex items-center gap-3 shadow-2xl">
                  {actionFlash.icon === "play" && <Play className="w-7 h-7 text-white fill-white" />}
                  {actionFlash.icon === "pause" && <Pause className="w-7 h-7 text-white fill-white" />}
                  {actionFlash.icon === "rw" && <Rewind className="w-7 h-7 text-sky-300" />}
                  {actionFlash.icon === "ff" && <FastForward className="w-7 h-7 text-sky-300" />}
                  {actionFlash.icon === "vol" && <Volume2 className="w-7 h-7 text-emerald-300" />}
                  {actionFlash.icon === "mute" && <VolumeX className="w-7 h-7 text-rose-400" />}
                  {actionFlash.icon === "speed" && <Gauge className="w-7 h-7 text-amber-300" />}
                  <span className="text-lg font-bold text-white tabular-nums">
                    {actionFlash.label}
                  </span>
                </div>
              </motion.div>
            )}
          </AnimatePresence>

          {/* Auto-Hiding Cinematic Console OSD (Header + Scrubber + Transport + Controller Hints) */}
          <AnimatePresence>
            {(osdVisible || paused) && !errorMsg && (
              <>
                {/* Top Info Header */}
                <motion.div
                  initial={{ opacity: 0, y: -16 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -16 }}
                  transition={{ duration: 0.2 }}
                  className="absolute inset-x-0 top-0 px-8 xl:px-12 pt-7 pb-14 bg-gradient-to-b from-black/88 via-black/45 to-transparent flex items-start justify-between gap-4"
                >
                  <div className="min-w-0 space-y-1">
                    <div className="flex items-center gap-2 flex-wrap">
                      <span className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full bg-sky-500/25 border border-sky-400/45 text-sky-200 text-[11px] font-bold uppercase tracking-wider">
                        <Film className="w-3 h-3" />
                        <span>PrimeVideo</span>
                      </span>
                      {activeTrack.badge && (
                        <span className="px-2.5 py-0.5 rounded-full bg-white/12 border border-white/15 text-white/85 text-[11px] font-semibold">
                          {activeTrack.badge}
                        </span>
                      )}
                      <span className="px-2 py-0.5 rounded-md bg-emerald-500/20 border border-emerald-400/35 text-emerald-200 text-[10px] font-bold">
                        {qualityLabel}
                      </span>
                      {PLAYBACK_RATES[rateIdx] !== 1 && (
                        <span className="px-2 py-0.5 rounded-md bg-amber-500/22 border border-amber-400/40 text-amber-200 text-[10px] font-bold">
                          {PLAYBACK_RATES[rateIdx]}x
                        </span>
                      )}
                      {tracks.length > 1 && (
                        <span className="text-xs text-white/60 font-semibold tabular-nums">
                          {safeIdx + 1} / {tracks.length}
                        </span>
                      )}
                    </div>
                    <h2 className="text-2xl xl:text-3xl font-semibold text-white truncate drop-shadow">
                      {activeTrack.title}
                    </h2>
                    {activeTrack.subtitle && (
                      <p className="text-sm text-white/65 truncate">{activeTrack.subtitle}</p>
                    )}
                  </div>

                  <button
                    onClick={closeVideoPlayer}
                    aria-label="Close video player"
                    className="w-11 h-11 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 border border-white/20 flex items-center justify-center transition cursor-pointer shrink-0"
                  >
                    <X className="w-5 h-5" />
                  </button>
                </motion.div>

                {/* Bottom Transport Deck + Scrubber + Controller Bar */}
                <motion.div
                  initial={{ opacity: 0, y: 18 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: 18 }}
                  transition={{ duration: 0.2 }}
                  className="absolute inset-x-0 bottom-0 px-8 xl:px-12 pb-7 pt-16 bg-gradient-to-t from-black/92 via-black/62 to-transparent space-y-4"
                >
                  {/* Interactive Progress Scrubber */}
                  <div className="space-y-2">
                    <div
                      onClick={(e) => {
                        const rect = e.currentTarget.getBoundingClientRect();
                        const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
                        if (videoRef.current && duration > 0) {
                          videoRef.current.currentTime = ratio * duration;
                          setCurrentTime(ratio * duration);
                        }
                      }}
                      className="relative h-2.5 rounded-full bg-white/16 cursor-pointer overflow-hidden group"
                    >
                      <div
                        className="absolute inset-y-0 left-0 bg-white/28 rounded-full transition-all duration-200"
                        style={{ width: `${bufferedPct}%` }}
                      />
                      <div
                        className="absolute inset-y-0 left-0 bg-gradient-to-r from-sky-400 to-cyan-300 rounded-full transition-all duration-100"
                        style={{ width: `${progressPct}%` }}
                      />
                    </div>

                    <div className="flex items-center justify-between text-xs font-semibold tabular-nums text-white/80">
                      <span>{formatTime(currentTime)}</span>
                      <span>{duration > 0 ? formatTime(duration) : "--:--"}</span>
                    </div>
                  </div>

                  {/* Transport Controls & Volume Gauge */}
                  <div className="flex items-center justify-between gap-4 flex-wrap">
                    <div className="flex items-center gap-2.5">
                      {tracks.length > 1 && (
                        <button
                          onClick={prevTrack}
                          className="w-10 h-10 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                        >
                          <SkipBack className="w-4 h-4" />
                        </button>
                      )}
                      <button
                        onClick={() => seekBy(-10)}
                        className="h-10 px-3.5 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-xs font-bold flex items-center gap-1.5 transition cursor-pointer"
                      >
                        <Rewind className="w-4 h-4" />
                        <span>-10s</span>
                      </button>
                      <button
                        onClick={togglePlay}
                        className="w-12 h-12 rounded-full bg-white text-slate-950 hover:bg-sky-200 flex items-center justify-center shadow-xl transition cursor-pointer"
                      >
                        {paused ? (
                          <Play className="w-5 h-5 fill-current ml-0.5" />
                        ) : (
                          <Pause className="w-5 h-5 fill-current" />
                        )}
                      </button>
                      <button
                        onClick={() => seekBy(10)}
                        className="h-10 px-3.5 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-xs font-bold flex items-center gap-1.5 transition cursor-pointer"
                      >
                        <span>+10s</span>
                        <FastForward className="w-4 h-4" />
                      </button>
                      {tracks.length > 1 && (
                        <button
                          onClick={nextTrack}
                          className="w-10 h-10 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                        >
                          <SkipForward className="w-4 h-4" />
                        </button>
                      )}
                    </div>

                    {/* Volume & Speed */}
                    <div className="flex items-center gap-3">
                      <button
                        onClick={cycleSpeed}
                        className="h-9 px-3 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-xs font-bold tabular-nums transition cursor-pointer"
                      >
                        {PLAYBACK_RATES[rateIdx]}x
                      </button>
                      <button
                        onClick={toggleMute}
                        className="w-9 h-9 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                      >
                        {muted || volume === 0 ? (
                          <VolumeX className="w-4 h-4 text-rose-400" />
                        ) : (
                          <Volume2 className="w-4 h-4 text-emerald-300" />
                        )}
                      </button>
                      <div className="w-24 h-2 rounded-full bg-white/18 overflow-hidden">
                        <div
                          className="h-full bg-emerald-400 rounded-full transition-all"
                          style={{ width: `${muted ? 0 : Math.round(volume * 100)}%` }}
                        />
                      </div>
                    </div>
                  </div>

                  {/* Controller Legend Row */}
                  <div className="flex items-center justify-center gap-5 flex-wrap text-[11px] text-white/65 pt-1 border-t border-white/10">
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="cross" />
                      <span>{paused ? (isHu ? "Lejátszás" : "Play") : isHu ? "Szünet" : "Pause"}</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="l1" />
                      <PSButtonGlyph button="r1" />
                      <span>{isHu ? "Tekerés ±10 mp" : "Seek ±10s"}</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="dpad" />
                      <span>{isHu ? "▲/▼ Hangerő • ◀/▶ Tekerés" : "▲/▼ Volume • ◀/▶ Seek"}</span>
                    </span>
                    {tracks.length > 1 && (
                      <span className="flex items-center gap-1.5">
                        <PSButtonGlyph button="l2" />
                        <PSButtonGlyph button="r2" />
                        <span>{isHu ? "Előző / Következő videó" : "Prev / Next Video"}</span>
                      </span>
                    )}
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="square" />
                      <span>{isHu ? "Némítás" : "Mute"}</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="triangle" />
                      <span>{isHu ? "Sebesség" : "Speed"}</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="circle" />
                      <span>{isHu ? "Bezárás" : "Close"}</span>
                    </span>
                  </div>
                </motion.div>
              </>
            )}
          </AnimatePresence>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
