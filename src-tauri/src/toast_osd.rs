//! Transparent Topmost Click-Through Shadowless In-Game Toast OSD Window (`toast_osd`).
//!
//! Renders PrimeStation's EXACT animated frosted-glass `<PrimeToastCard />` directly OVER
//! fullscreen games with true DWM per-pixel alpha transparency (ZERO dark outer box, ZERO
//! drop-shadow, ZERO border), matching the main window's exact 4K/1440p/1080p `--ps-res-base`
//! and `data-ui-scale`, prewarmed on startup for instant 0ms slide-in!

use once_cell::sync::Lazy;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OsdToastPayload {
    pub id: u64,
    pub title: String,
    pub subtitle: String,
    pub tag: String,
    pub kind: String,         // "screenshot" | "replay" | "trophy" | "warning" | "success"
    pub tier: Option<String>, // "platinum" | "gold" | "silver" | "bronze"
    pub show_guide_hint: bool,
    pub glyph_family: String, // "playstation" | "xbox"
    pub language: String,     // "hu" | "en"
    pub duration_ms: u32,
    pub res_base_px: f32,
    pub ui_scale: String,
}

static OSD_SEQ: AtomicU64 = AtomicU64::new(0);
static LATEST_TOAST: Lazy<Mutex<Option<OsdToastPayload>>> = Lazy::new(|| Mutex::new(None));
static RECENT_TROPHY_UNLOCK: Lazy<Mutex<Option<(Instant, String)>>> = Lazy::new(|| Mutex::new(None));

pub fn record_trophy_unlock(game_id: &str) {
    if let Ok(mut g) = RECENT_TROPHY_UNLOCK.lock() {
        *g = Some((Instant::now(), game_id.to_string()));
    }
}

pub fn recent_trophy_game_id(within_secs: u64) -> Option<String> {
    if let Ok(g) = RECENT_TROPHY_UNLOCK.lock() {
        if let Some((at, ref gid)) = *g {
            if at.elapsed() <= Duration::from_secs(within_secs) {
                return Some(gid.clone());
            }
        }
    }
    None
}

pub fn clear_recent_trophy_unlock() {
    if let Ok(mut g) = RECENT_TROPHY_UNLOCK.lock() {
        *g = None;
    }
}

pub fn get_latest_toast() -> Option<OsdToastPayload> {
    LATEST_TOAST.lock().ok().and_then(|g| g.clone())
}

/// Computes the exact `--ps-res-base` value that `src/index.css` applies to the fullscreen `main`
/// window on the user's primary monitor so `toast_osd` renders at the EXACT same 4K/1440p/1080p scale!
fn compute_main_res_base_px(app: &AppHandle) -> f32 {
    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor().max(1.0);
        let css_w = mon.size().width as f64 / scale;
        let css_h = mon.size().height as f64 / scale;
        if css_w >= 3200.0 && css_h >= 1800.0 {
            return 23.5;
        }
        if css_w >= 2200.0 && css_h >= 1200.0 {
            return 18.0;
        }
        if css_w >= 1600.0 {
            return 15.0;
        }
        return 13.75;
    }
    16.0
}

fn current_ui_scale(app: &AppHandle) -> String {
    app.try_state::<crate::AppState>()
        .and_then(|st| st.settings.lock().ok().map(|s| s.appearance.ui_scale.clone()))
        .unwrap_or_else(|| "small".to_string())
}

#[cfg(target_os = "windows")]
mod win32_osd {
    use std::ffi::c_void;
    type HWND = *mut c_void;
    type BOOL = i32;
    type UINT = u32;

    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const WS_EX_TRANSPARENT: isize = 0x0000_0020;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const HWND_TOPMOST: HWND = -1isize as HWND;
    const SWP_NOSIZE: UINT = 0x0001;
    const SWP_NOMOVE: UINT = 0x0002;
    const SWP_NOACTIVATE: UINT = 0x0010;
    const SWP_FRAMECHANGED: UINT = 0x0020;
    const SWP_SHOWWINDOW: UINT = 0x0040;
    const SW_HIDE: i32 = 0;

    // Keep DWM composition ENABLED (NEVER set DWMNCRP_DISABLED — that kills WebView2 per-pixel
    // alpha transparency and paints an opaque rectangular box behind rounded corners!).
    // Instead, extend the DWM glass frame across the full client area (-1) + remove Win11 border.
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

    #[repr(C)]
    struct MARGINS {
        cx_left_width: i32,
        cx_right_width: i32,
        cy_top_height: i32,
        cy_bottom_height: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
        fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
        fn SetWindowPos(
            hWnd: HWND,
            hWndInsertAfter: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            uFlags: UINT,
        ) -> BOOL;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: HWND,
            dwAttribute: u32,
            pvAttribute: *const c_void,
            cbAttribute: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: HWND, pMarInset: *const MARGINS) -> i32;
    }

    pub fn enable_clean_transparent_composition(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = hwnd_raw as HWND;
            let margins = MARGINS {
                cx_left_width: -1,
                cx_right_width: -1,
                cy_top_height: -1,
                cy_bottom_height: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

            let corner: u32 = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner as *const u32) as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let border: u32 = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border as *const u32) as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    pub fn make_non_activating_topmost_show(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        enable_clean_transparent_composition(hwnd_raw);
        unsafe {
            let hwnd = hwnd_raw as HWND;
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let desired =
                ex | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if desired != ex {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
            }
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn hide_without_activating(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let _ = ShowWindow(hwnd_raw as HWND, SW_HIDE);
        }
    }
}

