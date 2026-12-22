import React, { useCallback, useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  CheckCircle2,
  Download,
  FilePlus2,
  FolderOpen,
  Gauge,
  HardDrive,
  Link2,
  Pause,
  Play,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { TorrentItem } from "../types";
import { BottomHintBar } from "./BottomHintBar";
import { PSButtonGlyph } from "./PS5Icons";
import { formatSpeed } from "./TopBar";

const TABS = ["all", "downloading", "seeding", "paused"] as const;

function formatBytes(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  return `${(bytes / Math.pow(1024, i)).toFixed(i >= 2 ? 2 : 0)} ${units[i]}`;
}

function formatEta(secs: number): string {
  if (secs < 0) return "∞";
  if (secs < 60) return `${secs}s`;
  const m = Math.floor(secs / 60);
  if (m < 60) return `${m}m ${secs % 60}s`;
  const h = Math.floor(m / 60);
  return `${h}h ${m % 60}m`;
}

export const TransmissionScreen: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const applyTorrentSettings = usePrimeStore((s) => s.applyTorrentSettings);
  const transmission = usePrimeStore((s) => s.transmission);
  const pollTransmission = usePrimeStore((s) => s.pollTransmission);
  const addMagnetToTransmission = usePrimeStore((s) => s.addMagnetToTransmission);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const scanLibrary = usePrimeStore((s) => s.scanLibrary);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);

  const t = getTranslations(settings.language);
  const [tabIdx, setTabIdx] = useState(0);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [actionMenuTorrent, setActionMenuTorrent] = useState<TorrentItem | null>(null);
  const [actionIdx, setActionIdx] = useState(0);

  // Fast 1.5s polling while Transmission screen is visible
  useEffect(() => {
    void pollTransmission();
    const id = window.setInterval(() => void pollTransmission(), 1500);
    return () => clearInterval(id);
  }, [pollTransmission]);

  const tabKey = TABS[tabIdx];

  const filtered = useMemo(() => {
    return transmission.torrents.filter((item) => {
      if (tabKey === "all") return true;
      if (tabKey === "downloading") return item.status === 3 || item.status === 4;
      if (tabKey === "seeding") return item.status === 5 || item.status === 6;
      return item.status === 0;
    });
  }, [transmission.torrents, tabKey]);

  const clampedIdx = Math.max(0, Math.min(selectedIdx, Math.max(0, filtered.length - 1)));
  const selectedTorrent = filtered[clampedIdx] ?? null;

  const handleAddMagnet = useCallback(() => {
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title: t.torrents.addMagnet,
      initialValue: "",
      placeholder: "magnet:?xt=urn:btih:...",
      mode: "magnet",
      onSubmit: (magnet) => {
        if (magnet.trim()) {
          void addMagnetToTransmission(magnet.trim());
        }
      },
    });
  }, [openVirtualKeyboard, t.torrents.addMagnet, addMagnetToTransmission]);

  const handleAddFile = useCallback(() => {
    ps5Audio.playSelect();
    openFileBrowser({
      title: t.torrents.addFile,
      mode: "file",
      extensionFilter: "torrent",
      onSelect: async (path) => {
        if (!isTauriRuntime()) return;
        try {
          await api.transmissionAddFile(path, settings.transmission.downloadDir);
          pushToast({ title: t.toasts.torrentAdded, subtitle: path, kind: "download" });
          void pollTransmission();
        } catch (e) {
          pushToast({ title: "Transmission", subtitle: String(e), kind: "warning" });
        }
      },
    });
  }, [openFileBrowser, t, settings.transmission.downloadDir, pushToast, pollTransmission]);

  const handleStartDaemon = useCallback(async () => {
    if (!isTauriRuntime()) return;
    ps5Audio.playSelect();
    try {
      await api.transmissionStartDaemon();
      window.setTimeout(() => void pollTransmission(), 1000);
    } catch (e) {
      pushToast({ title: "Transmission", subtitle: String(e), kind: "warning" });
    }
  }, [pollTransmission, pushToast]);

  const controlSelected = useCallback(
    async (id: number, action: string, deleteData = false) => {
      if (!isTauriRuntime()) return;
      try {
        await api.transmissionControl(id, action, deleteData);
        void pollTransmission();
      } catch (e) {
        pushToast({ title: "Transmission", subtitle: String(e), kind: "warning" });
      }
    },
    [pollTransmission, pushToast],
  );

  const torrentActions = useMemo(() => {
    if (!actionMenuTorrent) return [];
    const isPaused = actionMenuTorrent.status === 0;
    return [
      {
        id: "toggle",
        label: isPaused ? t.torrents.actions.resume : t.torrents.actions.pause,
        icon: isPaused ? Play : Pause,
        danger: false,
        run: () => void controlSelected(actionMenuTorrent.id, isPaused ? "start" : "stop"),
      },
      {
        id: "verify",
        label: t.torrents.actions.verify,
        icon: ShieldCheck,
        danger: false,
        run: () => void controlSelected(actionMenuTorrent.id, "verify"),
      },
      {
        id: "folder",
        label: t.torrents.actions.openFolder,
        icon: FolderOpen,
        danger: false,
        run: () => {
          if (isTauriRuntime() && actionMenuTorrent.downloadDir) {
            void api.revealPath(actionMenuTorrent.downloadDir);
          }
        },
      },
      {
        id: "scan",
        label: t.torrents.actions.scanForGames,
        icon: Sparkles,
        danger: false,
        run: () => void scanLibrary(),
      },
      {
        id: "remove-keep",
        label: t.torrents.actions.removeKeep,
        icon: Trash2,
        danger: true,
        run: () => void controlSelected(actionMenuTorrent.id, "remove", false),
      },
      {
        id: "remove-delete",
        label: t.torrents.actions.removeDelete,
        icon: Trash2,
        danger: true,
        run: () => void controlSelected(actionMenuTorrent.id, "remove", true),
      },
    ];
  }, [actionMenuTorrent, t, controlSelected, scanLibrary]);

  const isActive =
    activeScreen === "torrents" &&
    !controlCenterOpen &&
    !virtualKeyboard &&
    !fileBrowser;

  useConsoleInput(
    10,
    isActive,
    useCallback(
      (action) => {
        if (actionMenuTorrent) {
          if (action === "circle" || action === "options") {
            ps5Audio.playBack();
            setActionMenuTorrent(null);
            return true;
          }
          if (action === "up") {
            ps5Audio.playMove();
            setActionIdx((i) => (i - 1 + torrentActions.length) % torrentActions.length);
          } else if (action === "down") {
            ps5Audio.playMove();
            setActionIdx((i) => (i + 1) % torrentActions.length);
          } else if (action === "cross") {
            ps5Audio.playSelect();
            torrentActions[actionIdx]?.run();
            setActionMenuTorrent(null);
          }
          return true;
        }

        if (action === "circle") {
          ps5Audio.playBack();
          setActiveScreen("home");
          return true;
        }
        if (action === "triangle") {
          handleAddMagnet();
          return true;
        }
        if (action === "square") {
          handleAddFile();
          return true;
        }
        if (action === "l1") {
          ps5Audio.playTab();
          setTabIdx((i) => (i - 1 + TABS.length) % TABS.length);
          setSelectedIdx(0);
          return true;
        }
        if (action === "r1") {
          ps5Audio.playTab();
          setTabIdx((i) => (i + 1) % TABS.length);
          setSelectedIdx(0);
          return true;
        }
        if (action === "up") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.max(0, i - 1));
        } else if (action === "down") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.min(Math.max(0, filtered.length - 1), i + 1));
        } else if (action === "cross" && selectedTorrent) {
          ps5Audio.playSelect();
          void controlSelected(
            selectedTorrent.id,
            selectedTorrent.status === 0 ? "start" : "stop",
          );
        } else if (action === "options" && selectedTorrent) {
          ps5Audio.playSelect();
          setActionIdx(0);
          setActionMenuTorrent(selectedTorrent);
        }
        return true;
      },
      [
        actionMenuTorrent,
        torrentActions,
        actionIdx,
        filtered.length,
        selectedTorrent,
        setActiveScreen,
        handleAddMagnet,
        handleAddFile,
        controlSelected,
      ],
    ),
  );

  return (
    <motion.div
      initial={{ opacity: 0, y: 18 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 14 }}
      className="relative z-20 flex flex-col h-full w-full px-10 pt-7 pb-16"
    >
      {/* Header */}
      <div className="flex items-center justify-between mb-6">
        <div className="flex items-center gap-4">
          <button
            onClick={() => {
              ps5Audio.playBack();
              setActiveScreen("home");
            }}
            className="w-11 h-11 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center transition cursor-pointer"
          >
            <ArrowLeft className="w-5 h-5" />
          </button>
          <div>
            <div className="flex items-center gap-3">
              <h1 className="text-3xl font-semibold tracking-tight text-white">
                {t.torrents.title}
              </h1>
              <span
                className={`px-2.5 py-0.5 rounded-full text-[11px] font-semibold border ${
                  transmission.connected
                    ? "bg-emerald-500/20 text-emerald-300 border-emerald-400/35"
                    : "bg-amber-500/20 text-amber-200 border-amber-400/35"
                }`}
              >
                {transmission.connected ? transmission.version || t.media.connected : t.media.offline}
              </span>
              {transmission.peerIdentity && (
                <span className="px-2.5 py-0.5 rounded-full text-[11px] font-mono bg-sky-500/18 text-sky-200 border border-sky-400/35">
                  {t.torrents.peerBadge}: {transmission.peerIdentity}
                </span>
              )}
              <span className="px-2.5 py-0.5 rounded-full text-[11px] font-mono bg-white/8 text-white/75 border border-white/12">
                Port {transmission.listenPort || settings.transmission.listenPort} •{" "}
                {transmission.dhtEnabled ? "DHT ON" : "DHT OFF"} • Max{" "}
                {transmission.peerLimit || settings.transmission.peerLimit} peers
              </span>
            </div>
            <p className="text-xs text-white/55 mt-0.5 flex items-center gap-2">
              <span>{t.torrents.subtitle}</span>
              {settings.transmission.autoScanCompleted && (
                <span className="text-sky-300">• {t.torrents.autoScanOn}</span>
              )}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-3">
          {transmission.connected && (
            <button
              onClick={() => {
                ps5Audio.playSelect();
                if (isTauriRuntime()) {
                  void api
                    .transmissionSetOptions(!transmission.altSpeedEnabled)
                    .then(() => pollTransmission());
                }
              }}
              className={`h-11 px-4 rounded-full text-xs font-semibold flex items-center gap-2 border transition cursor-pointer ${
                transmission.altSpeedEnabled
                  ? "bg-amber-400/25 border-amber-400/50 text-amber-200"
                  : "bg-white/8 border-white/15 text-white/80 hover:bg-white/15"
              }`}
            >
              <Gauge className="w-4 h-4" />
              <span>{t.torrents.turtleMode}</span>
            </button>
          )}

          <button
            onClick={handleAddMagnet}
            className="h-11 px-5 rounded-full bg-white text-slate-950 font-semibold text-sm flex items-center gap-2 hover:bg-sky-100 transition cursor-pointer"
          >
            <PSButtonGlyph button="triangle" />
            <Link2 className="w-4 h-4" />
            <span>{t.torrents.addMagnet}</span>
          </button>

          <button
            onClick={handleAddFile}
            className="h-11 px-5 rounded-full bg-white/12 hover:bg-white/22 border border-white/15 text-white font-medium text-sm flex items-center gap-2 transition cursor-pointer"
          >
            <PSButtonGlyph button="square" />
            <FilePlus2 className="w-4 h-4" />
            <span>{t.torrents.addFile}</span>
          </button>
        </div>
      </div>

      {/* Live Speed Telemetry Bar */}
      <div className="grid grid-cols-4 gap-4 mb-6">
        <div className="ps5-glass rounded-2xl p-4 flex items-center justify-between">
          <div>
            <p className="text-xs text-white/55">{t.torrents.downloadSpeed}</p>
            <p className="text-xl font-semibold text-sky-300 tabular-nums mt-0.5">
              {formatSpeed(transmission.downloadSpeed)}
            </p>
          </div>
          <ArrowDown className="w-6 h-6 text-sky-400/75" />
        </div>
        <div className="ps5-glass rounded-2xl p-4 flex items-center justify-between">
          <div>
            <p className="text-xs text-white/55">{t.torrents.uploadSpeed}</p>
            <p className="text-xl font-semibold text-emerald-300 tabular-nums mt-0.5">
              {formatSpeed(transmission.uploadSpeed)}
            </p>
          </div>
          <ArrowUp className="w-6 h-6 text-emerald-400/75" />
        </div>
        <div className="ps5-glass rounded-2xl p-4 flex items-center justify-between">
          <div>
            <p className="text-xs text-white/55">{t.torrents.active}</p>
            <p className="text-xl font-semibold text-white tabular-nums mt-0.5">
              {transmission.activeCount} / {transmission.torrents.length}
            </p>
          </div>
          <Download className="w-6 h-6 text-white/55" />
        </div>
        <button
          onClick={() =>
            openFileBrowser({
              title: t.torrents.changeFolder,
              mode: "folder",
              onSelect: async (dir) => {
                await updateSettings({
                  transmission: { ...settings.transmission, downloadDir: dir },
                });
                await applyTorrentSettings();
              },
            })
          }
          className="ps5-glass rounded-2xl p-4 flex items-center justify-between min-w-0 hover:border-sky-400/50 transition text-left cursor-pointer"
        >
          <div className="min-w-0 pr-2">
            <p className="text-xs text-sky-300 font-medium">{t.torrents.downloadDir} (Edit)</p>
            <p className="text-xs font-mono text-white/85 truncate mt-1.5">
              {transmission.downloadDir || settings.transmission.downloadDir}
            </p>
          </div>
          <HardDrive className="w-5 h-5 text-sky-300 shrink-0" />
        </button>
      </div>

      {/* Filter Tabs */}
      <div className="flex items-center justify-between mb-5">
        <div className="flex items-center gap-2.5">
          <PSButtonGlyph button="l1" />
          {TABS.map((key, idx) => (
            <button
              key={key}
              onClick={() => {
                ps5Audio.playTab();
                setTabIdx(idx);
                setSelectedIdx(0);
              }}
              className={`px-4 py-2 rounded-full text-sm font-medium transition cursor-pointer ${
                idx === tabIdx
                  ? "bg-white text-slate-950 font-semibold"
                  : "bg-white/8 text-white/70 hover:bg-white/15"
              }`}
            >
              {t.torrents.tabs[key]}
            </button>
          ))}
          <PSButtonGlyph button="r1" />
        </div>

        {transmission.connected && transmission.torrents.length > 0 && (
          <div className="flex items-center gap-2">
            <button
              onClick={() => void controlSelected(0, "start-all")}
              className="px-3.5 py-1.5 rounded-full bg-white/8 hover:bg-white/18 text-xs font-medium cursor-pointer"
            >
              {t.torrents.resumeAll}
            </button>
            <button
              onClick={() => void controlSelected(0, "stop-all")}
              className="px-3.5 py-1.5 rounded-full bg-white/8 hover:bg-white/18 text-xs font-medium cursor-pointer"
            >
              {t.torrents.pauseAll}
            </button>
          </div>
        )}
      </div>

      {/* Main Content */}
      <div className="flex-1 overflow-y-auto no-scrollbar space-y-3 pr-1">
        {!transmission.connected ? (
          <div className="h-full ps5-glass rounded-3xl p-10 flex flex-col items-center justify-center text-center gap-4">
            <Download className="w-14 h-14 text-sky-400/75" />
            <h3 className="text-2xl font-semibold text-white">
              {t.torrents.daemonOfflineTitle}
            </h3>
            <p className="text-sm text-white/65 max-w-xl leading-relaxed">
              {t.torrents.daemonOfflineDesc}
            </p>
            <div className="flex items-center gap-3 mt-2">
              <button
                onClick={() => void handleStartDaemon()}
                className="h-12 px-7 rounded-full bg-white text-slate-950 font-semibold text-sm flex items-center gap-2 cursor-pointer"
              >
                <RefreshCw className="w-4 h-4" />
                {t.torrents.startDaemon}
              </button>
              <button
                onClick={() => setActiveScreen("settings")}
                className="h-12 px-6 rounded-full bg-white/12 hover:bg-white/22 text-white text-sm font-medium cursor-pointer"
              >
                {t.common.settings}
              </button>
            </div>
          </div>
        ) : filtered.length === 0 ? (
          <div className="h-full ps5-glass rounded-3xl p-10 flex flex-col items-center justify-center text-center gap-3">
            <Download className="w-14 h-14 text-white/25" />
            <h3 className="text-xl font-semibold text-white">{t.torrents.emptyTitle}</h3>
            <p className="text-sm text-white/60 max-w-lg">{t.torrents.emptySubtitle}</p>
          </div>
        ) : (
          filtered.map((item, idx) => {
            const focused = idx === clampedIdx;
            const pct = Math.round(item.percentDone * 1000) / 10;
            const isComplete = item.percentDone >= 0.9999;
            const isPaused = item.status === 0;

            return (
              <div
                key={item.id}
                onMouseEnter={() => setSelectedIdx(idx)}
                onClick={() => {
                  ps5Audio.playSelect();
                  setActionIdx(0);
                  setActionMenuTorrent(item);
                }}
                className={`rounded-3xl p-5 transition cursor-pointer ${
                  focused
                    ? "ps5-glass ps5-focus-ring"
                    : "ps5-glass opacity-85 hover:opacity-100"
                }`}
              >
                <div className="flex items-center justify-between gap-6">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2.5">
                      {isComplete ? (
                        <CheckCircle2 className="w-5 h-5 text-emerald-400 shrink-0" />
                      ) : isPaused ? (
                        <Pause className="w-4 h-4 text-amber-300 shrink-0" />
                      ) : (
                        <Download className="w-4 h-4 text-sky-400 shrink-0 animate-pulse" />
                      )}
                      <h3 className="text-base font-semibold text-white truncate">
                        {item.name}
                      </h3>
                    </div>

                    {/* Progress Bar */}
                    <div className="mt-3 h-2 w-full rounded-full bg-white/10 overflow-hidden">
                      <div
                        className={`h-full rounded-full transition-all duration-500 ${
                          isComplete
                            ? "bg-gradient-to-r from-emerald-400 to-teal-300"
                            : isPaused
                              ? "bg-amber-400/70"
                              : "bg-gradient-to-r from-sky-500 via-sky-300 to-cyan-200"
                        }`}
                        style={{ width: `${Math.min(100, pct)}%` }}
                      />
                    </div>

                    <div className="mt-2.5 flex flex-wrap items-center gap-x-5 gap-y-1 text-xs text-white/65 tabular-nums">
                      <span className="font-semibold text-white">{pct.toFixed(1)}%</span>
                      <span>
                        {formatBytes(item.downloadedEver)} / {formatBytes(item.totalSize)}
                      </span>
                      <span>{t.torrents.status[item.status] ?? t.common.unknown}</span>
                      <span>
                        ↓ {formatSpeed(item.rateDownload)} • ↑ {formatSpeed(item.rateUpload)}
                      </span>
                      <span>
                        {t.torrents.eta}: {formatEta(item.eta)}
                      </span>
                      <span>
                        {t.torrents.peers}: {item.peersConnected}
                      </span>
                      <span>
                        {t.torrents.ratio}: {item.uploadRatio.toFixed(2)}
                      </span>
                    </div>

                    {item.errorString && (
                      <p className="mt-1.5 text-xs text-rose-400">{item.errorString}</p>
                    )}
                  </div>

                  <div className="flex items-center gap-2 shrink-0">
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        ps5Audio.playSelect();
                        void controlSelected(item.id, isPaused ? "start" : "stop");
                      }}
                      className="w-11 h-11 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                    >
                      {isPaused ? <Play className="w-4 h-4 fill-current" /> : <Pause className="w-4 h-4" />}
                    </button>
                  </div>
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* Torrent Options Drawer */}
      <AnimatePresence>
        {actionMenuTorrent && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setActionMenuTorrent(null)}
            className="fixed inset-0 z-[115] bg-black/55 backdrop-blur-md flex justify-end"
          >
            <motion.div
              initial={{ x: 420 }}
              animate={{ x: 0 }}
              exit={{ x: 420 }}
              onClick={(e) => e.stopPropagation()}
              className="w-[420px] h-full ps5-glass border-l border-white/15 p-8 flex flex-col"
            >
              <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold">
                {t.torrents.title}
              </p>
              <h2 className="text-xl font-semibold text-white mt-1 line-clamp-2 mb-6">
                {actionMenuTorrent.name}
              </h2>

              <div className="space-y-2 mb-6">
                {torrentActions.map((act, idx) => {
                  const Icon = act.icon;
                  const focused = idx === actionIdx;
                  return (
                    <button
                      key={act.id}
                      onMouseEnter={() => setActionIdx(idx)}
                      onClick={() => {
                        ps5Audio.playSelect();
                        act.run();
                        setActionMenuTorrent(null);
                      }}
                      className={`w-full px-4 py-3 rounded-2xl flex items-center gap-3 text-sm transition cursor-pointer ${
                        focused
                          ? act.danger
                            ? "bg-rose-500 text-white ps5-focus-ring"
                            : "bg-white text-slate-950 font-semibold ps5-focus-ring"
                          : act.danger
                            ? "bg-rose-500/12 text-rose-300 hover:bg-rose-500/22"
                            : "bg-white/8 text-white/85 hover:bg-white/15"
                      }`}
                    >
                      <Icon className="w-4 h-4 shrink-0" />
                      <span>{act.label}</span>
                    </button>
                  );
                })}
              </div>

              {actionMenuTorrent.files.length > 0 && (
                <div className="flex-1 overflow-y-auto no-scrollbar border-t border-white/10 pt-4">
                  <p className="text-xs uppercase tracking-widest text-white/50 mb-2">
                    {t.torrents.files} ({actionMenuTorrent.files.length})
                  </p>
                  <div className="space-y-1.5">
                    {actionMenuTorrent.files.slice(0, 30).map((f) => (
                      <div key={f.name} className="text-xs text-white/75 flex justify-between gap-2">
                        <span className="truncate">{f.name}</span>
                        <span className="text-white/45 shrink-0 tabular-nums">
                          {formatBytes(f.length)}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      <BottomHintBar
        hints={[
          { button: "cross", label: "Play / Pause" },
          { button: "options", label: t.hints.options },
          { button: "triangle", label: t.hints.addMagnet },
          { button: "square", label: t.hints.addFile },
          { button: "circle", label: t.hints.back },
        ]}
      />
    </motion.div>
  );
};
