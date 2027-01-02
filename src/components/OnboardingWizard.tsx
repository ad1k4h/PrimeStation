import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Activity,
  Check,
  ChevronLeft,
  ChevronRight,
  Gamepad2,
  Globe,
  HardDrive,
  Layers,
  Monitor,
  MousePointer2,
  Palette,
  RefreshCw,
  Rocket,
  Scale,
  ShieldCheck,
  SkipForward,
  Sliders,
  Sparkles,
  User,
  Vibrate,
  Volume2,
  X,
} from "lucide-react";
import dualsenseImg from "../assets/controllers/dualsense.webp";
import dualshock4Img from "../assets/controllers/dualshock4.webp";
import xboxImg from "../assets/controllers/xbox.webp";
import { ps5Audio } from "../audio/ps5Audio";
import {
  controllerBus,
  formatHoldSeconds,
  formatMouseModeCombo,
  useConsoleInput,
} from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusFirstIn,
  getCurrentSpatialFocus,
  moveSpatialFocus as spatialMove,
  resetSpatialMemory,
} from "../input/spatialNav";
import { EULA_CONTENT } from "../data/eula";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { PSButtonGlyph, PrimeLogo } from "./PS5Icons";

const TOTAL_STEPS = 7;
const DISCORD_URL = "https://discord.gg/g3F4bQ6pRJ";

const AVATAR_COLORS = [
  "#0070d1",
  "#38bdf8",
  "#7c3aed",
  "#ec4899",
  "#10b981",
  "#f59e0b",
];

const WIZARD_THEMES: {
  id: string;
  nameEn: string;
  nameHu: string;
  accent: string;
  gradient: string;
}[] = [
  {
    id: "live_ps5_silk",
    nameEn: "Liquid Silk 4K",
    nameHu: "Folyékony Selyem 4K",
    accent: "#38bdf8",
    gradient: "linear-gradient(135deg, #0ea5e9 0%, #1d4ed8 55%, #020617 100%)",
  },
  {
    id: "live_sakura_pink",
    nameEn: "Sakura Pink Flow",
    nameHu: "Sakura Pink Szirom",
    accent: "#f472b6",
    gradient: "linear-gradient(135deg, #f472b6 0%, #a21caf 55%, #1e0a24 100%)",
  },
  {
    id: "live_cyber_rain",
    nameEn: "Cyberpunk Neon",
    nameHu: "Cyberpunk Neon",
    accent: "#ec4899",
    gradient: "linear-gradient(135deg, #ec4899 0%, #31105f 55%, #06b6d4 100%)",
  },
  {
    id: "live_aurora_4k",
    nameEn: "Northern Aurora 4K",
    nameHu: "Északi Fény 4K",
    accent: "#10b981",
    gradient: "linear-gradient(135deg, #10b981 0%, #0e7490 55%, #1e1b4b 100%)",
  },
  {
    id: "live_esports_rgb",
    nameEn: "Esports RGB Matrix",
    nameHu: "Esport RGB Mátrix",
    accent: "#22d3ee",
    gradient: "linear-gradient(135deg, #22d3ee 0%, #7c3aed 55%, #84cc16 100%)",
  },
  {
    id: "live_cosmic_warp",
    nameEn: "Cosmic Warp 4K",
    nameHu: "Kozmikus Warp 4K",
    accent: "#818cf8",
    gradient: "linear-gradient(135deg, #312e81 0%, #0f172a 55%, #38bdf8 100%)",
  },
];

const RIBBON_STYLES: {
  id: "ps5_bounce" | "elastic_pop" | "float_levitate" | "classic_smooth";
  nameEn: string;
  nameHu: string;
  descEn: string;
  descHu: string;
}[] = [
  {
    id: "ps5_bounce",
    nameEn: "Prime Spring Bounce",
    nameHu: "Prime Rugós Pattanás",
    descEn: "Crisp single-tile spring pop & halo glow",
    descHu: "Pattogós, egycsempés rugós kiemelés",
  },
  {
    id: "elastic_pop",
    nameEn: "Lively Spring Pop",
    nameHu: "Élénk Rugós Ugrás",
    descEn: "Higher energy overshoot when browsing fast",
    descHu: "Dinamikusabb ugrás gyors lapozáskor",
  },
  {
    id: "float_levitate",
    nameEn: "Floating Focus",
    nameHu: "Lebegő Fókusz",
    descEn: "Smooth subtle elevation with soft depth",
    descHu: "Finom, puha kiemelkedés",
  },
  {
    id: "classic_smooth",
    nameEn: "Classic Smooth",
    nameHu: "Klasszikus Sima",
    descEn: "Calm, minimal linear glide",
    descHu: "Letisztult, visszafogott áttűnés",
  },
];

type ControllerShowcaseId = "dualsense" | "dualshock4" | "xbox";

const CONTROLLER_SHOWCASES: {
  id: ControllerShowcaseId;
  name: string;
  image: string;
  glow: string;
  badgeEn: string;
  badgeHu: string;
  featuresEn: string[];
  featuresHu: string[];
}[] = [
  {
    id: "dualsense",
    name: "DualSense Wireless",
    image: dualsenseImg,
    glow: "rgba(56, 189, 248, 0.42)",
    badgeEn: "USB-C & Bluetooth HID",
    badgeHu: "USB-C és Bluetooth HID",
    featuresEn: [
      "Live battery % + charger alert",
      "Built-in speaker volume (default 50%) + chime",
      "Dynamic lightbar color sync & haptics",
    ],
    featuresHu: [
      "Élő akku % + töltőcsatlakoztatás értesítés",
      "Beépített hangszóró hangerő (alap: 50%) + teszthang",
      "Dinamikus LED fénycsík szinkron és rezgés",
    ],
  },
  {
    id: "dualshock4",
    name: "DUALSHOCK 4 Wireless",
    image: dualshock4Img,
    glow: "rgba(99, 102, 241, 0.42)",
    badgeEn: "USB & Bluetooth HID",
    badgeHu: "USB és Bluetooth HID",
    featuresEn: [
      "Accurate Bluetooth & USB battery telemetry",
      "Speaker volume & rumble control",
      "Player 1 / Player 2 custom LED colors",
    ],
    featuresHu: [
      "Pontos Bluetooth és USB akku-telemetria",
      "Hangszóró hangerő és rezgés vezérlés",
      "P1 / P2 egyedi fénycsík színek",
    ],
  },
  {
    id: "xbox",
    name: "Xbox Wireless Controller",
    image: xboxImg,
    glow: "rgba(16, 185, 129, 0.40)",
    badgeEn: "Wireless Adapter, BT & USB",
    badgeHu: "Wireless Adapter, BT és USB",
    featuresEn: [
      "Instant adaptive A / B / X / Y button glyphs",
      "Microsoft Wireless Adapter battery reporting",
      "On-demand per-game controller translation",
    ],
    featuresHu: [
      "Azonnali A / B / X / Y gombikonok",
      "Microsoft Wireless Adapter akku-kiolvasás",
      "Játékonkénti intelligens bemenet-fordítás",
    ],
  },
];

type LiveTestKey = "dpad" | "cross" | "circle" | "square" | "triangle" | "bumpers";

