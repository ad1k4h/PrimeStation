import React, { useCallback, useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { ExternalLink, Globe, Heart, Sparkles } from "lucide-react";
import QRCode from "qrcode";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { BrandIcon } from "./BrandIcons";

export const PAYPAL_DONATE_URL = "https://www.paypal.com/paypalme/ad1k4h";

export const DonateModal: React.FC = () => {
  const open = usePrimeStore((s) => s.donateModalOpen);
  const setOpen = usePrimeStore((s) => s.setDonateModalOpen);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const settings = usePrimeStore((s) => s.settings);
  const t = getTranslations(settings.language);

  const [qrSvg, setQrSvg] = useState<string>("");
  const [btnIdx, setBtnIdx] = useState(0);

  useEffect(() => {
    void QRCode.toString(PAYPAL_DONATE_URL, {
      type: "svg",
      margin: 1,
      width: 200,
      color: {
        dark: "#040814",
        light: "#ffffff",
      },
    }).then(setQrSvg);
  }, []);

  const openInPrimeBrowser = useCallback(() => {
    ps5Audio.playSelect();
    setOpen(false);
    openBrowserWithUrl(PAYPAL_DONATE_URL);
  }, [setOpen, openBrowserWithUrl]);

  const openExternal = useCallback(() => {
    ps5Audio.playSelect();
    if (isTauriRuntime()) {
      void api.openExternalUrl(PAYPAL_DONATE_URL);
    } else {
      window.open(PAYPAL_DONATE_URL, "_blank");
    }
    setOpen(false);
  }, [setOpen]);

  useConsoleInput(
    85,
    open,
    useCallback(
      (action) => {
        if (action === "circle") {
          ps5Audio.playBack();
          setOpen(false);
          return true;
        }
        if (action === "left") {
          ps5Audio.playMove();
          setBtnIdx(0);
        } else if (action === "right") {
          ps5Audio.playMove();
          setBtnIdx(1);
        } else if (action === "cross") {
          if (btnIdx === 0) openInPrimeBrowser();
          else openExternal();
        }
        return true;
      },
      [btnIdx, setOpen, openInPrimeBrowser, openExternal],
    ),
  );

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => setOpen(false)}
          className="fixed inset-0 z-[135] bg-black/72 backdrop-blur-xl flex items-center justify-center p-8"
        >
          <motion.div
            initial={{ scale: 0.92, y: 20, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.92, y: 20, opacity: 0 }}
            transition={{ type: "spring", stiffness: 340, damping: 28 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-2xl ps5-glass rounded-[36px] p-9 border border-sky-400/25 shadow-[0_28px_90px_rgba(0,0,0,0.85)]"
          >
            <div className="flex items-start gap-8">
              {/* Left: Message & PayPal buttons */}
              <div className="flex-1 space-y-4">
                <div className="inline-flex items-center gap-2 px-3 py-1 rounded-full bg-sky-500/20 border border-sky-400/35 text-xs font-semibold text-sky-200">
                  <Heart className="w-3.5 h-3.5 text-rose-400 fill-rose-400" />
                  <span>{t.donate.badge}</span>
                </div>

                <div className="flex items-center gap-3">
                  <div className="w-12 h-12 rounded-2xl bg-gradient-to-br from-[#0070ba] to-[#003087] flex items-center justify-center shadow-lg">
                    <BrandIcon idOrUrl="paypal" className="w-8 h-8" />
                  </div>
                  <div>
                    <h2 className="text-2xl font-semibold text-white">{t.donate.title}</h2>
                    <p className="text-xs text-sky-300 font-mono">paypal.me/ad1k4h</p>
                  </div>
                </div>

                <p className="text-sm text-white/75 leading-relaxed">
                  {t.donate.description}
                </p>

                <div className="pt-2 flex flex-col gap-2.5">
                  <button
                    onMouseEnter={() => setBtnIdx(0)}
                    onClick={openInPrimeBrowser}
                    className={`w-full h-12 px-5 rounded-2xl font-semibold text-sm flex items-center justify-center gap-2.5 transition cursor-pointer ${
                      btnIdx === 0
                        ? "bg-white text-slate-950 ps5-focus-ring"
                        : "bg-white/12 text-white hover:bg-white/20"
                    }`}
                  >
                    <Globe className="w-4 h-4" />
                    <span>{t.donate.openInPrimeBrowser}</span>
                  </button>

                  <button
                    onMouseEnter={() => setBtnIdx(1)}
                    onClick={openExternal}
                    className={`w-full h-12 px-5 rounded-2xl font-semibold text-sm flex items-center justify-center gap-2.5 transition cursor-pointer ${
                      btnIdx === 1
                        ? "bg-sky-400 text-slate-950 ps5-focus-ring"
                        : "bg-white/8 text-white/85 hover:bg-white/16 border border-white/12"
                    }`}
                  >
                    <ExternalLink className="w-4 h-4" />
                    <span>{t.donate.openExternal}</span>
                  </button>
                </div>
              </div>

              {/* Right: Scannable Living-Room TV QR Code */}
              <div className="w-[210px] shrink-0 flex flex-col items-center gap-3">
                <div
                  className="w-[200px] h-[200px] rounded-3xl bg-white p-3 shadow-[0_12px_40px_rgba(0,112,209,0.35)] flex items-center justify-center overflow-hidden"
                  dangerouslySetInnerHTML={{ __html: qrSvg }}
                />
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
              <span className="font-mono text-white/45">v1.1.0</span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
