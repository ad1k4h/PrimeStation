import React, { useCallback, useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Activity, Clock, Cpu, Flame, Gauge, MemoryStick, Thermometer, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { usePrimeStore } from "../store/usePrimeStore";
import type { TelemetryHistoryPoint } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

type RangeMinutes = 15 | 30 | 60;

const RANGES: RangeMinutes[] = [15, 30, 60];

function formatClock(tsMs: number, clock24h: boolean): string {
  const d = new Date(tsMs);
  return d.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    hour12: !clock24h,
  });
}

function formatClockSec(tsMs: number, clock24h: boolean): string {
  const d = new Date(tsMs);
  return d.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: !clock24h,
  });
}

interface SeriesStats {
  current: number | null;
  avg: number | null;
  peak: number | null;
}

function computeStats(values: Array<number | null | undefined>): SeriesStats {
  let sum = 0;
  let count = 0;
  let peak = -Infinity;
  let current: number | null = null;
  for (const v of values) {
    if (v != null && Number.isFinite(v)) {
      sum += v;
      count += 1;
      if (v > peak) peak = v;
      current = v;
    }
  }
  return {
    current,
    avg: count > 0 ? sum / count : null,
    peak: count > 0 ? peak : null,
  };
}

interface CoordPoint {
  x: number;
  y: number;
}

/**
 * Builds smooth SVG polyline/quadratic Bézier curve paths plus matching area fills,
 * gracefully splitting subpaths across `null` sensor gaps instead of dropping to zero.
 */
function buildSmoothPaths(
  points: TelemetryHistoryPoint[],
  getValue: (p: TelemetryHistoryPoint) => number | null,
  minT: number,
  maxT: number,
  minY: number,
  maxY: number,
  padL: number,
  padT: number,
  plotW: number,
  plotH: number,
): { lineD: string; areaD: string; lastPt: CoordPoint | null } {
  const spanT = Math.max(1, maxT - minT);
  const spanY = Math.max(1, maxY - minY);
  const baseY = padT + plotH;

  const segments: CoordPoint[][] = [];
  let cur: CoordPoint[] = [];

  for (let i = 0; i < points.length; i++) {
    const p = points[i];
    const v = getValue(p);
    if (v == null || !Number.isFinite(v)) {
      if (cur.length > 0) {
        segments.push(cur);
        cur = [];
      }
      continue;
    }
    const ratioX =
      points.length === 1 ? 1 : Math.min(1, Math.max(0, (p.timestampMs - minT) / spanT));
    const ratioY = Math.min(1, Math.max(0, (v - minY) / spanY));
    cur.push({
      x: padL + ratioX * plotW,
      y: padT + (1 - ratioY) * plotH,
    });
  }
  if (cur.length > 0) {
    segments.push(cur);
  }

  let lineD = "";
  let areaD = "";
  let lastPt: CoordPoint | null = null;

  for (const seg of segments) {
    if (seg.length === 0) continue;
    lastPt = seg[seg.length - 1];
    if (seg.length === 1) {
      const p0 = seg[0];
      lineD += `M ${p0.x.toFixed(1)} ${p0.y.toFixed(1)} L ${(p0.x + 0.5).toFixed(1)} ${p0.y.toFixed(1)} `;
      continue;
    }

    let d = `M ${seg[0].x.toFixed(1)} ${seg[0].y.toFixed(1)}`;
    for (let i = 1; i < seg.length; i++) {
      const prev = seg[i - 1];
      const curr = seg[i];
      const midX = (prev.x + curr.x) / 2;
      const midY = (prev.y + curr.y) / 2;
      if (i === 1) {
        d += ` L ${midX.toFixed(1)} ${midY.toFixed(1)}`;
      } else {
        d += ` Q ${prev.x.toFixed(1)} ${prev.y.toFixed(1)} ${midX.toFixed(1)} ${midY.toFixed(1)}`;
      }
    }
    const end = seg[seg.length - 1];
    d += ` L ${end.x.toFixed(1)} ${end.y.toFixed(1)}`;

    lineD += d + " ";
    areaD +=
      d +
      ` L ${end.x.toFixed(1)} ${baseY.toFixed(1)} L ${seg[0].x.toFixed(1)} ${baseY.toFixed(1)} Z `;
  }

  return { lineD: lineD.trim(), areaD: areaD.trim(), lastPt };
}

