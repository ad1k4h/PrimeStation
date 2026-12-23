import React, { useCallback, useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import {
  ArrowLeft,
  ArrowRight,
  Bookmark,
  Globe,
  Home,
  Keyboard,
  LayoutGrid,
  Power,
  RotateCw,
  Search,
  X,
} from "lucide-react";
import { ps5Audio } from "../audio/ps5Audio";
import { getTranslations } from "../i18n";
import { controllerBus, useConsoleInput } from "../input/controllerEngine";
import {
  activateSpatialFocus,
  clearSpatialFocus,
  focusFirstIn,
  moveSpatialFocus,
} from "../input/spatialNav";
import { api, isTauriRuntime, safeListen } from "../lib/tauri";
import { usePrimeStore } from "../store/usePrimeStore";
import { BottomHintBar } from "./BottomHintBar";
import { BrandIcon } from "./BrandIcons";
import { PSButtonGlyph } from "./PS5Icons";

export const BrowserScreen: React.FC = () => {
  const settings = usePrimeStore((s) => s.settings);
  const bookmarks = usePrimeStore((s) => s.bookmarks);
  const activeScreen = usePrimeStore((s) => s.activeScreen);
  const setActiveScreen = usePrimeStore((s) => s.setActiveScreen);
  const browserInitialUrl = usePrimeStore((s) => s.browserInitialUrl);
  const browserCurrentUrl = usePrimeStore((s) => s.browserCurrentUrl);
  const setBrowserCurrentUrl = usePrimeStore((s) => s.setBrowserCurrentUrl);
  const setBrowserRunning = usePrimeStore((s) => s.setBrowserRunning);
  const closeBrowserApp = usePrimeStore((s) => s.closeBrowserApp);
  const openPowerMenu = usePrimeStore((s) => s.openPowerMenu);
  const openVirtualKeyboard = usePrimeStore((s) => s.openVirtualKeyboard);
  const controlCenterOpen = usePrimeStore((s) => s.controlCenterOpen);
  const pendingTorrentImport = usePrimeStore((s) => s.pendingTorrentImport);
  const virtualKeyboard = usePrimeStore((s) => s.virtualKeyboard);
  const fileBrowser = usePrimeStore((s) => s.fileBrowser);

  const t = getTranslations(settings.language);
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const toolbarRef = useRef<HTMLDivElement | null>(null);

  const [showQuickDial, setShowQuickDial] = useState(!browserInitialUrl && !browserCurrentUrl);
  const [focusZone, setFocusZone] = useState<"toolbar" | "content">("content");
  const [dialIndex, setDialIndex] = useState(0);
  const [urlInput, setUrlInput] = useState(browserCurrentUrl || browserInitialUrl || "");
  const [pageLoading, setPageLoading] = useState(false);
  const [pageError, setPageError] = useState<string | null>(null);

  // Listen to native WebView2 page load lifecycle (Started / Finished / Error)
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void safeListen<{ status: string; url: string; error?: string | null }>(
      "browser-load-state",
      (payload) => {
        if (payload.status === "started") {
          setPageLoading(true);
          setPageError(null);
        } else if (payload.status === "finished") {
          setPageLoading(false);
          setPageError(null);
        } else if (payload.status === "error") {
          setPageLoading(false);
          setPageError(payload.error || "Failed to load webpage.");
        }
      },
    ).then((u) => {
      unlisten = u;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  // Sync spatial focus ring whenever entering/leaving the Browser Top Toolbar
  useEffect(() => {
    if (focusZone === "toolbar") {
      focusFirstIn(toolbarRef.current, true);
      const id = window.setTimeout(() => focusFirstIn(toolbarRef.current, true), 45);
      return () => window.clearTimeout(id);
    } else {
      clearSpatialFocus(toolbarRef.current);
    }
  }, [focusZone]);

  const overlaysBlocking =
    controlCenterOpen ||
    Boolean(pendingTorrentImport) ||
    Boolean(virtualKeyboard) ||
    Boolean(fileBrowser);

  const getViewportRect = useCallback(() => {
    const rect = viewportRef.current?.getBoundingClientRect();
    const fallbackW = Math.max(320, window.innerWidth);
    const fallbackH = Math.max(240, window.innerHeight - 122);
    if (!rect || rect.width < 100 || rect.height < 100) {
      return { x: 0, y: 78, width: fallbackW, height: fallbackH };
    }
    return {
      x: Math.max(0, Math.round(rect.left)),
      y: Math.max(0, Math.round(rect.top)),
      width: Math.max(320, Math.round(rect.width)),
      height: Math.max(200, Math.round(rect.height)),
    };
  }, []);

  const navigateTo = useCallback(
    async (rawUrl: string) => {
      if (!rawUrl.trim()) return;
      setShowQuickDial(false);
      setPageLoading(true);
      setPageError(null);
      setUrlInput(rawUrl);
      setBrowserCurrentUrl(rawUrl);
      setBrowserRunning(true);
      if (isTauriRuntime()) {
        const rect = getViewportRect();
        try {
          const finalUrl = await api.browserOpen(
            rawUrl,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
          );
          setUrlInput(finalUrl);
          setBrowserCurrentUrl(finalUrl);
          // Re-assert bounds & visibility once WebView2 settles so Z-order on Windows is 100% on top!
          window.setTimeout(() => {
            const latest = getViewportRect();
            void api.browserSetBounds(latest.x, latest.y, latest.width, latest.height);
            void api.browserSetVisible(true);
          }, 150);
        } catch (e) {
          const msg = String(e);
          console.error("browserOpen failed:", msg);
          setPageLoading(false);
          setPageError(msg);
          void api.logFrontendEvent("ERROR", "browser", `browserOpen failed (${rawUrl}): ${msg}`);
        }
      } else {
        setPageLoading(false);
      }
    },
    [getViewportRect, setBrowserCurrentUrl, setBrowserRunning],
  );

  // Sync URL displayed in bar when Rust reports external page navigation
  useEffect(() => {
    if (browserCurrentUrl) {
      setUrlInput(browserCurrentUrl);
    }
  }, [browserCurrentUrl]);

  // Open initial URL if launched from Media tab or Search
  useEffect(() => {
    if (browserInitialUrl) {
      void navigateTo(browserInitialUrl);
    }
  }, [browserInitialUrl, navigateTo]);

  // Keep native child WebView bounds synced to viewport container & visibility synced with overlays
  useEffect(() => {
    if (!isTauriRuntime()) return;

    const syncBounds = () => {
      if (showQuickDial || overlaysBlocking || activeScreen !== "browser") {
        void api.browserSetVisible(false);
        return;
      }
      const rect = getViewportRect();
      void api.browserSetBounds(rect.x, rect.y, rect.width, rect.height);
      void api.browserSetVisible(true);
    };

    syncBounds();
    const ro = new ResizeObserver(syncBounds);
    if (viewportRef.current) ro.observe(viewportRef.current);
    window.addEventListener("resize", syncBounds);

    return () => {
      ro.disconnect();
      window.removeEventListener("resize", syncBounds);
      void api.browserSetVisible(false);
    };
  }, [showQuickDial, overlaysBlocking, activeScreen, getViewportRect]);

  // DualSense Right Stick & Touchpad -> smooth virtual cursor + L2/R2 smooth scroll inside webpage
  useEffect(() => {
    if (activeScreen !== "browser" || showQuickDial || overlaysBlocking || !isTauriRuntime()) {
      return;
    }

    const unsubSticks = controllerBus.subscribeSticks((st) => {
      if (Math.abs(st.rx) > 0.16 || Math.abs(st.ry) > 0.16) {
        void api.browserControllerAction("move", st.rx * 18, st.ry * 18);
      }
      if (st.r2 > 0.2) {
        void api.browserControllerAction("scroll", 0, st.r2 * 42);
      } else if (st.l2 > 0.2) {
        void api.browserControllerAction("scroll", 0, -st.l2 * 42);
      }
    });

    const unsubTouch = controllerBus.subscribeTouch((tp) => {
      if (!settings.dualsense.touchpadMouseEnabled) return;
      if (tp.active && (Math.abs(tp.dx) > 1 || Math.abs(tp.dy) > 1)) {
        void api.browserControllerAction("move", tp.dx * 0.9, tp.dy * 0.9);
      }
    });

    return () => {
      unsubSticks();
      unsubTouch();
    };
  }, [activeScreen, showQuickDial, overlaysBlocking, settings.dualsense.touchpadMouseEnabled]);

  const openAddressKeyboard = useCallback(() => {
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title: t.browser.addressPlaceholder,
      initialValue: urlInput,
      placeholder: "https://www.youtube.com",
      mode: "url",
      onSubmit: (val) => {
        void navigateTo(val);
      },
    });
  }, [openVirtualKeyboard, t.browser.addressPlaceholder, urlInput, navigateTo]);

  const openPageTypeKeyboard = useCallback(() => {
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title: t.browser.typeIntoInput,
      initialValue: "",
      placeholder: t.search.placeholder,
      onSubmit: (val) => {
        if (isTauriRuntime()) {
          void api.browserControllerAction("type", 0, 0, val);
        }
      },
    });
  }, [openVirtualKeyboard, t.browser.typeIntoInput, t.search.placeholder]);

  const toggleBookmark = useCallback(async () => {
    if (!urlInput || !isTauriRuntime()) return;
    ps5Audio.playSelect();
    const exists = bookmarks.some((b) => b.url === urlInput);
    const updated = exists
      ? bookmarks.filter((b) => b.url !== urlInput)
      : [
          ...bookmarks,
          {
            id: `bm-${Date.now()}`,
            title: urlInput.replace(/^https?:\/\/(www\.)?/, "").split("/")[0],
            url: urlInput,
            category: "web",
            accent: "#0070d1",
          },
        ];
    await api.saveBookmarks(updated);
    usePrimeStore.setState({ bookmarks: updated });
  }, [urlInput, bookmarks]);

  const isBookmarked = bookmarks.some((b) => b.url === urlInput);

  useConsoleInput(
    10,
    activeScreen === "browser" && !overlaysBlocking,
    useCallback(
      (action) => {
        // 1. TOP TOOLBAR ZONE (100% DualSense / Controller accessible — Home, Back, Forward, Reload, URL, Type, Bookmark, Quick Dial, Close Browser, Power!)
        if (focusZone === "toolbar") {
          if (action === "left" || action === "right") {
            moveSpatialFocus(toolbarRef.current, action);
            return true;
          }
          if (action === "down" || action === "circle" || action === "options" || action === "create") {
            ps5Audio.playMove();
            setFocusZone("content");
            return true;
          }
          if (action === "cross") {
            activateSpatialFocus(toolbarRef.current);
            return true;
          }
          return true;
        }

        // 2. QUICK DIAL BOOKMARKS ZONE
        if (showQuickDial) {
          if (action === "circle") {
            ps5Audio.playBack();
            if (browserCurrentUrl) setShowQuickDial(false);
            else setActiveScreen("home");
            return true;
          }
          if (action === "options" || action === "create") {
            ps5Audio.playMove();
            setFocusZone("toolbar");
            return true;
          }
          if (action === "triangle") {
            openAddressKeyboard();
            return true;
          }
          if (action === "right") {
            ps5Audio.playMove();
            setDialIndex((i) => Math.min(bookmarks.length - 1, i + 1));
          } else if (action === "left") {
            ps5Audio.playMove();
            setDialIndex((i) => Math.max(0, i - 1));
          } else if (action === "down") {
            ps5Audio.playMove();
            setDialIndex((i) => Math.min(bookmarks.length - 1, i + 4));
          } else if (action === "up") {
            ps5Audio.playMove();
            if (dialIndex < 4) {
              // Pressing Up from top row of Quick Dial jumps seamlessly into the Top Toolbar!
              setFocusZone("toolbar");
            } else {
              setDialIndex((i) => Math.max(0, i - 4));
            }
          } else if (action === "cross") {
            const bm = bookmarks[dialIndex];
            if (bm) {
              ps5Audio.playSelect();
              void navigateTo(bm.url);
            }
          }
          return true;
        }

        // 3. LIVE EMBEDDED WEBPAGE MODE
        // Press UP, OPTIONS, or CREATE anytime to jump directly UP into the Top Toolbar (no mouse needed ever!)
        if (action === "up" || action === "options" || action === "create") {
          ps5Audio.playMove();
          setFocusZone("toolbar");
        } else if (action === "cross" || action === "touchpad") {
          ps5Audio.playSelect();
          if (isTauriRuntime()) void api.browserControllerAction("click");
        } else if (action === "l1") {
          ps5Audio.playMove();
          if (isTauriRuntime()) void api.browserGoBack();
        } else if (action === "r1") {
          ps5Audio.playMove();
          if (isTauriRuntime()) void api.browserGoForward();
        } else if (action === "square") {
          openAddressKeyboard();
        } else if (action === "triangle") {
          openPageTypeKeyboard();
        } else if (action === "down") {
          if (isTauriRuntime()) void api.browserControllerAction("scroll", 0, 160);
        } else if (action === "circle") {
          ps5Audio.playBack();
          setActiveScreen("home");
        }
        return true;
      },
      [
        focusZone,
        showQuickDial,
        browserCurrentUrl,
        bookmarks,
        dialIndex,
        setActiveScreen,
        openAddressKeyboard,
        openPageTypeKeyboard,
        navigateTo,
      ],
    ),
  );

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      className="relative z-20 flex flex-col h-full w-full bg-[#070b14]"
    >
      {/* Sleek PS5 Frosted Browser Top Chrome (100% DualSense Navigable via OPTIONS or Up from Quick Dial!) */}
      <div
        ref={toolbarRef}
        className={`h-[78px] px-6 py-2 flex items-center gap-3 bg-[#0a101e]/95 border-b shrink-0 transition ${
          focusZone === "toolbar"
            ? "border-sky-400/75 shadow-[0_6px_30px_rgba(56,189,248,0.22)]"
            : "border-white/12"
        }`}
      >
        <button
          onClick={() => {
            ps5Audio.playBack();
            setActiveScreen("home");
          }}
          className="w-10 h-10 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center transition cursor-pointer"
          title={t.controlCenter.home}
        >
          <Home className="w-4 h-4" />
        </button>

        <div className="flex items-center gap-1.5">
          <button
            onClick={() => isTauriRuntime() && void api.browserGoBack()}
            className="w-9 h-9 rounded-full bg-white/8 hover:bg-white/18 flex items-center justify-center transition cursor-pointer"
          >
            <ArrowLeft className="w-4 h-4" />
          </button>
          <button
            onClick={() => isTauriRuntime() && void api.browserGoForward()}
            className="w-9 h-9 rounded-full bg-white/8 hover:bg-white/18 flex items-center justify-center transition cursor-pointer"
          >
            <ArrowRight className="w-4 h-4" />
          </button>
          <button
            onClick={() => isTauriRuntime() && void api.browserReload()}
            className="w-9 h-9 rounded-full bg-white/8 hover:bg-white/18 flex items-center justify-center transition cursor-pointer"
          >
            <RotateCw className="w-4 h-4" />
          </button>
        </div>

        {/* Address Bar (clickable & □ shortcut opens Virtual Keyboard) */}
        <button
          onClick={openAddressKeyboard}
          className="flex-1 h-11 px-4 rounded-full bg-black/50 border border-white/15 hover:border-sky-400/60 flex items-center gap-3 text-left transition cursor-pointer min-w-0"
        >
          <Globe className="w-4 h-4 text-sky-400 shrink-0" />
          <span className="text-sm text-white/90 truncate flex-1">
            {urlInput || t.browser.addressPlaceholder}
          </span>
          <PSButtonGlyph button="square" />
        </button>

        <button
          onClick={openPageTypeKeyboard}
          className="h-10 px-4 rounded-full bg-white/10 hover:bg-white/20 text-xs font-medium flex items-center gap-2 transition cursor-pointer shrink-0"
          title={t.browser.typeIntoInput}
        >
          <PSButtonGlyph button="triangle" />
          <Keyboard className="w-4 h-4" />
          <span className="hidden xl:inline">{t.browser.typeIntoInput}</span>
        </button>

        <button
          onClick={() => void toggleBookmark()}
          className={`w-10 h-10 rounded-full flex items-center justify-center transition cursor-pointer ${
            isBookmarked
              ? "bg-amber-400/25 text-amber-300 border border-amber-400/40"
              : "bg-white/8 text-white/75 hover:bg-white/18"
          }`}
          title={isBookmarked ? t.browser.removeBookmark : t.browser.addBookmark}
        >
          <Bookmark className={`w-4 h-4 ${isBookmarked ? "fill-current" : ""}`} />
        </button>

        <button
          onClick={() => {
            ps5Audio.playTab();
            setShowQuickDial((s) => !s);
          }}
          className={`h-10 px-4 rounded-full text-xs font-semibold flex items-center gap-2 transition cursor-pointer shrink-0 ${
            showQuickDial
              ? "bg-white text-slate-950"
              : "bg-white/10 text-white hover:bg-white/20"
          }`}
        >
          <LayoutGrid className="w-4 h-4" />
          <span>{t.browser.quickDial}</span>
        </button>

        {/* Permanently Close Browser (Destroys WebView & Silences Audio Immediately!) */}
        <button
          onClick={() => void closeBrowserApp()}
          title={t.browser.closeBrowser}
          className="h-10 px-4 rounded-full bg-amber-500/20 hover:bg-amber-500 border border-amber-400/40 text-amber-100 hover:text-slate-950 text-xs font-semibold flex items-center gap-2 transition cursor-pointer shrink-0"
        >
          <X className="w-4 h-4" />
          <span>{t.browser.closeBrowser}</span>
        </button>

        {/* Power / Exit PrimeStation Menu */}
        <button
          onClick={() => openPowerMenu()}
          title={`${t.controlCenter.powerTitle} (${t.controlCenter.exitApp})`}
          className="w-10 h-10 rounded-full bg-white/10 hover:bg-rose-500 text-white border border-white/15 hover:border-rose-400/60 flex items-center justify-center transition cursor-pointer shrink-0"
        >
          <Power className="w-4 h-4" />
        </button>
      </div>

      {/* Browser Viewport Stage (Native Child WebView sits cleanly in this exact bounding box!) */}
      <div ref={viewportRef} className="flex-1 relative overflow-hidden">
        {/* Live Page Loading Bar */}
        {!showQuickDial && pageLoading && (
          <div className="absolute top-0 left-0 right-0 h-1 bg-white/10 overflow-hidden z-30">
            <div className="h-full w-1/2 bg-gradient-to-r from-sky-400 via-cyan-300 to-sky-500 animate-pulse" />
          </div>
        )}
        {showQuickDial ? (
          <div className="h-full w-full p-10 overflow-y-auto no-scrollbar flex flex-col items-center justify-center">
            <div className="w-full max-w-5xl space-y-8">
              <div className="flex items-center justify-between">
                <div>
                  <p className="text-xs uppercase tracking-[0.24em] text-sky-300 font-semibold">
                    {t.browser.title}
                  </p>
                  <h2 className="text-3xl font-semibold text-white mt-1">
                    {t.browser.quickDial}
                  </h2>
                </div>
                <button
                  onClick={openAddressKeyboard}
                  className="h-12 px-6 rounded-full bg-white text-slate-950 font-semibold text-sm flex items-center gap-2.5 hover:bg-sky-100 transition cursor-pointer"
                >
                  <Search className="w-4 h-4" />
                  <span>{t.browser.addressPlaceholder}</span>
                </button>
              </div>

              <div className="grid grid-cols-4 gap-5 p-3">
                {bookmarks.map((bm, idx) => {
                  const focused = focusZone === "content" && idx === dialIndex;
                  return (
                    <button
                      key={bm.id}
                      onMouseEnter={() => setDialIndex(idx)}
                      onClick={() => {
                        ps5Audio.playSelect();
                        void navigateTo(bm.url);
                      }}
                      className={`h-36 rounded-3xl p-6 flex flex-col justify-between text-left transition-all cursor-pointer ${
                        focused
                          ? "ps5-focus-ring scale-[1.04]"
                          : "border border-white/14 hover:border-white/35"
                      }`}
                      style={{
                        background: `linear-gradient(145deg, ${bm.accent}aa 0%, #0d1426 100%)`,
                      }}
                    >
                      <BrandIcon idOrUrl={bm.url || bm.id} className="w-10 h-10 drop-shadow-md" />
                      <div>
                        <p className="text-lg font-semibold text-white truncate">{bm.title}</p>
                        <p className="text-xs text-white/65 truncate mt-0.5">{bm.url}</p>
                      </div>
                    </button>
                  );
                })}
              </div>

              <p className="text-xs text-white/50 text-center">
                {t.browser.cursorHint}
              </p>
            </div>
          </div>
        ) : pageError ? (
          <div className="h-full flex flex-col items-center justify-center text-center p-10 gap-4">
            <Globe className="w-12 h-12 text-rose-400" />
            <h3 className="text-xl font-semibold text-white">
              {settings.language === "hu"
                ? "Az oldal betöltése sikertelen"
                : "Failed to load webpage"}
            </h3>
            <p className="text-xs font-mono text-rose-200/80 max-w-xl break-all bg-rose-500/10 border border-rose-400/25 rounded-xl px-4 py-3">
              {pageError}
            </p>
            <div className="flex items-center gap-3 pt-2">
              <button
                onClick={() => void navigateTo(urlInput)}
                className="h-11 px-6 rounded-full bg-white text-slate-950 font-semibold text-sm hover:bg-sky-100 cursor-pointer transition"
              >
                {settings.language === "hu" ? "Újrapróbálás" : "Retry"}
              </button>
              <button
                onClick={() => isTauriRuntime() && void api.openExternalUrl(urlInput)}
                className="h-11 px-5 rounded-full bg-white/12 hover:bg-white/22 text-white font-semibold text-sm cursor-pointer transition"
              >
                {settings.language === "hu" ? "Megnyitás külső böngészőben" : "Open External Browser"}
              </button>
            </div>
          </div>
        ) : (
          <div className="h-full flex flex-col items-center justify-center text-white/65 gap-2">
            <Globe className={`w-12 h-12 text-sky-400 ${pageLoading ? "animate-pulse" : ""}`} />
            <p className="text-base font-medium text-white">
              {pageLoading
                ? settings.language === "hu"
                  ? "Oldal betöltése..."
                  : "Loading page..."
                : "PrimeBrowser"}
            </p>
            <p className="text-xs text-white/50">{urlInput}</p>
          </div>
        )}
      </div>

      {/* Compact Controller Hint Footer below Native WebView */}
      <div className="h-[44px] px-6 bg-[#060911] border-t border-white/10 flex items-center justify-between text-xs text-white/65 shrink-0">
        <span>{t.browser.cursorHint}</span>
        <div className="flex items-center gap-4">
          <span className="flex items-center gap-1.5">
            <PSButtonGlyph button="l1" />
            <PSButtonGlyph button="r1" />
            <span>History</span>
          </span>
          <span className="flex items-center gap-1.5">
            <PSButtonGlyph button="dpad" />
            <PSButtonGlyph button="options" />
            <span>{settings.language === "hu" ? "↑ Felső menü" : "↑ Top Bar"}</span>
          </span>
          <span className="flex items-center gap-1.5">
            <PSButtonGlyph button="circle" />
            <span>{t.controlCenter.home}</span>
          </span>
        </div>
      </div>

      {showQuickDial && (
        <BottomHintBar
          hints={[
            { button: "cross", label: t.common.open },
            { button: "triangle", label: t.browser.addressPlaceholder },
            { button: "circle", label: t.hints.back },
          ]}
        />
      )}
    </motion.div>
  );
};
