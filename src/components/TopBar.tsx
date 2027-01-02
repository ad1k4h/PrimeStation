import React, { useEffect, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  Cloud,
  Cpu,
  Download,
  Flame,
  Maximize2,
  MemoryStick,
  Minus,
  Network,
  Play,
  Power,
  Search,
  Settings,
  Wifi,
  WifiOff,
  Zap,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { api, isTauriRuntime, safeListen } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { VaultConnectionHealth } from "../types";
import { DualSenseIcon, PSButtonGlyph, XboxControllerIcon } from "./PS5Icons";
import { RemoteControllerBadge } from "./RemoteControllerBadge";
import { ProfileAvatar } from "./ProfileAvatar";

interface TopBarProps {
  topBarRef?: React.RefObject<HTMLDivElement | null>;
}

export function formatSpeed(bytesPerSec: number): string {
  if (bytesPerSec < 1024) return `${bytesPerSec} B/s`;
  if (bytesPerSec < 1024 * 1024) return `${(bytesPerSec / 1024).toFixed(0)} KB/s`;
  return `${(bytesPerSec / (1024 * 1024)).toFixed(1)} MB/s`;
}

export function formatBitrate(bitsPerSec: number): string {
  if (!Number.isFinite(bitsPerSec) || bitsPerSec <= 0) return "0 Kbit/s";
  if (bitsPerSec >= 1_000_000_000) return `${(bitsPerSec / 1_000_000_000).toFixed(2)} Gbit/s`;
  if (bitsPerSec >= 1_000_000) return `${(bitsPerSec / 1_000_000).toFixed(1)} Mbit/s`;
  return `${Math.max(1, Math.round(bitsPerSec / 1000))} Kbit/s`;
}

function tempColor(c: number): string {
  if (c >= 82) return "text-rose-400";
  if (c >= 68) return "text-amber-300";
  return "text-emerald-300";
}

/** Authentic PlayStation 5 3-bar controller battery gauge + charging lightning indicator */
export const ControllerBatteryBadge: React.FC<{
  percent: number;
  charging: boolean;
  batteryState: string;
}> = ({ percent, charging, batteryState }) => {
  const bars = percent >= 75 ? 3 : percent >= 38 ? 2 : percent >= 12 ? 1 : 0;
  const barColor =
    charging || batteryState === "full"
      ? "bg-emerald-400"
      : percent <= 18
        ? "bg-rose-400"
        : "bg-white";

  return (
    <span className="inline-flex items-center gap-1.5">
      <span className="relative inline-flex items-center gap-[2px] px-[3px] py-[2px] h-[15px] rounded-[4px] border border-white/55">
        {[0, 1, 2].map((i) => (
          <span
            key={i}
            className={`w-[4px] h-[8px] rounded-[1px] transition-colors ${
              i < bars ? barColor : "bg-white/18"
            }`}
          />
        ))}
        <span className="w-[2px] h-[6px] rounded-r-[1px] bg-white/55 absolute -right-[3px]" />
      </span>
      {charging && <Zap className="w-3.5 h-3.5 text-emerald-400 fill-emerald-400 animate-pulse" />}
      <span className="text-[11px] font-semibold tabular-nums text-white/90">
        {batteryState === "full" ? "100%" : `${percent}%`}
      </span>
    </span>
  );
};

export const TopBar: React.FC<TopBarProps> = ({ topBarRef }) => {
  const settings = usePrimeStore((s) => s.settings);
  const homeTab = usePrimeStore((s) => s.homeTab);
  const setHomeTab = usePrimeStore((s) => s.setHomeTab);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openSettingsCategory = usePrimeStore((s) => s.openSettingsCategory);
  const setProfileSwitcherOpen = usePrimeStore((s) => s.setProfileSwitcherOpen);
  const openPowerMenu = usePrimeStore((s) => s.openPowerMenu);
  const setSelectedRibbonIndex = usePrimeStore((s) => s.setSelectedRibbonIndex);
  const controller = usePrimeStore((s) => s.controller);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const transmission = usePrimeStore((s) => s.transmission);
  const telemetry = usePrimeStore((s) => s.telemetry);
  const networkStatus = usePrimeStore((s) => s.networkStatus);
  const updateInfo = usePrimeStore((s) => s.updateInfo);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const vaultTransfer = usePrimeStore((s) => s.vaultTransfer);

  const t = getTranslations(settings.language);
  const w = settings.widgets;
  const [clock, setClock] = useState("");
  const [isFullscreen, setIsFullscreen] = useState(true);
  const [vaultHealth, setVaultHealth] = useState<VaultConnectionHealth | null>(null);

  useEffect(() => {
    if (!isTauriRuntime() || !settings.saveVault?.enabled) {
      setVaultHealth(null);
      return;
    }
    let alive = true;
    void api
      .getVaultConnectionHealth()
      .then((h) => {
        if (alive) setVaultHealth(h);
      })
      .catch(() => {});
    let unlisten: (() => void) | null = null;
    void safeListen<VaultConnectionHealth>("vault-health-changed", (h) => {
      if (alive) setVaultHealth(h);
    }).then((u) => {
      unlisten = u;
    });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, [settings.saveVault?.enabled, settings.saveVault?.backend]);

  const use24h = settings.appearance?.clock24h ?? true;

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let alive = true;
    const syncFs = () => {
      void api
        .isFullscreen()
        .then((fs) => {
          if (alive) setIsFullscreen(Boolean(fs));
        })
        .catch(() => {});
    };
    syncFs();
    let unlisten: (() => void) | null = null;
    void safeListen<boolean>("window-fullscreen-changed", (fs) => {
      if (alive) setIsFullscreen(Boolean(fs));
    }).then((u) => {
      unlisten = u;
    });
    let resizeTimer: number | null = null;
    const onResize = () => {
      if (resizeTimer) window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(syncFs, 160);
    };
    window.addEventListener("resize", onResize);
    return () => {
      alive = false;
      if (resizeTimer) window.clearTimeout(resizeTimer);
      window.removeEventListener("resize", onResize);
      if (unlisten) unlisten();
    };
  }, []);

  const restoreFullscreen = () => {
    ps5Audio.playSelect();
    setIsFullscreen(true);
    if (isTauriRuntime()) void api.setFullscreen(true);
  };

  const handleHeaderClick = (e: React.MouseEvent<HTMLElement>) => {
    if (isFullscreen) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("button, a, input, select, [role='button']")) return;
    restoreFullscreen();
  };

  useEffect(() => {
    const updateClock = () => {
      const now = new Date();
      setClock(
        now.toLocaleTimeString(settings.language === "hu" ? "hu-HU" : "en-US", {
          hour: "2-digit",
          minute: "2-digit",
          hour12: !use24h,
        }),
      );
    };
    updateClock();
    const id = window.setInterval(updateClock, 15000);
    return () => clearInterval(id);
  }, [settings.language, use24h]);

  const jumpToDashboard = () => {
    ps5Audio.playSelect();
    setHomeTab("games");
    setSelectedRibbonIndex(0);
    setActiveScreen("home");
  };

  return (
    <header
      ref={topBarRef}
      onClick={handleHeaderClick}
      title={
        !isFullscreen
          ? settings.language === "hu"
            ? "Kattints a felső sávra a teljes képernyőhöz"
            : "Click the top bar to restore fullscreen"
          : undefined
      }
      className={`relative z-20 flex items-center justify-between px-6 xl:px-10 pt-3 pb-0.5 ${
        !isFullscreen ? "cursor-pointer" : ""
      }`}
    >
      {/* Left: Authentic PS5 Games / Media Tab Switcher */}
      <div className="flex items-center gap-5 shrink-0">
        <div className="flex items-center gap-2 opacity-55">
          <PSButtonGlyph button="l1" />
        </div>
        <button
          data-ctrl-skip="true"
          onClick={() => {
            setActiveScreen("home");
            setHomeTab("games");
          }}
          className={`text-[1.35rem] tracking-tight transition-all duration-200 cursor-pointer ${
            activeScreen === "home" && homeTab === "games"
              ? "text-white font-semibold scale-105"
              : "text-white/45 font-light hover:text-white/80"
          }`}
        >
          {t.tabs.games}
        </button>
        <button
          data-ctrl-skip="true"
          onClick={() => {
            setActiveScreen("home");
            setHomeTab("media");
          }}
          className={`text-[1.35rem] tracking-tight transition-all duration-200 cursor-pointer ${
            activeScreen === "home" && homeTab === "media"
              ? "text-white font-semibold scale-105"
              : "text-white/45 font-light hover:text-white/80"
          }`}
        >
          {t.tabs.media}
        </button>
        <div className="flex items-center gap-2 opacity-55">
          <PSButtonGlyph button="r1" />
        </div>
      </div>

      {/* Right: 100% Controller-Reachable Return-to-Game + Pinned Mini-Widgets + Search + Settings + Player + DualSense + Network + Clock */}
      <div className="flex items-center justify-end gap-2 min-w-0">
        {/* 100% D-Pad Reachable "Return to Game" Button when a game runs in background! */}
        {runningGame && runningGame.phase === "running" && (
          <button
            onClick={() => {
              ps5Audio.playSelect();
              void returnToGame();
            }}
            className="flex items-center gap-2 px-3.5 py-1.5 rounded-full bg-emerald-400 hover:bg-emerald-300 text-slate-950 text-xs font-extrabold shadow-[0_0_20px_rgba(52,211,153,0.45)] transition cursor-pointer shrink-0"
          >
            <span className="w-2 h-2 rounded-full bg-slate-950 animate-pulse shrink-0" />
            <Play className="w-3.5 h-3.5 fill-current shrink-0" />
            <span className="max-w-[140px] truncate">{runningGame.title}</span>
            <span className="hidden 2xl:inline opacity-75">• {t.controlCenter.returnToGame}</span>
          </button>
        )}

        {/* Pinned Top-Bar Hardware Mini-Widgets */}
        {w.topBarCpuTemp && telemetry && (
          <button
            onClick={jumpToDashboard}
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-full bg-white/[0.08] hover:bg-white/18 border border-white/10 text-[11px] font-semibold tabular-nums backdrop-blur-md transition cursor-pointer"
          >
            <Cpu className="w-3.5 h-3.5 text-sky-400" />
            <span className={telemetry.cpuTempC != null ? tempColor(telemetry.cpuTempC) : "text-white/85"}>
              {telemetry.cpuTempC != null
                ? `${Math.round(telemetry.cpuTempC)}°C`
                : `${Math.round(telemetry.cpuUsagePercent)}%`}
            </span>
          </button>
        )}

        {w.topBarGpuTemp && telemetry?.gpuTempC != null && (
          <button
            onClick={jumpToDashboard}
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-full bg-white/[0.08] hover:bg-white/18 border border-white/10 text-[11px] font-semibold tabular-nums backdrop-blur-md transition cursor-pointer"
          >
            <Flame className="w-3.5 h-3.5 text-violet-400" />
            <span className={tempColor(telemetry.gpuTempC)}>
              {Math.round(telemetry.gpuTempC)}°C
            </span>
          </button>
        )}

        {w.topBarRam && telemetry && (
          <button
            onClick={jumpToDashboard}
            className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-full bg-white/[0.08] hover:bg-white/18 border border-white/10 text-[11px] font-semibold tabular-nums backdrop-blur-md text-white/85 transition cursor-pointer"
          >
            <MemoryStick className="w-3.5 h-3.5 text-emerald-400" />
            <span>{Math.round(telemetry.ramPercent)}%</span>
          </button>
        )}

        {/* Live Save Vault Upload / Download Activity Pill (Animated Direction + Kbit/s / Mbit/s / Gbit/s!) */}
        {vaultTransfer?.active && (
          <button
            onClick={() => {
              ps5Audio.playSelect();
              openSettingsCategory("console_extras");
            }}
            className={`flex items-center gap-2 px-3 py-1.5 rounded-full border text-xs font-semibold tabular-nums transition cursor-pointer shrink-0 ${
              vaultTransfer.direction === "download"
                ? "bg-cyan-500/20 border-cyan-400/45 text-cyan-100 hover:bg-cyan-500/30"
                : "bg-indigo-500/22 border-indigo-400/45 text-indigo-100 hover:bg-indigo-500/32"
            }`}
          >
            <Cloud className="w-3.5 h-3.5 shrink-0" />
            {vaultTransfer.direction === "download" ? (
              <ArrowDown className="w-3.5 h-3.5 text-cyan-300 animate-bounce shrink-0" />
            ) : (
              <ArrowUp className="w-3.5 h-3.5 text-indigo-300 animate-bounce shrink-0" />
            )}
            <span>Vault</span>
            <span className="font-bold">
              {formatBitrate(vaultTransfer.bitsPerSec)}
            </span>
            {vaultTransfer.percent > 0 && vaultTransfer.percent < 100 && (
              <span className="opacity-75">{vaultTransfer.percent}%</span>
            )}
          </button>
        )}

        {/* Live Save Vault Connection Status Pill when idle */}
        {!vaultTransfer?.active && settings.saveVault?.enabled && vaultHealth && (
          <button
            onClick={() => {
              ps5Audio.playSelect();
              openSettingsCategory("console_extras");
            }}
            title={vaultHealth.lastError || vaultHealth.target || "Save Vault"}
            className={`flex items-center gap-1.5 px-2.5 py-1.5 rounded-full border text-[11px] font-bold transition cursor-pointer shrink-0 ${
              vaultHealth.state === "connected"
                ? "bg-emerald-500/14 border-emerald-400/35 text-emerald-200 hover:bg-emerald-500/24"
                : vaultHealth.state === "reconnecting"
                  ? "bg-amber-500/18 border-amber-400/40 text-amber-200 hover:bg-amber-500/28"
                  : vaultHealth.state === "offline"
                    ? "bg-rose-500/18 border-rose-400/40 text-rose-200 hover:bg-rose-500/28"
                    : "bg-sky-500/15 border-sky-400/35 text-sky-200"
            }`}
          >
            <Cloud className="w-3.5 h-3.5 shrink-0" />
            <span
              className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                vaultHealth.state === "connected"
                  ? "bg-emerald-400"
                  : vaultHealth.state === "reconnecting"
                    ? "bg-amber-400 animate-pulse"
                    : vaultHealth.state === "offline"
                      ? "bg-rose-400"
                      : "bg-sky-400 animate-pulse"
              }`}
            />
            <span>
              {vaultHealth.state === "reconnecting"
                ? settings.language === "hu"
                  ? `Vault #${vaultHealth.retryAttempt || 1}`
                  : `Vault Retry #${vaultHealth.retryAttempt || 1}`
                : vaultHealth.state === "offline"
                  ? "Vault OFF"
                  : "Vault"}
            </span>
          </button>
        )}

        {/* Live PrimeTorrent Download & Seed/Upload Badge */}
        {w.topBarTorrentSpeed &&
          transmission.connected &&
          (() => {
            const dlCount = transmission.torrents.filter(
              (x) => x.status === 2 || x.status === 3 || x.status === 4,
            ).length;
            const seedCount = transmission.torrents.filter(
              (x) => x.status === 5 || x.status === 6,
            ).length;
            if (transmission.activeCount === 0 && seedCount === 0) return null;
            return (
              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  setActiveScreen("torrents");
                }}
                className={`flex items-center gap-2 px-3 py-1.5 rounded-full border text-xs font-medium transition cursor-pointer ${
                  dlCount > 0
                    ? "bg-sky-500/20 border-sky-400/35 text-sky-200 hover:bg-sky-500/30"
                    : "bg-emerald-500/18 border-emerald-400/35 text-emerald-200 hover:bg-emerald-500/28"
                }`}
              >
                <Download className={`w-3.5 h-3.5 ${dlCount > 0 ? "animate-bounce" : ""}`} />
                <span className="tabular-nums">
                  {dlCount > 0 ? `↓${dlCount}` : ""}
                  {dlCount > 0 && seedCount > 0 ? " · " : ""}
                  {seedCount > 0 ? `↑${seedCount}` : dlCount === 0 ? transmission.activeCount : ""}
                </span>
                {transmission.downloadSpeed > 0 && (
                  <span className="text-sky-300 font-semibold tabular-nums">
                    ↓ {formatSpeed(transmission.downloadSpeed)}
                  </span>
                )}
                {(transmission.uploadSpeed > 0 || seedCount > 0) && (
                  <span className="text-emerald-300 font-semibold tabular-nums">
                    ↑ {formatSpeed(transmission.uploadSpeed)}
                  </span>
                )}
              </button>
            );
          })()}

        {/* Search Button */}
        <button
          onClick={() => {
            ps5Audio.playSelect();
            setActiveScreen("search");
          }}
          aria-label={t.common.search}
          className="w-10 h-10 rounded-full bg-white/8 text-white/85 hover:bg-white hover:text-slate-950 flex items-center justify-center transition-all cursor-pointer"
        >
          <Search className="w-[18px] h-[18px]" />
        </button>

        {/* Settings Button */}
        <button
          onClick={() => {
            ps5Audio.playSelect();
            setActiveScreen("settings");
          }}
          aria-label={t.common.settings}
          className="relative w-10 h-10 rounded-full bg-white/8 text-white/85 hover:bg-white hover:text-slate-950 flex items-center justify-center transition-all cursor-pointer"
        >
          <Settings className="w-[18px] h-[18px]" />
          {updateInfo?.updateAvailable && (
            <span className="absolute top-1.5 right-1.5 w-2.5 h-2.5 rounded-full bg-sky-400 ring-2 ring-[#05070e]" />
          )}
        </button>

        {/* User Avatar Pill (Opens Multi-User Profile Switcher!) */}
        {(() => {
          const activeProf = (settings.profiles ?? []).find(
            (p) => p.id === settings.activeProfileId,
          );
          const emoji = activeProf?.avatarEmoji;
          const color = activeProf?.avatarColor || settings.avatarColor;
          const label = activeProf?.name || settings.userName;
          return (
            <button
              onClick={() => {
                ps5Audio.playSelect();
                setProfileSwitcherOpen(true);
              }}
              className="flex items-center gap-2.5 pl-1.5 pr-3.5 py-1 rounded-full bg-white/8 text-white/90 hover:bg-white hover:text-slate-950 transition-all cursor-pointer"
            >
              <ProfileAvatar
                avatarId={emoji}
                color={color}
                customImagePath={activeProf?.customAvatarPath}
                name={label}
                sizeClass="w-7 h-7"
                roundedClass="rounded-full"
              />
              <span className="text-sm font-medium max-w-[110px] truncate">{label}</span>
            </button>
          );
        })()}

        <div className="h-5 w-px bg-white/15 mx-0.5" />

        {/* DualSense / DUALSHOCK 4 / Xbox Battery & Controller Button (Controller-Reachable!) */}
        <button
          onClick={() => {
            ps5Audio.playSelect();
            openSettingsCategory("bluetooth");
          }}
          title={
            controller.connected
              ? `${controller.name} (${
                  controller.connectionType === "wireless_adapter"
                    ? "XBOX ADAPTER"
                    : controller.connectionType.toUpperCase()
                }) • ${controller.batteryPercent}%${controller.charging ? ` (${t.controlCenter.charging})` : ""}`
              : t.controlCenter.controllerDisconnected
          }
          className={`flex items-center gap-2 px-3 py-1.5 rounded-full text-xs cursor-pointer transition ${
            controller.connected
              ? inputGlyphs === "xbox"
                ? "bg-emerald-500/14 border border-emerald-400/35 text-white hover:bg-emerald-500/24"
                : "bg-white/10 border border-white/14 text-white hover:bg-white/22"
              : "bg-white/6 border border-white/10 text-white/55 hover:text-white hover:bg-white/16"
          }`}
        >
          {inputGlyphs === "xbox" ? (
            <XboxControllerIcon className="w-5 h-4 shrink-0 text-emerald-400" />
          ) : (
            <DualSenseIcon className="w-5 h-4 shrink-0" />
          )}
          {controller.connected && controller.remoteSource && (
            <RemoteControllerBadge remoteSource={controller.remoteSource} compact />
          )}
          {controller.connected &&
            controller.connectedControllers &&
            controller.connectedControllers.length >= 2 && (
              <span className="inline-flex items-center gap-1">
                {controller.connectedControllers.map((c) => (
                  <span
                    key={c.id}
                    className="w-2 h-2 rounded-full"
                    style={{
                      backgroundColor: c.lightbarColor || "#0070d1",
                      boxShadow: `0 0 6px ${c.lightbarColor || "#0070d1"}`,
                    }}
                  />
                ))}
              </span>
            )}
          {controller.connected && controller.batteryState !== "unknown" && (
            <ControllerBatteryBadge
              percent={controller.batteryPercent}
              charging={controller.charging}
              batteryState={controller.batteryState}
            />
          )}
        </button>

        {/* Live Network Indicator Button (Wi-Fi / Ethernet / Offline — Controller-Reachable!) */}
        <button
          onClick={() => {
            ps5Audio.playSelect();
            openSettingsCategory("network");
          }}
          title={
            networkStatus?.connected
              ? `${networkStatus.connectionType === "wifi" ? networkStatus.ssid || "Wi-Fi" : "Ethernet"} (${networkStatus.ipAddress})`
              : t.settings.networkDisconnected
          }
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs cursor-pointer transition ${
            networkStatus?.connected
              ? "bg-white/10 border border-white/14 text-white/90 hover:bg-white/22"
              : "bg-rose-500/20 border border-rose-400/35 text-rose-200 hover:bg-rose-500/35"
          }`}
        >
          {networkStatus?.connectionType === "ethernet" ? (
            <Network className="w-4 h-4 text-emerald-300" />
          ) : networkStatus?.connected === false ? (
            <WifiOff className="w-4 h-4 text-rose-300" />
          ) : (
            <Wifi className="w-4 h-4 text-sky-300" />
          )}
          {networkStatus?.connectionType === "wifi" && networkStatus.ssid && (
            <span className="max-w-[90px] truncate text-[11px] font-medium hidden xl:inline">
              {networkStatus.ssid}
            </span>
          )}
        </button>

        {/* Crisp Clock */}
        <span className="text-[1.15rem] font-light tracking-wide text-white/95 tabular-nums min-w-[4.25rem] text-right shrink-0">
          {clock}
        </span>

        {/* Quick Minimize to Taskbar Button */}
        <button
          onClick={() => {
            ps5Audio.playBack();
            if (isTauriRuntime()) void api.minimizeApp();
          }}
          aria-label={t.controlCenter.minimizeDesktop}
          title={t.controlCenter.minimizeDesktop}
          className="w-10 h-10 rounded-full bg-white/8 text-white/85 hover:bg-white hover:text-slate-950 border border-white/12 flex items-center justify-center transition-all cursor-pointer ml-1"
        >
          <Minus className="w-[18px] h-[18px]" />
        </button>

        {/* Windowed-Mode Maximize / Restore Fullscreen Button */}
        {!isFullscreen && (
          <button
            onClick={restoreFullscreen}
            aria-label={settings.language === "hu" ? "Teljes képernyő" : "Maximize / Fullscreen"}
            title={settings.language === "hu" ? "Teljes képernyő" : "Maximize / Fullscreen"}
            className="w-10 h-10 rounded-full bg-sky-500/22 text-sky-200 hover:bg-white hover:text-slate-950 border border-sky-400/45 flex items-center justify-center transition-all cursor-pointer"
          >
            <Maximize2 className="w-[17px] h-[17px]" />
          </button>
        )}

        {/* Mouse & Controller Accessible Power / Exit Menu Button */}
        <button
          onClick={() => openPowerMenu()}
          aria-label={t.controlCenter.powerTitle}
          title={`${t.controlCenter.powerTitle} (${t.controlCenter.exitApp})`}
          className="w-10 h-10 rounded-full bg-white/8 text-white/85 hover:bg-rose-500 hover:text-white border border-white/12 hover:border-rose-400/60 flex items-center justify-center transition-all cursor-pointer"
        >
          <Power className="w-[18px] h-[18px]" />
        </button>
      </div>
    </header>
  );
};
