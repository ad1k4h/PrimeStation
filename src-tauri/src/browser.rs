use crate::logger;
use std::path::Path;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl};

const BROWSER_LABEL: &str = "prime-browser";

#[cfg(target_os = "windows")]
mod win32_browser_zorder {
    use crate::logger;
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type BOOL = i32;
    type LPARAM = isize;
    type UINT = u32;

    const HWND_TOP: HWND = std::ptr::null_mut();
    const SWP_NOSIZE: UINT = 0x0001;
    const SWP_NOMOVE: UINT = 0x0002;
    const SWP_NOACTIVATE: UINT = 0x0010;
    const SWP_SHOWWINDOW: UINT = 0x0040;

    #[repr(C)]
    #[derive(Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(
            lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL,
            lParam: LPARAM,
        ) -> BOOL;
        fn EnumChildWindows(
            hWndParent: HWND,
            lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL,
            lParam: LPARAM,
        ) -> BOOL;
        fn GetParent(hWnd: HWND) -> HWND;
        fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut u32) -> u32;
        fn IsWindowVisible(hWnd: HWND) -> BOOL;
        fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
        fn SetWindowPos(
            hWnd: HWND,
            hWndInsertAfter: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            uFlags: UINT,
        ) -> BOOL;
    }

    struct MainCtx {
        pid: u32,
        main_hwnd: HWND,
    }

    extern "system" fn enum_main_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam as *mut MainCtx);
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == ctx.pid && IsWindowVisible(hwnd) != 0 {
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r) != 0 && (r.right - r.left) >= 400 && (r.bottom - r.top) >= 300 {
                    ctx.main_hwnd = hwnd;
                    return 0;
                }
            }
            1
        }
    }

    struct ChildCtx {
        main_hwnd: HWND,
        main_top: i32,
        promoted: usize,
    }

    extern "system" fn enum_child_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam as *mut ChildCtx);
            if GetParent(hwnd) != ctx.main_hwnd {
                return 1;
            }
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r) != 0 {
                let rel_top = r.top - ctx.main_top;
                let w = r.right - r.left;
                let h = r.bottom - r.top;
                // The main UI WebView starts at rel_top == 0; the embedded browser child starts below the 78px toolbar!
                if rel_top >= 20 && w >= 200 && h >= 100 {
                    SetWindowPos(
                        hwnd,
                        HWND_TOP,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    ctx.promoted += 1;
                    logger::info(
                        "browser",
                        &format!(
                            "Win32 Z-order promoted child HWND={:?} to HWND_TOP (rel_top={}, {}x{})",
                            hwnd, rel_top, w, h
                        ),
                    );
                }
            }
            1
        }
    }

    /// Guarantees the embedded WebView2 child sits ON TOP of the main WebView2 in Windows HWND Z-order
    /// without stealing keyboard/controller focus (fixes blank/hidden child webview on Windows).
    pub fn bring_child_browser_to_top() {
        unsafe {
            let mut main_ctx = MainCtx {
                pid: std::process::id(),
                main_hwnd: std::ptr::null_mut(),
            };
            EnumWindows(enum_main_cb, &mut main_ctx as *mut MainCtx as LPARAM);
            if main_ctx.main_hwnd.is_null() {
                return;
            }
            let mut main_rect = RECT::default();
            if GetWindowRect(main_ctx.main_hwnd, &mut main_rect) == 0 {
                return;
            }
            let mut child_ctx = ChildCtx {
                main_hwnd: main_ctx.main_hwnd,
                main_top: main_rect.top,
                promoted: 0,
            };
            EnumChildWindows(
                main_ctx.main_hwnd,
                enum_child_cb,
                &mut child_ctx as *mut ChildCtx as LPARAM,
            );
        }
    }
}

fn ensure_browser_on_top() {
    #[cfg(target_os = "windows")]
    {
        win32_browser_zorder::bring_child_browser_to_top();
    }
}

