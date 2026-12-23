import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { motion } from "framer-motion";
import { ArrowLeft, Download, Gamepad2, Globe, Keyboard, Search } from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { controllerBus, useConsoleInput } from "../input/controllerEngine";
import { resolveAssetUrl } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { BottomHintBar } from "./BottomHintBar";
import { PSButtonGlyph, SourceBadge } from "./PS5Icons";

export const SearchOverlay: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const games = usePrimeStore((s) => s.games);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const launchGame = usePrimeStore((s) => s.launchGame);
  const openBrowserWithUrl = usePrimeStore((s) => s.openBrowserWithUrl);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);

  const t = getTranslations(settings.language);
  const [query, setQuery] = useState("");
  const [selectedIdx, setSelectedIdx] = useState(0);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const cardRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const lastMouse = useRef({ x: -1, y: -1 });

  const matchingGames = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = games.filter((g) => !g.hidden);
    if (!q) return list.slice(0, 12);
    return list.filter(
      (g) =>
        g.title.toLowerCase().includes(q) ||
        g.genres.some((gen) => gen.toLowerCase().includes(q)),
    );
  }, [games, query]);

  const openSearchKeyboard = useCallback(() => {
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title: t.common.search,
      initialValue: query,
      placeholder: t.search.placeholder,
      onSubmit: (val) => {
        setQuery(val);
        setSelectedIdx(0);
      },
    });
  }, [openVirtualKeyboard, t, query]);

  const lastScrollTs = useRef(0);

  useEffect(() => {
    const el = cardRefs.current[selectedIdx];
    if (!el) return;
    const now = performance.now();
    const rapid = now - lastScrollTs.current < 260;
    lastScrollTs.current = now;
    el.scrollIntoView({ behavior: rapid ? "auto" : "smooth", block: "nearest" });
  }, [selectedIdx, query]);

  useEffect(() => {
    return controllerBus.subscribeSticks((st) => {
      if (activeScreen !== "search" || controlCenterOpen || virtualKeyboard || !scrollRef.current) {
        return;
      }
      if (Math.abs(st.ry) > 0.36 && Math.abs(st.ry) > Math.abs(st.rx) * 1.15) {
        scrollRef.current.scrollTop += st.ry * 20;
      }
    });
  }, [activeScreen, controlCenterOpen, virtualKeyboard]);

  useConsoleInput(
    10,
    activeScreen === "search" && !controlCenterOpen && !virtualKeyboard,
    useCallback(
      (action) => {
        if (action === "circle") {
          ps5Audio.playBack();
          setActiveScreen("home");
          return true;
        }
        if (action === "triangle") {
          openSearchKeyboard();
          return true;
        }
        if (action === "right") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.min(Math.max(0, matchingGames.length - 1), i + 1));
        } else if (action === "left") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.max(0, i - 1));
        } else if (action === "down") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.min(Math.max(0, matchingGames.length - 1), i + 5));
        } else if (action === "up") {
          ps5Audio.playMove();
          setSelectedIdx((i) => Math.max(0, i - 5));
        } else if (action === "cross" && matchingGames[selectedIdx]) {
          void launchGame(matchingGames[selectedIdx].id);
        }
        return true;
      },
      [matchingGames, selectedIdx, setActiveScreen, openSearchKeyboard, launchGame],
    ),
  );

  return (
    <motion.div
      initial={{ opacity: 0, y: 18 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 14 }}
      className="relative z-20 flex flex-col h-full w-full px-10 pt-7 pb-16"
    >
      <div className="flex items-center gap-4 mb-7">
        <button
          onClick={() => {
            ps5Audio.playBack();
            setActiveScreen("home");
          }}
          className="w-11 h-11 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center transition cursor-pointer"
        >
          <ArrowLeft className="w-5 h-5" />
        </button>

        <div className="flex-1 flex items-center gap-3 h-14 px-5 rounded-full ps5-glass border border-white/20">
          <Search className="w-5 h-5 text-sky-300" />
          <input
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIdx(0);
            }}
            placeholder={t.search.placeholder}
            className="flex-1 bg-transparent text-base text-white placeholder-white/40 focus:outline-none"
          />
          <button
            onClick={openSearchKeyboard}
            className="px-4 py-1.5 rounded-full bg-white/12 hover:bg-white/22 text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            <PSButtonGlyph button="triangle" />
            <Keyboard className="w-3.5 h-3.5" />
            <span>{t.hints.keyboard}</span>
          </button>
        </div>
      </div>

      <div ref={scrollRef} className="flex-1 overflow-y-auto no-scrollbar space-y-8 pb-20">
        {/* Quick System Shortcuts */}
        <div className="flex items-center gap-3 flex-wrap">
          {query.trim() && (
            <button
              onClick={() => openBrowserWithUrl(query.trim())}
              className="px-5 py-3 rounded-2xl bg-sky-500/25 border border-sky-400/40 text-sky-100 text-sm font-semibold flex items-center gap-2.5 cursor-pointer"
            >
              <Globe className="w-4 h-4" />
              <span>
                {t.search.webSearch}: “{query.trim()}”
              </span>
            </button>
          )}
          <button
            onClick={() => setActiveScreen("browser")}
            className="px-5 py-3 rounded-2xl bg-white/8 hover:bg-white/16 text-sm font-medium flex items-center gap-2.5 cursor-pointer"
          >
            <Globe className="w-4 h-4 text-sky-300" />
            <span>{t.media.primeBrowserTitle}</span>
          </button>
          <button
            onClick={() => setActiveScreen("torrents")}
            className="px-5 py-3 rounded-2xl bg-white/8 hover:bg-white/16 text-sm font-medium flex items-center gap-2.5 cursor-pointer"
          >
            <Download className="w-4 h-4 text-rose-400" />
            <span>{t.media.transmissionTitle}</span>
          </button>
        </div>

        {/* Matching Games */}
        <div className="space-y-4">
          <h2 className="text-sm font-semibold uppercase tracking-[0.2em] text-white/55">
            {t.search.gamesSection} ({matchingGames.length})
          </h2>

          {matchingGames.length === 0 ? (
            <p className="text-sm text-white/50">{t.search.noResults}</p>
          ) : (
            <div className="grid grid-cols-5 gap-5">
              {matchingGames.map((g, idx) => {
                const cover = resolveAssetUrl(g.coverPath) || resolveAssetUrl(g.heroPath);
                const focused = idx === selectedIdx;
                return (
                  <button
                    key={g.id}
                    ref={(el) => {
                      cardRefs.current[idx] = el;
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
                    onClick={() => void launchGame(g.id)}
                    className={`relative aspect-[2/3] rounded-2xl overflow-hidden text-left transition cursor-pointer ${
                      focused ? "ps5-focus-ring scale-[1.03]" : "border border-white/12 opacity-85"
                    }`}
                    style={{ background: `linear-gradient(145deg, ${g.accentColor}88, #080d1a)` }}
                  >
                    {cover ? (
                      <img src={cover} alt={g.title} className="w-full h-full object-cover" />
                    ) : (
                      <div className="w-full h-full flex flex-col items-center justify-center p-4 text-center">
                        <Gamepad2 className="w-9 h-9 text-white/55 mb-2" />
                        <span className="text-sm font-semibold">{g.title}</span>
                      </div>
                    )}
                    <div className="absolute inset-x-0 bottom-0 p-3 bg-gradient-to-t from-black/95 to-transparent">
                      <SourceBadge source={g.source} compact />
                      <p className="text-sm font-semibold text-white truncate mt-1">{g.title}</p>
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </div>

      <BottomHintBar
        hints={[
          { button: "cross", label: t.common.play },
          { button: "triangle", label: t.hints.keyboard },
          { button: "circle", label: t.hints.back },
        ]}
      />
    </motion.div>
  );
};