fn ensure_toast_window(app_ui: &AppHandle) -> Option<WebviewWindow> {
    if let Some(existing) = app_ui.get_webview_window("toast_osd") {
        return Some(existing);
    }

    // Generous transparent canvas so 4K / large / xlarge UI scale + trophy guide hint NEVER clips!
    let win_w = 430.0_f64;
    let win_h = 220.0_f64;

    let mut builder = WebviewWindowBuilder::new(
        app_ui,
        "toast_osd",
        WebviewUrl::App("index.html#/toast-osd".into()),
    )
    .title("PrimeStation Toast")
    .decorations(false)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focused(false)
    .visible(false)
    .inner_size(win_w, win_h);

    #[cfg(target_os = "windows")]
    {
        builder = builder.shadow(false);
    }

    if let Ok(Some(mon)) = app_ui.primary_monitor() {
        let scale = mon.scale_factor().max(1.0);
        let mon_w = mon.size().width as f64 / scale;
        let mon_x = mon.position().x as f64 / scale;
        let mon_y = mon.position().y as f64 / scale;
        // Exact same top-right coordinates as `ToastContainer` (`top-6 right-7`)!
        let x = (mon_x + mon_w - win_w - 28.0).max(mon_x);
        let y = mon_y + 24.0;
        builder = builder.position(x, y);
    }

    match builder.build() {
        Ok(w) => {
            let _ = w.set_ignore_cursor_events(true);
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = w.hwnd() {
                win32_osd::enable_clean_transparent_composition(hwnd.0 as isize);
            }
            Some(w)
        }
        Err(e) => {
            crate::logger::warn("toast_osd", &format!("Failed to create toast_osd window: {}", e));
            None
        }
    }
}

/// Pre-warms the hidden `toast_osd` WebView2 window in the background so the very first
/// in-game Screenshot, Instant Replay, or Trophy notification slides in instantaneously (0ms)!
pub fn prewarm(app: &AppHandle) {
    let app_ui = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1600));
        let app_m = app_ui.clone();
        let _ = app_ui.run_on_main_thread(move || {
            let _ = ensure_toast_window(&app_m);
        });
    });
}

/// Shows PrimeStation's real animated shadowless frosted-glass toast in the top-right corner OVER
/// any running fullscreen game (without stealing focus or accepting clicks).
pub fn show_toast(app: &AppHandle, mut payload: OsdToastPayload) {
    let seq = OSD_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    payload.id = seq;
    let duration_ms = payload.duration_ms.clamp(2400, 9000);
    payload.duration_ms = duration_ms;
    if payload.res_base_px <= 1.0 {
        payload.res_base_px = compute_main_res_base_px(app);
    }
    if payload.ui_scale.is_empty() {
        payload.ui_scale = current_ui_scale(app);
    }

    if let Ok(mut g) = LATEST_TOAST.lock() {
        *g = Some(payload.clone());
    }

    let app_ui = app.clone();
    let payload_ui = payload.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = ensure_toast_window(&app_ui) {
            let _ = win.set_ignore_cursor_events(true);
            #[cfg(target_os = "windows")]
            {
                if let Ok(hwnd) = win.hwnd() {
                    win32_osd::make_non_activating_topmost_show(hwnd.0 as isize);
                } else {
                    let _ = win.show();
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = win.show();
            }
            let _ = app_ui.emit_to("toast_osd", "osd-toast", payload_ui.clone());
        }
    });

    // Reliability re-emits (React deduplicates by payload.id) in case WebView2 was still waking up,
    // followed by clean auto-hide when finished so idle GPU/CPU stays 0%.
    let app_reemit = app.clone();
    let payload_reemit = payload;
    std::thread::spawn(move || {
        for wait_ms in [120u64, 280u64] {
            std::thread::sleep(Duration::from_millis(wait_ms));
            if OSD_SEQ.load(Ordering::SeqCst) != seq {
                return;
            }
            let _ = app_reemit.emit_to("toast_osd", "osd-toast", payload_reemit.clone());
        }
        std::thread::sleep(Duration::from_millis(duration_ms as u64 + 350));
        if OSD_SEQ.load(Ordering::SeqCst) == seq {
            let app_hide = app_reemit.clone();
            let _ = app_reemit.run_on_main_thread(move || {
                if let Some(win) = app_hide.get_webview_window("toast_osd") {
                    #[cfg(target_os = "windows")]
                    {
                        if let Ok(hwnd) = win.hwnd() {
                            win32_osd::hide_without_activating(hwnd.0 as isize);
                        } else {
                            let _ = win.hide();
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        let _ = win.hide();
                    }
                }
            });
        }
    });
}