/// Modern desktop Chrome User-Agent so websites (YouTube, Twitch, nCore, Google, etc.)
/// render full desktop layouts and never reject or downgrade the embedded WebView2 browser.
const DESKTOP_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Injected into every page inside the embedded native WebView so the user can
/// control websites 100% with a DualSense controller (virtual cursor, click, smooth scroll, text input).
const CONTROLLER_BRIDGE_SCRIPT: &str = r#"
(function() {
  if (window.__primeBrowserInit) return;
  window.__primeBrowserInit = true;

  var cx = window.innerWidth * 0.5;
  var cy = window.innerHeight * 0.5;
  var cursorEl = null;
  var hideTimer = null;

  function ensureCursor() {
    if (cursorEl && document.body && document.body.contains(cursorEl)) return cursorEl;
    if (!document.body) return null;
    cursorEl = document.createElement('div');
    cursorEl.id = '__primestation_cursor';
    cursorEl.style.cssText = [
      'position:fixed',
      'left:0',
      'top:0',
      'width:26px',
      'height:26px',
      'margin-left:-13px',
      'margin-top:-13px',
      'border-radius:50%',
      'border:2.5px solid #ffffff',
      'background:rgba(0, 112, 209, 0.35)',
      'box-shadow:0 0 18px rgba(56, 189, 255, 0.9), inset 0 0 8px rgba(255,255,255,0.5)',
      'pointer-events:none',
      'z-index:2147483647',
      'transition:transform 0.08s ease, opacity 0.25s ease',
      'opacity:0'
    ].join(';');
    document.body.appendChild(cursorEl);
    return cursorEl;
  }

  function showCursor() {
    var el = ensureCursor();
    if (!el) return;
    el.style.transform = 'translate3d(' + Math.round(cx) + 'px,' + Math.round(cy) + 'px,0)';
    el.style.opacity = '1';
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = setTimeout(function() {
      if (cursorEl) cursorEl.style.opacity = '0';
    }, 3500);
  }

  window.__primeCursorMove = function(dx, dy) {
    cx = Math.max(4, Math.min(window.innerWidth - 4, cx + dx));
    cy = Math.max(4, Math.min(window.innerHeight - 4, cy + dy));
    showCursor();
    var target = document.elementFromPoint(cx, cy);
    if (target) {
      target.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: cx, clientY: cy }));
      target.dispatchEvent(new MouseEvent('mouseover', { bubbles: true, clientX: cx, clientY: cy }));
    }
  };

  window.__primeCursorClick = function() {
    showCursor();
    var el = ensureCursor();
    if (el) {
      el.style.transform = 'translate3d(' + Math.round(cx) + 'px,' + Math.round(cy) + 'px,0) scale(0.75)';
      setTimeout(function() { showCursor(); }, 110);
    }
    var target = document.elementFromPoint(cx, cy);
    if (!target) return;
    if (typeof target.focus === 'function') target.focus();
    target.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, clientX: cx, clientY: cy }));
    target.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, cancelable: true, clientX: cx, clientY: cy }));
    target.click();
  };

  window.__primeScroll = function(dx, dy) {
    window.scrollBy({ left: dx, top: dy, behavior: 'auto' });
  };

  window.__primeTypeText = function(text) {
    var active = document.activeElement;
    if (!active) return;
    if (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA') {
      var proto = active.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      var setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
      if (setter) setter.call(active, text);
      else active.value = text;
      active.dispatchEvent(new Event('input', { bubbles: true }));
      active.dispatchEvent(new Event('change', { bubbles: true }));
      active.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }));
      if (active.form) {
        try { active.form.requestSubmit(); } catch (_) {}
      }
    }
  };
})();
"#;

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct BrowserLoadStatePayload {
    status: String,
    url: String,
    error: Option<String>,
}

