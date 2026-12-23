import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertTriangle,
  Check,
  Database,
  Gamepad2,
  Keyboard,
  Loader2,
  Search,
  Sparkles,
  X,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { controllerBus, useConsoleInput } from "../input/controllerEngine";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import type { MetadataCandidate } from "../types";
import { PSButtonGlyph } from "./PS5Icons";

const PROVIDER_META: Record<string, { label: string; cls: string }> = {
  steam: {
    label: "Steam",
    cls: "bg-sky-500/20 border-sky-400/40 text-sky-200",
  },
  epic: {
    label: "Epic Games",
    cls: "bg-violet-500/20 border-violet-400/40 text-violet-200",
  },
  gog: {
    label: "GOG",
    cls: "bg-fuchsia-500/20 border-fuchsia-400/40 text-fuchsia-200",
  },
};

export const MetadataPickerModal: React.FC = () => {
  const req = usePrimeStore((s) => s.metadataPicker);
  const close = usePrimeStore((s) => s.closeMetadataPicker);
  const applyGameMetadataMatch = usePrimeStore((s) => s.applyGameMetadataMatch);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const settings = usePrimeStore((s) => s.settings);
  const t = getTranslations(settings.language);

  const [query, setQuery] = useState("");
  const [results, setResults] = useState<MetadataCandidate[]>([]);
  const [loading, setLoading] = useState(false);
  const [applyingId, setApplyingId] = useState<string | null>(null);
  const [selectedIdx, setSelectedIdx] = useState(0);

  const listRef = useRef<HTMLDivElement | null>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const lastScrollTs = useRef(0);
  const lastMouse = useRef({ x: -1, y: -1 });

  const runSearch = useCallback(async (term: string) => {
    const clean = term.trim();
    if (!clean) {
      setResults([]);
      return;
    }
    setLoading(true);
    setSelectedIdx(0);
    try {
      if (isTauriRuntime()) {
        const list = await api.searchGameMetadata(clean);
        setResults(list);
      } else {
        // Preview mode mock so UI can be tested in browser
        setResults([
          {
            provider: "steam",
            externalId: "3008130",
            title: "Dying Light: The Beast",
            coverUrl:
              "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3008130/05b270c6a7ea4f3afc5adf92bfb35501e46e7b6a/capsule_231x87.jpg",
            heroUrl: null,
            releaseDate: "2025",
            developer: "Techland",
            score: 150,
          },
          {
            provider: "steam",
            externalId: "3357650",
            title: "PRAGMATA",
            coverUrl:
              "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/3357650/3e7cf55cf72a980ac94cf45d4212e8f0cb566f7f/capsule_231x87.jpg",
            heroUrl: null,
            releaseDate: "2026",
            developer: "CAPCOM Co., Ltd.",
            score: 120,
          },
        ]);
      }
    } catch (e) {
      console.error("searchGameMetadata failed:", e);
      setResults([]);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (req) {
      setQuery(req.initialQuery);
      setApplyingId(null);
      void runSearch(req.initialQuery);
    } else {
      setResults([]);
      setApplyingId(null);
    }
  }, [req, runSearch]);

  useEffect(() => {
    const el = itemRefs.current[selectedIdx];
    if (!el) return;
    const now = performance.now();
    const rapid = now - lastScrollTs.current < 260;
    lastScrollTs.current = now;
    el.scrollIntoView({ behavior: rapid ? "auto" : "smooth", block: "nearest" });
  }, [selectedIdx, results]);

  useEffect(() => {
    return controllerBus.subscribeSticks((st) => {
      if (!req || virtualKeyboard || !listRef.current) return;
      if (Math.abs(st.ry) > 0.36 && Math.abs(st.ry) > Math.abs(st.rx) * 1.15) {
        listRef.current.scrollTop += st.ry * 20;
      }
    });
  }, [req, virtualKeyboard]);

  const handleOpenKeyboard = useCallback(() => {
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title: t.metadataPicker.title,
      initialValue: query,
      placeholder: t.metadataPicker.searchPlaceholder,
      onSubmit: (val) => {
        setQuery(val);
        void runSearch(val);
      },
    });
  }, [openVirtualKeyboard, t.metadataPicker.title, t.metadataPicker.searchPlaceholder, query, runSearch]);

  const handleSelectCandidate = useCallback(
    async (cand: MetadataCandidate) => {
      if (!req || applyingId) return;
      ps5Audio.playSelect();

      if (req.onSelectCandidate) {
        const cb = req.onSelectCandidate;
        close();
        cb(cand);
        return;
      }

      if (req.gameId) {
        setApplyingId(`${cand.provider}:${cand.externalId}`);
        try {
          await applyGameMetadataMatch(req.gameId, cand);
          close();
        } finally {
          setApplyingId(null);
        }
      }
    },
    [req, applyingId, close, applyGameMetadataMatch],
  );

  useConsoleInput(
    86,
    Boolean(req) && !virtualKeyboard,
    useCallback(
      (action) => {
        if (!req || applyingId) return true;
        if (action === "circle") {
          ps5Audio.playBack();
          close();
          return true;
        }
        if (action === "triangle") {
          handleOpenKeyboard();
          return true;
        }
        if (action === "up") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.max(0, i - 1));
        } else if (action === "down") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.min(Math.max(0, results.length - 1), i + 1));
        } else if (action === "cross") {
          const picked = results[selectedIdx];
          if (picked) {
            void handleSelectCandidate(picked);
          } else {
            handleOpenKeyboard();
          }
        }
        return true;
      },
      [req, applyingId, close, handleOpenKeyboard, results, selectedIdx, handleSelectCandidate],
    ),
  );

  return (
    <AnimatePresence>
      {req && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => !applyingId && close()}
          className="fixed inset-0 z-[148] bg-black/78 backdrop-blur-xl flex items-center justify-center p-8"
        >
          <motion.div
            initial={{ scale: 0.93, y: 18, opacity: 0 }}
            animate={{ scale: 1, y: 0, opacity: 1 }}
            exit={{ scale: 0.93, y: 18, opacity: 0 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-4xl h-[82vh] ps5-glass rounded-[32px] p-7 flex flex-col border border-white/15 shadow-[0_28px_90px_rgba(0,0,0,0.88)]"
          >
            {/* Header */}
            <div className="flex items-start justify-between gap-4 mb-4">
              <div className="flex items-center gap-3.5">
                <div className="w-12 h-12 rounded-2xl bg-sky-500/20 border border-sky-400/35 flex items-center justify-center text-sky-300 shrink-0">
                  <Database className="w-6 h-6" />
                </div>
                <div>
                  <h2 className="text-2xl font-semibold text-white">{t.metadataPicker.title}</h2>
                  <p className="text-xs text-white/60 mt-1 max-w-2xl leading-relaxed">
                    {t.metadataPicker.subtitle}
                  </p>
                </div>
              </div>
              <button
                onClick={() => !applyingId && close()}
                className="w-10 h-10 rounded-full bg-white/10 hover:bg-white hover:text-slate-950 flex items-center justify-center transition cursor-pointer shrink-0"
              >
                <X className="w-5 h-5" />
              </button>
            </div>

            {/* Uncertain Match Notice */}
            {req.uncertain && (
              <div className="mb-4 px-4 py-3 rounded-2xl bg-amber-500/15 border border-amber-400/35 text-amber-200 text-xs flex items-center gap-2.5">
                <AlertTriangle className="w-4 h-4 shrink-0 text-amber-300" />
                <span>{t.metadataPicker.uncertainHint}</span>
              </div>
            )}

            {/* Fault-Tolerant Search Bar */}
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void runSearch(query);
              }}
              className="flex items-center gap-2.5 mb-5"
            >
              <div className="relative flex-1">
                <Search className="w-4 h-4 text-white/45 absolute left-4 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={t.metadataPicker.searchPlaceholder}
                  className="w-full h-12 pl-11 pr-4 rounded-2xl bg-black/50 border border-white/20 text-sm text-white placeholder:text-white/35 focus:outline-none focus:border-sky-400"
                />
              </div>
              <button
                type="button"
                onClick={handleOpenKeyboard}
                className="h-12 px-4 rounded-2xl bg-white/10 hover:bg-white/20 text-white text-xs font-semibold flex items-center gap-2 cursor-pointer transition shrink-0"
              >
                <PSButtonGlyph button="triangle" />
                <Keyboard className="w-4 h-4" />
                <span>{t.hints.keyboard}</span>
              </button>
              <button
                type="submit"
                disabled={loading || !query.trim()}
                className="h-12 px-6 rounded-2xl bg-white text-slate-950 hover:bg-sky-100 text-xs font-semibold flex items-center gap-2 disabled:opacity-40 cursor-pointer transition shrink-0"
              >
                {loading ? (
                  <Loader2 className="w-4 h-4 animate-spin" />
                ) : (
                  <Search className="w-4 h-4" />
                )}
                <span>{t.metadataPicker.searchBtn}</span>
              </button>
            </form>

            {/* Results List */}
            <div ref={listRef} className="flex-1 overflow-y-auto no-scrollbar space-y-2.5 p-3">
              {applyingId ? (
                <div className="h-full flex flex-col items-center justify-center gap-3 text-sky-200">
                  <Loader2 className="w-9 h-9 animate-spin text-sky-400" />
                  <p className="text-sm font-medium">{t.metadataPicker.applying}</p>
                </div>
              ) : loading ? (
                <div className="h-full flex flex-col items-center justify-center gap-3 text-white/60">
                  <Loader2 className="w-8 h-8 animate-spin text-sky-300" />
                  <p className="text-sm">{t.metadataPicker.searching}</p>
                </div>
              ) : results.length === 0 ? (
                <div className="h-full flex flex-col items-center justify-center text-center gap-3 text-white/55 px-6">
                  <Gamepad2 className="w-10 h-10 opacity-45" />
                  <p className="text-sm max-w-md">{t.metadataPicker.noResults}</p>
                </div>
              ) : (
                results.map((cand, idx) => {
                  const focused = idx === selectedIdx;
                  const prov = PROVIDER_META[cand.provider] ?? {
                    label: cand.provider.toUpperCase(),
                    cls: "bg-white/15 border-white/25 text-white/80",
                  };
                  return (
                    <button
                      key={`${cand.provider}:${cand.externalId}`}
                      ref={(el) => {
                        itemRefs.current[idx] = el;
                      }}
                      onMouseMove={(e) => {
                        if (
                          Math.abs(e.clientX - lastMouse.current.x) > 4 ||
                          Math.abs(e.clientY - lastMouse.current.y) > 4
                        ) {
                          lastMouse.current = { x: e.clientX, y: e.clientY };
                          if (selectedIdx !== idx) setSelectedIdx(idx);
                        }
                      }}
                      onClick={() => void handleSelectCandidate(cand)}
                      className={`w-full p-3 rounded-2xl flex items-center gap-4 text-left transition cursor-pointer ${
                        focused
                          ? "bg-white text-slate-950 ps5-focus-ring"
                          : "bg-white/6 text-white hover:bg-white/14 border border-white/8"
                      }`}
                    >
                      {/* Thumbnail preview */}
                      <div className="w-32 h-14 rounded-xl overflow-hidden bg-slate-900/90 border border-white/15 shrink-0 flex items-center justify-center">
                        {cand.coverUrl ? (
                          <img
                            src={resolveAssetUrl(cand.coverUrl) || cand.coverUrl}
                            alt={cand.title}
                            className="w-full h-full object-cover"
                            loading="lazy"
                          />
                        ) : (
                          <Gamepad2 className="w-6 h-6 text-white/35" />
                        )}
                      </div>

                      {/* Official Title & Metadata */}
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2 flex-wrap">
                          <span className="text-base font-semibold truncate">{cand.title}</span>
                          {idx === 0 && cand.score >= 80 && (
                            <span
                              className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[10px] font-bold uppercase tracking-wider ${
                                focused
                                  ? "bg-sky-600 text-white"
                                  : "bg-emerald-500/20 border border-emerald-400/35 text-emerald-300"
                              }`}
                            >
                              <Sparkles className="w-2.5 h-2.5" />
                              {t.metadataPicker.bestMatch}
                            </span>
                          )}
                        </div>
                        <div className="flex items-center gap-2 mt-1 text-xs flex-wrap">
                          <span
                            className={`px-2 py-0.5 rounded-md text-[10px] font-semibold border ${
                              focused
                                ? "bg-slate-900/10 border-slate-900/20 text-slate-800"
                                : prov.cls
                            }`}
                          >
                            {prov.label}
                          </span>
                          <span className={focused ? "text-slate-600 font-mono" : "text-white/45 font-mono"}>
                            ID: {cand.externalId}
                          </span>
                          {cand.developer && (
                            <span className={focused ? "text-slate-700" : "text-white/60"}>
                              • {cand.developer}
                            </span>
                          )}
                          {cand.releaseDate && (
                            <span className={focused ? "text-slate-600" : "text-white/50"}>
                              • {cand.releaseDate}
                            </span>
                          )}
                        </div>
                      </div>

                      {/* Select Pill */}
                      <div
                        className={`px-3.5 py-2 rounded-full text-xs font-semibold flex items-center gap-1.5 shrink-0 ${
                          focused
                            ? "bg-slate-950 text-white"
                            : "bg-white/10 text-white/80"
                        }`}
                      >
                        <Check className="w-3.5 h-3.5" />
                        <span>{t.metadataPicker.chooseBtn}</span>
                      </div>
                    </button>
                  );
                })
              )}
            </div>

            {/* Bottom Console Hint Row */}
            <div className="mt-4 pt-3 border-t border-white/10 flex items-center justify-between text-xs text-white/55">
              <div className="flex items-center gap-4">
                <span className="inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="cross" />
                  <span>{t.metadataPicker.chooseBtn}</span>
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="triangle" />
                  <span>{t.hints.keyboard}</span>
                </span>
                <span className="inline-flex items-center gap-1.5">
                  <PSButtonGlyph button="circle" />
                  <span>{t.common.close}</span>
                </span>
              </div>
              <span className="text-[11px] font-mono text-white/40">
                Steam • Epic Games • GOG
              </span>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};
