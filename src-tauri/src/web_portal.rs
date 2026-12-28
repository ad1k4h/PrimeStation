//! Embedded LAN Web Companion Portal (`web_portal.rs`) — Pure-Rust Async HTTP/1.1 Server!
//!
//! Lets users remotely manage **PrimeTorrent** (paste magnet links, upload `.torrent` files,
//! pause/resume/remove torrents, monitor live speeds) AND browse/stream/download **Screenshots
//! & Instant Replay clips** from any phone, tablet, or browser on the local network — protected
//! by optional username + password authentication (sleek login UI + HTTP Basic Auth), running on
//! any user-configured TCP port!

use crate::models::WebPortalSettings;
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::VecDeque;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPortalStatus {
    pub running: bool,
    pub port: u16,
    pub lan_ip: String,
    pub url: String,
    pub auth_enabled: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebActivityEntry {
    pub timestamp: String,
    pub ip: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
}

struct RunningServer {
    port: u16,
    shutdown_tx: watch::Sender<bool>,
}

pub struct WebPortalManager {
    server: Mutex<Option<RunningServer>>,
    last_error: Arc<Mutex<Option<String>>>,
    activity: Arc<Mutex<VecDeque<WebActivityEntry>>>,
}

impl WebPortalManager {
    pub fn new() -> Self {
        Self {
            server: Mutex::new(None),
            last_error: Arc::new(Mutex::new(None)),
            activity: Arc::new(Mutex::new(VecDeque::with_capacity(32))),
        }
    }

    pub fn push_activity(&self, ip: &str, kind: &str, title: &str, subtitle: &str) {
        if let Ok(mut log) = self.activity.lock() {
            log.push_front(WebActivityEntry {
                timestamp: Utc::now().to_rfc3339(),
                ip: ip.to_string(),
                kind: kind.to_string(),
                title: title.to_string(),
                subtitle: subtitle.to_string(),
            });
            while log.len() > 25 {
                log.pop_back();
            }
        }
    }

    pub fn recent_activity(&self) -> Vec<WebActivityEntry> {
        self.activity
            .lock()
            .map(|l| l.iter().take(15).cloned().collect())
            .unwrap_or_default()
    }

    pub fn status(&self, cfg: &WebPortalSettings) -> WebPortalStatus {
        let lan_ip = detect_lan_ip();
        let (running, active_port) = self
            .server
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| (true, s.port)))
            .unwrap_or((false, cfg.port.max(1024)));
        let error = self.last_error.lock().ok().and_then(|g| g.clone());
        WebPortalStatus {
            running,
            port: active_port,
            url: format!("http://{}:{}", lan_ip, active_port),
            lan_ip,
            auth_enabled: !cfg.password.trim().is_empty(),
            error,
        }
    }

    pub fn stop(&self) {
        if let Ok(mut g) = self.server.lock() {
            if let Some(srv) = g.take() {
                let _ = srv.shutdown_tx.send(true);
                crate::logger::info("web_portal", &format!("Stopped Web Portal on port {}", srv.port));
            }
        }
        if let Ok(mut e) = self.last_error.lock() {
            *e = None;
        }
    }

    pub fn apply_settings(&self, app: AppHandle, cfg: WebPortalSettings) {
        if !cfg.enabled {
            self.stop();
            return;
        }

        let target_port = cfg.port.clamp(1024, 65535);
        // If already running on the exact same port, live requests read AppState.settings dynamically!
        if let Ok(g) = self.server.lock() {
            if let Some(ref srv) = *g {
                if srv.port == target_port {
                    return;
                }
            }
        }

        self.stop();
        ensure_windows_firewall_port(target_port);

        let (tx, mut rx) = watch::channel(false);
        if let Ok(mut g) = self.server.lock() {
            *g = Some(RunningServer {
                port: target_port,
                shutdown_tx: tx,
            });
        }
        if let Ok(mut e) = self.last_error.lock() {
            *e = None;
        }

        let err_arc = Arc::clone(&self.last_error);
        tauri::async_runtime::spawn(async move {
            let bind_addr = SocketAddr::from(([0, 0, 0, 0], target_port));
            let listener = match TcpListener::bind(bind_addr).await {
                Ok(l) => l,
                Err(e) => {
                    let msg = format!("Port {} bind failed: {}", target_port, e);
                    crate::logger::warn("web_portal", &msg);
                    if let Ok(mut eg) = err_arc.lock() {
                        *eg = Some(msg);
                    }
                    return;
                }
            };
            crate::logger::info(
                "web_portal",
                &format!(
                    "PrimeStation Web Portal listening on http://{}:{}",
                    detect_lan_ip(),
                    target_port
                ),
            );

            loop {
                tokio::select! {
                    changed = rx.changed() => {
                        if changed.is_err() || *rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, peer)) => {
                                let app_c = app.clone();
                                tokio::spawn(async move {
                                    let _ = handle_connection(app_c, stream, peer).await;
                                });
                            }
                            Err(_) => {
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                            }
                        }
                    }
                }
            }
        });
    }
}

impl Drop for WebPortalManager {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn detect_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("1.1.1.1:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") && ip != "0.0.0.0" {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

#[cfg(target_os = "windows")]
fn ensure_windows_firewall_port(port: u16) {
    std::thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                "name=PrimeStation Web Portal",
            ])
            .creation_flags(0x0800_0000)
            .status();
        let _ = std::process::Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=PrimeStation Web Portal",
                "dir=in",
                "action=allow",
                "protocol=TCP",
                &format!("localport={}", port),
            ])
            .creation_flags(0x0800_0000)
            .status();
    });
}

#[cfg(not(target_os = "windows"))]
fn ensure_windows_firewall_port(_port: u16) {}

fn compute_auth_token(user: &str, pass: &str) -> String {
    let mut h = DefaultHasher::new();
    "PrimeStationWebPortalV1".hash(&mut h);
    user.hash(&mut h);
    ":".hash(&mut h);
    pass.hash(&mut h);
    format!("{:016x}", h.finish())
}

struct HttpRequest {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpRequest {
    fn header(&self, name: &str) -> Option<&str> {
        let target = name.to_lowercase();
        self.headers
            .iter()
            .find(|(k, _)| k == &target)
            .map(|(_, v)| v.as_str())
    }

    fn query_flag(&self, key: &str) -> bool {
        self.query
            .split('&')
            .any(|kv| kv == format!("{}=1", key) || kv == format!("{}=true", key))
    }
}

async fn read_http_request(stream: &mut TcpStream) -> Option<HttpRequest> {
    let mut buf = Vec::with_capacity(8192);
    let mut tmp = [0u8; 4096];
    let header_end: usize;

    loop {
        let n = tokio::time::timeout(std::time::Duration::from_secs(12), stream.read(&mut tmp))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    }

    let head_str = String::from_utf8_lossy(&buf[..header_end - 4]);
    let mut lines = head_str.lines();
    let req_line = lines.next()?.trim();
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_uppercase();
    let raw_target = parts.next()?;
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (raw_target.to_string(), String::new()),
    };

    let mut headers = Vec::new();
    let mut content_len: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_lowercase();
            let vl = v.trim().to_string();
            if kl == "content-length" {
                content_len = vl.parse::<usize>().unwrap_or(0);
            }
            headers.push((kl, vl));
        }
    }

    // Cap request body at 25MB (plenty for any .torrent file)
    if content_len > 25 * 1024 * 1024 {
        return None;
    }

    let mut body = Vec::with_capacity(content_len);
    body.extend_from_slice(&buf[header_end..]);
    while body.len() < content_len {
        let n = tokio::time::timeout(std::time::Duration::from_secs(20), stream.read(&mut tmp))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len);

    Some(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn is_authorized(req: &HttpRequest, cfg: &WebPortalSettings) -> bool {
    let pass = cfg.password.trim();
    if pass.is_empty() {
        return true;
    }
    let user = if cfg.username.trim().is_empty() {
        "admin"
    } else {
        cfg.username.trim()
    };
    let expected_token = compute_auth_token(user, pass);

    // 1. Session cookie (`ps_web_auth=<token>`)
    if let Some(cookie_hdr) = req.header("cookie") {
        for part in cookie_hdr.split(';') {
            if let Some((k, v)) = part.trim().split_once('=') {
                if k.trim() == "ps_web_auth" && v.trim() == expected_token {
                    return true;
                }
            }
        }
    }

    // 2. HTTP Basic Auth (`Authorization: Basic <base64>`)
    if let Some(auth_hdr) = req.header("authorization") {
        if let Some(b64) = auth_hdr.strip_prefix("Basic ") {
            if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                if let Ok(cred) = String::from_utf8(decoded) {
                    if cred == format!("{}:{}", user, pass) {
                        return true;
                    }
                }
            }
        }
    }

    false
}

async fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &[(&str, String)],
    body: &[u8],
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
        status,
        content_type,
        body.len()
    );
    for (k, v) in extra_headers {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}

async fn write_json(stream: &mut TcpStream, status: &str, val: serde_json::Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(&val).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, status, "application/json; charset=utf-8", &[], &bytes).await
}

