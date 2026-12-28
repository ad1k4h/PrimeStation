import React, { useCallback, useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check, Clipboard, Delete, Eye, EyeOff, Globe, Trash2 } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { useConsoleInput } from "../input/controllerEngine";
import { usePrimeStore } from "../store/usePrimeStore";
import { PSButtonGlyph } from "./PS5Icons";

const EN_LOWER = [
  ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "."],
  ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p", "/", ":"],
  ["a", "s", "d", "f", "g", "h", "j", "k", "l", "_", "@", "?"],
  ["z", "x", "c", "v", "b", "n", "m", ",", "=", "&", "%", "+"],
];

const HU_LOWER = [
  ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "ö", "ü", "ó"],
  ["q", "w", "e", "r", "t", "z", "u", "i", "o", "p", "ő", "ú", "."],
  ["a", "s", "d", "f", "g", "h", "j", "k", "l", "é", "á", "ű", "/"],
  ["í", "y", "x", "c", "v", "b", "n", "m", "-", "_", ":", "?", "@"],
];

const SYMBOLS = [
  ["!", "@", "#", "$", "%", "^", "&", "*", "(", ")", "_", "+"],
  ["[", "]", "{", "}", "|", "\\", ":", ";", "\"", "'", "<", ">"],
  ["/", "?", ".", ",", "~", "`", "=", "-", "€", "£", "¥", "§"],
  ["https://", "www.", ".com", ".hu", ".org", "magnet:?", " ", " ", " ", " ", " ", " "],
];

