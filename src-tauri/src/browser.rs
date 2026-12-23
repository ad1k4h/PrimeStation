use crate::logger;
use std::path::Path;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl};

const BROWSER_LABEL: &str = "prime-browser";
const BRIDGE_HOST: &str = "__primestation_bridge__.invalid";

/// Modern desktop Chrome User-Agent so websites (YouTube, Twitch, nCore, Google, etc.)
/// render full desktop layouts and never reject or downgrade the embedded WebView2 browser.
const DESKTOP_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[cfg(target_os = "windows")]
mod win32_browser {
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
    const KEYEVENTF_KEYUP: u32 = 0x0002;

    const VK_TAB: u8 = 0x09;
    const VK_RETURN: u8 = 0x0D;
    const VK_ESCAPE: u8 = 0x1B;
    const VK_LEFT: u8 = 0x25;
    const VK_RIGHT: u8 = 0x27;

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
        fn IsWindowEnabled(hWnd: HWND) -> BOOL;
        fn GetForegroundWindow() -> HWND;
        fn GetLastActivePopup(hWnd: HWND) -> HWND;
        fn SetForegroundWindow(hWnd: HWND) -> BOOL;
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
        fn keybd_event(bVk: u8, bScan: u8, dwFlags: u32, dwExtraInfo: usize);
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
                if GetWindowRect(hwnd, &mut r) != 0
                    && (r.right - r.left) >= 400
                    && (r.bottom - r.top) >= 300
                {
                    ctx.main_hwnd = hwnd;
                    return 0;
                }
            }
            1
        }
    }

    fn find_main_hwnd() -> HWND {
        unsafe {
            let mut main_ctx = MainCtx {
                pid: std::process::id(),
                main_hwnd: std::ptr::null_mut(),
            };
            EnumWindows(enum_main_cb, &mut main_ctx as *mut MainCtx as LPARAM);
            main_ctx.main_hwnd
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
            let main_hwnd = find_main_hwnd();
            if main_hwnd.is_null() {
                return;
            }
            let mut main_rect = RECT::default();
            if GetWindowRect(main_hwnd, &mut main_rect) == 0 {
                return;
            }
            let mut child_ctx = ChildCtx {
                main_hwnd,
                main_top: main_rect.top,
                promoted: 0,
            };
            EnumChildWindows(
                main_hwnd,
                enum_child_cb,
                &mut child_ctx as *mut ChildCtx as LPARAM,
            );
        }
    }

    fn tap_vk(vk: u8) {
        unsafe {
            keybd_event(vk, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(16));
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
    }

    /// Detects if a native Windows / WebView2 modal popup (e.g. `confirm()`, `prompt()`, `beforeunload`,
    /// auth/security dialog) is currently disabling or overlaying PrimeStation's main window.
    /// Runs directly on the unblocked DualSense HID thread so controller Cross/Circle/D-Pad
    /// can ALWAYS confirm or dismiss ANY Windows popup dialog even when JS is frozen!
    pub fn try_dispatch_to_native_popup(action: &str) -> bool {
        unsafe {
            let main_hwnd = find_main_hwnd();
            if main_hwnd.is_null() {
                return false;
            }
            let main_disabled = IsWindowEnabled(main_hwnd) == 0;
            let popup = GetLastActivePopup(main_hwnd);
            let fg = GetForegroundWindow();

            let mut pr = RECT::default();
            let owned_popup_sized = !popup.is_null()
                && popup != main_hwnd
                && IsWindowVisible(popup) != 0
                && GetWindowRect(popup, &mut pr) != 0
                && (pr.right - pr.left) >= 140
                && (pr.bottom - pr.top) >= 70;
            let has_owned_popup = owned_popup_sized;
            let has_modal_fg = main_disabled && !fg.is_null() && fg != main_hwnd && IsWindowVisible(fg) != 0;

            if !has_owned_popup && !has_modal_fg {
                return false;
            }

            let target = if has_owned_popup { popup } else { fg };
            if fg != target {
                SetForegroundWindow(target);
            }

            let vk = match action {
                "cross" | "touchpad" => Some(VK_RETURN),
                "circle" => Some(VK_ESCAPE),
                "left" | "up" => Some(VK_LEFT),
                "right" | "down" => Some(VK_RIGHT),
                "options" | "r1" | "l1" => Some(VK_TAB),
                _ => None,
            };

            if let Some(code) = vk {
                logger::info(
                    "browser",
                    &format!(
                        "Native Windows popup detected (main_disabled={}) — sending VK=0x{:02X} for action '{}'",
                        main_disabled, code, action
                    ),
                );
                tap_vk(code);
                return true;
            }
            true
        }
    }
}

