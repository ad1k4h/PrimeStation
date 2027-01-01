import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Ban,
  ChevronLeft,
  ChevronRight,
  Crop,
  FileCode2,
  Edit3,
  FolderOpen,
  Gamepad2,
  HardDrive,
  Image,
  Play,
  RefreshCw,
  Search,
  Shield,
  Square,
  Star,
  Terminal,
  Trash2,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { GameControllerSupport, GameSaveLocationInfo } from "../types";

const CONTROLLER_SUPPORT_ORDER: GameControllerSupport[] = ["both", "xbox", "playstation"];

export const GameOptionsModal: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const games = usePrimeStore((s) => s.games);
  const gameId = usePrimeStore((s) => s.gameOptionsGameId);
  const setGameOptionsGameId = usePrimeStore((s) => s.setGameOptionsGameId);
  const tileCropGameId = usePrimeStore((s) => s.tileCropGameId);
  const setTileCropGameId = usePrimeStore((s) => s.setTileCropGameId);
  const setExePickerGameId = usePrimeStore((s) => s.setExePickerGameId);
  const launchGame = usePrimeStore((s) => s.launchGame);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const returnToGame = usePrimeStore((s) => s.returnToGame);
  const stopRunningGame = usePrimeStore((s) => s.stopRunningGame);
  const refreshMetadata = usePrimeStore((s) => s.refreshMetadata);
  const setCustomArtwork = usePrimeStore((s) => s.setCustomArtwork);
  const saveGameChanges = usePrimeStore((s) => s.saveGameChanges);
  const deleteGame = usePrimeStore((s) => s.deleteGame);
  const excludeGame = usePrimeStore((s) => s.excludeGame);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const openMetadataPicker = usePrimeStore((s) => s.openMetadataPicker);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const metadataPicker = usePrimeStore((s) => s.metadataPicker);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const t = getTranslations(settings.language);
  const game = useMemo(() => games.find((g) => g.id === gameId) ?? null, [games, gameId]);
  const [saveInfo, setSaveInfo] = useState<GameSaveLocationInfo | null>(null);
  const [saveLoading, setSaveLoading] = useState(false);

  useEffect(() => {
    if (!game || !isTauriRuntime()) {
      setSaveInfo(null);
      return;
    }
    let alive = true;
    setSaveLoading(true);
    void api
      .getGameSaveStatus(game.id)
      .then((info) => {
        if (alive) setSaveInfo(info);
      })
      .catch(() => {
        if (alive) setSaveInfo(null);
      })
      .finally(() => {
        if (alive) setSaveLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [game?.id, game?.customSaveDir]); // eslint-disable-line react-hooks/exhaustive-deps
  const [selectedIdx, setSelectedIdx] = useState(0);
  const optionRowRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const [uninstallConfirmOpen, setUninstallConfirmOpen] = useState(false);
  const [uninstallInfo, setUninstallInfo] = useState<import("../types").GameUninstallInfo | null>(
    null,
  );
  const [uninstallLoading, setUninstallLoading] = useState(false);
  const [uninstallBusy, setUninstallBusy] = useState(false);
  const [uninstallBtnIdx, setUninstallBtnIdx] = useState(0);

  useEffect(() => {
    setSelectedIdx(0);
    setUninstallConfirmOpen(false);
    setUninstallInfo(null);
    setUninstallBtnIdx(0);
  }, [gameId]);

  useEffect(() => {
    optionRowRefs.current[selectedIdx]?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [selectedIdx]);

  const openUninstallDialog = useCallback(async () => {
    if (!game) return;
    setUninstallConfirmOpen(true);
    setUninstallBtnIdx(0);
    setUninstallLoading(true);
    try {
      if (isTauriRuntime()) {
        const info = await api.inspectGameUninstall(game.id);
        setUninstallInfo(info);
      }
    } catch {
      setUninstallInfo(null);
    } finally {
      setUninstallLoading(false);
    }
  }, [game]);

  const executeUninstall = useCallback(
    async (mode: "native" | "delete_folder") => {
      if (!game || !isTauriRuntime()) return;
      setUninstallBusy(true);
      try {
        const res = await api.uninstallGame(game.id, mode);
        const isHu = settings.language === "hu";
        const gb = res.freedBytes > 0 ? ` (${(res.freedBytes / 1024 ** 3).toFixed(1)} GB)` : "";
        pushToast({
          title: res.removedFromLibrary
            ? isHu
              ? `Játék eltávolítva${gb}`
              : `Game Uninstalled${gb}`
            : isHu
              ? "Eltávolító elindítva"
              : "Uninstaller Launched",
          subtitle: game.title,
          kind: res.removedFromLibrary ? "success" : "info",
        });
        setUninstallConfirmOpen(false);
        setGameOptionsGameId(null);
      } catch (e) {
        pushToast({
          title: settings.language === "hu" ? "Eltávolítás sikertelen" : "Uninstall Failed",
          subtitle: String(e),
          kind: "warning",
        });
      } finally {
        setUninstallBusy(false);
      }
    },
    [game, settings.language, pushToast, setGameOptionsGameId],
  );

  const currentControllerSupport: GameControllerSupport =
    game?.controllerSupport === "xbox" || game?.controllerSupport === "playstation"
      ? game.controllerSupport
      : "both";

  const cycleControllerSupport = useCallback(
    (delta: 1 | -1) => {
      if (!game) return;
      const curIdx = CONTROLLER_SUPPORT_ORDER.indexOf(currentControllerSupport);
      const nextMode =
        CONTROLLER_SUPPORT_ORDER[
          (curIdx + delta + CONTROLLER_SUPPORT_ORDER.length) % CONTROLLER_SUPPORT_ORDER.length
        ];
      void saveGameChanges({ ...game, controllerSupport: nextMode });
    },
    [game, currentControllerSupport, saveGameChanges],
  );

  const items = useMemo(() => {
    if (!game) return [];
    const isRunningThis = runningGame?.gameId === game.id;
    return [
      ...(isRunningThis
        ? [
            {
              id: "resume",
              label: t.controlCenter.returnToGame,
              icon: Play,
              danger: false,
              action: () => {
                setGameOptionsGameId(null);
                void returnToGame();
              },
            },
            {
              id: "stop",
              label: t.common.stopGame,
              icon: Square,
              danger: true,
              action: () => {
                setGameOptionsGameId(null);
                void stopRunningGame();
              },
            },
          ]
        : [
            {
              id: "play",
              label: t.gameOptions.playGame,
              icon: Play,
              danger: false,
              action: () => {
                setGameOptionsGameId(null);
                void launchGame(game.id);
              },
            },
          ]),
      {
        id: "controller-support",
        label: t.gameOptions.controllerSupport,
        icon: Gamepad2,
        danger: false,
        action: () => cycleControllerSupport(1),
      },
      {
        id: "save-folder",
        label:
          settings.language === "hu"
            ? "Játékmentés mappa (Profil adattár)"
            : "Game Save Folder (Profile Data Pool)",
        icon: HardDrive,
        danger: false,
        action: () => {
          openFileBrowser({
            title:
              settings.language === "hu"
                ? `${game.title} — Mentési mappa kiválasztása`
                : `${game.title} — Select Save Folder`,
            mode: "folder",
            initialPath: saveInfo?.detectedDir || game.installDir || undefined,
            onSelect: (folderPath) => {
              if (!isTauriRuntime()) return;
              void api
                .setGameCustomSaveDir(game.id, folderPath)
                .then(async () => {
                  const fresh = await api.getGameSaveStatus(game.id);
                  setSaveInfo(fresh);
                  pushToast({
                    title:
                      settings.language === "hu"
                        ? "Mentési mappa beállítva"
                        : "Save Folder Saved",
                    subtitle: `${game.title} → ${folderPath}`,
                    kind: "success",
                  });
                })
                .catch((e) => {
                  pushToast({
                    title: settings.language === "hu" ? "Mentési mappa hiba" : "Save Folder Error",
                    subtitle: String(e),
                    kind: "warning",
                  });
                });
            },
          });
        },
      },
      ...(saveInfo?.hasLocalPool
        ? [
            {
              id: "restore-profile-pool",
              label:
                settings.language === "hu"
                  ? "Profil mentés visszaállítása a játékba"
                  : "Restore Profile Backup to Game",
              icon: RefreshCw,
              danger: false,
              action: () => {
                if (!isTauriRuntime()) return;
                void api
                  .restoreProfilePoolSave(game.id)
                  .then(async (restoredPath) => {
                    const fresh = await api.getGameSaveStatus(game.id);
                    setSaveInfo(fresh);
                    pushToast({
                      title:
                        settings.language === "hu"
                          ? "Profil mentés visszaállítva!"
                          : "Profile Save Restored!",
                      subtitle: restoredPath,
                      kind: "success",
                    });
                  })
                  .catch((e) => {
                    pushToast({
                      title:
                        settings.language === "hu"
                          ? "Mentés visszaállítási hiba"
                          : "Save Restore Error",
                      subtitle: String(e),
                      kind: "warning",
                    });
                  });
              },
            },
          ]
        : []),
      ...(saveInfo?.hasSafetyBackup
        ? [
            {
              id: "restore-safety-save",
              label:
                settings.language === "hu"
                  ? "Biztonsági mentés visszaállítása (_safety)"
                  : "Recover Automatic Safety Backup (_safety)",
              icon: Shield,
              danger: false,
              action: () => {
                if (!isTauriRuntime()) return;
                void api
                  .restoreSafetySave(game.id)
                  .then(async (restoredPath) => {
                    const fresh = await api.getGameSaveStatus(game.id);
                    setSaveInfo(fresh);
                    pushToast({
                      title:
                        settings.language === "hu"
                          ? "Biztonsági mentés visszaállítva!"
                          : "Safety Backup Recovered!",
                      subtitle: restoredPath,
                      kind: "success",
                    });
                  })
                  .catch((e) => {
                    pushToast({
                      title:
                        settings.language === "hu"
                          ? "Biztonsági visszaállítási hiba"
                          : "Safety Recovery Error",
                      subtitle: String(e),
                      kind: "warning",
                    });
                  });
              },
            },
          ]
        : []),
      ...(game.customSaveDir
        ? [
            {
              id: "reset-save-folder",
              label:
                settings.language === "hu"
                  ? "Mentési mappa visszaállítása automatikusra"
                  : "Reset Save Folder to Auto-Detect",
              icon: RefreshCw,
              danger: false,
              action: () => {
                if (!isTauriRuntime()) return;
                void api.setGameCustomSaveDir(game.id, null).then(async () => {
                  const fresh = await api.getGameSaveStatus(game.id);
                  setSaveInfo(fresh);
                  pushToast({
                    title:
                      settings.language === "hu"
                        ? "Automatikus mentés-felismerés visszaállítva"
                        : "Auto-Detect Save Folder Restored",
                    subtitle: fresh.detectedDir || game.title,
                    kind: "info",
                  });
                });
              },
            },
          ]
        : []),
      {
        id: "fav",
        label: `${t.gameOptions.toggleFavorite} (${game.favorite ? t.common.on : t.common.off})`,
        icon: Star,
        danger: false,
        action: () => {
          void saveGameChanges({ ...game, favorite: !game.favorite });
        },
      },
      {
        id: "refresh",
        label: t.gameOptions.refreshMetadata,
        icon: RefreshCw,
        danger: false,
        action: () => {
          setGameOptionsGameId(null);
          void refreshMetadata(game.id);
        },
      },
      {
        id: "search-meta",
        label: t.gameOptions.customMetadataSearch,
        icon: Search,
        danger: false,
        action: () => {
          setGameOptionsGameId(null);
          openMetadataPicker({
            gameId: game.id,
            initialQuery: game.title,
          });
        },
      },
      {
        id: "tile-crop-editor",
        label:
          settings.language === "hu"
            ? "Csempe kép szerkesztése (Méret / Pozíció)"
            : "Edit Tile Artwork (Zoom / Position)",
        icon: Crop,
        danger: false,
        action: () => {
          setGameOptionsGameId(null);
          setTileCropGameId(game.id);
        },
      },
      ...(game.executablePath || game.installDir
        ? [
            {
              id: "choose-exe",
              label:
                settings.language === "hu"
                  ? game.exeUncertain && !game.exeConfirmed
                    ? "Indítófájl kiválasztása (bizonytalan)"
                    : "Indítófájl kiválasztása"
                  : game.exeUncertain && !game.exeConfirmed
                    ? "Choose Launcher Executable (uncertain)"
                    : "Choose Launcher Executable",
              icon: FileCode2,
              danger: false,
              action: () => {
                setGameOptionsGameId(null);
                setExePickerGameId(game.id);
              },
            },
          ]
        : []),
      {
        id: "custom-cover",
        label: t.gameOptions.setCustomCover,
        icon: Image,
        danger: false,
        action: () => {
          openFileBrowser({
            title: t.gameOptions.setCustomCover,
            mode: "file",
            extensionFilter: "jpg,jpeg,png,webp",
            onSelect: (filePath) => {
              setGameOptionsGameId(null);
              void setCustomArtwork(game.id, "cover", filePath);
            },
          });
        },
      },
      {
        id: "custom-hero",
        label: t.gameOptions.setCustomHero,
        icon: Image,
        danger: false,
        action: () => {
          openFileBrowser({
            title: t.gameOptions.setCustomHero,
            mode: "file",
            extensionFilter: "jpg,jpeg,png,webp",
            onSelect: (filePath) => {
              setGameOptionsGameId(null);
              void setCustomArtwork(game.id, "hero", filePath);
            },
          });
        },
      },
      {
        id: "edit-title",
        label: t.gameOptions.editTitle,
        icon: Edit3,
        danger: false,
        action: () => {
          openVirtualKeyboard({
            title: t.gameOptions.editTitle,
            initialValue: game.title,
            onSubmit: (val) => {
              if (val.trim()) {
                void saveGameChanges({
                  ...game,
                  title: val.trim(),
                  sortTitle: val.trim().toLowerCase(),
                });
              }
            },
          });
        },
      },
      {
        id: "launch-args",
        label: `${t.gameOptions.editLaunchArgs}${game.launchArgs ? `: ${game.launchArgs}` : ""}`,
        icon: Terminal,
        danger: false,
        action: () => {
          openVirtualKeyboard({
            title: t.gameOptions.editLaunchArgs,
            initialValue: game.launchArgs,
            onSubmit: (val) => {
              void saveGameChanges({ ...game, launchArgs: val.trim() });
            },
          });
        },
      },
      {
        id: "admin",
        label: `${t.gameOptions.runAsAdmin} (${game.runAsAdmin ? t.common.on : t.common.off})`,
        icon: Shield,
        danger: false,
        action: () => {
          void saveGameChanges({ ...game, runAsAdmin: !game.runAsAdmin });
        },
      },
      ...(game.installDir
        ? [
            {
              id: "folder",
              label: t.gameOptions.openFolder,
              icon: FolderOpen,
              danger: false,
              action: () => {
                if (isTauriRuntime() && game.installDir) {
                  void api.revealPath(game.installDir);
                }
                setGameOptionsGameId(null);
              },
            },
          ]
        : []),
      {
        id: "uninstall",
        label:
          settings.language === "hu"
            ? "Játék eltávolítása a lemezről (Uninstall)"
            : "Uninstall Game from Disk",
        icon: Trash2,
        danger: true,
        action: () => {
          void openUninstallDialog();
        },
      },
      {
        id: "exclude",
        label: t.gameOptions.excludeFromLibrary,
        icon: Ban,
        danger: true,
        action: () => {
          void excludeGame(game.id);
        },
      },
      {
        id: "remove",
        label: t.gameOptions.removeFromLibrary,
        icon: Trash2,
        danger: true,
        action: () => {
          void deleteGame(game.id);
        },
      },
    ];
  }, [
    game,
    runningGame,
    returnToGame,
    stopRunningGame,
    t,
    settings.language,
    setGameOptionsGameId,
    setTileCropGameId,
    setExePickerGameId,
    launchGame,
    saveGameChanges,
    refreshMetadata,
    setCustomArtwork,
    openVirtualKeyboard,
    openFileBrowser,
    openMetadataPicker,
    openUninstallDialog,
    excludeGame,
    deleteGame,
    cycleControllerSupport,
  ]);

  const uninstallActions = useMemo(() => {
    const isHu = settings.language === "hu";
    const list: Array<{ id: "native" | "delete_folder" | "cancel"; label: string; danger: boolean }> =
      [];
    if (uninstallInfo?.hasNativeUninstaller) {
      list.push({
        id: "native",
        label:
          uninstallInfo.uninstallerKind === "steam"
            ? isHu
              ? "Eltávolítás Steam-en keresztül"
              : "Uninstall via Steam"
            : isHu
              ? "Hivatalos eltávolító indítása"
              : "Run Official Uninstaller",
        danger: true,
      });
    }
    if (uninstallInfo?.canDeleteFolderSafely) {
      list.push({
        id: "delete_folder",
        label: isHu
          ? "Játékmappa teljes törlése a lemezről"
          : "Delete Game Folder Permanently",
        danger: true,
      });
    }
    list.push({
      id: "cancel",
      label: t.common.cancel,
      danger: false,
    });
    return list;
  }, [uninstallInfo, settings.language, t.common.cancel]);

  useConsoleInput(
    80,
    Boolean(game) && !virtualKeyboard && !fileBrowser && !metadataPicker && !tileCropGameId,
    useCallback(
      (action) => {
        if (uninstallConfirmOpen) {
          if (action === "circle") {
            ps5Audio.playBack();
            setUninstallConfirmOpen(false);
            return true;
          }
          if (action === "up") {
            ps5Audio.playMove();
            setUninstallBtnIdx((i) => (i - 1 + uninstallActions.length) % uninstallActions.length);
            return true;
          }
          if (action === "down") {
            ps5Audio.playMove();
            setUninstallBtnIdx((i) => (i + 1) % uninstallActions.length);
            return true;
          }
          if (action === "cross" && !uninstallLoading && !uninstallBusy) {
            const act = uninstallActions[uninstallBtnIdx];
            if (!act || act.id === "cancel") {
              ps5Audio.playBack();
              setUninstallConfirmOpen(false);
            } else {
              ps5Audio.playSelect();
              void executeUninstall(act.id);
            }
          }
          return true;
        }

        if (action === "circle" || action === "options") {
          ps5Audio.playBack();
          setGameOptionsGameId(null);
          return true;
        }
        if (action === "up") {
          ps5Audio.playMove();
          setSelectedIdx((i) => (i - 1 + items.length) % items.length);
        } else if (action === "down") {
          ps5Audio.playMove();
          setSelectedIdx((i) => (i + 1) % items.length);
        } else if (
          (action === "left" || action === "right") &&
          items[selectedIdx]?.id === "controller-support"
        ) {
          ps5Audio.playSelect();
          cycleControllerSupport(action === "right" ? 1 : -1);
        } else if (action === "cross") {
          ps5Audio.playSelect();
          items[selectedIdx]?.action();
        }
        return true;
      },
      [
        items,
        selectedIdx,
        setGameOptionsGameId,
        cycleControllerSupport,
        uninstallConfirmOpen,
        uninstallActions,
        uninstallBtnIdx,
        uninstallLoading,
        uninstallBusy,
        executeUninstall,
      ],
    ),
  );

  return (
    <AnimatePresence>
      {game && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => setGameOptionsGameId(null)}
          className="fixed inset-0 z-[110] bg-black/55 backdrop-blur-md flex justify-end"
        >
          <motion.div
            initial={{ x: 560 }}
            animate={{ x: 0 }}
            exit={{ x: 560 }}
            transition={{ type: "spring", stiffness: 340, damping: 32 }}
            onClick={(e) => e.stopPropagation()}
            className="w-[min(92vw,36rem)] sm:w-[min(86vw,40rem)] h-full ps5-glass border-l border-white/15 px-6 sm:px-8 py-6 flex flex-col"
          >
            <div className="mb-5">
              <p className="text-xs uppercase tracking-[0.22em] text-sky-300 font-semibold">
                {t.gameOptions.title}
              </p>
              <h2 className="text-2xl font-semibold text-white mt-1 line-clamp-2">
                {game.title}
              </h2>
            </div>

            <div className="flex-1 space-y-2.5 overflow-y-auto no-scrollbar -mx-3 px-3 py-2">
              {items.map((item, idx) => {
                const Icon = item.icon;
                const focused = idx === selectedIdx;

                if (item.id === "controller-support") {
                  const translationEnabled = settings.dualsense.inputTranslationEnabled ?? true;
                  const modeLabel = t.gameOptions.controllerSupportModes[currentControllerSupport];
                  const modeDesc = t.gameOptions.controllerSupportDesc[currentControllerSupport];
                  const badgeClass =
                    currentControllerSupport === "xbox"
                      ? focused
                        ? "bg-emerald-600 text-white"
                        : "bg-emerald-500/20 text-emerald-300 border border-emerald-400/35"
                      : currentControllerSupport === "playstation"
                        ? focused
                          ? "bg-sky-600 text-white"
                          : "bg-sky-500/20 text-sky-200 border border-sky-400/35"
                        : focused
                          ? "bg-slate-900/15 text-slate-900"
                          : "bg-white/12 text-white/85 border border-white/15";

                  return (
                    <button
                      key={item.id}
                      ref={(el) => {
                        optionRowRefs.current[idx] = el;
                      }}
                      onMouseEnter={() => setSelectedIdx(idx)}
                      onClick={() => {
                        ps5Audio.playSelect();
                        item.action();
                      }}
                      className={`w-full px-4 py-3.5 rounded-2xl text-left transition cursor-pointer space-y-2 ${
                        focused
                          ? "bg-white text-slate-950 ps5-focus-ring"
                          : "bg-white/8 text-white/90 hover:bg-white/14 border border-white/10"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2.5 min-w-0">
                          <Icon className="w-4 h-4 shrink-0" />
                          <span className="text-sm font-semibold truncate">{item.label}</span>
                        </div>
                        <div className="flex items-center gap-1 shrink-0">
                          <ChevronLeft className="w-3.5 h-3.5 opacity-60" />
                          <span className={`px-2.5 py-0.5 rounded-full text-[11px] font-bold ${badgeClass}`}>
                            {modeLabel}
                          </span>
                          <ChevronRight className="w-3.5 h-3.5 opacity-60" />
                        </div>
                      </div>
                      <p
                        className={`text-[11px] leading-relaxed ${
                          focused ? "text-slate-700" : "text-white/60"
                        }`}
                      >
                        {modeDesc}
                      </p>
                      {currentControllerSupport !== "both" && !translationEnabled && (
                        <p
                          className={`text-[11px] font-medium ${
                            focused ? "text-amber-700" : "text-amber-300"
                          }`}
                        >
                          {t.gameOptions.controllerSupportDisabledHint}
                        </p>
                      )}
                    </button>
                  );
                }

                if (item.id === "save-folder") {
                  const isHu = settings.language === "hu";
                  const found = Boolean(saveInfo?.detectedDir);
                  return (
                    <button
                      key={item.id}
                      ref={(el) => {
                        optionRowRefs.current[idx] = el;
                      }}
                      onMouseEnter={() => setSelectedIdx(idx)}
                      onClick={() => {
                        ps5Audio.playSelect();
                        item.action();
                      }}
                      className={`w-full px-4 py-3.5 rounded-2xl text-left transition cursor-pointer space-y-1.5 ${
                        focused
                          ? "bg-white text-slate-950 ps5-focus-ring"
                          : "bg-white/8 text-white/90 hover:bg-white/14 border border-white/10"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-2.5 min-w-0">
                          <Icon className="w-4 h-4 shrink-0" />
                          <span className="text-sm font-semibold truncate">{item.label}</span>
                        </div>
                        <span
                          className={`px-2.5 py-0.5 rounded-full text-[10px] font-bold shrink-0 ${
                            saveLoading
                              ? focused
                                ? "bg-slate-200 text-slate-700"
                                : "bg-white/10 text-white/70"
                              : found
                                ? focused
                                  ? "bg-emerald-600 text-white"
                                  : "bg-emerald-500/20 text-emerald-300 border border-emerald-400/35"
                                : focused
                                  ? "bg-amber-600 text-white"
                                  : "bg-amber-500/20 text-amber-300 border border-amber-400/35"
                          }`}
                        >
                          {saveLoading
                            ? "..."
                            : found
                              ? isHu
                                ? `✓ Megtalálva${saveInfo?.isCustom ? " (Egyéni)" : ""}`
                                : `✓ Found${saveInfo?.isCustom ? " (Custom)" : ""}`
                              : isHu
                                ? "⚠ Nem található"
                                : "⚠ Not Found"}
                        </span>
                      </div>
                      <p
                        className={`text-[11px] font-mono truncate ${
                          focused ? "text-slate-700" : "text-white/55"
                        }`}
                      >
                        {found
                          ? saveInfo?.detectedDir
                          : isHu
                            ? "Kattints ide a játék mentési mappájának kézi kiválasztásához"
                            : "Click to manually select this game's save folder"}
                      </p>
                      {found && saveInfo && (
                        <p
                          className={`text-[10px] ${
                            focused ? "text-slate-600" : "text-white/45"
                          }`}
                        >
                          {isHu
                            ? `${saveInfo.liveFileCount} fájl • ${saveInfo.hasLocalPool ? "Profil adattárba mentve" : "Még nincs profil-mentés"} • Kattints a módosításhoz`
                            : `${saveInfo.liveFileCount} file(s) • ${saveInfo.hasLocalPool ? "Backed up to profile pool" : "Not yet backed up"} • Click to change`}
                        </p>
                      )}
                    </button>
                  );
                }

                return (
                  <button
                    key={item.id}
                    ref={(el) => {
                      optionRowRefs.current[idx] = el;
                    }}
                    onMouseEnter={() => setSelectedIdx(idx)}
                    onClick={() => {
                      ps5Audio.playSelect();
                      item.action();
                    }}
                    className={`w-full px-4 py-3.5 rounded-2xl flex items-center gap-3.5 text-left transition cursor-pointer ${
                      focused
                        ? item.danger
                          ? "bg-rose-500 text-white ps5-focus-ring"
                          : "bg-white text-slate-950 ps5-focus-ring font-semibold"
                        : item.danger
                          ? "bg-rose-500/10 text-rose-300 hover:bg-rose-500/20"
                          : "bg-white/6 text-white/85 hover:bg-white/14"
                    }`}
                  >
                    <Icon className="w-4 h-4 shrink-0" />
                    <span className="text-sm leading-snug">{item.label}</span>
                  </button>
                );
              })}
            </div>

            {/* Safe 2-Step Controller-Navigable Game Uninstall Confirmation Overlay */}
            <AnimatePresence>
              {uninstallConfirmOpen && (
                <motion.div
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  onClick={() => !uninstallBusy && setUninstallConfirmOpen(false)}
                  className="fixed inset-0 z-[130] bg-black/78 backdrop-blur-xl flex items-center justify-center p-6"
                >
                  <motion.div
                    initial={{ scale: 0.94, y: 14, opacity: 0 }}
                    animate={{ scale: 1, y: 0, opacity: 1 }}
                    exit={{ scale: 0.94, y: 14, opacity: 0 }}
                    onClick={(e) => e.stopPropagation()}
                    className="w-full max-w-lg ps5-glass rounded-3xl border border-rose-400/35 p-7 space-y-5 shadow-2xl"
                  >
                    <div className="flex items-start gap-3.5">
                      <div className="w-12 h-12 rounded-2xl bg-rose-500/20 border border-rose-400/40 flex items-center justify-center shrink-0">
                        <Trash2 className="w-6 h-6 text-rose-300" />
                      </div>
                      <div className="min-w-0">
                        <p className="text-xs uppercase tracking-widest text-rose-300 font-bold">
                          {settings.language === "hu" ? "Játék eltávolítása" : "Uninstall Game"}
                        </p>
                        <h3 className="text-xl font-bold text-white mt-0.5 truncate">
                          {game.title}
                        </h3>
                      </div>
                    </div>

                    {uninstallLoading ? (
                      <div className="py-5 text-center text-sm text-white/70">
                        {settings.language === "hu"
                          ? "Telepítési mappa és méret vizsgálata..."
                          : "Inspecting installation folder and disk footprint..."}
                      </div>
                    ) : (
                      <>
                        <div className="rounded-2xl bg-black/40 border border-white/10 p-4 space-y-2 text-xs">
                          <div className="flex justify-between gap-3">
                            <span className="text-white/55">
                              {settings.language === "hu" ? "Felszabaduló hely:" : "Space to free:"}
                            </span>
                            <span className="font-bold text-emerald-300 tabular-nums">
                              {uninstallInfo && uninstallInfo.installSizeBytes > 0
                                ? `${(uninstallInfo.installSizeBytes / 1024 ** 3).toFixed(1)} GB`
                                : settings.language === "hu"
                                  ? "Ismeretlen"
                                  : "Unknown"}
                            </span>
                          </div>
                          {uninstallInfo?.installDir && (
                            <div className="pt-1.5 border-t border-white/10">
                              <span className="text-white/50 block mb-0.5">
                                {settings.language === "hu" ? "Mappa:" : "Folder:"}
                              </span>
                              <span className="font-mono text-[11px] text-white/80 break-all">
                                {uninstallInfo.installDir}
                              </span>
                            </div>
                          )}
                          {!uninstallInfo?.hasNativeUninstaller &&
                            !uninstallInfo?.canDeleteFolderSafely && (
                              <p className="text-amber-300 pt-1">
                                {settings.language === "hu"
                                  ? "A mappa közös/védett gyökérkönyvtárban van, ezért biztonsági okból nem törölhető automatikusan."
                                  : "Folder resides in a shared/protected root and cannot be automatically deleted for safety."}
                              </p>
                            )}
                        </div>

                        <div className="space-y-2">
                          {uninstallActions.map((act, idx) => {
                            const active = idx === uninstallBtnIdx;
                            return (
                              <button
                                key={act.id}
                                disabled={uninstallBusy}
                                onMouseEnter={() => setUninstallBtnIdx(idx)}
                                onClick={() => {
                                  if (act.id === "cancel") {
                                    ps5Audio.playBack();
                                    setUninstallConfirmOpen(false);
                                  } else {
                                    ps5Audio.playSelect();
                                    void executeUninstall(act.id);
                                  }
                                }}
                                className={`w-full py-3.5 px-5 rounded-2xl text-sm font-semibold transition cursor-pointer disabled:opacity-50 ${
                                  active
                                    ? act.danger
                                      ? "bg-rose-500 text-white ps5-focus-ring"
                                      : "bg-white text-slate-950 ps5-focus-ring"
                                    : act.danger
                                      ? "bg-rose-500/18 text-rose-200 border border-rose-400/35 hover:bg-rose-500/30"
                                      : "bg-white/10 text-white/85 hover:bg-white/20"
                                }`}
                              >
                                {uninstallBusy && active
                                  ? settings.language === "hu"
                                    ? "Eltávolítás folyamatban..."
                                    : "Uninstalling..."
                                  : act.label}
                              </button>
                            );
                          })}
                        </div>
                      </>
                    )}
                  </motion.div>
                </motion.div>
              )}
            </AnimatePresence>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