export const VirtualKeyboard: React.FC = () => {
  const req = usePrimeStore((s) => s.virtualKeyboard);
  const close = usePrimeStore((s) => s.closeVirtualKeyboard);
  const settings = usePrimeStore((s) => s.settings);
  const t = getTranslations(settings.language);

  const [value, setValue] = useState("");
  const [layoutLang, setLayoutLang] = useState<"en" | "hu">(settings.language);
  const [shift, setShift] = useState(false);
  const [symbolMode, setSymbolMode] = useState(false);
  const [showPassword, setShowPassword] = useState(false);
  const [row, setRow] = useState(1);
  const [col, setCol] = useState(0);

  useEffect(() => {
    if (req) {
      setValue(req.initialValue || "");
      setLayoutLang(settings.language);
      setShift(false);
      setSymbolMode(false);
      setShowPassword(false);
      setRow(1);
      setCol(0);
    }
  }, [req, settings.language]);

  const rows = useMemo(() => {
    if (symbolMode) return SYMBOLS;
    const base = layoutLang === "hu" ? HU_LOWER : EN_LOWER;
    return shift ? base.map((r) => r.map((k) => k.toUpperCase())) : base;
  }, [layoutLang, shift, symbolMode]);

  const quickChips = useMemo(() => {
    if (req?.mode === "url")
      return ["https://", "www.", "google.com", "youtube.com", "twitch.tv", ".com", ".hu", ".org"];
    if (req?.mode === "magnet") return ["magnet:?xt=urn:btih:"];
    return [];
  }, [req?.mode]);

  const commit = useCallback(() => {
    if (!req) return;
    ps5Audio.playSelect();
    const cb = req.onSubmit;
    const finalVal = value;
    close();
    cb(finalVal);
  }, [req, value, close]);

  const pasteClipboard = useCallback(async () => {
    try {
      const clip = await navigator.clipboard.readText();
      if (clip) {
        ps5Audio.playSelect();
        setValue((v) => v + clip);
      }
    } catch {
      ps5Audio.playError();
    }
  }, []);

  useConsoleInput(
    100,
    Boolean(req),
    useCallback(
      (action) => {
        if (!req) return false;
        const maxRow = rows.length - 1;
        const curRowLen = rows[row]?.length ?? 12;

        if (action === "circle") {
          ps5Audio.playBack();
          close();
          return true;
        }
        if (action === "r2" || action === "options") {
          commit();
          return true;
        }
        if (action === "square") {
          ps5Audio.playKey();
          setValue((v) => v.slice(0, -1));
          return true;
        }
        if (action === "triangle") {
          ps5Audio.playKey();
          setValue((v) => v + " ");
          return true;
        }
        if (action === "l2") {
          ps5Audio.playTab();
          if (!shift && !symbolMode) setShift(true);
          else if (shift) {
            setShift(false);
            setSymbolMode(true);
          } else {
            setSymbolMode(false);
          }
          return true;
        }
        if (action === "l1" || action === "r1") {
          ps5Audio.playTab();
          setLayoutLang((l) => (l === "en" ? "hu" : "en"));
          return true;
        }
        if (action === "up") {
          ps5Audio.playMove();
          setRow((r) => {
            const next = (r - 1 + rows.length) % rows.length;
            setCol((c) => Math.min(c, rows[next].length - 1));
            return next;
          });
        } else if (action === "down") {
          ps5Audio.playMove();
          setRow((r) => {
            const next = (r + 1) % rows.length;
            setCol((c) => Math.min(c, rows[next].length - 1));
            return next;
          });
        } else if (action === "left") {
          ps5Audio.playMove();
          setCol((c) => (c - 1 + curRowLen) % curRowLen);
        } else if (action === "right") {
          ps5Audio.playMove();
          setCol((c) => (c + 1) % curRowLen);
        } else if (action === "cross") {
          const ch = rows[Math.min(row, maxRow)]?.[col];
          if (ch) {
            ps5Audio.playKey();
            setValue((v) => v + ch);
          }
        }
        return true;
      },
      [req, rows, row, col, shift, symbolMode, close, commit],
    ),
  );

  return (
    <AnimatePresence>
      {req && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          className="fixed inset-0 z-[175] bg-black/70 backdrop-blur-xl flex flex-col items-center justify-end pb-10 px-8"
        >
          <motion.div
            initial={{ y: 80, scale: 0.96 }}
            animate={{ y: 0, scale: 1 }}
            exit={{ y: 80, scale: 0.96 }}
            transition={{ type: "spring", stiffness: 360, damping: 30 }}
            className="w-full max-w-4xl ps5-glass rounded-[32px] p-7 space-y-5 shadow-[0_24px_80px_rgba(0,0,0,0.85)]"
          >
            {/* Title + Text Preview Input (also accepts physical typing if user happens to type on Mac) */}
            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <p className="text-xs uppercase tracking-[0.2em] text-sky-300 font-semibold">
                  {req.title}
                </p>
                <div className="flex items-center gap-2">
                  {req.mode === "password" && (
                    <button
                      onClick={() => setShowPassword((s) => !s)}
                      className="px-3 py-1 rounded-full bg-white/10 hover:bg-white/20 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                    >
                      {showPassword ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                      {showPassword
                        ? settings.language === "hu"
                          ? "Elrejtés"
                          : "Hide"
                        : settings.language === "hu"
                          ? "Mutatás"
                          : "Show"}
                    </button>
                  )}
                  <button
                    onClick={() => setLayoutLang((l) => (l === "en" ? "hu" : "en"))}
                    className="px-3 py-1 rounded-full bg-white/10 hover:bg-white/20 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                  >
                    <Globe className="w-3.5 h-3.5" />
                    {layoutLang.toUpperCase()}
                  </button>
                  <button
                    onClick={() => void pasteClipboard()}
                    className="px-3 py-1 rounded-full bg-white/10 hover:bg-white/20 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                  >
                    <Clipboard className="w-3.5 h-3.5" />
                    {t.keyboard.paste}
                  </button>
                  <button
                    onClick={() => setValue("")}
                    className="px-3 py-1 rounded-full bg-white/10 hover:bg-rose-500/30 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    {t.keyboard.clear}
                  </button>
                </div>
              </div>

              <div className="flex items-center gap-3">
                <input
                  type={req.mode === "password" && !showPassword ? "password" : "text"}
                  autoFocus
                  value={value}
                  onChange={(e) => setValue(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      commit();
                    } else if (e.key === "Escape") {
                      e.preventDefault();
                      close();
                    }
                  }}
                  placeholder={req.placeholder || ""}
                  className="flex-1 h-14 px-5 rounded-2xl bg-black/55 border border-white/25 text-lg text-white placeholder-white/35 focus:outline-none focus:border-sky-400"
                />
                <button
                  onClick={commit}
                  className="h-14 px-7 rounded-2xl bg-white text-slate-950 font-semibold flex items-center gap-2 hover:bg-sky-100 transition cursor-pointer"
                >
                  <Check className="w-5 h-5" />
                  <span>{t.keyboard.done}</span>
                </button>
              </div>

              {quickChips.length > 0 && (
                <div className="flex items-center gap-2 pt-1 flex-wrap">
                  {quickChips.map((chip) => (
                    <button
                      key={chip}
                      onClick={() => {
                        ps5Audio.playKey();
                        setValue((v) => v + chip);
                      }}
                      className="px-3 py-1 rounded-full bg-sky-500/18 border border-sky-400/35 text-xs text-sky-200 hover:bg-sky-500/30 cursor-pointer"
                    >
                      {chip}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {/* Controller Key Matrix */}
            <div className="space-y-2">
              {rows.map((r, rIdx) => (
                <div key={rIdx} className="grid gap-1.5" style={{ gridTemplateColumns: `repeat(${r.length}, minmax(0, 1fr))` }}>
                  {r.map((keyChar, cIdx) => {
                    const active = rIdx === row && cIdx === col;
                    return (
                      <button
                        key={`${rIdx}-${cIdx}`}
                        onMouseEnter={() => {
                          setRow(rIdx);
                          setCol(cIdx);
                        }}
                        onClick={() => {
                          ps5Audio.playKey();
                          setValue((v) => v + keyChar);
                        }}
                        className={`h-12 rounded-xl text-base font-medium transition cursor-pointer ${
                          active
                            ? "bg-white text-slate-950 font-bold ps5-focus-ring scale-105 z-10"
                            : "bg-white/10 text-white hover:bg-white/20"
                        }`}
                      >
                        {keyChar === " " ? "␣" : keyChar}
                      </button>
                    );
                  })}
                </div>
              ))}
            </div>

            {/* Action & Prompt Footer */}
            <div className="flex items-center justify-between pt-2 border-t border-white/10 text-xs text-white/75">
              <div className="flex items-center gap-4">
                <button
                  onClick={() => setValue((v) => v + " ")}
                  className="flex items-center gap-1.5 hover:text-white cursor-pointer"
                >
                  <PSButtonGlyph button="triangle" />
                  <span>{t.hints.space}</span>
                </button>
                <button
                  onClick={() => setValue((v) => v.slice(0, -1))}
                  className="flex items-center gap-1.5 hover:text-white cursor-pointer"
                >
                  <PSButtonGlyph button="square" />
                  <Delete className="w-3.5 h-3.5" />
                  <span>{t.hints.backspace}</span>
                </button>
                <button
                  onClick={() => setSymbolMode((s) => !s)}
                  className="flex items-center gap-1.5 hover:text-white cursor-pointer"
                >
                  <PSButtonGlyph button="l2" />
                  <span>{t.hints.shift}</span>
                </button>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="l1" />
                  <span>{t.keyboard.langToggle}</span>
                </span>
              </div>

              <div className="flex items-center gap-4">
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="r2" />
                  <span>{t.hints.submit}</span>
                </span>
                <span className="flex items-center gap-1.5">
                  <PSButtonGlyph button="circle" />
                  <span>{t.common.cancel}</span>
                </span>
              </div>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
