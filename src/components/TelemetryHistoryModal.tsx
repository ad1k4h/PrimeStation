import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  Clock,
  Cpu,
  Fan,
  Flame,
  Gauge,
  Layers,
  MemoryStick,
  RefreshCw,
  Shield,
  Thermometer,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { ProcessUsageItem, TelemetryHistoryPoint } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

type RangeMinutes = 15 | 30 | 60;
type MonitorTab = "charts" | "processes";
type ProcessSort = "cpu" | "gpu" | "vram" | "ram";

const RANGES: RangeMinutes[] = [15, 30, 60];
const PROC_SORTS: ProcessSort[] = ["cpu", "gpu", "vram", "ram"];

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

function formatMb(mb: number | null | undefined): string {
  if (mb == null || mb <= 0) return "—";
  if (mb >= 1024) return `${(mb / 1024).toFixed(1)} GB`;
  return `${mb} MB`;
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

function buildSmoothPaths(
  points: TelemetryHistoryPoint[],
  getValue: (p: TelemetryHistoryPoint) => number | null | undefined,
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
  const pushToast = usePrimeStore((s) => s.pushToast);

  const t = getTranslations(settings.language);
  const isHu = settings.language === "hu";
  const clock24h = settings.appearance?.clock24h ?? true;

  const [activeTab, setActiveTab] = useState<MonitorTab>("charts");
  const [rangeMin, setRangeMin] = useState<RangeMinutes>(60);
  const [inspectIdx, setInspectIdx] = useState<number | null>(null);

  // Live Process Manager state
  const [procSort, setProcSort] = useState<ProcessSort>("cpu");
  const [processes, setProcesses] = useState<ProcessUsageItem[]>([]);
  const [procsLoading, setProcsLoading] = useState(false);
  const [selectedProcIdx, setSelectedProcIdx] = useState(0);
  const [confirmKillPid, setConfirmKillPid] = useState<number | null>(null);
  const [killingPid, setKillingPid] = useState<number | null>(null);

  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const procRowRefs = useRef<Array<HTMLDivElement | null>>([]);

  const fetchProcesses = useCallback(
    async (sortOverride?: ProcessSort) => {
      if (!isTauriRuntime()) return;
      const mode = sortOverride ?? procSort;
      setProcsLoading(true);
      try {
        const list = await api.getRunningProcesses(mode);
        setProcesses(list);
        setSelectedProcIdx((cur) => (list.length === 0 ? 0 : Math.min(cur, list.length - 1)));
      } catch {
        // ignore transient refresh failure
      } finally {
        setProcsLoading(false);
      }
    },
    [procSort],
  );

  // Live refresh every 5 seconds while open on Charts, or every 3.5 seconds on Processes!
  useEffect(() => {
    if (!open) return;
    void pollHistory();
    if (activeTab === "processes") {
      void fetchProcesses();
      const id = window.setInterval(() => {
        void fetchProcesses();
      }, 3500);
      return () => clearInterval(id);
    }
    const id = window.setInterval(() => {
      void pollHistory();
    }, 5000);
    return () => clearInterval(id);
  }, [open, activeTab, pollHistory, fetchProcesses]);

  // Auto-select processes tab if CPU is currently pegged >= 85% when opening modal
  useEffect(() => {
    if (open) {
      setConfirmKillPid(null);
      setInspectIdx(null);
      if (telemetry && telemetry.cpuUsagePercent >= 85) {
        setActiveTab("processes");
      }
    }
  }, [open]);

  // Keep focused process row smoothly scrolled into view during controller navigation
  useEffect(() => {
    if (activeTab === "processes") {
      procRowRefs.current[selectedProcIdx]?.scrollIntoView({
        block: "nearest",
        behavior: "smooth",
      });
    }
  }, [selectedProcIdx, activeTab]);

  useEffect(() => {
    setInspectIdx(null);
  }, [rangeMin, open]);

  const handleKillProcess = useCallback(
    async (proc: ProcessUsageItem) => {
      if (!isTauriRuntime() || proc.isSystem || proc.isSelf || killingPid != null) return;
      if (confirmKillPid !== proc.pid) {
        ps5Audio.playSelect();
        setConfirmKillPid(proc.pid);
        return;
      }
      ps5Audio.playBack();
      setKillingPid(proc.pid);
      try {
        const killedName = await api.killProcess(proc.pid);
        setConfirmKillPid(null);
        pushToast({
          kind: "success",
          title: isHu ? "Folyamat bezárva" : "Process Terminated",
          subtitle: `${killedName} (PID ${proc.pid})`,
        });
        await fetchProcesses();
      } catch (e) {
        pushToast({
          kind: "warning",
          title: isHu ? "Nem sikerült bezárni" : "Could Not Terminate",
          subtitle: String(e),
        });
      } finally {
        setKillingPid(null);
      }
    },
    [confirmKillPid, killingPid, isHu, pushToast, fetchProcesses],
  );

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

  // Full 100% controller navigation inside both tabs
  useConsoleInput(
    84,
    open,
    useCallback(
      (action) => {
        if (action === "circle") {
          if (confirmKillPid != null) {
            ps5Audio.playBack();
            setConfirmKillPid(null);
            return true;
          }
          ps5Audio.playBack();
          setOpen(false);
          return true;
        }
        if (action === "l1" || action === "r1") {
          ps5Audio.playTab();
          setConfirmKillPid(null);
          setActiveTab((prev) => (prev === "charts" ? "processes" : "charts"));
          return true;
        }

        if (activeTab === "processes") {
          if (action === "up" && processes.length > 0) {
            ps5Audio.playMove();
            setConfirmKillPid(null);
            setSelectedProcIdx((i) => (i - 1 + processes.length) % processes.length);
            return true;
          }
          if (action === "down" && processes.length > 0) {
            ps5Audio.playMove();
            setConfirmKillPid(null);
            setSelectedProcIdx((i) => (i + 1) % processes.length);
            return true;
          }
          if (action === "left" || action === "right") {
            ps5Audio.playTab();
            setConfirmKillPid(null);
            const idx = PROC_SORTS.indexOf(procSort);
            const nextSort =
              PROC_SORTS[
                (idx + (action === "right" ? 1 : -1) + PROC_SORTS.length) % PROC_SORTS.length
              ];
            setProcSort(nextSort);
            void fetchProcesses(nextSort);
            return true;
          }
          if (action === "triangle") {
            ps5Audio.playSelect();
            void fetchProcesses();
            return true;
          }
          if ((action === "cross" || action === "square") && processes[selectedProcIdx]) {
            void handleKillProcess(processes[selectedProcIdx]);
            return true;
          }
          return true;
        }

        // Charts tab controller bindings
        if (action === "up") {
          scrollContainerRef.current?.scrollBy({ top: -180, behavior: "smooth" });
          return true;
        }
        if (action === "down") {
          scrollContainerRef.current?.scrollBy({ top: 180, behavior: "smooth" });
          return true;
        }
        if (action === "l2" || action === "r2") {
          ps5Audio.playTab();
          setRangeMin((prev) => {
            const idx = RANGES.indexOf(prev);
            return RANGES[(idx + (action === "r2" ? 1 : -1) + RANGES.length) % RANGES.length];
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
            if (next >= filtered.length - 1) return null;
            return Math.max(0, next);
          });
          return true;
        }
        return true;
      },
      [
        activeTab,
        confirmKillPid,
        filtered.length,
        processes,
        selectedProcIdx,
        procSort,
        setOpen,
        fetchProcesses,
        handleKillProcess,
      ],
    ),
  );

  // Chart layout constants
  const W = 940;
  const H = 176;
  const padL = 52;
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
    return {
      minT: span >= 15_000 ? first : last - Math.max(60_000, span),
      maxT: last,
    };
  }, [filtered, rangeMin]);

  // Stats across all 5 charts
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
  const cpuClockStats = useMemo(() => computeStats(filtered.map((p) => p.cpuClockMhz)), [filtered]);
  const gpuClockStats = useMemo(() => computeStats(filtered.map((p) => p.gpuClockMhz)), [filtered]);
  const vramStats = useMemo(() => computeStats(filtered.map((p) => p.gpuVramUsedMb)), [filtered]);
  const powerStats = useMemo(() => computeStats(filtered.map((p) => p.gpuPowerW)), [filtered]);
  const gpuFanRpmStats = useMemo(() => computeStats(filtered.map((p) => p.gpuFanRpm)), [filtered]);
  const cpuFanRpmStats = useMemo(() => computeStats(filtered.map((p) => p.cpuFanRpm)), [filtered]);

  // Dynamic Y-bounds: Temps
  const { tempMinY, tempMaxY, tempTicks } = useMemo(() => {
    const allTemps = filtered
      .flatMap((p) => [p.cpuTempC, p.gpuTempC])
      .filter((v): v is number => v != null && Number.isFinite(v));
    if (allTemps.length === 0) {
      return { tempMinY: 20, tempMaxY: 100, tempTicks: [20, 40, 60, 80, 100] };
    }
    const minY = Math.max(15, Math.floor((Math.min(...allTemps) - 8) / 10) * 10);
    const maxY = Math.min(
      115,
      Math.max(minY + 30, Math.ceil((Math.max(...allTemps) + 8) / 10) * 10),
    );
    const step = (maxY - minY) / 4;
    return {
      tempMinY: minY,
      tempMaxY: maxY,
      tempTicks: [0, 1, 2, 3, 4].map((i) => Math.round(minY + i * step)),
    };
  }, [filtered]);

  // Dynamic Y-bounds: Clocks (MHz)
  const { clockMaxY, clockTicks } = useMemo(() => {
    const vals = filtered
      .flatMap((p) => [p.cpuClockMhz, p.gpuClockMhz])
      .filter((v): v is number => v != null && v > 0);
    const maxVal = vals.length > 0 ? Math.max(...vals) : 5000;
    const maxY = Math.max(3000, Math.ceil((maxVal + 300) / 1000) * 1000);
    return {
      clockMaxY: maxY,
      clockTicks: [0, 0.25, 0.5, 0.75, 1].map((r) => Math.round(maxY * r)),
    };
  }, [filtered]);

  // Dynamic Y-bounds: VRAM (MB) & Power (W normalized to VRAM axis cleanly via percentage of total VRAM / max power)
  const vramTotalMb = telemetry?.gpuVramTotalMb ?? Math.max(8192, (vramStats.peak ?? 4096) * 1.25);
  const powerMaxW = Math.max(250, Math.ceil(((powerStats.peak ?? 180) + 40) / 50) * 50);

  // Dynamic Y-bounds: Fan RPM
  const { fanMaxRpm, fanTicks } = useMemo(() => {
    const vals = filtered
      .flatMap((p) => [p.gpuFanRpm, p.cpuFanRpm])
      .filter((v): v is number => v != null && v > 0);
    const maxVal = vals.length > 0 ? Math.max(...vals) : 2500;
    const maxY = Math.max(2000, Math.ceil((maxVal + 300) / 500) * 500);
    return {
      fanMaxRpm: maxY,
      fanTicks: [0, 0.25, 0.5, 0.75, 1].map((r) => Math.round(maxY * r)),
    };
  }, [filtered]);

  // Precomputed smooth SVG curves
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
  const cpuClockPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.cpuClockMhz,
        minT,
        maxT,
        0,
        clockMaxY,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, clockMaxY, padL, padT, plotW, plotH],
  );
  const gpuClockPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.gpuClockMhz,
        minT,
        maxT,
        0,
        clockMaxY,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, clockMaxY, padL, padT, plotW, plotH],
  );
  const vramPctPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => (p.gpuVramUsedMb != null ? Math.min(100, (p.gpuVramUsedMb / vramTotalMb) * 100) : null),
        minT,
        maxT,
        0,
        100,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, vramTotalMb, minT, maxT, padL, padT, plotW, plotH],
  );
  const powerPctPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => (p.gpuPowerW != null ? Math.min(100, (p.gpuPowerW / powerMaxW) * 100) : null),
        minT,
        maxT,
        0,
        100,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, powerMaxW, minT, maxT, padL, padT, plotW, plotH],
  );
  const gpuFanPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.gpuFanRpm,
        minT,
        maxT,
        0,
        fanMaxRpm,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, fanMaxRpm, padL, padT, plotW, plotH],
  );
  const cpuFanPaths = useMemo(
    () =>
      buildSmoothPaths(
        filtered,
        (p) => p.cpuFanRpm,
        minT,
        maxT,
        0,
        fanMaxRpm,
        padL,
        padT,
        plotW,
        plotH,
      ),
    [filtered, minT, maxT, fanMaxRpm, padL, padT, plotW, plotH],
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

  const hasClockHistory = cpuClockStats.peak != null || gpuClockStats.peak != null;
  const hasVramOrPowerHistory = vramStats.peak != null || powerStats.peak != null;
  const hasFanHistory = gpuFanRpmStats.peak != null || cpuFanRpmStats.peak != null;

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
            ref={scrollContainerRef}
            initial={{ opacity: 0, scale: 0.95, y: 18 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 14 }}
            transition={{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-6xl max-h-[92vh] overflow-y-auto no-scrollbar rounded-[32px] bg-[#080f20]/96 border border-sky-400/25 shadow-[0_32px_90px_rgba(0,0,0,0.85)] p-6 space-y-4"
          >
            {/* Header Row + Tab Switcher (L1 / R1) */}
            <div className="flex items-start justify-between gap-4 flex-wrap">
              <div className="space-y-1">
                <div className="flex items-center gap-2.5 flex-wrap">
                  <Activity className="w-5 h-5 text-sky-400" />
                  <h2 className="text-2xl font-semibold tracking-tight text-white">
                    {t.dashboard.historyTitle}
                  </h2>
                  {activeTab === "charts" && (
                    <span className="px-2.5 py-0.5 rounded-full bg-sky-500/15 border border-sky-400/30 text-[11px] font-semibold text-sky-200 tabular-nums flex items-center gap-1">
                      <Clock className="w-3 h-3" />
                      {t.dashboard.historyRecorded}:{" "}
                      {recordedSpanMinutes > 0 ? `${recordedSpanMinutes}m` : "<1m"} / 60m •{" "}
                      {filtered.length} {t.dashboard.historySamples}
                    </span>
                  )}
                </div>
                <p className="text-xs text-white/55">
                  {systemInfo?.cpuBrand || "CPU"}
                  {telemetry?.gpuName ? ` • ${telemetry.gpuName}` : ""}
                </p>
              </div>

              <div className="flex items-center gap-2.5 flex-wrap">
                {/* Main Mode Tabs (L1 / R1) */}
                <div className="flex items-center gap-1 p-1 rounded-full bg-white/[0.06] border border-white/10">
                  <button
                    onClick={() => {
                      ps5Audio.playTab();
                      setActiveTab("charts");
                    }}
                    className={`px-4 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer flex items-center gap-1.5 ${
                      activeTab === "charts"
                        ? "bg-white text-slate-950 shadow"
                        : "text-white/70 hover:text-white"
                    }`}
                  >
                    <Activity className="w-3.5 h-3.5" />
                    <span>{isHu ? "Grafikonok és Ventilátorok" : "Charts & Fans"}</span>
                  </button>
                  <button
                    onClick={() => {
                      ps5Audio.playTab();
                      setActiveTab("processes");
                    }}
                    className={`px-4 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer flex items-center gap-1.5 ${
                      activeTab === "processes"
                        ? "bg-white text-slate-950 shadow"
                        : "text-white/70 hover:text-white"
                    }`}
                  >
                    <Layers className="w-3.5 h-3.5" />
                    <span>{isHu ? "Folyamatok (CPU / GPU)" : "Processes (CPU / GPU)"}</span>
                  </button>
                </div>

                {activeTab === "charts" && (
                  <div className="flex items-center gap-1 p-1 rounded-full bg-white/[0.06] border border-white/10">
                    {RANGES.map((r) => (
                      <button
                        key={r}
                        onClick={() => {
                          ps5Audio.playTab();
                          setRangeMin(r);
                        }}
                        className={`px-3 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer ${
                          rangeMin === r
                            ? "bg-sky-500 text-white shadow"
                            : "text-white/65 hover:text-white"
                        }`}
                      >
                        {rangeLabel(r)}
                      </button>
                    ))}
                  </div>
                )}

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

            {activeTab === "processes" ? (
              /* ==============================================================
                 TAB 2: LIVE CPU / GPU / VRAM PROCESS MANAGER + KILL PROCESS
                 ============================================================== */
              <div className="space-y-3.5">
                {/* Sort Pills + Live Summary Strip */}
                <div className="rounded-2xl bg-white/[0.045] border border-white/10 px-4 py-3 flex items-center justify-between gap-3 flex-wrap">
                  <div className="flex items-center gap-2 flex-wrap">
                    <span className="text-xs text-white/55 font-medium mr-1">
                      {isHu ? "Rendezés:" : "Sort by:"}
                    </span>
                    {(
                      [
                        ["cpu", "CPU %"],
                        ["gpu", "GPU %"],
                        ["vram", "VRAM"],
                        ["ram", "RAM"],
                      ] as Array<[ProcessSort, string]>
                    ).map(([key, label]) => (
                      <button
                        key={key}
                        onClick={() => {
                          ps5Audio.playTab();
                          setProcSort(key);
                          void fetchProcesses(key);
                        }}
                        className={`px-3.5 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer ${
                          procSort === key
                            ? "bg-white text-slate-950 shadow"
                            : "bg-white/10 text-white/75 hover:bg-white/20"
                        }`}
                      >
                        {label}
                      </button>
                    ))}
                  </div>

                  <div className="flex items-center gap-3 text-xs tabular-nums">
                    {telemetry && (
                      <>
                        <span
                          className={`font-bold ${
                            telemetry.cpuUsagePercent >= 85 ? "text-rose-300" : "text-sky-300"
                          }`}
                        >
                          CPU {Math.round(telemetry.cpuUsagePercent)}%
                        </span>
                        {telemetry.gpuUsagePercent != null && (
                          <span className="font-bold text-emerald-300">
                            GPU {Math.round(telemetry.gpuUsagePercent)}%
                          </span>
                        )}
                        {telemetry.gpuVramUsedMb != null && telemetry.gpuVramTotalMb != null && (
                          <span className="font-bold text-indigo-300">
                            VRAM {(telemetry.gpuVramUsedMb / 1024).toFixed(1)}/
                            {(telemetry.gpuVramTotalMb / 1024).toFixed(0)} GB
                          </span>
                        )}
                      </>
                    )}
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        void fetchProcesses();
                      }}
                      className="px-3.5 py-1.5 rounded-full bg-white/10 hover:bg-white/20 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <RefreshCw className={`w-3.5 h-3.5 ${procsLoading ? "animate-spin" : ""}`} />
                      <span>{isHu ? "Frissítés" : "Refresh"}</span>
                    </button>
                  </div>
                </div>

                {/* Process Table */}
                <div className="rounded-3xl bg-white/[0.04] border border-white/10 overflow-hidden">
                  <div className="grid grid-cols-12 gap-2 px-5 py-2.5 text-[11px] font-bold uppercase tracking-wider text-white/45 border-b border-white/10 bg-black/30">
                    <div className="col-span-4">{isHu ? "Folyamat / Alkalmazás" : "Process"}</div>
                    <div className="col-span-1 text-right">CPU</div>
                    <div className="col-span-2 text-right">GPU</div>
                    <div className="col-span-1 text-right">VRAM</div>
                    <div className="col-span-2 text-right">RAM</div>
                    <div className="col-span-2 text-right">{isHu ? "Művelet" : "Action"}</div>
                  </div>

                  <div className="max-h-[54vh] overflow-y-auto no-scrollbar divide-y divide-white/[0.06]">
                    {processes.length === 0 ? (
                      <div className="py-14 text-center text-xs text-white/55">
                        {procsLoading
                          ? isHu
                            ? "Folyamatok és GPU/VRAM használat beolvasása..."
                            : "Sampling live CPU / GPU / VRAM processes..."
                          : isHu
                            ? "Nincs aktív folyamat a listában."
                            : "No active processes found."}
                      </div>
                    ) : (
                      processes.map((proc, idx) => {
                        const focused = idx === selectedProcIdx;
                        const isConfirming = confirmKillPid === proc.pid;
                        const isKilling = killingPid === proc.pid;
                        const canKill = !proc.isSystem && !proc.isSelf;
                        const cpuColor =
                          proc.cpuPercent >= 50
                            ? "text-rose-300 font-bold"
                            : proc.cpuPercent >= 20
                              ? "text-amber-300 font-semibold"
                              : "text-sky-200";

                        return (
                          <div
                            key={proc.pid}
                            ref={(el) => {
                              procRowRefs.current[idx] = el;
                            }}
                            onMouseEnter={() => setSelectedProcIdx(idx)}
                            onClick={() => setSelectedProcIdx(idx)}
                            className={`grid grid-cols-12 gap-2 items-center px-5 py-3 text-xs transition ${
                              focused
                                ? "bg-sky-500/18 ring-1 ring-inset ring-sky-400/50"
                                : "hover:bg-white/[0.04]"
                            }`}
                          >
                            <div className="col-span-4 min-w-0 flex items-center gap-2">
                              <div className="min-w-0">
                                <div className="flex items-center gap-1.5">
                                  <span className="font-semibold text-white truncate">
                                    {proc.name}
                                  </span>
                                  {proc.isSelf && (
                                    <span className="px-1.5 py-0.5 rounded bg-sky-500/25 text-sky-200 text-[9px] font-bold shrink-0">
                                      PRIMESTATION
                                    </span>
                                  )}
                                  {proc.isSystem && !proc.isSelf && (
                                    <span className="px-1.5 py-0.5 rounded bg-white/10 text-white/55 text-[9px] font-bold shrink-0 flex items-center gap-0.5">
                                      <Shield className="w-2.5 h-2.5" />
                                      {isHu ? "Rendszer" : "System"}
                                    </span>
                                  )}
                                </div>
                                <span className="text-[10px] font-mono text-white/40">
                                  PID {proc.pid}
                                </span>
                              </div>
                            </div>

                            <div className={`col-span-1 text-right tabular-nums ${cpuColor}`}>
                              {proc.cpuPercent.toFixed(1)}%
                            </div>

                            <div className="col-span-2 text-right tabular-nums text-emerald-300 font-medium">
                              {proc.gpuPercent != null ? `${proc.gpuPercent.toFixed(1)}%` : "—"}
                            </div>

                            <div className="col-span-1 text-right tabular-nums text-indigo-300 font-medium">
                              {formatMb(proc.vramMb)}
                            </div>

                            <div className="col-span-2 text-right tabular-nums text-purple-200">
                              {formatMb(proc.memoryMb)}
                            </div>

                            <div className="col-span-2 flex justify-end">
                              {canKill ? (
                                <button
                                  disabled={isKilling}
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    void handleKillProcess(proc);
                                  }}
                                  className={`px-3 py-1.5 rounded-full text-[11px] font-semibold flex items-center gap-1 transition cursor-pointer disabled:opacity-50 ${
                                    isConfirming
                                      ? "bg-rose-500 text-white shadow-lg ring-2 ring-rose-300"
                                      : focused
                                        ? "bg-rose-500/30 hover:bg-rose-500 text-rose-100 hover:text-white border border-rose-400/45"
                                        : "bg-white/10 hover:bg-rose-500 text-white/75 hover:text-white"
                                  }`}
                                >
                                  <Trash2 className="w-3 h-3" />
                                  <span>
                                    {isKilling
                                      ? "..."
                                      : isConfirming
                                        ? isHu
                                          ? "Megerősítés!"
                                          : "Confirm!"
                                        : isHu
                                          ? "Bezárás"
                                          : "End"}
                                  </span>
                                </button>
                              ) : (
                                <span className="text-[10px] text-white/35 pr-2">
                                  {isHu ? "Védett" : "Protected"}
                                </span>
                              )}
                            </div>
                          </div>
                        );
                      })
                    )}
                  </div>
                </div>
              </div>
            ) : (
              /* ==============================================================
                 TAB 1: EXPANDED 1-HOUR CHARTS + FAN SPEEDS (RPM) + CORE CLOCKS
                 ============================================================== */
              <>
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
                      {activePoint?.cpuTempC != null ? `${Math.round(activePoint.cpuTempC)}°C` : "—"}{" "}
                      ({activePoint ? `${Math.round(activePoint.cpuUsagePercent)}%` : "—"})
                    </span>
                    <span className="flex items-center gap-1.5 text-orange-300 font-semibold">
                      <Flame className="w-3.5 h-3.5" />
                      GPU{" "}
                      {activePoint?.gpuTempC != null ? `${Math.round(activePoint.gpuTempC)}°C` : "—"}{" "}
                      (
                      {activePoint?.gpuUsagePercent != null
                        ? `${Math.round(activePoint.gpuUsagePercent)}%`
                        : "—"}
                      )
                    </span>
                    {activePoint?.gpuVramUsedMb != null && (
                      <span className="flex items-center gap-1.5 text-indigo-300 font-semibold">
                        VRAM {formatMb(activePoint.gpuVramUsedMb)}
                      </span>
                    )}
                    <span className="flex items-center gap-1.5 text-purple-300 font-semibold">
                      <MemoryStick className="w-3.5 h-3.5" />
                      RAM {activePoint ? `${Math.round(activePoint.ramPercent)}%` : "—"}
                    </span>
                    {(activePoint?.gpuFanRpm != null || telemetry?.gpuFanRpm != null) && (
                      <span className="flex items-center gap-1.5 text-cyan-300 font-semibold">
                        <Fan className="w-3.5 h-3.5" />
                        {activePoint?.gpuFanRpm ?? telemetry?.gpuFanRpm} RPM
                      </span>
                    )}
                  </div>
                </div>

                {/* Live Fan Tachometers Grid (Always visible if any fan sensor exists!) */}
                {telemetry?.fans && telemetry.fans.length > 0 && (
                  <div className="rounded-3xl bg-white/[0.04] border border-cyan-400/20 p-4 space-y-2.5">
                    <div className="flex items-center justify-between gap-2 px-1">
                      <div className="flex items-center gap-2">
                        <Fan className="w-4 h-4 text-cyan-300" />
                        <h3 className="text-sm font-semibold text-white">
                          {isHu ? "Élő ventilátor fordulatszámok (RPM)" : "Live Fan Speeds (RPM)"}
                        </h3>
                      </div>
                      <span className="text-[11px] text-white/45">
                        {telemetry.fans.length} {isHu ? "szenzor" : "sensors"}
                      </span>
                    </div>
                    <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
                      {telemetry.fans.map((f) => (
                        <div
                          key={f.label}
                          className="rounded-2xl bg-black/35 border border-white/10 px-3.5 py-2.5 flex items-center justify-between gap-2"
                        >
                          <div className="min-w-0">
                            <p className="text-[11px] text-white/60 truncate">{f.label}</p>
                            <p className="text-base font-bold text-cyan-200 tabular-nums">
                              {f.rpm > 0 ? `${f.rpm} RPM` : f.percent != null ? `${f.percent}%` : "0 RPM"}
                            </p>
                          </div>
                          {f.percent != null && f.rpm > 0 && (
                            <span className="px-2 py-0.5 rounded-md bg-cyan-500/15 border border-cyan-400/30 text-[10px] font-bold text-cyan-200 tabular-nums">
                              {f.percent}%
                            </span>
                          )}
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {filtered.length < 2 ? (
                  <div className="rounded-3xl bg-white/[0.04] border border-white/10 py-14 text-center space-y-2">
                    <Activity className="w-10 h-10 text-sky-400/70 mx-auto animate-pulse" />
                    <p className="text-sm font-medium text-white/85">{t.dashboard.historyWaiting}</p>
                  </div>
                ) : (
                  <div className="space-y-4">
                    {/* CHART 1: TEMPERATURES (°C) */}
                    <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-4 space-y-2">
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
                        className="w-full h-[172px] select-none"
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
                        {tempTicks.map((tv) => {
                          const y =
                            padT + (1 - (tv - tempMinY) / Math.max(1, tempMaxY - tempMinY)) * plotH;
                          return (
                            <g key={tv}>
                              <line
                                x1={padL}
                                x2={W - padR}
                                y1={y}
                                y2={y}
                                stroke={
                                  tv >= 80 ? "rgba(251,113,133,0.22)" : "rgba(255,255,255,0.08)"
                                }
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
                        {cpuTempPaths.areaD && (
                          <path d={cpuTempPaths.areaD} fill="url(#cpuTempAreaGrad)" />
                        )}
                        {gpuTempPaths.areaD && (
                          <path d={gpuTempPaths.areaD} fill="url(#gpuTempAreaGrad)" />
                        )}
                        {cpuTempPaths.lineD && (
                          <path
                            d={cpuTempPaths.lineD}
                            fill="none"
                            stroke="#38bdf8"
                            strokeWidth="2.3"
                            strokeLinecap="round"
                            strokeLinejoin="round"
                          />
                        )}
                        {gpuTempPaths.lineD && (
                          <path
                            d={gpuTempPaths.lineD}
                            fill="none"
                            stroke="#fb923c"
                            strokeWidth="2.3"
                            strokeLinecap="round"
                            strokeLinejoin="round"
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

                    {/* CHART 2: UTILIZATION (%) */}
                    <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-4 space-y-2">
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
                          </span>
                          <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-emerald-500/12 border border-emerald-400/25 text-emerald-200">
                            <span className="w-2.5 h-0.5 rounded-full bg-emerald-400" />
                            <strong>GPU</strong>
                            {gpuLoadStats.current != null
                              ? `${Math.round(gpuLoadStats.current)}%`
                              : "—"}
                          </span>
                          <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-purple-500/12 border border-purple-400/25 text-purple-200">
                            <span className="w-2.5 h-0.5 rounded-full bg-purple-400" />
                            <strong>RAM</strong>
                            {ramLoadStats.current != null
                              ? `${Math.round(ramLoadStats.current)}%`
                              : "—"}
                          </span>
                        </div>
                      </div>

                      <svg
                        viewBox={`0 0 ${W} ${H}`}
                        className="w-full h-[172px] select-none"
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

                    {/* CHART 3: CPU & GPU CLOCKS (MHz / GHz) */}
                    {hasClockHistory && (
                      <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-4 space-y-2">
                        <div className="flex items-center justify-between gap-3 flex-wrap px-1">
                          <div className="flex items-center gap-2">
                            <Gauge className="w-4 h-4 text-cyan-300" />
                            <h3 className="text-sm font-semibold text-white">
                              {isHu ? "CPU és GPU órajelek (MHz / GHz)" : "CPU & GPU Clocks (MHz / GHz)"}
                            </h3>
                          </div>
                          <div className="flex items-center gap-2.5 flex-wrap text-[11px] tabular-nums">
                            {cpuClockStats.current != null && (
                              <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-cyan-500/12 border border-cyan-400/25 text-cyan-200">
                                <span className="w-2.5 h-0.5 rounded-full bg-cyan-400" />
                                <strong>CPU</strong> {(cpuClockStats.current / 1000).toFixed(2)} GHz
                              </span>
                            )}
                            {gpuClockStats.current != null && (
                              <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-pink-500/12 border border-pink-400/25 text-pink-200">
                                <span className="w-2.5 h-0.5 rounded-full bg-pink-400" />
                                <strong>GPU</strong> {Math.round(gpuClockStats.current)} MHz
                              </span>
                            )}
                          </div>
                        </div>

                        <svg
                          viewBox={`0 0 ${W} ${H}`}
                          className="w-full h-[160px] select-none"
                          onMouseMove={handleSvgPointerMove}
                          onMouseLeave={() => setInspectIdx(null)}
                        >
                          {clockTicks.map((mhz) => {
                            const y = padT + (1 - mhz / Math.max(1, clockMaxY)) * plotH;
                            return (
                              <g key={mhz}>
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
                                  {(mhz / 1000).toFixed(1)}G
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
                          {cpuClockPaths.lineD && (
                            <path
                              d={cpuClockPaths.lineD}
                              fill="none"
                              stroke="#22d3ee"
                              strokeWidth="2.2"
                              strokeLinecap="round"
                              strokeLinejoin="round"
                            />
                          )}
                          {gpuClockPaths.lineD && (
                            <path
                              d={gpuClockPaths.lineD}
                              fill="none"
                              stroke="#f472b6"
                              strokeWidth="2.2"
                              strokeLinecap="round"
                              strokeLinejoin="round"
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
                    )}

                    {/* CHART 4: GPU VRAM & POWER (W) */}
                    {hasVramOrPowerHistory && (
                      <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-4 space-y-2">
                        <div className="flex items-center justify-between gap-3 flex-wrap px-1">
                          <div className="flex items-center gap-2">
                            <Zap className="w-4 h-4 text-amber-300" />
                            <h3 className="text-sm font-semibold text-white">
                              {isHu
                                ? "GPU VRAM használat és Fogyasztás (W)"
                                : "GPU VRAM Usage & Power Draw (W)"}
                            </h3>
                          </div>
                          <div className="flex items-center gap-2.5 flex-wrap text-[11px] tabular-nums">
                            {vramStats.current != null && (
                              <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-indigo-500/15 border border-indigo-400/30 text-indigo-200">
                                <span className="w-2.5 h-0.5 rounded-full bg-indigo-400" />
                                <strong>VRAM</strong> {formatMb(Math.round(vramStats.current))} /{" "}
                                {(vramTotalMb / 1024).toFixed(0)} GB
                              </span>
                            )}
                            {powerStats.current != null && (
                              <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-amber-500/15 border border-amber-400/30 text-amber-200">
                                <span className="w-2.5 h-0.5 rounded-full bg-amber-400" />
                                <strong>GPU</strong> {Math.round(powerStats.current)} W
                                {powerStats.peak != null && (
                                  <span className="text-white/55">
                                    • {t.dashboard.historyPeak} {Math.round(powerStats.peak)} W
                                  </span>
                                )}
                              </span>
                            )}
                          </div>
                        </div>

                        <svg
                          viewBox={`0 0 ${W} ${H}`}
                          className="w-full h-[160px] select-none"
                          onMouseMove={handleSvgPointerMove}
                          onMouseLeave={() => setInspectIdx(null)}
                        >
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
                          {vramPctPaths.lineD && (
                            <path
                              d={vramPctPaths.lineD}
                              fill="none"
                              stroke="#818cf8"
                              strokeWidth="2.3"
                              strokeLinecap="round"
                              strokeLinejoin="round"
                            />
                          )}
                          {powerPctPaths.lineD && (
                            <path
                              d={powerPctPaths.lineD}
                              fill="none"
                              stroke="#fbbf24"
                              strokeWidth="2.2"
                              strokeLinecap="round"
                              strokeLinejoin="round"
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
                    )}

                    {/* CHART 5: FAN SPEEDS (RPM) */}
                    {hasFanHistory && (
                      <div className="rounded-3xl bg-white/[0.04] border border-white/10 p-4 space-y-2">
                        <div className="flex items-center justify-between gap-3 flex-wrap px-1">
                          <div className="flex items-center gap-2">
                            <Fan className="w-4 h-4 text-cyan-300" />
                            <h3 className="text-sm font-semibold text-white">
                              {isHu ? "Ventilátor fordulatszám előzmények (RPM)" : "Fan Speed History (RPM)"}
                            </h3>
                          </div>
                          <div className="flex items-center gap-2.5 flex-wrap text-[11px] tabular-nums">
                            {gpuFanRpmStats.current != null && (
                              <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-cyan-500/12 border border-cyan-400/25 text-cyan-200">
                                <span className="w-2.5 h-0.5 rounded-full bg-cyan-400" />
                                <strong>GPU Fan</strong> {Math.round(gpuFanRpmStats.current)} RPM
                              </span>
                            )}
                            {cpuFanRpmStats.current != null && (
                              <span className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg bg-emerald-500/12 border border-emerald-400/25 text-emerald-200">
                                <span className="w-2.5 h-0.5 rounded-full bg-emerald-400" />
                                <strong>CPU Fan</strong> {Math.round(cpuFanRpmStats.current)} RPM
                              </span>
                            )}
                          </div>
                        </div>

                        <svg
                          viewBox={`0 0 ${W} ${H}`}
                          className="w-full h-[155px] select-none"
                          onMouseMove={handleSvgPointerMove}
                          onMouseLeave={() => setInspectIdx(null)}
                        >
                          {fanTicks.map((rpm) => {
                            const y = padT + (1 - rpm / Math.max(1, fanMaxRpm)) * plotH;
                            return (
                              <g key={rpm}>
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
                                  {rpm}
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
                          {gpuFanPaths.lineD && (
                            <path
                              d={gpuFanPaths.lineD}
                              fill="none"
                              stroke="#22d3ee"
                              strokeWidth="2.3"
                              strokeLinecap="round"
                              strokeLinejoin="round"
                            />
                          )}
                          {cpuFanPaths.lineD && (
                            <path
                              d={cpuFanPaths.lineD}
                              fill="none"
                              stroke="#34d399"
                              strokeWidth="2.3"
                              strokeLinecap="round"
                              strokeLinejoin="round"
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
                    )}

                    {/* LIVE PER-CORE CPU CLOCKS */}
                    {telemetry &&
                      telemetry.cpuCoreClocksMhz &&
                      telemetry.cpuCoreClocksMhz.length > 0 && (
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
                                  {(telemetry.cpuBoostClockMhz / 1000).toFixed(2)} GHz
                                </span>
                              )}
                              {telemetry.cpuClockMhz != null && (
                                <span className="px-2.5 py-1 rounded-lg bg-sky-500/12 border border-sky-400/25 text-sky-200">
                                  <strong>{t.dashboard.cpuClockAvg}:</strong>{" "}
                                  {(telemetry.cpuClockMhz / 1000).toFixed(2)} GHz
                                </span>
                              )}
                            </div>
                          </div>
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
                        </div>
                      )}
                  </div>
                )}
              </>
            )}

            {/* Console Button Prompt Bar */}
            <div className="flex items-center justify-between gap-4 pt-1 flex-wrap text-xs text-white/60">
              <div className="flex items-center gap-4 flex-wrap">
                <span className="flex items-center gap-1.5">
                  <kbd className="px-1.5 py-0.5 rounded bg-white/10 text-white/85 text-[10px] font-bold">
                    L1 / R1
                  </kbd>
                  <span>
                    {isHu ? "Grafikonok ↔ Folyamatok" : "Charts ↔ Processes"}
                  </span>
                </span>
                {activeTab === "processes" ? (
                  <>
                    <span className="flex items-center gap-1.5">
                      <kbd className="px-1.5 py-0.5 rounded bg-white/10 text-white/85 text-[10px] font-bold">
                        ◀ ▶
                      </kbd>
                      <span>{isHu ? "Rendezés (CPU/GPU/VRAM/RAM)" : "Sort (CPU/GPU/VRAM/RAM)"}</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="cross" size="sm" />
                      <span>{isHu ? "Folyamat bezárása" : "End Process"}</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="triangle" size="sm" />
                      <span>{isHu ? "Frissítés" : "Refresh"}</span>
                    </span>
                  </>
                ) : (
                  <>
                    <span className="flex items-center gap-1.5">
                      <kbd className="px-1.5 py-0.5 rounded bg-white/10 text-white/85 text-[10px] font-bold">
                        ◀ ▶
                      </kbd>
                      <span>{t.dashboard.historyScrubHint}</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <kbd className="px-1.5 py-0.5 rounded bg-white/10 text-white/85 text-[10px] font-bold">
                        L2 / R2
                      </kbd>
                      <span>15m / 30m / 1h</span>
                    </span>
                    <span className="flex items-center gap-1.5">
                      <PSButtonGlyph button="triangle" size="sm" />
                      <span>{t.dashboard.historyResetLive}</span>
                    </span>
                  </>
                )}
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
