import React from "react";
import { motion } from "framer-motion";
import {
  BatteryCharging,
  Clock,
  Cpu,
  Download,
  Flame,
  HardDrive,
  MemoryStick,
  Thermometer,
  Zap,
} from "lucide-react";
import { getTranslations } from "../i18n";
import { usePrimeStore } from "../store/usePrimeStore";
import { DualSenseIcon } from "./PS5Icons";
import { formatSpeed } from "./TopBar";

function tempBadgeColor(tempC: number | null): string {
  if (tempC === null) return "text-white/50";
  if (tempC >= 82) return "text-rose-400";
  if (tempC >= 68) return "text-amber-300";
  return "text-emerald-300";
}

function formatUptime(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  return h > 0 ? `${h}h ${m}m` : `${m}m`;
}

export const WidgetsDock: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const controller = usePrimeStore((s) => s.controller);
  const transmission = usePrimeStore((s) => s.transmission);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);

  const w = settings.widgets;
  const t = getTranslations(settings.language);

  if (!w?.enabled) return null;

  const isCompact = w.style === "compact";

  const cards: React.ReactNode[] = [];

  if (w.showCpu) {
    cards.push(
      <div
        key="w-cpu"
        className={
          isCompact
            ? "flex items-center gap-2 px-3 py-1.5 rounded-full bg-black/45 backdrop-blur-xl border border-white/12 text-xs"
            : "ps5-glass rounded-2xl px-4 py-3 min-w-[155px] flex flex-col justify-between"
        }
      >
        <div className="flex items-center justify-between gap-2 text-[11px] text-white/55">
          <span className="flex items-center gap-1.5 font-medium uppercase tracking-wider">
            <Cpu className="w-3.5 h-3.5 text-sky-400" />
            CPU
          </span>
          {telemetry?.cpuTempC != null && (
            <span className={`flex items-center gap-0.5 font-semibold tabular-nums ${tempBadgeColor(telemetry.cpuTempC)}`}>
              <Thermometer className="w-3 h-3" />
              {Math.round(telemetry.cpuTempC)}°C
            </span>
          )}
        </div>
        <div className={isCompact ? "font-semibold text-white tabular-nums" : "mt-1.5 flex items-end justify-between"}>
          <span className={isCompact ? "" : "text-lg font-semibold text-white tabular-nums"}>
            {telemetry ? `${Math.round(telemetry.cpuUsagePercent)}%` : "—"}
          </span>
          {!isCompact && (
            <div className="w-16 h-1.5 rounded-full bg-white/10 overflow-hidden mb-1">
              <div
                className="h-full rounded-full bg-sky-400 transition-all duration-500"
                style={{ width: `${Math.min(100, telemetry?.cpuUsagePercent ?? 0)}%` }}
              />
            </div>
          )}
        </div>
      </div>,
    );
  }

  if (w.showGpu) {
    const hasGpuTemp = telemetry?.gpuTempC != null;
    const hasGpuLoad = telemetry?.gpuUsagePercent != null;
    cards.push(
      <div
        key="w-gpu"
        className={
          isCompact
            ? "flex items-center gap-2 px-3 py-1.5 rounded-full bg-black/45 backdrop-blur-xl border border-white/12 text-xs"
            : "ps5-glass rounded-2xl px-4 py-3 min-w-[168px] flex flex-col justify-between"
        }
      >
        <div className="flex items-center justify-between gap-2 text-[11px] text-white/55">
          <span className="flex items-center gap-1.5 font-medium uppercase tracking-wider">
            <Flame className="w-3.5 h-3.5 text-violet-400" />
            GPU
          </span>
          <span className={`flex items-center gap-0.5 font-semibold tabular-nums ${tempBadgeColor(telemetry?.gpuTempC ?? null)}`}>
            <Thermometer className="w-3 h-3" />
            {hasGpuTemp ? `${Math.round(telemetry!.gpuTempC!)}°C` : "—"}
          </span>
        </div>
        <div className={isCompact ? "font-semibold text-white tabular-nums" : "mt-1.5 flex items-baseline justify-between gap-2"}>
          <span className={isCompact ? "" : "text-lg font-semibold text-white tabular-nums"}>
            {hasGpuLoad ? `${Math.round(telemetry!.gpuUsagePercent!)}%` : hasGpuTemp ? `${Math.round(telemetry!.gpuTempC!)}°C` : "Ready"}
          </span>
          {!isCompact && telemetry?.gpuVramTotalMb && (
            <span className="text-[10px] text-white/55 tabular-nums">
              {((telemetry.gpuVramUsedMb ?? 0) / 1024).toFixed(1)}/{(telemetry.gpuVramTotalMb / 1024).toFixed(0)} GB
            </span>
          )}
        </div>
      </div>,
    );
  }

  if (w.showRam) {
    cards.push(
      <div
        key="w-ram"
        className={
          isCompact
            ? "flex items-center gap-2 px-3 py-1.5 rounded-full bg-black/45 backdrop-blur-xl border border-white/12 text-xs"
            : "ps5-glass rounded-2xl px-4 py-3 min-w-[155px] flex flex-col justify-between"
        }
      >
        <div className="flex items-center justify-between gap-2 text-[11px] text-white/55">
          <span className="flex items-center gap-1.5 font-medium uppercase tracking-wider">
            <MemoryStick className="w-3.5 h-3.5 text-emerald-400" />
            RAM
          </span>
          <span className="text-white/75 tabular-nums">
            {telemetry ? `${Math.round(telemetry.ramPercent)}%` : "—"}
          </span>
        </div>
        <div className={isCompact ? "font-semibold text-white tabular-nums" : "mt-1.5"}>
          <span className={isCompact ? "" : "text-sm font-semibold text-white tabular-nums"}>
            {telemetry ? `${telemetry.ramUsedGb} / ${telemetry.ramTotalGb} GB` : "—"}
          </span>
          {!isCompact && (
            <div className="mt-1.5 h-1.5 w-full rounded-full bg-white/10 overflow-hidden">
              <div
                className="h-full rounded-full bg-emerald-400 transition-all duration-500"
                style={{ width: `${Math.min(100, telemetry?.ramPercent ?? 0)}%` }}
              />
            </div>
          )}
        </div>
      </div>,
    );
  }

  if (w.showStorage) {
    const usedPct =
      telemetry && telemetry.diskTotalGb > 0
        ? ((telemetry.diskTotalGb - telemetry.diskFreeGb) / telemetry.diskTotalGb) * 100
        : 0;
    cards.push(
      <div
        key="w-storage"
        className={
          isCompact
            ? "flex items-center gap-2 px-3 py-1.5 rounded-full bg-black/45 backdrop-blur-xl border border-white/12 text-xs"
            : "ps5-glass rounded-2xl px-4 py-3 min-w-[160px] flex flex-col justify-between"
        }
      >
        <div className="flex items-center justify-between gap-2 text-[11px] text-white/55">
          <span className="flex items-center gap-1.5 font-medium uppercase tracking-wider">
            <HardDrive className="w-3.5 h-3.5 text-amber-300" />
            {t.widgets.storage}
          </span>
        </div>
        <div className={isCompact ? "font-semibold text-white tabular-nums" : "mt-1.5"}>
          <span className={isCompact ? "" : "text-sm font-semibold text-white tabular-nums"}>
            {telemetry ? `${telemetry.diskFreeGb} GB ${t.widgets.free}` : "—"}
          </span>
          {!isCompact && (
            <div className="mt-1.5 h-1.5 w-full rounded-full bg-white/10 overflow-hidden">
              <div
                className="h-full rounded-full bg-amber-300 transition-all duration-500"
                style={{ width: `${Math.min(100, usedPct)}%` }}
              />
            </div>
          )}
        </div>
      </div>,
    );
  }

  if (w.showController) {
    cards.push(
      <div
        key="w-controller"
        className={
          isCompact
            ? "flex items-center gap-2 px-3 py-1.5 rounded-full bg-black/45 backdrop-blur-xl border border-white/12 text-xs"
            : "ps5-glass rounded-2xl px-4 py-3 min-w-[155px] flex flex-col justify-between"
        }
      >
        <div className="flex items-center justify-between gap-2 text-[11px] text-white/55">
          <span className="flex items-center gap-1.5 font-medium uppercase tracking-wider">
            <DualSenseIcon className="w-4 h-3.5 text-sky-300" />
            DualSense
          </span>
          {controller.connected && (
            <span
              className="w-2.5 h-2.5 rounded-full ring-1 ring-white/40"
              style={{ backgroundColor: controller.lightbarColor || "#0070d1" }}
            />
          )}
        </div>
        <div className={isCompact ? "font-semibold text-white tabular-nums" : "mt-1.5 flex items-center gap-1.5"}>
          {controller.connected ? (
            <>
              {controller.charging ? (
                <BatteryCharging className="w-4 h-4 text-emerald-400" />
              ) : (
                <Zap className="w-3.5 h-3.5 text-sky-300" />
              )}
              <span className={isCompact ? "" : "text-base font-semibold text-white tabular-nums"}>
                {controller.batteryPercent}%
              </span>
            </>
          ) : (
            <span className="text-xs text-white/55">Gamepad Ready</span>
          )}
        </div>
      </div>,
    );
  }

  if (w.showTorrents) {
    cards.push(
      <button
        key="w-torrents"
        onClick={() => setActiveScreen("torrents")}
        className={`text-left transition cursor-pointer hover:border-sky-400/50 ${
          isCompact
            ? "flex items-center gap-2 px-3 py-1.5 rounded-full bg-black/45 backdrop-blur-xl border border-white/12 text-xs"
            : "ps5-glass rounded-2xl px-4 py-3 min-w-[175px] flex flex-col justify-between"
        }`}
      >
        <div className="flex items-center justify-between gap-2 text-[11px] text-white/55">
          <span className="flex items-center gap-1.5 font-medium uppercase tracking-wider">
            <Download className="w-3.5 h-3.5 text-rose-400" />
            PrimeTorrent
          </span>
          <span className="text-emerald-300 font-semibold">{transmission.activeCount}</span>
        </div>
        <div className={isCompact ? "font-semibold text-sky-300 tabular-nums" : "mt-1.5 text-xs font-semibold text-white tabular-nums"}>
          ↓ {formatSpeed(transmission.downloadSpeed)} • ↑ {formatSpeed(transmission.uploadSpeed)}
        </div>
      </button>,
    );
  }

  if (w.showClock) {
    cards.push(
      <div
        key="w-uptime"
        className={
          isCompact
            ? "flex items-center gap-2 px-3 py-1.5 rounded-full bg-black/45 backdrop-blur-xl border border-white/12 text-xs"
            : "ps5-glass rounded-2xl px-4 py-3 min-w-[140px] flex flex-col justify-between"
        }
      >
        <div className="flex items-center gap-1.5 text-[11px] text-white/55 uppercase tracking-wider">
          <Clock className="w-3.5 h-3.5 text-sky-300" />
          {t.widgets.uptime}
        </div>
        <span className={isCompact ? "font-semibold text-white tabular-nums" : "mt-1.5 text-base font-semibold text-white tabular-nums"}>
          {telemetry ? formatUptime(telemetry.uptimeSeconds) : "—"}
        </span>
      </div>,
    );
  }

  if (cards.length === 0) return null;

  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      className={`flex items-stretch gap-3 overflow-x-auto no-scrollbar ${
        isCompact ? "py-1" : "py-2"
      }`}
    >
      {cards}
    </motion.div>
  );
};
