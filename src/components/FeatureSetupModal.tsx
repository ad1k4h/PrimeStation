import React, { useCallback, useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Camera,
  Check,
  Film,
  Monitor,
  Power,
  ShieldAlert,
  Sparkles,
  Trophy,
  Tv,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { useConsoleInput } from "../input/controllerEngine";
import { usePrimeStore } from "../store/usePrimeStore";
import { PSButtonGlyph } from "./PS5Icons";

export const CURRENT_FEATURE_SETUP_VERSION = 2;

/**
 * Post-Install & Post-Patch Interactive Feature Choice Prompt.
 * Appears ONCE automatically after first install (right after onboarding) or after updating
 * from an older build so the user explicitly chooses:
 *  - 4K Screenshots (default ON)
 *  - Instant Replay 30-60s NVENC/AMF (default OFF)
 *  - Local Trophies (default ON, with explicit non-guarantee disclaimer)
 *  - OLED Burn-in Protection (default OFF)
 *  - Discord Rich Presence (default ON)
 *  - True Console Boot Windows Shell Mode (default OFF)
 */
export const FeatureSetupModal: React.FC = () => {
  const initialized = usePrimeStore((s) => s.initialized);
  const bootComplete = usePrimeStore((s) => s.bootComplete);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const onboardingOpen = usePrimeStore((s) => s.onboardingOpen);
  const featureSetupOpen = usePrimeStore((s) => s.featureSetupOpen);
  const setFeatureSetupOpen = usePrimeStore((s) => s.setFeatureSetupOpen);
  const settings = usePrimeStore((s) => s.settings);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isHu = settings.language === "hu";

  const needsAutoPrompt =
    initialized &&
    bootComplete &&
    !runningGame &&
    !onboardingOpen &&
    Boolean(settings.onboardingCompleted) &&
    (settings.featureSetupVersion ?? 0) < CURRENT_FEATURE_SETUP_VERSION;

  const isOpen = featureSetupOpen || needsAutoPrompt;

  const [screenshotEnabled, setScreenshotEnabled] = useState(
    settings.capture?.screenshotEnabled ?? true,
  );
  const [instantReplayEnabled, setInstantReplayEnabled] = useState(
    settings.capture?.instantReplayEnabled ?? false,
  );
  const [replayDurationSecs, setReplayDurationSecs] = useState(
    settings.capture?.replayDurationSecs ?? 30,
  );
  const [trophiesEnabled, setTrophiesEnabled] = useState(
    settings.trophies?.enabled ?? true,
  );
  const [oledEnabled, setOledEnabled] = useState(
    settings.oledProtection?.enabled ?? false,
  );
  const [discordEnabled, setDiscordEnabled] = useState(
    settings.discordRpc?.enabled ?? true,
  );
  const [trueConsoleBoot, setTrueConsoleBoot] = useState(
    settings.trueConsoleBoot?.enabled ?? false,
  );
  const [focusIdx, setFocusIdx] = useState(0);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setScreenshotEnabled(settings.capture?.screenshotEnabled ?? true);
    setInstantReplayEnabled(settings.capture?.instantReplayEnabled ?? false);
    setReplayDurationSecs(settings.capture?.replayDurationSecs ?? 30);
    setTrophiesEnabled(settings.trophies?.enabled ?? true);
    setOledEnabled(settings.oledProtection?.enabled ?? false);
    setDiscordEnabled(settings.discordRpc?.enabled ?? true);
    setTrueConsoleBoot(settings.trueConsoleBoot?.enabled ?? false);
    setFocusIdx(0);
  }, [isOpen]); // eslint-disable-line react-hooks/exhaustive-deps

  const rows = [
    {
      id: "screenshot",
      icon: Camera,
      color: "text-sky-300 bg-sky-500/20 border-sky-400/35",
      title: isHu ? "4K Screenshot rögzítés (Alap: BE)" : "4K Screenshot Capture (Default: ON)",
      desc: isHu
        ? "Share / Create gomb rövid megnyomásával azonnali 4K képmentés becsúszó előnézettel és játékonkénti Médiatárral."
        : "Short-press Share / Create during gameplay for instant 4K PNG screenshots with slide-in preview and per-game Media Gallery.",
      note: null as string | null,
      checked: screenshotEnabled,
      toggle: () => setScreenshotEnabled((v) => !v),
    },
    {
      id: "replay",
      icon: Film,
      color: "text-fuchsia-300 bg-fuchsia-500/20 border-fuchsia-400/35",
      title: isHu
        ? `Instant Replay — Utolsó ${replayDurationSecs} mp (Alap: KI)`
        : `Instant Replay — Last ${replayDurationSecs}s (Default: OFF)`,
      desc: isHu
        ? "Share / Create hosszú nyomással visszamenti az utolsó 30–60 mp-et hardveres kódolással (NVENC / AMF, ~1% terhelés)."
        : "Hold Share / Create to save the last 30–60 seconds of gameplay with hardware encoding (NVENC / AMF, ~1% overhead).",
      note: isHu
        ? "Balra/Jobbra gombbal válthatsz 30 mp és 60 mp között."
        : "Press Left/Right on this row to switch between 30s and 60s.",
      checked: instantReplayEnabled,
      toggle: () => setInstantReplayEnabled((v) => !v),
    },
    {
      id: "trophies",
      icon: Trophy,
      color: "text-amber-300 bg-amber-500/20 border-amber-400/35",
      title: isHu
        ? "Helyi Trófea / Achievement rendszer (Alap: BE)"
        : "Local Trophy / Achievement System (Default: ON)",
      desc: isHu
        ? "Becsúszó Bronz / Ezüst / Arany / Platina trófea értesítések és haladásjelző a játékok oldalán."
        : "Slide-in Bronze / Silver / Gold / Platinum trophy notifications and progress tracking on each game page.",
      note: isHu
        ? "Megjegyzés: Nem garantált, hogy minden játéknál működik (a játék / emulátor achievement fájljaitól függ)."
        : "Note: Not guaranteed to work with every game (depends on the game or emulator writing standard achievement files).",
      checked: trophiesEnabled,
      toggle: () => setTrophiesEnabled((v) => !v),
    },
    {
      id: "oled",
      icon: Tv,
      color: "text-emerald-300 bg-emerald-500/20 border-emerald-400/35",
      title: isHu ? "OLED Burn-in védelem (Alap: KI)" : "OLED Burn-in Protection (Default: OFF)",
      desc: isHu
        ? "Ha 5 percig nincs bevitel a menüben, finoman elsötétíti a képet és mozgó sötét képernyőkímélőre vált (játék közben sosem aktiválódik)."
        : "Dims the screen and starts a shifting dark screensaver after 5 minutes idle in menus (never triggers during gameplay).",
      note: null,
      checked: oledEnabled,
      toggle: () => setOledEnabled((v) => !v),
    },
    {
      id: "discord",
      icon: Sparkles,
      color: "text-indigo-300 bg-indigo-500/20 border-indigo-400/35",
      title: isHu ? "Discord Rich Presence (Alap: BE)" : "Discord Rich Presence (Default: ON)",
      desc: isHu
        ? "Kiírja Discordon, hogy mivel játszol a PrimeStationből (élő FPS-sel együtt), külön bővítmény nélkül."
        : "Displays your active PrimeStation game and live FPS on your Discord profile natively over local IPC.",
      note: null,
      checked: discordEnabled,
      toggle: () => setDiscordEnabled((v) => !v),
    },
    {
      id: "console_boot",
      icon: Power,
      color: "text-rose-300 bg-rose-500/20 border-rose-400/35",
      title: isHu
        ? "True Console Boot — Windows Shell mód (Alap: KI)"
        : "True Console Boot — Windows Shell Mode (Default: OFF)",
      desc: isHu
        ? "Gépindításkor a Windows Asztal helyett közvetlenül a PrimeStation indul. A Kikapcsolás menüben bármikor elindítható a Windows Asztal."
        : "Boots directly into PrimeStation instead of Windows Explorer. You can launch Windows Desktop anytime from the Power menu.",
      note: isHu
        ? "Biztonságos, felhasználószintű beállítás (bármikor kikapcsolható a Beállításokban)."
        : "Safe per-user registry setting (reversible anytime in Settings).",
      checked: trueConsoleBoot,
      toggle: () => setTrueConsoleBoot((v) => !v),
    },
  ];

  const saveIdx = rows.length;

  const handleSave = useCallback(async () => {
    if (saving) return;
    setSaving(true);
    ps5Audio.playSelect();
    try {
      await updateSettings({
        featureSetupVersion: CURRENT_FEATURE_SETUP_VERSION,
        capture: {
          ...(settings.capture ?? {
            screenshotEnabled: true,
            instantReplayEnabled: false,
            replayDurationSecs: 30,
            replayQuality: "1080p60",
            replayEncoder: "auto",
            mediaDir: "",
          }),
          screenshotEnabled,
          instantReplayEnabled,
          replayDurationSecs,
        },
        trophies: {
          ...(settings.trophies ?? { enabled: true, soundEnabled: true, showToast: true }),
          enabled: trophiesEnabled,
        },
        oledProtection: {
          ...(settings.oledProtection ?? {
            enabled: false,
            idleMinutes: 5,
            mode: "screensaver",
            dimOpacity: 84,
            pixelShift: true,
          }),
          enabled: oledEnabled,
        },
        discordRpc: {
          ...(settings.discordRpc ?? {
            enabled: true,
            showFps: true,
            showMenuStatus: true,
            clientId: "1326598014764912721",
          }),
          enabled: discordEnabled,
        },
        trueConsoleBoot: {
          ...(settings.trueConsoleBoot ?? {
            enabled: false,
            autoLaunchExplorerOnExit: true,
          }),
          enabled: trueConsoleBoot,
        },
      });
      setFeatureSetupOpen(false);
      pushToast({
        title: isHu ? "Új funkciók elmentve" : "Feature Preferences Saved",
        subtitle: isHu
          ? "Bármikor módosíthatod a Beállítások menüben."
          : "You can change any of these anytime in Settings.",
        kind: "success",
      });
    } finally {
      setSaving(false);
    }
  }, [
    saving,
    updateSettings,
    settings,
    screenshotEnabled,
    instantReplayEnabled,
    replayDurationSecs,
    trophiesEnabled,
    oledEnabled,
    discordEnabled,
    trueConsoleBoot,
    setFeatureSetupOpen,
    pushToast,
    isHu,
  ]);

  useConsoleInput(
    104,
    isOpen,
    useCallback(
      (action) => {
        const totalItems = rows.length + 1;
        if (action === "up") {
          ps5Audio.playMove();
          setFocusIdx((i) => (i - 1 + totalItems) % totalItems);
          return true;
        }
        if (action === "down") {
          ps5Audio.playMove();
          setFocusIdx((i) => (i + 1) % totalItems);
          return true;
        }
        if ((action === "left" || action === "right") && focusIdx === 1) {
          ps5Audio.playMove();
          setReplayDurationSecs((d) => (d === 30 ? 60 : 30));
          return true;
        }
        if (action === "cross") {
          if (focusIdx === saveIdx) {
            void handleSave();
          } else {
            ps5Audio.playSelect();
            rows[focusIdx]?.toggle();
          }
          return true;
        }
        if (action === "circle") {
          void handleSave();
          return true;
        }
        return true;
      },
      [rows, focusIdx, saveIdx, handleSave],
    ),
  );

  return (
    <AnimatePresence>
      {isOpen && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[155] bg-black/82 backdrop-blur-2xl flex items-center justify-center p-4 sm:p-6"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.95, y: 18 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 12 }}
            transition={{ type: "spring", stiffness: 320, damping: 28 }}
            className="w-full max-w-3xl max-h-[92vh] flex flex-col rounded-[2rem] border border-white/18 bg-[#070f21]/95 shadow-[0_32px_100px_rgba(0,0,0,0.9)] p-6 sm:p-8 gap-5"
          >
            <div className="flex items-start gap-3.5">
              <div className="w-12 h-12 rounded-2xl bg-sky-500/20 border border-sky-400/40 flex items-center justify-center text-sky-300 shrink-0">
                <Monitor className="w-6 h-6" />
              </div>
              <div>
                <p className="text-xs uppercase tracking-[0.22em] text-sky-300 font-bold">
                  {isHu ? "PrimeStation • Új Konzol Funkciók" : "PrimeStation • New Console Features"}
                </p>
                <h2 className="text-xl sm:text-2xl font-bold text-white mt-0.5">
                  {isHu
                    ? "Válaszd ki, mely funkciókat szeretnéd bekapcsolni"
                    : "Choose which new features you want enabled"}
                </h2>
                <p className="text-xs text-white/60 mt-1">
                  {isHu
                    ? "Minden opció később bármikor átállítható a Beállításokban."
                    : "Every option can be changed anytime later in Settings."}
                </p>
              </div>
            </div>

            <div className="flex-1 min-h-0 overflow-y-auto no-scrollbar -mx-2 px-2 py-1 space-y-2.5">
              {rows.map((r, idx) => {
                const Icon = r.icon;
                const focused = focusIdx === idx;
                return (
                  <button
                    key={r.id}
                    onMouseEnter={() => setFocusIdx(idx)}
                    onClick={() => {
                      ps5Audio.playSelect();
                      r.toggle();
                    }}
                    className={`w-full text-left rounded-2xl p-4 border flex items-start gap-3.5 transition cursor-pointer ${
                      focused
                        ? "bg-white text-slate-950 border-white ps5-focus-ring"
                        : "bg-white/[0.045] text-white border-white/10 hover:bg-white/[0.09]"
                    }`}
                  >
                    <div
                      className={`w-10 h-10 rounded-xl border flex items-center justify-center shrink-0 mt-0.5 ${
                        focused ? "bg-slate-900 text-sky-300 border-slate-800" : r.color
                      }`}
                    >
                      <Icon className="w-5 h-5" />
                    </div>
                    <div className="flex-1 min-w-0">
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-bold text-sm">{r.title}</span>
                        <span
                          className={`px-3 py-1 rounded-full text-[11px] font-extrabold uppercase tracking-wider shrink-0 ${
                            r.checked
                              ? "bg-emerald-500 text-white"
                              : focused
                                ? "bg-slate-200 text-slate-700"
                                : "bg-white/12 text-white/60"
                          }`}
                        >
                          {r.checked ? (isHu ? "BE" : "ON") : isHu ? "KI" : "OFF"}
                        </span>
                      </div>
                      <p
                        className={`text-xs mt-1 leading-relaxed ${
                          focused ? "text-slate-700" : "text-white/65"
                        }`}
                      >
                        {r.desc}
                      </p>
                      {r.note && (
                        <p
                          className={`text-[11px] mt-1.5 flex items-center gap-1.5 font-medium ${
                            focused ? "text-amber-700" : "text-amber-300/90"
                          }`}
                        >
                          <ShieldAlert className="w-3.5 h-3.5 shrink-0" />
                          <span>{r.note}</span>
                        </p>
                      )}
                    </div>
                  </button>
                );
              })}
            </div>

            <div className="flex items-center justify-between gap-4 pt-2 border-t border-white/10 flex-wrap">
              <div className="flex items-center gap-4 text-[11px] text-white/60">
                <span className="inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="dpad" size="sm" />
                  <span>{isHu ? "Navigálás" : "Navigate"}</span>
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="cross" size="sm" />
                  <span>{isHu ? "Ki / Be" : "Toggle"}</span>
                </span>
              </div>
              <button
                disabled={saving}
                onMouseEnter={() => setFocusIdx(saveIdx)}
                onClick={() => void handleSave()}
                className={`h-11 px-7 rounded-full font-extrabold text-sm flex items-center gap-2 transition cursor-pointer ${
                  focusIdx === saveIdx
                    ? "bg-sky-400 text-slate-950 ps5-focus-ring scale-105"
                    : "bg-white text-slate-950 hover:bg-sky-200"
                }`}
              >
                <Check className="w-4 h-4" />
                <span>
                  {saving
                    ? isHu
                      ? "Mentés..."
                      : "Saving..."
                    : isHu
                      ? "Mentés és folytatás"
                      : "Save & Continue"}
                </span>
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
