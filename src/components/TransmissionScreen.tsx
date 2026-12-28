import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Disc3,
  Download,
  FilePlus2,
  FolderOpen,
  Gamepad2,
  Gauge,
  HardDrive,
  Link2,
  Lock,
  MoreHorizontal,
  Pause,
  Play,
  Power,
  RefreshCw,
  Settings,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import {
  formatHoldSeconds,
  formatMouseModeCombo,
  useConsoleInput,
} from "../input/controllerEngine";
import {
  activateSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
} from "../input/spatialNav";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { IsoMountInfo, TorrentItem } from "../types";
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

function joinTorrentPath(baseDir: string, relFile: string): string {
  const cleanBase = baseDir.replace(/[\\/]+$/, "");
  const cleanRel = relFile.replace(/^[\\/]+/, "");
  const sep = cleanBase.includes("\\") ? "\\" : "/";
  const normalizedRel = sep === "\\" ? cleanRel.replace(/\//g, "\\") : cleanRel.replace(/\\/g, "/");
  return cleanBase ? `${cleanBase}${sep}${normalizedRel}` : normalizedRel;
}

function isTorrentFullyDownloaded(item: TorrentItem): boolean {
  if (item.percentDone < 0.9999) return false;
  if (item.totalSize > 0 && item.downloadedEver < item.totalSize) return false;
  return true;
}

function findIsoPathForTorrent(item: TorrentItem): string | null {
  const isoFile = item.files.find((f) => f.name.toLowerCase().endsWith(".iso"));
  if (!isoFile) return null;
  return joinTorrentPath(item.downloadDir, isoFile.name);
}

type RowActionId = "iso" | "play_pause" | "move_up" | "move_down" | "options";

function getRowActions(item: TorrentItem, idx: number, total: number): RowActionId[] {
  const actions: RowActionId[] = [];
  const isoPath = findIsoPathForTorrent(item);
  if (isoPath && isTorrentFullyDownloaded(item)) {
    actions.push("iso");
  }
  actions.push("play_pause");
  if (idx > 0) actions.push("move_up");
  if (idx < total - 1) actions.push("move_down");
  actions.push("options");
  return actions;
}

export const TransmissionScreen: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const applyTorrentSettings = usePrimeStore((s) => s.applyTorrentSettings);
  const moveTorrentQueue = usePrimeStore((s) => s.moveTorrentQueue);
  const transmission = usePrimeStore((s) => s.transmission);
  const pollTransmission = usePrimeStore((s) => s.pollTransmission);
  const requestTorrentImport = usePrimeStore((s) => s.requestTorrentImport);
  const pendingTorrentImport = usePrimeStore((s) => s.pendingTorrentImport);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const openSettingsCategory = usePrimeStore((s) => s.openSettingsCategory);
  const openPowerMenu = usePrimeStore((s) => s.openPowerMenu);
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const openAddGameModal = usePrimeStore((s) => s.openAddGameModal);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const addGameModalOpen = usePrimeStore((s) => s.addGameModalOpen);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);

  const t = getTranslations(settings.language);
  const [focusZone, setFocusZone] = useState<"header" | "subbar" | "list" | "row_actions" | "offline">("list");
  const [headerIdx, setHeaderIdx] = useState(1);
  const [subbarIdx, setSubbarIdx] = useState(1);
  const [offlineIdx, setOfflineIdx] = useState(0);
  const [rowActionIdx, setRowActionIdx] = useState(0);
  const [tabIdx, setTabIdx] = useState(0);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [actionMenuTorrent, setActionMenuTorrent] = useState<TorrentItem | null>(null);
  const [actionIdx, setActionIdx] = useState(0);
  // Legal & Ethical Notice Modal displayed whenever PrimeTorrent is opened
  const [legalNoticeOpen, setLegalNoticeOpen] = useState(true);
  const [legalBtnIdx, setLegalBtnIdx] = useState(0); // 0 = Acknowledge & Continue, 1 = Back to Home
  const rowRefs = useRef<Array<HTMLDivElement | null>>([]);
  const lastMouse = useRef({ x: -1, y: -1 });
  const lastScrollTs = useRef(0);

  useEffect(() => {
    const el = rowRefs.current[selectedIdx];
    if (!el) return;
    const now = performance.now();
    const rapid = now - lastScrollTs.current < 260;
    lastScrollTs.current = now;
    el.scrollIntoView({ behavior: rapid ? "auto" : "smooth", block: "nearest" });
  }, [selectedIdx, tabIdx]);

  // ISO Mount & Installer Modal State
  const [isoModalOpen, setIsoModalOpen] = useState(false);
  const [isoMounting, setIsoMounting] = useState(false);
  const [isoMountInfo, setIsoMountInfo] = useState<IsoMountInfo | null>(null);
  const [isoError, setIsoError] = useState<string | null>(null);
  const [installerLaunched, setInstallerLaunched] = useState(false);
  const isoModalRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (isoModalOpen && !isoMounting) {
      window.setTimeout(() => focusFirstIn(isoModalRef.current), 60);
    }
  }, [isoModalOpen, isoMounting, isoMountInfo]);

  // Fast 1.5s polling while PrimeTorrent screen is visible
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

  // Automatically keep focus on an interactive bar when the torrent list is empty
  // (never kick the user out of "header", "subbar", or "offline" while navigating them!).
  useEffect(() => {
    if (!transmission.connected) {
      if (focusZone === "list" || focusZone === "row_actions") {
        setFocusZone("offline");
      }
      return;
    }
    if (focusZone === "offline") {
      setFocusZone(filtered.length > 0 ? "list" : "header");
      return;
    }
    if (filtered.length === 0 && (focusZone === "list" || focusZone === "row_actions")) {
      setFocusZone(transmission.torrents.length > 0 ? "subbar" : "header");
    }
  }, [transmission.connected, transmission.torrents.length, filtered.length, focusZone]);

  // Clamp rowActionIdx safely when the selected row or its available actions change
  const selectedRowActions = useMemo(
    () => (selectedTorrent ? getRowActions(selectedTorrent, clampedIdx, filtered.length) : []),
    [selectedTorrent, clampedIdx, filtered.length],
  );
  const clampedRowActionIdx = Math.max(
    0,
    Math.min(rowActionIdx, Math.max(0, selectedRowActions.length - 1)),
  );

  // Deterministic items for Row 1 (Top Header Bar) & Row 2 (Folder + Filter Tabs + Resume/Pause All)
  const HEADER_ITEMS = [
    "back",
    "turtle",
    "mount_iso",
    "add_magnet",
    "add_file",
    "settings",
    "power",
  ] as const;

  const subbarItems = useMemo(() => {
    const items: Array<
      "folder" | "tab_all" | "tab_downloading" | "tab_seeding" | "tab_paused" | "resume_all" | "pause_all"
    > = ["folder", "tab_all", "tab_downloading", "tab_seeding", "tab_paused"];
    if (transmission.connected && transmission.torrents.length > 0) {
      items.push("resume_all", "pause_all");
    }
    return items;
  }, [transmission.connected, transmission.torrents.length]);

  const clampedHeaderIdx = Math.max(0, Math.min(headerIdx, HEADER_ITEMS.length - 1));
  const clampedSubbarIdx = Math.max(0, Math.min(subbarIdx, subbarItems.length - 1));

  const handleMountIsoPath = useCallback(
    async (isoPath: string) => {
      ps5Audio.playSelect();
      setIsoModalOpen(true);
      setIsoMounting(true);
      setIsoMountInfo(null);
      setIsoError(null);
      setInstallerLaunched(false);

      if (!isTauriRuntime()) {
        setIsoMounting(false);
        setIsoError("Native ISO mounting is available in the desktop runtime.");
        return;
      }

      try {
        const info = await api.mountIso(isoPath);
        setIsoMountInfo(info);
        pushToast({
          title: t.toasts.isoMounted,
          subtitle: info.mountPath,
          kind: "success",
        });
      } catch (e) {
        setIsoError(String(e));
        pushToast({
          title: t.torrents.iso.title,
          subtitle: String(e),
          kind: "warning",
        });
      } finally {
        setIsoMounting(false);
      }
    },
    [pushToast, t],
  );

  const handlePickStandaloneIso = useCallback(() => {
    ps5Audio.playSelect();
    openFileBrowser({
      title: t.torrents.mountIsoFile,
      mode: "file",
      extensionFilter: "iso",
      initialPath: transmission.downloadDir || settings.transmission.downloadDir || undefined,
      onSelect: (isoPath) => {
        void handleMountIsoPath(isoPath);
      },
    });
  }, [openFileBrowser, t.torrents.mountIsoFile, transmission.downloadDir, settings.transmission.downloadDir, handleMountIsoPath]);

  const handleLaunchInstaller = useCallback(
    async (installerPath: string) => {
      if (!isoMountInfo || !isTauriRuntime()) return;
      ps5Audio.playLaunch();
      try {
        await api.launchIsoInstaller(installerPath, isoMountInfo.isoPath);
        setInstallerLaunched(true);
      } catch (e) {
        pushToast({
          title: t.torrents.iso.runInstaller,
          subtitle: String(e),
          kind: "warning",
        });
      }
    },
    [isoMountInfo, pushToast, t.torrents.iso.runInstaller],
  );

  const handleUnmountIso = useCallback(async () => {
    if (!isoMountInfo || !isTauriRuntime()) return;
    ps5Audio.playBack();
    try {
      await api.unmountIso(isoMountInfo.isoPath);
      pushToast({
        title: t.toasts.isoUnmounted,
        subtitle: isoMountInfo.mountPath,
        kind: "info",
      });
      setIsoMountInfo(null);
      setIsoModalOpen(false);
    } catch (e) {
      pushToast({
        title: t.torrents.iso.unmount,
        subtitle: String(e),
        kind: "warning",
      });
    }
  }, [isoMountInfo, pushToast, t]);

  const handleAddMagnet = useCallback(() => {
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title: t.torrents.addMagnet,
      initialValue: "",
      placeholder: "magnet:?xt=urn:btih:...",
      mode: "magnet",
      onSubmit: (magnet) => {
        if (magnet.trim()) {
          requestTorrentImport({
            kind: "magnet",
            value: magnet.trim(),
            label: magnet.trim().slice(0, 80),
          });
        }
      },
    });
  }, [openVirtualKeyboard, t.torrents.addMagnet, requestTorrentImport]);

  const handleAddFile = useCallback(() => {
    ps5Audio.playSelect();
    openFileBrowser({
      title: t.torrents.addFile,
      mode: "file",
      extensionFilter: "torrent",
      onSelect: (path) => {
        requestTorrentImport({
          kind: "file",
          value: path,
          label: path.split(/[\\/]/).pop() || path,
        });
      },
    });
  }, [openFileBrowser, t.torrents.addFile, requestTorrentImport]);

  const handleToggleTurtleMode = useCallback(() => {
    ps5Audio.playSelect();
    const nextAlt = !transmission.altSpeedEnabled;
    if (isTauriRuntime()) {
      void api
        .transmissionSetOptions(nextAlt)
        .then(() => pollTransmission())
        .catch(() => {});
    }
  }, [transmission.altSpeedEnabled, pollTransmission]);

  const handleChangeDownloadFolder = useCallback(() => {
    ps5Audio.playSelect();
    openFileBrowser({
      title: t.torrents.changeFolder,
      mode: "folder",
      onSelect: async (dir) => {
        const nextDirs = Array.from(
          new Set(
            [
              dir,
              ...(settings.transmission.downloadDirs ?? []),
              settings.transmission.downloadDir,
            ].filter(Boolean),
          ),
        );
        await updateSettings({
          transmission: { ...settings.transmission, downloadDir: dir, downloadDirs: nextDirs },
        });
        await applyTorrentSettings();
      },
    });
  }, [openFileBrowser, t.torrents.changeFolder, settings.transmission, updateSettings, applyTorrentSettings]);

  const handleStartDaemon = useCallback(async () => {
    if (!isTauriRuntime()) return;
    ps5Audio.playSelect();
    try {
      await api.transmissionStartDaemon();
      window.setTimeout(() => void pollTransmission(), 1000);
    } catch (e) {
      pushToast({ title: "PrimeTorrent", subtitle: String(e), kind: "warning" });
    }
  }, [pollTransmission, pushToast]);

  const controlSelected = useCallback(
    async (id: number, action: string, deleteData = false) => {
      if (!isTauriRuntime()) return;
      try {
        await api.transmissionControl(id, action, deleteData);
        if (action === "remove") {
          setActionMenuTorrent(null);
          if (isoMountInfo) {
            setIsoMountInfo(null);
            setIsoModalOpen(false);
          }
          pushToast({
            title: "PrimeTorrent",
            subtitle: deleteData
              ? settings.language === "hu"
                ? "Torrent és fájlok törölve (ISO leválasztva)."
                : "Torrent and local files deleted (ISO unmounted)."
              : settings.language === "hu"
                ? "Torrent eltávolítva a listából."
                : "Torrent removed from list.",
            kind: "success",
          });
        }
        void pollTransmission();
      } catch (e) {
        pushToast({ title: "PrimeTorrent", subtitle: String(e), kind: "warning" });
      }
    },
    [pollTransmission, pushToast, isoMountInfo, settings.language],
  );

  const torrentActions = useMemo(() => {
    if (!actionMenuTorrent) return [];
    const isPaused = actionMenuTorrent.status === 0;
    const isoPath = findIsoPathForTorrent(actionMenuTorrent);
    const isoReady = Boolean(isoPath && isTorrentFullyDownloaded(actionMenuTorrent));

    const actions = [
      {
        id: "toggle",
        label: isPaused ? t.torrents.actions.resume : t.torrents.actions.pause,
        icon: isPaused ? Play : Pause,
        danger: false,
        disabled: false,
        run: () => void controlSelected(actionMenuTorrent.id, isPaused ? "start" : "stop"),
      },
      ...(isoPath
        ? [
            {
              id: "mount-iso",
              label: isoReady
                ? t.torrents.actions.mountIso
                : settings.language === "hu"
                  ? `${t.torrents.actions.mountIso} (${(actionMenuTorrent.percentDone * 100).toFixed(1)}% — csak 100%-nál)`
                  : `${t.torrents.actions.mountIso} (${(actionMenuTorrent.percentDone * 100).toFixed(1)}% — requires 100%)`,
              icon: isoReady ? Disc3 : Lock,
              danger: false,
              disabled: !isoReady,
              run: () => {
                if (!isoReady) {
                  ps5Audio.playError();
                  pushToast({
                    title: t.torrents.iso.title,
                    subtitle:
                      settings.language === "hu"
                        ? "Az ISO csak 100%-os letöltés után mountolható."
                        : "ISO can only be mounted once the torrent reaches 100%.",
                    kind: "warning",
                  });
                  return;
                }
                void handleMountIsoPath(isoPath);
              },
            },
          ]
        : []),
      {
        id: "move-up",
        label: t.torrents.actions.moveUp,
        icon: ChevronUp,
        danger: false,
        disabled: false,
        run: () => void moveTorrentQueue(actionMenuTorrent.hashString, "up"),
      },
      {
        id: "move-down",
        label: t.torrents.actions.moveDown,
        icon: ChevronDown,
        danger: false,
        disabled: false,
        run: () => void moveTorrentQueue(actionMenuTorrent.hashString, "down"),
      },
      {
        id: "verify",
        label: t.torrents.actions.verify,
        icon: ShieldCheck,
        danger: false,
        disabled: false,
        run: () => void controlSelected(actionMenuTorrent.id, "verify"),
      },
      {
        id: "folder",
        label: t.torrents.actions.openFolder,
        icon: FolderOpen,
        danger: false,
        disabled: false,
        run: () => {
          if (isTauriRuntime() && actionMenuTorrent.downloadDir) {
            void api.revealPath(actionMenuTorrent.downloadDir);
          }
        },
      },
      {
        id: "remove-keep",
        label: t.torrents.actions.removeKeep,
        icon: Trash2,
        danger: true,
        disabled: false,
        run: () => void controlSelected(actionMenuTorrent.id, "remove", false),
      },
      {
        id: "remove-delete",
        label: t.torrents.actions.removeDelete,
        icon: Trash2,
        danger: true,
        disabled: false,
        run: () => void controlSelected(actionMenuTorrent.id, "remove", true),
      },
    ];
    return actions;
  }, [actionMenuTorrent, t, settings.language, controlSelected, handleMountIsoPath, moveTorrentQueue, pushToast]);

  const isActive =
    activeScreen === "torrents" &&
    !controlCenterOpen &&
    !addGameModalOpen &&
    !pendingTorrentImport &&
    !virtualKeyboard &&
    !fileBrowser;

  useConsoleInput(
    10,
    isActive,
    useCallback(
      (action) => {
        if (legalNoticeOpen) {
          if (action === "circle") {
            ps5Audio.playBack();
            setActiveScreen("home");
            return true;
          }
          if (action === "left" || action === "up") {
            ps5Audio.playMove();
            setLegalBtnIdx(0);
            return true;
          }
          if (action === "right" || action === "down") {
            ps5Audio.playMove();
            setLegalBtnIdx(1);
            return true;
          }
          if (action === "cross") {
            if (legalBtnIdx === 0) {
              ps5Audio.playSelect();
              setLegalNoticeOpen(false);
            } else {
              ps5Audio.playBack();
              setActiveScreen("home");
            }
            return true;
          }
          return true;
        }

        if (isoModalOpen) {
          if (action === "circle") {
            ps5Audio.playBack();
            setIsoModalOpen(false);
          } else if (action === "up" || action === "down" || action === "left" || action === "right") {
            moveSpatialFocus(isoModalRef.current, action);
          } else if (action === "cross") {
            activateSpatialFocus(isoModalRef.current);
          }
          return true;
        }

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
          if (focusZone === "row_actions") {
            setFocusZone("list");
          } else {
            setActiveScreen("home");
          }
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
          const nextTab = (tabIdx - 1 + TABS.length) % TABS.length;
          setTabIdx(nextTab);
          setSelectedIdx(0);
          if (focusZone === "subbar") {
            setSubbarIdx(1 + nextTab);
          } else {
            setFocusZone("list");
          }
          return true;
        }
        if (action === "r1") {
          ps5Audio.playTab();
          const nextTab = (tabIdx + 1) % TABS.length;
          setTabIdx(nextTab);
          setSelectedIdx(0);
          if (focusZone === "subbar") {
            setSubbarIdx(1 + nextTab);
          } else {
            setFocusZone("list");
          }
          return true;
        }

        // 100% Deterministic D-Pad Top Header Bar Navigation (Back, Turtle Mode, Mount ISO, Add Magnet, Add .torrent, Settings, Power)
        // Works regardless of UI scale or flex-wrap onto 2 rows!
        if (focusZone === "header") {
          if (action === "left") {
            if (clampedHeaderIdx > 0) {
              ps5Audio.playMove();
              setHeaderIdx(clampedHeaderIdx - 1);
            }
          } else if (action === "right") {
            if (clampedHeaderIdx < HEADER_ITEMS.length - 1) {
              ps5Audio.playMove();
              setHeaderIdx(clampedHeaderIdx + 1);
            }
          } else if (action === "down") {
            ps5Audio.playMove();
            setFocusZone("subbar");
          } else if (action === "create") {
            if (filtered.length > 0) {
              ps5Audio.playMove();
              setFocusZone("list");
            }
          } else if (action === "cross") {
            const item = HEADER_ITEMS[clampedHeaderIdx];
            if (item === "back") {
              ps5Audio.playBack();
              setActiveScreen("home");
            } else if (item === "turtle") {
              handleToggleTurtleMode();
            } else if (item === "mount_iso") {
              handlePickStandaloneIso();
            } else if (item === "add_magnet") {
              handleAddMagnet();
            } else if (item === "add_file") {
              handleAddFile();
            } else if (item === "settings") {
              ps5Audio.playSelect();
              openSettingsCategory("transmission");
            } else if (item === "power") {
              openPowerMenu();
            }
          }
          return true;
        }

        // Row 2: Download Folder + Filter Tabs (All/Downloading/Seeding/Paused) + Resume/Pause All
        if (focusZone === "subbar") {
          if (action === "left") {
            if (clampedSubbarIdx > 0) {
              ps5Audio.playMove();
              setSubbarIdx(clampedSubbarIdx - 1);
            }
          } else if (action === "right") {
            if (clampedSubbarIdx < subbarItems.length - 1) {
              ps5Audio.playMove();
              setSubbarIdx(clampedSubbarIdx + 1);
            }
          } else if (action === "up" || action === "create") {
            ps5Audio.playMove();
            setFocusZone("header");
          } else if (action === "down") {
            if (!transmission.connected) {
              ps5Audio.playMove();
              setFocusZone("offline");
            } else if (filtered.length > 0) {
              ps5Audio.playMove();
              setFocusZone("list");
            }
          } else if (action === "cross") {
            const item = subbarItems[clampedSubbarIdx];
            if (item === "folder") {
              handleChangeDownloadFolder();
            } else if (item === "tab_all") {
              ps5Audio.playTab();
              setTabIdx(0);
              setSelectedIdx(0);
            } else if (item === "tab_downloading") {
              ps5Audio.playTab();
              setTabIdx(1);
              setSelectedIdx(0);
            } else if (item === "tab_seeding") {
              ps5Audio.playTab();
              setTabIdx(2);
              setSelectedIdx(0);
            } else if (item === "tab_paused") {
              ps5Audio.playTab();
              setTabIdx(3);
              setSelectedIdx(0);
            } else if (item === "resume_all") {
              ps5Audio.playSelect();
              void controlSelected(0, "start-all");
            } else if (item === "pause_all") {
              ps5Audio.playSelect();
              void controlSelected(0, "stop-all");
            }
          }
          return true;
        }

        // Offline Daemon Recovery Buttons (Start Daemon / Settings)
        if (focusZone === "offline") {
          if (action === "left") {
            if (offlineIdx > 0) {
              ps5Audio.playMove();
              setOfflineIdx(0);
            }
          } else if (action === "right") {
            if (offlineIdx < 1) {
              ps5Audio.playMove();
              setOfflineIdx(1);
            }
          } else if (action === "up" || action === "create") {
            ps5Audio.playMove();
            setFocusZone("subbar");
          } else if (action === "cross") {
            if (offlineIdx === 0) {
              void handleStartDaemon();
            } else {
              ps5Audio.playSelect();
              openSettingsCategory("transmission");
            }
          }
          return true;
        }

        // Right-side Row Action Controls (ISO Mount / Play-Pause / Queue Up-Down / Options!)
        if (focusZone === "row_actions" && selectedTorrent) {
          if (action === "left") {
            ps5Audio.playMove();
            if (clampedRowActionIdx === 0) {
              setFocusZone("list");
            } else {
              setRowActionIdx(clampedRowActionIdx - 1);
            }
            return true;
          }
          if (action === "right") {
            if (clampedRowActionIdx < selectedRowActions.length - 1) {
              ps5Audio.playMove();
              setRowActionIdx(clampedRowActionIdx + 1);
            }
            return true;
          }
          if (action === "up") {
            ps5Audio.playMove();
            if (clampedIdx === 0) {
              setFocusZone("subbar");
            } else {
              setSelectedIdx((i) => Math.max(0, i - 1));
              setFocusZone("list");
            }
            return true;
          }
          if (action === "down") {
            ps5Audio.playMove();
            setSelectedIdx((i) => Math.min(Math.max(0, filtered.length - 1), i + 1));
            setFocusZone("list");
            return true;
          }
          if (action === "create") {
            ps5Audio.playMove();
            setFocusZone("header");
            return true;
          }
          if (action === "options") {
            ps5Audio.playSelect();
            setActionIdx(0);
            setActionMenuTorrent(selectedTorrent);
            return true;
          }
          if (action === "cross") {
            const actId = selectedRowActions[clampedRowActionIdx];
            if (actId === "iso") {
              const isoPath = findIsoPathForTorrent(selectedTorrent);
              if (isoPath && isTorrentFullyDownloaded(selectedTorrent)) {
                void handleMountIsoPath(isoPath);
              }
            } else if (actId === "play_pause") {
              ps5Audio.playSelect();
              void controlSelected(
                selectedTorrent.id,
                selectedTorrent.status === 0 ? "start" : "stop",
              );
            } else if (actId === "move_up") {
              ps5Audio.playMove();
              void moveTorrentQueue(selectedTorrent.hashString, "up");
            } else if (actId === "move_down") {
              ps5Audio.playMove();
              void moveTorrentQueue(selectedTorrent.hashString, "down");
            } else if (actId === "options") {
              ps5Audio.playSelect();
              setActionIdx(0);
              setActionMenuTorrent(selectedTorrent);
            }
            return true;
          }
          return true;
        }

        if (action === "create") {
          // Instant shortcut from anywhere in the list straight up to the Top Header Bar!
          ps5Audio.playMove();
          setFocusZone("header");
          return true;
        }

        if (action === "right" && selectedTorrent && selectedRowActions.length > 0) {
          // Pressing Right from any selected torrent jumps STRAIGHT onto its right-side buttons
          // (focusing ISO Mount first whenever a 100% completed ISO is ready!)
          ps5Audio.playMove();
          setRowActionIdx(0);
          setFocusZone("row_actions");
          return true;
        }

        if (action === "up") {
          ps5Audio.playMove();
          if (clampedIdx === 0) {
            // Pressing Up from the top torrent climbs cleanly into Row 2 (subbar) -> Row 1 (header)!
            setFocusZone("subbar");
          } else {
            setSelectedIdx((i) => Math.max(0, i - 1));
          }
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
        legalNoticeOpen,
        legalBtnIdx,
        focusZone,
        tabIdx,
        clampedHeaderIdx,
        clampedSubbarIdx,
        subbarItems,
        offlineIdx,
        transmission.connected,
        clampedIdx,
        clampedRowActionIdx,
        selectedRowActions,
        isoModalOpen,
        actionMenuTorrent,
        torrentActions,
        actionIdx,
        filtered.length,
        selectedTorrent,
        setActiveScreen,
        openSettingsCategory,
        openPowerMenu,
        handleToggleTurtleMode,
        handlePickStandaloneIso,
        handleAddMagnet,
        handleAddFile,
        handleChangeDownloadFolder,
        handleStartDaemon,
        handleMountIsoPath,
        moveTorrentQueue,
        controlSelected,
      ],
    ),
  );

  return (
    <motion.div
      initial={{ opacity: 0, y: 12 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 10 }}
      transition={{ duration: 0.22 }}
      className="relative z-20 flex flex-col h-full w-full overflow-hidden px-4 xl:px-7 pt-2.5 pb-11"
    >
      {/* Compact Single-Screen Header Bar (100% D-Pad Navigable: Up -> Row 2 -> Row 1!) */}
      <div
        className={`flex items-center justify-between gap-2 flex-wrap mb-2 px-2.5 py-1.5 rounded-2xl transition shrink-0 ${
          focusZone === "header"
            ? "bg-white/[0.08] border border-sky-400/60 shadow-[0_0_24px_rgba(56,189,248,0.22)]"
            : "border border-transparent"
        }`}
      >
        <div className="flex items-center gap-3 min-w-0">
          <button
            onMouseEnter={() => setHeaderIdx(0)}
            onClick={() => {
              ps5Audio.playBack();
              setActiveScreen("home");
            }}
            className={`w-9 h-9 rounded-full flex items-center justify-center transition cursor-pointer shrink-0 ${
              focusZone === "header" && clampedHeaderIdx === 0
                ? "bg-white text-slate-950 ring-2 ring-sky-300 shadow-[0_0_22px_rgba(255,255,255,0.6)] scale-110"
                : "bg-white/10 hover:bg-white/20 text-white"
            }`}
          >
            <ArrowLeft className="w-4 h-4" />
          </button>
          <div className="min-w-0 flex items-center gap-2.5 flex-wrap">
            <h1 className="text-xl xl:text-2xl font-semibold tracking-tight text-white">
              {t.torrents.title}
            </h1>
            <span
              className={`px-2 py-0.5 rounded-full text-[10px] font-semibold border ${
                transmission.connected
                  ? "bg-emerald-500/20 text-emerald-300 border-emerald-400/35"
                  : "bg-amber-500/20 text-amber-200 border-amber-400/35"
              }`}
            >
              {transmission.connected ? t.media.connected : t.media.offline}
            </span>
            <span className="hidden xl:inline-flex px-2 py-0.5 rounded-full text-[10px] font-mono bg-white/8 text-white/70 border border-white/12">
              Port {transmission.listenPort || settings.transmission.listenPort} •{" "}
              {transmission.peerLimit || settings.transmission.peerLimit} peers • Max{" "}
              {(transmission.maxActiveTorrents ?? settings.transmission.maxActiveTorrents) === 0
                ? "∞"
                : transmission.maxActiveTorrents || settings.transmission.maxActiveTorrents}
            </span>
          </div>
        </div>

        <div className="flex items-center gap-2 flex-wrap shrink-0">
          <button
            onMouseEnter={() => setHeaderIdx(1)}
            onClick={handleToggleTurtleMode}
            className={`h-9 px-3 rounded-full text-xs font-semibold flex items-center gap-1.5 border transition cursor-pointer ${
              focusZone === "header" && clampedHeaderIdx === 1
                ? "bg-white text-slate-950 border-white ring-2 ring-sky-300 shadow-[0_0_22px_rgba(255,255,255,0.6)] scale-105"
                : transmission.altSpeedEnabled
                  ? "bg-amber-400/25 border-amber-400/50 text-amber-200"
                  : "bg-white/8 border-white/15 text-white/80 hover:bg-white/15"
            }`}
          >
            <Gauge className="w-3.5 h-3.5" />
            <span>{t.torrents.turtleMode}</span>
          </button>

          <button
            onMouseEnter={() => setHeaderIdx(2)}
            onClick={handlePickStandaloneIso}
            className={`h-9 px-3 rounded-full font-semibold text-xs flex items-center gap-1.5 border transition cursor-pointer ${
              focusZone === "header" && clampedHeaderIdx === 2
                ? "bg-white text-slate-950 border-white ring-2 ring-sky-300 shadow-[0_0_22px_rgba(255,255,255,0.6)] scale-105"
                : "bg-indigo-500/25 hover:bg-indigo-500/40 border-indigo-400/40 text-indigo-100"
            }`}
          >
            <Disc3 className="w-3.5 h-3.5" />
            <span>{t.torrents.mountIsoFile}</span>
          </button>

          <button
            onMouseEnter={() => setHeaderIdx(3)}
            onClick={handleAddMagnet}
            className={`h-9 px-3.5 rounded-full font-semibold text-xs flex items-center gap-1.5 transition cursor-pointer ${
              focusZone === "header" && clampedHeaderIdx === 3
                ? "bg-sky-300 text-slate-950 ring-2 ring-white shadow-[0_0_24px_rgba(56,189,248,0.8)] scale-105"
                : "bg-white text-slate-950 hover:bg-sky-100"
            }`}
          >
            <PSButtonGlyph button="triangle" />
            <Link2 className="w-3.5 h-3.5" />
            <span>{t.torrents.addMagnet}</span>
          </button>

          <button
            onMouseEnter={() => setHeaderIdx(4)}
            onClick={handleAddFile}
            className={`h-9 px-3.5 rounded-full border font-medium text-xs flex items-center gap-1.5 transition cursor-pointer ${
              focusZone === "header" && clampedHeaderIdx === 4
                ? "bg-white text-slate-950 border-white ring-2 ring-sky-300 shadow-[0_0_22px_rgba(255,255,255,0.6)] scale-105 font-semibold"
                : "bg-white/12 hover:bg-white/22 border-white/15 text-white"
            }`}
          >
            <PSButtonGlyph button="square" />
            <FilePlus2 className="w-3.5 h-3.5" />
            <span>{t.torrents.addFile}</span>
          </button>

          <button
            onMouseEnter={() => setHeaderIdx(5)}
            onClick={() => {
              ps5Audio.playSelect();
              openSettingsCategory("transmission");
            }}
            title={t.torrents.engineSettings}
            className={`w-9 h-9 rounded-full border flex items-center justify-center transition cursor-pointer ${
              focusZone === "header" && clampedHeaderIdx === 5
                ? "bg-white text-slate-950 border-white ring-2 ring-sky-300 shadow-[0_0_22px_rgba(255,255,255,0.6)] scale-110"
                : "bg-white/10 hover:bg-white/20 border-white/15 text-white"
            }`}
          >
            <Settings className="w-4 h-4" />
          </button>

          <button
            onMouseEnter={() => setHeaderIdx(6)}
            onClick={() => openPowerMenu()}
            title={`${t.controlCenter.powerTitle} (${t.controlCenter.exitApp})`}
            className={`w-9 h-9 rounded-full border flex items-center justify-center transition cursor-pointer ${
              focusZone === "header" && clampedHeaderIdx === 6
                ? "bg-rose-500 text-white border-white ring-2 ring-white shadow-[0_0_22px_rgba(244,63,94,0.8)] scale-110"
                : "bg-white/10 hover:bg-rose-500 text-white border-white/15 hover:border-rose-400/60"
            }`}
          >
            <Power className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Unified Compact Telemetry + Filter Tabs + Download Directory Strip (Row 2 — 100% D-Pad Navigable!) */}
      <div
        className={`ps5-glass rounded-2xl px-3.5 py-2 mb-3 flex items-center justify-between gap-3 flex-wrap shrink-0 transition ${
          focusZone === "subbar"
            ? "border border-sky-400/60 shadow-[0_0_24px_rgba(56,189,248,0.22)]"
            : ""
        }`}
      >
        {/* Live Speed & Active Counters */}
        <div className="flex items-center gap-2.5 flex-wrap text-xs tabular-nums">
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-xl bg-sky-500/12 border border-sky-400/25 text-sky-300 font-semibold">
            <ArrowDown className="w-3.5 h-3.5" />
            {formatSpeed(transmission.downloadSpeed)}
          </span>
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-xl bg-emerald-500/12 border border-emerald-400/25 text-emerald-300 font-semibold">
            <ArrowUp className="w-3.5 h-3.5" />
            {formatSpeed(transmission.uploadSpeed)}
          </span>
          <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-xl bg-white/[0.06] border border-white/10 text-white/85 font-semibold">
            <Download className="w-3.5 h-3.5 text-white/60" />
            {transmission.activeCount} / {transmission.torrents.length}
          </span>
          <button
            onMouseEnter={() => setSubbarIdx(0)}
            onClick={handleChangeDownloadFolder}
            title={transmission.downloadDir || settings.transmission.downloadDir}
            className={`inline-flex items-center gap-1.5 px-2.5 py-1 rounded-xl border text-[11px] font-mono max-w-[16rem] truncate transition cursor-pointer ${
              focusZone === "subbar" && subbarItems[clampedSubbarIdx] === "folder"
                ? "bg-white text-slate-950 border-white ring-2 ring-sky-300 shadow-[0_0_18px_rgba(255,255,255,0.55)] scale-105 font-bold"
                : "bg-white/[0.06] hover:bg-white/15 border-white/10 hover:border-sky-400/45 text-white/80"
            }`}
          >
            <HardDrive
              className={`w-3.5 h-3.5 shrink-0 ${
                focusZone === "subbar" && subbarItems[clampedSubbarIdx] === "folder"
                  ? "text-sky-600"
                  : "text-sky-300"
              }`}
            />
            <span className="truncate">
              {transmission.downloadDir || settings.transmission.downloadDir}
            </span>
          </button>
        </div>

        {/* Compact Filter Tabs + Resume/Pause All */}
        <div className="flex items-center gap-2 flex-wrap">
          <div className="flex items-center gap-1.5">
            <PSButtonGlyph button="l1" />
            {TABS.map((key, idx) => {
              const subId = (`tab_${key}`) as (typeof subbarItems)[number];
              const isFocused = focusZone === "subbar" && subbarItems[clampedSubbarIdx] === subId;
              return (
                <button
                  key={key}
                  onMouseEnter={() => setSubbarIdx(1 + idx)}
                  onClick={() => {
                    ps5Audio.playTab();
                    setTabIdx(idx);
                    setSelectedIdx(0);
                  }}
                  className={`px-3 py-1 rounded-full text-xs transition cursor-pointer ${
                    isFocused
                      ? "bg-sky-300 text-slate-950 font-bold ring-2 ring-white shadow-[0_0_18px_rgba(56,189,248,0.75)] scale-105"
                      : idx === tabIdx
                        ? "bg-white text-slate-950 font-semibold"
                        : "bg-white/8 text-white/70 hover:bg-white/15 font-medium"
                  }`}
                >
                  {t.torrents.tabs[key]}
                </button>
              );
            })}
            <PSButtonGlyph button="r1" />
          </div>

          {transmission.connected && transmission.torrents.length > 0 && (
            <div className="flex items-center gap-1.5 pl-1 border-l border-white/12">
              <button
                onMouseEnter={() => setSubbarIdx(5)}
                onClick={() => void controlSelected(0, "start-all")}
                className={`px-2.5 py-1 rounded-full text-[11px] font-medium transition cursor-pointer ${
                  focusZone === "subbar" && subbarItems[clampedSubbarIdx] === "resume_all"
                    ? "bg-white text-slate-950 font-bold ring-2 ring-sky-300 shadow-[0_0_18px_rgba(255,255,255,0.6)] scale-105"
                    : "bg-white/8 hover:bg-white/18 text-white"
                }`}
              >
                {t.torrents.resumeAll}
              </button>
              <button
                onMouseEnter={() => setSubbarIdx(6)}
                onClick={() => void controlSelected(0, "stop-all")}
                className={`px-2.5 py-1 rounded-full text-[11px] font-medium transition cursor-pointer ${
                  focusZone === "subbar" && subbarItems[clampedSubbarIdx] === "pause_all"
                    ? "bg-white text-slate-950 font-bold ring-2 ring-sky-300 shadow-[0_0_18px_rgba(255,255,255,0.6)] scale-105"
                    : "bg-white/8 hover:bg-white/18 text-white"
                }`}
              >
                {t.torrents.pauseAll}
              </button>
            </div>
          )}
        </div>
      </div>

      {/* Main Scrollable High-Density Torrent List (fills remaining single viewport cleanly) */}
      <div className="flex-1 min-h-0 overflow-y-auto no-scrollbar space-y-2 px-1 py-1">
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
                onMouseEnter={() => setOfflineIdx(0)}
                onClick={() => void handleStartDaemon()}
                className={`h-12 px-7 rounded-full font-semibold text-sm flex items-center gap-2 transition cursor-pointer ${
                  focusZone === "offline" && offlineIdx === 0
                    ? "bg-white text-slate-950 ring-2 ring-sky-300 shadow-[0_0_24px_rgba(255,255,255,0.6)] scale-105"
                    : "bg-white/90 text-slate-950 hover:bg-white"
                }`}
              >
                <RefreshCw className="w-4 h-4" />
                {t.torrents.startDaemon}
              </button>
              <button
                onMouseEnter={() => setOfflineIdx(1)}
                onClick={() => openSettingsCategory("transmission")}
                className={`h-12 px-6 rounded-full text-sm font-medium transition cursor-pointer ${
                  focusZone === "offline" && offlineIdx === 1
                    ? "bg-white text-slate-950 font-semibold ring-2 ring-sky-300 shadow-[0_0_24px_rgba(255,255,255,0.6)] scale-105"
                    : "bg-white/12 hover:bg-white/22 text-white"
                }`}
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
            const isSelectedRow = idx === clampedIdx;
            const focusedRow = isSelectedRow && focusZone === "list";
            const focusedActions = isSelectedRow && focusZone === "row_actions";
            const activeActionId = focusedActions
              ? selectedRowActions[clampedRowActionIdx]
              : null;
            const pct = Math.round(item.percentDone * 1000) / 10;
            const isComplete = isTorrentFullyDownloaded(item);
            const isPaused = item.status === 0;
            const isoPath = findIsoPathForTorrent(item);

            return (
              <div
                key={item.id}
                ref={(el) => {
                  rowRefs.current[idx] = el;
                }}
                onMouseMove={(e) => {
                  if (
                    Math.abs(e.clientX - lastMouse.current.x) > 4 ||
                    Math.abs(e.clientY - lastMouse.current.y) > 4
                  ) {
                    lastMouse.current = { x: e.clientX, y: e.clientY };
                    if (selectedIdx !== idx) setSelectedIdx(idx);
                  }
                }}
                onClick={() => {
                  ps5Audio.playSelect();
                  setActionIdx(0);
                  setActionMenuTorrent(item);
                }}
                className={`rounded-2xl px-4 py-3 transition cursor-pointer ${
                  focusedRow
                    ? "ps5-glass ps5-focus-ring"
                    : focusedActions
                      ? "ps5-glass border border-sky-400/55 shadow-[0_0_20px_rgba(56,189,248,0.18)]"
                      : "ps5-glass opacity-88 hover:opacity-100"
                }`}
              >
                <div className="flex items-center justify-between gap-4">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <span className="text-[11px] font-mono text-white/40 w-5 shrink-0">
                        #{idx + 1}
                      </span>
                      {isComplete ? (
                        <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
                      ) : isPaused ? (
                        <Pause className="w-3.5 h-3.5 text-amber-300 shrink-0" />
                      ) : (
                        <Download className="w-3.5 h-3.5 text-sky-400 shrink-0 animate-pulse" />
                      )}
                      <h3 className="text-sm font-semibold text-white truncate">
                        {item.name}
                      </h3>
                      {isoPath && (
                        <span
                          className={`px-1.5 py-0.5 rounded-md border text-[10px] font-semibold shrink-0 ${
                            isComplete
                              ? "bg-indigo-500/25 border-indigo-400/35 text-indigo-200"
                              : "bg-white/8 border-white/15 text-white/55"
                          }`}
                        >
                          {isComplete ? "ISO" : `ISO ${pct.toFixed(0)}%`}
                        </span>
                      )}
                    </div>

                    {/* Slim Progress Bar */}
                    <div className="mt-2 h-1.5 w-full rounded-full bg-white/10 overflow-hidden">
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

                    <div className="mt-1.5 flex flex-wrap items-center gap-x-4 gap-y-0.5 text-[11px] text-white/65 tabular-nums">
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
                      <p className="mt-1 text-[11px] text-rose-400">{item.errorString}</p>
                    )}
                  </div>

                  {/* Compact Row Controls (100% Controller Reachable via Right D-Pad!) */}
                  <div className="flex items-center gap-1.5 shrink-0">
                    {isoPath &&
                      (isComplete ? (
                        <button
                          onClick={(e) => {
                            e.stopPropagation();
                            void handleMountIsoPath(isoPath);
                          }}
                          title={t.torrents.actions.mountIso}
                          className={`h-8 px-3 rounded-full border text-[11px] font-semibold flex items-center gap-1.5 transition cursor-pointer ${
                            activeActionId === "iso"
                              ? "bg-white text-slate-950 border-white ps5-focus-ring scale-105"
                              : "bg-indigo-500/25 hover:bg-indigo-500 border-indigo-400/45 text-indigo-100 hover:text-white"
                          }`}
                        >
                          <Disc3 className="w-3.5 h-3.5" />
                          <span>{settings.language === "hu" ? "ISO Mount" : "Mount ISO"}</span>
                        </button>
                      ) : (
                        <button
                          disabled
                          onClick={(e) => e.stopPropagation()}
                          title={
                            settings.language === "hu"
                              ? "Az ISO csak 100%-os letöltés után mountolható"
                              : "ISO can only be mounted once 100% downloaded"
                          }
                          className="h-8 px-2.5 rounded-full bg-white/[0.05] border border-white/12 text-white/40 text-[11px] font-semibold flex items-center gap-1 cursor-not-allowed"
                        >
                          <Lock className="w-3 h-3" />
                          <span>ISO {pct.toFixed(0)}%</span>
                        </button>
                      ))}

                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        ps5Audio.playSelect();
                        void controlSelected(item.id, isPaused ? "start" : "stop");
                      }}
                      title={isPaused ? t.torrents.actions.resume : t.torrents.actions.pause}
                      className={`w-9 h-9 rounded-full flex items-center justify-center transition cursor-pointer ${
                        activeActionId === "play_pause"
                          ? "bg-white text-slate-950 ps5-focus-ring scale-110"
                          : "bg-white/12 hover:bg-white hover:text-slate-950 text-white"
                      }`}
                    >
                      {isPaused ? (
                        <Play className="w-3.5 h-3.5 fill-current" />
                      ) : (
                        <Pause className="w-3.5 h-3.5" />
                      )}
                    </button>

                    <div className="flex flex-col gap-0.5">
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          ps5Audio.playMove();
                          void moveTorrentQueue(item.hashString, "up");
                        }}
                        disabled={idx === 0}
                        title={t.torrents.actions.moveUp}
                        className={`w-6 h-4 rounded-md disabled:opacity-25 flex items-center justify-center transition cursor-pointer ${
                          activeActionId === "move_up"
                            ? "bg-white text-slate-950 ps5-focus-ring scale-110"
                            : "bg-white/10 hover:bg-white hover:text-slate-950 text-white"
                        }`}
                      >
                        <ChevronUp className="w-3 h-3" />
                      </button>
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          ps5Audio.playMove();
                          void moveTorrentQueue(item.hashString, "down");
                        }}
                        disabled={idx === filtered.length - 1}
                        title={t.torrents.actions.moveDown}
                        className={`w-6 h-4 rounded-md disabled:opacity-25 flex items-center justify-center transition cursor-pointer ${
                          activeActionId === "move_down"
                            ? "bg-white text-slate-950 ps5-focus-ring scale-110"
                            : "bg-white/10 hover:bg-white hover:text-slate-950 text-white"
                        }`}
                      >
                        <ChevronDown className="w-3 h-3" />
                      </button>
                    </div>

                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        ps5Audio.playSelect();
                        setActionIdx(0);
                        setActionMenuTorrent(item);
                      }}
                      title={t.common.options}
                      className={`w-8 h-8 rounded-full flex items-center justify-center transition cursor-pointer ${
                        activeActionId === "options"
                          ? "bg-white text-slate-950 ps5-focus-ring scale-110"
                          : "bg-white/10 hover:bg-white hover:text-slate-950 text-white/85"
                      }`}
                    >
                      <MoreHorizontal className="w-4 h-4" />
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

              <div className="space-y-2 mb-6 overflow-y-auto no-scrollbar">
                {torrentActions.map((act, idx) => {
                  const Icon = act.icon;
                  const focused = idx === actionIdx;
                  return (
                    <button
                      key={act.id}
                      onMouseEnter={() => setActionIdx(idx)}
                      onClick={() => {
                        if (act.disabled) {
                          act.run();
                          return;
                        }
                        ps5Audio.playSelect();
                        act.run();
                        setActionMenuTorrent(null);
                      }}
                      className={`w-full px-4 py-3 rounded-2xl flex items-center gap-3 text-sm transition ${
                        act.disabled
                          ? "bg-white/[0.04] text-white/40 cursor-not-allowed"
                          : focused
                            ? act.danger
                              ? "bg-rose-500 text-white ps5-focus-ring cursor-pointer"
                              : "bg-white text-slate-950 font-semibold ps5-focus-ring cursor-pointer"
                            : act.danger
                              ? "bg-rose-500/12 text-rose-300 hover:bg-rose-500/22 cursor-pointer"
                              : "bg-white/8 text-white/85 hover:bg-white/15 cursor-pointer"
                      }`}
                    >
                      <Icon className="w-4 h-4 shrink-0" />
                      <span className="text-left">{act.label}</span>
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

      {/* ISO Mount & Game Installer Modal */}
      <AnimatePresence>
        {isoModalOpen && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={() => setIsoModalOpen(false)}
            className="fixed inset-0 z-[125] bg-black/75 backdrop-blur-xl flex items-center justify-center p-8"
          >
            <motion.div
              ref={isoModalRef}
              initial={{ scale: 0.92, y: 20 }}
              animate={{ scale: 1, y: 0 }}
              exit={{ scale: 0.92, y: 20 }}
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-2xl ps5-glass rounded-[32px] p-8 space-y-6 border border-indigo-400/30 shadow-[0_24px_80px_rgba(0,0,0,0.9)]"
            >
              <div className="flex items-center justify-between gap-4">
                <div className="flex items-center gap-3.5">
                  <div className="w-12 h-12 rounded-2xl bg-indigo-500/25 border border-indigo-400/40 flex items-center justify-center text-indigo-300">
                    <Disc3 className={`w-6 h-6 ${isoMounting ? "animate-spin" : ""}`} />
                  </div>
                  <div>
                    <h2 className="text-2xl font-semibold text-white">{t.torrents.iso.title}</h2>
                    {isoMountInfo && (
                      <p className="text-xs font-mono text-indigo-200 mt-0.5">
                        {t.torrents.iso.mountedAt}: {isoMountInfo.mountPath}
                      </p>
                    )}
                  </div>
                </div>
                <button
                  onClick={() => setIsoModalOpen(false)}
                  className="w-10 h-10 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer"
                >
                  <X className="w-5 h-5" />
                </button>
              </div>

              {isoMounting ? (
                <div className="py-10 text-center space-y-3">
                  <RefreshCw className="w-8 h-8 text-sky-400 animate-spin mx-auto" />
                  <p className="text-sm text-white/75">{t.torrents.iso.mounting}</p>
                </div>
              ) : isoError ? (
                <div className="p-4 rounded-2xl bg-rose-500/15 border border-rose-400/30 text-sm text-rose-200">
                  {isoError}
                </div>
              ) : isoMountInfo ? (
                <div className="space-y-5">
                  {installerLaunched && (
                    <div className="p-4 rounded-2xl bg-emerald-500/15 border border-emerald-400/30 text-xs text-emerald-100 leading-relaxed">
                      {t.torrents.iso.installerActive}
                    </div>
                  )}

                  {/* Controller-Mouse Tip + Admin Elevation Button for UAC setup.exe Installers */}
                  <div className="p-3.5 rounded-2xl bg-cyan-500/10 border border-cyan-400/30 flex items-center justify-between gap-3 flex-wrap">
                    <p className="text-xs text-cyan-100/90 leading-relaxed flex-1 min-w-[220px]">
                      {(() => {
                        const comboStr = formatMouseModeCombo(
                          settings.dualsense.mouseModeCombo,
                          settings.language,
                          inputGlyphs,
                        );
                        const holdStr = formatHoldSeconds(
                          settings.dualsense.mouseModeHoldSeconds,
                          settings.language,
                        );
                        const isXb = inputGlyphs === "xbox";
                        return settings.language === "hu"
                          ? `Kontroller-Egér: ${comboStr} (${holdStr}) nyomva tartásával bármikor kényszerített egér módba válthatsz (${isXb ? "A/RT = klikk, Y = Enter" : "✕/R2 = klikk, △ = Enter"}).`
                          : `Controller-Mouse: Hold ${comboStr} (${holdStr}) anytime to toggle Forced Mouse Mode (${isXb ? "A/RT = Click, Y = Enter" : "✕/R2 = Click, △ = Enter"}).`;
                      })()}
                    </p>
                    {!systemInfo?.isElevated && systemInfo?.platform === "windows" && (
                      <button
                        onClick={() => isTauriRuntime() && void api.restartAsAdmin()}
                        className="px-3.5 py-2 rounded-full bg-amber-400 hover:bg-amber-300 text-slate-950 text-xs font-bold cursor-pointer transition shrink-0"
                      >
                        {settings.language === "hu"
                          ? "Admin mód (UAC telepítőkhöz)"
                          : "Restart as Admin (UAC Setup)"}
                      </button>
                    )}
                  </div>

                  {/* Detected Setup Executables */}
                  <div className="space-y-2.5">
                    <p className="text-xs uppercase tracking-widest text-sky-300 font-semibold">
                      {t.torrents.iso.detectedInstallers}
                    </p>
                    {isoMountInfo.installers.length > 0 ? (
                      <div className="space-y-2 max-h-[180px] overflow-y-auto no-scrollbar">
                        {isoMountInfo.installers.map((inst) => (
                          <div
                            key={inst}
                            className="p-3.5 rounded-2xl bg-white/[0.06] border border-white/12 flex items-center justify-between gap-3"
                          >
                            <span className="text-xs font-mono text-white/90 truncate">{inst}</span>
                            <button
                              onClick={() => void handleLaunchInstaller(inst)}
                              className="h-9 px-4 rounded-full bg-white hover:bg-sky-100 text-slate-950 text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer transition"
                            >
                              <Play className="w-3.5 h-3.5 fill-current" />
                              <span>{t.torrents.iso.runInstaller}</span>
                            </button>
                          </div>
                        ))}
                      </div>
                    ) : (
                      <p className="text-xs text-white/60 leading-relaxed">
                        {t.torrents.iso.noInstallerFound}
                      </p>
                    )}
                  </div>

                  {/* Next Step: Add the newly installed game .exe to Library! */}
                  <div className="pt-2 border-t border-white/10 flex flex-wrap items-center gap-3">
                    <button
                      onClick={() => {
                        ps5Audio.playSelect();
                        setIsoModalOpen(false);
                        openAddGameModal();
                      }}
                      className="flex-1 h-12 px-5 rounded-2xl bg-sky-500 hover:bg-sky-400 text-white text-sm font-semibold flex items-center justify-center gap-2 cursor-pointer transition shadow-lg"
                    >
                      <Gamepad2 className="w-4 h-4" />
                      <span>{t.torrents.iso.addInstalledGame}</span>
                    </button>

                    <button
                      onClick={() => {
                        if (isTauriRuntime()) void api.revealPath(isoMountInfo.mountPath);
                      }}
                      className="h-12 px-4 rounded-2xl bg-white/10 hover:bg-white/20 text-white text-xs font-semibold flex items-center gap-2 cursor-pointer transition"
                    >
                      <FolderOpen className="w-4 h-4" />
                      <span>{t.torrents.iso.openDrive}</span>
                    </button>

                    <button
                      onClick={() => void handleUnmountIso()}
                      className="h-12 px-4 rounded-2xl bg-rose-500/20 hover:bg-rose-500 border border-rose-400/35 text-rose-100 hover:text-white text-xs font-semibold cursor-pointer transition"
                    >
                      {t.torrents.iso.unmount}
                    </button>
                  </div>
                </div>
              ) : null}
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Legal & Ethical Notice Modal (shown every time PrimeTorrent is launched!) */}
      <AnimatePresence>
        {legalNoticeOpen && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[150] bg-black/82 backdrop-blur-2xl flex items-center justify-center p-6"
          >
            <motion.div
              initial={{ scale: 0.93, y: 20, opacity: 0 }}
              animate={{ scale: 1, y: 0, opacity: 1 }}
              exit={{ scale: 0.94, y: 14, opacity: 0 }}
              transition={{ type: "spring", stiffness: 320, damping: 28 }}
              className="w-full max-w-2xl ps5-glass rounded-[30px] p-7 border border-amber-400/35 shadow-[0_32px_90px_rgba(0,0,0,0.88)] space-y-5"
            >
              {(() => {
                const isHu = settings.language === "hu";
                return (
                  <>
                    <div className="flex items-start gap-4">
                      <div className="w-13 h-13 rounded-2xl bg-amber-500/20 border border-amber-400/45 flex items-center justify-center shrink-0">
                        <ShieldAlert className="w-7 h-7 text-amber-300" />
                      </div>
                      <div className="space-y-1">
                        <span className="inline-flex px-2.5 py-0.5 rounded-full bg-amber-500/18 border border-amber-400/35 text-amber-200 text-[10px] font-bold uppercase tracking-wider">
                          PrimeTorrent • {isHu ? "Jogi tájékoztató" : "Legal Notice"}
                        </span>
                        <h2 className="text-xl xl:text-2xl font-semibold text-white">
                          {isHu
                            ? "Jogi figyelmeztetés és felhasználási felelősség"
                            : "Legal Compliance & Ethical Responsibility Notice"}
                        </h2>
                      </div>
                    </div>

                    <div className="space-y-3 text-sm leading-relaxed">
                      <div className="p-4 rounded-2xl bg-black/40 border border-white/10 text-white/85">
                        {isHu
                          ? "Felhívjuk figyelmét, hogy a BitTorrent technológia használatát, valamint a szerzői jogi védelem alatt álló tartalmak engedély nélküli letöltését vagy megosztását számos országban a hatályos jogszabályok szigorúan korlátozzák és büntetik. A PrimeTorrent kizárólag jogszerű, szabadon terjeszthető állományok (például nyílt forráskódú szoftverek, demók, frissítések és saját biztonsági mentések) kezelésére szolgál; a használattal kapcsolatos minden jogi felelősség kizárólag a felhasználót terheli."
                          : "Please be advised that the unauthorized downloading or distribution of copyrighted material via the BitTorrent protocol is strictly regulated and punishable by law in many jurisdictions. PrimeTorrent is provided exclusively for lawful, freely distributable content (such as open-source distributions, demos, patches, and personal backups). All legal responsibility for network activity rests solely with the user."}
                      </div>

                      <div className="p-4 rounded-2xl bg-gradient-to-br from-sky-500/14 via-indigo-500/10 to-black/40 border border-sky-400/30 text-sky-100/95">
                        <p className="text-xs font-bold uppercase tracking-wider text-sky-300 mb-1.5">
                          {isHu ? "A fejlesztő nyilatkozata" : "Developer's Statement"}
                        </p>
                        <p>
                          {isHu
                            ? "A PrimeStation fejlesztője mélységesen elítéli a szoftverkalózkodást és a szellemi tulajdon eltulajdonítását. Meggyőződésünk, hogy minden fejlesztő és alkotó megérdemli a méltányos ellentételezést a munkájáért — különösen akkor, ha alkotása akár csak néhány percnyi kikapcsolódást vagy örömet is szerzett Önnek. Kérjük, támogassa a fejlesztőket legális vásárlással."
                            : "The developer of PrimeStation strongly condemns software piracy and intellectual property theft. We firmly believe that every developer deserves fair compensation for their hard work — even if their creation brought you just a few minutes of enjoyment. Please support creators by purchasing legitimate copies."}
                        </p>
                      </div>
                    </div>

                    <div className="grid grid-cols-2 gap-3 pt-1">
                      <button
                        onMouseEnter={() => setLegalBtnIdx(0)}
                        onClick={() => {
                          ps5Audio.playSelect();
                          setLegalNoticeOpen(false);
                        }}
                        className={`py-3.5 px-5 rounded-2xl text-sm font-semibold transition cursor-pointer ${
                          legalBtnIdx === 0
                            ? "bg-white text-slate-950 ps5-focus-ring"
                            : "bg-sky-500 hover:bg-sky-400 text-white"
                        }`}
                      >
                        {isHu ? "Megértettem és folytatom" : "I Understand & Continue"}
                      </button>
                      <button
                        onMouseEnter={() => setLegalBtnIdx(1)}
                        onClick={() => {
                          ps5Audio.playBack();
                          setActiveScreen("home");
                        }}
                        className={`py-3.5 px-5 rounded-2xl text-sm font-semibold transition cursor-pointer ${
                          legalBtnIdx === 1
                            ? "bg-white text-slate-950 ps5-focus-ring"
                            : "bg-white/10 hover:bg-white/20 text-white border border-white/15"
                        }`}
                      >
                        {isHu ? "Vissza a kezdőképernyőre" : "Return to Home"}
                      </button>
                    </div>

                    <div className="flex items-center justify-center gap-5 text-[11px] text-white/50">
                      <span className="flex items-center gap-1.5">
                        <PSButtonGlyph button="cross" />
                        <span>{t.hints.select}</span>
                      </span>
                      <span className="flex items-center gap-1.5">
                        <PSButtonGlyph button="circle" />
                        <span>{t.hints.back}</span>
                      </span>
                    </div>
                  </>
                );
              })()}
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      <BottomHintBar
        hints={[
          {
            button: "dpad",
            label:
              focusZone === "row_actions"
                ? settings.language === "hu"
                  ? "← Lista • → Gombok"
                  : "← List • → Actions"
                : settings.language === "hu"
                  ? "↑ Felső menü • → ISO / Gombok"
                  : "↑ Top Bar • → ISO / Actions",
          },
          {
            button: "cross",
            label:
              focusZone === "header" ||
              focusZone === "subbar" ||
              focusZone === "offline" ||
              focusZone === "row_actions"
                ? t.hints.select
                : "Play / Pause",
          },
          { button: "options", label: t.hints.options },
          { button: "triangle", label: t.hints.addMagnet },
          { button: "square", label: t.hints.addFile },
          { button: "circle", label: t.hints.back },
        ]}
      />
    </motion.div>
  );
};
