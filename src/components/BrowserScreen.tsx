import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertCircle,
  ArrowLeft,
  ArrowRight,
  Bookmark,
  Check,
  ChevronDown,
  Globe,
  Home,
  Keyboard,
  LayoutGrid,
  Power,
  RotateCw,
  Search,
  X,
  ZoomIn,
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
import type {
  BrowserDialogRequest,
  BrowserInputRequest,
  BrowserSelectRequest,
} from "../types";
import { BottomHintBar } from "./BottomHintBar";
import { BrandIcon } from "./BrandIcons";
import { PSButtonGlyph } from "./PS5Icons";

const ZOOM_STEPS = [1.0, 1.15, 1.25, 1.45] as const;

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
  const isHu = settings.language === "hu";
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const toolbarRef = useRef<HTMLDivElement | null>(null);
  const lastTypedUserRef = useRef<{ host: string; username: string }>({ host: "", username: "" });

  const [showQuickDial, setShowQuickDial] = useState(!browserInitialUrl && !browserCurrentUrl);
  const [focusZone, setFocusZone] = useState<"toolbar" | "content">("content");
  const [dialIndex, setDialIndex] = useState(0);
  const [urlInput, setUrlInput] = useState(browserCurrentUrl || browserInitialUrl || "");
  const [pageLoading, setPageLoading] = useState(false);
  const [pageError, setPageError] = useState<string | null>(null);
  const [zoomIdx, setZoomIdx] = useState(0);
  const [pageDialog, setPageDialog] = useState<BrowserDialogRequest | null>(null);
  const [pageSelect, setPageSelect] = useState<BrowserSelectRequest | null>(null);
  const [selectIdx, setSelectIdx] = useState(0);

  // Listen to native WebView2 page load lifecycle + auto-keyboard + console popups + <select> pickers!
  useEffect(() => {
    const unsubs: Array<() => void> = [];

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
    ).then((u) => unsubs.push(u));

    // AUTO-KEYBOARD: Whenever the user clicks ANY text/login/password/search input inside a webpage,
    // immediately open PrimeStation's PS5 Virtual Keyboard pre-filled with the field's label & value!
    void safeListen<BrowserInputRequest>("browser-input-request", (req) => {
      if (usePrimeStore.getState().activeScreen !== "browser") return;
      ps5Audio.playSelect();
      const isPassword = req.inputType === "password";
      openVirtualKeyboard({
        title: req.title || (isPassword ? (isHu ? "Jelszó" : "Password") : t.browser.typeIntoInput),
        initialValue: req.value || "",
        placeholder: req.placeholder || "",
        mode: isPassword ? "password" : "text",
        onSubmit: (val) => {
          if (isTauriRuntime()) {
            // Save website credentials cleanly via direct Rust IPC (ZERO webpage navigation interference!)
            try {
              const curUrl = usePrimeStore.getState().browserCurrentUrl || "";
              const host = curUrl ? new URL(curUrl).hostname.toLowerCase() : "";
              if (host) {
                if (!isPassword && val.trim()) {
                  lastTypedUserRef.current = { host, username: val.trim() };
                } else if (
                  isPassword &&
                  val &&
                  lastTypedUserRef.current.host === host &&
                  lastTypedUserRef.current.username
                ) {
                  void api.saveBrowserCredential(host, lastTypedUserRef.current.username, val);
                }
              }
            } catch {
              // ignore invalid URL
            }
            // Delay 90ms so WebView2 restores cleanly before typing into the saved target <input>
            window.setTimeout(() => {
              void api.browserControllerAction("type", req.singleField ? 1 : 0, 0, val);
            }, 90);
          }
        },
      });
    }).then((u) => unsubs.push(u));

    // CONSOLE ALERT DIALOG: Intercepted window.alert() from webpages -> 100% DualSense dismissable!
    void safeListen<BrowserDialogRequest>("browser-dialog-request", (req) => {
      if (usePrimeStore.getState().activeScreen !== "browser") return;
      ps5Audio.playTab();
      setPageDialog(req);
    }).then((u) => unsubs.push(u));

    // CONSOLE <select> DROPDOWN PICKER
    void safeListen<BrowserSelectRequest>("browser-select-request", (req) => {
      if (usePrimeStore.getState().activeScreen !== "browser") return;
      if (req.options.length === 0) return;
      ps5Audio.playSelect();
      const current = req.options.findIndex((o) => o.selected);
      setSelectIdx(current >= 0 ? current : 0);
      setPageSelect(req);
    }).then((u) => unsubs.push(u));

    return () => {
      unsubs.forEach((u) => u());
    };
  }, [openVirtualKeyboard, isHu, t.browser.typeIntoInput]);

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
    Boolean(fileBrowser) ||
    Boolean(pageDialog) ||
    Boolean(pageSelect);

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
      setFocusZone("content");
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
          window.setTimeout(() => {
            const latest = getViewportRect();
            void api.browserSetBounds(latest.x, latest.y, latest.width, latest.height);
            void api.browserSetVisible(true);
            if (ZOOM_STEPS[zoomIdx] !== 1.0) {
              void api.browserSetZoom(ZOOM_STEPS[zoomIdx]);
            }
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
    [getViewportRect, setBrowserCurrentUrl, setBrowserRunning, zoomIdx],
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

  // Silky 60 FPS Accelerated Virtual Cursor (Right Stick) + Variable-Speed Smooth Scroll (L2/R2) + Touchpad
  useEffect(() => {
    if (activeScreen !== "browser" || showQuickDial || overlaysBlocking || !isTauriRuntime()) {
      return;
    }

    const stick = { rx: 0, ry: 0, l2: 0, r2: 0 };
    let rafId: number | null = null;
    let lastFrame = 0;

    const curve = (v: number) => {
      const a = Math.abs(v);
      if (a <= 0.16) return 0;
      const norm = (a - 0.16) / 0.84;
      // Smooth quadratic curve: pixel-precise aim for tiny login boxes + fast full-screen glide!
      return Math.sign(v) * Math.pow(norm, 1.55) * 19;
    };

    const tick = (now: number) => {
      const active =
        Math.abs(stick.rx) > 0.16 ||
        Math.abs(stick.ry) > 0.16 ||
        stick.l2 > 0.14 ||
        stick.r2 > 0.14;
      if (!active) {
        rafId = null;
        return;
      }
      if (now - lastFrame >= 16) {
        lastFrame = now;
        const dx = curve(stick.rx);
        const dy = curve(stick.ry);
        if (dx !== 0 || dy !== 0) {
          void api.browserControllerAction("move", dx, dy);
        }
        if (stick.r2 > 0.14) {
          void api.browserControllerAction("scroll", 0, Math.pow(stick.r2, 1.4) * 32);
        } else if (stick.l2 > 0.14) {
          void api.browserControllerAction("scroll", 0, -Math.pow(stick.l2, 1.4) * 32);
        }
      }
      rafId = window.requestAnimationFrame(tick);
    };

    const unsubSticks = controllerBus.subscribeSticks((st) => {
      stick.rx = st.rx;
      stick.ry = st.ry;
      stick.l2 = st.l2;
      stick.r2 = st.r2;
      const active =
        Math.abs(st.rx) > 0.16 || Math.abs(st.ry) > 0.16 || st.l2 > 0.14 || st.r2 > 0.14;
      if (active && rafId === null) {
        lastFrame = 0;
        rafId = window.requestAnimationFrame(tick);
      }
    });

    const unsubTouch = controllerBus.subscribeTouch((tp) => {
      if (!settings.dualsense.touchpadMouseEnabled) return;
      if (tp.active && (Math.abs(tp.dx) > 1 || Math.abs(tp.dy) > 1)) {
        void api.browserControllerAction("move", tp.dx * 0.95, tp.dy * 0.95);
      }
    });

    return () => {
      unsubSticks();
      unsubTouch();
      if (rafId !== null) window.cancelAnimationFrame(rafId);
    };
  }, [activeScreen, showQuickDial, overlaysBlocking, settings.dualsense.touchpadMouseEnabled]);

  const cycleZoom = useCallback(() => {
    ps5Audio.playSelect();
    setZoomIdx((prev) => {
      const next = (prev + 1) % ZOOM_STEPS.length;
      if (isTauriRuntime()) void api.browserSetZoom(ZOOM_STEPS[next]);
      return next;
    });
  }, []);

  const openAddressKeyboard = useCallback(() => {
    ps5Audio.playSelect();
    openVirtualKeyboard({
      title: t.browser.addressPlaceholder,
      initialValue: urlInput,
      placeholder: "https://www.google.com",
      mode: "url",
      onSubmit: (val) => {
        void navigateTo(val);
      },
    });
  }, [openVirtualKeyboard, t.browser.addressPlaceholder, urlInput, navigateTo]);

  const openPageTypeKeyboard = useCallback(() => {
    ps5Audio.playSelect();
    if (isTauriRuntime()) {
      // Automatically detect focused or first visible input on the webpage & open Virtual Keyboard with its real label!
      void api.browserControllerAction("open_first_input");
      return;
    }
    openVirtualKeyboard({
      title: t.browser.typeIntoInput,
      initialValue: "",
      placeholder: t.search.placeholder,
      onSubmit: () => {},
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

  // High-priority Console Handler for Webpage Alert Dialog & <select> Dropdown Picker!
  useConsoleInput(
    85,
    activeScreen === "browser" && (Boolean(pageDialog) || Boolean(pageSelect)),
    useCallback(
      (action) => {
        if (pageDialog) {
          if (action === "cross" || action === "circle" || action === "options") {
            ps5Audio.playSelect();
            setPageDialog(null);
          }
          return true;
        }
        if (pageSelect) {
          if (action === "circle") {
            ps5Audio.playBack();
            setPageSelect(null);
          } else if (action === "up") {
            ps5Audio.playMove();
            setSelectIdx((i) => Math.max(0, i - 1));
          } else if (action === "down") {
            ps5Audio.playMove();
            setSelectIdx((i) => Math.min(pageSelect.options.length - 1, i + 1));
          } else if (action === "cross") {
            const chosen = pageSelect.options[selectIdx];
            ps5Audio.playSelect();
            setPageSelect(null);
            if (chosen && isTauriRuntime()) {
              window.setTimeout(() => {
                void api.browserControllerAction("select_option", chosen.index, 0);
              }, 80);
            }
          }
          return true;
        }
        return false;
      },
      [pageDialog, pageSelect, selectIdx],
    ),
  );

  // Main Browser Console Input Handler
  useConsoleInput(
    10,
    activeScreen === "browser" && !overlaysBlocking,
    useCallback(
      (action) => {
        // 1. TOP TOOLBAR ZONE (100% DualSense / Controller accessible!)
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

        // 3. LIVE EMBEDDED WEBPAGE MODE (100% Living-Room Console Optimized!)
        // - UP / OPTIONS / CREATE: jump straight to Top Toolbar
        // - LEFT / RIGHT: snap virtual cursor cleanly between form fields, buttons & modal actions!
        // - CROSS / TOUCHPAD: click (auto-opens Virtual Keyboard on ANY input/login/password box!)
        // - DOWN: quick scroll down (L2/R2 smooth analog scroll up/down!)
        // - RIGHT STICK: silky 60 FPS accelerated virtual cursor!
        if (action === "up" || action === "options" || action === "create") {
          ps5Audio.playMove();
          setFocusZone("toolbar");
        } else if (action === "left") {
          ps5Audio.playMove();
          if (isTauriRuntime()) void api.browserControllerAction("focus_step", -1, 0);
        } else if (action === "right") {
          ps5Audio.playMove();
          if (isTauriRuntime()) void api.browserControllerAction("focus_step", 1, 0);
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
          if (isTauriRuntime()) void api.browserControllerAction("scroll", 0, 220);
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
      {/* Sleek Console Browser Top Chrome (100% DualSense Navigable via ↑ / OPTIONS!) */}
      <div
        ref={toolbarRef}
        className={`h-[78px] px-6 py-2 flex items-center gap-2.5 bg-[#0a101e]/95 border-b shrink-0 transition ${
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
          className="w-10 h-10 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center transition cursor-pointer shrink-0"
          title={t.controlCenter.home}
        >
          <Home className="w-4 h-4" />
        </button>

        <div className="flex items-center gap-1.5 shrink-0">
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

        {/* TV Living-Room Zoom Toggle */}
        <button
          onClick={cycleZoom}
          title={isHu ? "Oldal nagyítása (TV mód)" : "Page Zoom (Living-Room TV)"}
          className="h-10 px-3 rounded-full bg-white/10 hover:bg-white/20 text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer shrink-0 tabular-nums"
        >
          <ZoomIn className="w-3.5 h-3.5 text-sky-300" />
          <span>{Math.round(ZOOM_STEPS[zoomIdx] * 100)}%</span>
        </button>

        <button
          onClick={openPageTypeKeyboard}
          className="h-10 px-3.5 rounded-full bg-white/10 hover:bg-white/20 text-xs font-medium flex items-center gap-2 transition cursor-pointer shrink-0"
          title={t.browser.typeIntoInput}
        >
          <PSButtonGlyph button="triangle" />
          <Keyboard className="w-4 h-4" />
          <span className="hidden xl:inline">{t.browser.typeIntoInput}</span>
        </button>

        <button
          onClick={() => void toggleBookmark()}
          className={`w-10 h-10 rounded-full flex items-center justify-center transition cursor-pointer shrink-0 ${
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
          className={`h-10 px-3.5 rounded-full text-xs font-semibold flex items-center gap-2 transition cursor-pointer shrink-0 ${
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
          className="h-10 px-3.5 rounded-full bg-amber-500/20 hover:bg-amber-500 border border-amber-400/40 text-amber-100 hover:text-slate-950 text-xs font-semibold flex items-center gap-2 transition cursor-pointer shrink-0"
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

              <p className="text-xs text-white/50 text-center">{t.browser.cursorHint}</p>
            </div>
          </div>
        ) : pageError ? (
          <div className="h-full flex flex-col items-center justify-center text-center p-10 gap-4">
            <Globe className="w-12 h-12 text-rose-400" />
            <h3 className="text-xl font-semibold text-white">
              {isHu ? "Az oldal betöltése sikertelen" : "Failed to load webpage"}
            </h3>
            <p className="text-xs font-mono text-rose-200/80 max-w-xl break-all bg-rose-500/10 border border-rose-400/25 rounded-xl px-4 py-3">
              {pageError}
            </p>
            <div className="flex items-center gap-3 pt-2">
              <button
                onClick={() => void navigateTo(urlInput)}
                className="h-11 px-6 rounded-full bg-white text-slate-950 font-semibold text-sm hover:bg-sky-100 cursor-pointer transition"
              >
                {isHu ? "Újrapróbálás" : "Retry"}
              </button>
              <button
                onClick={() => isTauriRuntime() && void api.openExternalUrl(urlInput)}
                className="h-11 px-5 rounded-full bg-white/12 hover:bg-white/22 text-white font-semibold text-sm cursor-pointer transition"
              >
                {isHu ? "Megnyitás külső böngészőben" : "Open External Browser"}
              </button>
            </div>
          </div>
        ) : (
          <div className="h-full flex flex-col items-center justify-center text-white/65 gap-2">
            <Globe className={`w-12 h-12 text-sky-400 ${pageLoading ? "animate-pulse" : ""}`} />
            <p className="text-base font-medium text-white">
              {pageLoading ? (isHu ? "Oldal betöltése..." : "Loading page...") : "PrimeBrowser"}
            </p>
            <p className="text-xs text-white/50">{urlInput}</p>
          </div>
        )}
      </div>

      {/* Console-Native Webpage Alert Popup Modal (100% DualSense OK / Dismiss!) */}
      <AnimatePresence>
        {pageDialog && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[185] bg-black/75 backdrop-blur-md flex items-center justify-center p-8"
          >
            <motion.div
              initial={{ scale: 0.94, y: 18 }}
              animate={{ scale: 1, y: 0 }}
              exit={{ scale: 0.94, y: 18 }}
              className="w-full max-w-lg ps5-glass rounded-[28px] p-7 space-y-5 shadow-[0_24px_80px_rgba(0,0,0,0.85)]"
            >
              <div className="flex items-center gap-3">
                <div className="w-11 h-11 rounded-2xl bg-sky-500/20 border border-sky-400/35 flex items-center justify-center shrink-0">
                  <AlertCircle className="w-6 h-6 text-sky-300" />
                </div>
                <div className="min-w-0">
                  <p className="text-[11px] uppercase tracking-[0.2em] text-sky-300 font-semibold">
                    PrimeBrowser
                  </p>
                  <h3 className="text-lg font-semibold text-white truncate">
                    {isHu ? "Weboldal üzenet" : "Webpage Message"}
                  </h3>
                </div>
              </div>

              <div className="p-4 rounded-2xl bg-black/45 border border-white/10 text-sm text-white/90 leading-relaxed whitespace-pre-wrap max-h-[260px] overflow-y-auto">
                {pageDialog.message || (isHu ? "Megerősítés szükséges." : "Notice from webpage.")}
              </div>

              <button
                onClick={() => {
                  ps5Audio.playSelect();
                  setPageDialog(null);
                }}
                className="w-full h-12 rounded-2xl bg-white text-slate-950 font-semibold text-sm flex items-center justify-center gap-2.5 ps5-ctrl-focus cursor-pointer"
              >
                <PSButtonGlyph button="cross" />
                <Check className="w-4 h-4" />
                <span>OK</span>
              </button>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Console-Native HTML <select> Dropdown Picker Modal */}
      <AnimatePresence>
        {pageSelect && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="fixed inset-0 z-[185] bg-black/75 backdrop-blur-md flex items-center justify-center p-8"
          >
            <motion.div
              initial={{ scale: 0.94, y: 18 }}
              animate={{ scale: 1, y: 0 }}
              exit={{ scale: 0.94, y: 18 }}
              className="w-full max-w-md ps5-glass rounded-[28px] p-6 space-y-4 shadow-[0_24px_80px_rgba(0,0,0,0.85)]"
            >
              <div className="flex items-center justify-between gap-3">
                <div className="flex items-center gap-2.5 min-w-0">
                  <ChevronDown className="w-5 h-5 text-sky-400 shrink-0" />
                  <h3 className="text-base font-semibold text-white truncate">
                    {pageSelect.title}
                  </h3>
                </div>
                <button
                  onClick={() => setPageSelect(null)}
                  className="w-8 h-8 rounded-full bg-white/10 hover:bg-white/20 flex items-center justify-center cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>

              <div className="max-h-[320px] overflow-y-auto no-scrollbar space-y-1.5 p-2">
                {pageSelect.options.map((opt, idx) => {
                  const focused = idx === selectIdx;
                  return (
                    <button
                      key={opt.index}
                      onMouseEnter={() => setSelectIdx(idx)}
                      onClick={() => {
                        ps5Audio.playSelect();
                        setPageSelect(null);
                        if (isTauriRuntime()) {
                          window.setTimeout(() => {
                            void api.browserControllerAction("select_option", opt.index, 0);
                          }, 80);
                        }
                      }}
                      className={`w-full px-4 py-3 rounded-xl text-left text-sm font-medium flex items-center justify-between transition cursor-pointer ${
                        focused
                          ? "bg-white text-slate-950 ps5-ctrl-focus"
                          : "bg-white/[0.06] text-white/85 hover:bg-white/12"
                      }`}
                    >
                      <span className="truncate">{opt.label}</span>
                      {opt.selected && <Check className="w-4 h-4 shrink-0 text-sky-500" />}
                    </button>
                  );
                })}
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Compact Controller Hint Footer below Native WebView */}
      <div className="h-[44px] px-6 bg-[#060911] border-t border-white/10 flex items-center justify-between text-xs text-white/65 shrink-0">
        <span className="truncate mr-4">
          {isHu
            ? "Jobb kar: Kurzor • ✕ Kattintás / Gépelés • ←/→ Mezőugrás • L2/R2 Görgetés"
            : "Right Stick: Cursor • ✕ Click / Type • ←/→ Jump Field • L2/R2 Scroll"}
        </span>
        <div className="flex items-center gap-4 shrink-0">
          <span className="flex items-center gap-1.5">
            <PSButtonGlyph button="l1" />
            <PSButtonGlyph button="r1" />
            <span>{isHu ? "Előzmény" : "History"}</span>
          </span>
          <span className="flex items-center gap-1.5">
            <PSButtonGlyph button="dpad" />
            <PSButtonGlyph button="options" />
            <span>{isHu ? "↑ Felső menü" : "↑ Top Bar"}</span>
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
