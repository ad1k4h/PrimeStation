import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowRight,
  CheckCircle2,
  Cpu,
  Download,
  Flame,
  Loader2,
  MemoryStick,
  Sparkles,
  TrendingUp,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusPreferredIn,
  moveSpatialFocus,
  resetSpatialMemory,
} from "../input/spatialNav";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { PSButtonGlyph } from "./PS5Icons";

/**
 * 100% Controller-Driven Couch Hardware Upgrade Assistant:
 * Automatically activates when PrimeStation detects a GPU, CPU, or RAM upgrade
 * (e.g., upgrading from RTX 3070 Ti -> RTX 3080 Ti) and lets the user check/install
 * official NVIDIA/AMD/CPU sensor drivers straight from the couch while tracking
 * per-game FPS Gain (`Avg FPS`, `1% Low`, `0.1% Low`) against the previous hardware!
 */
export const HardwareUpgradeModal: React.FC = () => {
  const modalOpen = usePrimeStore((s) => s.hardwareChangeModalOpen);
  const hwHistory = usePrimeStore((s) => s.hardwareHistory);
  const dismissHardwareChange = usePrimeStore((s) => s.dismissHardwareChange);
  const closeHardwareChangeModal = usePrimeStore((s) => s.closeHardwareChangeModal);
  const checkDriverUpdates = usePrimeStore((s) => s.checkDriverUpdates);
  const driverUpdates = usePrimeStore((s) => s.driverUpdates);
  const driversChecking = usePrimeStore((s) => s.driversChecking);
  const settings = usePrimeStore((s) => s.settings);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const openSettingsCategory = usePrimeStore((s) => s.openSettingsCategory);

  const change = hwHistory?.latestChange ?? null;
  const isOpen = Boolean(modalOpen && change);
  const isHu = settings.language === "hu";
  const t = getTranslations(settings.language);
  const containerRef = useRef<HTMLDivElement | null>(null);

  const [installingId, setInstallingId] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  useEffect(() => {
    if (isOpen) {
      ps5Audio.playToast();
      setStatusMsg(null);
      if (isTauriRuntime() && driverUpdates.length === 0 && !driversChecking) {
        void checkDriverUpdates(true);
      }
      const id = window.setTimeout(() => {
        resetSpatialMemory(containerRef.current);
        focusPreferredIn(containerRef.current);
      }, 70);
      return () => window.clearTimeout(id);
    } else {
      clearSpatialFocus(containerRef.current);
    }
  }, [isOpen]);

  const gpuVendor = (change?.newGpuVendor || "").toLowerCase();
  const isBasicDisplay = (change?.newGpu || "").toLowerCase().includes("basic display");
  const gpuDriverEntry = driverUpdates.find((d) => d.category === "gpu") ?? null;

  const handleInstallGpuDriver = useCallback(
    async (vendorOverride?: "nvidia" | "amd_radeon") => {
      if (installingId) return;
      ps5Audio.playSelect();
      if (!isTauriRuntime()) {
        setStatusMsg(isHu ? "Előnézeti mód — Windows-on automatikusan elindítja a drivert." : "Preview mode — runs on Windows.");
        return;
      }

      const driverId =
        vendorOverride ||
        (gpuVendor.includes("amd") || gpuVendor.includes("radeon")
          ? "amd_radeon"
          : "nvidia");
      setInstallingId(driverId);
      setStatusMsg(
        isHu
          ? "Hivatalos GPU illesztőprogram keresése és indítása (Kontroller Egér mód automatikusan bekapcsol)..."
          : "Fetching & launching official GPU driver installer (Controller Mouse Mode activates automatically)...",
      );
      try {
        // Refresh driver list first so we grab the exact latest WHQL direct installer URL!
        const freshList = await checkDriverUpdates(true);
        const match =
          freshList.find((d) => d.id === driverId) ||
          freshList.find((d) => d.category === "gpu");
        const res = await api.installDriverUpdate(
          driverId,
          match?.downloadUrl ?? null,
          true,
        );
        const okText =
          res === "opened_url"
            ? isHu
              ? "Hivatalos driver oldal megnyitva — válaszd ki a kártyád és telepítsd!"
              : "Official driver page opened — select your GPU and install!"
            : isHu
              ? "Driver telepítő elindítva! A karokkal tudsz kattintani (Kontroller Egér mód aktív)."
              : "Driver installer launched! Use sticks to navigate (Controller Mouse Mode active).";
        setStatusMsg(okText);
        pushToast({
          title: isHu ? "GPU Driver telepítő elindult" : "GPU Driver Setup Started",
          subtitle: match?.latestVersion ? `v${match.latestVersion}` : undefined,
          kind: "success",
        });
      } catch (e) {
        setStatusMsg(String(e));
        pushToast({
          title: isHu ? "Driver letöltési hiba" : "Driver Download Error",
          subtitle: String(e),
          kind: "warning",
        });
      } finally {
        setInstallingId(null);
      }
    },
    [installingId, gpuVendor, isHu, checkDriverUpdates, pushToast],
  );

  const handleInstallCpuSensor = useCallback(async () => {
    if (installingId || !isTauriRuntime()) return;
    ps5Audio.playSelect();
    setInstallingId("pawnio");
    try {
      const res = await api.installCpuSensorDriver();
      setStatusMsg(
        res.needsAdminRelaunch
          ? isHu
            ? "PawnIO CPU szenzor telepítve — újraindítás Rendszergazdaként a hőfok aktiválásához."
            : "PawnIO CPU sensor installed — relaunch as Admin to activate live CPU temps."
          : isHu
            ? "PawnIO CPU szenzor aktív az új processzorhoz!"
            : "PawnIO CPU sensor active for your new processor!",
      );
      pushToast({
        title: isHu ? "CPU Szenzor kész!" : "CPU Sensor Ready!",
        kind: "success",
      });
    } catch (e) {
      setStatusMsg(String(e));
    } finally {
      setInstallingId(null);
    }
  }, [installingId, isHu, pushToast]);

  const handleAcknowledge = useCallback(async () => {
    ps5Audio.playSelect();
    await dismissHardwareChange();
  }, [dismissHardwareChange]);

  useConsoleInput(
    96,
    isOpen,
    useCallback(
      (action) => {
        if (installingId) return true;
        if (action === "circle") {
          ps5Audio.playBack();
          closeHardwareChangeModal();
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(containerRef.current, action);
          return true;
        }
        if (action === "cross") {
          activateSpatialFocus(containerRef.current);
          return true;
        }
        return true;
      },
      [installingId, closeHardwareChangeModal],
    ),
  );

  return (
    <AnimatePresence>
      {isOpen && change && (
        <motion.div
          key="ps5-hw-upgrade-modal"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[192] bg-black/82 backdrop-blur-2xl flex items-center justify-center p-6 xl:p-10"
        >
          <motion.div
            ref={containerRef}
            initial={{ scale: 0.93, y: 20, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.95, y: 12, opacity: 0 }}
            transition={{ type: "spring", stiffness: 320, damping: 28 }}
            className="w-full max-w-3xl max-h-[90vh] overflow-y-auto no-scrollbar ps5-glass rounded-[30px] border border-emerald-400/40 p-6 xl:p-8 shadow-[0_32px_96px_rgba(0,0,0,0.92)] space-y-5"
          >
            {/* Header */}
            <div className="flex items-start justify-between gap-4">
              <div className="space-y-1.5">
                <span className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full bg-emerald-500/20 border border-emerald-400/45 text-emerald-200 text-[11px] font-bold uppercase tracking-wider">
                  <Sparkles className="w-3.5 h-3.5" />
                  <span>{isHu ? "Hardverváltozás észlelve" : "Hardware Changed Detected"}</span>
                </span>
                <h2 className="text-2xl xl:text-3xl font-semibold text-white">
                  {isHu
                    ? "Új hardvered van — állítsuk be a kanapéról!"
                    : "New Hardware Detected — Couch Upgrade Assistant"}
                </h2>
                <p className="text-sm text-white/65 leading-relaxed">
                  {isHu
                    ? "A korábbi FPS méréseid biztonságban megmaradtak. Az új hardveren készült játékmenetek után minden játéknál automatikusan látod majd a százalékos teljesítménynövekedést (Avg FPS, 1% és 0.1% Low)!"
                    : "Your previous FPS benchmarks are safely archived. Once you play a few sessions on your new hardware, every game will automatically display your exact % Performance Gain (Avg FPS, 1% & 0.1% Lows)!"}
                </p>
              </div>
            </div>

            {/* Detected Component Upgrade Diff Cards */}
            <div className="space-y-2.5">
              {change.gpuChanged && (
                <div className="p-4 rounded-2xl bg-gradient-to-r from-emerald-500/12 via-sky-500/10 to-black/45 border border-emerald-400/35 flex items-center justify-between gap-3 flex-wrap">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-10 h-10 rounded-xl bg-emerald-500/20 border border-emerald-400/35 flex items-center justify-center shrink-0">
                      <Flame className="w-5 h-5 text-emerald-300" />
                    </div>
                    <div className="min-w-0">
                      <p className="text-[10px] font-bold uppercase tracking-wider text-emerald-300">
                        {isHu ? "Videokártya (GPU) csere" : "Graphics Card (GPU) Upgrade"}
                      </p>
                      <div className="flex items-center gap-2 flex-wrap text-sm mt-0.5">
                        <span className="text-white/55 line-through">{change.previousGpu}</span>
                        <ArrowRight className="w-4 h-4 text-emerald-300 shrink-0" />
                        <span className="font-bold text-white">{change.newGpu}</span>
                      </div>
                    </div>
                  </div>
                </div>
              )}

              {change.cpuChanged && (
                <div className="p-4 rounded-2xl bg-gradient-to-r from-sky-500/12 via-indigo-500/10 to-black/45 border border-sky-400/35 flex items-center justify-between gap-3 flex-wrap">
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="w-10 h-10 rounded-xl bg-sky-500/20 border border-sky-400/35 flex items-center justify-center shrink-0">
                      <Cpu className="w-5 h-5 text-sky-300" />
                    </div>
                    <div className="min-w-0">
                      <p className="text-[10px] font-bold uppercase tracking-wider text-sky-300">
                        {isHu ? "Processzor (CPU) csere" : "Processor (CPU) Upgrade"}
                      </p>
                      <div className="flex items-center gap-2 flex-wrap text-sm mt-0.5">
                        <span className="text-white/55 line-through">{change.previousCpu}</span>
                        <ArrowRight className="w-4 h-4 text-sky-300 shrink-0" />
                        <span className="font-bold text-white">{change.newCpu}</span>
                      </div>
                    </div>
                  </div>
                </div>
              )}

              {change.ramChanged && (
                <div className="p-4 rounded-2xl bg-white/[0.06] border border-violet-400/35 flex items-center gap-3">
                  <div className="w-10 h-10 rounded-xl bg-violet-500/20 border border-violet-400/35 flex items-center justify-center shrink-0">
                    <MemoryStick className="w-5 h-5 text-violet-300" />
                  </div>
                  <div>
                    <p className="text-[10px] font-bold uppercase tracking-wider text-violet-300">
                      {isHu ? "Memória (RAM) bővítés" : "System Memory (RAM) Change"}
                    </p>
                    <div className="flex items-center gap-2 text-sm mt-0.5">
                      <span className="text-white/55">{Math.round(change.previousRamGb)} GB</span>
                      <ArrowRight className="w-4 h-4 text-violet-300" />
                      <span className="font-bold text-white">{Math.round(change.newRamGb)} GB</span>
                    </div>
                  </div>
                </div>
              )}
            </div>

            {statusMsg && (
              <div className="p-3.5 rounded-2xl bg-sky-500/15 border border-sky-400/40 text-xs text-sky-100 flex items-center gap-2.5">
                <CheckCircle2 className="w-4 h-4 text-sky-300 shrink-0" />
                <span>{statusMsg}</span>
              </div>
            )}

            {/* 1-Click Couch Driver & Setup Actions */}
            <div className="space-y-2.5">
              {change.gpuChanged && (
                <>
                  {isBasicDisplay ? (
                    <div data-spatial-row="true" className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                      <button
                        data-default-focus="true"
                        disabled={Boolean(installingId)}
                        onClick={() => void handleInstallGpuDriver("nvidia")}
                        className="p-4 rounded-2xl bg-emerald-500/22 hover:bg-emerald-500 border border-emerald-400/50 text-white text-left flex items-center gap-3 transition cursor-pointer disabled:opacity-50"
                      >
                        {installingId === "nvidia" ? (
                          <Loader2 className="w-5 h-5 animate-spin shrink-0" />
                        ) : (
                          <Download className="w-5 h-5 shrink-0" />
                        )}
                        <div>
                          <p className="text-sm font-bold">
                            {isHu ? "NVIDIA GeForce Driver telepítése" : "Install NVIDIA GeForce Driver"}
                          </p>
                          <p className="text-[11px] text-white/75">
                            {isHu ? "RTX 3080 Ti / 30xx / 40xx / 50xx Game Ready" : "Official Game Ready WHQL Installer"}
                          </p>
                        </div>
                      </button>
                      <button
                        disabled={Boolean(installingId)}
                        onClick={() => void handleInstallGpuDriver("amd_radeon")}
                        className="p-4 rounded-2xl bg-rose-500/20 hover:bg-rose-500 border border-rose-400/45 text-white text-left flex items-center gap-3 transition cursor-pointer disabled:opacity-50"
                      >
                        {installingId === "amd_radeon" ? (
                          <Loader2 className="w-5 h-5 animate-spin shrink-0" />
                        ) : (
                          <Download className="w-5 h-5 shrink-0" />
                        )}
                        <div>
                          <p className="text-sm font-bold">
                            {isHu ? "AMD Radeon Driver telepítése" : "Install AMD Radeon Driver"}
                          </p>
                          <p className="text-[11px] text-white/75">
                            {isHu ? "Hivatalos AMD Adrenalin csomag" : "Official AMD Adrenalin Edition"}
                          </p>
                        </div>
                      </button>
                    </div>
                  ) : (
                    <button
                      data-default-focus="true"
                      disabled={Boolean(installingId)}
                      onClick={() => void handleInstallGpuDriver()}
                      className="w-full p-4 rounded-2xl bg-emerald-500/22 hover:bg-emerald-500 border border-emerald-400/50 text-white text-left flex items-center justify-between gap-3 transition cursor-pointer disabled:opacity-50"
                    >
                      <div className="flex items-center gap-3">
                        {installingId ? (
                          <Loader2 className="w-5 h-5 animate-spin shrink-0" />
                        ) : (
                          <Download className="w-5 h-5 shrink-0" />
                        )}
                        <div>
                          <p className="text-sm font-bold">
                            {gpuVendor.includes("amd") || gpuVendor.includes("radeon")
                              ? isHu
                                ? "Legújabb AMD Radeon Driver beszerzése és telepítése"
                                : "Download & Install Latest AMD Radeon Driver"
                              : isHu
                                ? "Legújabb NVIDIA Game Ready Driver beszerzése és telepítése"
                                : "Download & Install Latest NVIDIA Game Ready Driver"}
                          </p>
                          <p className="text-[11px] text-white/75">
                            {gpuDriverEntry?.latestVersion
                              ? `${isHu ? "Elérhető verzió" : "Latest version"}: v${gpuDriverEntry.latestVersion} • ${isHu ? "Kontrolleres telepítés" : "Couch controller setup"}`
                              : isHu
                                ? "Automatikusan letölti a hivatalos drivert és bekapcsolja a kontrolleres egeret"
                                : "Automatically downloads the official driver and enables Controller Mouse Mode"}
                          </p>
                        </div>
                      </div>
                      <span className="px-2.5 py-1 rounded-full bg-emerald-300 text-slate-950 text-[10px] font-extrabold uppercase shrink-0">
                        {isHu ? "1 kattintás" : "1-Click"}
                      </span>
                    </button>
                  )}
                </>
              )}

              {change.cpuChanged && (
                <button
                  disabled={Boolean(installingId)}
                  onClick={() => void handleInstallCpuSensor()}
                  className="w-full p-3.5 rounded-2xl bg-sky-500/20 hover:bg-sky-500 border border-sky-400/45 text-white text-left flex items-center gap-3 transition cursor-pointer disabled:opacity-50"
                >
                  {installingId === "pawnio" ? (
                    <Loader2 className="w-5 h-5 animate-spin shrink-0" />
                  ) : (
                    <Cpu className="w-5 h-5 shrink-0" />
                  )}
                  <div>
                    <p className="text-sm font-bold">
                      {isHu ? "CPU Szenzor driver (PawnIO) ellenőrzése / telepítése" : "Verify / Install CPU Sensor Driver (PawnIO)"}
                    </p>
                    <p className="text-[11px] text-white/70">
                      {isHu
                        ? "Pontos Ryzen / Intel mag-hőmérsékletek az új processzorhoz"
                        : "Accurate Ryzen / Intel core temperatures for your new CPU"}
                    </p>
                  </div>
                </button>
              )}
            </div>

            {/* Footer Actions */}
            <div
              data-spatial-row="true"
              className="flex items-center justify-between gap-3 flex-wrap pt-2"
            >
              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  closeHardwareChangeModal();
                  openSettingsCategory("system");
                }}
                className="h-11 px-5 rounded-2xl bg-white/10 hover:bg-white/20 border border-white/15 text-white text-sm font-semibold transition cursor-pointer"
              >
                {isHu ? "Összes driver központ" : "Open Driver Center"}
              </button>

              <button
                data-default-focus={!change.gpuChanged ? "true" : undefined}
                onClick={() => void handleAcknowledge()}
                className="h-11 px-6 rounded-2xl bg-white hover:bg-sky-100 text-slate-950 text-sm font-bold flex items-center gap-2 transition cursor-pointer"
              >
                <TrendingUp className="w-4 h-4" />
                <span>
                  {isHu ? "Rendben, mérjük az új FPS-eket!" : "Got it — Start New FPS Tracking!"}
                </span>
              </button>
            </div>

            <div className="flex items-center justify-center gap-5 text-[11px] text-white/50 pt-1 border-t border-white/10">
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="dpad" />
                <span>{isHu ? "Navigáció" : "Navigate"}</span>
              </span>
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="cross" />
                <span>{t.hints.select}</span>
              </span>
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="circle" />
                <span>{t.common.close}</span>
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
