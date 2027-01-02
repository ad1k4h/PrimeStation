import React, { useEffect, useState } from "react";
import {
  Camera,
  Check,
  Cloud,
  DownloadCloud,
  Film,
  HardDrive,
  RefreshCw,
  Server,
  ShieldAlert,
  Sparkles,
  Trophy,
  Tv,
  UploadCloud,
  Users,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { api, isTauriRuntime, safeListen } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { CaptureStatusInfo, VaultConnectionHealth, VaultSyncStatus } from "../types";

const ToggleButtonRow: React.FC<{
  title: string;
  desc?: string;
  checked: boolean;
  onToggle: () => void;
}> = ({ title, desc, checked, onToggle }) => (
  <button
    onClick={() => {
      ps5Audio.playSelect();
      onToggle();
    }}
    className="w-full p-4 rounded-2xl bg-white/[0.05] hover:bg-white/[0.11] border border-white/10 flex items-center justify-between gap-4 text-left transition cursor-pointer"
  >
    <div className="min-w-0">
      <p className="text-sm font-semibold text-white">{title}</p>
      {desc && <p className="text-xs text-white/55 mt-0.5 leading-relaxed">{desc}</p>}
    </div>
    <span
      className={`w-12 h-6 rounded-full p-0.5 transition shrink-0 flex items-center ${
        checked ? "bg-sky-500 justify-end" : "bg-white/20 justify-start"
      }`}
    >
      <span className="w-5 h-5 rounded-full bg-white shadow" />
    </span>
  </button>
);

export const ConsoleExtrasSettings: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const setProfileSwitcherOpen = usePrimeStore((s) => s.setProfileSwitcherOpen);
  const setFeatureSetupOpen = usePrimeStore((s) => s.setFeatureSetupOpen);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isHu = settings.language === "hu";
  const [captureStatus, setCaptureStatus] = useState<CaptureStatusInfo | null>(null);
  const [savingCapture, setSavingCapture] = useState(false);
  const [installingFfmpeg, setInstallingFfmpeg] = useState(false);
  const [signingInGoogle, setSigningInGoogle] = useState(false);
  const [installingGoogleDrive, setInstallingGoogleDrive] = useState(false);
  const [vaultTesting, setVaultTesting] = useState(false);
  const [vaultBackingUp, setVaultBackingUp] = useState(false);
  const [vaultRestoring, setVaultRestoring] = useState(false);
  const [vaultSavesBackingUp, setVaultSavesBackingUp] = useState(false);
  const [vaultSyncStatus, setVaultSyncStatus] = useState<VaultSyncStatus | null>(null);
  const [vaultHealth, setVaultHealth] = useState<VaultConnectionHealth | null>(null);
  const [vaultSyncChecking, setVaultSyncChecking] = useState(false);
  const [selectedConflictIds, setSelectedConflictIds] = useState<string[]>([]);
  const [bulkSyncRunning, setBulkSyncRunning] = useState(false);
  const [busyGameId, setBusyGameId] = useState<string | null>(null);
  const [vaultMsg, setVaultMsg] = useState<{ ok: boolean; text: string } | null>(null);

  const cap = {
    screenshotEnabled: true,
    screenshotResolution: "native",
    screenshotFormat: "png",
    screenshotJpgQuality: 92,
    instantReplayEnabled: false,
    replayDurationSecs: 30,
    replayQuality: "native",
    replayBitrateMbps: 0,
    replayCacheMode: "disk",
    replayCacheMaxMb: 512,
    replayEncoder: "auto",
    replayCodec: "h264",
    replayPreset: "p2",
    replayTune: "ll",
    replayRateControl: "cbr",
    replayKeyframeSec: 2,
    replayCpuThreads: 4,
    replayAudioEnabled: true,
    replayAudioBitrateKbps: 192,
    mediaDir: "",
    ...(settings.capture ?? {}),
  };

  const nativePhysW =
    typeof window !== "undefined"
      ? Math.round(window.screen.width * (window.devicePixelRatio || 1))
      : 1920;
  const recommendedReplayMbps = (() => {
    switch (cap.replayQuality) {
      case "native":
        return nativePhysW >= 3400 ? 50 : nativePhysW >= 2400 ? 18 : 8.5;
      case "1080p30":
        return 5;
      case "1080p60":
        return 8.5;
      case "1080p120":
        return 16;
      case "1440p30":
        return 10;
      case "1440p60":
        return 18;
      case "1440p120":
        return 32;
      case "2160p30":
        return 28;
      case "2160p60":
      case "4k60":
        return 50;
      case "2160p120":
        return 80;
      default:
        return 8.5;
    }
  })();
  const tr = settings.trophies ?? {
    enabled: true,
    soundEnabled: true,
    showToast: true,
    autoReplayOnUnlock: true,
  };
  const oled = settings.oledProtection ?? {
    enabled: false,
    idleMinutes: 5,
    mode: "screensaver",
    dimOpacity: 84,
    pixelShift: true,
  };
  const vault = {
    enabled: false,
    localVaultDir: "",
    backend: "smb",
    gameSaveSyncEnabled: false,
    autoBackupOnGameExit: false,
    backupSettingsAndTrophies: true,
    uploadCapturedMedia: true,
    deleteLocalMediaAfterUpload: true,
    smbPath: "",
    smbUsername: "",
    smbPassword: "",
    ftpHost: "",
    ftpPort: 21,
    ftpUsername: "",
    ftpPassword: "",
    ftpRemoteDir: "/PrimeStation",
    gdriveAccessToken: "",
    gdriveRefreshToken: "",
    gdriveAccountEmail: "",
    gdriveFolderId: "",
    gdriveLocalSyncDir: "",
    ...(settings.saveVault ?? {}),
  };
  const rpc = settings.discordRpc ?? {
    enabled: true,
    showFps: true,
    showMenuStatus: true,
    clientId: "1326598014764912721",
  };

  const refreshSyncStatus = async () => {
    if (!isTauriRuntime()) return;
    setVaultSyncChecking(true);
    try {
      const st = await api.checkVaultSyncStatus();
      setVaultSyncStatus(st);
      if (st.health) setVaultHealth(st.health);
      setSelectedConflictIds((prev) => {
        const validIds = st.gameConflicts.map((c) => c.gameId);
        const kept = prev.filter((id) => validIds.includes(id));
        return kept.length > 0 ? kept : validIds;
      });
    } catch {
      setVaultSyncStatus(null);
      setSelectedConflictIds([]);
    } finally {
      setVaultSyncChecking(false);
    }
  };

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void api.getCaptureStatus().then(setCaptureStatus).catch(() => {});
    void api.getVaultConnectionHealth().then(setVaultHealth).catch(() => {});
    if (vault.enabled) {
      void refreshSyncStatus();
    } else {
      setVaultSyncStatus(null);
    }
    let unlisten: (() => void) | null = null;
    void safeListen<VaultConnectionHealth>("vault-health-changed", (health) => {
      setVaultHealth(health);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [cap.instantReplayEnabled, vault.enabled, vault.backend]);

  const formatConfigFileLabel = (file: string) => {
    switch (file) {
      case "settings.json":
        return isHu ? "Beállítások" : "Settings";
      case "games.json":
        return isHu ? "Játékkönyvtár" : "Game Library";
      case "bookmarks.json":
        return isHu ? "Könyvjelzők" : "Bookmarks";
      case "trophies.json":
        return isHu ? "Trófeák" : "Trophies";
      case "captured_media.json":
        return isHu ? "Médiatár lista" : "Media Index";
      default:
        return file;
    }
  };

  const handleTestVault = async () => {
    if (vaultTesting) return;
    setVaultTesting(true);
    setVaultMsg(null);
    try {
      const msg = await api.testSaveVault(vault);
      setVaultMsg({ ok: true, text: msg });
      pushToast({
        title: isHu ? "Sikeres tesztelés" : "Connection Test Succeeded",
        subtitle: msg,
        kind: "success",
      });
      if (vault.enabled) void refreshSyncStatus();
    } catch (e) {
      const errText = String(e);
      setVaultMsg({ ok: false, text: errText });
      pushToast({
        title: isHu ? "Sikertelen tesztelés" : "Connection Test Failed",
        subtitle: errText,
        kind: "warning",
      });
    } finally {
      setVaultTesting(false);
    }
  };

  const handleBackupNow = async () => {
    if (vaultBackingUp) return;
    setVaultBackingUp(true);
    try {
      const rec = await api.backupPrimeStationVault();
      await refreshSyncStatus();
      pushToast({
        title: isHu ? "Szinkronizálva a Vault-ba!" : "Synced to Save Vault!",
        subtitle: `${rec.backend.toUpperCase()} • ${Math.max(1, Math.round(rec.sizeBytes / 1024))} KB`,
        kind: "success",
      });
    } catch (e) {
      pushToast({
        title: isHu ? "Szinkronizálási hiba" : "Sync Error",
        subtitle: String(e),
        kind: "warning",
      });
    } finally {
      setVaultBackingUp(false);
    }
  };

  const handleRestoreFromVault = async () => {
    if (vaultRestoring) return;
    setVaultRestoring(true);
    try {
      const restored = await api.restorePrimeStationVault();
      // Sync Zustand in-memory without re-writing settings.json to disk (keeps exact Vault hash!)
      usePrimeStore.setState({ settings: restored });
      await refreshSyncStatus();
      pushToast({
        title: isHu ? "Vault mentés visszaállítva!" : "Restored from Save Vault!",
        subtitle: isHu
          ? "A beállítások, profilok és trófeák letöltve."
          : "Settings, profiles, and trophies restored.",
        kind: "success",
      });
    } catch (e) {
      pushToast({
        title: isHu ? "Visszaállítási hiba" : "Restore Error",
        subtitle: String(e),
        kind: "warning",
      });
    } finally {
      setVaultRestoring(false);
    }
  };

  const handleBulkUploadSelected = async () => {
    if (bulkSyncRunning || !vaultSyncStatus) return;
    const targets = vaultSyncStatus.gameConflicts.filter((c) =>
      selectedConflictIds.includes(c.gameId),
    );
    if (targets.length === 0) return;
    setBulkSyncRunning(true);
    let okCount = 0;
    let errCount = 0;
    try {
      for (const gc of targets) {
        setBusyGameId(gc.gameId);
        try {
          await api.backupGameSavesVault(gc.gameId);
          okCount += 1;
        } catch {
          errCount += 1;
        }
      }
      await refreshSyncStatus();
      pushToast({
        title: isHu
          ? `Tömeges feltöltés kész (${okCount}/${targets.length})`
          : `Bulk Upload Complete (${okCount}/${targets.length})`,
        subtitle:
          errCount > 0
            ? isHu
              ? `${errCount} játék mentése sikertelen volt.`
              : `${errCount} game saves failed.`
            : isHu
              ? "A kijelölt játékmentések szinkronizálva lettek a Vault-tal."
              : "Selected game saves are now synced with Save Vault.",
        kind: errCount > 0 && okCount === 0 ? "warning" : "success",
      });
    } finally {
      setBusyGameId(null);
      setBulkSyncRunning(false);
    }
  };

  const handleBulkDownloadSelected = async () => {
    if (bulkSyncRunning || !vaultSyncStatus) return;
    const targets = vaultSyncStatus.gameConflicts.filter(
      (c) => selectedConflictIds.includes(c.gameId) && c.state !== "not_synced",
    );
    if (targets.length === 0) return;
    setBulkSyncRunning(true);
    let okCount = 0;
    let errCount = 0;
    try {
      for (const gc of targets) {
        setBusyGameId(gc.gameId);
        try {
          await api.restoreGameSavesVault(gc.gameId);
          okCount += 1;
        } catch {
          errCount += 1;
        }
      }
      await refreshSyncStatus();
      pushToast({
        title: isHu
          ? `Tömeges letöltés kész (${okCount}/${targets.length})`
          : `Bulk Download Complete (${okCount}/${targets.length})`,
        subtitle:
          errCount > 0
            ? isHu
              ? `${errCount} játék visszaállítása sikertelen volt.`
              : `${errCount} game restores failed.`
            : isHu
              ? "A kijelölt Vault mentések letöltve és szinkronizálva."
              : "Selected Vault saves have been restored and synced.",
        kind: errCount > 0 && okCount === 0 ? "warning" : "success",
      });
    } finally {
      setBusyGameId(null);
      setBulkSyncRunning(false);
    }
  };

  const handleBackupAllGameSaves = async () => {
    if (vaultSavesBackingUp) return;
    setVaultSavesBackingUp(true);
    try {
      const recs = await api.backupAllGameSavesVault();
      await refreshSyncStatus();
      pushToast({
        title: isHu
          ? `Játékmentések szinkronizálva (${recs.length} játék)`
          : `Game Saves Synced (${recs.length} games)`,
        subtitle:
          recs.length === 0
            ? isHu
              ? "Nem található automatikusan felismerhető helyi mentésmappa."
              : "No auto-detectable local game save folders were found."
            : recs.map((r) => r.gameTitle).filter(Boolean).slice(0, 3).join(", "),
        kind: recs.length > 0 ? "success" : "info",
      });
    } catch (e) {
      pushToast({
        title: isHu ? "Játékmentés szinkronizálási hiba" : "Game Save Sync Error",
        subtitle: String(e),
        kind: "warning",
      });
    } finally {
      setVaultSavesBackingUp(false);
    }
  };

  const editVaultField = (
    field: keyof typeof vault,
    title: string,
    initialValue: string,
    placeholder?: string,
    isPassword = false,
  ) => {
    openVirtualKeyboard({
      title,
      initialValue,
      placeholder,
      mode: isPassword ? "password" : "text",
      onSubmit: (val) => {
        void updateSettings({
          saveVault: { ...vault, [field]: val },
        });
      },
    });
  };

  return (
    <div className="space-y-6">
      {/* 1. Multi-User Profiles */}
      <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <div>
            <h3 className="text-base font-bold text-white flex items-center gap-2">
              <Users className="w-4 h-4 text-sky-400" />
              <span>
                {isHu
                  ? `Felhasználói Profilok (${(settings.profiles ?? []).length})`
                  : `Multi-User Profiles (${(settings.profiles ?? []).length})`}
              </span>
            </h3>
            <p className="text-xs text-white/55 mt-0.5">
              {isHu
                ? "Külön avatar, téma, kontroller LED szín és hangerő minden családtagnak vagy vendégnek."
                : "Separate avatar, accent color, controller LED lightbar, and speaker volume per player."}
            </p>
          </div>
          <button
            onClick={() => {
              ps5Audio.playSelect();
              setProfileSwitcherOpen(true);
            }}
            className="px-4 py-2 rounded-full bg-white text-slate-950 hover:bg-sky-100 text-xs font-bold cursor-pointer transition"
          >
            {isHu ? "Profilok kezelése / Váltás" : "Manage / Switch Profiles"}
          </button>
        </div>

        <ToggleButtonRow
          title={
            isHu
              ? "Profilválasztó megjelenítése indításkor (2+ profilnál)"
              : "Show Profile Picker on Startup (when 2+ profiles exist)"
          }
          checked={settings.showProfilePickerOnBoot ?? true}
          onToggle={() =>
            void updateSettings({
              showProfilePickerOnBoot: !(settings.showProfilePickerOnBoot ?? true),
            })
          }
        />
      </div>

      {/* 2. Screenshot + Instant Replay (NVENC / AMF) */}
      <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <div>
            <h3 className="text-base font-bold text-white flex items-center gap-2">
              <Camera className="w-4 h-4 text-sky-400" />
              <span>
                {isHu
                  ? "Screenshot & Instant Replay (NVENC / AMF)"
                  : "Screenshot & Instant Replay (NVENC / AMF)"}
              </span>
            </h3>
            <p className="text-xs text-white/55 mt-0.5">
              {isHu
                ? "Share / Create rövid nyomás = 4K Screenshot • Hosszú nyomás = utolsó 30–60 mp klip mentése."
                : "Share / Create short press = 4K Screenshot • Long press = save last 30–60s video clip."}
            </p>
          </div>
          {captureStatus && (
            <div className="flex items-center gap-2 flex-wrap">
              <span
                className={`px-2.5 py-1 rounded-full text-[10px] font-bold border ${
                  captureStatus.ffmpegAvailable
                    ? "bg-emerald-500/18 text-emerald-200 border-emerald-400/35"
                    : "bg-amber-500/18 text-amber-200 border-amber-400/35"
                }`}
              >
                {captureStatus.ffmpegAvailable
                  ? `FFmpeg OK • ${captureStatus.encoder}`
                  : isHu
                    ? "FFmpeg hiányzik (automatikusan települ)"
                    : "FFmpeg missing (auto-installs)"}
              </span>
              {!captureStatus.ffmpegAvailable && (
                <button
                  disabled={installingFfmpeg}
                  onClick={async () => {
                    ps5Audio.playSelect();
                    setInstallingFfmpeg(true);
                    try {
                      const msg = await api.installFfmpeg();
                      pushToast({
                        title: isHu ? "FFmpeg telepítve!" : "FFmpeg Installed!",
                        subtitle: msg,
                        kind: "success",
                      });
                      const st = await api.getCaptureStatus();
                      setCaptureStatus(st);
                    } catch (e) {
                      pushToast({
                        title: isHu ? "FFmpeg telepítési hiba" : "FFmpeg Install Error",
                        subtitle: String(e),
                        kind: "warning",
                      });
                    } finally {
                      setInstallingFfmpeg(false);
                    }
                  }}
                  className="px-3 py-1 rounded-full bg-sky-400 hover:bg-sky-300 text-slate-950 text-[11px] font-extrabold cursor-pointer transition"
                >
                  {installingFfmpeg
                    ? isHu
                      ? "Telepítés..."
                      : "Installing..."
                    : isHu
                      ? "FFmpeg telepítése most"
                      : "Install FFmpeg Now"}
                </button>
              )}
            </div>
          )}
        </div>

        <ToggleButtonRow
          title={isHu ? "Screenshot rögzítés (Alap: BE)" : "Screenshot Capture (Default: ON)"}
          desc={
            isHu
              ? "Becsúszó értesítéssel és automatikus Médiatár mentéssel minden játék oldalán."
              : "Instant screenshot capture with slide-in notification and per-game Media Gallery."
          }
          checked={cap.screenshotEnabled}
          onToggle={() =>
            void updateSettings({ capture: { ...cap, screenshotEnabled: !cap.screenshotEnabled } })
          }
        />

        {cap.screenshotEnabled && (
          <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
            {/* Screenshot Target Resolution */}
            <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 space-y-2">
              <p className="text-xs font-semibold text-white/75">
                {isHu ? "Screenshot felbontás" : "Screenshot Resolution"}
              </p>
              <div className="flex gap-1.5 flex-wrap">
                {(
                  [
                    { id: "native", hu: "Eredeti", en: "Native" },
                    { id: "1080p", hu: "1920×1080", en: "1920×1080" },
                    { id: "1440p", hu: "2560×1440", en: "2560×1440" },
                  ] as const
                ).map((opt) => (
                  <button
                    key={opt.id}
                    onClick={() => {
                      ps5Audio.playSelect();
                      void updateSettings({
                        capture: { ...cap, screenshotResolution: opt.id },
                      });
                    }}
                    className={`px-3 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer ${
                      (cap.screenshotResolution || "native") === opt.id
                        ? "bg-white text-slate-950"
                        : "bg-white/10 text-white/80 hover:bg-white/20"
                    }`}
                  >
                    {isHu ? opt.hu : opt.en}
                  </button>
                ))}
              </div>
            </div>

            {/* Screenshot Format */}
            <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 space-y-2">
              <p className="text-xs font-semibold text-white/75">
                {isHu ? "Kimeneti formátum" : "Output Format"}
              </p>
              <div className="flex gap-1.5">
                {(["png", "jpg", "bmp"] as const).map((fmt) => (
                  <button
                    key={fmt}
                    onClick={() => {
                      ps5Audio.playSelect();
                      void updateSettings({
                        capture: { ...cap, screenshotFormat: fmt },
                      });
                    }}
                    className={`flex-1 py-1.5 rounded-xl text-[11px] font-bold uppercase cursor-pointer ${
                      (cap.screenshotFormat || "png") === fmt
                        ? "bg-white text-slate-950"
                        : "bg-white/10 text-white/80 hover:bg-white/20"
                    }`}
                  >
                    {fmt}
                  </button>
                ))}
              </div>
            </div>

            {/* JPG Quality Slider */}
            <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 space-y-2">
              <div className="flex items-center justify-between text-xs">
                <span className="font-semibold text-white/75">
                  {isHu ? "JPG minőség" : "JPG Quality"}
                </span>
                <span className="font-bold text-sky-300 tabular-nums">
                  {(cap.screenshotFormat || "png") === "jpg"
                    ? `${cap.screenshotJpgQuality ?? 92}%`
                    : isHu
                      ? "Veszteségmentes"
                      : "Lossless"}
                </span>
              </div>
              <input
                type="range"
                min={50}
                max={100}
                step={2}
                disabled={(cap.screenshotFormat || "png") !== "jpg"}
                value={cap.screenshotJpgQuality ?? 92}
                onChange={(e) =>
                  void updateSettings({
                    capture: { ...cap, screenshotJpgQuality: Number(e.target.value) },
                  })
                }
                className="w-full accent-sky-400 disabled:opacity-35"
              />
            </div>
          </div>
        )}

        <ToggleButtonRow
          title={
            isHu
              ? "Instant Replay háttér-puffer / DVR (Alap: KI)"
              : "Instant Replay Rolling DVR Buffer (Default: OFF)"
          }
          desc={
            isHu
              ? "Hardveres NVENC/AMF/QSV kódolás (~1% terhelés), testreszabható felbontással, bitrátával és RAM / Lemez gyorsítótárral."
              : "Hardware NVENC/AMF/QSV encoding (~1% overhead) with custom resolution, bitrate, and RAM or Disk cache."
          }
          checked={cap.instantReplayEnabled}
          onToggle={() =>
            void updateSettings({
              capture: { ...cap, instantReplayEnabled: !cap.instantReplayEnabled },
            })
          }
        />

        {cap.instantReplayEnabled && (
          <div className="space-y-3 pt-1">
            {/* Resolution + Framerate Preset Matrix */}
            <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 space-y-2">
              <p className="text-xs font-semibold text-white/75 flex items-center gap-1.5">
                <Film className="w-3.5 h-3.5 text-fuchsia-300" />
                <span>
                  {isHu ? "Videó felbontás és képfrissítés (FPS)" : "Video Resolution & Framerate"}
                </span>
              </p>
              <div className="flex flex-wrap gap-1.5">
                {(
                  [
                    { id: "native", label: isHu ? "Forrás követése (Natív)" : "Match Source (Native)" },
                    { id: "1080p30", label: "1080p 30" },
                    { id: "1080p60", label: "1080p 60" },
                    { id: "1080p120", label: "1080p 120" },
                    { id: "1440p30", label: "1440p 30" },
                    { id: "1440p60", label: "1440p 60" },
                    { id: "1440p120", label: "1440p 120" },
                    { id: "2160p30", label: "2160p 30" },
                    { id: "2160p60", label: "2160p 60 (4K)" },
                    { id: "2160p120", label: "2160p 120 (4K)" },
                  ] as const
                ).map((q) => {
                  const active =
                    cap.replayQuality === q.id ||
                    (q.id === "2160p60" && cap.replayQuality === "4k60");
                  return (
                    <button
                      key={q.id}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({ capture: { ...cap, replayQuality: q.id } });
                      }}
                      className={`px-3 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                        active
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {q.label}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
              {/* Bitrate Config (Auto: 1080p60=8.5M, 4K60=50M + Manual Override) */}
              <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 space-y-2">
                <div className="flex items-center justify-between text-xs">
                  <span className="font-semibold text-white/75">
                    {isHu ? "Bitráta (H.264)" : "Video Bitrate (H.264)"}
                  </span>
                  <span className="font-bold text-sky-300 tabular-nums">
                    {(cap.replayBitrateMbps ?? 0) <= 0
                      ? `Auto (${recommendedReplayMbps} Mbit/s)`
                      : `${cap.replayBitrateMbps} Mbit/s`}
                  </span>
                </div>
                <div className="flex gap-1.5 flex-wrap">
                  {[0, 8.5, 18, 30, 50, 80].map((m) => (
                    <button
                      key={m}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          capture: { ...cap, replayBitrateMbps: m },
                        });
                      }}
                      className={`px-2.5 py-1 rounded-lg text-[10px] font-bold cursor-pointer ${
                        Math.abs((cap.replayBitrateMbps ?? 0) - m) < 0.1
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {m === 0 ? "Auto" : `${m}M`}
                    </button>
                  ))}
                </div>
                <input
                  type="range"
                  min={4}
                  max={100}
                  step={0.5}
                  value={
                    (cap.replayBitrateMbps ?? 0) <= 0
                      ? recommendedReplayMbps
                      : cap.replayBitrateMbps
                  }
                  onChange={(e) =>
                    void updateSettings({
                      capture: { ...cap, replayBitrateMbps: Number(e.target.value) },
                    })
                  }
                  className="w-full accent-sky-400"
                />
              </div>

              {/* Clip Length + HW Encoder */}
              <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 space-y-2.5">
                <div className="space-y-1.5">
                  <p className="text-xs font-semibold text-white/75">
                    {isHu ? "Klip hossza" : "Clip Length"}
                  </p>
                  <div className="flex gap-2">
                    {[30, 60].map((sec) => (
                      <button
                        key={sec}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({ capture: { ...cap, replayDurationSecs: sec } });
                        }}
                        className={`flex-1 py-1.5 rounded-xl text-xs font-bold cursor-pointer ${
                          cap.replayDurationSecs === sec
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {sec} {isHu ? "mp" : "s"}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="space-y-1.5">
                  <p className="text-xs font-semibold text-white/75">
                    {isHu ? "Kódoló motor (HW / CPU)" : "Encoder Engine (HW / CPU)"}
                  </p>
                  <div className="flex gap-1 flex-wrap">
                    {(
                      [
                        { id: "auto", label: "Auto" },
                        { id: "nvenc", label: "NVENC (NVIDIA)" },
                        { id: "amf", label: "AMF (AMD)" },
                        { id: "qsv", label: "QSV (Intel)" },
                        { id: "cpu", label: "CPU (x264/x265)" },
                      ] as const
                    ).map((enc) => (
                      <button
                        key={enc.id}
                        onClick={() => {
                          ps5Audio.playSelect();
                          const nextCodec =
                            enc.id === "cpu" && cap.replayCodec === "av1"
                              ? "h264"
                              : cap.replayCodec || "h264";
                          void updateSettings({
                            capture: { ...cap, replayEncoder: enc.id, replayCodec: nextCodec },
                          });
                        }}
                        className={`px-2 py-1 rounded-lg text-[10px] font-bold cursor-pointer ${
                          cap.replayEncoder === enc.id
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {enc.label}
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              {/* Dynamic Codec, Preset & Rate Control tailored to Selected Encoder */}
              <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 space-y-2.5 md:col-span-3">
                <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
                  {/* Codec Options */}
                  <div className="space-y-1.5">
                    <p className="text-xs font-semibold text-white/75">
                      {cap.replayEncoder === "nvenc"
                        ? isHu
                          ? "NVIDIA NVENC Kodek"
                          : "NVIDIA NVENC Codec"
                        : cap.replayEncoder === "amf"
                          ? isHu
                            ? "AMD AMF Kodek"
                            : "AMD AMF Codec"
                          : cap.replayEncoder === "qsv"
                            ? isHu
                              ? "Intel QuickSync Kodek"
                              : "Intel QuickSync Codec"
                            : cap.replayEncoder === "cpu"
                              ? isHu
                                ? "CPU Szoftveres Kodek"
                                : "CPU Software Codec"
                              : isHu
                                ? "Videó kodek"
                                : "Video Codec"}
                    </p>
                    <div className="flex gap-1.5 flex-wrap">
                      {(cap.replayEncoder === "cpu"
                        ? ([
                            { id: "h264", label: "x264 (H.264)" },
                            { id: "hevc", label: "x265 (H.265)" },
                          ] as const)
                        : ([
                            {
                              id: "h264",
                              label:
                                cap.replayEncoder === "nvenc"
                                  ? "H.264 (h264_nvenc)"
                                  : cap.replayEncoder === "amf"
                                    ? "H.264 (h264_amf)"
                                    : cap.replayEncoder === "qsv"
                                      ? "H.264 (h264_qsv)"
                                      : "H.264",
                            },
                            {
                              id: "hevc",
                              label:
                                cap.replayEncoder === "nvenc"
                                  ? "HEVC / H.265 (hevc_nvenc)"
                                  : cap.replayEncoder === "amf"
                                    ? "HEVC (hevc_amf)"
                                    : cap.replayEncoder === "qsv"
                                      ? "HEVC (hevc_qsv)"
                                      : "H.265 / HEVC",
                            },
                            {
                              id: "av1",
                              label:
                                cap.replayEncoder === "nvenc"
                                  ? "AV1 (RTX 40+)"
                                  : "AV1",
                            },
                          ] as const)
                      ).map((c) => (
                        <button
                          key={c.id}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({
                              capture: { ...cap, replayCodec: c.id },
                            });
                          }}
                          className={`px-2.5 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer ${
                            (cap.replayCodec || "h264") === c.id
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {c.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* Granular Per-Encoder Preset (matches Live Stream controls: p1..p7, ultrafast..medium, etc.) */}
                  {(() => {
                    const encKey =
                      cap.replayEncoder === "cpu" ||
                      cap.replayEncoder === "amf" ||
                      cap.replayEncoder === "qsv"
                        ? cap.replayEncoder
                        : "nvenc";
                    const presetOpts =
                      encKey === "cpu"
                        ? [
                            { id: "ultrafast", label: isHu ? "ultrafast (★)" : "ultrafast (★)" },
                            { id: "superfast", label: "superfast" },
                            { id: "veryfast", label: "veryfast" },
                            { id: "faster", label: "faster" },
                            { id: "fast", label: "fast" },
                            { id: "medium", label: "medium" },
                          ]
                        : encKey === "amf"
                          ? [
                              { id: "speed", label: isHu ? "Speed (★ Gyors)" : "Speed (★ Fast)" },
                              { id: "balanced", label: isHu ? "Balanced" : "Balanced" },
                              { id: "quality", label: isHu ? "Quality" : "Quality" },
                            ]
                          : encKey === "qsv"
                            ? [
                                { id: "veryfast", label: "veryfast (★)" },
                                { id: "faster", label: "faster" },
                                { id: "fast", label: "fast" },
                                { id: "medium", label: "medium" },
                              ]
                            : [
                                { id: "p1", label: isHu ? "p1 (Leggyorsabb)" : "p1 (Fastest)" },
                                { id: "p2", label: isHu ? "p2 (★ Ajánlott)" : "p2 (★ Rec)" },
                                { id: "p3", label: "p3" },
                                { id: "p4", label: isHu ? "p4 (Kiegyensúlyozott)" : "p4 (Balanced)" },
                                { id: "p5", label: "p5" },
                                { id: "p6", label: isHu ? "p6 (Minőség)" : "p6 (Quality)" },
                                { id: "p7", label: "p7 (HQ)" },
                              ];
                    const tuneOpts =
                      encKey === "cpu"
                        ? [
                            { id: "zerolatency", label: isHu ? "zerolatency (★)" : "zerolatency (★)" },
                            { id: "fastdecode", label: "fastdecode" },
                            { id: "film", label: "film" },
                            { id: "animation", label: "animation" },
                            { id: "none", label: isHu ? "Nincs" : "None" },
                          ]
                        : encKey === "amf"
                          ? [
                              { id: "ultralowlatency", label: "Ultra Low Latency (★)" },
                              { id: "lowlatency", label: "Low Latency" },
                              { id: "transcoding", label: "Transcoding" },
                            ]
                          : encKey === "qsv"
                            ? [
                                { id: "low_power", label: "Low Power (★)" },
                                { id: "normal", label: "Normal" },
                              ]
                            : [
                                { id: "ull", label: "ULL (Ultra Low Latency)" },
                                { id: "ll", label: isHu ? "LL (★ Low Latency)" : "LL (★ Low Latency)" },
                                { id: "hq", label: isHu ? "HQ (Magas minőség)" : "HQ (High Quality)" },
                              ];
                    const activePreset =
                      cap.replayPreset === "fast"
                        ? encKey === "cpu"
                          ? "ultrafast"
                          : encKey === "amf"
                            ? "speed"
                            : encKey === "qsv"
                              ? "veryfast"
                              : "p2"
                        : cap.replayPreset === "balanced"
                          ? encKey === "cpu"
                            ? "veryfast"
                            : encKey === "amf"
                              ? "balanced"
                              : encKey === "qsv"
                                ? "faster"
                                : "p4"
                          : cap.replayPreset === "quality"
                            ? encKey === "cpu"
                              ? "fast"
                              : encKey === "amf"
                                ? "quality"
                                : encKey === "qsv"
                                  ? "medium"
                                  : "p6"
                            : cap.replayPreset || presetOpts[0].id;
                    const activeTune = tuneOpts.some((t) => t.id === cap.replayTune)
                      ? cap.replayTune
                      : encKey === "nvenc"
                        ? "ll"
                        : tuneOpts[0].id;
                    return (
                      <>
                        <div className="space-y-1.5">
                          <p className="text-xs font-semibold text-white/75">
                            {encKey === "cpu"
                              ? "CPU Preset (x264 / x265)"
                              : `${encKey.toUpperCase()} Preset`}
                          </p>
                          <div className="flex gap-1.5 flex-wrap">
                            {presetOpts.map((p) => (
                              <button
                                key={p.id}
                                onClick={() => {
                                  ps5Audio.playSelect();
                                  void updateSettings({
                                    capture: { ...cap, replayPreset: p.id },
                                  });
                                }}
                                className={`px-2.5 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer ${
                                  activePreset === p.id
                                    ? "bg-white text-slate-950"
                                    : "bg-white/10 text-white/80 hover:bg-white/20"
                                }`}
                              >
                                {p.label}
                              </button>
                            ))}
                          </div>
                        </div>

                        <div className="space-y-1.5">
                          <p className="text-xs font-semibold text-white/75">
                            {encKey === "cpu"
                              ? isHu
                                ? "CPU Tune / Késleltetés"
                                : "CPU Tune"
                              : encKey === "amf"
                                ? "AMF Usage"
                                : encKey === "qsv"
                                  ? "QSV Mode"
                                  : isHu
                                    ? "NVENC Tune (Késleltetés / Minőség)"
                                    : "NVENC Tune (Latency / Quality)"}
                          </p>
                          <div className="flex gap-1.5 flex-wrap">
                            {tuneOpts.map((t) => (
                              <button
                                key={t.id}
                                onClick={() => {
                                  ps5Audio.playSelect();
                                  void updateSettings({
                                    capture: { ...cap, replayTune: t.id },
                                  });
                                }}
                                className={`px-2.5 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer ${
                                  activeTune === t.id
                                    ? "bg-white text-slate-950"
                                    : "bg-white/10 text-white/80 hover:bg-white/20"
                                }`}
                              >
                                {t.label}
                              </button>
                            ))}
                          </div>
                        </div>

                        {encKey === "cpu" && (
                          <div className="space-y-1.5">
                            <p className="text-xs font-semibold text-white/75">
                              {isHu ? "CPU kódoló szálak" : "CPU Encoder Threads"}
                            </p>
                            <div className="flex gap-1.5 flex-wrap">
                              {[0, 2, 4, 6, 8, 12].map((th) => (
                                <button
                                  key={th}
                                  onClick={() => {
                                    ps5Audio.playSelect();
                                    void updateSettings({
                                      capture: { ...cap, replayCpuThreads: th },
                                    });
                                  }}
                                  className={`px-2.5 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer ${
                                    (cap.replayCpuThreads ?? 4) === th
                                      ? "bg-white text-slate-950"
                                      : "bg-white/10 text-white/80 hover:bg-white/20"
                                  }`}
                                >
                                  {th === 0 ? "Auto" : `${th}`}
                                </button>
                              ))}
                            </div>
                          </div>
                        )}
                      </>
                    );
                  })()}

                  {/* Rate Control + Keyframe Interval */}
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                    <div className="space-y-1.5">
                      <p className="text-xs font-semibold text-white/75">
                        {isHu ? "Bitráta vezérlés (Rate Control)" : "Rate Control"}
                      </p>
                      <div className="flex gap-1.5">
                        {(
                          [
                            { id: "cbr", label: isHu ? "CBR (★)" : "CBR (★)" },
                            { id: "vbr", label: "VBR" },
                            { id: "cqp", label: cap.replayEncoder === "cpu" ? "CRF" : "CQP" },
                          ] as const
                        ).map((rc) => (
                          <button
                            key={rc.id}
                            onClick={() => {
                              ps5Audio.playSelect();
                              void updateSettings({
                                capture: { ...cap, replayRateControl: rc.id },
                              });
                            }}
                            className={`flex-1 py-1.5 px-2 rounded-xl text-[11px] font-bold cursor-pointer ${
                              (cap.replayRateControl || "cbr") === rc.id
                                ? "bg-white text-slate-950"
                                : "bg-white/10 text-white/80 hover:bg-white/20"
                            }`}
                          >
                            {rc.label}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div className="space-y-1.5">
                      <p className="text-xs font-semibold text-white/75">
                        {isHu ? "Kulcskocka / GOP" : "Keyframe / GOP"}
                      </p>
                      <div className="flex gap-1.5">
                        {([1, 2] as const).map((kf) => (
                          <button
                            key={kf}
                            onClick={() => {
                              ps5Audio.playSelect();
                              void updateSettings({
                                capture: { ...cap, replayKeyframeSec: kf },
                              });
                            }}
                            className={`flex-1 py-1.5 px-2 rounded-xl text-[11px] font-bold cursor-pointer ${
                              (cap.replayKeyframeSec ?? 2) === kf
                                ? "bg-white text-slate-950"
                                : "bg-white/10 text-white/80 hover:bg-white/20"
                            }`}
                          >
                            {kf === 1
                              ? isHu
                                ? "1 mp (Pontos)"
                                : "1s (Tight)"
                              : isHu
                                ? "2 mp (★ Ajánlott)"
                                : "2s (★ Rec)"}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>
                </div>

                {/* System / Game Audio Recording (Native WASAPI Loopback -> AAC 48kHz Stereo) */}
                <div className="pt-2.5 border-t border-white/10 grid grid-cols-1 md:grid-cols-2 gap-3 items-center">
                  <button
                    onClick={() => {
                      ps5Audio.playSelect();
                      void updateSettings({
                        capture: {
                          ...cap,
                          replayAudioEnabled: !(cap.replayAudioEnabled ?? true),
                        },
                      });
                    }}
                    className="p-3 rounded-xl bg-white/[0.04] hover:bg-white/[0.09] border border-white/10 flex items-center justify-between gap-3 text-left transition cursor-pointer"
                  >
                    <div className="min-w-0">
                      <p className="text-xs font-bold text-white">
                        {isHu
                          ? "Játék- és rendszerhang rögzítése (WASAPI)"
                          : "Record Game & System Audio (WASAPI)"}
                      </p>
                      <p className="text-[11px] text-white/55 mt-0.5 leading-snug">
                        {isHu
                          ? "Automatikus 48 kHz sztereó rögzítés (5.1/7.1 downmix + eszközváltás-követés)."
                          : "Automatic 48 kHz stereo capture (5.1/7.1 downmix + follows output switches)."}
                      </p>
                    </div>
                    <span
                      className={`w-11 h-6 rounded-full p-0.5 transition shrink-0 flex items-center ${
                        (cap.replayAudioEnabled ?? true)
                          ? "bg-sky-500 justify-end"
                          : "bg-white/20 justify-start"
                      }`}
                    >
                      <span className="w-5 h-5 rounded-full bg-white shadow" />
                    </span>
                  </button>

                  {(cap.replayAudioEnabled ?? true) && (
                    <div className="space-y-1.5">
                      <p className="text-xs font-semibold text-white/75">
                        {isHu ? "Hang bitráta (AAC 48 kHz Sztereó)" : "Audio Bitrate (AAC 48 kHz Stereo)"}
                      </p>
                      <div className="flex gap-1.5 flex-wrap">
                        {([128, 192, 256, 320] as const).map((kbps) => (
                          <button
                            key={kbps}
                            onClick={() => {
                              ps5Audio.playSelect();
                              void updateSettings({
                                capture: { ...cap, replayAudioBitrateKbps: kbps },
                              });
                            }}
                            className={`flex-1 py-1.5 px-2.5 rounded-xl text-[11px] font-bold cursor-pointer ${
                              (cap.replayAudioBitrateKbps ?? 192) === kbps
                                ? "bg-white text-slate-950"
                                : "bg-white/10 text-white/80 hover:bg-white/20"
                            }`}
                          >
                            {kbps === 192 ? `${kbps}k (★)` : `${kbps}k`}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              </div>

              {/* DVR Cache Mode (RAM vs Disk) + Max Cache Size */}
              <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 space-y-2.5">
                <div className="space-y-1.5">
                  <p className="text-xs font-semibold text-white/75">
                    {isHu ? "DVR gyorsítótár helye" : "DVR Cache Location"}
                  </p>
                  <div className="flex gap-1.5">
                    {(
                      [
                        { id: "disk", hu: "Lemez (SSD)", en: "Disk (SSD)" },
                        { id: "ram", hu: "RAM (Memória)", en: "RAM (Memory)" },
                      ] as const
                    ).map((cm) => (
                      <button
                        key={cm.id}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({ capture: { ...cap, replayCacheMode: cm.id } });
                        }}
                        className={`flex-1 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer ${
                          (cap.replayCacheMode || "disk") === cm.id
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {isHu ? cm.hu : cm.en}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between text-[11px]">
                    <span className="text-white/75 font-semibold">
                      {isHu ? "Max cache méret" : "Max Cache Size"}
                    </span>
                    <span className="text-sky-300 font-bold tabular-nums">
                      {cap.replayCacheMaxMb ?? 512} MB
                    </span>
                  </div>
                  <div className="flex gap-1 flex-wrap">
                    {[256, 512, 1024, 2048, 4096].map((mb) => (
                      <button
                        key={mb}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({ capture: { ...cap, replayCacheMaxMb: mb } });
                        }}
                        className={`px-2 py-1 rounded-lg text-[10px] font-bold cursor-pointer ${
                          (cap.replayCacheMaxMb ?? 512) === mb
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {mb >= 1024 ? `${mb / 1024} GB` : `${mb}M`}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* Unified Local Vault Folder Selector (Saves, Screenshots, DVR & Remote Vault Offline Substitute) */}
        <div className="p-3.5 rounded-2xl bg-black/25 border border-white/10 flex items-center justify-between gap-3 flex-wrap">
          <div className="min-w-0 flex-1 space-y-0.5">
            <p className="text-xs font-semibold text-white/85 flex items-center gap-1.5">
              <HardDrive className="w-3.5 h-3.5 text-sky-400 shrink-0" />
              <span>
                {isHu
                  ? "Helyi Vault mappa (Mentések, Screenshot, DVR & Távoli Vault tartalék)"
                  : "Local Vault Folder (Saves, Screenshots, DVR & Remote Vault Fallback)"}
              </span>
            </p>
            <p className="text-[11px] font-mono text-sky-200/85 truncate">
              {vault.localVaultDir && vault.localVaultDir.trim().length > 0
                ? vault.localVaultDir
                : vaultHealth?.localVaultDir ||
                  (isHu
                    ? "Alapértelmezett (%LOCALAPPDATA%\\PrimeStation\\profiles)"
                    : "Default (%LOCALAPPDATA%\\PrimeStation\\profiles)")}
            </p>
            <p className="text-[11px] text-white/50">
              {isHu
                ? "Ide mentődnek a játékmentések, konfigurációk, képernyőképek és DVR felvételek is. Ha a távoli Save Vault nem elérhető, ez a mappa helyettesíti automatikusan. A tallózóban új mappát is létrehozhatsz (R1)."
                : "Game saves, config backups, screenshots, and DVR clips are all saved here. Whenever the remote Save Vault is unreachable, this folder automatically substitutes for it. You can also create a new folder in the browser (R1)."}
            </p>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <button
              onClick={() => {
                ps5Audio.playSelect();
                openFileBrowser({
                  title: isHu
                    ? "Helyi Vault mappa kiválasztása"
                    : "Choose Local Vault Folder",
                  mode: "folder",
                  initialPath: vault.localVaultDir || undefined,
                  onSelect: async (dir) => {
                    try {
                      const res = isTauriRuntime()
                        ? await api.setLocalVaultDir(dir, true)
                        : { path: dir, migratedFiles: 0 };
                      await updateSettings({
                        saveVault: { ...vault, localVaultDir: dir },
                        capture: { ...cap, mediaDir: "" },
                      });
                      if (isTauriRuntime()) {
                        void api.getVaultConnectionHealth().then(setVaultHealth).catch(() => {});
                      }
                      pushToast({
                        title: isHu ? "Helyi Vault mappa beállítva" : "Local Vault Folder Updated",
                        subtitle:
                          res.migratedFiles > 0
                            ? isHu
                              ? `${res.path} (${res.migratedFiles} fájl átmásolva)`
                              : `${res.path} (${res.migratedFiles} file(s) migrated)`
                            : res.path,
                        kind: "success",
                      });
                    } catch (e) {
                      pushToast({
                        title: isHu ? "Helyi Vault hiba" : "Local Vault Error",
                        subtitle: String(e),
                        kind: "warning",
                      });
                    }
                  },
                });
              }}
              className="h-9 px-4 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-white text-xs font-bold cursor-pointer transition"
            >
              {isHu ? "Mappa tallózása" : "Browse Folder"}
            </button>
            {vault.localVaultDir && vault.localVaultDir.trim().length > 0 && (
              <button
                onClick={async () => {
                  ps5Audio.playSelect();
                  if (isTauriRuntime()) {
                    await api.setLocalVaultDir("", true).catch(() => {});
                    void api.getVaultConnectionHealth().then(setVaultHealth).catch(() => {});
                  }
                  await updateSettings({
                    saveVault: { ...vault, localVaultDir: "" },
                    capture: { ...cap, mediaDir: "" },
                  });
                  pushToast({
                    title: isHu ? "Alapértelmezett helyi Vault visszaállítva" : "Default Local Vault Restored",
                    kind: "info",
                  });
                }}
                className="h-9 px-3.5 rounded-full bg-white/8 hover:bg-rose-500/30 text-white/75 hover:text-rose-200 text-xs font-semibold cursor-pointer transition"
              >
                {isHu ? "Alapértelmezett" : "Reset Default"}
              </button>
            )}
          </div>
        </div>

        {/* Explicit Save & Apply Capture Settings Button (persists & applies immediately!) */}
        <div className="pt-2 border-t border-white/10 flex items-center justify-between gap-3 flex-wrap">
          <p className="text-[11px] text-white/55">
            {isHu
              ? "A módosítások azonnal érvényesülnek; a Mentés gombbal lemezre is rögzíted és frissíted a DVR státuszt."
              : "Changes take effect immediately; click Save & Apply to persist and refresh DVR status."}
          </p>
          <button
            disabled={savingCapture}
            onClick={async () => {
              ps5Audio.playSelect();
              setSavingCapture(true);
              try {
                await updateSettings({ capture: cap });
                if (isTauriRuntime()) {
                  const st = await api.getCaptureStatus();
                  setCaptureStatus(st);
                }
                pushToast({
                  title: isHu
                    ? "Rögzítési beállítások elmentve!"
                    : "Capture Settings Saved & Applied!",
                  subtitle: `${(cap.screenshotFormat || "png").toUpperCase()} (${cap.screenshotResolution || "native"}) • ${cap.replayQuality} • ${
                    (cap.replayBitrateMbps ?? 0) <= 0
                      ? `Auto (${recommendedReplayMbps} Mbit/s)`
                      : `${cap.replayBitrateMbps} Mbit/s`
                  } • ${(cap.replayCodec || "h264").toUpperCase()}`,
                  kind: "success",
                });
              } catch (e) {
                pushToast({
                  title: isHu ? "Mentési hiba" : "Save Error",
                  subtitle: String(e),
                  kind: "warning",
                });
              } finally {
                setSavingCapture(false);
              }
            }}
            className="h-10 px-5 rounded-full bg-emerald-400 hover:bg-emerald-300 text-slate-950 text-xs font-extrabold flex items-center gap-2 cursor-pointer transition shrink-0"
          >
            <Check className="w-4 h-4" />
            <span>
              {savingCapture
                ? isHu
                  ? "Mentés..."
                  : "Saving..."
                : isHu
                  ? "Beállítások mentése és alkalmazása"
                  : "Save & Apply Capture Settings"}
            </span>
          </button>
        </div>
      </div>

      {/* 3. Local Trophies / Achievements */}
      <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-base font-bold text-white flex items-center gap-2">
            <Trophy className="w-4 h-4 text-amber-400" />
            <span>
              {isHu ? "Helyi Trófea / Achievement Rendszer" : "Local Trophy / Achievement System"}
            </span>
          </h3>
        </div>
        <div className="p-3 rounded-xl bg-amber-500/12 border border-amber-400/30 text-amber-200 text-xs flex items-center gap-2">
          <ShieldAlert className="w-4 h-4 shrink-0" />
          <span>
            {isHu
              ? "Megjegyzés: Nem garantált, hogy minden játéknál működik — a játék által mentett helyi achievement fájloktól függ."
              : "Note: Not guaranteed to work with every game — depends on whether the game writes standard local achievement files."}
          </span>
        </div>
        <ToggleButtonRow
          title={isHu ? "Trófea követés engedélyezése" : "Enable Trophy Tracking"}
          checked={tr.enabled}
          onToggle={() => void updateSettings({ trophies: { ...tr, enabled: !tr.enabled } })}
        />
        {tr.enabled && (
          <>
            <ToggleButtonRow
              title={isHu ? "Becsúszó Trófea értesítés játék közben" : "Slide-in Trophy Toast Notification"}
              checked={tr.showToast}
              onToggle={() => void updateSettings({ trophies: { ...tr, showToast: !tr.showToast } })}
            />
            <ToggleButtonRow
              title={
                isHu
                  ? "Instant Replay készítése trófea szerzésekor (Alap: BE)"
                  : "Save Instant Replay on Trophy Unlock (Default: ON)"
              }
              desc={
                isHu
                  ? "Ha az Instant Replay (DVR) be van kapcsolva, minden megszerzett trófeánál automatikusan elmenti az utolsó másodperceket."
                  : "When Instant Replay (DVR) is enabled, automatically saves a replay clip whenever you unlock a trophy."
              }
              checked={tr.autoReplayOnUnlock ?? true}
              onToggle={() =>
                void updateSettings({
                  trophies: { ...tr, autoReplayOnUnlock: !(tr.autoReplayOnUnlock ?? true) },
                })
              }
            />
          </>
        )}
      </div>

      {/* 4. OLED Burn-in Protection */}
      <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
        <h3 className="text-base font-bold text-white flex items-center gap-2">
          <Tv className="w-4 h-4 text-emerald-400" />
          <span>{isHu ? "OLED Burn-in Védelem" : "OLED Burn-in Protection"}</span>
        </h3>
        <ToggleButtonRow
          title={isHu ? "OLED képernyő-védelem engedélyezése (Alap: KI)" : "Enable OLED Protection (Default: OFF)"}
          desc={
            isHu
              ? "Tétlenség után elhalványítja a menüt vagy mozgó tiszta fekete órára vált. Játék közben sosem aktiválódik."
              : "Dims static menus or activates a shifting pure-black OLED clock when idle. Never activates in-game."
          }
          checked={oled.enabled}
          onToggle={() =>
            void updateSettings({ oledProtection: { ...oled, enabled: !oled.enabled } })
          }
        />
        {oled.enabled && (
          <div className="flex items-center justify-between gap-3 flex-wrap px-1">
            <div className="flex items-center gap-2 flex-wrap">
              <span className="text-xs text-white/65 mr-1">
                {isHu ? "Tétlenségi idő:" : "Idle Delay:"}
              </span>
              {[3, 5, 10, 15].map((m) => (
                <button
                  key={m}
                  onClick={() => {
                    ps5Audio.playSelect();
                    void updateSettings({ oledProtection: { ...oled, idleMinutes: m } });
                  }}
                  className={`px-3 py-1.5 rounded-full text-xs font-bold cursor-pointer ${
                    oled.idleMinutes === m
                      ? "bg-white text-slate-950"
                      : "bg-white/10 text-white/80 hover:bg-white/20"
                  }`}
                >
                  {m} {isHu ? "perc" : "min"}
                </button>
              ))}
            </div>
            <div className="flex items-center gap-2">
              {(
                [
                  { id: "screensaver", hu: "Fekete OLED Kímélő", en: "Pure-Black Saver" },
                  { id: "dim", hu: "Csak halványítás", en: "Dim Only" },
                ] as const
              ).map((m) => (
                <button
                  key={m.id}
                  onClick={() => {
                    ps5Audio.playSelect();
                    void updateSettings({ oledProtection: { ...oled, mode: m.id } });
                  }}
                  className={`px-3.5 py-1.5 rounded-full text-xs font-bold cursor-pointer ${
                    oled.mode === m.id
                      ? "bg-emerald-400 text-slate-950"
                      : "bg-white/10 text-white/80 hover:bg-white/20"
                  }`}
                >
                  {isHu ? m.hu : m.en}
                </button>
              ))}
            </div>
          </div>
        )}
      </div>

      {/* 5. Save Vault (Local Data Pool + Remote Samba / FTP / Google Drive) */}
      <div className="p-5 rounded-2xl bg-gradient-to-br from-sky-500/12 via-indigo-500/8 to-black/35 border border-sky-400/25 space-y-4">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <div>
            <h3 className="text-base font-bold text-white flex items-center gap-2">
              <Cloud className="w-4 h-4 text-sky-400" />
              <span>
                {isHu
                  ? "Automatikus Mentés-Backup (Save Vault — Helyi + Samba / FTP / Google Drive)"
                  : "Automatic Save Vault (Local + Samba / FTP / Google Drive)"}
              </span>
            </h3>
            <p className="text-xs text-white/60 mt-0.5">
              {isHu
                ? "Játékmentések, PrimeStation beállítások, Trófeák, Screenshotok és Replay videók automatikus mentése (feltöltés után a helyi média törölhető, mégis visszanézhető marad!)."
                : "Auto-backup game saves, PrimeStation settings, trophies, screenshots & replay clips (optionally deletes local media after upload while keeping it viewable on demand!)."}
            </p>
          </div>
          {/* Live Vault Connection Status Badge */}
          {(() => {
            const st = !vault.enabled
              ? "disabled"
              : vaultHealth?.state || "connected";
            const cls =
              st === "connected"
                ? "bg-emerald-500/20 border-emerald-400/45 text-emerald-200"
                : st === "syncing"
                  ? "bg-sky-500/20 border-sky-400/45 text-sky-200"
                  : st === "reconnecting"
                    ? "bg-amber-500/20 border-amber-400/45 text-amber-200"
                    : st === "offline"
                      ? "bg-rose-500/20 border-rose-400/45 text-rose-200"
                      : "bg-white/10 border-white/15 text-white/60";
            const txt =
              st === "disabled"
                ? isHu
                  ? "Távoli Vault: Kikapcsolva"
                  : "Remote Vault: Disabled"
                : st === "connected"
                  ? isHu
                    ? `● Aktív (${vault.backend.toUpperCase()})`
                    : `● Connected (${vault.backend.toUpperCase()})`
                  : st === "syncing"
                    ? isHu
                      ? `↻ Szinkronizálás${vaultHealth?.activeTransferLabel ? `: ${vaultHealth.activeTransferLabel}` : "..."}`
                      : `↻ Syncing${vaultHealth?.activeTransferLabel ? `: ${vaultHealth.activeTransferLabel}` : "..."}`
                    : st === "reconnecting"
                      ? isHu
                        ? `↻ Megszakadt — újrapróbálkozás #${vaultHealth?.retryAttempt || 1}${vaultHealth?.nextRetrySecs ? ` (${vaultHealth.nextRetrySecs} mp)` : ""}`
                        : `↻ Disconnected — Retrying #${vaultHealth?.retryAttempt || 1}${vaultHealth?.nextRetrySecs ? ` (${vaultHealth.nextRetrySecs}s)` : ""}`
                      : isHu
                        ? "● Offline (Helyi mód)"
                        : "● Offline (Local Mode)";
            return (
              <span
                title={vaultHealth?.lastError || vaultHealth?.target || ""}
                className={`px-3.5 py-1.5 rounded-full text-xs font-bold border ${cls}`}
              >
                {txt}
              </span>
            );
          })()}
        </div>

        {/* Local Vault Folder Picker (Available anytime — another drive or custom folder!) */}
        <div className="p-3.5 rounded-2xl bg-black/35 border border-white/12 flex items-center justify-between gap-3 flex-wrap">
          <div className="min-w-0 flex-1 space-y-0.5">
            <p className="text-xs font-bold text-white flex items-center gap-1.5">
              <HardDrive className="w-3.5 h-3.5 text-sky-400 shrink-0" />
              <span>
                {isHu
                  ? "Helyi Vault / Profil adattár helye (Meghajtó / Mappa)"
                  : "Local Vault / Profile Data Pool Location (Drive / Folder)"}
              </span>
            </p>
            <p className="text-[11px] font-mono text-sky-200/90 truncate">
              {vault.localVaultDir && vault.localVaultDir.trim().length > 0
                ? vault.localVaultDir
                : vaultHealth?.localVaultDir ||
                  (isHu
                    ? "Alapértelmezett (%LOCALAPPDATA%\\PrimeStation\\profiles)"
                    : "Default (%LOCALAPPDATA%\\PrimeStation\\profiles)")}
            </p>
            <p className="text-[11px] text-white/50">
              {isHu
                ? "Ide mentődnek a játékmentések, konfigurációk, képernyőképek és DVR felvételek — ha a távoli Vault nem elérhető, ez helyettesíti automatikusan. A tallózóban új mappa is létrehozható (R1)."
                : "Game saves, config backups, screenshots, and DVR clips are stored here — automatically substituting for the remote Vault when offline. You can create new folders right inside the browser (R1)."}
            </p>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <button
              onClick={() => {
                ps5Audio.playSelect();
                openFileBrowser({
                  title: isHu
                    ? "Helyi Vault mappa kiválasztása"
                    : "Choose Local Vault Folder",
                  mode: "folder",
                  onSelect: async (dir) => {
                    try {
                      const res = isTauriRuntime()
                        ? await api.setLocalVaultDir(dir, true)
                        : { path: dir, migratedFiles: 0 };
                      await updateSettings({
                        saveVault: { ...vault, localVaultDir: dir },
                      });
                      if (isTauriRuntime()) {
                        void api.getVaultConnectionHealth().then(setVaultHealth).catch(() => {});
                      }
                      pushToast({
                        title: isHu
                          ? "Helyi Vault áthelyezve"
                          : "Local Vault Folder Updated",
                        subtitle:
                          res.migratedFiles > 0
                            ? isHu
                              ? `${res.path} (${res.migratedFiles} fájl átmásolva)`
                              : `${res.path} (${res.migratedFiles} file(s) migrated)`
                            : res.path,
                        kind: "success",
                      });
                    } catch (e) {
                      pushToast({
                        title: isHu ? "Helyi Vault hiba" : "Local Vault Error",
                        subtitle: String(e),
                        kind: "warning",
                      });
                    }
                  },
                });
              }}
              className="h-9 px-4 rounded-full bg-white text-slate-950 hover:bg-sky-100 text-xs font-extrabold cursor-pointer transition"
            >
              {isHu ? "Mappa választása" : "Choose Folder"}
            </button>
            {vault.localVaultDir && vault.localVaultDir.trim().length > 0 && (
              <button
                onClick={async () => {
                  ps5Audio.playSelect();
                  if (isTauriRuntime()) {
                    await api.setLocalVaultDir("", true).catch(() => {});
                    void api.getVaultConnectionHealth().then(setVaultHealth).catch(() => {});
                  }
                  await updateSettings({ saveVault: { ...vault, localVaultDir: "" } });
                  pushToast({
                    title: isHu ? "Alapértelmezett helyi Vault visszaállítva" : "Default Local Vault Restored",
                    kind: "info",
                  });
                }}
                className="h-9 px-3.5 rounded-full bg-white/12 hover:bg-white/22 text-white text-xs font-semibold cursor-pointer transition"
              >
                {isHu ? "Alapértelmezett" : "Reset Default"}
              </button>
            )}
          </div>
        </div>

        <ToggleButtonRow
          title={isHu ? "Save Vault engedélyezése" : "Enable Save Vault"}
          checked={vault.enabled}
          onToggle={() =>
            void updateSettings({ saveVault: { ...vault, enabled: !vault.enabled } })
          }
        />

        {/* Backend Selector */}
        <div className="flex items-center gap-2 flex-wrap">
          {(
            [
              { id: "smb", label: "Samba / SMB (NAS)", icon: HardDrive },
              { id: "ftp", label: "FTP Server", icon: Server },
              { id: "google_drive", label: "Google Drive", icon: Cloud },
            ] as const
          ).map((b) => {
            const Icon = b.icon;
            const active = vault.backend === b.id;
            return (
              <button
                key={b.id}
                onClick={() => {
                  ps5Audio.playSelect();
                  void updateSettings({ saveVault: { ...vault, backend: b.id } });
                }}
                className={`px-4 py-2.5 rounded-2xl text-xs font-bold flex items-center gap-2 cursor-pointer transition ${
                  active
                    ? "bg-white text-slate-950"
                    : "bg-white/10 text-white/80 hover:bg-white/20"
                }`}
              >
                <Icon className="w-4 h-4" />
                <span>{b.label}</span>
              </button>
            );
          })}
        </div>

        {/* Backend-specific credentials */}
        {vault.backend === "smb" && (
          <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
            <button
              onClick={() =>
                editVaultField(
                  "smbPath",
                  "Samba / SMB UNC Path",
                  vault.smbPath,
                  "\\\\192.168.1.10\\Backup\\PrimeStation",
                )
              }
              className="p-3 rounded-xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer"
            >
              <p className="text-[10px] uppercase text-white/50 font-bold">
                {isHu ? "SMB / Hálózati útvonal" : "SMB / UNC Path"}
              </p>
              <p className="text-xs font-mono text-white truncate mt-0.5">
                {vault.smbPath || "\\\\192.168.1.10\\Share\\PrimeStation"}
              </p>
            </button>
            <button
              onClick={() =>
                editVaultField("smbUsername", "SMB Username", vault.smbUsername, "user")
              }
              className="p-3 rounded-xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer"
            >
              <p className="text-[10px] uppercase text-white/50 font-bold">
                {isHu ? "Felhasználónév (opc.)" : "Username (opt.)"}
              </p>
              <p className="text-xs font-mono text-white truncate mt-0.5">
                {vault.smbUsername || "—"}
              </p>
            </button>
            <button
              onClick={() =>
                editVaultField("smbPassword", "SMB Password", vault.smbPassword, "••••••", true)
              }
              className="p-3 rounded-xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer"
            >
              <p className="text-[10px] uppercase text-white/50 font-bold">
                {isHu ? "Jelszó (opc.)" : "Password (opt.)"}
              </p>
              <p className="text-xs font-mono text-white truncate mt-0.5">
                {vault.smbPassword ? "•".repeat(Math.min(12, Math.max(6, vault.smbPassword.length))) : "—"}
              </p>
            </button>
          </div>
        )}

        {vault.backend === "ftp" && (
          <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
            <button
              onClick={() => editVaultField("ftpHost", "FTP Host", vault.ftpHost, "192.168.1.10")}
              className="p-3 rounded-xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer"
            >
              <p className="text-[10px] uppercase text-white/50 font-bold">
                {isHu ? "FTP Szerver cím" : "FTP Host"}
              </p>
              <p className="text-xs font-mono text-white truncate mt-0.5">
                {vault.ftpHost || "ftp.example.com"}
              </p>
            </button>
            <button
              onClick={() =>
                editVaultField(
                  "ftpRemoteDir",
                  isHu ? "FTP Távoli mappa" : "FTP Remote Folder",
                  vault.ftpRemoteDir,
                  "/PrimeStation",
                )
              }
              className="p-3 rounded-xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer"
            >
              <p className="text-[10px] uppercase text-white/50 font-bold">
                {isHu ? "Távoli mappa" : "Remote Directory"}
              </p>
              <p className="text-xs font-mono text-white truncate mt-0.5">
                {vault.ftpRemoteDir || "/PrimeStation"}
              </p>
            </button>
            <button
              onClick={() => editVaultField("ftpUsername", "FTP Username", vault.ftpUsername, "user")}
              className="p-3 rounded-xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer"
            >
              <p className="text-[10px] uppercase text-white/50 font-bold">
                {isHu ? "FTP Felhasználó" : "FTP Username"}
              </p>
              <p className="text-xs font-mono text-white truncate mt-0.5">
                {vault.ftpUsername || "—"}
              </p>
            </button>
            <button
              onClick={() =>
                editVaultField("ftpPassword", "FTP Password", vault.ftpPassword, "••••", true)
              }
              className="p-3 rounded-xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer"
            >
              <p className="text-[10px] uppercase text-white/50 font-bold">
                {isHu ? "FTP Jelszó" : "FTP Password"}
              </p>
              <p className="text-xs font-mono text-white truncate mt-0.5">
                {vault.ftpPassword ? "•".repeat(Math.min(12, Math.max(6, vault.ftpPassword.length))) : "—"}
              </p>
            </button>
          </div>
        )}

        {vault.backend === "google_drive" && (
          <div className="space-y-3">
            <div className="flex items-center justify-between gap-3 flex-wrap p-4 rounded-2xl bg-black/35 border border-white/12">
              <div className="min-w-0">
                <p className="text-xs font-bold text-white">
                  {vault.gdriveLocalSyncDir
                    ? isHu
                      ? `Google Drive csatlakoztatva (${vault.gdriveAccountEmail || "Google-fiók"})`
                      : `Google Drive Connected (${vault.gdriveAccountEmail || "Google Account"})`
                    : isHu
                      ? "Nincs csatlakoztatott Google-fiók"
                      : "No Google Account Connected"}
                </p>
                <p className="text-[11px] font-mono text-white/55 truncate mt-0.5">
                  {vault.gdriveLocalSyncDir ||
                    (isHu
                      ? "Kattints a Bejelentkezés gombra az automatikus Google Drive összekapcsoláshoz."
                      : "Click Sign in with Google to connect your Google Drive automatically.")}
                </p>
              </div>
              <div className="flex items-center gap-2 flex-wrap">
                <button
                  disabled={signingInGoogle || installingGoogleDrive}
                  onClick={async () => {
                    ps5Audio.playSelect();
                    setSigningInGoogle(true);
                    try {
                      const updated = await api.googleDriveSignIn();
                      await updateSettings({ saveVault: updated.saveVault });
                      pushToast({
                        title: isHu ? "Google Drive csatlakoztatva!" : "Google Drive Connected!",
                        subtitle: updated.saveVault?.gdriveLocalSyncDir || "OK",
                        kind: "success",
                      });
                    } catch (e) {
                      const errStr = String(e);
                      if (errStr.includes("GDRIVE_NOT_INSTALLED")) {
                        // Google Drive Desktop is not installed yet -> download & install automatically right now!
                        setSigningInGoogle(false);
                        setInstallingGoogleDrive(true);
                        pushToast({
                          title: isHu
                            ? "Google Drive letöltése és telepítése..."
                            : "Downloading & Installing Google Drive...",
                          subtitle: isHu
                            ? "A hivatalos Windows telepítő automatikusan elindul."
                            : "Installing the official Google Drive for Desktop app...",
                          kind: "info",
                        });
                        try {
                          const msg = await api.installGoogleDrive();
                          pushToast({
                            title: isHu ? "Google Drive telepítő kész" : "Google Drive Ready",
                            subtitle: msg,
                            kind: "success",
                          });
                        } catch (ie) {
                          pushToast({
                            title: isHu ? "Google Drive telepítési hiba" : "Google Drive Install Error",
                            subtitle: String(ie),
                            kind: "warning",
                          });
                        } finally {
                          setInstallingGoogleDrive(false);
                        }
                        return;
                      }
                      pushToast({
                        title: isHu ? "Google Drive bejelentkezés" : "Google Drive Sign-In",
                        subtitle: errStr,
                        kind: "info",
                      });
                    } finally {
                      setSigningInGoogle(false);
                    }
                  }}
                  className="h-10 px-5 rounded-full bg-white hover:bg-sky-100 disabled:opacity-50 text-slate-950 text-xs font-extrabold cursor-pointer transition"
                >
                  {signingInGoogle
                    ? isHu
                      ? "Csatlakozás..."
                      : "Signing in..."
                    : isHu
                      ? "Bejelentkezés Google-fiókkal"
                      : "Sign in with Google"}
                </button>
                <button
                  disabled={installingGoogleDrive}
                  onClick={async () => {
                    ps5Audio.playSelect();
                    setInstallingGoogleDrive(true);
                    pushToast({
                      title: isHu
                        ? "Google Drive letöltése..."
                        : "Downloading Google Drive...",
                      subtitle: isHu
                        ? "A hivatalos Google Drive alkalmazás telepítése folyamatban..."
                        : "Downloading & installing Google Drive for Desktop...",
                      kind: "info",
                    });
                    try {
                      const msg = await api.installGoogleDrive();
                      pushToast({
                        title: isHu ? "Google Drive telepítve" : "Google Drive Installed",
                        subtitle: msg,
                        kind: "success",
                      });
                    } catch (e) {
                      pushToast({
                        title: isHu ? "Google Drive telepítési hiba" : "Google Drive Install Error",
                        subtitle: String(e),
                        kind: "warning",
                      });
                    } finally {
                      setInstallingGoogleDrive(false);
                    }
                  }}
                  className="h-10 px-4 rounded-full bg-sky-500/20 hover:bg-sky-400 hover:text-slate-950 disabled:opacity-50 border border-sky-400/40 text-sky-200 text-xs font-bold flex items-center gap-1.5 cursor-pointer transition"
                >
                  <DownloadCloud className="w-3.5 h-3.5" />
                  <span>
                    {installingGoogleDrive
                      ? isHu
                        ? "Telepítés folyamatban..."
                        : "Installing..."
                      : isHu
                        ? "Google Drive telepítése"
                        : "Install Google Drive App"}
                  </span>
                </button>
                <button
                  onClick={() =>
                    openFileBrowser({
                      title: isHu ? "Google Drive mappa kiválasztása" : "Choose Google Drive Folder",
                      mode: "folder",
                      onSelect: (dir) => {
                        void updateSettings({
                          saveVault: {
                            ...vault,
                            gdriveLocalSyncDir: dir,
                            gdriveAccountEmail: "Google Drive",
                          },
                        });
                      },
                    })
                  }
                  className="h-10 px-4 rounded-full bg-white/12 hover:bg-white/22 text-white text-xs font-semibold cursor-pointer transition"
                >
                  {isHu ? "Mappa tallózása" : "Browse Folder"}
                </button>
              </div>
            </div>
          </div>
        )}

        <div className="space-y-2.5">
          <div className="p-3.5 rounded-2xl bg-amber-500/12 border border-amber-400/35 text-amber-100 text-xs flex items-start gap-2.5 leading-relaxed">
            <ShieldAlert className="w-4 h-4 shrink-0 text-amber-300 mt-0.5" />
            <div className="space-y-1">
              <p className="font-bold text-amber-200">
                {isHu
                  ? "Fontos figyelmeztetés — Játékmentések automatikus kezelése"
                  : "Important Notice — Automatic Game Save Management"}
              </p>
              <p className="text-amber-100/85">
                {isHu
                  ? "Bizonyos játékok fiókhoz kötött aláírást, belső ellenőrzőösszeget (checksum) vagy felhő-metaadatokat használnak, ezért nem tolerálják a mentésfájlok külső mozgatását, cserélését vagy törlését — ez a mentés sérüléséhez (korrupciójához) vezethet. Emiatt az automatikus játékmentés-szinkronizálás, profilváltáskori csere és feltöltés/letöltés alapértelmezetten KI van kapcsolva. Engedélyezésekor minden mentés nyers, tömörítetlen fájlszinten készül, és visszaállítás előtt időbélyegzett biztonsági másolat jön létre."
                  : "Certain games rely on account-bound signatures, anti-tamper checksums, or cloud-synced metadata and do not tolerate external moving, swapping, or deletion of save files, which can lead to save corruption. For your safety, automatic game save syncing, profile-switch swapping, and upload/download are disabled by default. When enabled, all backups are saved as raw, uncompressed files, and a timestamped safety copy is always created before any restore."}
              </p>
            </div>
          </div>
          <ToggleButtonRow
            title={
              isHu
                ? "Játékmentések szinkronizálása / feltöltése / profil-cseréje (Alap: KI)"
                : "Game Save Sync, Upload & Profile Swapping (Default: OFF)"
            }
            desc={
              isHu
                ? "Kikapcsolva a PrimeStation soha nem nyúl hozzá, nem mozgat és nem töröl egyetlen játékmentést sem. Bekapcsolva nyers, fájlszintű mentések készülnek."
                : "When OFF, PrimeStation never touches, moves, or deletes any live game save folder. When ON, raw uncompressed file-level backups are used."
            }
            checked={Boolean(vault.gameSaveSyncEnabled)}
            onToggle={() =>
              void updateSettings({
                saveVault: {
                  ...vault,
                  gameSaveSyncEnabled: !vault.gameSaveSyncEnabled,
                  autoBackupOnGameExit: !vault.gameSaveSyncEnabled
                    ? vault.autoBackupOnGameExit
                    : false,
                },
              })
            }
          />
          {vault.gameSaveSyncEnabled && (
            <ToggleButtonRow
              title={
                isHu
                  ? "Játékbeli mentések automatikus fájlszintű mentése kilépéskor"
                  : "Auto-Backup In-Game Saves (Raw Files) on Game Exit"
              }
              desc={
                isHu
                  ? "Játékból kilépve az eredeti mappaszerkezetben, tömörítés nélkül másolja le a mentésfájlokat a profil adattárba és a Save Vault-ba."
                  : "Copies raw uncompressed save files preserving folder structure into your profile pool and Save Vault on game exit."
              }
              checked={vault.autoBackupOnGameExit}
              onToggle={() =>
                void updateSettings({
                  saveVault: { ...vault, autoBackupOnGameExit: !vault.autoBackupOnGameExit },
                })
              }
            />
          )}
          <ToggleButtonRow
            title={
              isHu
                ? "Screenshotok & Replay videók feltöltése Save Vault-ba"
                : "Upload Captured Screenshots & Replays to Save Vault"
            }
            checked={vault.uploadCapturedMedia}
            onToggle={() =>
              void updateSettings({
                saveVault: { ...vault, uploadCapturedMedia: !vault.uploadCapturedMedia },
              })
            }
          />
          {vault.uploadCapturedMedia && (
            <ToggleButtonRow
              title={
                isHu
                  ? "Sikeres feltöltés után törölje a helyi fájlt (visszanézhető marad onnan!)"
                  : "Delete Local Original After Verified Upload (Still Viewable On-Demand!)"
              }
              desc={
                isHu
                  ? "Egy pici előnézeti kép marad helyben; rákattintáskor azonnal betölti a Save Vault-ból."
                  : "Keeps a tiny local thumbnail; streams/fetches the full 4K image or video from your Vault on click."
              }
              checked={vault.deleteLocalMediaAfterUpload}
              onToggle={() =>
                void updateSettings({
                  saveVault: {
                    ...vault,
                    deleteLocalMediaAfterUpload: !vault.deleteLocalMediaAfterUpload,
                  },
                })
              }
            />
          )}
        </div>

        <div className="flex items-center gap-2.5 flex-wrap">
          <button
            disabled={vaultTesting}
            onClick={() => void handleTestVault()}
            className="h-10 px-4 rounded-full bg-white/12 hover:bg-white hover:text-slate-950 text-xs font-bold flex items-center gap-2 cursor-pointer transition"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${vaultTesting ? "animate-spin" : ""}`} />
            <span>{isHu ? "Kapcsolat tesztelése" : "Test Connection"}</span>
          </button>
          <button
            disabled={vaultBackingUp}
            onClick={() => void handleBackupNow()}
            className="h-10 px-5 rounded-full bg-sky-400 hover:bg-sky-300 text-slate-950 text-xs font-extrabold flex items-center gap-2 cursor-pointer transition"
          >
            <UploadCloud className="w-4 h-4" />
            <span>
              {vaultBackingUp
                ? isHu
                  ? "Mentés folyamatban..."
                  : "Backing up..."
                : isHu
                  ? "Beállítások, Profilok & Trófeák mentése"
                  : "Backup Settings, Profiles & Trophies"}
            </span>
          </button>
          <button
            disabled={vaultSavesBackingUp}
            onClick={() => void handleBackupAllGameSaves()}
            className="h-10 px-5 rounded-full bg-emerald-400/20 hover:bg-emerald-400 text-emerald-100 hover:text-slate-950 border border-emerald-400/40 text-xs font-bold flex items-center gap-2 cursor-pointer transition"
          >
            <HardDrive className="w-4 h-4" />
            <span>
              {vaultSavesBackingUp
                ? isHu
                  ? "Játékmentések keresése..."
                  : "Backing up game saves..."
                : isHu
                  ? "Játékbeli mentések backupja most"
                  : "Backup All Game Saves Now"}
            </span>
          </button>
          {vaultMsg && (
            <span
              className={`px-3 py-1.5 rounded-full text-xs font-semibold border ${
                vaultMsg.ok
                  ? "bg-emerald-500/18 border-emerald-400/40 text-emerald-200"
                  : "bg-rose-500/18 border-rose-400/40 text-rose-200"
              }`}
            >
              {vaultMsg.text}
            </span>
          )}
        </div>

        {/* Single-Slot Sync Status & Conflict Resolution (Replaces old backup history list!) */}
        {vault.enabled && (
          <div className="rounded-2xl bg-black/35 border border-white/12 p-4 space-y-3">
            <div className="flex items-center justify-between gap-3 flex-wrap">
              <div className="space-y-0.5 min-w-0">
                <p className="text-[11px] uppercase tracking-wider font-bold text-white/55">
                  {isHu ? "Szinkronizálási állapot (1 közös mentés)" : "Sync Status (Single Unified Save)"}
                </p>
                {vaultSyncChecking ? (
                  <p className="text-xs text-sky-300 font-semibold">
                    {isHu ? "Ellenőrzés a Save Vault-tal..." : "Checking Save Vault..."}
                  </p>
                ) : !vaultSyncStatus || vaultSyncStatus.state === "not_synced" ? (
                  <p className="text-xs text-amber-300 font-semibold">
                    {isHu
                      ? "Még nem került szinkronizálásra — töltsd fel a helyi állapotot a Vault-ba."
                      : "Not synced yet — upload your local state to the Vault."}
                  </p>
                ) : vaultSyncStatus.state === "unreachable" ? (
                  <p className="text-xs text-rose-300 font-semibold">
                    {isHu
                      ? "Nem került szinkronizálásra — a Save Vault tárhely jelenleg nem érhető el."
                      : "Not synced — Save Vault storage is currently unreachable."}
                  </p>
                ) : vaultSyncStatus.state === "synced" ? (
                  <p className="text-xs text-emerald-300 font-semibold">
                    {isHu ? "Szinkronizálva a Save Vault-tal" : "Synced with Save Vault"}
                    {(vaultSyncStatus.autoUploadedCount ?? 0) > 0
                      ? isHu
                        ? ` • ${vaultSyncStatus.autoUploadedCount} frissebb helyi tétel automatikusan feltöltve ↑`
                        : ` • ${vaultSyncStatus.autoUploadedCount} newer local item(s) auto-uploaded ↑`
                      : ""}
                    {vaultSyncStatus.vaultUpdatedAt
                      ? ` • ${new Date(vaultSyncStatus.vaultUpdatedAt).toLocaleString()}`
                      : ""}
                  </p>
                ) : vaultSyncStatus.state === "local_newer" ? (
                  <p className="text-xs text-amber-200 font-bold">
                    {isHu
                      ? "PrimeStation Konfig eltérés: A helyi konfig frissebb (automatikus feltöltés kikapcsolva vagy sikertelen)."
                      : "PrimeStation Config Diff: Local config is newer (auto-upload disabled or failed)."}
                  </p>
                ) : (
                  <p className="text-xs text-sky-200 font-bold">
                    {isHu
                      ? "PrimeStation Konfig eltérés: A Vault-ban lévő konfig frissebb, mint a helyi! Melyiket szeretnéd használni?"
                      : "PrimeStation Config Conflict: Save Vault config is newer than your local data! Which one would you like to use?"}
                  </p>
                )}
              </div>

              <button
                disabled={vaultSyncChecking}
                onClick={() => void refreshSyncStatus()}
                className="px-3 py-1.5 rounded-full bg-white/10 hover:bg-white/20 text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer transition"
              >
                <RefreshCw className={`w-3 h-3 ${vaultSyncChecking ? "animate-spin" : ""}`} />
                <span>{isHu ? "Állapot frissítése" : "Check Sync"}</span>
              </button>
            </div>

            {/* Exact Itemized Diff / Auto-Upload Breakdown (PrimeStation Config vs Game Save!) */}
            {vaultSyncStatus?.diffItems && vaultSyncStatus.diffItems.length > 0 && (
              <div className="space-y-1.5 pt-2 border-t border-white/10">
                {vaultSyncStatus.diffItems.map((item) => (
                  <div
                    key={`${item.kind}-${item.id}`}
                    className={`px-3 py-2 rounded-xl border text-[11px] flex items-center justify-between gap-2.5 flex-wrap ${
                      item.autoUploaded
                        ? "bg-emerald-500/10 border-emerald-400/30 text-emerald-100"
                        : item.direction === "vault_newer"
                          ? "bg-sky-500/12 border-sky-400/35 text-sky-100"
                          : "bg-amber-500/12 border-amber-400/35 text-amber-100"
                    }`}
                  >
                    <div className="flex items-center gap-2 min-w-0 flex-wrap">
                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-extrabold uppercase tracking-wide ${
                          item.kind === "config"
                            ? "bg-indigo-500/30 text-indigo-200 border border-indigo-400/40"
                            : "bg-emerald-500/25 text-emerald-200 border border-emerald-400/40"
                        }`}
                      >
                        {item.kind === "config"
                          ? isHu
                            ? "PrimeStation Konfig"
                            : "PrimeStation Config"
                          : isHu
                            ? "Játékmentés"
                            : "Game Save"}
                      </span>
                      <span className="font-bold text-white truncate">
                        {item.kind === "config"
                          ? item.changedFiles.length > 0
                            ? item.changedFiles.map(formatConfigFileLabel).join(", ")
                            : isHu
                              ? "Beállítások és Profilok"
                              : "Settings & Profiles"
                          : item.label}
                      </span>
                    </div>
                    <span className="text-[10px] font-bold shrink-0">
                      {item.autoUploaded
                        ? isHu
                          ? "↑ Automatikusan feltöltve"
                          : "↑ Auto-uploaded"
                        : item.direction === "vault_newer"
                          ? isHu
                            ? "Vault frissebb"
                            : "Vault Newer"
                          : isHu
                            ? "Helyi frissebb"
                            : "Local Newer"}
                    </span>
                  </div>
                ))}
              </div>
            )}

            {/* Conflict Action Buttons: Upload Local vs Download from Vault */}
            {vaultSyncStatus &&
              (vaultSyncStatus.state === "local_newer" ||
                vaultSyncStatus.state === "vault_newer") && (
                <div className="space-y-2.5 pt-1 border-t border-white/10">
                  <div className="flex items-center gap-4 flex-wrap text-[11px] text-white/60 tabular-nums">
                    {vaultSyncStatus.localUpdatedAt && (
                      <span>
                        {isHu ? "Helyi:" : "Local:"}{" "}
                        <strong className="text-white">
                          {new Date(vaultSyncStatus.localUpdatedAt).toLocaleString()}
                        </strong>
                      </span>
                    )}
                    {vaultSyncStatus.vaultUpdatedAt && (
                      <span>
                        Vault:{" "}
                        <strong className="text-sky-200">
                          {new Date(vaultSyncStatus.vaultUpdatedAt).toLocaleString()}
                        </strong>
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-2.5 flex-wrap">
                    <button
                      disabled={vaultBackingUp}
                      onClick={() => void handleBackupNow()}
                      className="h-9 px-4 rounded-full bg-sky-400 hover:bg-sky-300 text-slate-950 text-xs font-extrabold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <UploadCloud className="w-3.5 h-3.5" />
                      <span>
                        {isHu ? "Helyi feltöltése a Vault-ba" : "Upload Local to Vault"}
                      </span>
                    </button>
                    <button
                      disabled={vaultRestoring}
                      onClick={() => void handleRestoreFromVault()}
                      className="h-9 px-4 rounded-full bg-amber-400/20 hover:bg-amber-400 text-amber-100 hover:text-slate-950 border border-amber-300/45 text-xs font-bold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <DownloadCloud className="w-3.5 h-3.5" />
                      <span>
                        {vaultRestoring
                          ? isHu
                            ? "Letöltés..."
                            : "Downloading..."
                          : isHu
                            ? "Letöltés a Vault-ból"
                            : "Download from Vault"}
                      </span>
                    </button>
                  </div>
                </div>
              )}

            {/* Per-Game Save Conflict Decisions with Bulk Select & Bulk Upload / Download */}
            {vaultSyncStatus && vaultSyncStatus.gameConflicts.length > 0 ? (
              <div className="space-y-2.5 pt-2.5 border-t border-white/10">
                <div className="flex items-center justify-between gap-2.5 flex-wrap">
                  <div className="flex items-center gap-2.5 flex-wrap">
                    <p className="text-[11px] font-bold text-amber-300">
                      {isHu
                        ? `Játékbeli mentések (${vaultSyncStatus.gameConflicts.length} eltérés / feltöltendő):`
                        : `In-Game Saves (${vaultSyncStatus.gameConflicts.length} pending):`}
                    </p>
                    <button
                      disabled={bulkSyncRunning}
                      onClick={() => {
                        ps5Audio.playSelect();
                        const allIds = vaultSyncStatus.gameConflicts.map((c) => c.gameId);
                        const allSelected =
                          allIds.length > 0 &&
                          allIds.every((id) => selectedConflictIds.includes(id));
                        setSelectedConflictIds(allSelected ? [] : allIds);
                      }}
                      className="px-2.5 py-1 rounded-full bg-white/10 hover:bg-white/20 text-[11px] font-semibold text-white flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <span
                        className={`w-3.5 h-3.5 rounded border flex items-center justify-center ${
                          vaultSyncStatus.gameConflicts.every((c) =>
                            selectedConflictIds.includes(c.gameId),
                          )
                            ? "bg-sky-400 border-sky-300 text-slate-950"
                            : "bg-black/40 border-white/35 text-transparent"
                        }`}
                      >
                        <Check className="w-2.5 h-2.5 stroke-[3]" />
                      </span>
                      <span>
                        {vaultSyncStatus.gameConflicts.every((c) =>
                          selectedConflictIds.includes(c.gameId),
                        )
                          ? isHu
                            ? "Kijelölés törlése"
                            : "Deselect All"
                          : isHu
                            ? "Mind kijelölése"
                            : "Select All"}{" "}
                        ({selectedConflictIds.length}/{vaultSyncStatus.gameConflicts.length})
                      </span>
                    </button>
                  </div>

                  {/* Bulk Upload / Bulk Download Actions */}
                  <div className="flex items-center gap-2 flex-wrap">
                    <button
                      disabled={bulkSyncRunning || selectedConflictIds.length === 0}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void handleBulkUploadSelected();
                      }}
                      className="h-8 px-3.5 rounded-full bg-sky-400 hover:bg-sky-300 disabled:opacity-40 text-slate-950 text-[11px] font-extrabold flex items-center gap-1.5 cursor-pointer transition"
                    >
                      <UploadCloud className="w-3.5 h-3.5" />
                      <span>
                        {bulkSyncRunning
                          ? isHu
                            ? "Szinkronizálás..."
                            : "Syncing..."
                          : isHu
                            ? `Kijelöltek feltöltése (${selectedConflictIds.length})`
                            : `Upload Selected (${selectedConflictIds.length})`}
                      </span>
                    </button>
                    {(() => {
                      const downloadableCount = vaultSyncStatus.gameConflicts.filter(
                        (c) =>
                          selectedConflictIds.includes(c.gameId) && c.state !== "not_synced",
                      ).length;
                      return (
                        <button
                          disabled={bulkSyncRunning || downloadableCount === 0}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void handleBulkDownloadSelected();
                          }}
                          className="h-8 px-3.5 rounded-full bg-amber-400/20 hover:bg-amber-400 disabled:opacity-35 text-amber-100 hover:text-slate-950 border border-amber-300/40 text-[11px] font-bold flex items-center gap-1.5 cursor-pointer transition"
                        >
                          <DownloadCloud className="w-3.5 h-3.5" />
                          <span>
                            {isHu
                              ? `Kijelöltek letöltése (${downloadableCount})`
                              : `Download Selected (${downloadableCount})`}
                          </span>
                        </button>
                      );
                    })()}
                  </div>
                </div>

                {vaultSyncStatus.gameConflicts.map((gc) => {
                  const checked = selectedConflictIds.includes(gc.gameId);
                  const rowBusy = bulkSyncRunning || busyGameId === gc.gameId;
                  return (
                    <div
                      key={gc.gameId}
                      className={`rounded-xl border p-3 flex items-center justify-between gap-3 flex-wrap transition ${
                        checked
                          ? "bg-sky-500/10 border-sky-400/35"
                          : "bg-white/[0.04] border-white/10"
                      }`}
                    >
                      <div className="flex items-center gap-3 min-w-0 flex-1">
                        <button
                          disabled={bulkSyncRunning}
                          onClick={() => {
                            ps5Audio.playSelect();
                            setSelectedConflictIds((prev) =>
                              prev.includes(gc.gameId)
                                ? prev.filter((id) => id !== gc.gameId)
                                : [...prev, gc.gameId],
                            );
                          }}
                          className={`w-5 h-5 rounded-md border flex items-center justify-center shrink-0 cursor-pointer transition ${
                            checked
                              ? "bg-sky-400 border-sky-300 text-slate-950"
                              : "bg-black/40 border-white/35 text-transparent hover:border-white/70"
                          }`}
                        >
                          <Check className="w-3.5 h-3.5 stroke-[3]" />
                        </button>

                        <div className="min-w-0">
                          <div className="flex items-center gap-2 flex-wrap">
                            <p className="text-xs font-bold text-white truncate">{gc.gameTitle}</p>
                            <span
                              className={`px-2 py-0.5 rounded-full text-[10px] font-bold ${
                                gc.state === "vault_newer"
                                  ? "bg-sky-500/20 text-sky-200 border border-sky-400/35"
                                  : gc.state === "not_synced"
                                    ? "bg-white/10 text-white/75 border border-white/15"
                                    : "bg-amber-500/20 text-amber-200 border border-amber-400/35"
                              }`}
                            >
                              {gc.state === "vault_newer"
                                ? isHu
                                  ? "Vault frissebb"
                                  : "Vault newer"
                                : gc.state === "not_synced"
                                  ? isHu
                                    ? "Nincs még a Vault-ban"
                                    : "Not in Vault yet"
                                  : isHu
                                    ? "Helyi frissebb"
                                    : "Local newer"}
                            </span>
                          </div>
                          <p className="text-[11px] text-white/55 tabular-nums mt-0.5">
                            {gc.localUpdatedAt
                              ? `${isHu ? "Helyi" : "Local"}: ${new Date(gc.localUpdatedAt).toLocaleString()}`
                              : ""}
                            {gc.vaultUpdatedAt
                              ? ` • Vault: ${new Date(gc.vaultUpdatedAt).toLocaleString()}`
                              : ""}
                          </p>
                        </div>
                      </div>

                      <div className="flex items-center gap-2 shrink-0">
                        <button
                          disabled={rowBusy}
                          onClick={async () => {
                            ps5Audio.playSelect();
                            setBusyGameId(gc.gameId);
                            try {
                              await api.backupGameSavesVault(gc.gameId);
                              pushToast({
                                title: isHu ? "Feltöltve a Vault-ba" : "Uploaded to Vault",
                                subtitle: gc.gameTitle,
                                kind: "success",
                              });
                              await refreshSyncStatus();
                            } catch (e) {
                              pushToast({
                                title: gc.gameTitle,
                                subtitle: String(e),
                                kind: "warning",
                              });
                            } finally {
                              setBusyGameId(null);
                            }
                          }}
                          className="px-3 py-1.5 rounded-full bg-sky-400 hover:bg-sky-300 disabled:opacity-45 text-slate-950 text-[11px] font-extrabold cursor-pointer transition"
                        >
                          {isHu ? "Helyi feltöltése" : "Upload Local"}
                        </button>
                        {gc.state !== "not_synced" && (
                          <button
                            disabled={rowBusy}
                            onClick={async () => {
                              ps5Audio.playSelect();
                              setBusyGameId(gc.gameId);
                              try {
                                await api.restoreGameSavesVault(gc.gameId);
                                pushToast({
                                  title: isHu ? "Letöltve a Vault-ból" : "Restored from Vault",
                                  subtitle: gc.gameTitle,
                                  kind: "success",
                                });
                                await refreshSyncStatus();
                              } catch (e) {
                                pushToast({
                                  title: gc.gameTitle,
                                  subtitle: String(e),
                                  kind: "warning",
                                });
                              } finally {
                                setBusyGameId(null);
                              }
                            }}
                            className="px-3 py-1.5 rounded-full bg-amber-400/20 hover:bg-amber-400 disabled:opacity-45 text-amber-100 hover:text-slate-950 border border-amber-300/40 text-[11px] font-bold cursor-pointer transition"
                          >
                            {isHu ? "Letöltés Vault-ból" : "Download Vault"}
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : vaultSyncStatus && vaultSyncStatus.state === "synced" ? (
              <div className="pt-2 border-t border-white/10 text-xs text-emerald-300/90 font-semibold flex items-center gap-2">
                <Check className="w-4 h-4 shrink-0" />
                <span>
                  {isHu
                    ? "Minden PrimeStation beállítás és felismert játékmentés szinkronban van a Save Vault-tal."
                    : "All PrimeStation settings and detected game saves match the Save Vault."}
                </span>
              </div>
            ) : null}
          </div>
        )}
      </div>

      {/* 6. Discord Rich Presence */}
      <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
        <h3 className="text-base font-bold text-white flex items-center gap-2">
          <Sparkles className="w-4 h-4 text-indigo-400" />
          <span>Discord Rich Presence</span>
        </h3>
        <ToggleButtonRow
          title={isHu ? "Discord Rich Presence engedélyezése" : "Enable Discord Rich Presence"}
          desc={
            isHu
              ? "Natív helyi Discord IPC-n kiírja, melyik játékkal játszol a PrimeStationből."
              : "Uses native local Discord IPC to show your active PrimeStation game on Discord."
          }
          checked={rpc.enabled}
          onToggle={() =>
            void updateSettings({ discordRpc: { ...rpc, enabled: !rpc.enabled } })
          }
        />
        {rpc.enabled && (
          <ToggleButtonRow
            title={isHu ? "Főmenü állapot mutatása Discordon" : "Show PrimeStation Menu Status on Discord"}
            checked={rpc.showMenuStatus}
            onToggle={() =>
              void updateSettings({
                discordRpc: { ...rpc, showMenuStatus: !rpc.showMenuStatus },
              })
            }
          />
        )}
        <div className="pt-2 border-t border-white/10">
          <button
            onClick={() => {
              ps5Audio.playSelect();
              setFeatureSetupOpen(true);
            }}
            className="px-4 py-2 rounded-full bg-sky-500/20 hover:bg-sky-400 hover:text-slate-950 border border-sky-400/35 text-sky-200 text-xs font-semibold cursor-pointer transition"
          >
            {isHu ? "Funkció-választó varázsló megnyitása" : "Reopen Feature Setup Prompt"}
          </button>
        </div>
      </div>
    </div>
  );
};
