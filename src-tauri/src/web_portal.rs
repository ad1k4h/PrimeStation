//! Embedded LAN Web Companion Portal (`web_portal.rs`) — Pure-Rust Async HTTP/1.1 Server!
//!
//! Lets users remotely manage **PrimeTorrent** (paste magnet links, upload `.torrent` files,
//! pause/resume/remove torrents, monitor live speeds) AND browse/stream/download **Screenshots
//! & Instant Replay clips** from any phone, tablet, or browser on the local network — protected
//! by optional username + password authentication (sleek login UI + HTTP Basic Auth), running on
//! any user-configured TCP port!

use crate::models::{CapturedMediaItem, WebPortalSettings};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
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

struct RunningServer {
    port: u16,
    shutdown_tx: watch::Sender<bool>,
}

pub struct WebPortalManager {
    server: Mutex<Option<RunningServer>>,
    last_error: Arc<Mutex<Option<String>>>,
}

impl WebPortalManager {
    pub fn new() -> Self {
        Self {
            server: Mutex::new(None),
            last_error: Arc::new(Mutex::new(None)),
        }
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
                            Ok((stream, _peer)) => {
                                let app_c = app.clone();
                                tokio::spawn(async move {
                                    let _ = handle_connection(app_c, stream).await;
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

async fn handle_connection(app: AppHandle, mut stream: TcpStream) -> std::io::Result<()> {
    let Some(req) = read_http_request(&mut stream).await else {
        return Ok(());
    };

    let Some(state) = app.try_state::<crate::AppState>() else {
        return write_response(&mut stream, "503 Service Unavailable", "text/plain", &[], b"Starting").await;
    };

    let (portal_cfg, tx_cfg, vault_cfg, lang, profile_id) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.web_portal.clone(),
                s.transmission.clone(),
                s.save_vault.clone(),
                s.language.clone(),
                s.active_profile_id.clone(),
            )
        })
        .unwrap_or_default();

    // Public endpoints: login & logout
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
        if expected_pass.is_empty()
            || (body.username.trim() == expected_user && body.password == expected_pass)
        {
            let token = compute_auth_token(expected_user, expected_pass);
            let cookie = format!("ps_web_auth={}; Path=/; HttpOnly; SameSite=Lax", token);
            return write_response(
                &mut stream,
                "200 OK",
                "application/json",
                &[("Set-Cookie", cookie)],
                br#"{"ok":true}"#,
            )
            .await;
        }
        return write_json(
            &mut stream,
            "401 Unauthorized",
            serde_json::json!({ "ok": false, "error": "Invalid credentials" }),
        )
        .await;
    }

    if req.method == "POST" && req.path == "/api/logout" {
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
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::to_value(tx_state).unwrap_or_default(),
        )
        .await;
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
        return match state
            .transmission
            .add_magnet(&tx_cfg, body.magnet.trim(), body.download_dir)
            .await
        {
            Ok(()) => write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await,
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
            Ok(()) => write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await,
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
        return match state
            .transmission
            .control_torrent(&tx_cfg, body.id, &body.action, del)
            .await
        {
            Ok(()) => write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await,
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
        let items: Vec<CapturedMediaItem> = state
            .captured_media
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default();
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::to_value(items).unwrap_or_default(),
        )
        .await;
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
  :root {{ --bg:#050814; --card:rgba(15,23,42,.84); --border:rgba(255,255,255,.12); --sky:#38bdf8; --emerald:#34d399; --amber:#fbbf24; --rose:#fb7185; --text:#f8fafc; --muted:#94a3b8; }}
  * {{ box-sizing:border-box; }}
  body {{ margin:0; font-family:Inter,system-ui,-apple-system,sans-serif; background:radial-gradient(circle at 20% 0%,#0f224a,#050814 58%); color:var(--text); min-height:100vh; }}
  .wrap {{ max-width:1160px; margin:0 auto; padding:20px 16px 72px; }}
  header {{ display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; margin-bottom:20px; padding-bottom:14px; border-bottom:1px solid rgba(255,255,255,.08); }}
  .brand {{ display:flex; align-items:center; gap:10px; font-weight:800; font-size:1.18rem; letter-spacing:.02em; }}
  .dot {{ width:11px; height:11px; border-radius:999px; background:var(--emerald); box-shadow:0 0 12px var(--emerald); }}
  .tabs {{ display:flex; gap:8px; flex-wrap:wrap; }}
  .btn {{ border:1px solid var(--border); background:rgba(255,255,255,.08); color:var(--text); border-radius:999px; padding:9px 16px; font-weight:700; font-size:.84rem; cursor:pointer; transition:.18s; text-decoration:none; display:inline-flex; align-items:center; gap:6px; }}
  .btn:hover {{ background:rgba(255,255,255,.18); }}
  .btn:active {{ transform:scale(.97); }}
  .btn.active,.btn.primary {{ background:#fff; color:#020617; border-color:#fff; }}
  .btn.sky {{ background:var(--sky); color:#020617; border-color:var(--sky); }}
  .btn.danger {{ background:rgba(251,113,133,.18); color:#fecdd3; border-color:rgba(251,113,133,.35); }}
  .card {{ background:var(--card); border:1px solid var(--border); border-radius:22px; padding:18px; backdrop-filter:blur(16px); margin-bottom:16px; box-shadow:0 18px 40px -18px rgba(0,0,0,.7); }}
  input[type=text],input[type=password],select {{ width:100%; background:rgba(0,0,0,.42); border:1px solid var(--border); color:#fff; border-radius:14px; padding:11px 14px; font-size:.9rem; outline:none; transition:.18s; }}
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
  .m-meta {{ padding:10px 12px; display:flex; align-items:center; justify-content:space-between; gap:8px; }}
  .m-meta .t {{ font-size:.83rem; font-weight:700; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .m-meta small {{ color:var(--muted); font-size:.71rem; display:block; margin-top:2px; }}
  .login-box {{ max-width:390px; margin:12vh auto; }}
  .modal {{ position:fixed; inset:0; background:rgba(3,6,14,.95); backdrop-filter:blur(18px); display:none; align-items:center; justify-content:center; z-index:99; padding:18px; flex-direction:column; gap:12px; }}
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
  .confirm-card {{ width:min(430px,94vw); background:rgba(15,23,42,.96); border:1px solid rgba(255,255,255,.16); border-radius:22px; padding:22px; display:flex; flex-direction:column; gap:14px; box-shadow:0 24px 60px rgba(0,0,0,.8); }}
  .chk-row {{ display:flex; align-items:center; gap:10px; padding:11px 14px; border-radius:14px; background:rgba(255,255,255,.06); border:1px solid rgba(255,255,255,.12); cursor:pointer; font-size:.86rem; font-weight:600; }}
  .chk-row input {{ width:18px; height:18px; accent-color:#fb7185; cursor:pointer; }}
  .badge-vault {{ position:absolute; top:8px; right:8px; background:rgba(14,165,233,.9); color:#fff; padding:3px 8px; border-radius:999px; font-size:.66rem; font-weight:800; }}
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
      <div class="brand"><span class="dot"></span><span>PrimeStation Web Portal</span></div>
      <div class="tabs">
        {tab_torrents}
        {tab_media}
        {logout_btn}
      </div>
    </header>

    <section id="sec-torrents" class="{sec_t_cls}">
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

    <section id="sec-media" class="{sec_m_cls}">
      <div class="row" style="margin-bottom:14px;">
        <button class="btn active" data-mf="all">{f_all}</button>
        <button class="btn" data-mf="screenshot">{f_shot}</button>
        <button class="btn" data-mf="video">{f_vid}</button>
        <select id="game-filter" style="width:auto;min-width:170px;padding:8px 12px;border-radius:999px;">
          <option value="all">{all_games_lbl}</option>
        </select>
        <button class="btn" id="refresh-media-btn" style="margin-left:auto;">↻ {refresh_lbl}</button>
      </div>
      <div class="grid" id="m-grid"></div>
    </section>
  </div>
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
  toastTimer = setTimeout(() => el.classList.remove("show"), 3200);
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
  const u = ["B","KB","MB","GB"];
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
  if (r.ok) {{
    location.reload();
  }} else {{
    document.getElementById("login-err").textContent = IS_HU ? "Hibás felhasználónév vagy jelszó." : "Invalid username or password.";
  }}
}});

document.getElementById("logout-btn")?.addEventListener("click", async () => {{
  await fetch("/api/logout", {{ method: "POST" }});
  location.reload();
}});

function switchTab(name) {{
  document.getElementById("sec-torrents")?.classList.toggle("hidden", name !== "torrents");
  document.getElementById("sec-media")?.classList.toggle("hidden", name !== "media");
  document.getElementById("tab-torrents")?.classList.toggle("active", name === "torrents");
  document.getElementById("tab-media")?.classList.toggle("active", name === "media");
  if (name === "media") loadMedia();
  if (name === "torrents") loadTorrents();
}}
document.getElementById("tab-torrents")?.addEventListener("click", () => switchTab("torrents"));
document.getElementById("tab-media")?.addEventListener("click", () => switchTab("media"));

async function loadTorrents() {{
  if (!ALLOW_T) return;
  try {{
    const r = await fetch("/api/torrents");
    if (r.status === 401) {{ location.reload(); return; }}
    const d = await r.json();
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
    document.getElementById("magnet-in").value = "";
    showToast(IS_HU ? "Magnet torrent hozzáadva!" : "Magnet torrent added!");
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
    const fi = document.getElementById("file-in");
    if (fi) fi.value = "";
    showToast(IS_HU ? ".torrent hozzáadva a PrimeTorrenthez!" : ".torrent added to PrimeTorrent!");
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
  const filtered = mediaItems.filter(m =>
    (mediaFilter === "all" || m.kind === mediaFilter) &&
    (gameFilter === "all" || (m.gameTitle || "PrimeStation") === gameFilter)
  );
  window.__filteredMedia = filtered;
  if (!filtered.length) {{
    grid.innerHTML = `<div class="card muted" style="grid-column:1/-1;text-align:center;">${{IS_HU ? "Nincs megjeleníthető kép vagy videó." : "No screenshots or clips yet."}}</div>`;
    return;
  }}
  grid.innerHTML = filtered.map((m, idx) => {{
    const isVid = m.kind === "video";
    const idEnc = encodeURIComponent(m.id);
    const isVault = Boolean(m.remoteRef);
    return `<div class="m-card">
      <div class="m-thumb" onclick="openPreviewIdx(${{idx}})">
        <img src="/api/media/${{idEnc}}/thumb" onerror="this.style.display='none'" loading="lazy" />
        <span class="badge">${{isVid ? "▶ " + (m.durationSecs || 30) + "s" : "📷 IMG"}}</span>
        ${{isVault ? `<span class="badge-vault">☁ Vault</span>` : ""}}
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
    desc: `${{m.gameTitle || "PrimeStation"}} — ${{m.fileName}}${{m.remoteRef ? (IS_HU ? " (helyben és a Save Vault-ból is törlődik)" : " (deletes locally and from Save Vault)") : ""}}`,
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
  sub.textContent = `${{m.fileName}}${{m.sizeBytes ? " • " + fmtSize(m.sizeBytes) : ""}}${{m.remoteRef ? " • Save Vault" : ""}}`;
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
  if (ALLOW_T) {{ loadTorrents(); setInterval(loadTorrents, 4000); }}
  if (ALLOW_M && !ALLOW_T) loadMedia();
}}
</script>
</body>
</html>"##,
        lang = if is_hu { "hu" } else { "en" },
        default_user = default_user,
        login_cls = if authed { "hidden" } else { "" },
        app_cls = if authed { "" } else { "hidden" },
        login_sub = if is_hu {
            "Jelentkezz be a PrimeTorrent és a Médiatár távoli eléréséhez."
        } else {
            "Sign in to access PrimeTorrent & your Media Gallery remotely."
        },
        user_ph = if is_hu { "Felhasználónév" } else { "Username" },
        pass_ph = if is_hu { "Jelszó" } else { "Password" },
        login_btn = if is_hu { "Bejelentkezés" } else { "Sign In" },
        tab_torrents = if allow_torrents {
            r#"<button class="btn active" id="tab-torrents">PrimeTorrent</button>"#.to_string()
        } else {
            String::new()
        },
        tab_media = if allow_media {
            format!(
                r#"<button class="btn {}" id="tab-media">{}</button>"#,
                if !allow_torrents { "active" } else { "" },
                if is_hu { "Médiatár" } else { "Media Gallery" }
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
        sec_t_cls = if allow_torrents { "" } else { "hidden" },
        sec_m_cls = if !allow_torrents && allow_media { "" } else { "hidden" },
        add_title = if is_hu { "Új torrent hozzáadása" } else { "Add New Torrent" },
        add_magnet_lbl = if is_hu { "Magnet hozzáadása" } else { "Add Magnet" },
        add_file_lbl = if is_hu { ".torrent feltöltése" } else { "Upload .torrent" },
        f_all = if is_hu { "Összes" } else { "All" },
        f_shot = if is_hu { "Screenshotok" } else { "Screenshots" },
        f_vid = if is_hu { "Videók" } else { "Videos" },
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
