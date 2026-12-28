import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Check,
  Crop,
  Image as ImageIcon,
  Maximize2,
  Move,
  RotateCcw,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { controllerBus, useConsoleInput } from "../input/controllerEngine";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { TileCrop } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

const MIN_ZOOM = 0.5;
const MAX_ZOOM = 2.6;

function clamp(val: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, val));
}

export const TileCropEditorModal: React.FC = () => {
  const tileCropGameId = usePrimeStore((s) => s.tileCropGameId);
  const setTileCropGameId = usePrimeStore((s) => s.setTileCropGameId);
  const saveGameTileCrop = usePrimeStore((s) => s.saveGameTileCrop);
  const games = usePrimeStore((s) => s.games);
  const settings = usePrimeStore((s) => s.settings);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isHu = settings.language === "hu";
  const game = useMemo(
    () => (tileCropGameId ? games.find((g) => g.id === tileCropGameId) ?? null : null),
    [tileCropGameId, games],
  );

  const [offsetX, setOffsetX] = useState(0);
  const [offsetY, setOffsetY] = useState(0);
  const [zoom, setZoom] = useState(1.0);
  const [source, setSource] = useState<"cover" | "hero">("cover");
  const [imgDims, setImgDims] = useState<{ w: number; h: number }>({ w: 600, h: 900 });
  const [saving, setSaving] = useState(false);
  const [presetCycleIdx, setPresetCycleIdx] = useState(0);

  const draggingRef = useRef(false);
  const dragStartRef = useRef<{ x: number; y: number; ox: number; oy: number }>({
    x: 0,
    y: 0,
    ox: 0,
    oy: 0,
  });
  const previewBoxRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!game) return;
    const c = game.tileCrop;
    setOffsetX(c ? clamp(c.offsetX, -100, 100) : 0);
    setOffsetY(c ? clamp(c.offsetY, -100, 100) : 0);
    setZoom(c ? clamp(c.zoom, MIN_ZOOM, MAX_ZOOM) : 1.0);
    setSource(c?.source === "hero" && game.heroPath ? "hero" : game.coverPath ? "cover" : "hero");
    setPresetCycleIdx(0);
  }, [game]);

  const coverUrl = resolveAssetUrl(game?.coverPath);
  const heroUrl = resolveAssetUrl(game?.heroPath);
  const hasBothSources = Boolean(coverUrl && heroUrl);
  const activeImgUrl = source === "hero" ? heroUrl || coverUrl : coverUrl || heroUrl;

  // Compute exact pixel-matched geometry matching Rust's `render_custom_crop_tile`
  const aspectRatio = imgDims.h > 0 ? imgDims.w / imgDims.h : 0.667;
  // At zoom=1.0 (`object-cover` baseline), shorter side fills 100% of the square box!
  const baseWidthPct = aspectRatio >= 1 ? aspectRatio * 100 : 100;
  const baseHeightPct = aspectRatio >= 1 ? 100 : (1 / aspectRatio) * 100;
  const fitFullZoom = Number((aspectRatio >= 1 ? 1 / aspectRatio : aspectRatio).toFixed(2));

  const applyPreset = useCallback(
    (preset: "fit" | "top" | "center" | "bottom" | "zoom_in") => {
      ps5Audio.playSelect();
      if (preset === "fit") {
        setZoom(clamp(fitFullZoom, MIN_ZOOM, 1.0));
        setOffsetX(0);
        setOffsetY(0);
      } else if (preset === "top") {
        setZoom(1.0);
        setOffsetX(0);
        setOffsetY(clamp(((baseHeightPct - 100) / 100) * 100, -100, 100));
      } else if (preset === "center") {
        setZoom(1.0);
        setOffsetX(0);
        setOffsetY(0);
      } else if (preset === "bottom") {
        setZoom(1.0);
        setOffsetX(0);
        setOffsetY(clamp(-((baseHeightPct - 100) / 100) * 100, -100, 100));
      } else if (preset === "zoom_in") {
        setZoom(1.25);
        setOffsetX(0);
        setOffsetY(0);
      }
    },
    [fitFullZoom, baseHeightPct],
  );

  const handleSave = useCallback(
    async (resetAuto = false) => {
      if (!game || saving) return;
      ps5Audio.playSelect();
      setSaving(true);
      try {
        const payload: TileCrop | null = resetAuto
          ? null
          : {
              offsetX: Number(offsetX.toFixed(1)),
              offsetY: Number(offsetY.toFixed(1)),
              zoom: Number(zoom.toFixed(2)),
              source,
            };
        await saveGameTileCrop(game.id, payload);
        pushToast({
          title: isHu ? "Csempe kép elmentve" : "Tile Artwork Saved",
          subtitle: resetAuto
            ? isHu
              ? `${game.title} • Automatikus igazítás visszaállítva`
              : `${game.title} • Reset to Auto framing`
            : `${game.title} • ${Math.round(zoom * 100)}%`,
          kind: "success",
        });
        setTileCropGameId(null);
      } catch (e) {
        pushToast({
          title: isHu ? "Mentési hiba" : "Save Error",
          subtitle: String(e),
          kind: "warning",
        });
      } finally {
        setSaving(false);
      }
    },
    [game, saving, offsetX, offsetY, zoom, source, saveGameTileCrop, pushToast, isHu, setTileCropGameId],
  );

  // Smooth Left Stick panning & L2/R2 analog trigger zooming
  useEffect(() => {
    if (!game) return;
    return controllerBus.subscribeSticks((st) => {
      if (Math.abs(st.lx) > 0.18 || Math.abs(st.ly) > 0.18) {
        setOffsetX((x) => clamp(x + st.lx * 2.6, -100, 100));
        setOffsetY((y) => clamp(y + st.ly * 2.6, -100, 100));
      }
      if (st.r2 > 0.2) {
        setZoom((z) => clamp(z + st.r2 * 0.035, MIN_ZOOM, MAX_ZOOM));
      } else if (st.l2 > 0.2) {
        setZoom((z) => clamp(z - st.l2 * 0.035, MIN_ZOOM, MAX_ZOOM));
      }
    });
  }, [game]);

  // Full 100% Controller Input (Priority 92: above GameOptionsModal=80, below VirtualKeyboard=100)
  useConsoleInput(
    92,
    Boolean(game),
    useCallback(
      (action) => {
        if (action === "left") {
          setOffsetX((x) => clamp(x - 5, -100, 100));
          return true;
        }
        if (action === "right") {
          setOffsetX((x) => clamp(x + 5, -100, 100));
          return true;
        }
        if (action === "up") {
          setOffsetY((y) => clamp(y - 5, -100, 100));
          return true;
        }
        if (action === "down") {
          setOffsetY((y) => clamp(y + 5, -100, 100));
          return true;
        }
        if (action === "l1" || action === "l2") {
          ps5Audio.playMove();
          setZoom((z) => clamp(Number((z - 0.08).toFixed(2)), MIN_ZOOM, MAX_ZOOM));
          return true;
        }
        if (action === "r1" || action === "r2") {
          ps5Audio.playMove();
          setZoom((z) => clamp(Number((z + 0.08).toFixed(2)), MIN_ZOOM, MAX_ZOOM));
          return true;
        }
        if (action === "square") {
          const cycle: Array<"fit" | "top" | "center" | "bottom"> = [
            "fit",
            "top",
            "center",
            "bottom",
          ];
          const nextIdx = (presetCycleIdx + 1) % cycle.length;
          setPresetCycleIdx(nextIdx);
          applyPreset(cycle[presetCycleIdx]);
          return true;
        }
        if (action === "triangle") {
          if (hasBothSources) {
            ps5Audio.playTab();
            setSource((s) => (s === "cover" ? "hero" : "cover"));
            setOffsetX(0);
            setOffsetY(0);
            setZoom(1.0);
          }
          return true;
        }
        if (action === "options") {
          void handleSave(true);
          return true;
        }
        if (action === "cross") {
          void handleSave(false);
          return true;
        }
        if (action === "circle") {
          ps5Audio.playBack();
          setTileCropGameId(null);
          return true;
        }
        return true;
      },
      [presetCycleIdx, applyPreset, hasBothSources, handleSave, setTileCropGameId],
    ),
  );

  // Mouse drag & wheel handlers on the live square preview
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    draggingRef.current = true;
    dragStartRef.current = { x: e.clientX, y: e.clientY, ox: offsetX, oy: offsetY };
  };

  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!draggingRef.current || !previewBoxRef.current) return;
    const rect = previewBoxRef.current.getBoundingClientRect();
    const dxPct = ((e.clientX - dragStartRef.current.x) / (rect.width * 0.5)) * 100;
    const dyPct = ((e.clientY - dragStartRef.current.y) / (rect.height * 0.5)) * 100;
    setOffsetX(clamp(dragStartRef.current.ox + dxPct, -100, 100));
    setOffsetY(clamp(dragStartRef.current.oy + dyPct, -100, 100));
  };

  const onPointerUp = () => {
    draggingRef.current = false;
  };

  const onWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    e.preventDefault();
    const delta = e.deltaY < 0 ? 0.06 : -0.06;
    setZoom((z) => clamp(Number((z + delta).toFixed(2)), MIN_ZOOM, MAX_ZOOM));
  };

  const renderTilePreviewContent = () => (
    <>
      {activeImgUrl && (
        <img
          src={activeImgUrl}
          alt=""
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 w-full h-full object-cover blur-2xl scale-125 brightness-[0.32]"
          draggable={false}
        />
      )}
      {activeImgUrl && (
        <div
          className="pointer-events-none absolute inset-0 flex items-center justify-center"
          style={{
            transform: `translate(${offsetX * 0.5}%, ${offsetY * 0.5}%)`,
          }}
        >
          <img
            src={activeImgUrl}
            alt={game?.title || ""}
            onLoad={(e) => {
              const el = e.currentTarget;
              if (el.naturalWidth > 0 && el.naturalHeight > 0) {
                setImgDims({ w: el.naturalWidth, h: el.naturalHeight });
              }
            }}
            style={{
              width: `${baseWidthPct * zoom}%`,
              height: `${baseHeightPct * zoom}%`,
              maxWidth: "none",
              maxHeight: "none",
            }}
            className="select-none shrink-0"
            draggable={false}
          />
        </div>
      )}
      <span className="pointer-events-none absolute inset-0 rounded-[inherit] ring-1 ring-inset ring-white/25 bg-gradient-to-b from-white/15 via-transparent to-black/35" />
    </>
  );

  return (
    <AnimatePresence>
      {game && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => setTileCropGameId(null)}
          className="fixed inset-0 z-[140] bg-black/80 backdrop-blur-2xl flex items-center justify-center p-4 sm:p-6"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.95, y: 16 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 12 }}
            transition={{ type: "spring", stiffness: 320, damping: 28 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-4xl max-h-[92vh] overflow-y-auto rounded-[2rem] border border-white/16 bg-[#070e1f]/95 shadow-[0_32px_90px_rgba(0,0,0,0.88)] p-6 sm:p-8 space-y-6"
          >
            {/* Header */}
            <div className="flex items-start justify-between gap-4">
              <div className="flex items-center gap-3 min-w-0">
                <div className="w-11 h-11 rounded-2xl bg-sky-500/20 border border-sky-400/40 flex items-center justify-center text-sky-300 shrink-0">
                  <Crop className="w-5 h-5" />
                </div>
                <div className="min-w-0">
                  <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-bold">
                    {isHu ? "Csempe kép szerkesztő" : "Tile Artwork Editor"}
                  </p>
                  <h2 className="text-xl sm:text-2xl font-bold text-white truncate">{game.title}</h2>
                </div>
              </div>
              <button
                onClick={() => setTileCropGameId(null)}
                className="w-10 h-10 rounded-full bg-white/10 hover:bg-white/20 text-white flex items-center justify-center cursor-pointer transition shrink-0"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {/* Editor Stage */}
            <div className="grid grid-cols-1 md:grid-cols-12 gap-6 items-center">
              {/* Interactive Big Square Crop Canvas */}
              <div className="md:col-span-6 flex flex-col items-center gap-3">
                <div
                  ref={previewBoxRef}
                  onPointerDown={onPointerDown}
                  onPointerMove={onPointerMove}
                  onPointerUp={onPointerUp}
                  onPointerCancel={onPointerUp}
                  onWheel={onWheel}
                  className="relative w-64 h-64 sm:w-76 sm:h-76 rounded-[2rem] overflow-hidden border-2 border-white/85 shadow-[0_0_40px_rgba(56,189,248,0.35)] cursor-grab active:cursor-grabbing touch-none select-none bg-[#090f1f]"
                >
                  {renderTilePreviewContent()}
                  {/* Subtle rule-of-thirds guide grid */}
                  <div className="pointer-events-none absolute inset-0 grid grid-cols-3 grid-rows-3 opacity-20">
                    <div className="border-r border-b border-white/60" />
                    <div className="border-r border-b border-white/60" />
                    <div className="border-b border-white/60" />
                    <div className="border-r border-b border-white/60" />
                    <div className="border-r border-b border-white/60" />
                    <div className="border-b border-white/60" />
                    <div className="border-r border-white/60" />
                    <div className="border-r border-white/60" />
                    <div />
                  </div>
                </div>
                <p className="text-xs text-white/60 flex items-center gap-2">
                  <Move className="w-3.5 h-3.5 text-sky-300" />
                  <span>
                    {isHu
                      ? "D-Pad / Kar / Egérhúzás = Mozgatás • L1/R1 / Görgő = Nagyítás"
                      : "D-Pad / Stick / Drag = Move • L1/R1 / Wheel = Zoom"}
                  </span>
                </p>
              </div>

              {/* Right Side Controls + Live Ribbon Mini-Preview */}
              <div className="md:col-span-6 space-y-4">
                {/* Live Ribbon Scale Preview */}
                <div className="p-4 rounded-2xl bg-white/[0.04] border border-white/10 flex items-center gap-4">
                  <div className="relative w-20 h-20 rounded-2xl overflow-hidden border-2 border-white shadow-[0_0_20px_rgba(56,189,248,0.45)] shrink-0 bg-[#090f1f]">
                    {renderTilePreviewContent()}
                  </div>
                  <div className="min-w-0 space-y-1">
                    <p className="text-xs font-bold text-white">
                      {isHu ? "Élő menüsor előnézet" : "Live Ribbon Preview"}
                    </p>
                    <p className="text-[11px] text-white/60 tabular-nums">
                      {isHu ? "Méret" : "Zoom"}: <strong className="text-sky-300">{Math.round(zoom * 100)}%</strong> • X:{" "}
                      <strong className="text-white">{Math.round(offsetX)}%</strong> • Y:{" "}
                      <strong className="text-white">{Math.round(offsetY)}%</strong>
                    </p>
                  </div>
                </div>

                {/* Zoom Controls */}
                <div className="p-4 rounded-2xl bg-white/[0.05] border border-white/12 space-y-3">
                  <div className="flex items-center justify-between text-xs font-semibold text-white">
                    <span>{isHu ? "Méretezés (Zoom)" : "Scale / Zoom"}</span>
                    <span className="font-mono text-sky-300">{Math.round(zoom * 100)}%</span>
                  </div>
                  <div className="flex items-center gap-2.5">
                    <button
                      onClick={() => {
                        ps5Audio.playMove();
                        setZoom((z) => clamp(Number((z - 0.1).toFixed(2)), MIN_ZOOM, MAX_ZOOM));
                      }}
                      className="w-9 h-9 rounded-xl bg-white/10 hover:bg-white/20 text-white flex items-center justify-center cursor-pointer shrink-0"
                    >
                      <ZoomOut className="w-4 h-4" />
                    </button>
                    <input
                      type="range"
                      min={Math.round(MIN_ZOOM * 100)}
                      max={Math.round(MAX_ZOOM * 100)}
                      value={Math.round(zoom * 100)}
                      onChange={(e) => setZoom(Number(e.target.value) / 100)}
                      className="flex-1 accent-sky-400"
                    />
                    <button
                      onClick={() => {
                        ps5Audio.playMove();
                        setZoom((z) => clamp(Number((z + 0.1).toFixed(2)), MIN_ZOOM, MAX_ZOOM));
                      }}
                      className="w-9 h-9 rounded-xl bg-white/10 hover:bg-white/20 text-white flex items-center justify-center cursor-pointer shrink-0"
                    >
                      <ZoomIn className="w-4 h-4" />
                    </button>
                  </div>
                </div>

                {/* Quick Presets */}
                <div className="space-y-2">
                  <p className="text-[11px] uppercase tracking-wider text-white/55 font-bold">
                    {isHu ? "Gyors igazítások" : "Quick Framing Presets"}
                  </p>
                  <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
                    <button
                      onClick={() => applyPreset("fit")}
                      className="py-2 px-2.5 rounded-xl bg-sky-500/20 hover:bg-sky-500/35 border border-sky-400/35 text-sky-100 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition"
                    >
                      <Maximize2 className="w-3.5 h-3.5" />
                      <span>{isHu ? "Teljes kép" : "Fit Full"}</span>
                    </button>
                    <button
                      onClick={() => applyPreset("top")}
                      className="py-2 px-2.5 rounded-xl bg-white/10 hover:bg-white/20 text-white text-xs font-semibold cursor-pointer transition"
                    >
                      {isHu ? "Fent" : "Top"}
                    </button>
                    <button
                      onClick={() => applyPreset("center")}
                      className="py-2 px-2.5 rounded-xl bg-white/10 hover:bg-white/20 text-white text-xs font-semibold cursor-pointer transition"
                    >
                      {isHu ? "Középen" : "Center"}
                    </button>
                    <button
                      onClick={() => applyPreset("bottom")}
                      className="py-2 px-2.5 rounded-xl bg-white/10 hover:bg-white/20 text-white text-xs font-semibold cursor-pointer transition"
                    >
                      {isHu ? "Lent" : "Bottom"}
                    </button>
                  </div>
                </div>

                {/* Artwork Source Toggle (Cover vs Hero) */}
                {hasBothSources && (
                  <div className="flex items-center gap-2">
                    <button
                      onClick={() => {
                        ps5Audio.playTab();
                        setSource("cover");
                        setOffsetX(0);
                        setOffsetY(0);
                        setZoom(1.0);
                      }}
                      className={`flex-1 py-2 rounded-xl text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition ${
                        source === "cover"
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/18"
                      }`}
                    >
                      <ImageIcon className="w-3.5 h-3.5" />
                      <span>{isHu ? "Borító kép" : "Cover Art"}</span>
                    </button>
                    <button
                      onClick={() => {
                        ps5Audio.playTab();
                        setSource("hero");
                        setOffsetX(0);
                        setOffsetY(0);
                        setZoom(1.0);
                      }}
                      className={`flex-1 py-2 rounded-xl text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition ${
                        source === "hero"
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/18"
                      }`}
                    >
                      <ImageIcon className="w-3.5 h-3.5" />
                      <span>{isHu ? "Háttér (Hero)" : "Hero Backdrop"}</span>
                    </button>
                  </div>
                )}

                {/* Action Buttons */}
                <div className="flex items-center gap-2.5 pt-1">
                  <button
                    disabled={saving}
                    onClick={() => void handleSave(true)}
                    className="h-11 px-4 rounded-full bg-white/10 hover:bg-white/20 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                  >
                    <RotateCcw className="w-3.5 h-3.5" />
                    <span>{isHu ? "Auto vissza" : "Reset Auto"}</span>
                  </button>
                  <button
                    disabled={saving}
                    onClick={() => void handleSave(false)}
                    className="flex-1 h-11 px-5 rounded-full bg-white hover:bg-sky-100 text-slate-950 text-xs font-extrabold flex items-center justify-center gap-2 shadow-lg cursor-pointer transition"
                  >
                    <Check className="w-4 h-4" />
                    <span>{saving ? (isHu ? "Mentés..." : "Saving...") : isHu ? "Mentés és alkalmazás" : "Save & Apply"}</span>
                  </button>
                </div>
              </div>
            </div>

            {/* Controller Hints Footer */}
            <div className="pt-3 border-t border-white/10 flex items-center flex-wrap gap-x-5 gap-y-2 text-[11px] text-white/65">
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="dpad" size="sm" />
                <span>{isHu ? "Kép mozgatása" : "Pan Image"}</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="l1" size="sm" />
                <PSButtonGlyph button="r1" size="sm" />
                <span>{isHu ? "Kicsinyítés / Nagyítás" : "Zoom Out / In"}</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="square" size="sm" />
                <span>{isHu ? "Gyors igazítás" : "Cycle Presets"}</span>
              </span>
              {hasBothSources && (
                <span className="inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="triangle" size="sm" />
                  <span>{isHu ? "Borító / Hero" : "Cover / Hero"}</span>
                </span>
              )}
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="cross" size="sm" />
                <span>{isHu ? "Mentés" : "Save"}</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <PSButtonGlyph button="circle" size="sm" />
                <span>{isHu ? "Mégse" : "Cancel"}</span>
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
