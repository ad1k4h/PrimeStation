use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl};

const BROWSER_LABEL: &str = "prime-browser";

/// Injected into every page inside the embedded native WebView so the user can
/// control websites 100% with a DualSense controller (virtual cursor, click, smooth scroll, zoom).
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

pub fn open_or_navigate(
    app: &AppHandle,
    raw_url: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<String, String> {
    let normalized = normalize_url(raw_url);
    let parsed = url::Url::parse(&normalized).map_err(|e| format!("Invalid URL: {}", e))?;

    if let Some(existing) = app.get_webview(BROWSER_LABEL) {
        let _ = existing.set_position(LogicalPosition::new(x, y));
        let _ = existing.set_size(LogicalSize::new(width.max(320.0), height.max(200.0)));
        let _ = existing.show();
        existing
            .navigate(parsed.clone())
            .map_err(|e| e.to_string())?;
        let _ = app.emit("browser-url-changed", parsed.to_string());
        let _ = app.emit("browser-opened", parsed.to_string());
        return Ok(parsed.to_string());
    }

    let window = app
        .get_window("main")
        .ok_or_else(|| "Main window not available".to_string())?;

    let app_for_nav = app.clone();
    let builder = WebviewBuilder::new(BROWSER_LABEL, WebviewUrl::External(parsed.clone()))
        .initialization_script(CONTROLLER_BRIDGE_SCRIPT)
        .on_navigation(move |nav_url| {
            let scheme = nav_url.scheme();
            if scheme.eq_ignore_ascii_case("magnet") {
                // Intercept magnet links cleanly & route directly to PrimeStation's Transmission client!
                let _ = app_for_nav.emit("browser-magnet", nav_url.to_string());
                return false;
            }
            if scheme == "http" || scheme == "https" {
                let _ = app_for_nav.emit("browser-url-changed", nav_url.to_string());
            }
            true
        });

    window
        .add_child(
            builder,
            LogicalPosition::new(x, y),
            LogicalSize::new(width.max(320.0), height.max(200.0)),
        )
        .map_err(|e| format!("Failed to create embedded browser: {}", e))?;

    let _ = app.emit("browser-url-changed", parsed.to_string());
    let _ = app.emit("browser-opened", parsed.to_string());
    Ok(parsed.to_string())
}

pub fn set_bounds(app: &AppHandle, x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        wv.set_position(LogicalPosition::new(x, y))
            .map_err(|e| e.to_string())?;
        wv.set_size(LogicalSize::new(width.max(100.0), height.max(100.0)))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn set_visible(app: &AppHandle, visible: bool) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
        if visible {
            wv.show().map_err(|e| e.to_string())?;
        } else {
            wv.hide().map_err(|e| e.to_string())?;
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
        wv.eval("window.location.reload();")
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn close(app: &AppHandle) -> Result<(), String> {
    if let Some(wv) = app.get_webview(BROWSER_LABEL) {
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

pub fn controller_action(app: &AppHandle, action: &str, dx: f64, dy: f64, text: Option<String>) -> Result<(), String> {
    let Some(wv) = app.get_webview(BROWSER_LABEL) else {
        return Ok(());
    };
    let script = match action {
        "move" => format!("window.__primeCursorMove && window.__primeCursorMove({:.2}, {:.2});", dx, dy),
        "click" => "window.__primeCursorClick && window.__primeCursorClick();".to_string(),
        "scroll" => format!("window.__primeScroll && window.__primeScroll({:.2}, {:.2});", dx, dy),
        "type" => {
            let escaped = serde_json::to_string(&text.unwrap_or_default()).unwrap_or_else(|_| "\"\"".into());
            format!("window.__primeTypeText && window.__primeTypeText({});", escaped)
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
