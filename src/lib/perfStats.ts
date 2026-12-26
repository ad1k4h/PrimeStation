import type { Game, GameHardwarePerf, HardwareProfileHistory } from "../types";

export interface HardwareGainSummary {
  avgPct: number;
  low1Pct: number;
  low01Pct: number;
  previousGpu: string;
  previousCpu: string;
  previousProfileId: string;
  previousAvgFps: number;
  previousLow1Fps: number;
  currentSessions: number;
  previousSessions: number;
  /** True once at least 2 gameplay sessions have been recorded on the new hardware! */
  confirmedMultiRun: boolean;
}

export interface AnalyzedGamePerf {
  current: GameHardwarePerf | null;
  previous: GameHardwarePerf | null;
  displayPerf: GameHardwarePerf | null;
  /** True when the hardware was upgraded and this game only has old-hardware benchmarks so far */
  isFromPreviousHardware: boolean;
  gain: HardwareGainSummary | null;
  allProfiles: GameHardwarePerf[];
}

export function shortGpuName(raw: string): string {
  return (raw || "")
    .replace(/NVIDIA GeForce\s+/i, "")
    .replace(/AMD Radeon(?:\(TM\))?\s+/i, "")
    .replace(/Intel\(R\)\s+/i, "")
    .trim();
}

export function shortCpuName(raw: string): string {
  return (raw || "")
    .replace(/\s+\d+-Core Processor/i, "")
    .replace(/AMD\s+/i, "")
    .replace(/Intel\(R\)\s+Core\(TM\)\s+/i, "")
    .trim();
}

export function fpsColorClass(fps: number): string {
  if (fps >= 90) return "text-emerald-300";
  if (fps >= 60) return "text-sky-300";
  if (fps >= 40) return "text-amber-300";
  return "text-rose-400";
}

/**
 * Analyzes a game's recorded FPS benchmark history (`Avg`, `1% Low`, `0.1% Low`) against
 * the PC's current and previous hardware configurations (e.g. RTX 3070 Ti -> RTX 3080 Ti)
 * to compute exact % Performance Gain cleanly!
 */
export function analyzeGamePerformance(
  game: Game,
  hwHistory: HardwareProfileHistory | null,
): AnalyzedGamePerf {
  const history = game.perfHistory ?? [];
  if (history.length === 0) {
    return {
      current: null,
      previous: null,
      displayPerf: null,
      isFromPreviousHardware: false,
      gain: null,
      allProfiles: [],
    };
  }

  const curId = hwHistory?.currentProfile?.id ?? null;
  const current = curId
    ? history.find((h) => h.profileId === curId) ?? null
    : history[0] ?? null;

  // Prefer the most recent previous hardware profile that has measurements for this game
  const prevIds = (hwHistory?.previousProfiles ?? []).map((p) => p.id);
  let previous: GameHardwarePerf | null = null;
  for (const pid of prevIds) {
    const m = history.find((h) => h.profileId === pid);
    if (m) {
      previous = m;
      break;
    }
  }
  if (!previous) {
    previous = history.find((h) => h.profileId !== (current?.profileId ?? curId)) ?? null;
  }

  const displayPerf = current ?? previous ?? history[0] ?? null;
  const isFromPreviousHardware = Boolean(!current && previous && curId);

  let gain: HardwareGainSummary | null = null;
  if (current && previous && previous.avgFps > 0) {
    const avgPct = Math.round(((current.avgFps - previous.avgFps) / previous.avgFps) * 100);
    const low1Pct =
      previous.low1Fps > 0
        ? Math.round(((current.low1Fps - previous.low1Fps) / previous.low1Fps) * 100)
        : 0;
    const low01Pct =
      previous.low01Fps > 0
        ? Math.round(((current.low01Fps - previous.low01Fps) / previous.low01Fps) * 100)
        : 0;

    gain = {
      avgPct,
      low1Pct,
      low01Pct,
      previousGpu: shortGpuName(previous.gpuName) || previous.gpuName,
      previousCpu: shortCpuName(previous.cpuName) || previous.cpuName,
      previousProfileId: previous.profileId,
      previousAvgFps: previous.avgFps,
      previousLow1Fps: previous.low1Fps,
      currentSessions: current.sessions,
      previousSessions: previous.sessions,
      confirmedMultiRun: current.sessions >= 2,
    };
  }

  return {
    current,
    previous,
    displayPerf,
    isFromPreviousHardware,
    gain,
    allProfiles: history,
  };
}
