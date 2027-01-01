import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, CloudDownload, CloudUpload, HardDrive, Loader2, LogOut, ShieldCheck, X } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { activateSpatialFocus, focusFirstIn, moveSpatialFocus } from "../input/spatialNav";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { ProfileAvatar } from "./ProfileAvatar";
import { PSButtonGlyph } from "./PS5Icons";

/**
 * Fullscreen Console Logout / Profile Switch Save-Sync Animation & Save Vault Conflict Resolver:
 * 1. Whenever the user signs out, switches profiles, exits PrimeStation, or shuts down the PC,
 *    displays a sleek frosted-glass "Kijelentkezés..." / "Signing Out..." animation while
 *    backing up the active profile's game saves into its local Data Pool + mirroring to Save Vault.
 * 2. When signing into a profile whose Save Vault copy is newer/differs from the local Data Pool,
 *    presents a 100% controller-driven conflict resolution modal so the user can pick Vault or Local.
 */
export const ProfileSyncOverlay: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const profileSyncState = usePrimeStore((s) => s.profileSyncState);
  const profileVaultConflicts = usePrimeStore((s) => s.profileVaultConflicts);
  const setProfileVaultConflicts = usePrimeStore((s) => s.setProfileVaultConflicts);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isHu = settings.language === "hu";
  const [busyGameId, setBusyGameId] = useState<string | null>(null);
  const conflictRef = useRef<HTMLDivElement | null>(null);

  const showSync = Boolean(profileSyncState?.active);
  const showConflicts = !showSync && profileVaultConflicts.length > 0;

  useEffect(() => {
    if (showConflicts) {
      const id = window.setTimeout(() => focusFirstIn(conflictRef.current, false), 80);
      return () => window.clearTimeout(id);
    }
  }, [showConflicts]);

  useConsoleInput(
    99,
    showSync || showConflicts,
    useCallback(
      (action) => {
        if (showSync) return true; // Lock navigation while saving/swapping saves safely
        if (action === "circle") {
          ps5Audio.playBack();
          setProfileVaultConflicts([]);
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(conflictRef.current, action);
          return true;
        }
        if (action === "cross") {
          activateSpatialFocus(conflictRef.current);
          return true;
        }
        return true;
      },
      [showSync, setProfileVaultConflicts],
    ),
  );

  const activeProfile = (settings.profiles ?? []).find(
    (p) => p.id === settings.activeProfileId,
  );

  const resolveConflict = async (gameId: string, gameTitle: string, choice: "vault" | "local") => {
    if (!isTauriRuntime() || busyGameId) return;
    setBusyGameId(gameId);
    ps5Audio.playSelect();
    try {
      if (choice === "vault") {
        await api.restoreGameSavesVault(gameId);
        pushToast({
          title: isHu ? "Vault mentés letöltve" : "Vault Save Restored",
          subtitle: `${gameTitle} (${isHu ? "Helyi tár frissítve" : "Local pool updated"})`,
          kind: "success",
        });
      } else {
        await api.backupGameSavesVault(gameId);
        pushToast({
          title: isHu ? "Helyi mentés feltöltve" : "Local Save Uploaded",
          subtitle: `${gameTitle} → Save Vault`,
          kind: "success",
        });
      }
      setProfileVaultConflicts(profileVaultConflicts.filter((c) => c.gameId !== gameId));
    } catch (e) {
      pushToast({
        title: isHu ? "Szinkronizálási hiba" : "Sync Error",
        subtitle: String(e),
        kind: "warning",
      });
    } finally {
      setBusyGameId(null);
    }
  };

  const phaseTitle = (() => {
    const ph = profileSyncState?.phase || "logout";
    if (ph === "restore") {
      return isHu
        ? `Bejelentkezés: ${profileSyncState?.targetProfileName || profileSyncState?.profileName || ""}...`
        : `Signing in: ${profileSyncState?.targetProfileName || profileSyncState?.profileName || ""}...`;
    }
    if (ph === "vault_check") {
      return isHu ? "Save Vault ellenőrzése..." : "Checking Save Vault...";
    }
    return isHu ? "Kijelentkezés..." : "Signing Out...";
  })();

  const phaseSub = (() => {
    const ph = profileSyncState?.phase || "logout";
    if (ph === "restore") {
      return isHu
        ? "Profil játékmentéseinek betöltése a helyi adattárból..."
        : "Loading profile game saves from local data pool...";
    }
    if (ph === "vault_check") {
      return isHu
        ? "Eltérések ellenőrzése a helyi adattár és a Save Vault között..."
        : "Comparing local profile pool against Save Vault...";
    }
    return isHu
      ? `Mentések biztonsági mentése (${profileSyncState?.profileName || activeProfile?.name || ""})${settings.saveVault?.enabled ? " + Save Vault tükrözés" : ""}...`
      : `Backing up game saves (${profileSyncState?.profileName || activeProfile?.name || ""})${settings.saveVault?.enabled ? " + mirroring to Save Vault" : ""}...`;
  })();

  const pct =
    profileSyncState && profileSyncState.total > 0
      ? Math.min(100, Math.round((profileSyncState.done / profileSyncState.total) * 100))
      : 15;

  return (
    <AnimatePresence>
      {showSync && (
        <motion.div
          key="profile-sync-anim"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.28 }}
          className="fixed inset-0 z-[260] flex flex-col items-center justify-center bg-[#040712]/94 backdrop-blur-3xl p-8 select-none"
        >
          <motion.div
            initial={{ scale: 0.92, opacity: 0, y: 16 }}
            animate={{ scale: 1, opacity: 1, y: 0 }}
            exit={{ scale: 0.95, opacity: 0 }}
            transition={{ duration: 0.32, ease: [0.16, 1, 0.3, 1] }}
            className="w-full max-w-lg rounded-[32px] bg-[#0a1124]/92 border border-white/15 shadow-[0_32px_100px_rgba(0,0,0,0.88)] p-9 flex flex-col items-center text-center gap-6"
          >
            {/* Glowing Spinning Avatar Ring */}
            <div className="relative w-28 h-28 flex items-center justify-center">
              <motion.div
                animate={{ rotate: 360 }}
                transition={{ duration: 2.2, repeat: Infinity, ease: "linear" }}
                className="absolute inset-0 rounded-full border-[3px] border-transparent border-t-sky-400 border-r-emerald-400/70"
              />
              <div className="absolute inset-2 rounded-full border border-white/10" />
              <ProfileAvatar
                avatarId={activeProfile?.avatarEmoji}
                color={activeProfile?.avatarColor || settings.avatarColor}
                customImagePath={activeProfile?.customAvatarPath}
                name={profileSyncState?.profileName || settings.userName}
                sizeClass="w-20 h-20"
                roundedClass="rounded-full"
              />
              <span className="absolute -bottom-1 -right-1 w-9 h-9 rounded-full bg-[#0a1124] border border-sky-400/50 flex items-center justify-center text-sky-300 shadow-lg">
                {profileSyncState?.phase === "restore" ? (
                  <HardDrive className="w-4 h-4 animate-pulse" />
                ) : (
                  <LogOut className="w-4 h-4" />
                )}
              </span>
            </div>

            <div className="space-y-1.5">
              <h2 className="text-2xl font-bold text-white tracking-tight">{phaseTitle}</h2>
              <p className="text-sm text-white/65">{phaseSub}</p>
            </div>

            {/* Live Save Progress Bar */}
            <div className="w-full space-y-2">
              <div className="h-2 w-full rounded-full bg-white/10 overflow-hidden">
                <motion.div
                  initial={{ width: "8%" }}
                  animate={{ width: `${Math.max(10, pct)}%` }}
                  transition={{ duration: 0.35, ease: "easeOut" }}
                  className="h-full rounded-full bg-gradient-to-r from-sky-400 via-cyan-300 to-emerald-400"
                />
              </div>
              <div className="flex items-center justify-between text-xs text-white/55 tabular-nums">
                <span className="truncate max-w-[75%] flex items-center gap-1.5">
                  <Loader2 className="w-3.5 h-3.5 animate-spin text-sky-300 shrink-0" />
                  <span className="truncate">
                    {profileSyncState?.currentGame ||
                      (isHu ? "Adattár előkészítése..." : "Preparing data pool...")}
                  </span>
                </span>
                <span className="font-semibold text-sky-200">{pct}%</span>
              </div>
            </div>

            <div className="flex items-center gap-2 text-[11px] text-emerald-300/80 bg-emerald-500/10 border border-emerald-400/20 px-4 py-1.5 rounded-full">
              <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
              <span>
                {isHu
                  ? "Helyi profil adattár védett • Ne kapcsold ki a gépet"
                  : "Local profile data pool protected • Please wait"}
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}

      {showConflicts && (
        <motion.div
          key="profile-vault-conflicts"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[255] flex items-center justify-center p-6 bg-black/78 backdrop-blur-2xl"
        >
          <motion.div
            ref={conflictRef}
            initial={{ scale: 0.94, opacity: 0, y: 18 }}
            animate={{ scale: 1, opacity: 1, y: 0 }}
            exit={{ scale: 0.94, opacity: 0 }}
            className="w-full max-w-2xl max-h-[84vh] rounded-[28px] bg-[#0a1020]/96 border border-amber-400/35 shadow-[0_28px_90px_rgba(0,0,0,0.85)] flex flex-col overflow-hidden"
          >
            <div className="px-6 py-5 border-b border-white/10 flex items-center justify-between gap-4">
              <div className="flex items-center gap-3.5">
                <div className="w-11 h-11 rounded-2xl bg-amber-400/20 border border-amber-300/45 text-amber-200 flex items-center justify-center shrink-0">
                  <AlertTriangle className="w-5 h-5" />
                </div>
                <div>
                  <p className="text-[11px] uppercase tracking-[0.2em] text-amber-300 font-bold">
                    Save Vault • {isHu ? "Mentés eltérés" : "Save Conflict Detected"}
                  </p>
                  <h2 className="text-xl font-bold text-white">
                    {isHu
                      ? "Eltérés a helyi és a Save Vault mentés között"
                      : "Local & Save Vault Saves Differ"}
                  </h2>
                </div>
              </div>
              <button
                onClick={() => {
                  ps5Audio.playBack();
                  setProfileVaultConflicts([]);
                }}
                className="w-9 h-9 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 text-white flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="flex-1 overflow-y-auto p-6 space-y-3">
              <p className="text-xs text-white/65 leading-relaxed">
                {isHu
                  ? "A Save Vault és a helyi profil adattár eltérő mentést tartalmaz az alábbi játékokhoz. Válaszd ki, melyiket szeretnéd megtartani:"
                  : "Your Save Vault and local profile pool have different saves for these games. Choose which version to keep:"}
              </p>

              {profileVaultConflicts.map((c, idx) => {
                const isVaultNewer = c.state === "vault_newer";
                const busy = busyGameId === c.gameId;
                return (
                  <div
                    key={c.gameId}
                    className="rounded-2xl bg-white/[0.05] border border-white/12 p-4 space-y-3"
                  >
                    <div className="flex items-center justify-between gap-2 flex-wrap">
                      <span className="font-bold text-white text-sm">{c.gameTitle}</span>
                      <span
                        className={`px-2.5 py-0.5 rounded-full text-[11px] font-bold border ${
                          isVaultNewer
                            ? "bg-sky-500/20 border-sky-400/40 text-sky-200"
                            : "bg-emerald-500/20 border-emerald-400/40 text-emerald-200"
                        }`}
                      >
                        {isVaultNewer
                          ? isHu
                            ? "☁ Save Vault frissebb"
                            : "☁ Vault is Newer"
                          : isHu
                            ? "💾 Helyi mentés frissebb"
                            : "💾 Local is Newer"}
                      </span>
                    </div>
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 text-[11px] text-white/55">
                      <div>
                        💾 {isHu ? "Helyi:" : "Local:"}{" "}
                        {c.localUpdatedAt ? new Date(c.localUpdatedAt).toLocaleString() : "—"}
                      </div>
                      <div>
                        ☁ Vault:{" "}
                        {c.vaultUpdatedAt ? new Date(c.vaultUpdatedAt).toLocaleString() : "—"}
                      </div>
                    </div>
                    <div className="flex items-center gap-2.5">
                      <button
                        data-default-focus={idx === 0 && isVaultNewer ? "true" : undefined}
                        disabled={busy}
                        onClick={() => void resolveConflict(c.gameId, c.gameTitle, "vault")}
                        className="flex-1 py-2.5 px-3 rounded-xl bg-sky-500/22 hover:bg-sky-400 text-sky-100 hover:text-slate-950 border border-sky-400/40 text-xs font-bold flex items-center justify-center gap-2 transition cursor-pointer disabled:opacity-50"
                      >
                        <CloudDownload className="w-4 h-4 shrink-0" />
                        <span>{isHu ? "Vault letöltése" : "Use Vault Save"}</span>
                      </button>
                      <button
                        data-default-focus={idx === 0 && !isVaultNewer ? "true" : undefined}
                        disabled={busy}
                        onClick={() => void resolveConflict(c.gameId, c.gameTitle, "local")}
                        className="flex-1 py-2.5 px-3 rounded-xl bg-emerald-500/20 hover:bg-emerald-400 text-emerald-100 hover:text-slate-950 border border-emerald-400/40 text-xs font-bold flex items-center justify-center gap-2 transition cursor-pointer disabled:opacity-50"
                      >
                        <CloudUpload className="w-4 h-4 shrink-0" />
                        <span>{isHu ? "Helyi feltöltése" : "Upload Local Save"}</span>
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>

            <div className="px-6 py-3 border-t border-white/10 bg-black/30 flex items-center justify-between text-xs text-white/60">
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="cross" />
                <span>{isHu ? "Kiválasztás" : "Select"}</span>
              </span>
              <span className="flex items-center gap-1.5">
                <PSButtonGlyph button="circle" />
                <span>{isHu ? "Később" : "Later"}</span>
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
