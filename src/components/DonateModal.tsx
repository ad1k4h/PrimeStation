import React, { useCallback, useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { CheckCircle2, Clock, ExternalLink, Globe, Heart, Sparkles } from "lucide-react";
import QRCode from "qrcode";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { BrandIcon } from "./BrandIcons";

export const PAYPAL_DONATE_URL = "https://www.paypal.com/paypalme/ad1k4h";
export const REVOLUT_DONATE_URL = "https://revolut.me/ad1k4h";
export const REVOLUT_REVTAG = "@ad1k4h";

type DonateProvider = "paypal" | "revolut";

export const DonateModal: React.FC = () => {
  const open = usePrimeStore((s) => s.donateModalOpen);
  const mode = usePrimeStore((s) => s.donateModalMode);
  const initialProvider = usePrimeStore((s) => s.donateInitialProvider);
  const setOpen = usePrimeStore((s) => s.setDonateModalOpen);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const updateSettings = usePrimeStore((s) => s.updateSettings);
  const pushToast = usePrimeStore((s) => s.pushToast);
  const settings = usePrimeStore((s) => s.settings);
  const systemInfo = usePrimeStore((s) => s.systemInfo);
  const inputGlyphs = usePrimeStore((s) => s.inputGlyphs);
  const t = getTranslations(settings.language);

  const isPrompt = mode === "prompt";
  const gamesClosed = Math.max(10, settings.supportGamesClosedCount ?? 10);

  const [provider, setProvider] = useState<DonateProvider>("paypal");
  const [qrSvg, setQrSvg] = useState<string>("");
  // Vertical focus index:
  // 0 = Open in PrimeBrowser
  // 1 = Open in System Browser
  // 2 = Maybe Later (prompt mode only)
  // 3 = I Already Supported (prompt mode only)
  const [btnIdx, setBtnIdx] = useState(0);

  useEffect(() => {
    if (open) {
      setProvider(initialProvider || "paypal");
      setBtnIdx(0);
    }
  }, [open, initialProvider]);

  const activeUrl = provider === "revolut" ? REVOLUT_DONATE_URL : PAYPAL_DONATE_URL;

  useEffect(() => {
    let alive = true;
    void QRCode.toString(activeUrl, {
      type: "svg",
      margin: 1,
      width: 210,
      color: {
        dark: "#040814",
        light: "#ffffff",
      },
    }).then((svg) => {
      if (alive) setQrSvg(svg);
    });
    return () => {
      alive = false;
    };
  }, [activeUrl]);

  const scheduleNextPrompt = useCallback(
    (delta: number, nextAlreadyCount?: number) => {
      const count = settings.supportGamesClosedCount ?? 0;
      void updateSettings({
        supportGamesClosedCount: count,
        supportPromptNextAt: count + delta,
        ...(typeof nextAlreadyCount === "number"
          ? { supportAlreadySupportedCount: nextAlreadyCount }
          : {}),
      });
    },
    [settings.supportGamesClosedCount, updateSettings],
  );

  const dismissLater = useCallback(() => {
    ps5Audio.playBack();
    if (isPrompt) {
      scheduleNextPrompt(10);
    }
    setOpen(false);
  }, [isPrompt, scheduleNextPrompt, setOpen]);

  const scheduleSupportedSnooze = useCallback(() => {
    const prevClicks = settings.supportAlreadySupportedCount ?? 0;
    const nextClicks = prevClicks + 1;
    // 1st "I Already Supported" click => 100 game exits; 2nd+ click => 500 game exits!
    const delta = nextClicks >= 2 ? 500 : 100;
    scheduleNextPrompt(delta, nextClicks);
  }, [settings.supportAlreadySupportedCount, scheduleNextPrompt]);

  const markAlreadySupported = useCallback(() => {
    ps5Audio.playSelect();
    scheduleSupportedSnooze();
    setOpen(false);
    pushToast({
      title: t.donate.thankYouTitle,
      subtitle: t.donate.thankYouSub,
      kind: "success",
    });
  }, [scheduleSupportedSnooze, setOpen, pushToast, t]);

  const openInPrimeBrowser = useCallback(() => {
    ps5Audio.playSelect();
    if (isPrompt) {
      scheduleSupportedSnooze();
      pushToast({
        title: t.donate.thankYouTitle,
        subtitle: t.donate.thankYouSub,
        kind: "success",
      });
    }
    setOpen(false);
    openBrowserWithUrl(activeUrl);
  }, [isPrompt, scheduleSupportedSnooze, pushToast, t, setOpen, openBrowserWithUrl, activeUrl]);

  const openExternal = useCallback(() => {
    ps5Audio.playSelect();
    if (isPrompt) {
      scheduleSupportedSnooze();
      pushToast({
        title: t.donate.thankYouTitle,
        subtitle: t.donate.thankYouSub,
        kind: "success",
      });
    }
    if (isTauriRuntime()) {
      void api.openExternalUrl(activeUrl);
    } else {
      window.open(activeUrl, "_blank");
    }
    setOpen(false);
  }, [isPrompt, scheduleSupportedSnooze, pushToast, t, activeUrl, setOpen]);

  const switchProvider = useCallback((next: DonateProvider) => {
    setProvider((cur) => {
      if (cur !== next) ps5Audio.playMove();
      return next;
    });
  }, []);

  useConsoleInput(
    85,
    open,
    useCallback(
      (action) => {
        const maxIdx = isPrompt ? 3 : 1;
        if (action === "circle") {
          dismissLater();
          return true;
        }
        if (action === "l1") {
          switchProvider("paypal");
          return true;
        }
        if (action === "r1") {
          switchProvider("revolut");
          return true;
        }
        if (action === "left") {
          if (isPrompt && btnIdx === 3) {
            ps5Audio.playMove();
            setBtnIdx(2);
          } else {
            switchProvider("paypal");
          }
          return true;
        }
        if (action === "right") {
          if (isPrompt && btnIdx === 2) {
            ps5Audio.playMove();
            setBtnIdx(3);
          } else {
            switchProvider("revolut");
          }
          return true;
        }
        if (action === "up") {
          ps5Audio.playMove();
          if (isPrompt && btnIdx === 3) setBtnIdx(1);
          else setBtnIdx((i) => Math.max(0, i - 1));
          return true;
        }
        if (action === "down") {
          ps5Audio.playMove();
          if (isPrompt && btnIdx === 1) setBtnIdx(2);
          else setBtnIdx((i) => Math.min(maxIdx, i + 1));
          return true;
        }
        if (action === "cross") {
          if (btnIdx === 0) openInPrimeBrowser();
          else if (btnIdx === 1) openExternal();
          else if (btnIdx === 2) dismissLater();
          else if (btnIdx === 3) markAlreadySupported();
          return true;
        }
        return true;
      },
      [
        isPrompt,
        btnIdx,
        dismissLater,
        switchProvider,
        openInPrimeBrowser,
        openExternal,
        markAlreadySupported,
      ],
    ),
  );

  const bodyText = isPrompt
    ? t.donate.promptDescription.replace("{count}", String(gamesClosed))
    : t.donate.description;

  const isRevolut = provider === "revolut";
  const providerDisplay = isRevolut ? "Revolut" : "PayPal";
  const appVer = systemInfo?.appVersion || "1.2.4";

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={dismissLater}
          className="fixed inset-0 z-[135] bg-black/75 backdrop-blur-xl flex items-center justify-center p-8"
        >
          <motion.div
            initial={{ scale: 0.92, y: 20, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.92, y: 20, opacity: 0 }}
            transition={{ type: "spring", stiffness: 340, damping: 28 }}
            onClick={(e) => e.stopPropagation()}
            className={`w-full max-w-3xl ps5-glass rounded-[36px] p-9 border shadow-[0_28px_90px_rgba(0,0,0,0.88)] transition-colors ${
              isRevolut ? "border-white/25" : "border-sky-400/30"
            }`}
          >
            <div className="flex items-start gap-8">
              {/* Left: Persuasive Message, Provider Switcher & Actions */}
              <div className="flex-1 min-w-0 space-y-4">
                <div className="flex items-center justify-between gap-3 flex-wrap">
                  <div className="inline-flex items-center gap-2 px-3.5 py-1 rounded-full bg-gradient-to-r from-rose-500/20 via-sky-500/20 to-indigo-500/20 border border-sky-400/35 text-xs font-semibold text-sky-100">
                    <Heart className="w-3.5 h-3.5 text-rose-400 fill-rose-400 animate-pulse" />
                    <span>{isPrompt ? t.donate.promptBadge : t.donate.badge}</span>
                  </div>

                  <span className="text-[11px] text-white/45 font-medium">
                    {inputGlyphs === "xbox" ? "LB / RB" : "L1 / R1"} • {t.donate.switchHint}
                  </span>
                </div>

                {/* Provider Selector Pills: PayPal & Revolut */}
                <div className="grid grid-cols-2 gap-2.5 p-1.5 rounded-2xl bg-black/35 border border-white/10">
                  <button
                    type="button"
                    onClick={() => switchProvider("paypal")}
                    className={`h-12 px-4 rounded-xl font-semibold text-sm flex items-center justify-center gap-2.5 transition cursor-pointer ${
                      !isRevolut
                        ? "bg-gradient-to-r from-[#0070ba] to-[#00457c] text-white shadow-[0_8px_24px_rgba(0,112,186,0.45)] ring-1 ring-sky-300/60"
                        : "bg-transparent text-white/65 hover:text-white hover:bg-white/8"
                    }`}
                  >
                    <BrandIcon idOrUrl="paypal" className="w-5 h-5 shrink-0" />
                    <span>{t.donate.paypalLabel}</span>
                  </button>

                  <button
                    type="button"
                    onClick={() => switchProvider("revolut")}
                    className={`h-12 px-4 rounded-xl font-semibold text-sm flex items-center justify-center gap-2.5 transition cursor-pointer ${
                      isRevolut
                        ? "bg-gradient-to-r from-zinc-900 via-neutral-900 to-black text-white shadow-[0_8px_24px_rgba(255,255,255,0.16)] ring-1 ring-white/55"
                        : "bg-transparent text-white/65 hover:text-white hover:bg-white/8"
                    }`}
                  >
                    <BrandIcon idOrUrl="revolut" className="w-5 h-5 shrink-0 text-white" />
                    <span>{t.donate.revolutLabel}</span>
                    <span className="text-[11px] font-mono text-white/70 hidden sm:inline">
                      {REVOLUT_REVTAG}
                    </span>
                  </button>
                </div>

                {/* Selected Provider Heading */}
                <div className="flex items-center gap-3.5 pt-0.5">
                  <div
                    className={`w-12 h-12 rounded-2xl flex items-center justify-center shadow-lg shrink-0 transition ${
                      isRevolut
                        ? "bg-gradient-to-br from-zinc-900 to-black border border-white/25 text-white"
                        : "bg-gradient-to-br from-[#0070ba] to-[#003087] text-white"
                    }`}
                  >
                    <BrandIcon
                      idOrUrl={isRevolut ? "revolut" : "paypal"}
                      className="w-7 h-7 text-white"
                    />
                  </div>
                  <div className="min-w-0">
                    <h2 className="text-xl font-semibold text-white leading-snug">
                      {isPrompt ? t.donate.promptTitle : t.donate.title}
                    </h2>
                    <p className="text-xs text-sky-300 font-mono truncate">
                      {isRevolut
                        ? `revolut.me/ad1k4h • ${t.donate.revolutTag}`
                        : "paypal.me/ad1k4h"}
                    </p>
                  </div>
                </div>

                <p className="text-sm text-white/78 leading-relaxed">{bodyText}</p>

                {/* Primary Support CTA Buttons */}
                <div className="pt-1 flex flex-col gap-2.5">
                  <button
                    type="button"
                    onMouseEnter={() => setBtnIdx(0)}
                    onClick={openInPrimeBrowser}
                    className={`w-full h-12 px-5 rounded-2xl font-semibold text-sm flex items-center justify-center gap-2.5 transition cursor-pointer ${
                      btnIdx === 0
                        ? "bg-white text-slate-950 ps5-focus-ring"
                        : "bg-white/12 text-white hover:bg-white/20"
                    }`}
                  >
                    <Globe className="w-4 h-4 shrink-0" />
                    <span>
                      {t.donate.openInPrimeBrowser} ({providerDisplay})
                    </span>
                  </button>

                  <button
                    type="button"
                    onMouseEnter={() => setBtnIdx(1)}
                    onClick={openExternal}
                    className={`w-full h-12 px-5 rounded-2xl font-semibold text-sm flex items-center justify-center gap-2.5 transition cursor-pointer ${
                      btnIdx === 1
                        ? "bg-sky-400 text-slate-950 ps5-focus-ring"
                        : "bg-white/8 text-white/85 hover:bg-white/16 border border-white/12"
                    }`}
                  >
                    <ExternalLink className="w-4 h-4 shrink-0" />
                    <span>
                      {t.donate.openExternal} ({providerDisplay})
                    </span>
                  </button>
                </div>

                {/* Persuasive Snooze / Already-Supported Row (10-game prompt mode) */}
                {isPrompt && (
                  <div className="pt-2 grid grid-cols-2 gap-2.5">
                    <button
                      type="button"
                      onMouseEnter={() => setBtnIdx(2)}
                      onClick={dismissLater}
                      className={`h-11 px-4 rounded-2xl text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer ${
                        btnIdx === 2
                          ? "bg-white/95 text-slate-950 ps5-focus-ring"
                          : "bg-white/[0.06] text-white/75 hover:bg-white/12 border border-white/10"
                      }`}
                    >
                      <Clock className="w-3.5 h-3.5 shrink-0" />
                      <span>{t.donate.maybeLater}</span>
                    </button>

                    <button
                      type="button"
                      onMouseEnter={() => setBtnIdx(3)}
                      onClick={markAlreadySupported}
                      className={`h-11 px-4 rounded-2xl text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer ${
                        btnIdx === 3
                          ? "bg-emerald-400 text-slate-950 ps5-focus-ring"
                          : "bg-emerald-500/12 text-emerald-200 hover:bg-emerald-500/20 border border-emerald-400/25"
                      }`}
                    >
                      <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                      <span>{t.donate.alreadySupported}</span>
                    </button>
                  </div>
                )}
              </div>

              {/* Right: Live Switchable Living-Room TV QR Code */}
              <div className="w-[222px] shrink-0 flex flex-col items-center gap-3 pt-1">
                <div
                  className={`w-[210px] h-[210px] rounded-3xl bg-white p-3 flex items-center justify-center overflow-hidden transition-shadow ${
                    isRevolut
                      ? "shadow-[0_12px_40px_rgba(255,255,255,0.22)]"
                      : "shadow-[0_12px_40px_rgba(0,112,209,0.38)]"
                  }`}
                  dangerouslySetInnerHTML={{ __html: qrSvg }}
                />
                <div className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full bg-white/10 border border-white/15 text-[11px] font-mono text-white/85">
                  <BrandIcon
                    idOrUrl={isRevolut ? "revolut" : "paypal"}
                    className="w-3.5 h-3.5 text-white"
                  />
                  <span>{isRevolut ? "revolut.me/ad1k4h" : "paypal.me/ad1k4h"}</span>
                </div>
                <p className="text-[11px] text-white/60 text-center leading-snug">
                  {t.donate.scanQrHint}
                </p>
              </div>
            </div>

            <div className="mt-7 pt-4 border-t border-white/10 flex items-center justify-between text-xs text-white/55">
              <span className="flex items-center gap-1.5">
                <Sparkles className="w-3.5 h-3.5 text-sky-400" />
                PrimeStation 2027 © Adam &quot;ad1k4h&quot; Kecskes
              </span>
              <span className="font-mono text-white/45">v{appVer}</span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