export const TelemetryHistoryModal: React.FC = () => {
  const open = usePrimeStore((s) => s.telemetryHistoryOpen);
  const setOpen = usePrimeStore((s) => s.setTelemetryHistoryOpen);
  const history = usePrimeStore((s) => s.telemetryHistory);
  const pollHistory = usePrimeStore((s) => s.pollTelemetryHistory);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const settings = usePrimeStore((s) => s.settings);

  const t = getTranslations(settings.language);
  const clock24h = settings.appearance?.clock24h ?? true;

  const [rangeMin, setRangeMin] = useState<RangeMinutes>(60);
  const [inspectIdx, setInspectIdx] = useState<number | null>(null);

  // Live refresh every 5 seconds while the graph modal is open
  useEffect(() => {
    if (!open) return;
    void pollHistory();
    const id = window.setInterval(() => {
      void pollHistory();
    }, 5000);
    return () => clearInterval(id);
  }, [open, pollHistory]);

  // Reset scrub index when range changes or modal closes
  useEffect(() => {
    setInspectIdx(null);
  }, [rangeMin, open]);

  const filtered = useMemo(() => {
    if (history.length === 0) return [];
    const latestTs = history[history.length - 1].timestampMs;
    const cutoff = latestTs - rangeMin * 60 * 1000;
    const sliced = history.filter((p) => p.timestampMs >= cutoff);
    return sliced.length > 0 ? sliced : history;
  }, [history, rangeMin]);

  const activePoint =
    inspectIdx != null && filtered[inspectIdx]
      ? filtered[inspectIdx]
      : filtered.length > 0
        ? filtered[filtered.length - 1]
        : null;

  const recordedSpanMinutes = useMemo(() => {
    if (filtered.length < 2) return 0;
    const diffMs = filtered[filtered.length - 1].timestampMs - filtered[0].timestampMs;
    return Math.max(1, Math.round(diffMs / 60_000));
  }, [filtered]);

  // Full controller navigation inside the modal
  useConsoleInput(
    84,
    open,
    useCallback(
      (action) => {
        if (action === "circle") {
          ps5Audio.playBack();
          setOpen(false);
          return true;
        }
        if (action === "l1") {
          ps5Audio.playTab();
          setRangeMin((prev) => {
            const idx = RANGES.indexOf(prev);
            return RANGES[(idx - 1 + RANGES.length) % RANGES.length];
          });
          return true;
        }
        if (action === "r1") {
          ps5Audio.playTab();
          setRangeMin((prev) => {
            const idx = RANGES.indexOf(prev);
            return RANGES[(idx + 1) % RANGES.length];
          });
          return true;
        }
        if (action === "triangle") {
          ps5Audio.playSelect();
          setInspectIdx(null);
          return true;
        }
        if ((action === "left" || action === "right") && filtered.length > 1) {
          ps5Audio.playMove();
          const step = Math.max(1, Math.round(filtered.length / 45));
          setInspectIdx((prev) => {
            const base = prev == null ? filtered.length - 1 : prev;
            const next = action === "left" ? base - step : base + step;
            if (next >= filtered.length - 1) return null; // snap back to live on far right
            return Math.max(0, next);
          });
          return true;
        }
        return true;
      },
      [filtered.length, setOpen],
    ),
  );

  // Chart layout constants (crisp 16:9 / 4K vector viewBox)
  const W = 940;
  const H = 188;
  const padL = 46;
  const padR = 16;
  const padT = 14;
  const padB = 26;
  const plotW = W - padL - padR;
  const plotH = H - padT - padB;

  const { minT, maxT } = useMemo(() => {
    if (filtered.length === 0) {
      const now = Date.now();
      return { minT: now - rangeMin * 60 * 1000, maxT: now };
    }
    const last = filtered[filtered.length - 1].timestampMs;
    const first = filtered[0].timestampMs;
    const span = last - first;
    // Keep axis honest: stretch across available span once >= 30s, otherwise fill clean window
    return {
      minT: span >= 15_000 ? first : last - Math.max(60_000, span),
      maxT: last,
    };
  }, [filtered, rangeMin]);

  const cpuTempStats = useMemo(() => computeStats(filtered.map((p) => p.cpuTempC)), [filtered]);
  const gpuTempStats = useMemo(() => computeStats(filtered.map((p) => p.gpuTempC)), [filtered]);
  const cpuLoadStats = useMemo(
    () => computeStats(filtered.map((p) => p.cpuUsagePercent)),
    [filtered],
  );
  const gpuLoadStats = useMemo(
    () => computeStats(filtered.map((p) => p.gpuUsagePercent)),
    [filtered],
  );
  const ramLoadStats = useMemo(() => computeStats(filtered.map((p) => p.ramPercent)), [filtered]);

  // Smart thermal Y-axis bounds
  const { tempMinY, tempMaxY, tempTicks } = useMemo(() => {
    const allTemps = filtered
      .flatMap((p) => [p.cpuTempC, p.gpuTempC])
      .filter((v): v is number => v != null && Number.isFinite(v));
    if (allTemps.length === 0) {
      return { tempMinY: 20, tempMaxY: 100, tempTicks: [20, 40, 60, 80, 100] };
    }
    const rawMin = Math.min(...allTemps);
    const rawMax = Math.max(...allTemps);
    const minY = Math.max(15, Math.floor((rawMin - 8) / 10) * 10);
    const maxY = Math.min(115, Math.max(minY + 30, Math.ceil((rawMax + 8) / 10) * 10));
    const step = (maxY - minY) / 4;
    const ticks = [0, 1, 2, 3, 4].map((i) => Math.round(minY + i * step));
    return { tempMinY: minY, tempMaxY: maxY, tempTicks: ticks };
  }, [filtered]);

  const cpuTempPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.cpuTempC,
        minT,
        maxT,
        tempMinY,
        tempMaxY,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, tempMinY, tempMaxY, padL, padT, plotW, plotH],
  );

  const gpuTempPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.gpuTempC,
        minT,
        maxT,
        tempMinY,
        tempMaxY,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, tempMinY, tempMaxY, padL, padT, plotW, plotH],
  );

  const cpuLoadPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.cpuUsagePercent,
        minT,
        maxT,
        0,
        100,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, padL, padT, plotW, plotH],
  );

  const gpuLoadPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.gpuUsagePercent,
        minT,
        maxT,
        0,
        100,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, padL, padT, plotW, plotH],
  );

  const ramLoadPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.ramPercent,
        minT,
        maxT,
        0,
        100,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, padL, padT, plotW, plotH],
  );

  const xTicks = useMemo(() => {
    const count = 5;
    const span = Math.max(1, maxT - minT);
    return Array.from({ length: count }, (_, i) => {
      const ratio = i / (count - 1);
      const ts = minT + span * ratio;
      return {
        x: padL + ratio * plotW,
        label: i === count - 1 ? t.dashboard.historyLive : formatClock(ts, clock24h),
      };
    });
  }, [minT, maxT, padL, plotW, clock24h, t.dashboard.historyLive]);

  const scrubX = useMemo(() => {
    if (inspectIdx == null || !filtered[inspectIdx]) return null;
    const span = Math.max(1, maxT - minT);
    const ratio =
      filtered.length === 1
        ? 1
        : Math.min(1, Math.max(0, (filtered[inspectIdx].timestampMs - minT) / span));
    return padL + ratio * plotW;
  }, [inspectIdx, filtered, minT, maxT, padL, plotW]);

  const handleSvgPointerMove = (e: React.MouseEvent<SVGSVGElement>) => {
    if (filtered.length < 2) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const relX = ((e.clientX - rect.left) / rect.width) * W;
    const clamped = Math.min(padL + plotW, Math.max(padL, relX));
    const ratio = (clamped - padL) / plotW;
    const targetTs = minT + ratio * (maxT - minT);
    let bestIdx = 0;
    let bestDist = Infinity;
    for (let i = 0; i < filtered.length; i++) {
      const dist = Math.abs(filtered[i].timestampMs - targetTs);
      if (dist < bestDist) {
        bestDist = dist;
        bestIdx = i;
      }
    }
    setInspectIdx(bestIdx);
  };

  const rangeLabel = (r: RangeMinutes) =>
    r === 15
      ? t.dashboard.historyRange15m
      : r === 30
        ? t.dashboard.historyRange30m
        : t.dashboard.historyRange60m;

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[88] flex items-center justify-center bg-black/82 backdrop-blur-xl p-5"
          onClick={() => {
            ps5Audio.playBack();
            setOpen(false);
          }}
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.95, y: 18 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 14 }}
            transition={{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-6xl max-h-[92vh] overflow-y-auto no-scrollbar rounded-[32px] bg-[#080f20]/96 border border-sky-400/25 shadow-[0_32px_90px_rgba(0,0,0,0.85)] p-6 space-y-4"
          >
            {/* Header Row */}
            <div className="flex items-start justify-between gap-4 flex-wrap">
              <div className="space-y-1">
                <div className="flex items-center gap-2.5 flex-wrap">
                  <Activity className="w-5 h-5 text-sky-400" />
                  <h2 className="text-2xl font-semibold tracking-tight text-white">
                    {t.dashboard.historyTitle}
                  </h2>
                  <span className="px-2.5 py-0.5 rounded-full bg-sky-500/15 border border-sky-400/30 text-[11px] font-semibold text-sky-200 tabular-nums flex items-center gap-1">
                    <Clock className="w-3 h-3" />
                    {t.dashboard.historyRecorded}:{" "}
                    {recordedSpanMinutes > 0 ? `${recordedSpanMinutes}m` : "<1m"} / 60m •{" "}
                    {filtered.length} {t.dashboard.historySamples}
                  </span>
                </div>
                <p className="text-xs text-white/55">
                  {systemInfo?.cpuBrand || "CPU"}
                  {telemetry?.gpuName ? ` • ${telemetry.gpuName}` : ""}
                </p>
              </div>

              <div className="flex items-center gap-2.5">
                {/* Range Switcher (L1 / R1) */}
                <div className="flex items-center gap-1 p-1 rounded-full bg-white/[0.06] border border-white/10">
                  {RANGES.map((r) => (
                    <button
                      key={r}
                      onClick={() => {
                        ps5Audio.playTab();
                        setRangeMin(r);
                      }}
                      className={`px-3.5 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer ${
                        rangeMin === r
                          ? "bg-white text-slate-950 shadow"
                          : "text-white/65 hover:text-white"
                      }`}
                    >
                      {rangeLabel(r)}
                    </button>
                  ))}
                </div>

                <button
                  onClick={() => {
                    ps5Audio.playBack();
                    setOpen(false);
                  }}
                  className="w-10 h-10 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center text-white/80 hover:text-white transition cursor-pointer"
                >
                  <X className="w-5 h-5" />
                </button>
              </div>
            </div>

            {/* Live / Scrubber Inspection Strip */}
            <div className="rounded-2xl bg-white/[0.045] border border-white/10 px-4 py-2.5 flex items-center justify-between gap-4 flex-wrap">
              <div className="flex items-center gap-2 text-xs">
                <span
                  className={`w-2 h-2 rounded-full ${
                    inspectIdx == null ? "bg-emerald-400 animate-pulse" : "bg-sky-400"
                  }`}
                />
                <span className="font-semibold text-white/90">
                  {inspectIdx == null ? t.dashboard.historyLive : t.dashboard.historyScrubHint}
                </span>
                {activePoint && (
                  <span className="font-mono text-white/55">
                    {formatClockSec(activePoint.timestampMs, clock24h)}
                  </span>
                )}
              </div>

              <div className="flex items-center gap-4 flex-wrap text-xs tabular-nums">
                <span className="flex items-center gap-1.5 text-sky-300 font-semibold">
                  <Cpu className="w-3.5 h-3.5" />
                  CPU{" "}
                  {activePoint?.cpuTempC != null ? `${Math.round(activePoint.cpuTempC)}°C` : "—"} (
                  {activePoint ? `${Math.round(activePoint.cpuUsagePercent)}%` : "—"})
                </span>
                {(activePoint?.cpuClockMhz || telemetry?.cpuBoostClockMhz || telemetry?.cpuClockMhz) && (
                  <span className="flex items-center gap-1.5 text-cyan-300 font-semibold">
                    <Gauge className="w-3.5 h-3.5" />
                    {(
                      (activePoint?.cpuClockMhz ??
                        telemetry?.cpuBoostClockMhz ??
                        telemetry?.cpuClockMhz ??
                        0) / 1000
                    ).toFixed(2)}{" "}
                    GHz
                  </span>
                )}
                <span className="flex items-center gap-1.5 text-orange-300 font-semibold">
                  <Flame className="w-3.5 h-3.5" />
                  GPU{" "}
                  {activePoint?.gpuTempC != null ? `${Math.round(activePoint.gpuTempC)}°C` : "—"} (
                  {activePoint?.gpuUsagePercent != null
                    ? `${Math.round(activePoint.gpuUsagePercent)}%`
                    : "—"}
                  )
                </span>
                <span className="flex items-center gap-1.5 text-purple-300 font-semibold">
                  <MemoryStick className="w-3.5 h-3.5" />
                  RAM {activePoint ? `${Math.round(activePoint.ramPercent)}%` : "—"}
                </span>
              </div>
            </div>

            {filtered.length < 2 ? (
              <div className="rounded-3xl bg-white/[0.04] border border-white/10 py-16 text-center space-y-2">
                <Activity className="w-10 h-10 text-sky-400/70 mx-auto animate-pulse" />
                <p className="text-sm font-medium text-white/85">{t.dashboard.historyWaiting}</p>
              </div>
            ) : (
              <div className="space-y-4">
                {/* PANEL 1: TEMPERATURES (°C) */}
                <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-4 space-y-2.5">
                  <div className="flex items-center justify-between gap-3 flex-wrap px-1">
                    <div className="flex items-center gap-2">
                      <Thermometer className="w-4 h-4 text-orange-300" />
                      <h3 className="text-sm font-semibold text-white">
                        {t.dashboard.historyTempsChart}
                      </h3>
                    </div>
                    <div className="flex items-center gap-3 flex-wrap text-[11px] tabular-nums">
                      <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-sky-500/12 border border-sky-400/25 text-sky-200">
                        <span className="w-2.5 h-0.5 rounded-full bg-sky-400" />
                        <strong>CPU</strong>
                        {cpuTempStats.current != null
                          ? `${Math.round(cpuTempStats.current)}°C`
                          : "—"}
                        {cpuTempStats.avg != null && (
                          <span className="text-white/55">
                            • {t.dashboard.historyAvg} {Math.round(cpuTempStats.avg)}°
                          </span>
                        )}
                        {cpuTempStats.peak != null && (
                          <span className="text-sky-300">
                            • {t.dashboard.historyPeak} {Math.round(cpuTempStats.peak)}°
                          </span>
                        )}
                      </span>
                      <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-orange-500/12 border border-orange-400/25 text-orange-200">
                        <span className="w-2.5 h-0.5 rounded-full bg-orange-400" />
                        <strong>GPU</strong>
                        {gpuTempStats.current != null
                          ? `${Math.round(gpuTempStats.current)}°C`
                          : "—"}
                        {gpuTempStats.avg != null && (
                          <span className="text-white/55">
                            • {t.dashboard.historyAvg} {Math.round(gpuTempStats.avg)}°
                          </span>
                        )}
                        {gpuTempStats.peak != null && (
                          <span className="text-orange-300">
                            • {t.dashboard.historyPeak} {Math.round(gpuTempStats.peak)}°
                          </span>
                        )}
                      </span>
                    </div>
                  </div>

                  <svg
                    viewBox={`0 0 ${W} ${H}`}
                    className="w-full h-[196px] select-none"
                    onMouseMove={handleSvgPointerMove}
                    onMouseLeave={() => setInspectIdx(null)}
                  >
                    <defs>
                      <linearGradient id="cpuTempAreaGrad" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stopColor="#38bdf8" stopOpacity="0.34" />
                        <stop offset="100%" stopColor="#38bdf8" stopOpacity="0.0" />
                      </linearGradient>
                      <linearGradient id="gpuTempAreaGrad" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stopColor="#fb923c" stopOpacity="0.32" />
                        <stop offset="100%" stopColor="#fb923c" stopOpacity="0.0" />
                      </linearGradient>
                    </defs>

                    {/* Horizontal Gridlines + Y Labels */}
                    {tempTicks.map((tv) => {
                      const y =
                        padT + (1 - (tv - tempMinY) / Math.max(1, tempMaxY - tempMinY)) * plotH;
                      const isHotLine = tv >= 80;
                      return (
                        <g key={tv}>
                          <line
                            x1={padL}
                            x2={W - padR}
                            y1={y}
                            y2={y}
                            stroke={isHotLine ? "rgba(251,113,133,0.22)" : "rgba(255,255,255,0.08)"}
                            strokeDasharray="4 4"
                          />
                          <text
                            x={padL - 8}
                            y={y + 3.5}
                            textAnchor="end"
                            fill="rgba(255,255,255,0.48)"
                            fontSize="10"
                            fontFamily="ui-monospace, SFMono-Regular, monospace"
                          >
                            {tv}°
                          </text>
                        </g>
                      );
                    })}

                    {/* X-axis Wall-Clock Labels */}
                    {xTicks.map((xt, idx) => (
                      <text
                        key={idx}
                        x={xt.x}
                        y={H - 6}
                        textAnchor={
                          idx === 0 ? "start" : idx === xTicks.length - 1 ? "end" : "middle"
                        }
                        fill="rgba(255,255,255,0.45)"
                        fontSize="10"
                        fontFamily="ui-monospace, SFMono-Regular, monospace"
                      >
                        {xt.label}
                      </text>
                    ))}

                    {/* Area Fills */}
                    {cpuTempPaths.areaD && (
                      <path d={cpuTempPaths.areaD} fill="url(#cpuTempAreaGrad)" />
                    )}
                    {gpuTempPaths.areaD && (
                      <path d={gpuTempPaths.areaD} fill="url(#gpuTempAreaGrad)" />
                    )}

                    {/* Smooth Glowing Lines */}
                    {cpuTempPaths.lineD && (
                      <path
                        d={cpuTempPaths.lineD}
                        fill="none"
                        stroke="#38bdf8"
                        strokeWidth="2.4"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                    )}
                    {gpuTempPaths.lineD && (
                      <path
                        d={gpuTempPaths.lineD}
                        fill="none"
                        stroke="#fb923c"
                        strokeWidth="2.4"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                    )}

                    {/* Live Endpoint Dots */}
                    {cpuTempPaths.lastPt && (
                      <circle
                        cx={cpuTempPaths.lastPt.x}
                        cy={cpuTempPaths.lastPt.y}
                        r="4"
                        fill="#38bdf8"
                        stroke="#080f20"
                        strokeWidth="1.5"
                      />
                    )}
                    {gpuTempPaths.lastPt && (
                      <circle
                        cx={gpuTempPaths.lastPt.x}
                        cy={gpuTempPaths.lastPt.y}
                        r="4"
                        fill="#fb923c"
                        stroke="#080f20"
                        strokeWidth="1.5"
                      />
                    )}

                    {/* Interactive Scrubber Crosshair */}
                    {scrubX != null && (
                      <line
                        x1={scrubX}
                        x2={scrubX}
                        y1={padT}
                        y2={padT + plotH}
                        stroke="rgba(255,255,255,0.75)"
                        strokeWidth="1.5"
                        strokeDasharray="3 3"
                      />
                    )}
                  </svg>
                </div>

                {/* PANEL 2: UTILIZATION (%) */}
                <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-4 space-y-2.5">
                  <div className="flex items-center justify-between gap-3 flex-wrap px-1">
                    <div className="flex items-center gap-2">
                      <Activity className="w-4 h-4 text-emerald-300" />
                      <h3 className="text-sm font-semibold text-white">
                        {t.dashboard.historyUsageChart}
                      </h3>
                    </div>
                    <div className="flex items-center gap-2.5 flex-wrap text-[11px] tabular-nums">
                      <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-sky-500/12 border border-sky-400/25 text-sky-200">
                        <span className="w-2.5 h-0.5 rounded-full bg-sky-400" />
                        <strong>CPU</strong>
                        {cpuLoadStats.current != null
                          ? `${Math.round(cpuLoadStats.current)}%`
                          : "—"}
                        {cpuLoadStats.peak != null && (
                          <span className="text-white/55">
                            • {t.dashboard.historyPeak} {Math.round(cpuLoadStats.peak)}%
                          </span>
                        )}
                      </span>
                      <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-emerald-500/12 border border-emerald-400/25 text-emerald-200">
                        <span className="w-2.5 h-0.5 rounded-full bg-emerald-400" />
                        <strong>GPU</strong>
                        {gpuLoadStats.current != null
                          ? `${Math.round(gpuLoadStats.current)}%`
                          : "—"}
                        {gpuLoadStats.peak != null && (
                          <span className="text-white/55">
                            • {t.dashboard.historyPeak} {Math.round(gpuLoadStats.peak)}%
                          </span>
                        )}
                      </span>
                      <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-purple-500/12 border border-purple-400/25 text-purple-200">
                        <span className="w-2.5 h-0.5 rounded-full bg-purple-400" />
                        <strong>RAM</strong>
                        {ramLoadStats.current != null
                          ? `${Math.round(ramLoadStats.current)}%`
                          : "—"}
                        {ramLoadStats.peak != null && (
                          <span className="text-white/55">
                            • {t.dashboard.historyPeak} {Math.round(ramLoadStats.peak)}%
                          </span>
                        )}
                      </span>
                    </div>
                  </div>

                  <svg
                    viewBox={`0 0 ${W} ${H}`}
                    className="w-full h-[196px] select-none"
                    onMouseMove={handleSvgPointerMove}
                    onMouseLeave={() => setInspectIdx(null)}
                  >
                    <defs>
                      <linearGradient id="cpuLoadAreaGrad" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stopColor="#38bdf8" stopOpacity="0.26" />
                        <stop offset="100%" stopColor="#38bdf8" stopOpacity="0.0" />
                      </linearGradient>
                      <linearGradient id="gpuLoadAreaGrad" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stopColor="#34d399" stopOpacity="0.26" />
                        <stop offset="100%" stopColor="#34d399" stopOpacity="0.0" />
                      </linearGradient>
                      <linearGradient id="ramLoadAreaGrad" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stopColor="#c084fc" stopOpacity="0.20" />
                        <stop offset="100%" stopColor="#c084fc" stopOpacity="0.0" />
                      </linearGradient>
                    </defs>

                    {[0, 25, 50, 75, 100].map((pct) => {
                      const y = padT + (1 - pct / 100) * plotH;
                      return (
                        <g key={pct}>
                          <line
                            x1={padL}
                            x2={W - padR}
                            y1={y}
                            y2={y}
                            stroke="rgba(255,255,255,0.08)"
                            strokeDasharray="4 4"
                          />
                          <text
                            x={padL - 8}
                            y={y + 3.5}
                            textAnchor="end"
                            fill="rgba(255,255,255,0.48)"
                            fontSize="10"
                            fontFamily="ui-monospace, SFMono-Regular, monospace"
                          >
                            {pct}%
                          </text>
                        </g>
                      );
                    })}

                    {xTicks.map((xt, idx) => (
                      <text
                        key={idx}
                        x={xt.x}
                        y={H - 6}
                        textAnchor={
                          idx === 0 ? "start" : idx === xTicks.length - 1 ? "end" : "middle"
                        }
                        fill="rgba(255,255,255,0.45)"
                        fontSize="10"
                        fontFamily="ui-monospace, SFMono-Regular, monospace"
                      >
                        {xt.label}
                      </text>
                    ))}

                    {ramLoadPaths.areaD && (
                      <path d={ramLoadPaths.areaD} fill="url(#ramLoadAreaGrad)" />
                    )}
                    {cpuLoadPaths.areaD && (
                      <path d={cpuLoadPaths.areaD} fill="url(#cpuLoadAreaGrad)" />
                    )}
                    {gpuLoadPaths.areaD && (
                      <path d={gpuLoadPaths.areaD} fill="url(#gpuLoadAreaGrad)" />
                    )}

                    {ramLoadPaths.lineD && (
                      <path
                        d={ramLoadPaths.lineD}
                        fill="none"
                        stroke="#c084fc"
                        strokeWidth="2"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                    )}
                    {cpuLoadPaths.lineD && (
                      <path
                        d={cpuLoadPaths.lineD}
                        fill="none"
                        stroke="#38bdf8"
                        strokeWidth="2.3"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                    )}
                    {gpuLoadPaths.lineD && (
                      <path
                        d={gpuLoadPaths.lineD}
                        fill="none"
                        stroke="#34d399"
                        strokeWidth="2.3"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      />
                    )}

                    {ramLoadPaths.lastPt && (
                      <circle
                        cx={ramLoadPaths.lastPt.x}
                        cy={ramLoadPaths.lastPt.y}
                        r="3.5"
                        fill="#c084fc"
                        stroke="#080f20"
                        strokeWidth="1.5"
                      />
                    )}
                    {cpuLoadPaths.lastPt && (
                      <circle
                        cx={cpuLoadPaths.lastPt.x}
                        cy={cpuLoadPaths.lastPt.y}
                        r="4"
                        fill="#38bdf8"
                        stroke="#080f20"
                        strokeWidth="1.5"
                      />
                    )}
                    {gpuLoadPaths.lastPt && (
                      <circle
                        cx={gpuLoadPaths.lastPt.x}
                        cy={gpuLoadPaths.lastPt.y}
                        r="4"
                        fill="#34d399"
                        stroke="#080f20"
                        strokeWidth="1.5"
                      />
                    )}

                    {scrubX != null && (
                      <line
                        x1={scrubX}
                        x2={scrubX}
                        y1={padT}
                        y2={padT + plotH}
                        stroke="rgba(255,255,255,0.75)"
                        strokeWidth="1.5"
                        strokeDasharray="3 3"
                      />
                    )}
                  </svg>
                </div>

                {/* PANEL 3: LIVE PER-CORE CPU CLOCKS (GHz / MHz) */}
                {telemetry &&
                  ((telemetry.cpuCoreClocksMhz && telemetry.cpuCoreClocksMhz.length > 0) ||
                    telemetry.cpuClockMhz != null) && (
                    <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-4 space-y-3">
                      <div className="flex items-center justify-between gap-3 flex-wrap px-1">
                        <div className="flex items-center gap-2">
                          <Gauge className="w-4 h-4 text-cyan-300" />
                          <h3 className="text-sm font-semibold text-white">
                            {t.dashboard.cpuClocksTitle}
                          </h3>
                        </div>
                        <div className="flex items-center gap-2.5 flex-wrap text-[11px] tabular-nums">
                          {telemetry.cpuBoostClockMhz != null && (
                            <span className="px-2.5 py-1 rounded-lg bg-cyan-500/15 border border-cyan-400/30 text-cyan-200">
                              <strong>{t.dashboard.cpuClockBoost}:</strong>{" "}
                              {(telemetry.cpuBoostClockMhz / 1000).toFixed(2)} GHz (
                              {telemetry.cpuBoostClockMhz} MHz)
                            </span>
                          )}
                          {telemetry.cpuClockMhz != null && (
                            <span className="px-2.5 py-1 rounded-lg bg-sky-500/12 border border-sky-400/25 text-sky-200">
                              <strong>{t.dashboard.cpuClockAvg}:</strong>{" "}
                              {(telemetry.cpuClockMhz / 1000).toFixed(2)} GHz
                            </span>
                          )}
                          {telemetry.cpuBaseClockMhz != null && (
                            <span className="px-2.5 py-1 rounded-lg bg-white/[0.06] border border-white/10 text-white/65">
                              {t.dashboard.cpuClockBase}:{" "}
                              {(telemetry.cpuBaseClockMhz / 1000).toFixed(2)} GHz
                            </span>
                          )}
                        </div>
                      </div>

                      {telemetry.cpuCoreClocksMhz && telemetry.cpuCoreClocksMhz.length > 0 && (
                        <div className="grid grid-cols-4 sm:grid-cols-8 gap-2">
                          {(() => {
                            const maxScale = Math.max(
                              telemetry.cpuBoostClockMhz ?? 0,
                              telemetry.cpuBaseClockMhz ? telemetry.cpuBaseClockMhz * 1.25 : 4600,
                              3000,
                            );
                            return telemetry.cpuCoreClocksMhz.slice(0, 16).map((mhz, idx) => {
                              const pct = Math.max(12, Math.min(100, (mhz / maxScale) * 100));
                              const isBoost =
                                telemetry.cpuBaseClockMhz != null &&
                                mhz > telemetry.cpuBaseClockMhz + 150;
                              return (
                                <div
                                  key={idx}
                                  className="rounded-xl bg-black/30 border border-white/8 px-2.5 py-2 space-y-1"
                                >
                                  <div className="flex items-center justify-between text-[10px] tabular-nums">
                                    <span className="text-white/45 font-mono">C{idx}</span>
                                    <span
                                      className={`font-bold ${
                                        isBoost ? "text-cyan-300" : "text-sky-200"
                                      }`}
                                    >
                                      {(mhz / 1000).toFixed(2)}
                                    </span>
                                  </div>
                                  <div className="h-1 rounded-full bg-white/10 overflow-hidden">
                                    <div
                                      className={`h-full rounded-full transition-all duration-300 ${
                                        isBoost
                                          ? "bg-gradient-to-r from-sky-400 to-cyan-300"
                                          : "bg-sky-400/70"
                                      }`}
                                      style={{ width: `${pct}%` }}
                                    />
                                  </div>
                                </div>
                              );
                            });
                          })()}
                        </div>
                      )}
                    </div>
                  )}
              </div>
            )}

            {/* Console Button Prompt Bar */}
            <div className="flex items-center justify-between gap-4 pt-1 flex-wrap text-xs text-white/60">
              <div className="flex items-center gap-4 flex-wrap">
                <span className="flex items-center gap-1.5">
                  <kbd className="px-1.5 py-0.5 rounded bg-white/10 text-white/85 text-[10px] font-bold">
                    ◀ ▶
                  </kbd>
                  <span>{t.dashboard.historyScrubHint}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <kbd className="px-1.5 py-0.5 rounded bg-white/10 text-white/85 text-[10px] font-bold">
                    L1 / R1
                  </kbd>
                  <span>15m / 30m / 1h</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="triangle" size="sm" />
                  <span>{t.dashboard.historyResetLive}</span>
                </span>
              </div>
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="circle" size="sm" />
                <span>{t.common.close}</span>
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
