import React, { useCallback, useEffect, useState } from "react";
import QRCode from "qrcode";
import {
  Camera,
  Check,
  Download,
  Gamepad2,
  Globe,
  KeyRound,
  Lock,
  LockOpen,
  Radio,
  RefreshCw,
  ShieldCheck,
  Smartphone,
  Wifi,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { WebPortalStatus } from "../types";

const PORT_PRESETS = [
  { port: 8787, tagHu: "Ajánlott", tagEn: "Recommended" },
  { port: 8080, tagHu: "Alternatív", tagEn: "Alt" },
  { port: 9091, tagHu: "Torrent", tagEn: "Torrent" },
  { port: 3000, tagHu: "Web", tagEn: "Web" },
];

export const WebPortalSettings: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isHu = settings.language === "hu";
  const portal = settings.webPortal ?? {
    enabled: false,
    port: 8787,
    username: "admin",
    password: "primestation",
    allowTorrents: true,
    allowMedia: true,
  };

  const [status, setStatus] = useState<WebPortalStatus | null>(null);
  const [qrDataUrl, setQrDataUrl] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const refreshStatus = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setRefreshing(true);
    try {
      const st = await api.getWebPortalStatus();
      setStatus(st);
      if (st.running && st.url) {
        const qr = await QRCode.toDataURL(st.url, {
          width: 220,
          margin: 1,
          color: { dark: "#0b1224", light: "#ffffff" },
        });
        setQrDataUrl(qr);
      } else {
        setQrDataUrl(null);
      }
    } catch {
      setStatus(null);
      setQrDataUrl(null);
    } finally {
      setRefreshing(false);
    }
  }, []);

  useEffect(() => {
    const t = window.setTimeout(() => void refreshStatus(), 150);
    return () => window.clearTimeout(t);
  }, [portal.enabled, portal.port, portal.password, portal.username, refreshStatus]);

  const isProtected = Boolean(portal.password && portal.password.trim().length > 0);

  return (
    <div className="space-y-5">
      {/* Live Status & Scannable QR Code Hero Card */}
      <div className="p-6 rounded-3xl bg-gradient-to-br from-cyan-500/16 via-sky-500/10 to-black/45 border border-cyan-400/30 space-y-5">
        <div className="flex items-start justify-between gap-4 flex-wrap">
          <div className="space-y-1.5 min-w-0 flex-1">
            <div className="flex items-center gap-2.5 flex-wrap">
              <Globe className="w-5 h-5 text-cyan-300 shrink-0" />
              <h2 className="text-xl font-bold text-white">
                {isHu
                  ? "PrimeStation Web Portal & Távoli Elérés"
                  : "PrimeStation Web Portal & Remote Access"}
              </h2>
              <span
                className={`px-3 py-1 rounded-full text-[11px] font-extrabold border ${
                  portal.enabled && status?.running
                    ? "bg-emerald-500/20 border-emerald-400/45 text-emerald-200"
                    : "bg-white/10 border-white/15 text-white/60"
                }`}
              >
                {portal.enabled && status?.running
                  ? isHu
                    ? "● FUT A HÁLÓZATON"
                    : "● LIVE ON LAN"
                  : isHu
                    ? "○ KIKAPCSOLVA"
                    : "○ STOPPED"}
              </span>
            </div>
              <p className="text-xs text-white/65 leading-relaxed max-w-2xl">
                {isHu
                  ? "Nyisd meg a PrimeStationt bármilyen eszköz böngészőjéből (PC, laptop, tablet vagy telefon): adj hozzá magnet linkeket vagy .torrent fájlokat a PrimeTorrenthez, és nézd meg, töltsd le vagy kezeld a 4K screenshotjaidat és Instant Replay videóidat!"
                  : "Open PrimeStation from any device's browser (PC, laptop, tablet, or phone) on your network: add magnet links or .torrent files to PrimeTorrent, and browse, stream, download, or manage your 4K screenshots and Instant Replay clips!"}
              </p>
          </div>

          <button
            disabled={refreshing}
            onClick={() => {
              ps5Audio.playSelect();
              void refreshStatus();
            }}
            className="px-4 py-2 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 text-xs font-bold flex items-center gap-2 cursor-pointer transition shrink-0"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${refreshing ? "animate-spin" : ""}`} />
            <span>{isHu ? "Állapot frissítése" : "Refresh Status"}</span>
          </button>
        </div>

        {/* Master Enable Switch */}
        <button
          onClick={async () => {
            ps5Audio.playSelect();
            const next = !portal.enabled;
            await updateSettings({ webPortal: { ...portal, enabled: next } });
            window.setTimeout(() => void refreshStatus(), 300);
            pushToast({
              title: next
                ? isHu
                  ? "Web Portal elindítva"
                  : "Web Portal Started"
                : isHu
                  ? "Web Portal leállítva"
                  : "Web Portal Stopped",
              subtitle: next
                ? `${isHu ? "Port" : "Port"}: ${portal.port || 8787}`
                : isHu
                  ? "A távoli webes elérés kikapcsolva."
                  : "Remote web access is now disabled.",
              kind: next ? "success" : "info",
            });
          }}
          className="w-full p-4 rounded-2xl bg-black/35 hover:bg-black/45 border border-white/12 flex items-center justify-between gap-4 text-left transition cursor-pointer"
        >
          <div className="min-w-0">
            <p className="text-sm font-bold text-white">
              {isHu ? "Web Portal szerver engedélyezése" : "Enable Web Portal Server"}
            </p>
            <p className="text-xs text-white/55 mt-0.5">
              {isHu
                ? "Bekapcsoláskor automatikusan megnyitja a Windows Tűzfal portot a helyi hálózaton."
                : "Automatically opens the Windows Firewall port for your local network when enabled."}
            </p>
          </div>
          <span
            className={`w-13 h-7 rounded-full p-1 transition shrink-0 flex items-center ${
              portal.enabled ? "bg-emerald-500 justify-end" : "bg-white/20 justify-start"
            }`}
          >
            <span className="w-5 h-5 rounded-full bg-white shadow" />
          </span>
        </button>

        {/* Active URL + QR Code Display */}
        {portal.enabled && status && (
          <div className="rounded-2xl bg-black/40 border border-white/12 p-4 flex items-center justify-between gap-5 flex-wrap">
            <div className="space-y-2.5 min-w-0 flex-1">
              <div className="flex items-center gap-2 flex-wrap">
                <span className="px-2.5 py-1 rounded-full bg-cyan-500/18 border border-cyan-400/35 text-cyan-200 text-[11px] font-bold flex items-center gap-1.5">
                  <Wifi className="w-3.5 h-3.5" />
                  <span>LAN IP: {status.lanIp}</span>
                </span>
                <span className="px-2.5 py-1 rounded-full bg-white/10 border border-white/15 text-white/85 text-[11px] font-bold">
                  Port: {status.port}
                </span>
                <span
                  className={`px-2.5 py-1 rounded-full text-[11px] font-bold flex items-center gap-1 border ${
                    isProtected
                      ? "bg-emerald-500/18 border-emerald-400/35 text-emerald-200"
                      : "bg-amber-500/18 border-amber-400/35 text-amber-200"
                  }`}
                >
                  {isProtected ? <Lock className="w-3 h-3" /> : <LockOpen className="w-3 h-3" />}
                  <span>
                    {isProtected
                      ? isHu
                        ? "Jelszóval védett"
                        : "Password Protected"
                      : isHu
                        ? "Nyitott LAN (jelszó nélkül)"
                        : "Open LAN (No Password)"}
                  </span>
                </span>
              </div>

              <div>
                <p className="text-[11px] uppercase tracking-wider font-bold text-white/45">
                  {isHu ? "Elérési cím (Böngészőben)" : "Access URL (In Browser)"}
                </p>
                <p className="text-lg font-mono font-extrabold text-cyan-300 select-all break-all mt-0.5">
                  {status.url}
                </p>
              </div>

              {status.error ? (
                <p className="text-xs text-rose-300 font-semibold">{status.error}</p>
              ) : (
                <p className="text-xs text-white/55">
                  {isHu
                    ? "Olvasd be a QR-kódot a telefonod kamerájával, vagy írd be a fenti címet bármely böngészőbe."
                    : "Scan the QR code with your phone camera, or type the address above into any browser."}
                </p>
              )}
            </div>

            {qrDataUrl && (
              <div className="p-2.5 rounded-2xl bg-white shadow-xl shrink-0">
                <img
                  src={qrDataUrl}
                  alt="PrimeStation Web Portal QR"
                  className="w-36 h-36 block"
                />
              </div>
            )}
          </div>
        )}
      </div>

      {/* Port Configuration */}
      <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <div>
            <h3 className="text-base font-bold text-white">
              {isHu ? "Hálózati Port beállítása" : "Network Port Configuration"}
            </h3>
            <p className="text-xs text-white/55 mt-0.5">
              {isHu
                ? "Válassz gyors portot vagy adj meg egyéni TCP portot (1024–65535). Módosításkor a szerver azonnal újraindul."
                : "Choose a preset or enter a custom TCP port (1024–65535). The server rebinds immediately on change."}
            </p>
          </div>
          <button
            onClick={() => {
              ps5Audio.playSelect();
              openVirtualKeyboard({
                title: isHu ? "Egyéni HTTP Port (1024–65535)" : "Custom HTTP Port (1024–65535)",
                initialValue: String(portal.port || 8787),
                placeholder: "8787",
                onSubmit: (v) => {
                  const n = parseInt(v.trim(), 10);
                  if (!Number.isNaN(n) && n >= 1024 && n <= 65535) {
                    void updateSettings({ webPortal: { ...portal, port: n } });
                    window.setTimeout(() => void refreshStatus(), 300);
                  }
                },
              });
            }}
            className="px-4 py-2 rounded-full bg-white text-slate-950 text-xs font-extrabold font-mono cursor-pointer hover:bg-sky-100 transition"
          >
            Port: {portal.port || 8787} ({isHu ? "Szerkesztés" : "Edit"})
          </button>
        </div>

        <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5">
          {PORT_PRESETS.map((p) => {
            const active = (portal.port || 8787) === p.port;
            return (
              <button
                key={p.port}
                onClick={() => {
                  ps5Audio.playSelect();
                  void updateSettings({ webPortal: { ...portal, port: p.port } });
                  window.setTimeout(() => void refreshStatus(), 300);
                }}
                className={`p-3 rounded-2xl border text-left transition cursor-pointer flex items-center justify-between ${
                  active
                    ? "bg-white text-slate-950 border-white font-extrabold"
                    : "bg-black/30 border-white/12 text-white/85 hover:bg-white/12"
                }`}
              >
                <div>
                  <p className="text-sm font-mono font-bold">{p.port}</p>
                  <p className={`text-[10px] ${active ? "text-slate-600" : "text-white/50"}`}>
                    {isHu ? p.tagHu : p.tagEn}
                  </p>
                </div>
                {active && <Check className="w-4 h-4 text-sky-600 shrink-0" />}
              </button>
            );
          })}
        </div>
      </div>

      {/* Authentication (Username & Password) */}
      <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3.5">
        <div className="flex items-center justify-between gap-3 flex-wrap">
          <div>
            <h3 className="text-base font-bold text-white flex items-center gap-2">
              <KeyRound className="w-4 h-4 text-amber-300" />
              <span>
                {isHu ? "Bejelentkezés és Biztonság (Felhasználónév / Jelszó)" : "Authentication & Security (Username / Password)"}
              </span>
            </h3>
            <p className="text-xs text-white/55 mt-0.5">
              {isHu
                ? "Ha megadsz jelszót, a böngészőben biztonságos bejelentkezési képernyő védi a PrimeTorrentet és a Médiatárat. Üres jelszó esetén helyi hálózaton közvetlenül megnyílik."
                : "When a password is set, a secure login screen & HTTP Basic Auth protect PrimeTorrent and your Media Gallery. Leave blank for direct LAN access."}
            </p>
          </div>
          {isProtected && (
            <button
              onClick={() => {
                ps5Audio.playSelect();
                void updateSettings({ webPortal: { ...portal, password: "" } });
              }}
              className="px-3.5 py-1.5 rounded-full bg-rose-500/20 hover:bg-rose-500/35 border border-rose-400/35 text-rose-200 text-xs font-bold cursor-pointer transition"
            >
              {isHu ? "Jelszó törlése" : "Clear Password"}
            </button>
          )}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          <button
            onClick={() => {
              ps5Audio.playSelect();
              openVirtualKeyboard({
                title: isHu ? "Web Portal Felhasználónév" : "Web Portal Username",
                initialValue: portal.username || "admin",
                placeholder: "admin",
                onSubmit: (v) => {
                  void updateSettings({
                    webPortal: { ...portal, username: v.trim() || "admin" },
                  });
                },
              });
            }}
            className="p-4 rounded-2xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer transition"
          >
            <p className="text-[10px] uppercase tracking-wider text-white/50 font-bold">
              {isHu ? "Felhasználónév" : "Username"}
            </p>
            <p className="text-sm font-mono font-bold text-white mt-1">
              {portal.username || "admin"}
            </p>
          </button>

          <button
            onClick={() => {
              ps5Audio.playSelect();
              openVirtualKeyboard({
                title: isHu
                  ? "Web Portal Jelszó (üres = nyitott LAN)"
                  : "Web Portal Password (empty = open LAN)",
                initialValue: portal.password || "",
                placeholder: "••••••",
                mode: "password",
                onSubmit: (v) => {
                  void updateSettings({ webPortal: { ...portal, password: v } });
                },
              });
            }}
            className="p-4 rounded-2xl bg-black/35 border border-white/12 hover:border-sky-400/50 text-left cursor-pointer transition"
          >
            <p className="text-[10px] uppercase tracking-wider text-white/50 font-bold">
              {isHu ? "Jelszó" : "Password"}
            </p>
            <p className="text-sm font-mono font-bold text-white mt-1">
              {isProtected
                ? "•".repeat(Math.min(14, Math.max(6, portal.password.length)))
                : isHu
                  ? "Nincs beállítva (kattints a megadáshoz)"
                  : "Not set (click to configure)"}
            </p>
          </button>
        </div>
      </div>

      {/* Granular Service Permissions */}
      <div className="p-5 rounded-2xl bg-white/[0.06] border border-white/10 space-y-3">
        <h3 className="text-base font-bold text-white flex items-center gap-2">
          <ShieldCheck className="w-4 h-4 text-emerald-400" />
          <span>{isHu ? "Weben elérhető funkciók" : "Enabled Web Features"}</span>
        </h3>

        <button
          onClick={() => {
            ps5Audio.playSelect();
            void updateSettings({
              webPortal: { ...portal, allowTorrents: !portal.allowTorrents },
            });
          }}
          className="w-full p-4 rounded-2xl bg-black/30 hover:bg-black/45 border border-white/10 flex items-center justify-between gap-4 text-left cursor-pointer transition"
        >
          <div className="flex items-center gap-3 min-w-0">
            <Download className="w-5 h-5 text-sky-400 shrink-0" />
            <div className="min-w-0">
              <p className="text-sm font-semibold text-white">
                {isHu ? "PrimeTorrent távoli vezérlés" : "Remote PrimeTorrent Control"}
              </p>
              <p className="text-xs text-white/55 mt-0.5">
                {isHu
                  ? "Magnet link beillesztése, .torrent fájl feltöltése (drag & drop is), szüneteltetés, indítás, törlés és élő sebességek."
                  : "Paste magnet links, upload .torrent files (with drag & drop), pause, resume, delete, and watch live speeds."}
              </p>
            </div>
          </div>
          <span
            className={`w-12 h-6 rounded-full p-0.5 transition shrink-0 flex items-center ${
              portal.allowTorrents ? "bg-sky-500 justify-end" : "bg-white/20 justify-start"
            }`}
          >
            <span className="w-5 h-5 rounded-full bg-white shadow" />
          </span>
        </button>

        <button
          onClick={() => {
            ps5Audio.playSelect();
            void updateSettings({
              webPortal: { ...portal, allowMedia: !portal.allowMedia },
            });
          }}
          className="w-full p-4 rounded-2xl bg-black/30 hover:bg-black/45 border border-white/10 flex items-center justify-between gap-4 text-left cursor-pointer transition"
        >
          <div className="flex items-center gap-3 min-w-0">
            <Camera className="w-5 h-5 text-fuchsia-400 shrink-0" />
            <div className="min-w-0">
              <p className="text-sm font-semibold text-white">
                {isHu
                  ? "Médiatár — Screenshotok és DVR videók elérhetővé tétele"
                  : "Media Gallery — Share & Manage Screenshots & DVR Clips"}
              </p>
              <p className="text-xs text-white/55 mt-0.5">
                {isHu
                  ? "Minden helyi és Save Vault-on tárolt 4K képernyőkép és Instant Replay videó böngészése, lejátszása, letöltése és törlése bármilyen eszközről (PC, laptop, tablet, telefon)."
                  : "Browse, stream, download, and delete all local and Save Vault 4K screenshots & Instant Replay clips from any device (PC, laptop, tablet, or phone)."}
              </p>
            </div>
          </div>
          <span
            className={`w-12 h-6 rounded-full p-0.5 transition shrink-0 flex items-center ${
              portal.allowMedia ? "bg-fuchsia-500 justify-end" : "bg-white/20 justify-start"
            }`}
          >
            <span className="w-5 h-5 rounded-full bg-white shadow" />
          </span>
        </button>

        {/* Live Screen Streaming + Remote Gamepad Toggle & Settings */}
        <button
          onClick={() => {
            ps5Audio.playSelect();
            void updateSettings({
              webPortal: { ...portal, allowLiveStream: !portal.allowLiveStream },
            });
          }}
          className="w-full p-4 rounded-2xl bg-black/30 hover:bg-black/45 border border-white/10 flex items-center justify-between gap-4 text-left cursor-pointer transition"
        >
          <div className="flex items-center gap-3 min-w-0">
            <Radio className="w-5 h-5 text-emerald-400 shrink-0" />
            <div className="min-w-0">
              <p className="text-sm font-semibold text-white">
                {isHu
                  ? "Élő közvetítés a Web Companionra (Live Stream + Remote Play)"
                  : "Live Screen Streaming to Web Companion (Remote Play)"}
              </p>
              <p className="text-xs text-white/55 mt-0.5">
                {isHu
                  ? "Ultra-alacsony késleltetésű H.264 / H.265 hardveres élő kép a böngészőbe (Transzkód vagy Forrás), teljes billentyűzet, egér (FPS Pointer Lock) és Xbox / DualSense kontroller irányítással."
                  : "Ultra-low latency hardware-encoded H.264 / H.265 live stream directly to your browser (Transcode or Source) with full keyboard, mouse (FPS Pointer Lock), and Xbox / DualSense controller input."}
              </p>
            </div>
          </div>
          <span
            className={`w-12 h-6 rounded-full p-0.5 transition shrink-0 flex items-center ${
              portal.allowLiveStream ? "bg-emerald-500 justify-end" : "bg-white/20 justify-start"
            }`}
          >
            <span className="w-5 h-5 rounded-full bg-white shadow" />
          </span>
        </button>

        {portal.allowLiveStream && (
          <div className="p-4 rounded-2xl bg-emerald-500/[0.06] border border-emerald-400/25 space-y-3.5">
            <p className="text-[11px] text-emerald-200/80 font-medium">
              {isHu
                ? "⚡ Igény alapú (On-Demand): 0% CPU/GPU terhelés amíg senki nem indítja el a streamet a Web Companion felületen. Zero-copy DXGI ddagrab + WASAPI rendszerhang."
                : "⚡ On-Demand Streaming: 0% CPU/GPU load until a viewer explicitly requests the stream in Web Companion. Zero-copy DXGI ddagrab + native WASAPI system audio."}
            </p>

            {/* Hardware / CPU Encoder Selector (with dynamic per-encoder presets & tunes!) */}
            <div className="space-y-1.5">
              <p className="text-[11px] font-bold text-white/70">
                {isHu
                  ? "Transzkódoló / Videó kódoló motor (GPU / CPU)"
                  : "Transcoder / Video Encoder Engine (GPU / CPU)"}
              </p>
              <div className="flex gap-1.5 flex-wrap">
                {(
                  [
                    { id: "auto", label: "Auto (GPU ★)", defPreset: "p2", defTune: "ll" },
                    { id: "nvenc", label: "GPU — NVENC (NVIDIA)", defPreset: "p2", defTune: "ll" },
                    { id: "amf", label: "GPU — AMF (AMD)", defPreset: "speed", defTune: "ultralowlatency" },
                    { id: "qsv", label: "GPU — QSV (Intel)", defPreset: "veryfast", defTune: "low_power" },
                    { id: "cpu", label: "CPU (x264 / x265)", defPreset: "ultrafast", defTune: "zerolatency" },
                  ] as const
                ).map((enc) => (
                  <button
                    key={enc.id}
                    onClick={() => {
                      ps5Audio.playSelect();
                      void updateSettings({
                        webPortal: {
                          ...portal,
                          streamEncoder: enc.id,
                          streamPreset: enc.defPreset,
                          streamTune: enc.defTune,
                        },
                      });
                    }}
                    className={`px-3 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                      (portal.streamEncoder || "auto") === enc.id
                        ? "bg-white text-slate-950"
                        : "bg-white/10 text-white/80 hover:bg-white/20"
                    }`}
                  >
                    {enc.label}
                  </button>
                ))}
              </div>
            </div>

            {/* Hardware GPU VRAM vs CPU Software Resolution Scaler (4K -> 1080p) */}
            <div className="space-y-1.5">
              <p className="text-[11px] font-bold text-white/70">
                {isHu
                  ? "Felbontás-skálázás / Átméretezés végrehajtója (4K → 1080p)"
                  : "Resolution Scaling Engine (e.g. 4K → 1080p Transcode)"}
              </p>
              <div className="flex gap-1.5 flex-wrap">
                {(
                  [
                    { id: "auto", hu: "Auto (GPU VRAM ★)", en: "Auto (GPU VRAM ★)" },
                    { id: "gpu", hu: "GPU (D3D11 Hardveres)", en: "GPU (D3D11 Hardware)" },
                    { id: "cpu", hu: "CPU (Szoftveres)", en: "CPU (Software)" },
                  ] as const
                ).map((sc) => (
                  <button
                    key={sc.id}
                    onClick={() => {
                      ps5Audio.playSelect();
                      void updateSettings({
                        webPortal: { ...portal, streamScaler: sc.id },
                      });
                    }}
                    className={`px-3 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                      (portal.streamScaler || "auto") === sc.id
                        ? "bg-white text-slate-950"
                        : "bg-white/10 text-white/80 hover:bg-white/20"
                    }`}
                  >
                    {isHu ? sc.hu : sc.en}
                  </button>
                ))}
              </div>
              <p className="text-[10px] text-white/50">
                {isHu
                  ? "GPU VRAM módban a videokártya a saját memóriájában skáláz (0% CPU, nulla másolás). Ha másik felbontást választasz, a Transzkód mód automatikusan bekapcsol."
                  : "GPU VRAM mode scales directly inside video memory (0% CPU, zero copy). Selecting any target resolution automatically enables Transcode mode."}
              </p>
            </div>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
              {/* Mode: Transcode vs Source */}
              <div className="space-y-1.5">
                <p className="text-[11px] font-bold text-white/70">
                  {isHu ? "Közvetítési mód" : "Stream Mode"}
                </p>
                <div className="flex gap-2">
                  {(
                    [
                      { id: "transcode", hu: "Transzkód", en: "Transcode" },
                      { id: "source", hu: "Forrás (Natív)", en: "Source (Native)" },
                    ] as const
                  ).map((m) => (
                    <button
                      key={m.id}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          webPortal: {
                            ...portal,
                            streamMode: m.id,
                            streamResolution: m.id === "source" ? "source" : portal.streamResolution === "source" ? "1080p" : portal.streamResolution || "1080p",
                          },
                        });
                      }}
                      className={`flex-1 py-2 rounded-xl text-xs font-bold cursor-pointer transition ${
                        (portal.streamMode || "transcode") === m.id
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {isHu ? m.hu : m.en}
                    </button>
                  ))}
                </div>
              </div>

              {/* Codec: H.264 vs H.265 */}
              <div className="space-y-1.5">
                <p className="text-[11px] font-bold text-white/70">
                  {isHu ? "Videó kodek" : "Video Codec"}
                </p>
                <div className="flex gap-2">
                  {(
                    [
                      { id: "h264", label: isHu ? "H.264 (Univerzális)" : "H.264 (Universal)" },
                      { id: "h265", label: "H.265 / HEVC" },
                    ] as const
                  ).map((c) => (
                    <button
                      key={c.id}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({ webPortal: { ...portal, streamCodec: c.id } });
                      }}
                      className={`flex-1 py-2 rounded-xl text-xs font-bold cursor-pointer transition ${
                        (portal.streamCodec || "h264") === c.id
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {c.label}
                    </button>
                  ))}
                </div>
              </div>

              {/* Resolution */}
              <div className="space-y-1.5">
                <p className="text-[11px] font-bold text-white/70">
                  {isHu ? "Felbontás" : "Resolution"}
                </p>
                <div className="flex gap-1.5 flex-wrap">
                  {(["720p", "1080p", "1440p", "2160p", "source"] as const).map((res) => (
                    <button
                      key={res}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          webPortal: {
                            ...portal,
                            streamResolution: res,
                            streamMode: res === "source" ? "source" : "transcode",
                          },
                        });
                      }}
                      className={`px-3 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                        (portal.streamResolution || "1080p") === res
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {res === "source" ? (isHu ? "Forrás" : "Source") : res === "2160p" ? "4K" : res}
                    </button>
                  ))}
                </div>
              </div>

              {/* FPS */}
              <div className="space-y-1.5">
                <p className="text-[11px] font-bold text-white/70">FPS</p>
                <div className="flex gap-2">
                  {[30, 60, 120].map((fps) => (
                    <button
                      key={fps}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({ webPortal: { ...portal, streamFps: fps } });
                      }}
                      className={`flex-1 py-1.5 rounded-xl text-xs font-bold cursor-pointer transition ${
                        (portal.streamFps || 60) === fps
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {fps} FPS
                    </button>
                  ))}
                </div>
              </div>

              {/* Dynamic Encoder-Specific Preset */}
              {(() => {
                const enc = portal.streamEncoder || "auto";
                const presets =
                  enc === "cpu"
                    ? [
                        { id: "ultrafast", label: "ultrafast" },
                        { id: "superfast", label: "superfast" },
                        { id: "veryfast", label: "veryfast" },
                        { id: "faster", label: "faster" },
                        { id: "fast", label: "fast" },
                        { id: "medium", label: "medium" },
                      ]
                    : enc === "amf"
                      ? [
                          { id: "speed", label: isHu ? "Speed (Gyors)" : "Speed" },
                          { id: "balanced", label: isHu ? "Balanced" : "Balanced" },
                          { id: "quality", label: isHu ? "Quality" : "Quality" },
                        ]
                      : enc === "qsv"
                        ? [
                            { id: "veryfast", label: "veryfast" },
                            { id: "faster", label: "faster" },
                            { id: "fast", label: "fast" },
                            { id: "medium", label: "medium" },
                          ]
                        : [
                            { id: "p1", label: "p1" },
                            { id: "p2", label: "p2 ★" },
                            { id: "p3", label: "p3" },
                            { id: "p4", label: "p4" },
                            { id: "p5", label: "p5" },
                            { id: "p6", label: "p6" },
                          ];
                const curP = portal.streamPreset || presets[0].id;
                return (
                  <div className="space-y-1.5">
                    <p className="text-[11px] font-bold text-white/70">
                      {enc === "cpu"
                        ? isHu
                          ? "CPU Preset (x264 / x265)"
                          : "CPU Preset (x264 / x265)"
                        : enc === "amf"
                          ? "AMF Preset"
                          : enc === "qsv"
                            ? "QSV Preset"
                            : "NVENC Preset"}
                    </p>
                    <div className="flex gap-1.5 flex-wrap">
                      {presets.map((p) => (
                        <button
                          key={p.id}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({ webPortal: { ...portal, streamPreset: p.id } });
                          }}
                          className={`px-2.5 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                            curP === p.id
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {p.label}
                        </button>
                      ))}
                    </div>
                  </div>
                );
              })()}

              {/* Dynamic Encoder-Specific Tune */}
              {(() => {
                const enc = portal.streamEncoder || "auto";
                const tunes =
                  enc === "cpu"
                    ? [
                        { id: "zerolatency", label: "zerolatency ★" },
                        { id: "fastdecode", label: "fastdecode" },
                        { id: "film", label: "film" },
                        { id: "animation", label: "animation" },
                        { id: "none", label: isHu ? "Nincs" : "None" },
                      ]
                    : enc === "amf"
                      ? [
                          { id: "ultralowlatency", label: "ultralowlatency ★" },
                          { id: "lowlatency", label: "lowlatency" },
                          { id: "transcoding", label: "transcoding" },
                        ]
                      : enc === "qsv"
                        ? [
                            { id: "low_power", label: "Low Power ★" },
                            { id: "normal", label: "Normal" },
                          ]
                        : [
                            { id: "ll", label: "LL (Low Latency ★)" },
                            { id: "ull", label: "ULL (Ultra Low)" },
                            { id: "hq", label: "HQ (Quality)" },
                          ];
                const curT = portal.streamTune || tunes[0].id;
                return (
                  <div className="space-y-1.5">
                    <p className="text-[11px] font-bold text-white/70">
                      {enc === "cpu"
                        ? isHu
                          ? "CPU Tune / Optimalizálás"
                          : "CPU Tune / Optimization"
                        : enc === "amf"
                          ? "AMF Usage"
                          : enc === "qsv"
                            ? "QSV Mode"
                            : "NVENC Tune"}
                    </p>
                    <div className="flex gap-1.5 flex-wrap">
                      {tunes.map((t) => (
                        <button
                          key={t.id}
                          onClick={() => {
                            ps5Audio.playSelect();
                            void updateSettings({ webPortal: { ...portal, streamTune: t.id } });
                          }}
                          className={`px-2.5 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                            curT === t.id
                              ? "bg-white text-slate-950"
                              : "bg-white/10 text-white/80 hover:bg-white/20"
                          }`}
                        >
                          {t.label}
                        </button>
                      ))}
                    </div>
                  </div>
                );
              })()}

              {/* Rate Control + Keyframe Interval + CPU Threads */}
              <div className="space-y-1.5">
                <p className="text-[11px] font-bold text-white/70">
                  {isHu ? "Bitráta vezérlés" : "Rate Control"}
                </p>
                <div className="flex gap-1.5">
                  {(
                    [
                      { id: "cbr", label: isHu ? "CBR (Ajánlott)" : "CBR (Rec.)" },
                      { id: "vbr", label: "VBR" },
                      {
                        id: "cqp",
                        label: (portal.streamEncoder || "auto") === "cpu" ? "CRF" : "CQP",
                      },
                    ] as const
                  ).map((rc) => (
                    <button
                      key={rc.id}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({ webPortal: { ...portal, streamRateControl: rc.id } });
                      }}
                      className={`flex-1 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                        (portal.streamRateControl || "cbr") === rc.id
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
                <p className="text-[11px] font-bold text-white/70">
                  {isHu ? "Kulcskocka időköz (Keyframe)" : "Keyframe Interval (GOP)"}
                </p>
                <div className="flex gap-2">
                  {[
                    { v: 1, l: isHu ? "1 mp ★ (Gyors helyreállás)" : "1s ★ (Fast Recovery)" },
                    { v: 2, l: isHu ? "2 mp (Élesebb kép)" : "2s (Sharper Quality)" },
                  ].map((kf) => (
                    <button
                      key={kf.v}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({ webPortal: { ...portal, streamKeyframeSec: kf.v } });
                      }}
                      className={`flex-1 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                        (portal.streamKeyframeSec ?? 1) === kf.v
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/80 hover:bg-white/20"
                      }`}
                    >
                      {kf.l}
                    </button>
                  ))}
                </div>
              </div>

              {(portal.streamEncoder || "auto") === "cpu" && (
                <div className="space-y-1.5 md:col-span-2">
                  <p className="text-[11px] font-bold text-white/70">
                    {isHu ? "CPU kódolói szálak száma" : "CPU Encoder Threads"}
                  </p>
                  <div className="flex gap-1.5 flex-wrap">
                    {[
                      { v: 0, l: "Auto" },
                      { v: 2, l: "2" },
                      { v: 4, l: "4 ★" },
                      { v: 6, l: "6" },
                      { v: 8, l: "8" },
                    ].map((th) => (
                      <button
                        key={th.v}
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({ webPortal: { ...portal, streamCpuThreads: th.v } });
                        }}
                        className={`px-3.5 py-1.5 rounded-xl text-[11px] font-bold cursor-pointer transition ${
                          (portal.streamCpuThreads ?? 4) === th.v
                            ? "bg-white text-slate-950"
                            : "bg-white/10 text-white/80 hover:bg-white/20"
                        }`}
                      >
                        {th.l}
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>

            {/* Bitrate Slider (2 - 80 Mbps) */}
            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-xs">
                <span className="font-bold text-white/75">
                  {isHu ? "Stream bitráta" : "Stream Bitrate"}
                </span>
                <span className="font-extrabold text-emerald-300 tabular-nums">
                  {Math.round(portal.streamBitrateMbps ?? 15)} Mbit/s
                </span>
              </div>
              <input
                type="range"
                min={2}
                max={80}
                step={1}
                value={Math.round(portal.streamBitrateMbps ?? 15)}
                onChange={(e) =>
                  void updateSettings({
                    webPortal: { ...portal, streamBitrateMbps: Number(e.target.value) },
                  })
                }
                className="w-full accent-emerald-400"
              />
            </div>

            {/* Live Audio (WASAPI Loopback) Switch + Audio Bitrate */}
            <div className="p-3.5 rounded-2xl bg-black/35 border border-white/10 space-y-2.5">
              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  void updateSettings({
                    webPortal: {
                      ...portal,
                      streamAudioEnabled: !(portal.streamAudioEnabled ?? true),
                    },
                  });
                }}
                className="w-full flex items-center justify-between gap-4 text-left cursor-pointer"
              >
                <div className="min-w-0">
                  <p className="text-xs font-bold text-white">
                    {isHu
                      ? "🔊 Élő rendszer- és játékhang továbbítása (Windows WASAPI Loopback)"
                      : "🔊 Stream Live System & Game Audio (Windows WASAPI Loopback)"}
                  </p>
                  <p className="text-[11px] text-white/55 mt-0.5">
                    {isHu
                      ? "Közvetlenül a Windows hangkimenetről rögzíti a sztereó hangot (nincs szükség virtuális kábelre)."
                      : "Captures stereo audio directly from your Windows output device — no virtual audio cables needed."}
                  </p>
                </div>
                <span
                  className={`w-11 h-6 rounded-full p-0.5 transition shrink-0 flex items-center ${
                    (portal.streamAudioEnabled ?? true)
                      ? "bg-emerald-500 justify-end"
                      : "bg-white/20 justify-start"
                  }`}
                >
                  <span className="w-5 h-5 rounded-full bg-white shadow" />
                </span>
              </button>
              {(portal.streamAudioEnabled ?? true) && (
                <div className="flex items-center gap-2 pt-1">
                  <span className="text-[11px] font-bold text-white/60">
                    {isHu ? "Hang bitráta:" : "Audio bitrate:"}
                  </span>
                  {[128, 192, 256, 320].map((ab) => (
                    <button
                      key={ab}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void updateSettings({
                          webPortal: { ...portal, streamAudioBitrateKbps: ab },
                        });
                      }}
                      className={`px-2.5 py-1 rounded-lg text-[11px] font-bold cursor-pointer transition ${
                        (portal.streamAudioBitrateKbps ?? 192) === ab
                          ? "bg-white text-slate-950"
                          : "bg-white/10 text-white/75 hover:bg-white/20"
                      }`}
                    >
                      {ab}k
                    </button>
                  ))}
                </div>
              )}
            </div>

            {/* Show Windows OS Cursor in Live Stream (Default OFF for clean in-game play!) */}
            <button
              onClick={() => {
                ps5Audio.playSelect();
                void updateSettings({
                  webPortal: {
                    ...portal,
                    streamShowCursor: !(portal.streamShowCursor ?? false),
                  },
                });
              }}
              className="w-full p-3.5 rounded-2xl bg-black/35 hover:bg-black/45 border border-white/10 flex items-center justify-between gap-4 text-left cursor-pointer transition"
            >
              <div className="min-w-0">
                <p className="text-xs font-bold text-white">
                  {isHu
                    ? "🖱 Windows rendszerkurzor mutatása a streamben (Alap: KI)"
                    : "🖱 Show Windows OS Cursor in Live Stream (Default: OFF)"}
                </p>
                <p className="text-[11px] text-white/55 mt-0.5">
                  {isHu
                    ? "Kikapcsolva játék közben egérmozgatáskor sem jelenik meg idegen Windows nyíl a kép felett (a játék saját kurzora ettől még látszik)."
                    : "When off, picking up the mouse in-game never overlays a stray Windows arrow on the stream (the game's own cursor remains visible)."}
                </p>
              </div>
              <span
                className={`w-11 h-6 rounded-full p-0.5 transition shrink-0 flex items-center ${
                  (portal.streamShowCursor ?? false)
                    ? "bg-sky-500 justify-end"
                    : "bg-white/20 justify-start"
                }`}
              >
                <span className="w-5 h-5 rounded-full bg-white shadow" />
              </span>
            </button>

            {/* Remote Input Switch (Keyboard + Mouse + Gamepad) */}
            <button
              onClick={() => {
                ps5Audio.playSelect();
                void updateSettings({
                  webPortal: {
                    ...portal,
                    streamAllowGamepad: !(portal.streamAllowGamepad ?? true),
                  },
                });
              }}
              className="w-full p-3.5 rounded-2xl bg-black/35 hover:bg-black/45 border border-white/10 flex items-center justify-between gap-4 text-left cursor-pointer transition"
            >
              <div className="flex items-center gap-3 min-w-0">
                <Gamepad2 className="w-4 h-4 text-sky-300 shrink-0" />
                <div className="min-w-0">
                  <p className="text-xs font-bold text-white">
                    {isHu
                      ? "Távoli vezérlés engedélyezése (Billentyűzet + Egér + Xbox / DualSense)"
                      : "Allow Remote Input (Keyboard + Mouse + Xbox / DualSense)"}
                  </p>
                  <p className="text-[11px] text-white/55 mt-0.5">
                    {isHu
                      ? "A távoli böngészőből egérrel, billentyűzettel (FPS Pointer Lock is) és Xbox/DualSense kontrollerrel is irányítható a PrimeStation és a futó játékok."
                      : "Control PrimeStation menus and live PC games directly from your remote browser using keyboard, mouse (with FPS Pointer Lock), or Xbox / DualSense gamepads."}
                  </p>
                </div>
              </div>
              <span
                className={`w-11 h-6 rounded-full p-0.5 transition shrink-0 flex items-center ${
                  (portal.streamAllowGamepad ?? true)
                    ? "bg-sky-500 justify-end"
                    : "bg-white/20 justify-start"
                }`}
              >
                <span className="w-5 h-5 rounded-full bg-white shadow" />
              </span>
            </button>
          </div>
        )}
      </div>

      {/* 3-Step Quick Guide */}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
        {[
          {
            step: "1",
            huT: "Csatlakozz a Wi-Fi-re",
            enT: "Join the Same Wi-Fi",
            huD: "A telefonod vagy másik géped legyen ugyanazon a helyi hálózaton, mint a PC.",
            enD: "Make sure your phone or laptop is connected to the same local network.",
          },
          {
            step: "2",
            huT: "Olvasd be a QR-kódot",
            enT: "Scan the QR Code",
            huD: "Kapcsold be fent a Web Portalt, és olvasd be kamerával a megjelenő QR-kódot.",
            enD: "Enable Web Portal above and scan the QR code or enter the LAN address.",
          },
          {
            step: "3",
            huT: "Torrent & Média bármilyen eszközről",
            enT: "Torrents & Media on Any Device",
            huD: "Tölts fel .torrent fájlt, vagy nézd meg, töltsd le és kezeld a 4K képeidet és videóidat PC-ről, laptopról vagy telefonról!",
            enD: "Drop .torrent files or stream, download, and manage your 4K screenshots & replay clips from any PC, laptop, tablet, or phone!",
          },
        ].map((item) => (
          <div
            key={item.step}
            className="p-4 rounded-2xl bg-black/25 border border-white/10 space-y-1"
          >
            <div className="flex items-center gap-2">
              <span className="w-6 h-6 rounded-full bg-cyan-400/20 border border-cyan-400/40 text-cyan-200 text-xs font-extrabold flex items-center justify-center">
                {item.step}
              </span>
              <p className="text-xs font-bold text-white flex items-center gap-1.5">
                {item.step === "2" && <Smartphone className="w-3.5 h-3.5 text-cyan-300" />}
                <span>{isHu ? item.huT : item.enT}</span>
              </p>
            </div>
            <p className="text-[11px] text-white/55 leading-relaxed">
              {isHu ? item.huD : item.enD}
            </p>
          </div>
        ))}
      </div>
    </div>
  );
};