async fn stream_file_with_range(
    stream: &mut TcpStream,
    file_path: &PathBuf,
    download_name: Option<&str>,
    range_header: Option<&str>,
) -> std::io::Result<()> {
    let Ok(meta) = fs::metadata(file_path) else {
        return write_response(stream, "404 Not Found", "text/plain", &[], b"Not Found").await;
    };
    let total_len = meta.len();
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let content_type = match ext.as_str() {
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    };

    let (start, end, is_partial) = if let Some(rh) = range_header {
        if let Some(spec) = rh.strip_prefix("bytes=") {
            let mut parts = spec.split('-');
            let s = parts.next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
            let e = parts
                .next()
                .and_then(|x| x.parse::<u64>().ok())
                .unwrap_or_else(|| total_len.saturating_sub(1))
                .min(total_len.saturating_sub(1));
            if s <= e && s < total_len {
                (s, e, true)
            } else {
                (0, total_len.saturating_sub(1), false)
            }
        } else {
            (0, total_len.saturating_sub(1), false)
        }
    } else {
        (0, total_len.saturating_sub(1), false)
    };

    let send_len = if total_len == 0 { 0 } else { end - start + 1 };
    let mut head = if is_partial {
        format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
            content_type, send_len, start, end, total_len
        )
    } else {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n",
            content_type, send_len
        )
    };
    if let Some(fname) = download_name {
        let safe = fname.replace(['"', '\r', '\n', '\\', '/'], "_");
        head.push_str(&format!(
            "Content-Disposition: attachment; filename=\"{}\"\r\n",
            safe
        ));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;

    if send_len == 0 {
        return stream.flush().await;
    }

    let mut file = match fs::File::open(file_path) {
        Ok(f) => f,
        Err(_) => return Ok(()),
    };
    let _ = file.seek(SeekFrom::Start(start));
    let mut remaining = send_len;
    let mut chunk = vec![0u8; 65_536];
    while remaining > 0 {
        let to_read = (remaining as usize).min(chunk.len());
        match file.read(&mut chunk[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                stream.write_all(&chunk[..n]).await?;
                remaining = remaining.saturating_sub(n as u64);
            }
            Err(_) => break,
        }
    }
    stream.flush().await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginBody {
    username: String,
    password: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MagnetBody {
    magnet: String,
    download_dir: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ControlBody {
    id: i64,
    action: String,
    delete_local_data: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioBody {
    volume: Option<u8>,
    muted: Option<bool>,
    toggle_mic: Option<bool>,
    device_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PowerBody {
    action: String,
}

async fn handle_connection(
    app: AppHandle,
    mut stream: TcpStream,
    peer: SocketAddr,
) -> std::io::Result<()> {
    let client_ip = peer.ip().to_string();
    let Some(req) = read_http_request(&mut stream).await else {
        return Ok(());
    };

    let Some(state) = app.try_state::<crate::AppState>() else {
        return write_response(&mut stream, "503 Service Unavailable", "text/plain", &[], b"Starting").await;
    };

    let (portal_cfg, tx_cfg, vault_cfg, perf_cfg, lang, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.web_portal.clone(),
                s.transmission.clone(),
                s.save_vault.clone(),
                s.performance.clone(),
                s.language.clone(),
                s.active_profile_id.clone(),
            )
        })
        .unwrap_or_default();

    // Public endpoints: login & logout (BOTH notify PrimeStation with client IP!)
    if req.method == "POST" && req.path == "/api/login" {
        let Ok(body) = serde_json::from_slice::<LoginBody>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "ok": false })).await;
        };
        let expected_user = if portal_cfg.username.trim().is_empty() {
            "admin"
        } else {
            portal_cfg.username.trim()
        };
        let expected_pass = portal_cfg.password.trim();
        let attempted_user = if body.username.trim().is_empty() {
            "(empty)"
        } else {
            body.username.trim()
        };
        if expected_pass.is_empty()
            || (body.username.trim() == expected_user && body.password == expected_pass)
        {
            let token = compute_auth_token(expected_user, expected_pass);
            let cookie = format!("ps_web_auth={}; Path=/; HttpOnly; SameSite=Lax", token);
            let sub = format!("{} • {}", attempted_user, client_ip);
            state.web_portal.push_activity(
                &client_ip,
                "success",
                if lang == "hu" { "Web Portál belépés" } else { "Web Portal Sign-In" },
                &sub,
            );
            crate::notify_web_portal_event(
                &app,
                "Web Portál belépés",
                "Web Portal Sign-In",
                &sub,
                &sub,
                "success",
                "WEB PORTAL",
            );
            return write_response(
                &mut stream,
                "200 OK",
                "application/json",
                &[("Set-Cookie", cookie)],
                br#"{"ok":true}"#,
            )
            .await;
        }
        let fail_sub = format!("{} • {}", attempted_user, client_ip);
        state.web_portal.push_activity(
            &client_ip,
            "warning",
            if lang == "hu" { "Sikertelen belépés" } else { "Failed Sign-In" },
            &fail_sub,
        );
        crate::notify_web_portal_event(
            &app,
            "Sikertelen Web Portál belépés",
            "Failed Web Portal Login",
            &fail_sub,
            &fail_sub,
            "warning",
            "WEB PORTAL",
        );
        return write_json(
            &mut stream,
            "401 Unauthorized",
            serde_json::json!({ "ok": false, "error": "Invalid credentials" }),
        )
        .await;
    }

    if req.method == "POST" && req.path == "/api/logout" {
        state.web_portal.push_activity(
            &client_ip,
            "info",
            if lang == "hu" { "Web Portál kijelentkezés" } else { "Web Portal Sign-Out" },
            &client_ip,
        );
        crate::notify_web_portal_event(
            &app,
            "Web Portál kijelentkezés",
            "Web Portal Sign-Out",
            &client_ip,
            &client_ip,
            "info",
            "WEB PORTAL",
        );
        return write_response(
            &mut stream,
            "200 OK",
            "application/json",
            &[("Set-Cookie", "ps_web_auth=; Path=/; Max-Age=0".to_string())],
            br#"{"ok":true}"#,
        )
        .await;
    }

    // Serve SPA HTML at `/` (renders login form cleanly if unauthenticated, full UI if authenticated!)
    if req.method == "GET" && (req.path == "/" || req.path == "/index.html") {
        let authed = is_authorized(&req, &portal_cfg);
        let html = build_portal_html(&portal_cfg, &lang, authed);
        return write_response(&mut stream, "200 OK", "text/html; charset=utf-8", &[], html.as_bytes()).await;
    }

    // All `/api/*` endpoints require authorization when password is set!
    if !is_authorized(&req, &portal_cfg) {
        return write_response(
            &mut stream,
            "401 Unauthorized",
            "application/json",
            &[("WWW-Authenticate", "Basic realm=\"PrimeStation\"".to_string())],
            br#"{"error":"Unauthorized"}"#,
        )
        .await;
    }

    // --- LIVE DIAGNOSTICS, FPS & NOW-PLAYING API ---
    if req.path == "/api/diagnostics" && req.method == "GET" {
        // Keep lightweight (<0.2ms) in-game hardware polling alive while Web Companion is open!
        state.telemetry.touch_web_companion_lease();
        let fast_tick = req.query_flag("fast");
        let running = state.launcher.get_running();
        let fps = state.diagnostic_hud.get_fps_snapshot();
        let telemetry = state.telemetry.snapshot();
        let controllers = state.dualsense.get_status();
        let sys_info = if fast_tick {
            None
        } else {
            tokio::task::spawn_blocking(crate::system::get_system_info)
                .await
                .ok()
        };

        let running_game_detail = running.as_ref().map(|r| {
            let g_meta = state.games.lock().ok().and_then(|gs| {
                gs.iter().find(|g| g.id == r.game_id).cloned()
            });
            serde_json::json!({
                "gameId": r.game_id,
                "title": r.title,
                "pid": r.pid,
                "startedAt": r.started_at,
                "phase": r.phase,
                "source": g_meta.as_ref().map(|g| &g.source),
                "developer": g_meta.as_ref().map(|g| g.developer.clone()).unwrap_or_default(),
                "graphicsApi": g_meta.as_ref().and_then(|g| g.graphics_api.clone()),
                "detectedTech": g_meta.as_ref().map(|g| g.detected_tech.clone()).unwrap_or_default(),
                "playtimeMinutes": g_meta.as_ref().map(|g| g.playtime_minutes).unwrap_or(0),
                "hasHero": g_meta.as_ref().map(|g| g.hero_path.is_some() || g.cover_path.is_some()).unwrap_or(false),
                "hasCover": g_meta.as_ref().map(|g| g.tile_path.is_some() || g.cover_path.is_some()).unwrap_or(false),
            })
        });

        let games_count = state
            .games
            .lock()
            .map(|gs| gs.iter().filter(|g| !g.hidden).count())
            .unwrap_or(0);
        let (media_count, pending_vault_count) = state
            .captured_media
            .lock()
            .map(|list| {
                let pend = list
                    .iter()
                    .filter(|m| {
                        m.remote_ref.is_none()
                            && m.local_path
                                .as_deref()
                                .map(|p| std::path::Path::new(p).exists())
                                .unwrap_or(false)
                    })
                    .count();
                (list.len(), pend)
            })
            .unwrap_or((0, 0));
        let (trophies_unlocked, trophies_total) = state
            .trophies
            .lock()
            .map(|t| {
                let u: usize = t.iter().map(|x| x.unlocked).sum();
                let tot: usize = t.iter().map(|x| x.total).sum();
                (u, tot)
            })
            .unwrap_or((0, 0));

        let pause_during_game = perf_cfg.game_mode_enabled && perf_cfg.pause_torrents_in_game;
        let audio_state = if fast_tick {
            None
        } else {
            tokio::task::spawn_blocking(crate::connectivity::get_system_audio_state)
                .await
                .ok()
        };
        let hist_all = state.telemetry.history_snapshot();
        let history_tail: Vec<_> = if fast_tick {
            Vec::new()
        } else {
            hist_all
                .into_iter()
                .rev()
                .take(75)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        };
        let activity = state.web_portal.recent_activity();

        let payload = serde_json::json!({
            "runningGame": running_game_detail,
            "fps": {
                "fps": fps.fps,
                "frametimeMs": fps.frametime_ms,
                "low1Fps": fps.low_1_fps,
                "low01Fps": fps.low_01_fps,
                "avgFps": fps.avg_fps,
                "maxFps": fps.max_fps,
                "minFps": fps.min_fps,
            },
            "telemetry": telemetry,
            "history": history_tail,
            "audio": audio_state,
            "activity": activity,
            "system": sys_info,
            "controllers": controllers,
            "vault": {
                "enabled": vault_cfg.enabled,
                "backend": vault_cfg.backend,
                "online": !crate::save_vault::is_vault_offline(),
                "pendingMediaCount": pending_vault_count,
                "deleteLocalAfterUpload": vault_cfg.delete_local_media_after_upload,
            },
            "torrentPolicy": {
                "gameRunning": running.is_some(),
                "runningGameTitle": running.as_ref().map(|r| r.title.clone()),
                "pauseDuringGame": pause_during_game,
                "pausedForGame": state.transmission.is_paused_for_game(),
                "suspendedForIso": state.transmission.is_suspended_for_iso(),
            },
            "counts": {
                "games": games_count,
                "media": media_count,
                "trophiesUnlocked": trophies_unlocked,
                "trophiesTotal": trophies_total,
            }
        });
        return write_json(&mut stream, "200 OK", payload).await;
    }

    // --- GAME LIBRARY API ---
    if req.path == "/api/library" && req.method == "GET" {
        let is_hu = lang == "hu";
        let games = state
            .games
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let trophies = state
            .trophies
            .lock()
            .map(|t| t.clone())
            .unwrap_or_default();
        let media = state
            .captured_media
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default();
        let running_id = state.launcher.get_running().map(|r| r.game_id);

        let mut out: Vec<serde_json::Value> = games
            .into_iter()
            .filter(|g| !g.hidden)
            .map(|g| {
                let tr = trophies.iter().find(|t| t.game_id == g.id);
                let mc = media.iter().filter(|m| m.game_id == g.id).count();
                let desc = if is_hu && !g.description_hu.trim().is_empty() {
                    g.description_hu.clone()
                } else if !g.description_en.trim().is_empty() {
                    g.description_en.clone()
                } else if is_hu {
                    g.short_description_hu.clone()
                } else {
                    g.short_description_en.clone()
                };
                let latest_perf = g.perf_history.iter().max_by(|a, b| a.updated_at.cmp(&b.updated_at));
                let has_cover = g
                    .tile_path
                    .as_deref()
                    .or(g.cover_path.as_deref())
                    .or(g.hero_path.as_deref())
                    .map(|p| std::path::Path::new(p).exists())
                    .unwrap_or(false);
                let has_hero = g
                    .hero_path
                    .as_deref()
                    .or(g.cover_path.as_deref())
                    .map(|p| std::path::Path::new(p).exists())
                    .unwrap_or(false);
                serde_json::json!({
                    "id": g.id,
                    "title": g.title,
                    "sortTitle": g.sort_title,
                    "source": g.source,
                    "developer": g.developer,
                    "publisher": g.publisher,
                    "releaseDate": g.release_date,
                    "genres": g.genres,
                    "metacritic": g.metacritic,
                    "accentColor": g.accent_color,
                    "playtimeMinutes": g.playtime_minutes,
                    "lastPlayed": g.last_played,
                    "favorite": g.favorite,
                    "installSizeBytes": g.install_size_bytes,
                    "description": desc,
                    "graphicsApi": g.graphics_api,
                    "detectedTech": g.detected_tech,
                    "hltb": g.hltb,
                    "perfHistory": g.perf_history,
                    "latestPerf": latest_perf,
                    "hasCover": has_cover,
                    "hasHero": has_hero,
                    "isRunning": running_id.as_deref() == Some(g.id.as_str()),
                    "mediaCount": mc,
                    "trophies": tr.map(|t| serde_json::json!({
                        "unlocked": t.unlocked,
                        "total": t.total,
                        "bronze": t.bronze,
                        "silver": t.silver,
                        "gold": t.gold,
                        "platinum": t.platinum,
                    })),
                })
            })
            .collect();
        out.sort_by(|a, b| {
            let ra = a.get("isRunning").and_then(|v| v.as_bool()).unwrap_or(false);
            let rb = b.get("isRunning").and_then(|v| v.as_bool()).unwrap_or(false);
            rb.cmp(&ra).then_with(|| {
                let la = a.get("lastPlayed").and_then(|v| v.as_str()).unwrap_or("");
                let lb = b.get("lastPlayed").and_then(|v| v.as_str()).unwrap_or("");
                lb.cmp(la)
            })
        });
        return write_json(&mut stream, "200 OK", serde_json::Value::Array(out)).await;
    }

    // --- GAME ARTWORK STREAMING (/api/games/<id>/art?kind=cover|hero) ---
    if let Some(rest) = req.path.strip_prefix("/api/games/") {
        if let Some((raw_id, action)) = rest.rsplit_once('/') {
            if action == "art" && req.method == "GET" {
                let gid = url_decode(raw_id);
                let want_hero = req.query.contains("kind=hero");
                let art_path = state.games.lock().ok().and_then(|gs| {
                    let g = gs.iter().find(|x| x.id == gid)?;
                    let candidates: Vec<&Option<String>> = if want_hero {
                        vec![&g.hero_path, &g.cover_path, &g.tile_path]
                    } else {
                        vec![&g.tile_path, &g.cover_path, &g.hero_path]
                    };
                    candidates
                        .into_iter()
                        .flatten()
                        .map(PathBuf::from)
                        .find(|p| p.exists())
                });
                if let Some(path) = art_path {
                    return stream_file_with_range(&mut stream, &path, None, None).await;
                }
                return write_response(&mut stream, "404 Not Found", "text/plain", &[], b"No art").await;
            }
        }
    }

    // --- REMOTE GAME LAUNCH / STOP, CAPTURE, AUDIO & POWER CONTROLS (All notify PrimeStation!) ---
    if let Some(rest) = req.path.strip_prefix("/api/library/") {
        if let Some(raw_id) = rest.strip_suffix("/launch") {
            if req.method == "POST" {
                let gid = url_decode(raw_id);
                let title = state
                    .games
                    .lock()
                    .ok()
                    .and_then(|gs| gs.iter().find(|g| g.id == gid).map(|g| g.title.clone()))
                    .unwrap_or_else(|| gid.clone());
                return match crate::launch_game_inner(app.clone(), &state, gid) {
                    Ok(info) => {
                        let sub = format!("{} • {}", title, client_ip);
                        state.web_portal.push_activity(
                            &client_ip,
                            "success",
                            if lang == "hu" { "Játék elindítva" } else { "Game Launched" },
                            &sub,
                        );
                        crate::notify_web_portal_event(
                            &app,
                            "Játék indítása távolról",
                            "Game Launched Remotely",
                            &sub,
                            &sub,
                            "success",
                            "WEB PORTAL",
                        );
                        write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "running": info })).await
                    }
                    Err(e) => write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": e })).await,
                };
            }
        }
    }

    if req.path == "/api/game/stop" && req.method == "POST" {
        let title = state
            .launcher
            .get_running()
            .map(|r| r.title)
            .unwrap_or_else(|| "Game".to_string());
        return match crate::stop_running_game_inner(&app, &state) {
            Ok(()) => {
                let sub = format!("{} • {}", title, client_ip);
                state.web_portal.push_activity(
                    &client_ip,
                    "warning",
                    if lang == "hu" { "Játék leállítva" } else { "Game Stopped" },
                    &sub,
                );
                crate::notify_web_portal_event(
                    &app,
                    "Játék leállítva távolról",
                    "Game Stopped Remotely",
                    &sub,
                    &sub,
                    "warning",
                    "WEB PORTAL",
                );
                write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await
            }
            Err(e) => write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": e })).await,
        };
    }

    if req.path == "/api/capture/screenshot" && req.method == "POST" {
        state.web_portal.push_activity(
            &client_ip,
            "info",
            if lang == "hu" { "Távoli screenshot" } else { "Remote Screenshot" },
            &client_ip,
        );
        return match crate::perform_screenshot_capture(app.clone(), None, None).await {
            Ok(item) => write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "item": item })).await,
            Err(e) => write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": e })).await,
        };
    }

    if req.path == "/api/capture/replay" && req.method == "POST" {
        state.web_portal.push_activity(
            &client_ip,
            "info",
            if lang == "hu" { "Távoli Instant Replay" } else { "Remote Instant Replay" },
            &client_ip,
        );
        return match crate::perform_instant_replay_save(app.clone(), None, None).await {
            Ok(item) => write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "item": item })).await,
            Err(e) => write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": e })).await,
        };
    }

    if req.path == "/api/audio" && req.method == "POST" {
        let Ok(body) = serde_json::from_slice::<AudioBody>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        let mut detail_hu = String::new();
        let mut detail_en = String::new();
        if let Some(vol) = body.volume {
            let v = vol.min(100);
            let _ = tokio::task::spawn_blocking(move || crate::connectivity::set_system_volume(v)).await;
            detail_hu = format!("Hangerő: {}% • {}", v, client_ip);
            detail_en = format!("Volume: {}% • {}", v, client_ip);
        }
        if let Some(m) = body.muted {
            let _ = tokio::task::spawn_blocking(move || crate::connectivity::set_system_muted(m)).await;
            detail_hu = format!("{} • {}", if m { "Hang elnémítva" } else { "Hang visszakapcsolva" }, client_ip);
            detail_en = format!("{} • {}", if m { "Audio muted" } else { "Audio unmuted" }, client_ip);
        }
        if body.toggle_mic == Some(true) {
            let app_c = app.clone();
            let _ = tokio::task::spawn_blocking(move || crate::toggle_system_mic_from_controller(&app_c)).await;
            detail_hu = format!("Mikrofon átkapcsolva • {}", client_ip);
            detail_en = format!("Microphone toggled • {}", client_ip);
        }
        if let Some(dev_id) = body.device_id {
            let id_c = dev_id.clone();
            let _ = tokio::task::spawn_blocking(move || crate::connectivity::set_default_audio_output(&id_c)).await;
            detail_hu = format!("Hangkimenet módosítva • {}", client_ip);
            detail_en = format!("Audio output switched • {}", client_ip);
        }
        if !detail_hu.is_empty() && body.toggle_mic != Some(true) {
            state.web_portal.push_activity(
                &client_ip,
                "info",
                if lang == "hu" { "Távoli hangvezérlés" } else { "Remote Audio Control" },
                if lang == "hu" { &detail_hu } else { &detail_en },
            );
            crate::notify_web_portal_event(
                &app,
                "Távoli hangvezérlés",
                "Remote Audio Control",
                &detail_hu,
                &detail_en,
                "info",
                "WEB PORTAL",
            );
        }
        let fresh = tokio::task::spawn_blocking(crate::connectivity::get_system_audio_state)
            .await
            .ok();
        return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "audio": fresh })).await;
    }

    if req.path == "/api/power" && req.method == "POST" {
        let Ok(body) = serde_json::from_slice::<PowerBody>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        let act = body.action.as_str();
        if !matches!(act, "sleep" | "hibernate" | "restart" | "shutdown") {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Invalid power action" })).await;
        }
        let (lbl_hu, lbl_en) = match act {
            "sleep" => ("Alvó mód", "Sleep"),
            "hibernate" => ("Hibernálás", "Hibernate"),
            "restart" => ("Újraindítás", "Restart"),
            _ => ("Kikapcsolás", "Shutdown"),
        };
        let sub_hu = format!("{} • {}", lbl_hu, client_ip);
        let sub_en = format!("{} • {}", lbl_en, client_ip);
        state.web_portal.push_activity(
            &client_ip,
            "warning",
            if lang == "hu" { "Távoli energia-parancs" } else { "Remote Power Action" },
            if lang == "hu" { &sub_hu } else { &sub_en },
        );
        crate::notify_web_portal_event(
            &app,
            "Távoli energia-parancs",
            "Remote Power Action",
            &sub_hu,
            &sub_en,
            "warning",
            "WEB PORTAL",
        );
        let _ = write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await;
        let act_owned = act.to_string();
        let app_c = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(900));
            let _ = crate::system::system_power_action(&act_owned);
            if act_owned == "shutdown" || act_owned == "restart" {
                if let Some(st) = app_c.try_state::<crate::AppState>() {
                    st.transmission.shutdown_daemon();
                }
                std::process::exit(0);
            }
        });
        return Ok(());
    }

    // --- PRIMETORRENT REMOTE API ---
    if req.path == "/api/torrents" && req.method == "GET" {
        if !portal_cfg.allow_torrents {
            return write_json(
                &mut stream,
                "403 Forbidden",
                serde_json::json!({ "error": "PrimeTorrent Web access disabled" }),
            )
            .await;
        }
        let (tx_state, _) = state.transmission.fetch_state(&app, &tx_cfg).await;
        let running = state.launcher.get_running();
        let pause_during_game = perf_cfg.game_mode_enabled && perf_cfg.pause_torrents_in_game;
        let mut val = serde_json::to_value(tx_state).unwrap_or_else(|_| serde_json::json!({}));
        if let Some(obj) = val.as_object_mut() {
            obj.insert(
                "portalNotice".to_string(),
                serde_json::json!({
                    "gameRunning": running.is_some(),
                    "runningGameTitle": running.as_ref().map(|r| r.title.clone()),
                    "pauseDuringGameSetting": pause_during_game,
                    "pausedForGame": state.transmission.is_paused_for_game(),
                    "suspendedForIso": state.transmission.is_suspended_for_iso(),
                }),
            );
        }
        return write_json(&mut stream, "200 OK", val).await;
    }

    if req.path == "/api/torrents/magnet" && req.method == "POST" {
        if !portal_cfg.allow_torrents {
            return write_json(&mut stream, "403 Forbidden", serde_json::json!({ "error": "Disabled" })).await;
        }
        let Ok(body) = serde_json::from_slice::<MagnetBody>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        if body.magnet.trim().is_empty() {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Empty magnet" })).await;
        }
        let display_name = extract_magnet_name(body.magnet.trim());
        return match state
            .transmission
            .add_magnet(&tx_cfg, body.magnet.trim(), body.download_dir)
            .await
        {
            Ok(()) => {
                let paused_for_game = state.launcher.get_running().is_some()
                    && perf_cfg.game_mode_enabled
                    && perf_cfg.pause_torrents_in_game;
                if paused_for_game {
                    state.transmission.pause_active_for_game(&tx_cfg).await;
                }
                crate::notify_remote_torrent_added(&app, &display_name, paused_for_game, &client_ip);
                state.web_portal.push_activity(
                    &client_ip,
                    "info",
                    if lang == "hu" { "Torrent hozzáadva" } else { "Torrent Queued" },
                    &format!("{} • {}", display_name, client_ip),
                );
                write_json(
                    &mut stream,
                    "200 OK",
                    serde_json::json!({ "ok": true, "pausedForGame": paused_for_game }),
                )
                .await
            }
            Err(e) => write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": e })).await,
        };
    }

    if req.path == "/api/torrents/file" && req.method == "POST" {
        if !portal_cfg.allow_torrents {
            return write_json(&mut stream, "403 Forbidden", serde_json::json!({ "error": "Disabled" })).await;
        }
        if req.body.is_empty() {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Empty torrent file" })).await;
        }
        let fname = req
            .header("x-filename")
            .unwrap_or("remote.torrent")
            .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
        let display_name = fname
            .strip_suffix(".torrent")
            .unwrap_or(&fname)
            .to_string();
        let dl_dir = req
            .header("x-download-dir")
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string());
        let tmp_path = std::env::temp_dir().join(format!("ps_web_{}_{}", Uuid::new_v4(), fname));
        if let Err(e) = fs::write(&tmp_path, &req.body) {
            return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": e.to_string() })).await;
        }
        let res = state
            .transmission
            .add_torrent_file(&tx_cfg, &tmp_path, dl_dir, None)
            .await;
        let _ = fs::remove_file(&tmp_path);
        return match res {
            Ok(()) => {
                let paused_for_game = state.launcher.get_running().is_some()
                    && perf_cfg.game_mode_enabled
                    && perf_cfg.pause_torrents_in_game;
                if paused_for_game {
                    state.transmission.pause_active_for_game(&tx_cfg).await;
                }
                crate::notify_remote_torrent_added(&app, &display_name, paused_for_game, &client_ip);
                state.web_portal.push_activity(
                    &client_ip,
                    "info",
                    if lang == "hu" { ".torrent hozzáadva" } else { ".torrent Queued" },
                    &format!("{} • {}", display_name, client_ip),
                );
                write_json(
                    &mut stream,
                    "200 OK",
                    serde_json::json!({ "ok": true, "pausedForGame": paused_for_game }),
                )
                .await
            }
            Err(e) => write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": e })).await,
        };
    }

    if req.path == "/api/torrents/control" && req.method == "POST" {
        if !portal_cfg.allow_torrents {
            return write_json(&mut stream, "403 Forbidden", serde_json::json!({ "error": "Disabled" })).await;
        }
        let Ok(body) = serde_json::from_slice::<ControlBody>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        let del = body.delete_local_data.unwrap_or(false);
        let (tx_snap, _) = state.transmission.fetch_state(&app, &tx_cfg).await;
        let t_name = tx_snap
            .torrents
            .iter()
            .find(|t| t.id == body.id)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| format!("#{}", body.id));
        return match state
            .transmission
            .control_torrent(&tx_cfg, body.id, &body.action, del)
            .await
        {
            Ok(()) => {
                let (th, te, k) = match body.action.as_str() {
                    "remove" => (
                        if del { "Torrent + fájlok törölve távolról" } else { "Torrent törölve távolról" },
                        if del { "Torrent + Files Removed Remotely" } else { "Torrent Removed Remotely" },
                        "warning",
                    ),
                    "stop" => ("Torrent szüneteltetve távolról", "Torrent Paused Remotely", "info"),
                    _ => ("Torrent elindítva távolról", "Torrent Resumed Remotely", "success"),
                };
                let sub = format!("{} • {}", t_name, client_ip);
                state.web_portal.push_activity(
                    &client_ip,
                    k,
                    if lang == "hu" { th } else { te },
                    &sub,
                );
                crate::notify_web_portal_event(&app, th, te, &sub, &sub, k, "PRIMETORRENT WEB");
                write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await
            }
            Err(e) => write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": e })).await,
        };
    }

    // --- MEDIA GALLERY API (Local + Fresh Save Vault Sync, Streaming, Download & Delete!) ---
    if req.path == "/api/media" && req.method == "GET" {
        if !portal_cfg.allow_media {
            return write_json(&mut stream, "403 Forbidden", serde_json::json!({ "error": "Media Web access disabled" })).await;
        }
        // If Save Vault is enabled, scan fresh Vault media & merge with local list so Vault-stored
        // screenshots and Instant Replay clips ALWAYS show up live in the Web Portal!
        if vault_cfg.enabled {
            let games = state.games.lock().map(|g| g.clone()).unwrap_or_default();
            if let Ok(remote_items) = crate::save_vault::scan_vault_media_items(
                Some(&app),
                &vault_cfg,
                &games,
                &profile_id,
                None,
            )
            .await
            {
                if let Ok(mut lock) = state.captured_media.lock() {
                    for r in &remote_items {
                        if let Some(existing) = lock.iter_mut().find(|m| {
                            (m.remote_ref.is_some() && m.remote_ref == r.remote_ref)
                                || (m.game_id == r.game_id && m.file_name == r.file_name)
                        }) {
                            existing.remote_ref = r.remote_ref.clone();
                            existing.remote_backend = r.remote_backend.clone();
                            if existing.size_bytes == 0 {
                                existing.size_bytes = r.size_bytes;
                            }
                        } else {
                            lock.push(r.clone());
                        }
                    }
                    let remote_keys: std::collections::HashSet<(String, String)> = remote_items
                        .iter()
                        .map(|r| (r.game_id.clone(), r.file_name.clone()))
                        .collect();
                    lock.retain(|m| {
                        let has_local = m
                            .local_path
                            .as_deref()
                            .map(|p| std::path::Path::new(p).exists())
                            .unwrap_or(false);
                        has_local || remote_keys.contains(&(m.game_id.clone(), m.file_name.clone()))
                    });
                    lock.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                    let _ = state.storage.save_captured_media(&lock);
                }
            }
        }
        let items: Vec<serde_json::Value> = state
            .captured_media
            .lock()
            .map(|m| {
                m.iter()
                    .map(|it| {
                        let has_local = it
                            .local_path
                            .as_deref()
                            .map(|p| std::path::Path::new(p).exists())
                            .unwrap_or(false);
                        let has_vault = it.remote_ref.is_some();
                        let pending_upload = vault_cfg.enabled
                            && vault_cfg.upload_captured_media
                            && has_local
                            && !has_vault;
                        let mut v = serde_json::to_value(it).unwrap_or_else(|_| serde_json::json!({}));
                        if let Some(obj) = v.as_object_mut() {
                            obj.insert("hasLocal".to_string(), serde_json::json!(has_local));
                            obj.insert("hasVault".to_string(), serde_json::json!(has_vault));
                            obj.insert("pendingUpload".to_string(), serde_json::json!(pending_upload));
                        }
                        v
                    })
                    .collect()
            })
            .unwrap_or_default();
        return write_json(&mut stream, "200 OK", serde_json::Value::Array(items)).await;
    }

    if let Some(rest) = req.path.strip_prefix("/api/media/") {
        if !portal_cfg.allow_media {
            return write_response(&mut stream, "403 Forbidden", "text/plain", &[], b"Disabled").await;
        }
        // DELETE /api/media/<id> or POST /api/media/<id>/delete -> deletes locally AND from Save Vault!
        let delete_id = if req.method == "DELETE" && !rest.contains('/') {
            Some(url_decode(rest))
        } else if req.method == "POST" {
            rest.strip_suffix("/delete").map(url_decode)
        } else {
            None
        };
        if let Some(media_id) = delete_id {
            let removed_opt = {
                let mut lock = state.captured_media.lock().ok();
                if let Some(ref mut list) = lock {
                    if let Some(pos) = list.iter().position(|m| m.id == media_id) {
                        let removed = list.remove(pos);
                        let _ = state.storage.save_captured_media(list);
                        Some(removed)
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(removed) = removed_opt {
                if let Some(ref lp) = removed.local_path {
                    let _ = fs::remove_file(lp);
                }
                if let Some(ref tp) = removed.thumb_path {
                    let _ = fs::remove_file(tp);
                }
                let cached = state
                    .storage
                    .base_dir
                    .join("cache")
                    .join("vault_media")
                    .join(format!(
                        "{}_{}",
                        &removed.id[..8.min(removed.id.len())],
                        removed.file_name
                    ));
                if cached.exists() {
                    let _ = fs::remove_file(cached);
                }
                if removed.remote_ref.is_some() {
                    let _ = crate::save_vault::delete_media_file(&vault_cfg, &removed).await;
                }
                let sub = format!("{} — {} • {}", removed.game_title, removed.file_name, client_ip);
                state.web_portal.push_activity(
                    &client_ip,
                    "warning",
                    if lang == "hu" { "Média törölve" } else { "Media Deleted" },
                    &sub,
                );
                crate::notify_web_portal_event(
                    &app,
                    "Média törölve távolról",
                    "Media Deleted Remotely",
                    &sub,
                    &sub,
                    "warning",
                    "WEB PORTAL",
                );
                return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await;
            }
            return write_json(&mut stream, "404 Not Found", serde_json::json!({ "error": "Not found" })).await;
        }

        if let Some((raw_id, action)) = rest.rsplit_once('/') {
            let media_id = url_decode(raw_id);
            let item = state
                .captured_media
                .lock()
                .ok()
                .and_then(|l| l.iter().find(|m| m.id == media_id).cloned());
            let Some(item) = item else {
                return write_response(&mut stream, "404 Not Found", "text/plain", &[], b"Media not found").await;
            };

            if action == "thumb" {
                let p = item
                    .thumb_path
                    .as_deref()
                    .map(PathBuf::from)
                    .filter(|x| x.exists())
                    .or_else(|| {
                        if item.kind == "screenshot" {
                            item.local_path.as_deref().map(PathBuf::from).filter(|x| x.exists())
                        } else {
                            None
                        }
                    });
                if let Some(path) = p {
                    return stream_file_with_range(&mut stream, &path, None, None).await;
                }
                // For Vault-only screenshots with no local thumbnail yet, fetch & cache cleanly!
                if item.kind == "screenshot" && item.remote_ref.is_some() {
                    let cache_dir = state.storage.base_dir.join("cache").join("vault_media");
                    if let Ok(path) = crate::save_vault::download_media_file(
                        None,
                        &vault_cfg,
                        &item,
                        &cache_dir,
                    )
                    .await
                    {
                        return stream_file_with_range(&mut stream, &path, None, None).await;
                    }
                }
                return write_response(&mut stream, "404 Not Found", "text/plain", &[], b"No thumbnail").await;
            }

            if action == "file" {
                let cache_dir = state.storage.base_dir.join("cache").join("vault_media");
                let resolved = crate::save_vault::download_media_file(
                    Some(&app),
                    &vault_cfg,
                    &item,
                    &cache_dir,
                )
                .await;
                let Ok(path) = resolved else {
                    return write_response(&mut stream, "404 Not Found", "text/plain", &[], b"Media file unavailable").await;
                };
                let dl_name = if req.query_flag("download") {
                    Some(item.file_name.as_str())
                } else {
                    None
                };
                return stream_file_with_range(&mut stream, &path, dl_name, req.header("range")).await;
            }
        }
    }

    write_response(&mut stream, "404 Not Found", "text/plain", &[], b"Not Found").await
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn extract_magnet_name(magnet: &str) -> String {
    if let Some((_, query)) = magnet.split_once('?') {
        for kv in query.split('&') {
            if let Some(raw) = kv.strip_prefix("dn=") {
                let decoded = url_decode(&raw.replace('+', " "));
                if !decoded.trim().is_empty() {
                    return decoded.trim().to_string();
                }
            }
        }
    }
    "Magnet torrent".to_string()
}

fn build_portal_html(cfg: &WebPortalSettings, lang: &str, authed: bool) -> String {
    let is_hu = lang == "hu";
    let allow_torrents = cfg.allow_torrents;
    let allow_media = cfg.allow_media;
    let auth_required = !cfg.password.trim().is_empty();
    let default_user = if cfg.username.trim().is_empty() {
        "admin"
    } else {
        cfg.username.trim()
    }
    .replace(['"', '<', '>', '&'], "");

    format!(
        r##"<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover" />
<title>PrimeStation Web Portal</title>
<style>
  :root {{ --bg:#050814; --card:rgba(15,23,42,.84); --border:rgba(255,255,255,.12); --sky:#38bdf8; --emerald:#34d399; --amber:#fbbf24; --rose:#fb7185; --indigo:#818cf8; --text:#f8fafc; --muted:#94a3b8; }}
  * {{ box-sizing:border-box; }}
  body {{ margin:0; font-family:Inter,system-ui,-apple-system,sans-serif; background:radial-gradient(circle at 20% 0%,#0f224a,#050814 58%); color:var(--text); min-height:100vh; }}
  .wrap {{ max-width:1240px; margin:0 auto; padding:20px 16px 76px; }}
  header {{ display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; margin-bottom:20px; padding-bottom:14px; border-bottom:1px solid rgba(255,255,255,.08); }}
  .brand {{ display:flex; align-items:center; gap:10px; font-weight:800; font-size:1.15rem; letter-spacing:.02em; }}
  .dot {{ width:11px; height:11px; border-radius:999px; background:var(--emerald); box-shadow:0 0 12px var(--emerald); }}
  .live-pill {{ display:inline-flex; align-items:center; gap:7px; padding:5px 12px; border-radius:999px; font-size:.76rem; font-weight:700; background:rgba(52,211,153,.14); border:1px solid rgba(52,211,153,.38); color:#a7f3d0; }}
  .live-pill.idle {{ background:rgba(255,255,255,.06); border-color:var(--border); color:var(--muted); }}
  .tabs {{ display:flex; gap:8px; flex-wrap:wrap; }}
  .btn {{ border:1px solid var(--border); background:rgba(255,255,255,.08); color:var(--text); border-radius:999px; padding:8px 15px; font-weight:700; font-size:.82rem; cursor:pointer; transition:.18s; text-decoration:none; display:inline-flex; align-items:center; gap:6px; }}
  .btn:hover {{ background:rgba(255,255,255,.18); }}
  .btn:active {{ transform:scale(.97); }}
  .btn.active,.btn.primary {{ background:#fff; color:#020617; border-color:#fff; }}
  .btn.sky {{ background:var(--sky); color:#020617; border-color:var(--sky); }}
  .btn.danger {{ background:rgba(251,113,133,.18); color:#fecdd3; border-color:rgba(251,113,133,.35); }}
  .card {{ background:var(--card); border:1px solid var(--border); border-radius:22px; padding:18px; backdrop-filter:blur(16px); margin-bottom:16px; box-shadow:0 18px 40px -18px rgba(0,0,0,.7); }}
  .banner {{ border-radius:18px; padding:14px 18px; margin-bottom:16px; display:flex; align-items:center; gap:12px; font-size:.86rem; font-weight:600; border:1px solid rgba(251,191,36,.38); background:rgba(251,191,36,.12); color:#fef3c7; }}
  .banner.info {{ border-color:rgba(56,189,248,.38); background:rgba(56,189,248,.12); color:#e0f2fe; }}
  .hero-now {{ position:relative; border-radius:24px; overflow:hidden; border:1px solid rgba(56,189,248,.28); background:linear-gradient(135deg,rgba(14,34,68,.92),rgba(8,14,30,.94)); margin-bottom:16px; min-height:170px; display:flex; align-items:stretch; }}
  .hero-bg {{ position:absolute; inset:0; width:100%; height:100%; object-fit:cover; opacity:.26; filter:blur(2px) saturate(1.2); pointer-events:none; }}
  .hero-now-inner {{ position:relative; z-index:2; width:100%; padding:22px; display:flex; align-items:center; justify-content:space-between; gap:18px; flex-wrap:wrap; background:linear-gradient(90deg,rgba(5,8,20,.88) 0%,rgba(5,8,20,.62) 60%,rgba(5,8,20,.84) 100%); }}
  .hero-cover {{ width:86px; height:86px; border-radius:16px; object-fit:cover; border:1px solid rgba(255,255,255,.22); flex-shrink:0; background:#0b1224; }}
  .fps-strip {{ display:flex; gap:10px; flex-wrap:wrap; }}
  .fps-box {{ background:rgba(2,6,23,.72); border:1px solid rgba(255,255,255,.14); border-radius:16px; padding:10px 14px; min-width:86px; text-align:center; }}
  .fps-box small {{ display:block; font-size:.66rem; text-transform:uppercase; letter-spacing:.08em; color:var(--muted); }}
  .fps-box strong {{ font-size:1.38rem; font-weight:900; font-variant-numeric:tabular-nums; }}
  .diag-grid {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(270px,1fr)); gap:14px; margin-bottom:16px; }}
  .rt-wrap {{ background:var(--card); border:1px solid var(--border); border-radius:22px; padding:16px 18px 18px; backdrop-filter:blur(16px); margin-bottom:16px; box-shadow:0 18px 40px -18px rgba(0,0,0,.7); }}
  .rt-grid {{ display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:14px; margin-top:14px; }}
  .rt-grid.single {{ grid-template-columns:1fr; }}
  @media (max-width:780px) {{ .rt-grid {{ grid-template-columns:1fr; }} }}
  .rt-panel {{ background:rgba(4,8,20,.65); border:1px solid rgba(255,255,255,.09); border-radius:16px; padding:12px 14px 10px; display:flex; flex-direction:column; gap:8px; position:relative; }}
  .rt-phead {{ display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap; }}
  .rt-phead strong {{ font-size:.78rem; text-transform:uppercase; letter-spacing:.08em; color:#cbd5e1; }}
  .rt-legend {{ display:flex; gap:10px; flex-wrap:wrap; font-size:.73rem; font-weight:700; font-variant-numeric:tabular-nums; }}
  .rt-canvas {{ width:100%; height:148px; display:block; border-radius:10px; cursor:crosshair; touch-action:pan-y; }}
  .rt-grid.single .rt-canvas {{ height:250px; }}
  .rt-tip {{ position:absolute; top:38px; right:14px; pointer-events:none; background:rgba(3,7,18,.92); border:1px solid rgba(56,189,248,.38); border-radius:10px; padding:5px 9px; font-size:.72rem; font-variant-numeric:tabular-nums; color:#f8fafc; display:none; z-index:4; }}
  .rt-tip.show {{ display:block; }}
  .diag-card {{ background:var(--card); border:1px solid var(--border); border-radius:20px; padding:16px; display:flex; flex-direction:column; gap:10px; }}
  .diag-head {{ display:flex; align-items:center; justify-content:space-between; gap:8px; }}
  .diag-head h3 {{ margin:0; font-size:.82rem; text-transform:uppercase; letter-spacing:.09em; color:var(--muted); }}
  .diag-big {{ font-size:1.55rem; font-weight:900; font-variant-numeric:tabular-nums; }}
  .meter {{ height:7px; background:rgba(255,255,255,.1); border-radius:999px; overflow:hidden; }}
  .meter>div {{ height:100%; border-radius:999px; transition:width .4s ease; }}
  .kv-row {{ display:flex; justify-content:space-between; gap:8px; font-size:.8rem; color:#cbd5e1; }}
  .kv-row span:first-child {{ color:var(--muted); }}
  .lib-grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(195px,1fr)); gap:14px; }}
  .g-card {{ background:rgba(9,14,28,.86); border:1px solid var(--border); border-radius:18px; overflow:hidden; cursor:pointer; transition:.2s; display:flex; flex-direction:column; }}
  .g-card:hover {{ transform:translateY(-3px); border-color:rgba(56,189,248,.48); box-shadow:0 14px 32px rgba(0,0,0,.55); }}
  .g-card.running {{ border-color:var(--emerald); box-shadow:0 0 0 1px var(--emerald),0 14px 32px rgba(16,185,129,.22); }}
  .g-art {{ aspect-ratio:1/1; background:#0b1224; position:relative; overflow:hidden; display:flex; align-items:center; justify-content:center; }}
  .g-art img {{ width:100%; height:100%; object-fit:cover; }}
  .g-body {{ padding:11px 12px; display:flex; flex-direction:column; gap:4px; flex:1; }}
  .g-title {{ font-weight:800; font-size:.88rem; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .g-meta {{ font-size:.73rem; color:var(--muted); display:flex; justify-content:space-between; gap:6px; }}
  .tag-row {{ display:flex; flex-wrap:wrap; gap:5px; margin-top:4px; }}
  .tag {{ font-size:.66rem; font-weight:700; padding:2px 7px; border-radius:999px; background:rgba(255,255,255,.08); border:1px solid rgba(255,255,255,.12); color:#e2e8f0; }}
  .tag.fps {{ background:rgba(52,211,153,.16); border-color:rgba(52,211,153,.35); color:#6ee7b7; }}
  .tag.run {{ background:rgba(16,185,129,.88); border-color:#34d399; color:#022c22; }}
  input[type=text],input[type=password],select {{ width:100%; background:rgba(0,0,0,.42); border:1px solid var(--border); color:#fff; border-radius:14px; padding:10px 14px; font-size:.88rem; outline:none; transition:.18s; }}
  input:focus,select:focus {{ border-color:var(--sky); box-shadow:0 0 0 3px rgba(56,189,248,.16); }}
  .row {{ display:flex; gap:10px; flex-wrap:wrap; align-items:center; }}
  .stats {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(145px,1fr)); gap:10px; margin-bottom:16px; }}
  .stat {{ background:rgba(0,0,0,.38); border:1px solid var(--border); border-radius:18px; padding:13px 15px; }}
  .stat small {{ display:block; color:var(--muted); font-size:.7rem; text-transform:uppercase; letter-spacing:.08em; margin-bottom:2px; }}
  .stat strong {{ font-size:1.18rem; font-variant-numeric:tabular-nums; }}
  .dropzone {{ border:1.5px dashed rgba(56,189,248,.4); background:rgba(56,189,248,.06); border-radius:16px; padding:14px; display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; transition:.18s; }}
  .dropzone.drag {{ background:rgba(56,189,248,.18); border-color:#38bdf8; }}
  .t-item {{ background:rgba(255,255,255,.04); border:1px solid var(--border); border-radius:18px; padding:15px; margin-bottom:10px; }}
  .pill {{ padding:3px 9px; border-radius:999px; font-size:.7rem; font-weight:700; border:1px solid var(--border); background:rgba(255,255,255,.06); }}
  .pill.dl {{ color:#7dd3fc; border-color:rgba(56,189,248,.35); background:rgba(56,189,248,.14); }}
  .pill.seed {{ color:#6ee7b7; border-color:rgba(52,211,153,.35); background:rgba(52,211,153,.14); }}
  .pill.pause {{ color:#fcd34d; border-color:rgba(251,191,36,.35); background:rgba(251,191,36,.12); }}
  .bar {{ height:7px; background:rgba(255,255,255,.1); border-radius:999px; overflow:hidden; margin:9px 0; }}
  .bar>div {{ height:100%; background:linear-gradient(90deg,#38bdf8,#34d399); border-radius:999px; transition:width .35s; }}
  .grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(240px,1fr)); gap:14px; }}
  .m-card {{ background:rgba(0,0,0,.5); border:1px solid var(--border); border-radius:18px; overflow:hidden; display:flex; flex-direction:column; transition:.2s; }}
  .m-card:hover {{ border-color:rgba(255,255,255,.32); transform:translateY(-2px); }}
  .m-thumb {{ aspect-ratio:16/9; background:#0b1224; position:relative; cursor:pointer; display:flex; align-items:center; justify-content:center; overflow:hidden; }}
  .m-thumb img {{ width:100%; height:100%; object-fit:cover; }}
  .badge {{ position:absolute; top:8px; left:8px; background:rgba(0,0,0,.78); padding:3px 9px; border-radius:999px; font-size:.7rem; font-weight:700; }}
  .badge-right {{ position:absolute; top:8px; right:8px; display:flex; gap:5px; }}
  .badge-vault {{ background:rgba(14,165,233,.92); color:#fff; padding:3px 8px; border-radius:999px; font-size:.66rem; font-weight:800; }}
  .badge-local {{ background:rgba(16,185,129,.88); color:#022c22; padding:3px 8px; border-radius:999px; font-size:.66rem; font-weight:800; }}
  .badge-wait {{ background:rgba(251,191,36,.92); color:#451a03; padding:3px 8px; border-radius:999px; font-size:.66rem; font-weight:800; }}
  .m-meta {{ padding:10px 12px; display:flex; align-items:center; justify-content:space-between; gap:8px; }}
  .m-meta .t {{ font-size:.83rem; font-weight:700; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .m-meta small {{ color:var(--muted); font-size:.71rem; display:block; margin-top:2px; }}
  .login-box {{ max-width:390px; margin:12vh auto; }}
  .modal {{ position:fixed; inset:0; background:rgba(3,6,14,.94); backdrop-filter:blur(18px); display:none; align-items:center; justify-content:center; z-index:99; padding:18px; flex-direction:column; gap:12px; }}
  .modal.open {{ display:flex; }}
  .viewer-head {{ width:min(1080px,96vw); display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; }}
  .viewer-stage {{ position:relative; width:min(1080px,96vw); max-height:72vh; display:flex; align-items:center; justify-content:center; background:#02050c; border:1px solid rgba(255,255,255,.12); border-radius:20px; overflow:hidden; box-shadow:0 24px 60px rgba(0,0,0,.75); }}
  .viewer-stage img {{ max-width:100%; max-height:72vh; object-fit:contain; transition:transform .24s cubic-bezier(.22,1,.36,1); cursor:zoom-in; }}
  .viewer-stage img.zoomed {{ transform:scale(1.9); cursor:zoom-out; }}
  .viewer-stage video {{ width:100%; max-height:72vh; background:#000; display:block; }}
  .nav-arrow {{ position:absolute; top:50%; transform:translateY(-50%); width:44px; height:44px; border-radius:999px; border:1px solid rgba(255,255,255,.22); background:rgba(8,14,28,.78); color:#fff; font-size:1.25rem; cursor:pointer; display:flex; align-items:center; justify-content:center; z-index:4; transition:.16s; }}
  .nav-arrow:hover {{ background:#fff; color:#020617; }}
  .nav-arrow.prev {{ left:14px; }}
  .nav-arrow.next {{ right:14px; }}
  .v-bar {{ width:min(1080px,96vw); background:rgba(15,23,42,.88); border:1px solid rgba(255,255,255,.14); border-radius:18px; padding:12px 16px; display:flex; flex-direction:column; gap:10px; }}
  .seek {{ width:100%; accent-color:#38bdf8; height:6px; cursor:pointer; }}
  .confirm-card {{ width:min(440px,94vw); background:rgba(15,23,42,.96); border:1px solid rgba(255,255,255,.16); border-radius:22px; padding:22px; display:flex; flex-direction:column; gap:14px; box-shadow:0 24px 60px rgba(0,0,0,.8); }}
  .game-modal-card {{ width:min(780px,96vw); max-height:88vh; overflow-y:auto; background:rgba(10,16,32,.97); border:1px solid rgba(255,255,255,.16); border-radius:24px; box-shadow:0 28px 70px rgba(0,0,0,.85); }}
  .gm-hero {{ position:relative; height:210px; background:#050814; overflow:hidden; }}
  .gm-hero img {{ width:100%; height:100%; object-fit:cover; opacity:.55; }}
  .gm-hero-ov {{ position:absolute; inset:0; background:linear-gradient(180deg,rgba(10,16,32,.2),rgba(10,16,32,.97)); display:flex; align-items:flex-end; justify-content:space-between; padding:18px 22px; gap:12px; }}
  .gm-body {{ padding:18px 22px 24px; display:flex; flex-direction:column; gap:14px; }}
  .chk-row {{ display:flex; align-items:center; gap:10px; padding:11px 14px; border-radius:14px; background:rgba(255,255,255,.06); border:1px solid rgba(255,255,255,.12); cursor:pointer; font-size:.86rem; font-weight:600; }}
  .chk-row input {{ width:18px; height:18px; accent-color:#fb7185; cursor:pointer; }}
  .toast {{ position:fixed; top:18px; right:18px; z-index:120; background:rgba(11,16,29,.96); border:1px solid rgba(56,189,248,.4); border-left:4px solid var(--emerald); color:#fff; padding:11px 16px; border-radius:14px; font-size:.84rem; font-weight:600; display:none; box-shadow:0 12px 30px rgba(0,0,0,.6); }}
  .toast.show {{ display:block; }}
  .muted {{ color:var(--muted); font-size:.84rem; }}
  .hidden {{ display:none !important; }}
</style>
</head>
<body>
<div class="toast" id="web-toast"></div>
<div class="wrap">
  <div id="login-view" class="card login-box {login_cls}">
    <div class="brand" style="margin-bottom:14px;"><span class="dot"></span><span>PrimeStation Web Portal</span></div>
    <p class="muted" style="margin-top:0;">{login_sub}</p>
    <form id="login-form" style="display:flex;flex-direction:column;gap:10px;">
      <input id="u" type="text" placeholder="{user_ph}" autocomplete="username" value="{default_user}" />
      <input id="p" type="password" placeholder="{pass_ph}" autocomplete="current-password" />
      <button class="btn primary" type="submit" style="justify-content:center;">{login_btn}</button>
      <p id="login-err" style="color:#fb7185;font-size:.82rem;margin:0;"></p>
    </form>
  </div>

  <div id="app-view" class="{app_cls}">
    <header>
      <div class="row" style="gap:12px;">
        <div class="brand"><span class="dot" id="conn-dot"></span><span>PrimeStation</span></div>
        <span id="hdr-live-pill" class="live-pill idle">...</span>
      </div>
      <div class="tabs">
        <button class="btn active" id="tab-diag">📊 {tab_diag_lbl}</button>
        <button class="btn" id="tab-library">🎮 {tab_lib_lbl}</button>
        {tab_torrents}
        {tab_media}
        {logout_btn}
      </div>
    </header>

    <!-- TAB 1: LIVE DIAGNOSTICS, FPS, REALTIME CHARTS, REMOTE CONTROLS & NOW PLAYING -->
    <section id="sec-diag">
      <div id="now-playing-box"></div>
      <div class="rt-wrap" id="rt-charts-card">
        <div class="row" style="justify-content:space-between;">
          <div class="row" style="gap:9px;">
            <span class="dot" style="width:9px;height:9px;"></span>
            <strong style="font-size:.95rem;letter-spacing:.01em;">{rt_title}</strong>
            <span class="pill dl" id="rt-rate-badge">1s LIVE</span>
          </div>
          <div class="row" style="gap:6px;">
            <button class="btn active" data-rtmode="all" style="padding:5px 11px;font-size:.75rem;">{f_all}</button>
            <button class="btn" data-rtmode="temps" style="padding:5px 11px;font-size:.75rem;">🔥 °C</button>
            <button class="btn" data-rtmode="usage" style="padding:5px 11px;font-size:.75rem;">⚡ %</button>
            <button class="btn" data-rtmode="clocks" style="padding:5px 11px;font-size:.75rem;">🚀 MHz</button>
            <button class="btn" data-rtmode="fps" style="padding:5px 11px;font-size:.75rem;">🎮 FPS</button>
            <button class="btn" id="rt-pause-btn" style="padding:5px 11px;font-size:.75rem;">⏸</button>
          </div>
        </div>
        <div class="rt-grid" id="rt-grid">
          <div class="rt-panel" data-rtpanel="temps">
            <div class="rt-phead">
              <strong>🔥 {rt_temps}</strong>
              <div class="rt-legend" id="leg-temps"></div>
            </div>
            <div class="rt-tip" id="tip-temps"></div>
            <canvas class="rt-canvas" id="cv-temps"></canvas>
          </div>
          <div class="rt-panel" data-rtpanel="usage">
            <div class="rt-phead">
              <strong>⚡ {rt_usage}</strong>
              <div class="rt-legend" id="leg-usage"></div>
            </div>
            <div class="rt-tip" id="tip-usage"></div>
            <canvas class="rt-canvas" id="cv-usage"></canvas>
          </div>
          <div class="rt-panel" data-rtpanel="clocks">
            <div class="rt-phead">
              <strong>🚀 {rt_clocks}</strong>
              <div class="rt-legend" id="leg-clocks"></div>
            </div>
            <div class="rt-tip" id="tip-clocks"></div>
            <canvas class="rt-canvas" id="cv-clocks"></canvas>
          </div>
          <div class="rt-panel" data-rtpanel="fps">
            <div class="rt-phead">
              <strong>🎮 {rt_fps}</strong>
              <div class="rt-legend" id="leg-fps"></div>
            </div>
            <div class="rt-tip" id="tip-fps"></div>
            <canvas class="rt-canvas" id="cv-fps"></canvas>
          </div>
        </div>
      </div>
      <div class="diag-grid" id="diag-cards"></div>
      <div class="diag-grid" id="diag-extra"></div>
    </section>

    <!-- TAB 2: GAME LIBRARY -->
    <section id="sec-library" class="hidden">
      <div class="row" style="margin-bottom:14px;">
        <input id="lib-search" type="text" placeholder="{lib_search_ph}" style="flex:1;min-width:200px;" />
        <select id="lib-sort" style="width:auto;min-width:170px;">
          <option value="recent">{sort_recent}</option>
          <option value="title">{sort_title}</option>
          <option value="playtime">{sort_play}</option>
          <option value="fps">{sort_fps}</option>
        </select>
        <button class="btn" id="lib-fav-btn">★ {fav_lbl}</button>
        <button class="btn" id="refresh-lib-btn">↻ {refresh_lbl}</button>
      </div>
      <div class="lib-grid" id="lib-grid"></div>
    </section>

    <!-- TAB 3: PRIMETORRENT -->
    <section id="sec-torrents" class="hidden">
      <div id="t-policy-banner"></div>
      <div class="stats" id="t-stats"></div>
      <div class="card">
        <div style="font-weight:700;margin-bottom:10px;">{add_title}</div>
        <div class="row" style="margin-bottom:12px;">
          <input id="magnet-in" type="text" placeholder="magnet:?xt=urn:btih:..." style="flex:1;min-width:220px;" />
          <button class="btn sky" id="add-magnet-btn">{add_magnet_lbl}</button>
        </div>
        <div class="dropzone" id="torrent-dropzone">
          <input id="file-in" type="file" accept=".torrent" style="color:var(--muted);font-size:.84rem;max-width:100%;" />
          <button class="btn" id="add-file-btn">{add_file_lbl}</button>
        </div>
      </div>
      <div id="t-list"></div>
    </section>

    <!-- TAB 4: MEDIA GALLERY (LOCAL + SAVE VAULT) -->
    <section id="sec-media" class="hidden">
      <div class="row" style="margin-bottom:14px;">
        <button class="btn active" data-mf="all">{f_all}</button>
        <button class="btn" data-mf="screenshot">{f_shot}</button>
        <button class="btn" data-mf="video">{f_vid}</button>
        <button class="btn" data-mf="local">💾 {f_local}</button>
        <button class="btn" data-mf="vault">☁ Vault</button>
        <select id="game-filter" style="width:auto;min-width:170px;padding:8px 12px;border-radius:999px;">
          <option value="all">{all_games_lbl}</option>
        </select>
        <button class="btn" id="refresh-media-btn" style="margin-left:auto;">↻ {refresh_lbl}</button>
      </div>
      <div class="grid" id="m-grid"></div>
    </section>
  </div>
</div>

<!-- Game Detail Modal -->
<div class="modal" id="game-modal">
  <div class="game-modal-card" id="game-modal-content"></div>
</div>

<!-- Sleek Console-Style Photo Viewer & Custom Video Player -->
<div class="modal" id="preview-modal">
  <div class="viewer-head">
    <div style="min-width:0;flex:1;">
      <div id="preview-title" style="font-weight:800;font-size:1rem;color:#fff;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;"></div>
      <div id="preview-sub" class="muted" style="font-size:.78rem;"></div>
    </div>
    <div class="row">
      <button class="btn hidden" id="preview-zoom-btn">🔍 Zoom</button>
      <a id="preview-dl" class="btn sky" download>↓ {dl_lbl}</a>
      <button class="btn danger" id="preview-del-btn">🗑 {del_lbl}</button>
      <button class="btn" id="preview-close">✕ {close_lbl}</button>
    </div>
  </div>

  <div class="viewer-stage" id="viewer-stage">
    <button class="nav-arrow prev" id="preview-prev" title="Prev">‹</button>
    <div id="preview-body" style="width:100%;display:flex;align-items:center;justify-content:center;"></div>
    <button class="nav-arrow next" id="preview-next" title="Next">›</button>
  </div>

  <!-- Custom Glass Video Player Controls -->
  <div class="v-bar hidden" id="v-controls">
    <input type="range" class="seek" id="v-seek" min="0" max="1000" value="0" />
    <div class="row" style="justify-content:space-between;">
      <div class="row" style="gap:8px;">
        <button class="btn primary" id="v-play" style="padding:7px 14px;">▶</button>
        <button class="btn" id="v-back5" style="padding:7px 11px;">-5s</button>
        <button class="btn" id="v-fwd5" style="padding:7px 11px;">+5s</button>
        <span id="v-time" class="muted" style="font-variant-numeric:tabular-nums;font-weight:700;color:#e2e8f0;">0:00 / 0:00</span>
      </div>
      <div class="row" style="gap:8px;">
        <button class="btn" id="v-mute" style="padding:7px 11px;">🔊</button>
        <input type="range" id="v-vol" min="0" max="1" step="0.05" value="1" style="width:82px;accent-color:#38bdf8;" />
        <button class="btn" id="v-speed" style="padding:7px 11px;">1×</button>
        <button class="btn" id="v-fs" style="padding:7px 11px;">⛶</button>
      </div>
    </div>
  </div>
</div>

<!-- Custom Dark-Glass Confirmation Modal (Torrent Delete w/ Default-Checked Files + Media Delete) -->
<div class="modal" id="confirm-modal" style="z-index:110;">
  <div class="confirm-card">
    <div id="confirm-title" style="font-weight:800;font-size:1.05rem;"></div>
    <div id="confirm-desc" class="muted" style="line-height:1.45;"></div>
    <label id="confirm-chk-wrap" class="chk-row hidden">
      <input type="checkbox" id="confirm-chk" checked />
      <span id="confirm-chk-lbl"></span>
    </label>
    <div class="row" style="justify-content:flex-end;margin-top:4px;">
      <button class="btn" id="confirm-cancel">{cancel_lbl}</button>
      <button class="btn danger" id="confirm-ok">{del_lbl}</button>
    </div>
  </div>
</div>

<script>
const IS_HU = {is_hu_js};
const ALLOW_T = {allow_t_js};
const ALLOW_M = {allow_m_js};
let activeTab = "diag";
let libraryItems = [];
let libFavOnly = false;
let mediaItems = [];
let mediaFilter = "all";
let gameFilter = "all";
let activePreviewIdx = -1;
let toastTimer = null;
let pendingConfirm = null;

function esc(s) {{
  return String(s ?? "").replace(/[&<>"']/g, c => ({{"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}})[c]);
}}
function showToast(msg) {{
  const el = document.getElementById("web-toast");
  if (!el) return;
  el.textContent = msg;
  el.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove("show"), 3500);
}}
function fmtSpeed(b) {{
  if (!b || b <= 0) return "0 B/s";
  const u = ["B/s","KB/s","MB/s","GB/s"];
  let i = 0, v = b;
  while (v >= 1024 && i < u.length - 1) {{ v /= 1024; i++; }}
  return v.toFixed(i > 1 ? 1 : 0) + " " + u[i];
}}
function fmtSize(b) {{
  if (!b) return "";
  const u = ["B","KB","MB","GB","TB"];
  let i = 0, v = b;
  while (v >= 1024 && i < u.length - 1) {{ v /= 1024; i++; }}
  return v.toFixed(i > 1 ? 1 : 0) + " " + u[i];
}}
function fmtTime(sec) {{
  if (!isFinite(sec) || sec < 0) return "0:00";
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return m + ":" + (s < 10 ? "0" : "") + s;
}}
function fmtHours(mins) {{
  if (!mins || mins <= 0) return IS_HU ? "Új" : "Unplayed";
  if (mins < 60) return `${{mins}}${{IS_HU ? "p" : "m"}}`;
  const h = Math.floor(mins / 60), m = mins % 60;
  return m ? `${{h}}${{IS_HU ? "ó" : "h"}} ${{m}}${{IS_HU ? "p" : "m"}}` : `${{h}}${{IS_HU ? "ó" : "h"}}`;
}}
function fmtUptime(secs) {{
  if (!secs) return "0m";
  const h = Math.floor(secs / 3600), m = Math.floor((secs % 3600) / 60);
  return h ? `${{h}}${{IS_HU ? "ó" : "h"}} ${{m}}${{IS_HU ? "p" : "m"}}` : `${{m}}${{IS_HU ? "p" : "m"}}`;
}}
function meterColor(pct) {{
  if (pct >= 88) return "linear-gradient(90deg,#fb7185,#f43f5e)";
  if (pct >= 68) return "linear-gradient(90deg,#fbbf24,#f97316)";
  return "linear-gradient(90deg,#38bdf8,#34d399)";
}}

function openConfirm({{ title, desc, showCheck, checkLabel, checkDefault, onConfirm }}) {{
  pendingConfirm = onConfirm;
  document.getElementById("confirm-title").textContent = title;
  document.getElementById("confirm-desc").textContent = desc;
  const wrap = document.getElementById("confirm-chk-wrap");
  const chk = document.getElementById("confirm-chk");
  if (showCheck) {{
    wrap.classList.remove("hidden");
    chk.checked = Boolean(checkDefault);
    document.getElementById("confirm-chk-lbl").textContent = checkLabel;
  }} else {{
    wrap.classList.add("hidden");
  }}
  document.getElementById("confirm-modal").classList.add("open");
}}
document.getElementById("confirm-cancel")?.addEventListener("click", () => {{
  pendingConfirm = null;
  document.getElementById("confirm-modal").classList.remove("open");
}});
document.getElementById("confirm-ok")?.addEventListener("click", async () => {{
  const fn = pendingConfirm;
  const checked = document.getElementById("confirm-chk").checked;
  pendingConfirm = null;
  document.getElementById("confirm-modal").classList.remove("open");
  if (fn) await fn(checked);
}});

document.getElementById("login-form")?.addEventListener("submit", async (e) => {{
  e.preventDefault();
  const r = await fetch("/api/login", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ username: document.getElementById("u").value, password: document.getElementById("p").value }})
  }});
  if (r.ok) location.reload();
  else document.getElementById("login-err").textContent = IS_HU ? "Hibás felhasználónév vagy jelszó." : "Invalid username or password.";
}});

document.getElementById("logout-btn")?.addEventListener("click", async () => {{
  await fetch("/api/logout", {{ method: "POST" }});
  location.reload();
}});

function switchTab(name) {{
  activeTab = name;
  ["diag","library","torrents","media"].forEach(k => {{
    document.getElementById("sec-" + k)?.classList.toggle("hidden", k !== name);
    document.getElementById("tab-" + k)?.classList.toggle("active", k === name);
  }});
  if (name === "diag") loadDiagnostics();
  if (name === "library") loadLibrary();
  if (name === "torrents") loadTorrents();
  if (name === "media") loadMedia();
}}
document.getElementById("tab-diag")?.addEventListener("click", () => switchTab("diag"));
document.getElementById("tab-library")?.addEventListener("click", () => switchTab("library"));
document.getElementById("tab-torrents")?.addEventListener("click", () => switchTab("torrents"));
document.getElementById("tab-media")?.addEventListener("click", () => switchTab("media"));

function setConnOnline(ok) {{
  const dot = document.getElementById("conn-dot");
  if (!dot) return;
  dot.style.background = ok ? "var(--emerald)" : "var(--amber)";
  dot.style.boxShadow = ok ? "0 0 12px var(--emerald)" : "0 0 12px var(--amber)";
}}

// --- 60FPS SMOOTH REAL-TIME TELEMETRY LINE CHART ENGINE (Zero dependencies!) ---
const RT_MAX = 75;
const rtBuf = [];
let rtSeeded = false;
let rtPaused = false;
let rtLastPushMs = performance.now();
let rtHoverFrac = null;
let rtHoverPanel = null;
let cachedSysInfo = null;
let cachedAudioState = null;
let diagTickCount = 0;

function seedRtHistory(history, vramTotMb) {{
  if (rtSeeded || !Array.isArray(history) || !history.length) return;
  rtSeeded = true;
  history.slice(-RT_MAX).forEach(p => {{
    const vramPct = vramTotMb && p.gpuVramUsedMb != null ? Math.min(100, (p.gpuVramUsedMb / vramTotMb) * 100) : null;
    rtBuf.push({{
      t: p.timestampMs || Date.now(),
      cpuTemp: p.cpuTempC ?? null,
      gpuTemp: p.gpuTempC ?? null,
      cpuPct: p.cpuUsagePercent ?? null,
      gpuPct: p.gpuUsagePercent ?? null,
      ramPct: p.ramPercent ?? null,
      vramPct,
      cpuMhz: p.cpuClockMhz ?? null,
      gpuMhz: p.gpuClockMhz ?? null,
      fps: null,
      low1: null,
      frameMs: null,
    }});
  }});
}}

function pushRtSample(tel, fps) {{
  if (rtPaused) return;
  const vramPct = tel.gpuVramTotalMb && tel.gpuVramUsedMb != null
    ? Math.min(100, (tel.gpuVramUsedMb / tel.gpuVramTotalMb) * 100)
    : null;
  rtBuf.push({{
    t: Date.now(),
    cpuTemp: tel.cpuTempC ?? null,
    gpuTemp: tel.gpuTempC ?? null,
    cpuPct: tel.cpuUsagePercent ?? null,
    gpuPct: tel.gpuUsagePercent ?? null,
    ramPct: tel.ramPercent ?? null,
    vramPct,
    cpuMhz: tel.cpuBoostClockMhz ?? tel.cpuClockMhz ?? null,
    gpuMhz: tel.gpuClockMhz ?? null,
    fps: fps?.fps ?? null,
    low1: fps?.low1Fps ?? null,
    frameMs: fps?.frametimeMs ?? null,
  }});
  if (rtBuf.length > RT_MAX) rtBuf.shift();
  rtLastPushMs = performance.now();
  updateRtLegends();
}}

function updateRtLegends() {{
  const last = rtBuf[rtBuf.length - 1];
  if (!last) return;
  const chip = (col, lbl, val) => `<span style="color:${{col}};">● ${{lbl}} ${{val}}</span>`;
  const legT = document.getElementById("leg-temps");
  if (legT) legT.innerHTML =
    chip("#38bdf8", "CPU", last.cpuTemp != null ? Math.round(last.cpuTemp) + "°C" : "—") +
    chip("#34d399", "GPU", last.gpuTemp != null ? Math.round(last.gpuTemp) + "°C" : "—");
  const legU = document.getElementById("leg-usage");
  if (legU) legU.innerHTML =
    chip("#38bdf8", "CPU", last.cpuPct != null ? Math.round(last.cpuPct) + "%" : "—") +
    chip("#34d399", "GPU", last.gpuPct != null ? Math.round(last.gpuPct) + "%" : "—") +
    chip("#a78bfa", "RAM", last.ramPct != null ? Math.round(last.ramPct) + "%" : "—") +
    chip("#fbbf24", "VRAM", last.vramPct != null ? Math.round(last.vramPct) + "%" : "—");
  const legC = document.getElementById("leg-clocks");
  if (legC) legC.innerHTML =
    chip("#60a5fa", "CPU", last.cpuMhz != null ? Math.round(last.cpuMhz) + " MHz" : "—") +
    chip("#f472b6", "GPU", last.gpuMhz != null ? Math.round(last.gpuMhz) + " MHz" : "—");
  const legF = document.getElementById("leg-fps");
  if (legF) legF.innerHTML =
    chip("#34d399", "FPS", last.fps != null ? last.fps : "—") +
    chip("#fbbf24", "1%", last.low1 != null ? last.low1 : "—") +
    chip("#fb7185", "FT", last.frameMs != null ? last.frameMs.toFixed(1) + "ms" : "—");
}}

function drawSmoothChart(canvasId, panelKey, series, opts) {{
  const cv = document.getElementById(canvasId);
  if (!cv || cv.offsetParent === null) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = cv.clientWidth || 360;
  const h = cv.clientHeight || 148;
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {{
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(h * dpr);
  }}
  const ctx = cv.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);

  const padL = 40, padR = 12, padT = 10, padB = 16;
  const plotW = Math.max(20, w - padL - padR);
  const plotH = Math.max(20, h - padT - padB);

  // Dynamic or fixed Y scale
  let minY = opts.minY ?? 0;
  let maxY = opts.maxY ?? 100;
  if (opts.autoMax) {{
    let peak = opts.minTop ?? 60;
    for (const s of series) {{
      if (s.secondary) continue;
      for (const p of rtBuf) {{
        const v = p[s.key];
        if (v != null && v > peak) peak = v;
      }}
    }}
    maxY = Math.ceil((peak * 1.15) / (opts.step || 10)) * (opts.step || 10);
  }}

  // Grid & Y labels
  ctx.font = "600 10px Inter,system-ui,sans-serif";
  ctx.fillStyle = "rgba(148,163,184,0.68)";
  ctx.textAlign = "right";
  ctx.textBaseline = "middle";
  const ticks = 4;
  for (let i = 0; i <= ticks; i++) {{
    const f = i / ticks;
    const y = padT + plotH * (1 - f);
    const val = Math.round(minY + (maxY - minY) * f);
    ctx.strokeStyle = i === 0 ? "rgba(255,255,255,0.12)" : "rgba(255,255,255,0.055)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + plotW, y);
    ctx.stroke();
    ctx.fillText(val + (opts.unit || ""), padL - 6, y);
  }}

  // Optional threshold guide (e.g. 80°C)
  if (opts.warnY != null && opts.warnY > minY && opts.warnY < maxY) {{
    const wy = padT + plotH * (1 - (opts.warnY - minY) / (maxY - minY));
    ctx.save();
    ctx.setLineDash([4, 4]);
    ctx.strokeStyle = "rgba(251,113,133,0.34)";
    ctx.beginPath();
    ctx.moveTo(padL, wy);
    ctx.lineTo(padL + plotW, wy);
    ctx.stroke();
    ctx.restore();
  }}

  const n = rtBuf.length;
  if (n < 2) {{
    ctx.fillStyle = "rgba(148,163,184,0.55)";
    ctx.textAlign = "center";
    ctx.fillText(IS_HU ? "Valós idejű adatok fogadása..." : "Streaming real-time samples...", padL + plotW / 2, padT + plotH / 2);
    return;
  }}

  // Smooth horizontal glide between 1s ticks (clamped 0..1)
  const elapsedFrac = rtPaused ? 0 : Math.min(1, Math.max(0, (performance.now() - rtLastPushMs) / 1000));
  const stepX = plotW / (RT_MAX - 1);
  const smoothShift = n >= RT_MAX ? elapsedFrac * stepX : 0;

  ctx.save();
  ctx.beginPath();
  ctx.rect(padL, padT - 4, plotW + 6, plotH + 8);
  ctx.clip();

  let anyDrawn = false;
  for (const s of series) {{
    const pts = [];
    for (let i = 0; i < n; i++) {{
      const raw = rtBuf[i][s.key];
      if (raw == null || !isFinite(raw)) continue;
      const x = padL + plotW - (n - 1 - i) * stepX - smoothShift;
      const clamped = Math.min(s.maxY ?? maxY, Math.max(s.minY ?? minY, raw));
      const norm = (clamped - (s.minY ?? minY)) / ((s.maxY ?? maxY) - (s.minY ?? minY) || 1);
      const y = padT + plotH * (1 - norm);
      pts.push({{ x, y, raw, i }});
    }}
    if (pts.length < 2) continue;
    anyDrawn = true;

    // Smooth quadratic midpoint Bezier curve
    const trace = () => {{
      ctx.beginPath();
      ctx.moveTo(pts[0].x, pts[0].y);
      for (let i = 1; i < pts.length - 1; i++) {{
        const xc = (pts[i].x + pts[i + 1].x) * 0.5;
        const yc = (pts[i].y + pts[i + 1].y) * 0.5;
        ctx.quadraticCurveTo(pts[i].x, pts[i].y, xc, yc);
      }}
      const lastP = pts[pts.length - 1];
      ctx.lineTo(lastP.x, lastP.y);
    }};

    // Gradient area fill for primary curves
    if (s.fill) {{
      trace();
      ctx.lineTo(pts[pts.length - 1].x, padT + plotH);
      ctx.lineTo(pts[0].x, padT + plotH);
      ctx.closePath();
      const grad = ctx.createLinearGradient(0, padT, 0, padT + plotH);
      grad.addColorStop(0, s.fill);
      grad.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = grad;
      ctx.fill();
    }}

    ctx.save();
    if (s.dashed) ctx.setLineDash([4, 3]);
    trace();
    ctx.strokeStyle = s.color;
    ctx.lineWidth = s.width || 2.1;
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    ctx.stroke();
    ctx.restore();

    // Glowing live endpoint dot
    const tip = pts[pts.length - 1];
    ctx.beginPath();
    ctx.arc(tip.x, tip.y, 3.2, 0, Math.PI * 2);
    ctx.fillStyle = s.color;
    ctx.fill();
    ctx.beginPath();
    ctx.arc(tip.x, tip.y, 6.5, 0, Math.PI * 2);
    ctx.fillStyle = s.glow || "rgba(56,189,248,0.25)";
    ctx.fill();
  }}

  if (!anyDrawn && opts.emptyMsg) {{
    ctx.fillStyle = "rgba(148,163,184,0.55)";
    ctx.textAlign = "center";
    ctx.fillText(opts.emptyMsg, padL + plotW / 2, padT + plotH / 2);
  }}

  // Interactive hover crosshair + readout
  const tipEl = document.getElementById("tip-" + panelKey);
  if (rtHoverPanel === panelKey && rtHoverFrac != null && n >= 2) {{
    const hx = padL + rtHoverFrac * plotW;
    const idx = Math.max(0, Math.min(n - 1, Math.round(n - 1 - ((padL + plotW - hx) / stepX))));
    const sample = rtBuf[idx];
    ctx.strokeStyle = "rgba(255,255,255,0.28)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(hx, padT);
    ctx.lineTo(hx, padT + plotH);
    ctx.stroke();
    if (tipEl && sample) {{
      const parts = series
        .map(s => sample[s.key] != null ? `<span style="color:${{s.color}};">${{s.label}}: <strong>${{s.fmt ? s.fmt(sample[s.key]) : Math.round(sample[s.key]) + (s.unit || opts.unit || "")}}</strong></span>` : null)
        .filter(Boolean);
      if (parts.length) {{
        tipEl.innerHTML = parts.join(" &nbsp; ");
        tipEl.classList.add("show");
      }} else tipEl.classList.remove("show");
    }}
  }} else if (tipEl) {{
    tipEl.classList.remove("show");
  }}

  ctx.restore();
}}

function rtAnimLoop() {{
  if (activeTab === "diag" && !document.hidden) {{
    drawSmoothChart("cv-temps", "temps", [
      {{ key: "cpuTemp", label: "CPU", color: "#38bdf8", fill: "rgba(56,189,248,0.22)", glow: "rgba(56,189,248,0.32)" }},
      {{ key: "gpuTemp", label: "GPU", color: "#34d399", fill: "rgba(52,211,153,0.18)", glow: "rgba(52,211,153,0.3)" }},
    ], {{ minY: 20, maxY: 100, warnY: 80, unit: "°C" }});

    drawSmoothChart("cv-usage", "usage", [
      {{ key: "cpuPct", label: "CPU", color: "#38bdf8", fill: "rgba(56,189,248,0.18)", glow: "rgba(56,189,248,0.28)" }},
      {{ key: "gpuPct", label: "GPU", color: "#34d399", fill: "rgba(52,211,153,0.14)", glow: "rgba(52,211,153,0.28)" }},
      {{ key: "ramPct", label: "RAM", color: "#a78bfa", width: 1.8, glow: "rgba(167,139,250,0.28)" }},
      {{ key: "vramPct", label: "VRAM", color: "#fbbf24", width: 1.8, glow: "rgba(251,191,36,0.28)" }},
    ], {{ minY: 0, maxY: 100, unit: "%" }});

    drawSmoothChart("cv-clocks", "clocks", [
      {{ key: "cpuMhz", label: "CPU", color: "#60a5fa", fill: "rgba(96,165,250,0.2)", glow: "rgba(96,165,250,0.3)" }},
      {{ key: "gpuMhz", label: "GPU", color: "#f472b6", fill: "rgba(244,114,182,0.18)", glow: "rgba(244,114,182,0.3)" }},
    ], {{ minY: 0, autoMax: true, minTop: 2500, step: 500, unit: "" }});

    drawSmoothChart("cv-fps", "fps", [
      {{ key: "fps", label: "FPS", color: "#34d399", fill: "rgba(52,211,153,0.24)", glow: "rgba(52,211,153,0.34)" }},
      {{ key: "low1", label: "1% Low", color: "#fbbf24", width: 1.8, glow: "rgba(251,191,36,0.28)" }},
      {{ key: "frameMs", label: "FT", color: "#fb7185", width: 1.5, dashed: true, secondary: true, minY: 0, maxY: 50, fmt: v => v.toFixed(1) + "ms", glow: "rgba(251,113,133,0.25)" }},
    ], {{ minY: 0, autoMax: true, minTop: 120, step: 30, unit: "", emptyMsg: IS_HU ? "FPS mérés játék indításakor automatikusan indul" : "Live FPS chart starts automatically when a game runs" }});
  }}
  requestAnimationFrame(rtAnimLoop);
}}

["temps","usage","clocks","fps"].forEach(k => {{
  const cv = document.getElementById("cv-" + k);
  if (!cv) return;
  const onMove = (clientX) => {{
    const r = cv.getBoundingClientRect();
    const frac = (clientX - r.left - 40) / Math.max(20, r.width - 52);
    rtHoverPanel = k;
    rtHoverFrac = Math.min(1, Math.max(0, frac));
  }};
  cv.addEventListener("mousemove", e => onMove(e.clientX));
  cv.addEventListener("touchmove", e => {{ if (e.touches[0]) onMove(e.touches[0].clientX); }}, {{ passive: true }});
  cv.addEventListener("mouseleave", () => {{ if (rtHoverPanel === k) rtHoverPanel = null; }});
  cv.addEventListener("touchend", () => {{ if (rtHoverPanel === k) rtHoverPanel = null; }});
}});

document.querySelectorAll("[data-rtmode]").forEach(btn => {{
  btn.addEventListener("click", () => {{
    const mode = btn.getAttribute("data-rtmode");
    document.querySelectorAll("[data-rtmode]").forEach(b => b.classList.toggle("active", b === btn));
    const grid = document.getElementById("rt-grid");
    grid?.classList.toggle("single", mode !== "all");
    document.querySelectorAll("[data-rtpanel]").forEach(p => {{
      p.classList.toggle("hidden", mode !== "all" && p.getAttribute("data-rtpanel") !== mode);
    }});
  }});
}});

document.getElementById("rt-pause-btn")?.addEventListener("click", e => {{
  rtPaused = !rtPaused;
  e.currentTarget.textContent = rtPaused ? "▶" : "⏸";
  const b = document.getElementById("rt-rate-badge");
  if (b) b.textContent = rtPaused ? (IS_HU ? "SZÜNET" : "PAUSED") : "1s LIVE";
}});

let volDebounce = null;
async function sendAudio(payload, silent = false) {{
  try {{
    const r = await fetch("/api/audio", {{
      method: "POST",
      headers: {{ "Content-Type": "application/json" }},
      body: JSON.stringify(payload)
    }});
    if (r.ok) {{
      const j = await r.json().catch(() => ({{}}));
      if (j.audio) cachedAudioState = j.audio;
      if (!silent) showToast(IS_HU ? "Hangbeállítás alkalmazva" : "Audio updated");
      loadDiagnostics(true);
    }}
  }} catch {{}}
}}
function onVolSlide(val) {{
  const lbl = document.getElementById("rc-vol-lbl");
  if (lbl) lbl.textContent = val + "%";
  clearTimeout(volDebounce);
  volDebounce = setTimeout(() => sendAudio({{ volume: Number(val) }}, true), 180);
}}

async function triggerRemoteCapture(kind) {{
  showToast(kind === "screenshot"
    ? (IS_HU ? "Screenshot készítése..." : "Capturing screenshot...")
    : (IS_HU ? "Instant Replay mentése..." : "Saving Instant Replay..."));
  try {{
    const r = await fetch("/api/capture/" + kind, {{ method: "POST" }});
    if (r.ok) {{
      showToast(kind === "screenshot"
        ? (IS_HU ? "Screenshot elmentve!" : "Screenshot saved!")
        : (IS_HU ? "Instant Replay elmentve!" : "Instant Replay saved!"));
      loadDiagnostics();
    }} else {{
      const j = await r.json().catch(() => ({{}}));
      showToast(j.error || (IS_HU ? "Rögzítési hiba" : "Capture failed"));
    }}
  }} catch {{}}
}}

function askStopGame(title) {{
  openConfirm({{
    title: IS_HU ? "Futó játék leállítása" : "Stop Running Game",
    desc: IS_HU ? `Biztosan bezárod ezt a játékot a PC-n: ${{title}}?` : `Are you sure you want to close ${{title}} on your PC?`,
    showCheck: false,
    onConfirm: async () => {{
      const r = await fetch("/api/game/stop", {{ method: "POST" }});
      if (r.ok) {{
        showToast(IS_HU ? "Játék leállítva!" : "Game stopped!");
        document.getElementById("game-modal")?.classList.remove("open");
        loadDiagnostics();
        if (activeTab === "library") loadLibrary();
      }}
    }}
  }});
}}

async function launchGameRemote(gameId, title) {{
  showToast((IS_HU ? "Indítás PC-n: " : "Launching on PC: ") + title);
  const r = await fetch(`/api/library/${{encodeURIComponent(gameId)}}/launch`, {{ method: "POST" }});
  if (r.ok) {{
    showToast((IS_HU ? "Elindítva: " : "Launched: ") + title);
    document.getElementById("game-modal")?.classList.remove("open");
    loadDiagnostics();
    loadLibrary();
  }} else {{
    const j = await r.json().catch(() => ({{}}));
    showToast(j.error || (IS_HU ? "Indítási hiba" : "Launch failed"));
  }}
}}

function askPower(action, label) {{
  openConfirm({{
    title: IS_HU ? `PC ${{label}}` : `PC ${{label}}`,
    desc: IS_HU
      ? `Biztosan végrehajtod ezt a távoli energia-parancsot: ${{label}}?`
      : `Are you sure you want to send remote power command: ${{label}}?`,
    showCheck: false,
    onConfirm: async () => {{
      const r = await fetch("/api/power", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ action }})
      }});
      if (r.ok) showToast((IS_HU ? "Parancs elküldve: " : "Command sent: ") + label);
    }}
  }});
}}

// --- DIAGNOSTICS, FPS & NOW PLAYING ---
async function loadDiagnostics(forceFull = false) {{
  try {{
    const isFast = !forceFull && cachedSysInfo != null && (diagTickCount % 5 !== 0);
    diagTickCount++;
    const r = await fetch(isFast ? "/api/diagnostics?fast=1" : "/api/diagnostics");
    if (r.status === 401) {{ location.reload(); return; }}
    const d = await r.json();
    setConnOnline(true);
    const rg = d.runningGame;
    const fps = d.fps || {{}};
    const tel = d.telemetry || {{}};
    if (d.system) cachedSysInfo = d.system;
    if (d.audio) cachedAudioState = d.audio;
    const sys = cachedSysInfo || {{}};
    const ctrl = d.controllers || {{}};
    const vault = d.vault || {{}};
    const counts = d.counts || {{}};
    const audio = cachedAudioState || {{}};
    const history = d.history || [];
    const activity = d.activity || [];
    seedRtHistory(history, tel.gpuVramTotalMb);
    pushRtSample(tel, fps);

    // Update header live pill
    const pill = document.getElementById("hdr-live-pill");
    if (pill) {{
      if (rg) {{
        pill.className = "live-pill";
        pill.textContent = `🎮 ${{rg.title}}${{fps.fps ? " • " + fps.fps + " FPS" : ""}}`;
      }} else {{
        pill.className = "live-pill idle";
        pill.textContent = IS_HU ? "● Készenlét (Menü)" : "● Idle (Menu)";
      }}
    }}

    if (activeTab !== "diag") return;

    // Hero Now Playing Card
    const nowBox = document.getElementById("now-playing-box");
    if (rg) {{
      const gIdEnc = encodeURIComponent(rg.gameId);
      const elapsedSec = rg.startedAt ? Math.max(0, Math.floor((Date.now() - new Date(rg.startedAt).getTime()) / 1000)) : 0;
      const techTags = (rg.detectedTech || []).concat(rg.graphicsApi ? [rg.graphicsApi] : []).slice(0, 6);
      nowBox.innerHTML = `<div class="hero-now">
        ${{rg.hasHero ? `<img class="hero-bg" src="/api/games/${{gIdEnc}}/art?kind=hero" onerror="this.style.display='none'" />` : ""}}
        <div class="hero-now-inner">
          <div class="row" style="gap:16px;flex:1;min-width:240px;">
            ${{rg.hasCover ? `<img class="hero-cover" src="/api/games/${{gIdEnc}}/art?kind=cover" onerror="this.style.display='none'" />` : ""}}
            <div>
              <div style="display:flex;align-items:center;gap:8px;margin-bottom:4px;flex-wrap:wrap;">
                <span class="tag run">${{rg.phase === "launching" ? (IS_HU ? "INDÍTÁS..." : "LAUNCHING...") : (IS_HU ? "ÉPPEN FUT" : "NOW PLAYING")}}</span>
                ${{rg.source ? `<span class="tag">${{esc(String(rg.source).toUpperCase())}}</span>` : ""}}
                <span class="muted" style="font-size:.76rem;">⏱ ${{fmtUptime(elapsedSec)}}</span>
                <button class="btn danger" style="padding:4px 11px;font-size:.74rem;" onclick='askStopGame(${{JSON.stringify(rg.title)}})'>⏹ ${{IS_HU ? "Leállítás" : "Stop"}}</button>
              </div>
              <div style="font-size:1.5rem;font-weight:900;line-height:1.15;">${{esc(rg.title)}}</div>
              <div class="muted" style="margin-top:3px;">${{esc(rg.developer || "")}} ${{rg.playtimeMinutes ? "• " + (IS_HU ? "Összes: " : "Total: ") + fmtHours(rg.playtimeMinutes) : ""}}</div>
              ${{techTags.length ? `<div class="tag-row" style="margin-top:8px;">${{techTags.map(t => `<span class="tag">${{esc(t)}}</span>`).join("")}}</div>` : ""}}
            </div>
          </div>
          <div class="fps-strip">
            <div class="fps-box"><small>FPS</small><strong style="color:#34d399;">${{fps.fps ?? "—"}}</strong></div>
            <div class="fps-box"><small>AVG</small><strong style="color:#38bdf8;">${{fps.avgFps ?? "—"}}</strong></div>
            <div class="fps-box"><small>1% LOW</small><strong style="color:#fbbf24;">${{fps.low1Fps ?? "—"}}</strong></div>
            <div class="fps-box"><small>0.1% LOW</small><strong style="color:#fb7185;">${{fps.low01Fps ?? "—"}}</strong></div>
            <div class="fps-box"><small>FRAME</small><strong>${{fps.frametimeMs ? fps.frametimeMs.toFixed(1) + "ms" : "—"}}</strong></div>
          </div>
        </div>
      </div>`;
    }} else {{
      nowBox.innerHTML = `<div class="hero-now" style="min-height:120px;">
        <div class="hero-now-inner">
          <div>
            <span class="tag">${{IS_HU ? "PRIMESTATION AKTÍV" : "PRIMESTATION READY"}}</span>
            <div style="font-size:1.35rem;font-weight:900;margin-top:6px;">${{esc(sys.hostname || "PrimeStation PC")}}</div>
            <div class="muted">${{esc(sys.cpuBrand || "")}} • ${{esc(tel.gpuName || "")}}</div>
          </div>
          <div class="fps-strip">
            <div class="fps-box"><small>${{IS_HU ? "JÁTÉKOK" : "GAMES"}}</small><strong style="color:#38bdf8;">${{counts.games || 0}}</strong></div>
            <div class="fps-box"><small>${{IS_HU ? "MÉDIA" : "MEDIA"}}</small><strong style="color:#818cf8;">${{counts.media || 0}}</strong></div>
            <div class="fps-box"><small>${{IS_HU ? "TRÓFEÁK" : "TROPHIES"}}</small><strong style="color:#fbbf24;">${{counts.trophiesUnlocked || 0}}</strong></div>
            <div class="fps-box"><small>${{IS_HU ? "ÜZEMIDŐ" : "UPTIME"}}</small><strong>${{fmtUptime(tel.uptimeSeconds)}}</strong></div>
          </div>
        </div>
      </div>`;
    }}

    const cpuPct = Math.round(tel.cpuUsagePercent || 0);
    const gpuPct = tel.gpuUsagePercent != null ? Math.round(tel.gpuUsagePercent) : null;
    const vramUsedGb = tel.gpuVramUsedMb != null ? (tel.gpuVramUsedMb / 1024).toFixed(1) : null;
    const vramTotGb = tel.gpuVramTotalMb != null ? (tel.gpuVramTotalMb / 1024).toFixed(1) : null;
    const vramPct = tel.gpuVramTotalMb ? Math.min(100, Math.round((tel.gpuVramUsedMb / tel.gpuVramTotalMb) * 100)) : 0;
    const ramPct = Math.round(tel.ramPercent || 0);
    const pads = ctrl.connectedControllers || [];
    const drives = sys.drives || [];

    document.getElementById("diag-cards").innerHTML = `
      <div class="diag-card">
        <div class="diag-head"><h3>CPU</h3><span class="pill">${{tel.cpuTempC != null ? Math.round(tel.cpuTempC) + " °C" : "—"}}</span></div>
        <div class="row" style="justify-content:space-between;align-items:baseline;">
          <span class="diag-big" style="color:#38bdf8;">${{cpuPct}}%</span>
          <span class="muted">${{tel.cpuClockMhz ? (tel.cpuClockMhz / 1000).toFixed(2) + " GHz" : ""}}</span>
        </div>
        <div class="meter"><div style="width:${{cpuPct}}%;background:${{meterColor(cpuPct)}};"></div></div>
        <div class="kv-row"><span>${{IS_HU ? "Processzor" : "Processor"}}</span><span style="text-align:right;">${{esc(sys.cpuBrand || "—")}}</span></div>
        ${{tel.topCpuProcess ? `<div class="kv-row"><span>Top</span><span>${{esc(tel.topCpuProcess.name)}} (${{Math.round(tel.topCpuProcess.cpuPercent)}}%)</span></div>` : ""}}
      </div>

      <div class="diag-card">
        <div class="diag-head"><h3>GPU</h3><span class="pill">${{tel.gpuTempC != null ? Math.round(tel.gpuTempC) + " °C" : "—"}}</span></div>
        <div class="row" style="justify-content:space-between;align-items:baseline;">
          <span class="diag-big" style="color:#34d399;">${{gpuPct != null ? gpuPct + "%" : "—"}}</span>
          <span class="muted">${{tel.gpuClockMhz ? tel.gpuClockMhz + " MHz" : ""}}${{tel.gpuPowerW ? " • " + Math.round(tel.gpuPowerW) + " W" : ""}}</span>
        </div>
        <div class="meter"><div style="width:${{gpuPct ?? 0}}%;background:${{meterColor(gpuPct ?? 0)}};"></div></div>
        <div class="kv-row"><span>VRAM</span><span>${{vramUsedGb && vramTotGb ? vramUsedGb + " / " + vramTotGb + " GB (" + vramPct + "%)" : "—"}}</span></div>
        <div class="kv-row"><span>${{IS_HU ? "Kártya" : "Card"}}</span><span style="text-align:right;">${{esc(tel.gpuName || "—")}}</span></div>
        ${{tel.gpuFanPercent != null || tel.gpuDriver ? `<div class="kv-row"><span>${{IS_HU ? "Ventilátor / Driver" : "Fan / Driver"}}</span><span>${{tel.gpuFanPercent != null ? tel.gpuFanPercent + "%" : "—"}}${{tel.gpuDriver ? " • v" + esc(tel.gpuDriver) : ""}}</span></div>` : ""}}
      </div>

      <div class="diag-card">
        <div class="diag-head"><h3>RAM</h3><span class="pill">${{ramPct}}%</span></div>
        <div class="row" style="justify-content:space-between;align-items:baseline;">
          <span class="diag-big" style="color:#818cf8;">${{(tel.ramUsedGb || 0).toFixed(1)}} GB</span>
          <span class="muted">/ ${{(tel.ramTotalGb || 0).toFixed(1)}} GB</span>
        </div>
        <div class="meter"><div style="width:${{ramPct}}%;background:${{meterColor(ramPct)}};"></div></div>
        <div class="kv-row"><span>${{IS_HU ? "Összes üzemidő" : "Lifetime Uptime"}}</span><span>${{fmtUptime(tel.lifetimeUptimeSeconds)}}</span></div>
        <div class="kv-row"><span>${{IS_HU ? "Összes játékidő" : "Lifetime Playtime"}}</span><span>${{fmtHours(tel.lifetimePlaytimeMinutes)}}</span></div>
      </div>

      <div class="diag-card">
        <div class="diag-head"><h3>${{IS_HU ? "Kontrollerek" : "Controllers"}}</h3><span class="pill">${{pads.length}}</span></div>
        ${{pads.length ? pads.map(c => `<div style="padding:8px 10px;border-radius:12px;background:rgba(255,255,255,.05);display:flex;justify-content:space-between;align-items:center;gap:8px;">
          <div style="min-width:0;">
            <div style="font-weight:700;font-size:.82rem;">P${{c.slot}} • ${{esc(c.name)}}</div>
            <div class="muted" style="font-size:.72rem;">${{esc(c.connectionType.toUpperCase())}}</div>
          </div>
          <span class="pill ${{c.charging ? "seed" : "dl"}}">${{c.charging ? "⚡ " : ""}}${{c.batteryPercent != null ? c.batteryPercent + "%" : "—"}}</span>
        </div>`).join("") : `<div class="muted">${{IS_HU ? "Nincs csatlakoztatott kontroller." : "No controller connected."}}</div>`}}
      </div>

      <div class="diag-card">
        <div class="diag-head"><h3>${{IS_HU ? "Meghajtók" : "Storage Drives"}}</h3><span class="pill">${{drives.length}}</span></div>
        ${{drives.length ? drives.slice(0, 5).map(dr => {{
          const used = Math.max(0, dr.totalGb - dr.availableGb);
          const pct = dr.totalGb ? Math.round((used / dr.totalGb) * 100) : 0;
          return `<div>
            <div class="kv-row" style="margin-bottom:4px;"><span>${{esc(dr.mountPoint)}} ${{esc(dr.name || "")}}</span><span>${{dr.availableGb.toFixed(0)}} GB ${{IS_HU ? "szabad" : "free"}}</span></div>
            <div class="meter"><div style="width:${{pct}}%;background:${{meterColor(pct)}};"></div></div>
          </div>`;
        }}).join("") : `<div class="muted">—</div>`}}
      </div>

      <div class="diag-card">
        <div class="diag-head"><h3>Save Vault</h3><span class="pill ${{!vault.enabled ? "" : vault.online ? "seed" : "pause"}}">${{!vault.enabled ? (IS_HU ? "Kikapcsolva" : "Disabled") : vault.online ? (IS_HU ? "Online" : "Online") : (IS_HU ? "Offline (Helyi mód)" : "Offline (Local Fallback)")}}</span></div>
        <div class="kv-row"><span>Backend</span><span>${{esc((vault.backend || "—").toUpperCase())}}</span></div>
        <div class="kv-row"><span>${{IS_HU ? "Feltöltésre váró média" : "Pending Media Uploads"}}</span><span>${{vault.pendingMediaCount || 0}}</span></div>
        <div class="kv-row"><span>${{IS_HU ? "Helyi törlés feltöltés után" : "Delete Local After Upload"}}</span><span>${{vault.deleteLocalAfterUpload ? (IS_HU ? "Igen" : "Yes") : (IS_HU ? "Nem" : "No")}}</span></div>
      </div>
    `;

    // Skip rebuilding interactive remote-control inputs if user is actively interacting with slider/select
    const activeEl = document.activeElement;
    const interacting = activeEl && (activeEl.id === "rc-vol" || activeEl.id === "rc-dev");
    const extraEl = document.getElementById("diag-extra");
    if (extraEl && !interacting) {{
      const devs = audio.devices || [];
      const vol = audio.volumePercent != null ? audio.volumePercent : 50;
      extraEl.innerHTML = `
        <div class="diag-card">
          <div class="diag-head"><h3>${{IS_HU ? "Távoli vezérlés" : "Remote Control"}}</h3><span class="pill" id="rc-vol-lbl">${{audio.muted ? (IS_HU ? "Némítva" : "Muted") : vol + "%"}}</span></div>
          <div class="row" style="gap:8px;flex-wrap:nowrap;">
            <button class="btn" style="padding:7px 11px;" onclick="sendAudio({{ muted: ${{!audio.muted}} }})">${{audio.muted ? "🔇" : "🔊"}}</button>
            <input id="rc-vol" type="range" min="0" max="100" value="${{vol}}" oninput="onVolSlide(this.value)" style="flex:1;accent-color:#38bdf8;" />
            <button class="btn ${{audio.micMuted ? "danger" : ""}}" style="padding:7px 11px;" onclick="sendAudio({{ toggleMic: true }})" title="${{IS_HU ? "Mikrofon némítás" : "Toggle Mic Mute"}}">${{audio.micMuted ? "🎙✕" : "🎙"}}</button>
          </div>
          ${{devs.length ? `<select id="rc-dev" onchange="sendAudio({{ deviceId: this.value }})" style="padding:8px 12px;font-size:.82rem;">
            ${{devs.map(dv => `<option value="${{esc(dv.id)}}" ${{dv.isDefault ? "selected" : ""}}>${{esc(dv.name)}}</option>`).join("")}}
          </select>` : ""}}
          <div class="row" style="gap:8px;">
            <button class="btn sky" style="flex:1;justify-content:center;" onclick="triggerRemoteCapture('screenshot')">📷 Screenshot</button>
            <button class="btn" style="flex:1;justify-content:center;" onclick="triggerRemoteCapture('replay')">🎬 Replay</button>
          </div>
          <div class="row" style="gap:8px;">
            <button class="btn" style="flex:1;justify-content:center;" onclick="askPower('sleep', '${{IS_HU ? "Alvó mód" : "Sleep"}}')">💤 ${{IS_HU ? "Alvás" : "Sleep"}}</button>
            <button class="btn" style="flex:1;justify-content:center;" onclick="askPower('restart', '${{IS_HU ? "Újraindítás" : "Restart"}}')">↻ ${{IS_HU ? "Újraindít" : "Restart"}}</button>
            <button class="btn danger" style="flex:1;justify-content:center;" onclick="askPower('shutdown', '${{IS_HU ? "Kikapcsolás" : "Shutdown"}}')">⏻ ${{IS_HU ? "Ki" : "Off"}}</button>
          </div>
        </div>

        <div class="diag-card">
          <div class="diag-head"><h3>${{IS_HU ? "Távoli napló" : "Remote Activity Log"}}</h3><span class="pill">${{activity.length}}</span></div>
          <div style="display:flex;flex-direction:column;gap:6px;max-height:178px;overflow-y:auto;">
            ${{activity.length ? activity.slice(0, 10).map(a => `<div style="padding:7px 10px;border-radius:11px;background:rgba(255,255,255,.04);border-left:3px solid ${{a.kind === "warning" ? "#fbbf24" : a.kind === "success" ? "#34d399" : "#38bdf8"}};">
              <div style="display:flex;justify-content:space-between;gap:8px;font-size:.78rem;font-weight:700;">
                <span>${{esc(a.title)}}</span>
                <span class="muted" style="font-size:.69rem;">${{new Date(a.timestamp).toLocaleTimeString()}}</span>
              </div>
              <div class="muted" style="font-size:.71rem;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">${{esc(a.subtitle)}}</div>
            </div>`).join("") : `<div class="muted">${{IS_HU ? "Még nincs naplózott távoli esemény." : "No remote activity recorded yet."}}</div>`}}
          </div>
        </div>
      `;
    }}
  }} catch {{
    setConnOnline(false);
  }}
}}

// --- GAME LIBRARY ---
async function loadLibrary() {{
  const grid = document.getElementById("lib-grid");
  if (grid && !libraryItems.length) {{
    grid.innerHTML = `<div class="card muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Könyvtár betöltése..." : "Loading library..."}}</div>`;
  }}
  try {{
    const r = await fetch("/api/library");
    if (r.status === 401) {{ location.reload(); return; }}
    libraryItems = await r.json();
    renderLibrary();
  }} catch {{}}
}}

function renderLibrary() {{
  const grid = document.getElementById("lib-grid");
  if (!grid) return;
  const q = (document.getElementById("lib-search")?.value || "").trim().toLowerCase();
  const sort = document.getElementById("lib-sort")?.value || "recent";
  let list = libraryItems.filter(g => {{
    if (libFavOnly && !g.favorite) return false;
    if (q && !(g.title || "").toLowerCase().includes(q) && !(g.developer || "").toLowerCase().includes(q)) return false;
    return true;
  }});
  list.sort((a, b) => {{
    if (a.isRunning !== b.isRunning) return a.isRunning ? -1 : 1;
    if (sort === "title") return (a.sortTitle || a.title).localeCompare(b.sortTitle || b.title);
    if (sort === "playtime") return (b.playtimeMinutes || 0) - (a.playtimeMinutes || 0);
    if (sort === "fps") return (b.latestPerf?.avgFps || 0) - (a.latestPerf?.avgFps || 0);
    return (b.lastPlayed || "").localeCompare(a.lastPlayed || "");
  }});
  window.__filteredLib = list;
  if (!list.length) {{
    grid.innerHTML = `<div class="card muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Nincs találat a könyvtárban." : "No games match your filter."}}</div>`;
    return;
  }}
  grid.innerHTML = list.map((g, idx) => {{
    const idEnc = encodeURIComponent(g.id);
    const avgFps = g.latestPerf?.avgFps ? Math.round(g.latestPerf.avgFps) : null;
    return `<div class="g-card ${{g.isRunning ? "running" : ""}}" onclick="openGameDetail(${{idx}})">
      <div class="g-art">
        ${{g.hasCover ? `<img src="/api/games/${{idEnc}}/art?kind=cover" loading="lazy" onerror="this.style.display='none'" />` : `<span style="font-size:2rem;opacity:.35;">🎮</span>`}}
        <span class="badge">${{esc(String(g.source || "pc").toUpperCase())}}</span>
        ${{g.isRunning ? `<span class="badge-right"><span class="tag run">${{IS_HU ? "FUT" : "LIVE"}}</span></span>` : g.favorite ? `<span class="badge-right"><span class="tag" style="background:rgba(251,191,36,.85);color:#451a03;">★</span></span>` : ""}}
      </div>
      <div class="g-body">
        <div class="g-title">${{esc(g.title)}}</div>
        <div class="g-meta">
          <span>${{fmtHours(g.playtimeMinutes)}}</span>
          <span>${{g.installSizeBytes ? fmtSize(g.installSizeBytes) : ""}}</span>
        </div>
        <div class="tag-row">
          ${{avgFps ? `<span class="tag fps">${{avgFps}} FPS</span>` : ""}}
          ${{g.trophies && g.trophies.total ? `<span class="tag">🏆 ${{g.trophies.unlocked}}/${{g.trophies.total}}</span>` : ""}}
          ${{g.mediaCount ? `<span class="tag">📷 ${{g.mediaCount}}</span>` : ""}}
        </div>
      </div>
    </div>`;
  }}).join("");
}}

function openGameDetail(idx) {{
  const g = (window.__filteredLib || [])[idx];
  if (!g) return;
  const idEnc = encodeURIComponent(g.id);
  const perfRows = (g.perfHistory || []).map(p => `<div class="stat" style="padding:10px 12px;">
    <small>${{esc(p.gpuName || "GPU")}} • ${{p.sessions}}× ${{IS_HU ? "mérés" : "runs"}}</small>
    <div class="row" style="gap:14px;margin-top:4px;">
      <span><strong style="color:#34d399;">${{Math.round(p.avgFps)}}</strong> <small style="display:inline;">AVG</small></span>
      <span><strong style="color:#fbbf24;">${{Math.round(p.low1Fps)}}</strong> <small style="display:inline;">1%</small></span>
      <span><strong style="color:#fb7185;">${{Math.round(p.low01Fps)}}</strong> <small style="display:inline;">0.1%</small></span>
    </div>
  </div>`).join("");
  const tech = (g.detectedTech || []).concat(g.graphicsApi ? [g.graphicsApi] : []);
  document.getElementById("game-modal-content").innerHTML = `
    <div class="gm-hero">
      ${{g.hasHero ? `<img src="/api/games/${{idEnc}}/art?kind=hero" onerror="this.style.display='none'" />` : ""}}
      <div class="gm-hero-ov">
        <div>
          <div class="tag-row" style="margin-bottom:6px;">
            <span class="tag">${{esc(String(g.source || "pc").toUpperCase())}}</span>
            ${{g.releaseDate ? `<span class="tag">${{esc(g.releaseDate)}}</span>` : ""}}
            ${{g.installSizeBytes ? `<span class="tag">${{fmtSize(g.installSizeBytes)}}</span>` : ""}}
          </div>
          <div style="font-size:1.5rem;font-weight:900;">${{esc(g.title)}}</div>
          <div class="muted">${{esc(g.developer || "")}}${{g.genres?.length ? " • " + esc(g.genres.slice(0,3).join(", ")) : ""}}</div>
        </div>
        <div class="row" style="gap:8px;">
          ${{g.isRunning
            ? `<button class="btn danger" onclick='askStopGame(${{JSON.stringify(g.title)}})'>⏹ ${{IS_HU ? "Leállítás" : "Stop"}}</button>`
            : `<button class="btn sky" onclick='launchGameRemote(${{JSON.stringify(g.id)}}, ${{JSON.stringify(g.title)}})'>▶ ${{IS_HU ? "Indítás PC-n" : "Launch on PC"}}</button>`}}
          <button class="btn" onclick="document.getElementById('game-modal').classList.remove('open')">✕</button>
        </div>
      </div>
    </div>
    <div class="gm-body">
      <div class="stats" style="margin-bottom:0;">
        <div class="stat"><small>${{IS_HU ? "Játékidő" : "Playtime"}}</small><strong>${{fmtHours(g.playtimeMinutes)}}</strong></div>
        <div class="stat"><small>HowLongToBeat</small><strong>${{g.hltb?.mainHours ? g.hltb.mainHours.toFixed(0) + (IS_HU ? " óra" : " hrs") : "—"}}</strong></div>
        <div class="stat"><small>${{IS_HU ? "Trófeák" : "Trophies"}}</small><strong>${{g.trophies ? g.trophies.unlocked + " / " + g.trophies.total : "—"}}</strong></div>
        <div class="stat"><small>${{IS_HU ? "Mentett média" : "Captures"}}</small><strong>${{g.mediaCount || 0}}</strong></div>
      </div>
      ${{tech.length ? `<div class="tag-row">${{tech.map(t => `<span class="tag">${{esc(t)}}</span>`).join("")}}</div>` : ""}}
      ${{perfRows ? `<div><div class="muted" style="font-weight:700;margin-bottom:8px;">${{IS_HU ? "Mért FPS teljesítmény" : "Recorded FPS Performance"}}</div><div class="stats" style="margin-bottom:0;">${{perfRows}}</div></div>` : ""}}
      ${{g.description ? `<p class="muted" style="margin:0;line-height:1.55;">${{esc(g.description)}}</p>` : ""}}
    </div>
  `;
  document.getElementById("game-modal").classList.add("open");
}}
document.getElementById("game-modal")?.addEventListener("click", e => {{
  if (e.target.id === "game-modal") e.target.classList.remove("open");
}});
document.getElementById("lib-search")?.addEventListener("input", renderLibrary);
document.getElementById("lib-sort")?.addEventListener("change", renderLibrary);
document.getElementById("lib-fav-btn")?.addEventListener("click", e => {{
  libFavOnly = !libFavOnly;
  e.currentTarget.classList.toggle("active", libFavOnly);
  renderLibrary();
}});
document.getElementById("refresh-lib-btn")?.addEventListener("click", loadLibrary);

// --- PRIMETORRENT ---
async function loadTorrents() {{
  if (!ALLOW_T) return;
  try {{
    const r = await fetch("/api/torrents");
    if (r.status === 401) {{ location.reload(); return; }}
    const d = await r.json();
    const notice = d.portalNotice || {{}};
    const bannerEl = document.getElementById("t-policy-banner");
    if (bannerEl) {{
      if (notice.suspendedForIso) {{
        bannerEl.innerHTML = `<div class="banner">💿 <span>${{IS_HU ? "ISO lemezkép csatolva — A PrimeTorrent átmenetileg fel van függesztve, amíg a telepítő / ISO aktív." : "ISO image mounted — PrimeTorrent is temporarily suspended while the ISO is mounted."}}</span></div>`;
      }} else if (notice.gameRunning && notice.pauseDuringGameSetting) {{
        bannerEl.innerHTML = `<div class="banner">🎮 <span>${{IS_HU
          ? `Játék fut: <strong>${{esc(notice.runningGameTitle || "")}}</strong> — A torrent letöltés játék közben szüneteltetve van a beállítások alapján (az újonnan hozzáadott torrentek sorba kerülnek, és a játék bezárásakor automatikusan elindulnak).`
          : `Game running: <strong>${{esc(notice.runningGameTitle || "")}}</strong> — Torrent downloads are paused during gameplay per settings (new torrents will queue and resume automatically when the game exits).`}}</span></div>`;
      }} else if (notice.gameRunning) {{
        bannerEl.innerHTML = `<div class="banner info">🎮 <span>${{IS_HU
          ? `Játék fut: <strong>${{esc(notice.runningGameTitle || "")}}</strong> — A torrentezés játék közben is engedélyezve van.`
          : `Game running: <strong>${{esc(notice.runningGameTitle || "")}}</strong> — Torrenting is enabled during gameplay.`}}</span></div>`;
      }} else {{
        bannerEl.innerHTML = "";
      }}
    }}

    document.getElementById("t-stats").innerHTML = `
      <div class="stat"><small>${{IS_HU ? "Letöltés" : "Download"}}</small><strong style="color:#38bdf8">↓ ${{fmtSpeed(d.downloadSpeed)}}</strong></div>
      <div class="stat"><small>${{IS_HU ? "Feltöltés" : "Upload"}}</small><strong style="color:#34d399">↑ ${{fmtSpeed(d.uploadSpeed)}}</strong></div>
      <div class="stat"><small>${{IS_HU ? "Aktív" : "Active"}}</small><strong>${{d.activeCount || 0}}</strong></div>
      <div class="stat"><small>${{IS_HU ? "Összes" : "Total"}}</small><strong>${{(d.torrents || []).length}}</strong></div>
    `;
    const list = d.torrents || [];
    window.__torrentsList = list;
    const el = document.getElementById("t-list");
    if (!list.length) {{
      el.innerHTML = `<div class="card muted" style="text-align:center;">${{IS_HU ? "Nincs aktív torrent. Illessz be egy magnet linket vagy tölts fel .torrent fájlt fent!" : "No torrents yet. Paste a magnet link or upload a .torrent file above!"}}</div>`;
      return;
    }}
    el.innerHTML = list.map((t, idx) => {{
      const pct = Math.min(100, Math.round((t.percentDone || 0) * 100));
      const paused = t.status === 0;
      const seeding = t.status === 6 || pct >= 100;
      const badgeCls = paused ? "pause" : seeding ? "seed" : "dl";
      const badgeTxt = paused ? (IS_HU ? "Szünet" : "Paused") : seeding ? (IS_HU ? "Seedelés" : "Seeding") : (IS_HU ? "Letöltés" : "Downloading");
      return `<div class="t-item">
        <div class="row" style="justify-content:space-between;">
          <strong style="word-break:break-word;flex:1;min-width:180px;">${{esc(t.name)}}</strong>
          <div class="row" style="gap:6px;">
            <span class="pill ${{badgeCls}}">${{badgeTxt}}</span>
            <span class="muted">${{pct}}% • ${{fmtSize(t.totalSize)}}</span>
          </div>
        </div>
        <div class="bar"><div style="width:${{pct}}%"></div></div>
        <div class="row" style="justify-content:space-between;">
          <span class="muted">↓ ${{fmtSpeed(t.rateDownload)}} • ↑ ${{fmtSpeed(t.rateUpload)}}</span>
          <div class="row">
            <button class="btn" onclick="ctrlT(${{t.id}}, '${{paused ? "start" : "stop"}}', false)">${{paused ? (IS_HU ? "Indítás" : "Resume") : (IS_HU ? "Szünet" : "Pause")}}</button>
            <button class="btn danger" onclick="askDeleteTorrent(${{idx}})">🗑 ${{IS_HU ? "Törlés" : "Remove"}}</button>
          </div>
        </div>
      </div>`;
    }}).join("");
  }} catch {{}}
}}

function askDeleteTorrent(idx) {{
  const t = (window.__torrentsList || [])[idx];
  if (!t) return;
  openConfirm({{
    title: IS_HU ? "Torrent törlése" : "Remove Torrent",
    desc: t.name,
    showCheck: true,
    checkDefault: true,
    checkLabel: IS_HU ? "Letöltött fájlok törlése is a lemezről (ajánlott)" : "Also delete downloaded files from disk (default)",
    onConfirm: async (delFiles) => {{
      await ctrlT(t.id, "remove", delFiles);
    }}
  }});
}}

async function ctrlT(id, action, del) {{
  const r = await fetch("/api/torrents/control", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ id, action, deleteLocalData: del }})
  }});
  if (r.ok) showToast(action === "remove" ? (IS_HU ? "Torrent törölve" : "Torrent removed") : (IS_HU ? "Művelet végrehajtva" : "Action completed"));
  setTimeout(loadTorrents, 400);
}}

document.getElementById("add-magnet-btn")?.addEventListener("click", async () => {{
  const m = document.getElementById("magnet-in").value.trim();
  if (!m) return;
  showToast(IS_HU ? "Torrent hozzáadása..." : "Adding torrent...");
  const r = await fetch("/api/torrents/magnet", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify({{ magnet: m }})
  }});
  if (r.ok) {{
    const res = await r.json().catch(() => ({{}}));
    document.getElementById("magnet-in").value = "";
    showToast(res.pausedForGame
      ? (IS_HU ? "Torrent sorba állítva (szüneteltetve a játék végéig)!" : "Torrent queued (paused until game exits)!")
      : (IS_HU ? "Magnet torrent hozzáadva!" : "Magnet torrent added!"));
    loadTorrents();
  }} else {{
    showToast(IS_HU ? "Hiba történt a hozzáadáskor." : "Failed to add magnet.");
  }}
}});

async function uploadTorrentFile(file) {{
  if (!file) return;
  showToast(IS_HU ? ".torrent feltöltése..." : "Uploading .torrent...");
  const buf = await file.arrayBuffer();
  const r = await fetch("/api/torrents/file", {{
    method: "POST",
    headers: {{ "Content-Type": "application/octet-stream", "X-Filename": file.name }},
    body: buf
  }});
  if (r.ok) {{
    const res = await r.json().catch(() => ({{}}));
    const fi = document.getElementById("file-in");
    if (fi) fi.value = "";
    showToast(res.pausedForGame
      ? (IS_HU ? ".torrent sorba állítva (szüneteltetve a játék végéig)!" : ".torrent queued (paused until game exits)!")
      : (IS_HU ? ".torrent hozzáadva a PrimeTorrenthez!" : ".torrent added to PrimeTorrent!"));
    loadTorrents();
  }} else {{
    showToast(IS_HU ? "Feltöltési hiba." : "Upload failed.");
  }}
}}

document.getElementById("add-file-btn")?.addEventListener("click", () => {{
  const fi = document.getElementById("file-in");
  if (fi && fi.files && fi.files[0]) uploadTorrentFile(fi.files[0]);
}});
const dz = document.getElementById("torrent-dropzone");
dz?.addEventListener("dragover", e => {{ e.preventDefault(); dz.classList.add("drag"); }});
dz?.addEventListener("dragleave", () => dz.classList.remove("drag"));
dz?.addEventListener("drop", e => {{
  e.preventDefault();
  dz.classList.remove("drag");
  if (e.dataTransfer?.files?.[0]) uploadTorrentFile(e.dataTransfer.files[0]);
}});

// --- MEDIA GALLERY (LOCAL + SAVE VAULT) ---
async function loadMedia() {{
  if (!ALLOW_M) return;
  const grid = document.getElementById("m-grid");
  if (grid && !mediaItems.length) {{
    grid.innerHTML = `<div class="card muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Betöltés (helyi + Save Vault)..." : "Loading (local + Save Vault)..."}}</div>`;
  }}
  try {{
    const r = await fetch("/api/media");
    if (r.status === 401) {{ location.reload(); return; }}
    mediaItems = await r.json();
    const sel = document.getElementById("game-filter");
    if (sel) {{
      const games = [...new Set(mediaItems.map(m => m.gameTitle || "PrimeStation"))].sort();
      const prev = gameFilter;
      sel.innerHTML = `<option value="all">${{IS_HU ? "Összes játék" : "All Games"}} (${{mediaItems.length}})</option>` +
        games.map(g => `<option value="${{esc(g)}}">${{esc(g)}}</option>`).join("");
      sel.value = games.includes(prev) ? prev : "all";
      gameFilter = sel.value;
    }}
    renderMedia();
  }} catch {{}}
}}

document.getElementById("game-filter")?.addEventListener("change", e => {{
  gameFilter = e.target.value;
  renderMedia();
}});

function renderMedia() {{
  const grid = document.getElementById("m-grid");
  const filtered = mediaItems.filter(m => {{
    if (mediaFilter === "screenshot" && m.kind !== "screenshot") return false;
    if (mediaFilter === "video" && m.kind !== "video") return false;
    if (mediaFilter === "local" && !m.hasLocal) return false;
    if (mediaFilter === "vault" && !m.hasVault) return false;
    if (gameFilter !== "all" && (m.gameTitle || "PrimeStation") !== gameFilter) return false;
    return true;
  }});
  window.__filteredMedia = filtered;
  if (!filtered.length) {{
    grid.innerHTML = `<div class="card muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Nincs megjeleníthető kép vagy videó." : "No screenshots or clips yet."}}</div>`;
    return;
  }}
  grid.innerHTML = filtered.map((m, idx) => {{
    const isVid = m.kind === "video";
    const idEnc = encodeURIComponent(m.id);
    const badges = [];
    if (m.hasVault) badges.push(`<span class="badge-vault">☁ Vault</span>`);
    if (m.pendingUpload) badges.push(`<span class="badge-wait">⏳ ${{IS_HU ? "Feltöltésre vár" : "Pending"}}</span>`);
    else if (m.hasLocal) badges.push(`<span class="badge-local">💾 ${{IS_HU ? "Helyi" : "Local"}}</span>`);
    return `<div class="m-card">
      <div class="m-thumb" onclick="openPreviewIdx(${{idx}})">
        <img src="/api/media/${{idEnc}}/thumb" onerror="this.style.display='none'" loading="lazy" />
        <span class="badge">${{isVid ? "▶ " + (m.durationSecs || 30) + "s" : "📷 IMG"}}</span>
        <div class="badge-right">${{badges.join("")}}</div>
      </div>
      <div class="m-meta">
        <div style="min-width:0;flex:1;">
          <div class="t">${{esc(m.gameTitle || "PrimeStation")}}</div>
          <small>${{fmtSize(m.sizeBytes)}} • ${{new Date(m.createdAt).toLocaleString()}}</small>
        </div>
        <div class="row" style="gap:6px;flex-wrap:nowrap;">
          <a class="btn sky" style="padding:6px 10px;font-size:.76rem;" href="/api/media/${{idEnc}}/file?download=1" download title="${{IS_HU ? "Letöltés" : "Download"}}">↓</a>
          <button class="btn danger" style="padding:6px 10px;font-size:.76rem;" onclick="askDeleteMedia(${{idx}})" title="${{IS_HU ? "Törlés" : "Delete"}}">🗑</button>
        </div>
      </div>
    </div>`;
  }}).join("");
}}

function askDeleteMedia(idx, closePreviewAfter = false) {{
  const m = (window.__filteredMedia || [])[idx];
  if (!m) return;
  openConfirm({{
    title: IS_HU ? "Média végleges törlése" : "Delete Media Permanently",
    desc: `${{m.gameTitle || "PrimeStation"}} — ${{m.fileName}}${{m.hasVault ? (IS_HU ? " (helyben és a Save Vault-ból is törlődik)" : " (deletes locally and from Save Vault)") : ""}}`,
    showCheck: false,
    onConfirm: async () => {{
      const r = await fetch(`/api/media/${{encodeURIComponent(m.id)}}/delete`, {{ method: "POST" }});
      if (r.ok) {{
        showToast(IS_HU ? "Média sikeresen törölve!" : "Media deleted!");
        if (closePreviewAfter) closePreview();
        await loadMedia();
      }} else {{
        showToast(IS_HU ? "Törlés sikertelen." : "Delete failed.");
      }}
    }}
  }});
}}

let activeVideoEl = null;
const SPEEDS = [0.5, 1, 1.5, 2];
let speedIdx = 1;

function bindVideoControls(vid) {{
  activeVideoEl = vid;
  speedIdx = 1;
  const bar = document.getElementById("v-controls");
  const playBtn = document.getElementById("v-play");
  const seek = document.getElementById("v-seek");
  const timeEl = document.getElementById("v-time");
  const muteBtn = document.getElementById("v-mute");
  const volIn = document.getElementById("v-vol");
  const speedBtn = document.getElementById("v-speed");
  bar.classList.remove("hidden");
  speedBtn.textContent = "1×";

  const sync = () => {{
    if (!vid) return;
    playBtn.textContent = vid.paused ? "▶" : "❚❚";
    const dur = vid.duration || 0;
    const cur = vid.currentTime || 0;
    if (dur > 0) seek.value = String(Math.round((cur / dur) * 1000));
    timeEl.textContent = `${{fmtTime(cur)}} / ${{fmtTime(dur)}}`;
    muteBtn.textContent = vid.muted || vid.volume === 0 ? "🔇" : "🔊";
  }};
  vid.addEventListener("timeupdate", sync);
  vid.addEventListener("loadedmetadata", sync);
  vid.addEventListener("play", sync);
  vid.addEventListener("pause", sync);
  vid.addEventListener("click", () => (vid.paused ? vid.play() : vid.pause()));
  playBtn.onclick = () => (vid.paused ? vid.play() : vid.pause());
  document.getElementById("v-back5").onclick = () => {{ vid.currentTime = Math.max(0, vid.currentTime - 5); }};
  document.getElementById("v-fwd5").onclick = () => {{ vid.currentTime = Math.min(vid.duration || 9999, vid.currentTime + 5); }};
  seek.oninput = () => {{ if (vid.duration) vid.currentTime = (Number(seek.value) / 1000) * vid.duration; }};
  muteBtn.onclick = () => {{ vid.muted = !vid.muted; sync(); }};
  volIn.oninput = () => {{ vid.volume = Number(volIn.value); vid.muted = vid.volume === 0; sync(); }};
  speedBtn.onclick = () => {{
    speedIdx = (speedIdx + 1) % SPEEDS.length;
    vid.playbackRate = SPEEDS[speedIdx];
    speedBtn.textContent = SPEEDS[speedIdx] + "×";
  }};
  document.getElementById("v-fs").onclick = () => {{
    const st = document.getElementById("viewer-stage");
    if (document.fullscreenElement) document.exitFullscreen();
    else st.requestFullscreen?.();
  }};
  sync();
}}

function openPreviewIdx(idx) {{
  const list = window.__filteredMedia || [];
  if (!list.length) return;
  activePreviewIdx = ((idx % list.length) + list.length) % list.length;
  const m = list[activePreviewIdx];
  const idEnc = encodeURIComponent(m.id);
  const modal = document.getElementById("preview-modal");
  const body = document.getElementById("preview-body");
  const title = document.getElementById("preview-title");
  const sub = document.getElementById("preview-sub");
  const dl = document.getElementById("preview-dl");
  const zoomBtn = document.getElementById("preview-zoom-btn");
  const vBar = document.getElementById("v-controls");
  activeVideoEl = null;

  title.textContent = `${{m.gameTitle || "PrimeStation"}} (${{activePreviewIdx + 1}} / ${{list.length}})`;
  sub.textContent = `${{m.fileName}}${{m.sizeBytes ? " • " + fmtSize(m.sizeBytes) : ""}}${{m.hasVault ? " • Save Vault" : ""}}${{m.hasLocal ? (IS_HU ? " • Helyi" : " • Local") : ""}}`;
  dl.href = `/api/media/${{idEnc}}/file?download=1`;
  dl.download = m.fileName;
  document.getElementById("preview-del-btn").onclick = () => askDeleteMedia(activePreviewIdx, true);

  if (m.kind === "video") {{
    zoomBtn.classList.add("hidden");
    body.innerHTML = `<video id="active-player" src="/api/media/${{idEnc}}/file" autoplay playsinline></video>`;
    const vid = document.getElementById("active-player");
    if (vid) bindVideoControls(vid);
  }} else {{
    vBar.classList.add("hidden");
    zoomBtn.classList.remove("hidden");
    body.innerHTML = `<img id="active-photo" src="/api/media/${{idEnc}}/file" alt="" />`;
    const img = document.getElementById("active-photo");
    const toggleZoom = () => img?.classList.toggle("zoomed");
    img?.addEventListener("click", toggleZoom);
    zoomBtn.onclick = toggleZoom;
  }}
  modal.classList.add("open");
}}

function closePreview() {{
  activeVideoEl = null;
  activePreviewIdx = -1;
  document.getElementById("preview-body").innerHTML = "";
  document.getElementById("v-controls").classList.add("hidden");
  document.getElementById("preview-modal").classList.remove("open");
}}
document.getElementById("preview-close")?.addEventListener("click", closePreview);
document.getElementById("preview-prev")?.addEventListener("click", () => openPreviewIdx(activePreviewIdx - 1));
document.getElementById("preview-next")?.addEventListener("click", () => openPreviewIdx(activePreviewIdx + 1));

document.addEventListener("keydown", e => {{
  if (document.getElementById("confirm-modal").classList.contains("open")) {{
    if (e.key === "Escape") document.getElementById("confirm-cancel").click();
    return;
  }}
  if (document.getElementById("game-modal").classList.contains("open")) {{
    if (e.key === "Escape") document.getElementById("game-modal").classList.remove("open");
    return;
  }}
  if (!document.getElementById("preview-modal").classList.contains("open")) return;
  if (e.key === "Escape") closePreview();
  else if (e.key === "ArrowLeft") openPreviewIdx(activePreviewIdx - 1);
  else if (e.key === "ArrowRight") openPreviewIdx(activePreviewIdx + 1);
  else if (e.key === " " && activeVideoEl) {{
    e.preventDefault();
    activeVideoEl.paused ? activeVideoEl.play() : activeVideoEl.pause();
  }}
}});

document.querySelectorAll("[data-mf]").forEach(btn => {{
  btn.addEventListener("click", () => {{
    mediaFilter = btn.getAttribute("data-mf");
    document.querySelectorAll("[data-mf]").forEach(b => b.classList.toggle("active", b === btn));
    renderMedia();
  }});
}});
document.getElementById("refresh-media-btn")?.addEventListener("click", loadMedia);

if (!document.getElementById("app-view").classList.contains("hidden")) {{
  loadDiagnostics(true);
  requestAnimationFrame(rtAnimLoop);
  setInterval(() => {{
    if (activeTab === "diag") loadDiagnostics(false);
  }}, 1000);
  setInterval(() => {{
    if (activeTab === "torrents" && ALLOW_T) loadTorrents();
  }}, 4000);
  setInterval(() => {{
    if (activeTab !== "diag") loadDiagnostics(false);
  }}, 6000);
}}
</script>
</body>
</html>"##,
        lang = if is_hu { "hu" } else { "en" },
        default_user = default_user,
        login_cls = if authed { "hidden" } else { "" },
        app_cls = if authed { "" } else { "hidden" },
        login_sub = if is_hu {
            "Jelentkezz be a diagnosztika, játékkönyvtár, PrimeTorrent és a Médiatár távoli eléréséhez."
        } else {
            "Sign in to access live diagnostics, game library, PrimeTorrent & your Media Gallery remotely."
        },
        user_ph = if is_hu { "Felhasználónév" } else { "Username" },
        pass_ph = if is_hu { "Jelszó" } else { "Password" },
        login_btn = if is_hu { "Bejelentkezés" } else { "Sign In" },
        tab_diag_lbl = if is_hu { "Állapot" } else { "Diagnostics" },
        tab_lib_lbl = if is_hu { "Könyvtár" } else { "Library" },
        rt_title = if is_hu { "Valós idejű telemetria grafikonok" } else { "Real-Time Telemetry Line Charts" },
        rt_temps = if is_hu { "Hőmérséklet (°C)" } else { "Temperatures (°C)" },
        rt_usage = if is_hu { "CPU / GPU / RAM / VRAM (%)" } else { "CPU / GPU / RAM / VRAM (%)" },
        rt_clocks = if is_hu { "Frekvenciák (MHz)" } else { "Frequencies (MHz)" },
        rt_fps = if is_hu { "Élő FPS & Frametime" } else { "Live FPS & Frametime" },
        tab_torrents = if allow_torrents {
            r#"<button class="btn" id="tab-torrents">⬇ PrimeTorrent</button>"#.to_string()
        } else {
            String::new()
        },
        tab_media = if allow_media {
            format!(
                r#"<button class="btn" id="tab-media">🎬 {}</button>"#,
                if is_hu { "Médiatár" } else { "Media" }
            )
        } else {
            String::new()
        },
        logout_btn = if auth_required {
            format!(
                r#"<button class="btn danger" id="logout-btn">{}</button>"#,
                if is_hu { "Kilépés" } else { "Logout" }
            )
        } else {
            String::new()
        },
        lib_search_ph = if is_hu { "Játék vagy fejlesztő keresése..." } else { "Search game or developer..." },
        sort_recent = if is_hu { "Legutóbb játszott" } else { "Recently Played" },
        sort_title = if is_hu { "Név (A–Z)" } else { "Title (A–Z)" },
        sort_play = if is_hu { "Legtöbb játékidő" } else { "Most Played" },
        sort_fps = if is_hu { "Legjobb Átlag FPS" } else { "Highest Avg FPS" },
        fav_lbl = if is_hu { "Kedvencek" } else { "Favorites" },
        add_title = if is_hu { "Új torrent hozzáadása" } else { "Add New Torrent" },
        add_magnet_lbl = if is_hu { "Magnet hozzáadása" } else { "Add Magnet" },
        add_file_lbl = if is_hu { ".torrent feltöltése" } else { "Upload .torrent" },
        f_all = if is_hu { "Összes" } else { "All" },
        f_shot = if is_hu { "Screenshotok" } else { "Screenshots" },
        f_vid = if is_hu { "Videók" } else { "Videos" },
        f_local = if is_hu { "Helyi" } else { "Local" },
        all_games_lbl = if is_hu { "Összes játék" } else { "All Games" },
        refresh_lbl = if is_hu { "Frissítés" } else { "Refresh" },
        dl_lbl = if is_hu { "Letöltés" } else { "Download" },
        del_lbl = if is_hu { "Törlés" } else { "Delete" },
        cancel_lbl = if is_hu { "Mégse" } else { "Cancel" },
        close_lbl = if is_hu { "Bezárás" } else { "Close" },
        is_hu_js = if is_hu { "true" } else { "false" },
        allow_t_js = if allow_torrents { "true" } else { "false" },
        allow_m_js = if allow_media { "true" } else { "false" },
    )
}