fn ensure_browser_on_top() {
    #[cfg(target_os = "windows")]
    {
        win32_browser::bring_child_browser_to_top();
    }
}

/// Called directly from the DualSense HID thread (never blocked by WebView2 modal loops!)
/// so native Windows / WebView2 popups (`confirm()`, `prompt()`, `beforeunload`, etc.)
/// can ALWAYS be confirmed (`✕`), cancelled (`○`), or navigated (`← / →`) with a controller!
pub fn try_dispatch_to_native_popup(action: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        win32_browser::try_dispatch_to_native_popup(action)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = action;
        false
    }
}

/// Injected BEFORE any site script inside the embedded native WebView so websites become
/// 100% console-native & DualSense-controllable:
/// - Auto-opens PrimeStation's on-screen Virtual Keyboard whenever ANY text/login/password/search
///   input (or its `<label>`) is clicked!
/// - Replaces blocking `window.alert(...)` popups with PrimeStation's PS5-style Console Alert Modal!
/// - Replaces native `<select>` dropdowns with PrimeStation's Console Option Picker!
/// - Provides a glowing living-room virtual cursor with live hover highlight (clickable vs text input),
///   smooth scrolling, D-Pad form/element jumping (prioritizing visible modals!), and smart form fill
///   that auto-advances from Username -> Password -> Login without premature submit!
const CONTROLLER_BRIDGE_SCRIPT: &str = r#"
(function() {
  if (window.__primeBrowserInit) return;
  window.__primeBrowserInit = true;

  var BRIDGE_ORIGIN = 'https://__primestation_bridge__.invalid/';
  var cx = Math.round(window.innerWidth * 0.5);
  var cy = Math.round(window.innerHeight * 0.5);
  var cursorEl = null;
  var badgeEl = null;
  var highlightEl = null;
  var hideTimer = null;
  var lastKbBridgeTs = 0;
  var lastClickTs = 0;
  var suppressClickUntil = 0;

  function sendBridge(path, params) {
    try {
      var qs = new URLSearchParams();
      for (var k in params) {
        if (Object.prototype.hasOwnProperty.call(params, k) && params[k] !== undefined && params[k] !== null) {
          qs.set(k, String(params[k]));
        }
      }
      var targetUrl = BRIDGE_ORIGIN + path + '?' + qs.toString();
      window.location.href = targetUrl;
    } catch (_) {}
  }

  // Override blocking window.alert() BEFORE page scripts load so sites NEVER trap console users!
  try {
    window.alert = function(msg) {
      sendBridge('dialog', {
        kind: 'alert',
        message: msg === undefined || msg === null ? '' : String(msg)
      });
    };
  } catch (_) {}

  function isTextInput(el) {
    if (!el || el.disabled || el.readOnly) return false;
    var tag = (el.tagName || '').toUpperCase();
    if (tag === 'TEXTAREA') return true;
    if (el.isContentEditable) return true;
    if (tag === 'INPUT') {
      var tp = (el.type || 'text').toLowerCase();
      return tp === 'text' || tp === 'password' || tp === 'email' || tp === 'search'
        || tp === 'url' || tp === 'tel' || tp === 'number' || tp === '';
    }
    return false;
  }

  function resolveInputFromNode(node) {
    if (!node || node.nodeType !== 1) return null;
    if (isTextInput(node)) return node;
    var closestInput = node.closest ? node.closest('input, textarea, [contenteditable="true"]') : null;
    if (isTextInput(closestInput)) return closestInput;
    var lbl = node.closest ? node.closest('label') : null;
    if (lbl) {
      if (lbl.htmlFor) {
        var linked = document.getElementById(lbl.htmlFor);
        if (isTextInput(linked)) return linked;
      }
      var inside = lbl.querySelector('input, textarea');
      if (isTextInput(inside)) return inside;
    }
    return null;
  }

  function getFieldLabel(el) {
    try {
      if (el.id) {
        var lbl = document.querySelector('label[for="' + CSS.escape(el.id) + '"]');
        if (lbl && lbl.textContent && lbl.textContent.trim()) {
          return lbl.textContent.trim().replace(/[:*]\s*$/, '').slice(0, 60);
        }
      }
      var parentLbl = el.closest ? el.closest('label') : null;
      if (parentLbl && parentLbl.textContent) {
        var txt = parentLbl.textContent.trim().replace(/[:*]\s*$/, '');
        if (txt) return txt.slice(0, 60);
      }
      var aria = el.getAttribute('aria-label') || el.getAttribute('placeholder') || el.getAttribute('title');
      if (aria && aria.trim()) return aria.trim().slice(0, 60);
      // Check preceding sibling/table cell label (very common on classic login forms like nCore!)
      var td = el.closest ? el.closest('td') : null;
      if (td && td.previousElementSibling && td.previousElementSibling.textContent) {
        var prevTxt = td.previousElementSibling.textContent.trim().replace(/[:*]\s*$/, '');
        if (prevTxt && prevTxt.length <= 45) return prevTxt;
      }
      var nm = (el.getAttribute('name') || '').trim();
      if (nm) return nm.slice(0, 40);
    } catch (_) {}
    return ((el.type || '').toLowerCase() === 'password') ? 'Password' : 'Text Input';
  }

  function isSingleSearchForm(el) {
    try {
      if ((el.type || '').toLowerCase() === 'search') return true;
      var form = el.form || (el.closest ? el.closest('form') : null);
      if (!form) return false;
      var inputs = Array.prototype.slice.call(form.querySelectorAll('input, textarea')).filter(function(i) {
        return isTextInput(i) && i.offsetParent !== null;
      });
      var hasPassword = inputs.some(function(i) { return (i.type || '').toLowerCase() === 'password'; });
      return inputs.length === 1 && !hasPassword;
    } catch (_) {
      return false;
    }
  }

  function triggerVirtualKeyboardFor(el) {
    if (!isTextInput(el)) return false;
    var now = Date.now();
    if (now < suppressClickUntil || (now - lastKbBridgeTs < 450)) return true;
    lastKbBridgeTs = now;
    window.__primeTargetInput = el;
    try { el.focus({ preventScroll: true }); } catch (_) {}
    var curVal = el.isContentEditable ? (el.innerText || '') : (el.value || '');
    var inputType = (el.type || 'text').toLowerCase();
    sendBridge('keyboard', {
      title: getFieldLabel(el),
      value: curVal.slice(0, 400),
      inputType: inputType,
      placeholder: (el.getAttribute('placeholder') || '').slice(0, 80),
      singleField: isSingleSearchForm(el) ? '1' : '0'
    });
    return true;
  }

  function triggerSelectPickerFor(sel) {
    if (!sel || (sel.tagName || '').toUpperCase() !== 'SELECT') return false;
    window.__primeTargetSelect = sel;
    var opts = [];
    for (var i = 0; i < sel.options.length && i < 60; i++) {
      opts.push({
        index: i,
        label: (sel.options[i].textContent || sel.options[i].value || '').trim().slice(0, 60),
        selected: i === sel.selectedIndex
      });
    }
    sendBridge('select', {
      title: getFieldLabel(sel),
      options: JSON.stringify(opts)
    });
    return true;
  }

  function ensureOverlays() {
    if (!document.body) return false;
    if (!highlightEl || !document.body.contains(highlightEl)) {
      highlightEl = document.createElement('div');
      highlightEl.id = '__primestation_hover_box';
      highlightEl.style.cssText = [
        'position:fixed',
        'left:0',
        'top:0',
        'width:0',
        'height:0',
        'border-radius:8px',
        'border:2px solid rgba(56, 189, 248, 0.9)',
        'background:rgba(56, 189, 248, 0.12)',
        'box-shadow:0 0 18px rgba(56, 189, 248, 0.45)',
        'pointer-events:none',
        'z-index:2147483646',
        'transition:all 0.08s ease',
        'opacity:0'
      ].join(';');
      document.body.appendChild(highlightEl);
    }
    if (!cursorEl || !document.body.contains(cursorEl)) {
      cursorEl = document.createElement('div');
      cursorEl.id = '__primestation_cursor';
      cursorEl.style.cssText = [
        'position:fixed',
        'left:0',
        'top:0',
        'width:28px',
        'height:28px',
        'margin-left:-14px',
        'margin-top:-14px',
        'border-radius:50%',
        'border:2.5px solid #ffffff',
        'background:rgba(0, 112, 209, 0.38)',
        'box-shadow:0 0 20px rgba(56, 189, 255, 0.95), inset 0 0 8px rgba(255,255,255,0.55)',
        'pointer-events:none',
        'z-index:2147483647',
        'transition:transform 0.06s ease, opacity 0.25s ease, border-color 0.12s ease, background 0.12s ease',
        'opacity:0',
        'display:flex',
        'align-items:center',
        'justify-content:center'
      ].join(';');
      badgeEl = document.createElement('span');
      badgeEl.style.cssText = [
        'position:absolute',
        'left:24px',
        'top:-6px',
        'padding:2px 7px',
        'border-radius:999px',
        'background:rgba(8,14,28,0.92)',
        'border:1px solid rgba(56,189,248,0.7)',
        'color:#e0f2fe',
        'font:600 11px/1.2 system-ui,sans-serif',
        'white-space:nowrap',
        'box-shadow:0 4px 12px rgba(0,0,0,0.55)',
        'display:none'
      ].join(';');
      cursorEl.appendChild(badgeEl);
      document.body.appendChild(cursorEl);
    }
    return true;
  }

  function updateHoverVisuals(target) {
    if (!ensureOverlays()) return;
    var inputEl = resolveInputFromNode(target);
    var interactive = inputEl || (target && target.closest
      ? target.closest('a, button, select, input, textarea, [role="button"], [onclick], summary')
      : null);

    if (inputEl) {
      cursorEl.style.borderColor = '#38bdf8';
      cursorEl.style.background = 'rgba(14, 165, 233, 0.45)';
      if (badgeEl) {
        badgeEl.textContent = '✕ ABC';
        badgeEl.style.display = 'block';
      }
    } else if (interactive) {
      cursorEl.style.borderColor = '#34d399';
      cursorEl.style.background = 'rgba(16, 185, 129, 0.38)';
      if (badgeEl) badgeEl.style.display = 'none';
    } else {
      cursorEl.style.borderColor = '#ffffff';
      cursorEl.style.background = 'rgba(0, 112, 209, 0.35)';
      if (badgeEl) badgeEl.style.display = 'none';
    }

    if (interactive && interactive.getBoundingClientRect) {
      var r = interactive.getBoundingClientRect();
      if (r.width > 4 && r.height > 4 && r.width < window.innerWidth * 0.92) {
        highlightEl.style.left = (r.left - 3) + 'px';
        highlightEl.style.top = (r.top - 3) + 'px';
        highlightEl.style.width = (r.width + 6) + 'px';
        highlightEl.style.height = (r.height + 6) + 'px';
        highlightEl.style.borderColor = inputEl ? 'rgba(56, 189, 248, 0.95)' : 'rgba(52, 211, 153, 0.85)';
        highlightEl.style.opacity = '1';
      } else {
        highlightEl.style.opacity = '0';
      }
    } else {
      highlightEl.style.opacity = '0';
    }
  }

  function showCursor(scale) {
    if (!ensureOverlays()) return;
    var sc = scale || 1;
    cursorEl.style.transform = 'translate3d(' + Math.round(cx) + 'px,' + Math.round(cy) + 'px,0) scale(' + sc + ')';
    cursorEl.style.opacity = '1';
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = setTimeout(function() {
      if (cursorEl) cursorEl.style.opacity = '0';
      if (highlightEl) highlightEl.style.opacity = '0';
    }, 4500);
  }

  function snapCursorToElement(el) {
    if (!el || !el.getBoundingClientRect) return;
    try { el.scrollIntoView({ behavior: 'smooth', block: 'center', inline: 'nearest' }); } catch (_) {}
    setTimeout(function() {
      var r = el.getBoundingClientRect();
      cx = Math.max(8, Math.min(window.innerWidth - 8, r.left + r.width * 0.5));
      cy = Math.max(8, Math.min(window.innerHeight - 8, r.top + r.height * 0.5));
      showCursor(1.06);
      updateHoverVisuals(el);
    }, 60);
  }

  // Listen for direct clicks on text inputs (touchpad / mouse / controller) -> auto-open Virtual Keyboard!
  document.addEventListener('click', function(ev) {
    if (Date.now() < suppressClickUntil) return;
    lastClickTs = Date.now();
    var inputEl = resolveInputFromNode(ev.target);
    if (inputEl) {
      triggerVirtualKeyboardFor(inputEl);
      return;
    }
    var sel = ev.target && ev.target.closest ? ev.target.closest('select') : null;
    if (sel) {
      ev.preventDefault();
      triggerSelectPickerFor(sel);
    }
  }, true);

  // Catch custom input wrappers (<span>/<div> overlays that programmatically call input.focus() on click),
  // WITHOUT firing unwantedly on page-load autofocus!
  document.addEventListener('focusin', function(ev) {
    var now = Date.now();
    if (now < suppressClickUntil || (now - lastClickTs > 320)) return;
    if (isTextInput(ev.target)) {
      triggerVirtualKeyboardFor(ev.target);
    }
  }, true);

  window.__primeCursorMove = function(dx, dy) {
    cx = Math.max(4, Math.min(window.innerWidth - 4, cx + dx));
    cy = Math.max(4, Math.min(window.innerHeight - 4, cy + dy));
    showCursor(1);
    var target = document.elementFromPoint(cx, cy);
    updateHoverVisuals(target);
    if (target) {
      target.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: cx, clientY: cy }));
      target.dispatchEvent(new MouseEvent('mouseover', { bubbles: true, clientX: cx, clientY: cy }));
    }
  };

  window.__primeCursorClick = function() {
    lastClickTs = Date.now();
    showCursor(0.78);
    setTimeout(function() { showCursor(1); }, 110);
    var target = document.elementFromPoint(cx, cy);
    if (!target) return;

    // 1. Check text input (or <label> linked to text input) -> open Console Virtual Keyboard immediately!
    var inputEl = resolveInputFromNode(target);
    if (inputEl) {
      triggerVirtualKeyboardFor(inputEl);
      return;
    }

    // 2. Check <select> dropdown -> open Console Select Picker!
    var sel = target.closest ? target.closest('select') : null;
    if (sel) {
      triggerSelectPickerFor(sel);
      return;
    }

    // 3. Normal button / link / checkbox click
    if (typeof target.focus === 'function') {
      try { target.focus({ preventScroll: true }); } catch (_) {}
    }
    target.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, clientX: cx, clientY: cy }));
    target.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, cancelable: true, clientX: cx, clientY: cy }));
    target.click();
  };

  window.__primeScroll = function(dx, dy) {
    window.scrollBy({ left: dx, top: dy, behavior: 'auto' });
  };

  window.__primeTypeText = function(text, forceSubmit) {
    suppressClickUntil = Date.now() + 650;
    var active = window.__primeTargetInput || document.activeElement;
    if (!isTextInput(active)) {
      // Fallback: find first visible text input on page
      var cands = document.querySelectorAll('input, textarea, [contenteditable="true"]');
      for (var i = 0; i < cands.length; i++) {
        if (isTextInput(cands[i]) && cands[i].offsetParent !== null) {
          active = cands[i];
          break;
        }
      }
    }
    if (!active) return;

    try { active.focus({ preventScroll: true }); } catch (_) {}

    if (active.isContentEditable) {
      active.innerText = text;
      active.dispatchEvent(new Event('input', { bubbles: true }));
    } else {
      var proto = active.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      var setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
      if (setter) setter.call(active, text);
      else active.value = text;
      active.dispatchEvent(new Event('input', { bubbles: true }));
      active.dispatchEvent(new Event('change', { bubbles: true }));
    }

    // Smart Console Form Behavior:
    // - Single-input search forms (e.g. Google/YouTube search): submit immediately on Done!
    // - Multi-field forms (e.g. Login Username + Password): DO NOT submit prematurely with empty password!
    //   Instead, glide the glowing cursor cleanly to the next input/submit button so user just taps ✕!
    var shouldSubmit = Boolean(forceSubmit) || isSingleSearchForm(active);
    if (shouldSubmit) {
      active.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }));
      active.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }));
      if (active.form) {
        try {
          if (typeof active.form.requestSubmit === 'function') active.form.requestSubmit();
          else active.form.submit();
        } catch (_) {}
      }
    } else if (active.form) {
      try {
        var controls = Array.prototype.slice.call(
          active.form.querySelectorAll('input, textarea, select, button, [type="submit"]')
        ).filter(function(el) {
          if (el.disabled || el.offsetParent === null) return false;
          var tp = (el.type || '').toLowerCase();
          return tp !== 'hidden';
        });
        var idx = controls.indexOf(active);
        if (idx >= 0 && idx + 1 < controls.length) {
          snapCursorToElement(controls[idx + 1]);
        }
      } catch (_) {}
    }
  };

  window.__primeSelectOption = function(idx) {
    suppressClickUntil = Date.now() + 500;
    var sel = window.__primeTargetSelect;
    if (!sel) return;
    if (idx >= 0 && idx < sel.options.length) {
      sel.selectedIndex = idx;
      sel.dispatchEvent(new Event('input', { bubbles: true }));
      sel.dispatchEvent(new Event('change', { bubbles: true }));
    }
  };

  window.__primeOpenFirstInput = function() {
    if (isTextInput(window.__primeTargetInput) && window.__primeTargetInput.offsetParent !== null) {
      triggerVirtualKeyboardFor(window.__primeTargetInput);
      return;
    }
    if (isTextInput(document.activeElement)) {
      triggerVirtualKeyboardFor(document.activeElement);
      return;
    }
    var inputs = document.querySelectorAll('input, textarea, [contenteditable="true"]');
    for (var i = 0; i < inputs.length; i++) {
      var el = inputs[i];
      if (!isTextInput(el) || el.offsetParent === null) continue;
      var r = el.getBoundingClientRect();
      if (r.width >= 30 && r.height >= 16) {
        snapCursorToElement(el);
        triggerVirtualKeyboardFor(el);
        return;
      }
    }
  };

  // D-Pad Left / Right smart element jumper: snaps virtual cursor across inputs, buttons & modal actions!
  window.__primeFocusStep = function(dir) {
    // Prioritize visible modal/dialog overlays if present (cookie banners, login modals, custom popups!)
    var scope = document;
    var modals = document.querySelectorAll('[role="dialog"], [aria-modal="true"], .modal.show, .modal.in, .popup, dialog[open]');
    for (var m = modals.length - 1; m >= 0; m--) {
      var mr = modals[m].getBoundingClientRect();
      if (mr.width > 120 && mr.height > 60 && modals[m].offsetParent !== null) {
        scope = modals[m];
        break;
      }
    }

    var all = Array.prototype.slice.call(
      scope.querySelectorAll('input:not([type="hidden"]), textarea, select, button, a[href], [role="button"], [type="submit"]')
    ).filter(function(el) {
      if (el.disabled || el.offsetParent === null) return false;
      var r = el.getBoundingClientRect();
      return r.width >= 16 && r.height >= 14 && r.bottom >= -200 && r.top <= window.innerHeight + 600;
    });
    if (all.length === 0) return;

    var curTarget = document.elementFromPoint(cx, cy);
    var curEl = curTarget && curTarget.closest
      ? curTarget.closest('input, textarea, select, button, a[href], [role="button"]')
      : null;
    var curIdx = curEl ? all.indexOf(curEl) : -1;
    var nextIdx = curIdx < 0
      ? (dir > 0 ? 0 : all.length - 1)
      : (curIdx + (dir > 0 ? 1 : -1) + all.length) % all.length;

    snapCursorToElement(all[nextIdx]);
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

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserInputRequestPayload {
    pub title: String,
    pub value: String,
    pub input_type: String,
    pub placeholder: String,
    pub single_field: bool,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserDialogRequestPayload {
    pub kind: String,
    pub message: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSelectOption {
    pub index: usize,
    pub label: String,
    pub selected: bool,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSelectRequestPayload {
    pub title: String,
    pub options: Vec<BrowserSelectOption>,
}

#[derive(Debug, PartialEq, Eq)]
enum ParsedBridgeRequest {
    Keyboard(BrowserInputRequestPayload),
    Dialog(BrowserDialogRequestPayload),
    Select(BrowserSelectRequestPayload),
}

fn parse_bridge_url(nav_url: &url::Url) -> Option<ParsedBridgeRequest> {
    if nav_url.host_str() != Some(BRIDGE_HOST) {
        return None;
    }
    let params: std::collections::HashMap<String, String> = nav_url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    match nav_url.path().trim_matches('/') {
        "keyboard" => Some(ParsedBridgeRequest::Keyboard(BrowserInputRequestPayload {
            title: params
                .get("title")
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Text Input".to_string()),
            value: params.get("value").cloned().unwrap_or_default(),
            input_type: params
                .get("inputType")
                .cloned()
                .unwrap_or_else(|| "text".to_string()),
            placeholder: params.get("placeholder").cloned().unwrap_or_default(),
            single_field: params.get("singleField").map(|v| v == "1").unwrap_or(false),
        })),
        "dialog" => Some(ParsedBridgeRequest::Dialog(BrowserDialogRequestPayload {
            kind: params
                .get("kind")
                .cloned()
                .unwrap_or_else(|| "alert".to_string()),
            message: params.get("message").cloned().unwrap_or_default(),
        })),
        "select" => {
            let options = params
                .get("options")
                .and_then(|raw| serde_json::from_str::<Vec<BrowserSelectOption>>(raw).ok())
                .unwrap_or_default();
            Some(ParsedBridgeRequest::Select(BrowserSelectRequestPayload {
                title: params
                    .get("title")
                    .cloned()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Select Option".to_string()),
                options,
            }))
        }
        _ => None,
    }
}

fn handle_bridge_url(app: &AppHandle, nav_url: &url::Url) {
    match parse_bridge_url(nav_url) {
        Some(ParsedBridgeRequest::Keyboard(payload)) => {
            logger::info(
                "browser",
                &format!(
                    "Auto-keyboard requested from webpage (title='{}', type='{}')",
                    payload.title, payload.input_type
                ),
            );
            let _ = app.emit("browser-input-request", payload);
        }
        Some(ParsedBridgeRequest::Dialog(payload)) => {
            logger::info(
                "browser",
                &format!(
                    "Webpage alert dialog intercepted (kind='{}', msg='{}')",
                    payload.kind,
                    payload.message.chars().take(120).collect::<String>()
                ),
            );
            let _ = app.emit("browser-dialog-request", payload);
        }
        Some(ParsedBridgeRequest::Select(payload)) => {
            logger::info(
                "browser",
                &format!(
                    "Webpage select picker requested ('{}', {} options)",
                    payload.title,
                    payload.options.len()
                ),
            );
            let _ = app.emit("browser-select-request", payload);
        }
        None => {}
    }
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

    // Dedicated persistent browser profile directory (cookies/logins like nCore persist cleanly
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
            if nav_url.host_str() == Some(BRIDGE_HOST) {
                handle_bridge_url(&app_for_nav, nav_url);
                return false;
            }
            let scheme = nav_url.scheme();
            logger::info("browser", &format!("on_navigation: {}", nav_url));
            if scheme.eq_ignore_ascii_case("magnet") {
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
    #[cfg(target_os = "windows")]
    {
        std::thread::spawn(|| {
            for delay_ms in [150u64, 500u64, 1200u64] {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                win32_browser::bring_child_browser_to_top();
            }
        });
    }
    logger::info(
        "browser",
        &format!("Embedded prime-browser WebView created & shown for {}", parsed),
    );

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

pub fn set_zoom(app: &AppHandle, factor: f64) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        let clamped = factor.clamp(0.75, 2.0);
        logger::info("browser", &format!("Setting browser zoom to {:.0}%", clamped * 100.0));
        wv.set_zoom(clamped).map_err(|e| e.to_string())?;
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
    // If a native Windows modal popup is currently active, drive it directly instead of blocking on eval()!
    if matches!(action, "click" | "focus_step") {
        let popup_act = if action == "click" {
            "cross"
        } else if dx < 0.0 {
            "left"
        } else {
            "right"
        };
        if try_dispatch_to_native_popup(popup_act) {
            return Ok(());
        }
    }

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
        "focus_step" => format!(
            "window.__primeFocusStep && window.__primeFocusStep({});",
            if dx < 0.0 { -1 } else { 1 }
        ),
        "open_first_input" => {
            "window.__primeOpenFirstInput && window.__primeOpenFirstInput();".to_string()
        }
        "select_option" => format!(
            "window.__primeSelectOption && window.__primeSelectOption({});",
            dx.max(0.0) as usize
        ),
        "type" => {
            let escaped =
                serde_json::to_string(&text.unwrap_or_default()).unwrap_or_else(|_| "\"\"".into());
            let force_submit = dx > 0.5;
            format!(
                "window.__primeTypeText && window.__primeTypeText({}, {});",
                escaped,
                if force_submit { "true" } else { "false" }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bridge_keyboard_and_dialog_urls() {
        let kb_url = url::Url::parse(
            "https://__primestation_bridge__.invalid/keyboard?title=Felhaszn%C3%A1l%C3%B3n%C3%A9v&value=ad1k4h&inputType=text&placeholder=Nev&singleField=0",
        )
        .unwrap();
        assert_eq!(
            parse_bridge_url(&kb_url),
            Some(ParsedBridgeRequest::Keyboard(BrowserInputRequestPayload {
                title: "Felhasználónév".into(),
                value: "ad1k4h".into(),
                input_type: "text".into(),
                placeholder: "Nev".into(),
                single_field: false,
            }))
        );

        let dlg_url = url::Url::parse(
            "https://__primestation_bridge__.invalid/dialog?kind=alert&message=Hib%C3%A1s%20jelsz%C3%B3!",
        )
        .unwrap();
        assert_eq!(
            parse_bridge_url(&dlg_url),
            Some(ParsedBridgeRequest::Dialog(BrowserDialogRequestPayload {
                kind: "alert".into(),
                message: "Hibás jelszó!".into(),
            }))
        );

        let real_url = url::Url::parse("https://ncore.pro/login.php").unwrap();
        assert_eq!(parse_bridge_url(&real_url), None);
    }
}