/// IMPORTANT: Must be invoked from an `async` Tauri command!
/// Calling `window.add_child(...)` from a synchronous command on Windows deadlocks WebView2 COM creation.
pub fn open_or_navigate(
    app: &AppHandle,
    profile_dir: &Path,
    raw_url: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<String, String> {
    let normalized = normalize_url(raw_url);
    let parsed = url::Url::parse(&normalized).map_err(|e| {
        let msg = format!("Invalid URL '{}': {}", raw_url, e);
        logger::error("browser", &msg);
        msg
    })?;

    let safe_w = width.max(320.0);
    let safe_h = height.max(200.0);
    let safe_x = x.max(0.0);
    let safe_y = y.max(0.0);

    logger::info(
        "browser",
        &format!(
            "open_or_navigate url={} bounds=({:.0},{:.0} {:.0}x{:.0})",
            parsed, safe_x, safe_y, safe_w, safe_h
        ),
    );

    if let Some(existing) = app.get_webview(BROWSER_LABEL) {
        logger::info("browser", "Reusing existing prime-browser WebView");
        if let Err(e) = existing.set_position(LogicalPosition::new(safe_x, safe_y)) {
            logger::warn("browser", &format!("set_position warning: {}", e));
        }
        if let Err(e) = existing.set_size(LogicalSize::new(safe_w, safe_h)) {
            logger::warn("browser", &format!("set_size warning: {}", e));
        }
        if let Err(e) = existing.show() {
            logger::warn("browser", &format!("show warning: {}", e));
        }
        ensure_browser_on_top();
        let _ = app.emit(
            "browser-load-state",
            BrowserLoadStatePayload {
                status: "started".into(),
                url: parsed.to_string(),
                error: None,
            },
        );
        existing.navigate(parsed.clone()).map_err(|e| {
            let msg = format!("navigate failed for {}: {}", parsed, e);
            logger::error("browser", &msg);
            msg
        })?;
        let _ = app.emit("browser-url-changed", parsed.to_string());
        let _ = app.emit("browser-opened", parsed.to_string());
        return Ok(parsed.to_string());
    }

    let window = app.get_window("main").ok_or_else(|| {
        let msg = "Main window not available for embedded browser".to_string();
        logger::error("browser", &msg);
        msg
    })?;

    // Ensure dedicated persistent browser profile directory (cookies/logins like nCore persist cleanly
    // and never contend with the main console WebView2 environment on Windows!).
    let _ = std::fs::create_dir_all(profile_dir);

    let app_for_nav = app.clone();
    let app_for_load = app.clone();
    let app_for_popup = app.clone();

    #[allow(unused_mut)]
    let mut builder = WebviewBuilder::new(BROWSER_LABEL, WebviewUrl::External(parsed.clone()))
        .user_agent(DESKTOP_USER_AGENT)
        .focused(false)
        .initialization_script(CONTROLLER_BRIDGE_SCRIPT)
        .on_navigation(move |nav_url| {
            let scheme = nav_url.scheme();
            logger::info("browser", &format!("on_navigation: {}", nav_url));
            if scheme.eq_ignore_ascii_case("magnet") {
                // Intercept magnet links cleanly & route directly to PrimeStation's PrimeTorrent client!
                let _ = app_for_nav.emit("browser-magnet", nav_url.to_string());
                return false;
            }
            if scheme == "http" || scheme == "https" {
                let _ = app_for_nav.emit("browser-url-changed", nav_url.to_string());
            }
            true
        })
        .on_page_load(move |_wv, payload| {
            let url_str = payload.url().to_string();
            match payload.event() {
                PageLoadEvent::Started => {
                    logger::info("browser", &format!("page_load STARTED: {}", url_str));
                    let _ = app_for_load.emit(
                        "browser-load-state",
                        BrowserLoadStatePayload {
                            status: "started".into(),
                            url: url_str,
                            error: None,
                        },
                    );
                }
                PageLoadEvent::Finished => {
                    logger::info("browser", &format!("page_load FINISHED: {}", url_str));
                    let _ = app_for_load.emit(
                        "browser-load-state",
                        BrowserLoadStatePayload {
                            status: "finished".into(),
                            url: url_str,
                            error: None,
                        },
                    );
                }
            }
        })
        .on_new_window(move |popup_url, _features| {
            let scheme = popup_url.scheme();
            logger::info("browser", &format!("on_new_window intercepted: {}", popup_url));
            if scheme.eq_ignore_ascii_case("magnet") {
                let _ = app_for_popup.emit("browser-magnet", popup_url.to_string());
                return NewWindowResponse::Deny;
            }
            if scheme == "http" || scheme == "https" {
                // Redirect target="_blank" links cleanly inside the same console browser viewport!
                if let Some(wv) = app_for_popup.get_webview(BROWSER_LABEL) {
                    let _ = wv.navigate(popup_url.clone());
                }
            }
            NewWindowResponse::Deny
        });

    #[cfg(target_os = "windows")]
    {
        builder = builder.data_directory(profile_dir.to_path_buf());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = profile_dir;
    }

    let _ = app.emit(
        "browser-load-state",
        BrowserLoadStatePayload {
            status: "started".into(),
            url: parsed.to_string(),
            error: None,
        },
    );

    let child = window
        .add_child(
            builder,
            LogicalPosition::new(safe_x, safe_y),
            LogicalSize::new(safe_w, safe_h),
        )
        .map_err(|e| {
            let msg = format!("Failed to create embedded browser WebView: {}", e);
            logger::error("browser", &msg);
            let _ = app.emit(
                "browser-load-state",
                BrowserLoadStatePayload {
                    status: "error".into(),
                    url: parsed.to_string(),
                    error: Some(msg.clone()),
                },
            );
            msg
        })?;

    let _ = child.show();
    ensure_browser_on_top();
    // Follow-up Z-order promotions after WebView2 finishes creating its Chrome_WidgetWin_0 child HWND
    #[cfg(target_os = "windows")]
    {
        std::thread::spawn(|| {
            for delay_ms in [150u64, 500u64, 1200u64] {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                win32_browser_zorder::bring_child_browser_to_top();
            }
        });
    }
    logger::info("browser", &format!("Embedded prime-browser WebView created & shown for {}", parsed));

    let _ = app.emit("browser-url-changed", parsed.to_string());
    let _ = app.emit("browser-opened", parsed.to_string());
    Ok(parsed.to_string())
}

pub fn set_bounds(app: &AppHandle, x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        wv.set_position(LogicalPosition::new(x.max(0.0), y.max(0.0)))
            .map_err(|e| {
                logger::warn("browser", &format!("set_bounds position err: {}", e));
                e.to_string()
            })?;
        wv.set_size(LogicalSize::new(width.max(100.0), height.max(100.0)))
            .map_err(|e| {
                logger::warn("browser", &format!("set_bounds size err: {}", e));
                e.to_string()
            })?;
        ensure_browser_on_top();
    }
    Ok(())
}