export const OnboardingWizard: React.FC = () => {
  const initialized = usePrimeStore((s) => s.initialized);
  const bootComplete = usePrimeStore((s) => s.bootComplete);
  const settings = usePrimeStore((s) => s.settings);
  const runningGame = usePrimeStore((s) => s.runningGame);
  const onboardingOpen = usePrimeStore((s) => s.onboardingOpen);
  const setOnboardingOpen = usePrimeStore((s) => s.setOnboardingOpen);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const controller = usePrimeStore((s) => s.controller);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const games = usePrimeStore((s) => s.games);
  const isScanning = usePrimeStore((s) => s.isScanning);
  const scanLibrary = usePrimeStore((s) => s.scanLibrary);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const openFileBrowser = usePrimeStore((s) => s.openFileBrowser);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);
  const pushToast = usePrimeStore((s) => s.pushToast);

  const isAutoFirstRun =
    initialized &&
    bootComplete &&
    (!settings.eulaAccepted || !settings.onboardingCompleted) &&
    !runningGame;
  const isOpen = onboardingOpen || isAutoFirstRun;
  const eulaRequired = !settings.eulaAccepted;

  const isHu = settings.language === "hu";
  const [step, setStep] = useState(0);
  const eulaScrollRef = useRef<HTMLDivElement | null>(null);
  const [showcaseId, setShowcaseId] = useState<ControllerShowcaseId>("dualsense");
  const [testedKeys, setTestedKeys] = useState<Record<LiveTestKey, boolean>>({
    dpad: false,
    cross: false,
    circle: false,
    square: false,
    triangle: false,
    bumpers: false,
  });
  const [lastPressedKey, setLastPressedKey] = useState<LiveTestKey | null>(null);
  const [scanTriggered, setScanTriggered] = useState(false);

  const containerRef = useRef<HTMLDivElement | null>(null);

  // Reset wizard cleanly whenever it opens
  useEffect(() => {
    if (isOpen) {
      setStep(0);
      setScanTriggered(false);
    }
  }, [isOpen]);

  // Continuous Right-Stick (ry) smooth scrolling for the EULA legal box on Step 0!
  useEffect(() => {
    if (!isOpen || step !== 0) return;
    return controllerBus.subscribeSticks((st) => {
      const box = eulaScrollRef.current;
      if (box && Math.abs(st.ry) > 0.28 && Math.abs(st.ry) > Math.abs(st.rx) * 1.1) {
        box.scrollTop += st.ry * 20;
      }
    });
  }, [isOpen, step]);

  // Auto-select connected controller model in Step 3 showcase
  useEffect(() => {
    if (!controller.connected) return;
    if (controller.controllerType === "xbox") {
      setShowcaseId("xbox");
    } else if (controller.controllerType === "dualshock4") {
      setShowcaseId("dualshock4");
    } else if (
      controller.controllerType === "dualsense" ||
      controller.controllerType === "dualsense_edge"
    ) {
      setShowcaseId("dualsense");
    }
  }, [controller.connected, controller.controllerType]);

  // Apply unmistakable console `.ps5-ctrl-focus` ring whenever the wizard opens or changes step
  // (runs immediately AND after Framer Motion's `mode="wait"` swap completes!)
  useEffect(() => {
    if (!isOpen) {
      clearSpatialFocus(containerRef.current);
      return;
    }
    resetSpatialMemory(containerRef.current);
    const t1 = window.setTimeout(() => {
      focusFirstIn(containerRef.current, false);
    }, 60);
    const t2 = window.setTimeout(() => {
      if (!getCurrentSpatialFocus(containerRef.current)) {
        focusFirstIn(containerRef.current, false);
      }
    }, 280);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
    };
  }, [isOpen, step]);

  const finishWizard = useCallback(
    async (skipped: boolean) => {
      if (!settings.eulaAccepted) {
        ps5Audio.playError();
        pushToast({
          title: isHu ? "EULA elfogadása szükséges" : "EULA Acceptance Required",
          subtitle: isHu
            ? "A folytatáshoz előbb fogadd el a licencszerződést."
            : "Please accept the License Agreement before continuing.",
          kind: "warning",
        });
        setStep(0);
        return;
      }
      ps5Audio.playSelect();
      setOnboardingOpen(false);
      await updateSettings({ onboardingCompleted: true });
      pushToast({
        title: skipped
          ? isHu
            ? "Üdvözlő varázsló kihagyva"
            : "Setup Wizard Skipped"
          : isHu
            ? "Üdv a PrimeStationben!"
            : "Welcome to PrimeStation!",
        subtitle: isHu
          ? "Bármikor újraindítható: Beállítások → Általános."
          : "You can replay it anytime under Settings → General.",
        kind: "success",
      });
    },
    [isHu, pushToast, setOnboardingOpen, settings.eulaAccepted, updateSettings],
  );

  const acceptEulaAndProceed = useCallback(async () => {
    ps5Audio.playSelect();
    await updateSettings({ eulaAccepted: true });
    if (settings.onboardingCompleted && !onboardingOpen) {
      setOnboardingOpen(false);
      return;
    }
    setStep(1);
  }, [onboardingOpen, setOnboardingOpen, settings.onboardingCompleted, updateSettings]);

  const declineEulaAndExit = useCallback(async () => {
    ps5Audio.playBack();
    if (settings.eulaAccepted) {
      setOnboardingOpen(false);
      return;
    }
    if (isTauriRuntime()) {
      await api.exitApp();
    }
  }, [setOnboardingOpen, settings.eulaAccepted]);

  const goNext = useCallback(() => {
    if (step === 0 && !settings.eulaAccepted) {
      void acceptEulaAndProceed();
      return;
    }
    ps5Audio.playSelect();
    if (step >= TOTAL_STEPS - 1) {
      void finishWizard(false);
    } else {
      setStep((s) => Math.min(TOTAL_STEPS - 1, s + 1));
    }
  }, [step, settings.eulaAccepted, acceptEulaAndProceed, finishWizard]);

  const goPrev = useCallback(() => {
    if (step <= 0) return;
    ps5Audio.playBack();
    setStep((s) => Math.max(0, s - 1));
  }, [step]);

  const markTested = useCallback((k: LiveTestKey) => {
    setTestedKeys((prev) => (prev[k] ? prev : { ...prev, [k]: true }));
    setLastPressedKey(k);
    window.setTimeout(() => {
      setLastPressedKey((cur) => (cur === k ? null : cur));
    }, 550);
  }, []);

  const handleSpeakerVolume = useCallback(
    (vol: number) => {
      const clamped = Math.max(0, Math.min(100, Math.round(vol)));
      void updateSettings({
        dualsense: { ...settings.dualsense, speakerVolume: clamped },
      });
      // Always give crisp audible test feedback (USB DualSense also rings on the physical controller speaker!)
      if (controller.connectionType !== "usb" || !isTauriRuntime()) {
        ps5Audio.playSpeakerTestChime(clamped / 100);
      }
      if (isTauriRuntime()) {
        void api.setControllerSpeakerVolume(clamped, true);
      }
    },
    [controller.connectionType, settings.dualsense, updateSettings],
  );

  const handleTestRumble = useCallback(() => {
    ps5Audio.playSelect();
    if (isTauriRuntime()) {
      void api.triggerDualSenseHaptic(180, 120, 260);
    }
  }, []);

  // Full 100% console controller input handler using PrimeStation's spatialNav engine!
  // Priority 108 sits above every screen/modal (HomeScreen=10, Settings=10, ControlCenter=60, UpdateModal=95,
  // HardwareModal=96, GameError=98) and automatically yields when VirtualKeyboard or FileBrowser opens!
  useConsoleInput(
    108,
    isOpen && !virtualKeyboard && !fileBrowser,
    useCallback(
      (action) => {
        const root = containerRef.current;
        if (action === "left" || action === "right" || action === "up" || action === "down") {
          if (step === 3) markTested("dpad");
          if (step === 0 && (action === "up" || action === "down") && eulaScrollRef.current) {
            const box = eulaScrollRef.current;
            const atBottom = box.scrollTop + box.clientHeight >= box.scrollHeight - 8;
            const atTop = box.scrollTop <= 4;
            if (action === "down" && !atBottom) {
              ps5Audio.playMove();
              box.scrollBy({ top: 120, behavior: "smooth" });
              return true;
            }
            if (action === "up" && !atTop) {
              ps5Audio.playMove();
              box.scrollBy({ top: -120, behavior: "smooth" });
              return true;
            }
          }
          if (root) {
            const moved = spatialMove(root, action);
            if (!moved && !getCurrentSpatialFocus(root)) {
              focusFirstIn(root, false);
            }
          }
          return true;
        }
        if (action === "cross") {
          if (step === 3) markTested("cross");
          if (root) {
            if (!getCurrentSpatialFocus(root)) {
              focusFirstIn(root, false);
            }
            const ok = activateSpatialFocus(root);
            if (!ok) goNext();
          } else {
            goNext();
          }
          return true;
        }
        if (action === "square") {
          if (step === 3) {
            markTested("square");
            handleSpeakerVolume(settings.dualsense.speakerVolume ?? 50);
          } else {
            ps5Audio.playSelect();
          }
          return true;
        }
        if (action === "triangle") {
          if (step === 3) {
            markTested("triangle");
            handleTestRumble();
          } else {
            ps5Audio.playSelect();
          }
          return true;
        }
        if (action === "l1") {
          if (step === 3) markTested("bumpers");
          if (step === 0 && eulaScrollRef.current) {
            eulaScrollRef.current.scrollBy({ top: -200, behavior: "smooth" });
            return true;
          }
          goPrev();
          return true;
        }
        if (action === "r1") {
          if (step === 3) markTested("bumpers");
          if (step === 0 && eulaScrollRef.current) {
            eulaScrollRef.current.scrollBy({ top: 200, behavior: "smooth" });
            return true;
          }
          goNext();
          return true;
        }
        if (action === "circle") {
          if (step === 3 && !testedKeys.circle) {
            markTested("circle");
            ps5Audio.playMove();
            return true;
          }
          if (step > 0) {
            goPrev();
          } else if (!eulaRequired) {
            void finishWizard(true);
          }
          return true;
        }
        if (action === "options") {
          if (!eulaRequired) {
            void finishWizard(true);
          }
          return true;
        }
        return true;
      },
      [
        step,
        testedKeys.circle,
        settings.dualsense.speakerVolume,
        markTested,
        goNext,
        goPrev,
        handleSpeakerVolume,
        handleTestRumble,
        finishWizard,
      ],
    ),
  );

  const activeShowcase = useMemo(
    () => CONTROLLER_SHOWCASES.find((c) => c.id === showcaseId) ?? CONTROLLER_SHOWCASES[0],
    [showcaseId],
  );

  const mouseComboLabel = formatMouseModeCombo(
    settings.dualsense.mouseModeCombo,
    settings.language,
    inputGlyphs,
  );
  const mouseHoldLabel = formatHoldSeconds(
    settings.dualsense.mouseModeHoldSeconds,
    settings.language,
  );

  const stepMeta = useMemo(
    () => [
      { icon: Scale, en: "EULA", hu: "Licenc" },
      { icon: Globe, en: "Welcome", hu: "Üdvözöljük" },
      { icon: User, en: "Profile & TV", hu: "Profil és TV" },
      { icon: Gamepad2, en: "Controllers", hu: "Kontrollerek" },
      { icon: Layers, en: "Shortcuts", hu: "Gyorsgombok" },
      { icon: Palette, en: "Style", hu: "Stílus" },
      { icon: Rocket, en: "Games", hu: "Játékok" },
    ],
    [],
  );
  const eulaDoc = EULA_CONTENT[isHu ? "hu" : "en"];

  const speakerVol = settings.dualsense.speakerVolume ?? 50;
  const testedCount = Object.values(testedKeys).filter(Boolean).length;

  return (
    <AnimatePresence>
      {isOpen && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.25 }}
          className="fixed inset-0 z-[155] flex items-center justify-center p-4 sm:p-6 lg:p-8 bg-[#030712]/80 backdrop-blur-2xl"
        >
          {/* Ambient radial halo behind the wizard shell */}
          <div
            className="pointer-events-none absolute inset-0 opacity-60"
            style={{
              background: `radial-gradient(circle at 50% 18%, ${settings.appearance.accentColor || "#0070d1"}38 0%, transparent 58%)`,
            }}
          />

          <motion.div
            ref={containerRef}
            initial={{ opacity: 0, scale: 0.96, y: 14 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.97, y: 10 }}
            transition={{ type: "spring", stiffness: 320, damping: 30 }}
            className="relative w-full max-w-5xl max-h-[92vh] flex flex-col rounded-[2rem] border border-white/15 bg-[#070d1c]/90 shadow-[0_32px_100px_rgba(0,0,0,0.85)] overflow-hidden"
          >
            {/* Header Bar: Brand, Step Indicator Pills, Always-Available Skip Button */}
            <div className="shrink-0 px-6 sm:px-8 py-4 border-b border-white/10 bg-white/[0.025] flex items-center justify-between gap-4">
              <div className="flex items-center gap-3 min-w-0">
                <div className="w-10 h-10 rounded-2xl bg-sky-500/15 border border-sky-400/35 flex items-center justify-center shrink-0">
                  <PrimeLogo className="w-6 h-6" />
                </div>
                <div className="min-w-0">
                  <p className="text-sm font-bold tracking-tight text-white truncate">
                    PrimeStation{" "}
                    <span className="text-sky-300 font-semibold">
                      {isHu ? "Első Lépések" : "First-Run Setup"}
                    </span>
                  </p>
                  <p className="text-[11px] text-white/55 truncate">
                    {isHu
                      ? `${step + 1} / ${TOTAL_STEPS} lépés • Kontrollerrel teljes mértékben vezérelhető`
                      : `Step ${step + 1} of ${TOTAL_STEPS} • 100% Controller-Driven`}
                  </p>
                </div>
              </div>

              {/* Progress Pills */}
              <div className="hidden md:flex items-center gap-1.5">
                {stepMeta.map((m, i) => {
                  const Icon = m.icon;
                  const active = i === step;
                  const done = i < step;
                  return (
                    <div
                      key={m.en}
                      className={`flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[11px] font-semibold transition-all ${
                        active
                          ? "bg-white text-slate-950 shadow-md"
                          : done
                            ? "bg-emerald-500/20 text-emerald-200 border border-emerald-400/35"
                            : "bg-white/[0.06] text-white/45 border border-white/10"
                      }`}
                    >
                      {done ? <Check className="w-3 h-3" /> : <Icon className="w-3 h-3" />}
                      <span className="hidden lg:inline">{isHu ? m.hu : m.en}</span>
                    </div>
                  );
                })}
              </div>

              {!eulaRequired && (
                <button
                  data-wizard-focus="1"
                  onClick={() => void finishWizard(true)}
                  className="shrink-0 h-9 px-4 rounded-full bg-white/[0.08] hover:bg-white/20 focus:bg-white focus:text-slate-950 focus:ring-2 focus:ring-sky-300 border border-white/15 text-xs font-semibold text-white/85 flex items-center gap-1.5 cursor-pointer transition outline-none"
                >
                  <SkipForward className="w-3.5 h-3.5" />
                  <span>{isHu ? "Kihagyás" : "Skip"}</span>
                </button>
              )}
            </div>

            {/* Interactive Step Content */}
            <div className="flex-1 overflow-y-auto px-6 sm:px-8 py-6">
              <AnimatePresence mode="wait">
                {/* STEP 0: Mandatory EULA & Open-Source Legal Disclaimer */}
                {step === 0 && (
                  <motion.div
                    key="wiz-eula"
                    initial={{ opacity: 0, x: 24 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -24 }}
                    transition={{ duration: 0.22 }}
                    className="space-y-4"
                  >
                    <div className="flex items-start justify-between gap-4 flex-wrap">
                      <div className="space-y-1.5 max-w-2xl">
                        <div className="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-amber-500/15 border border-amber-400/35 text-amber-200 text-xs font-semibold">
                          <ShieldCheck className="w-3.5 h-3.5" />
                          <span>{eulaDoc.licenseBadge}</span>
                        </div>
                        <h2 className="text-2xl sm:text-3xl font-extrabold tracking-tight text-white">
                          {eulaDoc.title}
                        </h2>
                        <p className="text-xs sm:text-sm text-white/65 leading-relaxed">
                          {eulaDoc.subtitle}
                        </p>
                      </div>

                      <div className="flex items-center gap-1.5 bg-white/[0.06] p-1 rounded-full border border-white/12">
                        {(["hu", "en"] as const).map((code) => (
                          <button
                            key={code}
                            data-wizard-focus="1"
                            onClick={() => {
                              ps5Audio.playSelect();
                              void updateSettings({ language: code });
                            }}
                            className={`px-3.5 py-1.5 rounded-full text-xs font-bold cursor-pointer transition outline-none ${
                              settings.language === code
                                ? "bg-white text-slate-950"
                                : "text-white/75 hover:text-white"
                            }`}
                          >
                            {code === "hu" ? "🇭🇺 Magyar" : "🇬🇧 English"}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div
                      ref={eulaScrollRef}
                      className="max-h-[42vh] overflow-y-auto rounded-2xl bg-black/45 border border-white/12 p-5 space-y-4 text-xs sm:text-sm text-white/80 leading-relaxed shadow-inner"
                    >
                      {eulaDoc.sections.map((sec) => (
                        <div key={sec.title} className="space-y-1">
                          <h3 className="text-sm font-bold text-sky-300">{sec.title}</h3>
                          <p className="text-white/75">{sec.body}</p>
                        </div>
                      ))}
                    </div>

                    <div className="flex items-center justify-between gap-3 flex-wrap text-[11px] text-white/50">
                      <span>{eulaDoc.version}</span>
                      <span>{eulaDoc.scrollHint}</span>
                    </div>
                  </motion.div>
                )}

                {/* STEP 1: Welcome & Language */}
                {step === 1 && (
                  <motion.div
                    key="wiz-0"
                    initial={{ opacity: 0, x: 24 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -24 }}
                    transition={{ duration: 0.22 }}
                    className="space-y-6"
                  >
                    <div className="text-center max-w-2xl mx-auto space-y-3 pt-2">
                      <div className="inline-flex items-center gap-2 px-3.5 py-1 rounded-full bg-sky-500/15 border border-sky-400/35 text-sky-200 text-xs font-semibold">
                        <Sparkles className="w-3.5 h-3.5" />
                        <span>PrimeStation v1.2.2 • Living-Room Console OS</span>
                      </div>
                      <h2 className="text-3xl sm:text-4xl font-extrabold tracking-tight text-white">
                        {isHu
                          ? "Üdvözlünk a kanapé-konzol élményben!"
                          : "Welcome to Your Living-Room Console!"}
                      </h2>
                      <p className="text-sm sm:text-base text-white/68 leading-relaxed">
                        {isHu
                          ? "Válaszd ki a nyelvet, próbáld ki élőben a kontrolleredet, szabd testre a felületet és találd meg az összes játékodat kevesebb mint egy perc alatt. A varázsló bármikor kihagyható vagy letiltható."
                          : "Pick your language, test your controller live, tune your display scale and theme, and scan every installed PC game in under a minute. You can skip or disable this wizard at any time."}
                      </p>
                    </div>

                    {/* Language Selector Cards */}
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 max-w-2xl mx-auto">
                      {(
                        [
                          {
                            code: "en" as const,
                            flag: "🇬🇧",
                            title: "English",
                            sub: "Default international interface",
                          },
                          {
                            code: "hu" as const,
                            flag: "🇭🇺",
                            title: "Magyar",
                            sub: "Teljes magyar nyelvű konzol felület",
                          },
                        ] as const
                      ).map((lang) => {
                        const active = settings.language === lang.code;
                        return (
                          <button
                            key={lang.code}
                            data-wizard-focus="1"
                            data-default-focus={active ? "true" : undefined}
                            onClick={() => {
                              ps5Audio.playSelect();
                              void updateSettings({ language: lang.code });
                            }}
                            className={`p-5 rounded-2xl border text-left transition-all cursor-pointer outline-none focus:ring-2 focus:ring-white ${
                              active
                                ? "bg-sky-500/22 border-sky-300/75 shadow-[0_0_28px_rgba(56,189,248,0.28)] scale-[1.01]"
                                : "bg-white/[0.05] border-white/12 hover:bg-white/[0.09]"
                            }`}
                          >
                            <div className="flex items-center justify-between">
                              <span className="text-2xl">{lang.flag}</span>
                              {active && (
                                <span className="px-2.5 py-0.5 rounded-full bg-white text-slate-950 text-[10px] font-extrabold">
                                  ✓ {lang.code.toUpperCase()}
                                </span>
                              )}
                            </div>
                            <p className="text-lg font-bold text-white mt-3">{lang.title}</p>
                            <p className="text-xs text-white/60 mt-1">{lang.sub}</p>
                          </button>
                        );
                      })}
                    </div>

                    {/* Highlight Feature Pills */}
                    <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 pt-1">
                      {[
                        {
                          icon: Gamepad2,
                          en: "DualSense, DS4 & Xbox",
                          hu: "DualSense, DS4 és Xbox",
                        },
                        {
                          icon: Activity,
                          en: "Live FPS & 1% Lows",
                          hu: "Élő FPS és 1% Low",
                        },
                        {
                          icon: Layers,
                          en: "Transparent Overlay",
                          hu: "Átlátszó Overlay",
                        },
                        {
                          icon: HardDrive,
                          en: "Steam, Epic, GOG & Exe",
                          hu: "Steam, Epic, GOG és Exe",
                        },
                      ].map((feat) => {
                        const Icon = feat.icon;
                        return (
                          <div
                            key={feat.en}
                            className="p-3.5 rounded-2xl bg-white/[0.04] border border-white/10 flex items-center gap-2.5"
                          >
                            <Icon className="w-4 h-4 text-sky-300 shrink-0" />
                            <span className="text-xs font-medium text-white/85">
                              {isHu ? feat.hu : feat.en}
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  </motion.div>
                )}

                {/* STEP 2: Profile, UI Scale & Display */}
                {step === 2 && (
                  <motion.div
                    key="wiz-1"
                    initial={{ opacity: 0, x: 24 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -24 }}
                    transition={{ duration: 0.22 }}
                    className="space-y-5"
                  >
                    <div>
                      <h2 className="text-2xl font-bold text-white">
                        {isHu ? "Profil, TV méretezés és ablakkezelés" : "Profile, TV Scale & Window Mode"}
                      </h2>
                      <p className="text-sm text-white/60 mt-1">
                        {isHu
                          ? "Állítsd be a játékosnevedet és a kijelzőhöz legjobban illő konzol skálát — a változás azonnal látszik."
                          : "Personalize your gamertag and living-room interface scale — changes apply live right away."}
                      </p>
                    </div>

                    <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                      {/* Profile Name + Avatar Color */}
                      <div className="p-5 rounded-2xl bg-white/[0.05] border border-white/12 space-y-4">
                        <div className="flex items-center gap-3">
                          <div
                            className="w-12 h-12 rounded-2xl flex items-center justify-center text-lg font-extrabold text-white shadow-lg"
                            style={{ backgroundColor: settings.avatarColor || "#0070d1" }}
                          >
                            {(settings.userName || "P").slice(0, 1).toUpperCase()}
                          </div>
                          <div className="min-w-0 flex-1">
                            <p className="text-xs uppercase tracking-wider text-white/50 font-semibold">
                              {isHu ? "Játékos neve" : "Player Name"}
                            </p>
                            <p className="text-lg font-bold text-white truncate">
                              {settings.userName || "Player 1"}
                            </p>
                          </div>
                          <button
                            data-wizard-focus="1"
                            onClick={() => {
                              ps5Audio.playSelect();
                              openVirtualKeyboard({
                                title: isHu ? "Játékos nevének szerkesztése" : "Edit Player Name",
                                initialValue: settings.userName,
                                placeholder: "Player 1",
                                onSubmit: (val) => {
                                  if (val.trim()) {
                                    void updateSettings({ userName: val.trim() });
                                  }
                                },
                              });
                            }}
                            className="px-4 py-2 rounded-full bg-white text-slate-950 hover:bg-sky-100 focus:ring-2 focus:ring-sky-300 text-xs font-bold cursor-pointer transition outline-none"
                          >
                            {isHu ? "Módosítás" : "Edit"}
                          </button>
                        </div>

                        <div className="space-y-2">
                          <p className="text-xs text-white/60 font-medium">
                            {isHu ? "Profil színe" : "Profile Accent"}
                          </p>
                          <div className="flex items-center gap-2.5 flex-wrap">
                            {AVATAR_COLORS.map((c) => (
                              <button
                                key={c}
                                data-wizard-focus="1"
                                onClick={() => {
                                  ps5Audio.playSelect();
                                  void updateSettings({ avatarColor: c });
                                }}
                                className={`w-9 h-9 rounded-full cursor-pointer transition outline-none focus:ring-2 focus:ring-white ${
                                  settings.avatarColor === c
                                    ? "ring-3 ring-white scale-110"
                                    : "opacity-75 hover:opacity-100"
                                }`}
                                style={{ backgroundColor: c }}
                                aria-label={c}
                              />
                            ))}
                          </div>
                        </div>
                      </div>

                      {/* Display Scale Picker */}
                      <div className="p-5 rounded-2xl bg-white/[0.05] border border-white/12 space-y-3">
                        <div className="flex items-center gap-2 text-sm font-semibold text-white">
                          <Monitor className="w-4 h-4 text-sky-300" />
                          <span>{isHu ? "Felület méretezése (TV / Monitor)" : "Living-Room UI Scale"}</span>
                        </div>
                        <div className="grid grid-cols-3 gap-2.5">
                          {(
                            [
                              {
                                id: "small" as const,
                                en: "Compact",
                                hu: "Kicsi",
                                subEn: "Monitor / 1080p",
                                subHu: "Monitor / alap",
                              },
                              {
                                id: "large" as const,
                                en: "Large",
                                hu: "Nagy",
                                subEn: "Living-room TV",
                                subHu: "Nappali TV",
                              },
                              {
                                id: "largest" as const,
                                en: "Largest",
                                hu: "Legnagyobb",
                                subEn: "4K Couch",
                                subHu: "4K Kanapé",
                              },
                            ] as const
                          ).map((sc) => {
                            const active = (settings.appearance.uiScale || "small") === sc.id;
                            return (
                              <button
                                key={sc.id}
                                data-wizard-focus="1"
                                onClick={() => {
                                  ps5Audio.playSelect();
                                  void updateSettings({
                                    appearance: { ...settings.appearance, uiScale: sc.id },
                                  });
                                }}
                                className={`p-3 rounded-xl border text-center cursor-pointer transition outline-none focus:ring-2 focus:ring-white ${
                                  active
                                    ? "bg-white text-slate-950 border-white font-bold"
                                    : "bg-white/[0.06] text-white border-white/12 hover:bg-white/[0.12]"
                                }`}
                              >
                                <p className="text-xs font-bold">{isHu ? sc.hu : sc.en}</p>
                                <p
                                  className={`text-[10px] mt-0.5 ${
                                    active ? "text-slate-600" : "text-white/55"
                                  }`}
                                >
                                  {isHu ? sc.subHu : sc.subEn}
                                </p>
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    </div>

                    {/* Quick Console Window Toggles */}
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
                      <button
                        data-wizard-focus="1"
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({ startFullscreen: !settings.startFullscreen });
                        }}
                        className="p-4 rounded-2xl bg-white/[0.05] hover:bg-white/[0.09] border border-white/12 focus:ring-2 focus:ring-white flex items-center justify-between gap-4 text-left cursor-pointer transition outline-none"
                      >
                        <div>
                          <p className="text-sm font-semibold text-white">
                            {isHu ? "Indítás teljes képernyőn" : "Launch Fullscreen"}
                          </p>
                          <p className="text-xs text-white/55">
                            {isHu
                              ? "Elrejti a Windows tálcát valódi konzol módhoz"
                              : "Covers the Windows taskbar for a true console feel"}
                          </p>
                        </div>
                        <span
                          className={`px-3 py-1 rounded-full text-xs font-bold shrink-0 ${
                            settings.startFullscreen
                              ? "bg-emerald-500/25 text-emerald-200 border border-emerald-400/40"
                              : "bg-white/10 text-white/60"
                          }`}
                        >
                          {settings.startFullscreen ? (isHu ? "BE" : "ON") : isHu ? "KI" : "OFF"}
                        </span>
                      </button>

                      <button
                        data-wizard-focus="1"
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({ alwaysOnTop: !(settings.alwaysOnTop ?? true) });
                        }}
                        className="p-4 rounded-2xl bg-white/[0.05] hover:bg-white/[0.09] border border-white/12 focus:ring-2 focus:ring-white flex items-center justify-between gap-4 text-left cursor-pointer transition outline-none"
                      >
                        <div>
                          <p className="text-sm font-semibold text-white">
                            {isHu ? "Always-on-Top konzol mód" : "Always-on-Top Console Mode"}
                          </p>
                          <p className="text-xs text-white/55">
                            {isHu
                              ? "Mindig legfelül marad, játék indításakor pedig átadja a helyet"
                              : "Stays above desktop clutter and automatically yields to running games"}
                          </p>
                        </div>
                        <span
                          className={`px-3 py-1 rounded-full text-xs font-bold shrink-0 ${
                            (settings.alwaysOnTop ?? true)
                              ? "bg-emerald-500/25 text-emerald-200 border border-emerald-400/40"
                              : "bg-white/10 text-white/60"
                          }`}
                        >
                          {(settings.alwaysOnTop ?? true)
                            ? isHu
                              ? "BE"
                              : "ON"
                            : isHu
                              ? "KI"
                              : "OFF"}
                        </span>
                      </button>
                    </div>

                    {/* Local Vault / Data Pool Folder Selector (Choose Drive/Folder at First-Time Setup!) */}
                    <div className="p-4 rounded-2xl bg-sky-500/10 border border-sky-400/25 flex items-center justify-between gap-4 flex-wrap">
                      <div className="min-w-0 flex-1 space-y-1">
                        <p className="text-sm font-bold text-white flex items-center gap-2">
                          <HardDrive className="w-4 h-4 text-sky-300 shrink-0" />
                          <span>
                            {isHu
                              ? "Helyi Vault / Adattár helye (Meghajtó / Mappa)"
                              : "Local Vault & Data Pool Location (Drive / Folder)"}
                          </span>
                        </p>
                        <p className="text-xs font-mono text-sky-200/90 truncate">
                          {settings.saveVault?.localVaultDir &&
                          settings.saveVault.localVaultDir.trim().length > 0
                            ? settings.saveVault.localVaultDir
                            : isHu
                              ? "Alapértelmezett (%LOCALAPPDATA%\\PrimeStation\\profiles)"
                              : "Default (%LOCALAPPDATA%\\PrimeStation\\profiles)"}
                        </p>
                        <p className="text-[11px] text-white/55">
                          {isHu
                            ? "Itt tárolódnak helyben a profil mentések, biztonsági másolatok és rögzített médiák. Bármikor áthelyezhető másik meghajtóra a Beállításokban is."
                            : "Stores local profile saves, safety copies, and captured media. Can be moved to another drive anytime in Settings."}
                        </p>
                      </div>
                      <div className="flex items-center gap-2 shrink-0">
                        <button
                          data-wizard-focus="1"
                          onClick={() => {
                            ps5Audio.playSelect();
                            openFileBrowser({
                              title: isHu
                                ? "Helyi Vault mappa kiválasztása"
                                : "Choose Local Vault Folder",
                              mode: "folder",
                              onSelect: async (dir) => {
                                try {
                                  if (isTauriRuntime()) {
                                    await api.setLocalVaultDir(dir, true);
                                  }
                                  await updateSettings({
                                    saveVault: {
                                      ...(settings.saveVault as NonNullable<
                                        typeof settings.saveVault
                                      >),
                                      localVaultDir: dir,
                                    },
                                  });
                                  pushToast({
                                    title: isHu
                                      ? "Helyi Vault mappa beállítva"
                                      : "Local Vault Folder Updated",
                                    subtitle: dir,
                                    kind: "success",
                                  });
                                } catch (e) {
                                  pushToast({
                                    title: isHu ? "Mappa hiba" : "Folder Error",
                                    subtitle: String(e),
                                    kind: "warning",
                                  });
                                }
                              },
                            });
                          }}
                          className="h-9 px-4 rounded-full bg-white text-slate-950 hover:bg-sky-100 focus:ring-2 focus:ring-sky-300 text-xs font-extrabold cursor-pointer transition outline-none"
                        >
                          {isHu ? "Mappa választása" : "Choose Folder"}
                        </button>
                        {settings.saveVault?.localVaultDir &&
                          settings.saveVault.localVaultDir.trim().length > 0 && (
                            <button
                              data-wizard-focus="1"
                              onClick={async () => {
                                ps5Audio.playSelect();
                                if (isTauriRuntime()) {
                                  await api.setLocalVaultDir("", false).catch(() => {});
                                }
                                await updateSettings({
                                  saveVault: {
                                    ...(settings.saveVault as NonNullable<
                                      typeof settings.saveVault
                                    >),
                                    localVaultDir: "",
                                  },
                                });
                              }}
                              className="h-9 px-3.5 rounded-full bg-white/12 hover:bg-white/22 text-white text-xs font-semibold cursor-pointer transition outline-none"
                            >
                              {isHu ? "Alapértelmezett" : "Default"}
                            </button>
                          )}
                      </div>
                    </div>
                  </motion.div>
                )}

                {/* STEP 3: Interactive Controller Studio & Live Button Test */}
                {step === 3 && (
                  <motion.div
                    key="wiz-2"
                    initial={{ opacity: 0, x: 24 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -24 }}
                    transition={{ duration: 0.22 }}
                    className="space-y-5"
                  >
                    <div className="flex items-start justify-between gap-4 flex-wrap">
                      <div>
                        <h2 className="text-2xl font-bold text-white">
                          {isHu
                            ? "Interaktív Kontroller Stúdió és Gombteszt"
                            : "Interactive Controller Studio & Live Input Test"}
                        </h2>
                        <p className="text-sm text-white/60 mt-1">
                          {isHu
                            ? "Nyomd meg a kontrollered gombjait élőben, vagy teszteld a beépített hangszórót és rezgést!"
                            : "Press buttons on your controller right now to verify live input, speaker volume, and haptics."}
                        </p>
                      </div>
                      <div
                        className={`px-3.5 py-1.5 rounded-full text-xs font-semibold flex items-center gap-2 border ${
                          controller.connected
                            ? "bg-emerald-500/18 border-emerald-400/40 text-emerald-200"
                            : "bg-amber-500/15 border-amber-400/35 text-amber-200"
                        }`}
                      >
                        <span
                          className={`w-2 h-2 rounded-full ${
                            controller.connected ? "bg-emerald-400 animate-pulse" : "bg-amber-400"
                          }`}
                        />
                        <span>
                          {controller.connected
                            ? `${controller.name} • ${controller.batteryPercent}%`
                            : isHu
                              ? "Csatlakoztass kontrollert (USB / BT / Adapter)"
                              : "Connect any controller (USB / BT / Adapter)"}
                        </span>
                      </div>
                    </div>

                    {/* Controller Family Selector Tabs */}
                    <div className="flex items-center gap-2 flex-wrap">
                      {CONTROLLER_SHOWCASES.map((c) => {
                        const active = showcaseId === c.id;
                        return (
                          <button
                            key={c.id}
                            data-wizard-focus="1"
                            onClick={() => {
                              ps5Audio.playMove();
                              setShowcaseId(c.id);
                            }}
                            className={`px-4 py-2 rounded-full text-xs font-bold cursor-pointer transition outline-none focus:ring-2 focus:ring-white ${
                              active
                                ? "bg-white text-slate-950 shadow-md"
                                : "bg-white/[0.07] text-white/80 hover:bg-white/[0.14] border border-white/10"
                            }`}
                          >
                            {c.name}
                          </button>
                        );
                      })}
                    </div>

                    {/* Visual Controller Stage + Live Input & Audio Controls */}
                    <div className="grid grid-cols-1 lg:grid-cols-12 gap-5 items-center">
                      {/* Floating Transparent Controller Cutout */}
                      <div className="lg:col-span-6 relative p-6 rounded-3xl bg-white/[0.04] border border-white/12 overflow-hidden flex flex-col items-center justify-center min-h-[240px]">
                        <div
                          className="pointer-events-none absolute w-56 h-56 rounded-full blur-3xl opacity-75 transition-all duration-500"
                          style={{ background: activeShowcase.glow }}
                        />
                        <motion.img
                          key={activeShowcase.id}
                          src={activeShowcase.image}
                          alt={activeShowcase.name}
                          initial={{ opacity: 0, scale: 0.9, y: 10 }}
                          animate={{ opacity: 1, scale: 1, y: [0, -6, 0] }}
                          transition={{
                            opacity: { duration: 0.25 },
                            scale: { duration: 0.3 },
                            y: { duration: 3.6, repeat: Infinity, ease: "easeInOut" },
                          }}
                          className="relative z-10 max-h-44 w-auto object-contain drop-shadow-[0_22px_32px_rgba(0,0,0,0.75)] select-none"
                          draggable={false}
                        />
                        <div className="relative z-10 mt-4 text-center space-y-1.5">
                          <span className="inline-block px-3 py-0.5 rounded-full bg-white/10 border border-white/15 text-[11px] font-semibold text-sky-200">
                            {isHu ? activeShowcase.badgeHu : activeShowcase.badgeEn}
                          </span>
                          <ul className="text-[11px] text-white/70 space-y-0.5 pt-1">
                            {(isHu ? activeShowcase.featuresHu : activeShowcase.featuresEn).map(
                              (line) => (
                                <li key={line}>• {line}</li>
                              ),
                            )}
                          </ul>
                        </div>
                      </div>

                      {/* Right Side: Live Interactive Button Checklist + Speaker Volume + Rumble */}
                      <div className="lg:col-span-6 space-y-4">
                        <div className="p-4 rounded-2xl bg-white/[0.05] border border-white/12 space-y-3">
                          <div className="flex items-center justify-between">
                            <p className="text-xs font-bold uppercase tracking-wider text-sky-200">
                              {isHu ? "Élő gombteszt" : "Live Button Test"}
                            </p>
                            <span className="text-[11px] font-semibold text-emerald-300">
                              {testedCount}/6 {isHu ? "tesztelve" : "tested"}
                            </span>
                          </div>
                          <div className="grid grid-cols-3 gap-2">
                            {(
                              [
                                { key: "dpad" as const, btn: "dpad" as const, label: "D-Pad / Stick" },
                                { key: "cross" as const, btn: "cross" as const, label: inputGlyphs === "xbox" ? "A" : "Cross" },
                                { key: "circle" as const, btn: "circle" as const, label: inputGlyphs === "xbox" ? "B" : "Circle" },
                                { key: "square" as const, btn: "square" as const, label: inputGlyphs === "xbox" ? "X (Sound)" : "Square" },
                                { key: "triangle" as const, btn: "triangle" as const, label: inputGlyphs === "xbox" ? "Y (Rumble)" : "Triangle" },
                                { key: "bumpers" as const, btn: "r1" as const, label: inputGlyphs === "xbox" ? "LB / RB" : "L1 / R1" },
                              ] as const
                            ).map((item) => {
                              const ok = testedKeys[item.key];
                              const pulse = lastPressedKey === item.key;
                              return (
                                <div
                                  key={item.key}
                                  className={`px-2.5 py-2 rounded-xl border flex items-center gap-2 transition-all ${
                                    pulse
                                      ? "bg-sky-400/35 border-white scale-105"
                                      : ok
                                        ? "bg-emerald-500/20 border-emerald-400/50 text-emerald-100"
                                        : "bg-white/[0.04] border-white/10 text-white/65"
                                  }`}
                                >
                                  <PSButtonGlyph button={item.btn} size="sm" />
                                  <span className="text-[11px] font-semibold truncate flex-1">
                                    {item.label}
                                  </span>
                                  {ok && <Check className="w-3.5 h-3.5 text-emerald-300 shrink-0" />}
                                </div>
                              );
                            })}
                          </div>
                        </div>

                        {/* Live Controller Speaker Volume + Test Chime + Rumble */}
                        <div className="p-4 rounded-2xl bg-white/[0.05] border border-white/12 space-y-3">
                          <div className="flex items-center justify-between">
                            <span className="text-xs font-semibold text-white flex items-center gap-2">
                              <Volume2 className="w-4 h-4 text-sky-300" />
                              {isHu ? "Kontroller hangszóró hangerő" : "Controller Speaker Volume"}
                            </span>
                            <span className="text-xs font-mono font-bold text-sky-300">
                              {speakerVol}%
                            </span>
                          </div>
                          <div className="grid grid-cols-5 gap-1.5">
                            {[0, 25, 50, 75, 100].map((v) => (
                              <button
                                key={v}
                                data-wizard-focus="1"
                                onClick={() => handleSpeakerVolume(v)}
                                className={`py-2 rounded-xl text-xs font-bold cursor-pointer transition outline-none focus:ring-2 focus:ring-white ${
                                  speakerVol === v
                                    ? "bg-white text-slate-950"
                                    : "bg-white/[0.08] text-white/80 hover:bg-white/[0.16]"
                                }`}
                              >
                                {v === 0 ? (isHu ? "Néma" : "Mute") : `${v}%`}
                              </button>
                            ))}
                          </div>
                          <div className="grid grid-cols-2 gap-2">
                            <button
                              data-wizard-focus="1"
                              onClick={() => handleSpeakerVolume(speakerVol)}
                              className="py-2 rounded-xl bg-sky-500/20 hover:bg-sky-500/35 border border-sky-400/35 text-sky-100 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition outline-none focus:ring-2 focus:ring-white"
                            >
                              <Volume2 className="w-3.5 h-3.5" />
                              <span>{isHu ? "Teszthang lejátszása" : "Play Test Chime"}</span>
                            </button>
                            <button
                              data-wizard-focus="1"
                              onClick={handleTestRumble}
                              className="py-2 rounded-xl bg-indigo-500/20 hover:bg-indigo-500/35 border border-indigo-400/35 text-indigo-100 text-xs font-semibold flex items-center justify-center gap-1.5 cursor-pointer transition outline-none focus:ring-2 focus:ring-white"
                            >
                              <Vibrate className="w-3.5 h-3.5" />
                              <span>{isHu ? "Rezgés teszt" : "Test Rumble"}</span>
                            </button>
                          </div>
                          {controller.connected && controller.connectionType === "bluetooth" && (
                            <p className="text-[11px] text-amber-200/85 leading-snug">
                              {isHu
                                ? "Bluetoothon a Windows nem továbbít hangot a DualSense hangszórójára — a beépített kontroller-hangszóró USB-C kábellel szólal meg."
                                : "Windows only streams DualSense built-in speaker audio over USB-C (Bluetooth plays the volume preview on system audio)."}
                            </p>
                          )}
                        </div>
                      </div>
                    </div>
                  </motion.div>
                )}

                {/* STEP 4: Living-Room Shortcuts & Overlay Mastery */}
                {step === 4 && (
                  <motion.div
                    key="wiz-3"
                    initial={{ opacity: 0, x: 24 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -24 }}
                    transition={{ duration: 0.22 }}
                    className="space-y-5"
                  >
                    <div>
                      <h2 className="text-2xl font-bold text-white">
                        {isHu
                          ? "Nappali gyorsgombok — billentyűzet nélkül"
                          : "Living-Room Shortcuts — Zero Keyboard Needed"}
                      </h2>
                      <p className="text-sm text-white/60 mt-1">
                        {isHu
                          ? "Három alapvető mozdulat, amivel játék közben és a Windows asztalon is mindent elérsz a kanapéból."
                          : "Three signature controller gestures that cover in-game pause menus, installers, and per-game settings."}
                      </p>
                    </div>

                    <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
                      <div className="p-5 rounded-2xl bg-gradient-to-b from-sky-500/15 to-white/[0.04] border border-sky-400/30 space-y-3">
                        <div className="flex items-center justify-between">
                          <div className="w-10 h-10 rounded-xl bg-sky-500/25 flex items-center justify-center text-sky-200">
                            <Layers className="w-5 h-5" />
                          </div>
                          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-black/40 border border-white/15 text-[11px] font-bold text-white">
                            <PSButtonGlyph button="ps" size="sm" />
                            <span>0.5s</span>
                          </div>
                        </div>
                        <h3 className="text-base font-bold text-white">
                          {isHu ? "Átlátszó Játékon Belüli Overlay" : "Transparent In-Game Overlay"}
                        </h3>
                        <p className="text-xs text-white/70 leading-relaxed">
                          {isHu
                            ? "Tartsd nyomva a Guide / Home gombot játék közben: a játék automatikusan szünetel a háttérben, felette pedig előjön az FPS diagnosztika, a futó appok és a kikapcsoló menü."
                            : "Hold the Guide / Home button while gaming: your game auto-pauses cleanly underneath while the transparent Control Center lets you toggle the FPS HUD, switch apps, or power off."}
                        </p>
                      </div>

                      <div className="p-5 rounded-2xl bg-gradient-to-b from-cyan-500/15 to-white/[0.04] border border-cyan-400/30 space-y-3">
                        <div className="flex items-center justify-between">
                          <div className="w-10 h-10 rounded-xl bg-cyan-500/25 flex items-center justify-center text-cyan-200">
                            <MousePointer2 className="w-5 h-5" />
                          </div>
                          <span className="px-2.5 py-1 rounded-full bg-black/40 border border-white/15 text-[10px] font-bold text-cyan-200">
                            {mouseHoldLabel}
                          </span>
                        </div>
                        <h3 className="text-base font-bold text-white">
                          {isHu ? "Kényszerített Kontroller Egér" : "Forced Controller Mouse Mode"}
                        </h3>
                        <p className="text-xs text-white/70 leading-relaxed">
                          {isHu
                            ? `Tartsd nyomva egyszerre: ${mouseComboLabel} (${mouseHoldLabel}), és a karokkal irányíthatod a Windows egeret (pl. telepítőknél vagy launcher ablakoknál).`
                            : `Hold ${mouseComboLabel} for ${mouseHoldLabel} anytime to steer the Windows cursor with your thumbsticks — ideal for game setups or launchers.`}
                        </p>
                      </div>

                      <div className="p-5 rounded-2xl bg-gradient-to-b from-violet-500/15 to-white/[0.04] border border-violet-400/30 space-y-3">
                        <div className="flex items-center justify-between">
                          <div className="w-10 h-10 rounded-xl bg-violet-500/25 flex items-center justify-center text-violet-200">
                            <Sliders className="w-5 h-5" />
                          </div>
                          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-black/40 border border-white/15 text-[11px] font-bold text-white">
                            <PSButtonGlyph button="options" size="sm" />
                          </div>
                        </div>
                        <h3 className="text-base font-bold text-white">
                          {isHu ? "Játék Opciók és Fordítás" : "Per-Game Options & Translation"}
                        </h3>
                        <p className="text-xs text-white/70 leading-relaxed">
                          {isHu
                            ? "Nyomd meg az Options gombot bármelyik játékon a kontroller-támogatás (Natív / Xbox / DualSense), borító kereső vagy biztonságos eltávolítás eléréséhez."
                            : "Press Options on any game tile to set per-game controller translation (Native / Xbox / DualSense via ViGEmBus), pick artwork, or uninstall cleanly."}
                        </p>
                      </div>
                    </div>

                    {/* Interactive Toggles for Overlay & FPS HUD */}
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
                      <button
                        data-wizard-focus="1"
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            performance: {
                              ...settings.performance,
                              autoPauseGameOnOverlay: !(
                                settings.performance.autoPauseGameOnOverlay ?? true
                              ),
                            },
                          });
                        }}
                        className="p-4 rounded-2xl bg-white/[0.05] hover:bg-white/[0.09] border border-white/12 focus:ring-2 focus:ring-white flex items-center justify-between gap-4 text-left cursor-pointer transition outline-none"
                      >
                        <div>
                          <p className="text-sm font-semibold text-white">
                            {isHu ? "Játék automatikus szüneteltetése" : "Auto-Pause Game on Overlay"}
                          </p>
                          <p className="text-xs text-white/55">
                            {isHu
                              ? "Overlay megnyitásakor szünetelteti az aktív játékot"
                              : "Sends Pause when opening the transparent In-Game Overlay"}
                          </p>
                        </div>
                        <span
                          className={`px-3 py-1 rounded-full text-xs font-bold shrink-0 ${
                            (settings.performance.autoPauseGameOnOverlay ?? true)
                              ? "bg-emerald-500/25 text-emerald-200 border border-emerald-400/40"
                              : "bg-white/10 text-white/60"
                          }`}
                        >
                          {(settings.performance.autoPauseGameOnOverlay ?? true)
                            ? isHu
                              ? "BE"
                              : "ON"
                            : isHu
                              ? "KI"
                              : "OFF"}
                        </span>
                      </button>

                      <button
                        data-wizard-focus="1"
                        onClick={() => {
                          ps5Audio.playSelect();
                          void updateSettings({
                            diagnosticOverlay: {
                              ...settings.diagnosticOverlay,
                              enabled: !settings.diagnosticOverlay.enabled,
                            },
                          });
                        }}
                        className="p-4 rounded-2xl bg-white/[0.05] hover:bg-white/[0.09] border border-white/12 focus:ring-2 focus:ring-white flex items-center justify-between gap-4 text-left cursor-pointer transition outline-none"
                      >
                        <div>
                          <p className="text-sm font-semibold text-white">
                            {isHu ? "Diagnosztikus FPS Overlay HUD" : "Diagnostic FPS & Telemetry HUD"}
                          </p>
                          <p className="text-xs text-white/55">
                            {isHu
                              ? "Valós idejű FPS, 1% / 0.1% Low, GPU/CPU hőfok és VRAM"
                              : "Real-time FPS, 1% / 0.1% Lows, CPU/GPU thermals & VRAM"}
                          </p>
                        </div>
                        <span
                          className={`px-3 py-1 rounded-full text-xs font-bold shrink-0 ${
                            settings.diagnosticOverlay.enabled
                              ? "bg-emerald-500/25 text-emerald-200 border border-emerald-400/40"
                              : "bg-white/10 text-white/60"
                          }`}
                        >
                          {settings.diagnosticOverlay.enabled
                            ? isHu
                              ? "BE"
                              : "ON"
                            : isHu
                              ? "KI"
                              : "OFF"}
                        </span>
                      </button>
                    </div>
                  </motion.div>
                )}

                {/* STEP 5: Theme & Ribbon Spring Picker */}
                {step === 5 && (
                  <motion.div
                    key="wiz-4"
                    initial={{ opacity: 0, x: 24 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -24 }}
                    transition={{ duration: 0.22 }}
                    className="space-y-5"
                  >
                    <div>
                      <h2 className="text-2xl font-bold text-white">
                        {isHu ? "Téma és menüsor animáció" : "Choose Your Theme & Ribbon Feel"}
                      </h2>
                      <p className="text-sm text-white/60 mt-1">
                        {isHu
                          ? "A háttér élőben változik a varázsló mögött — a Beállításokban később 4K dinamikus galériából is válogathatsz."
                          : "Watch the backdrop update live right behind this wizard — hundreds of 4K online wallpapers also await in Settings."}
                      </p>
                    </div>

                    <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
                      {WIZARD_THEMES.map((th) => {
                        const active = settings.appearance.wallpaperPreset === th.id;
                        return (
                          <button
                            key={th.id}
                            data-wizard-focus="1"
                            onClick={() => {
                              ps5Audio.playSelect();
                              void updateSettings({
                                appearance: {
                                  ...settings.appearance,
                                  wallpaperPreset: th.id,
                                  accentColor: th.accent,
                                },
                              });
                            }}
                            className={`relative h-24 rounded-2xl p-3.5 flex flex-col justify-end text-left overflow-hidden cursor-pointer transition outline-none focus:ring-2 focus:ring-white ${
                              active
                                ? "ring-2 ring-white scale-[1.02] shadow-xl"
                                : "border border-white/15 opacity-85 hover:opacity-100"
                            }`}
                            style={{ background: th.gradient }}
                          >
                            <span className="text-sm font-bold text-white drop-shadow">
                              {isHu ? th.nameHu : th.nameEn}
                            </span>
                            {active && (
                              <span className="absolute top-2.5 right-2.5 px-2 py-0.5 rounded-full bg-white text-slate-950 text-[10px] font-extrabold">
                                ✓
                              </span>
                            )}
                          </button>
                        );
                      })}
                    </div>

                    <div className="space-y-2.5">
                      <p className="text-xs font-bold uppercase tracking-wider text-white/60">
                        {isHu ? "Felső játéksor animációja" : "Top Ribbon Spring Animation"}
                      </p>
                      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                        {RIBBON_STYLES.map((rb) => {
                          const active = (settings.appearance.ribbonAnimation || "ps5_bounce") === rb.id;
                          return (
                            <button
                              key={rb.id}
                              data-wizard-focus="1"
                              onClick={() => {
                                ps5Audio.playSelect();
                                void updateSettings({
                                  appearance: { ...settings.appearance, ribbonAnimation: rb.id },
                                });
                              }}
                              className={`p-3.5 rounded-2xl border text-left cursor-pointer transition outline-none focus:ring-2 focus:ring-white ${
                                active
                                  ? "bg-white text-slate-950 border-white shadow-lg"
                                  : "bg-white/[0.05] text-white border-white/12 hover:bg-white/[0.1]"
                              }`}
                            >
                              <p className="text-sm font-bold">{isHu ? rb.nameHu : rb.nameEn}</p>
                              <p
                                className={`text-xs mt-0.5 ${
                                  active ? "text-slate-600" : "text-white/55"
                                }`}
                              >
                                {isHu ? rb.descHu : rb.descEn}
                              </p>
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  </motion.div>
                )}

                {/* STEP 6: Scan Games & Enter PrimeStation */}
                {step === 6 && (
                  <motion.div
                    key="wiz-5"
                    initial={{ opacity: 0, x: 24 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={{ opacity: 0, x: -24 }}
                    transition={{ duration: 0.22 }}
                    className="space-y-6"
                  >
                    <div className="text-center max-w-2xl mx-auto space-y-2 pt-1">
                      <div className="w-14 h-14 mx-auto rounded-2xl bg-emerald-500/20 border border-emerald-400/40 flex items-center justify-center text-emerald-300">
                        <Rocket className="w-7 h-7" />
                      </div>
                      <h2 className="text-3xl font-extrabold text-white">
                        {isHu ? "Minden készen áll!" : "You're All Set!"}
                      </h2>
                      <p className="text-sm text-white/65">
                        {isHu
                          ? "Futtass egy gyors játékszkennelést (Steam, Epic, GOG, Xbox, EA, Ubisoft és egyedi mappák), majd ugorj fejest a konzolba!"
                          : "Run a quick scan across Steam, Epic, GOG, Xbox, EA, Ubisoft, and custom folders — or jump straight into your Dashboard."}
                      </p>
                    </div>

                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 max-w-2xl mx-auto">
                      <button
                        data-wizard-focus="1"
                        onClick={() => {
                          ps5Audio.playSelect();
                          setScanTriggered(true);
                          void scanLibrary();
                        }}
                        disabled={isScanning}
                        className="p-5 rounded-2xl bg-sky-500/20 hover:bg-sky-500/30 border border-sky-400/45 focus:ring-2 focus:ring-white text-left cursor-pointer transition outline-none space-y-2"
                      >
                        <div className="flex items-center justify-between">
                          <RefreshCw
                            className={`w-5 h-5 text-sky-300 ${isScanning ? "animate-spin" : ""}`}
                          />
                          <span className="px-2.5 py-0.5 rounded-full bg-white/15 text-xs font-bold text-white">
                            {games.length} {isHu ? "játék" : "games"}
                          </span>
                        </div>
                        <p className="text-base font-bold text-white">
                          {isScanning
                            ? isHu
                              ? "Játékok keresése..."
                              : "Scanning your PC..."
                            : scanTriggered
                              ? isHu
                                ? "Újraszkennelés"
                                : "Scan Again"
                              : isHu
                                ? "PC Játékok Szkennelése"
                                : "Scan PC Games Now"}
                        </p>
                        <p className="text-xs text-white/65">
                          {isHu
                            ? "Automatikus 4K borítók, leírások és DLSS/FSR felismerés"
                            : "Automatic HiDPI artwork, trailers, and DLSS/FSR detection"}
                        </p>
                      </button>

                      <button
                        data-wizard-focus="1"
                        onClick={() => {
                          ps5Audio.playSelect();
                          if (isTauriRuntime()) {
                            void api.openExternalUrl(DISCORD_URL);
                          } else {
                            window.open(DISCORD_URL, "_blank", "noopener,noreferrer");
                          }
                        }}
                        className="p-5 rounded-2xl bg-[#5865F2]/20 hover:bg-[#5865F2]/35 border border-[#5865F2]/50 focus:ring-2 focus:ring-white text-left cursor-pointer transition outline-none space-y-2"
                      >
                        <div className="flex items-center justify-between">
                          <svg viewBox="0 0 24 24" className="w-6 h-6 fill-[#8b96ff]" aria-hidden="true">
                            <path d="M20.317 4.37a19.791 19.791 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.864-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.736 19.736 0 0 0 3.677 4.37a.07.07 0 0 0-.032.027C.533 9.046-.32 13.58.099 18.057a.082.082 0 0 0 .031.057 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994.021-.041.001-.09-.041-.106a13.107 13.107 0 0 1-1.872-.892.077.077 0 0 1-.008-.128 10.2 10.2 0 0 0 .372-.292.074.074 0 0 1 .077-.01c3.928 1.793 8.18 1.793 12.062 0a.074.074 0 0 1 .078.01c.12.098.246.198.373.292a.077.077 0 0 1-.006.127 12.299 12.299 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.028 19.839 19.839 0 0 0 6.002-3.03.077.077 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.028zM8.02 15.33c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418z" />
                          </svg>
                          <span className="px-2.5 py-0.5 rounded-full bg-[#5865F2]/30 text-[10px] font-bold text-indigo-100">
                            Discord
                          </span>
                        </div>
                        <p className="text-base font-bold text-white">
                          {isHu ? "Csatlakozz a közösséghez" : "Join the Discord Community"}
                        </p>
                        <p className="text-xs text-white/65">
                          {isHu
                            ? "Frissítések, tippek, visszajelzések és segítségnyújtás"
                            : "Release notes, controller tips, feature ideas & support"}
                        </p>
                      </button>
                    </div>

                    <div className="text-center text-xs text-white/45">
                      {isHu
                        ? "Tipp: A varázsló bármikor újraindítható vagy kikapcsolható a Beállítások → Általános menüben."
                        : "Tip: Replay or toggle this setup wizard anytime in Settings → General."}
                    </div>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>

            {/* Bottom Console Action Bar */}
            <div className="shrink-0 px-6 sm:px-8 py-4 border-t border-white/10 bg-black/30 flex items-center justify-between gap-4 flex-wrap">
              <div className="flex items-center gap-3 text-[11px] text-white/60">
                <span className="inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="dpad" size="sm" />
                  <span>{isHu ? "Navigáció" : "Navigate"}</span>
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="cross" size="sm" />
                  <span>{isHu ? "Kiválasztás" : "Select"}</span>
                </span>
                <span className="hidden sm:inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="l1" size="sm" />
                  <PSButtonGlyph button="r1" size="sm" />
                  <span>{isHu ? "Lépések" : "Steps"}</span>
                </span>
                <span className="hidden md:inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="options" size="sm" />
                  <span>{isHu ? "Kihagyás" : "Skip"}</span>
                </span>
              </div>

              <div className="flex items-center gap-2.5 ml-auto">
                {step === 0 && eulaRequired && (
                  <button
                    data-wizard-focus="1"
                    onClick={() => void declineEulaAndExit()}
                    className="h-10 px-4 rounded-full bg-rose-500/15 hover:bg-rose-500/30 border border-rose-400/35 text-rose-200 text-xs font-bold flex items-center gap-1.5 cursor-pointer transition outline-none"
                  >
                    <span>{eulaDoc.declineLabel}</span>
                  </button>
                )}

                {step > 0 && (
                  <button
                    data-wizard-focus="1"
                    onClick={goPrev}
                    className="h-10 px-4 rounded-full bg-white/10 hover:bg-white/20 focus:bg-white focus:text-slate-950 focus:ring-2 focus:ring-sky-300 text-white text-xs font-bold flex items-center gap-1.5 cursor-pointer transition outline-none"
                  >
                    <ChevronLeft className="w-4 h-4" />
                    <span>{isHu ? "Vissza" : "Back"}</span>
                  </button>
                )}

                {step === 0 ? (
                  <button
                    data-wizard-focus="1"
                    onClick={() => void acceptEulaAndProceed()}
                    className="h-10 px-6 rounded-full bg-gradient-to-r from-emerald-400 to-sky-400 hover:from-emerald-300 hover:to-sky-300 text-slate-950 text-xs font-extrabold flex items-center gap-1.5 shadow-lg cursor-pointer transition outline-none"
                  >
                    <Check className="w-4 h-4" />
                    <span>{eulaDoc.acceptLabel}</span>
                  </button>
                ) : step < TOTAL_STEPS - 1 ? (
                  <button
                    data-wizard-focus="1"
                    onClick={goNext}
                    className="h-10 px-6 rounded-full bg-white text-slate-950 hover:bg-sky-100 focus:ring-2 focus:ring-sky-300 text-xs font-extrabold flex items-center gap-1.5 shadow-lg cursor-pointer transition outline-none"
                  >
                    <span>
                      {step === 1
                        ? isHu
                          ? "Kezdjük el"
                          : "Let's Begin"
                        : isHu
                          ? "Tovább"
                          : "Next"}
                    </span>
                    <ChevronRight className="w-4 h-4" />
                  </button>
                ) : (
                  <button
                    data-wizard-focus="1"
                    onClick={() => void finishWizard(false)}
                    className="h-10 px-6 rounded-full bg-gradient-to-r from-sky-400 to-blue-500 hover:from-sky-300 hover:to-blue-400 focus:ring-2 focus:ring-white text-slate-950 text-xs font-extrabold flex items-center gap-2 shadow-[0_0_24px_rgba(56,189,248,0.45)] cursor-pointer transition outline-none"
                  >
                    <Rocket className="w-4 h-4" />
                    <span>{isHu ? "Belépés a PrimeStationbe" : "Enter PrimeStation"}</span>
                  </button>
                )}
              </div>
            </div>

            {/* Close X icon fallback for mouse users */}
            <button
              data-ctrl-skip="true"
              onClick={() => void finishWizard(true)}
              aria-label="Close setup wizard"
              className="sr-only"
            >
              <X className="w-4 h-4" />
            </button>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