pub fn set_visible(app: &AppHandle, visible: bool) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        if visible {
            wv.show().map_err(|e| {
                logger::warn("browser", &format!("set_visible(true) err: {}", e));
                e.to_string()
            })?;
            ensure_browser_on_top();
        } else {
            wv.hide().map_err(|e| {
                logger::warn("browser", &format!("set_visible(false) err: {}", e));
                e.to_string()
            })?;
        }
    }
    Ok(())
}

pub fn go_back(app: &AppHandle) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        wv.eval("window.history.back();").map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn go_forward(app: &AppHandle) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        wv.eval("window.history.forward();")
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn reload(app: &AppHandle) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        logger::info("browser", "Reloading active page");
        wv.eval("window.location.reload();")
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn close(app: &AppHandle) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        logger::info("browser", "Closing embedded prime-browser WebView");
        // Immediately silence & release all HTML5 video/audio elements before destroying WebView
        let _ = wv.eval(
            "try{document.querySelectorAll('video,audio').forEach(function(m){m.pause();m.muted=true;m.src='';m.load();});}catch(_){}",
        );
        if let Ok(blank) = url::Url::parse("about:blank") {
            let _ = wv.navigate(blank);
        }
        let _ = wv.hide();
        wv.close().map_err(|e| e.to_string())?;
    }
    let _ = app.emit("browser-closed", true);
    Ok(())
}

pub fn controller_action(
    app: &AppHandle,
    action: &str,
    dx: f64,
    dy: f64,
    text: Option<String>,
) -> Result<(), String> {
    let Some(wv) = app.get_webview(BROWSER_LABEL) else {
        return Ok(());
    };
    let script = match action {
        "move" => format!(
            "window.__primeCursorMove && window.__primeCursorMove({:.2}, {:.2});",
            dx, dy
        ),
        "click" => "window.__primeCursorClick && window.__primeCursorClick();".to_string(),
        "scroll" => format!(
            "window.__primeScroll && window.__primeScroll({:.2}, {:.2});",
            dx, dy
        ),
        "type" => {
            let escaped =
                serde_json::to_string(&text.unwrap_or_default()).unwrap_or_else(|_| "\"\"".into());
            format!(
                "window.__primeTypeText && window.__primeTypeText({});",
                escaped
            )
        }
        _ => return Ok(()),
    };
    wv.eval(&script).map_err(|e| e.to_string())
}

fn normalize_url(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return "https://www.google.com".to_string();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    if trimmed.contains('.') && !trimmed.contains(' ') {
        return format!("https://{}", trimmed);
    }
    let query = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect::<String>();
    format!("https://www.google.com/search?q={}", query)
}
