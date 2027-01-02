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
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::net::{SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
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
    seen_ips: Arc<Mutex<HashMap<String, Instant>>>,
}

impl WebPortalManager {
    pub fn new() -> Self {
        Self {
            server: Mutex::new(None),
            last_error: Arc::new(Mutex::new(None)),
            activity: Arc::new(Mutex::new(VecDeque::with_capacity(32))),
            seen_ips: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Returns `true` when `ip` connects for the first time (or returns after >3 min idle),
    /// ensuring PrimeStation ALWAYS notifies when a browser opens the Web Companion even if
    /// an earlier login cookie was already cached!
    pub fn note_client_session(&self, ip: &str) -> bool {
        if let Ok(mut map) = self.seen_ips.lock() {
            let now = Instant::now();
            let is_fresh = match map.get(ip) {
                Some(prev) => now.duration_since(*prev) > Duration::from_secs(180),
                None => true,
            };
            map.insert(ip.to_string(), now);
            return is_fresh;
        }
        false
    }

    pub fn clear_client_session(&self, ip: &str) {
        if let Ok(mut map) = self.seen_ips.lock() {
            map.remove(ip);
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
        // Also allow inbound UDP for zero-delay LAN WebRTC RTP video & DataChannel input!
        if let Ok(exe) = std::env::current_exe() {
            let exe_s = exe.to_string_lossy().to_string();
            let _ = std::process::Command::new("netsh")
                .args([
                    "advfirewall",
                    "firewall",
                    "delete",
                    "rule",
                    "name=PrimeStation WebRTC UDP",
                ])
                .creation_flags(0x0800_0000)
                .status();
            let _ = std::process::Command::new("netsh")
                .args([
                    "advfirewall",
                    "firewall",
                    "add",
                    "rule",
                    "name=PrimeStation WebRTC UDP",
                    "dir=in",
                    "action=allow",
                    "protocol=UDP",
                    &format!("program={}", exe_s),
                ])
                .creation_flags(0x0800_0000)
                .status();
        }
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

    fn query_param(&self, key: &str) -> Option<&str> {
        self.query
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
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

fn resolve_web_lang(req: &HttpRequest, default_lang: &str) -> String {
    if let Some(q_lang) = req.query_param("lang") {
        let l = q_lang.trim().to_lowercase();
        if l == "hu" || l == "en" {
            return l;
        }
    }
    if let Some(cookie_hdr) = req.header("cookie") {
        for part in cookie_hdr.split(';') {
            if let Some((k, v)) = part.trim().split_once('=') {
                if k.trim() == "ps_web_lang" {
                    let l = v.trim().to_lowercase();
                    if l == "hu" || l == "en" {
                        return l;
                    }
                }
            }
        }
    }
    if default_lang.eq_ignore_ascii_case("hu") {
        "hu".to_string()
    } else {
        "en".to_string()
    }
}

fn is_authorized(req: &HttpRequest, cfg: &WebPortalSettings) -> bool {
    let pass = cfg.password.trim();
    if let Some(cookie_hdr) = req.header("cookie") {
        for part in cookie_hdr.split(';') {
            if let Some((k, v)) = part.trim().split_once('=') {
                if k.trim() == "ps_web_logged_out" && v.trim() == "1" {
                    return false;
                }
            }
        }
    }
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
    // Eliminate TCP Nagle 40-200ms buffering delay for instant live stream & remote input!
    let _ = stream.set_nodelay(true);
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
            let pfolder = crate::save_vault::profile_folder_name(&s, &s.active_profile_id);
            (
                s.web_portal.clone(),
                s.transmission.clone(),
                s.save_vault.clone(),
                s.performance.clone(),
                s.language.clone(),
                pfolder,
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
            let clear_lo = "ps_web_logged_out=; Path=/; Max-Age=0".to_string();
            let sub = format!("{} • {}", attempted_user, client_ip);
            state.web_portal.note_client_session(&client_ip);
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
                &[("Set-Cookie", cookie), ("Set-Cookie", clear_lo)],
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
        state.web_portal.clear_client_session(&client_ip);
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
            &[
                ("Set-Cookie", "ps_web_auth=; Path=/; Max-Age=0".to_string()),
                ("Set-Cookie", "ps_web_logged_out=1; Path=/; HttpOnly; SameSite=Lax".to_string()),
            ],
            br#"{"ok":true}"#,
        )
        .await;
    }

    // Public language switcher endpoint (works both on Login screen and inside Web Companion!)
    if req.method == "POST" && req.path == "/api/lang" {
        let target_lang = serde_json::from_slice::<serde_json::Value>(&req.body)
            .ok()
            .and_then(|v| v["lang"].as_str().map(|s| s.trim().to_lowercase()))
            .filter(|l| l == "hu" || l == "en")
            .unwrap_or_else(|| resolve_web_lang(&req, &lang));
        let cookie = format!(
            "ps_web_lang={}; Path=/; Max-Age=31536000; SameSite=Lax",
            target_lang
        );
        let body = serde_json::json!({ "ok": true, "lang": target_lang }).to_string();
        return write_response(
            &mut stream,
            "200 OK",
            "application/json",
            &[("Set-Cookie", cookie)],
            body.as_bytes(),
        )
        .await;
    }

    // Serve SPA HTML at `/` (renders login form cleanly if unauthenticated, full UI if authenticated!)
    if req.method == "GET" && (req.path == "/" || req.path == "/index.html") {
        let authed = is_authorized(&req, &portal_cfg);
        let web_lang = resolve_web_lang(&req, &lang);
        let html = crate::web_portal_html::build_portal_html(&portal_cfg, &web_lang, authed);
        let mut extra: Vec<(&str, String)> = Vec::new();
        if let Some(q_lang) = req.query_param("lang") {
            let l = q_lang.trim().to_lowercase();
            if l == "hu" || l == "en" {
                extra.push((
                    "Set-Cookie",
                    format!("ps_web_lang={}; Path=/; Max-Age=31536000; SameSite=Lax", l),
                ));
            }
        }
        return write_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            &extra,
            html.as_bytes(),
        )
        .await;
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
        if state.web_portal.note_client_session(&client_ip) {
            state.web_portal.push_activity(
                &client_ip,
                "info",
                if lang == "hu" { "Web Companion csatlakozva" } else { "Web Companion Connected" },
                &client_ip,
            );
            crate::notify_web_portal_event(
                &app,
                "Web Companion csatlakozva",
                "Web Companion Connected",
                &client_ip,
                &client_ip,
                "info",
                "WEB PORTAL",
            );
        }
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
        let top_processes = if fast_tick {
            None
        } else {
            tokio::task::spawn_blocking(|| {
                crate::system::get_running_processes(Some("cpu"))
                    .into_iter()
                    .take(6)
                    .collect::<Vec<_>>()
            })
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
                .take(300)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        };
        let activity = state.web_portal.recent_activity();

        let vault_health =
            crate::save_vault::get_connection_health(&vault_cfg, &state.storage.base_dir);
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
            "topProcesses": top_processes,
            "activity": activity,
            "system": sys_info,
            "controllers": controllers,
            "vault": {
                "enabled": vault_cfg.enabled,
                "backend": vault_cfg.backend,
                "state": vault_health.state,
                "target": vault_health.target,
                "online": vault_health.state == "connected" || vault_health.state == "syncing",
                "retryAttempt": vault_health.retry_attempt,
                "nextRetrySecs": vault_health.next_retry_secs,
                "lastError": vault_health.last_error,
                "lastConnectedAt": vault_health.last_connected_at,
                "lastCheckedAt": vault_health.last_checked_at,
                "activeTransferLabel": vault_health.active_transfer_label,
                "activeTransferDirection": vault_health.active_transfer_direction,
                "activeTransferPercent": vault_health.active_transfer_percent,
                "activeTransferBps": vault_health.active_transfer_bps,
                "localVaultDir": vault_health.local_vault_dir,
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
            if let Some(st) = app_c.try_state::<crate::AppState>() {
                crate::persist_critical_state_and_saves_sync(&st);
                st.capture.stop_replay_buffer();
            }
            std::thread::sleep(std::time::Duration::from_millis(700));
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

    // --- MULTI-SELECT BATCH MEDIA DELETE (Local + Save Vault) ---
    if req.path == "/api/media/delete-batch" && req.method == "POST" {
        if !portal_cfg.allow_media {
            return write_json(&mut stream, "403 Forbidden", serde_json::json!({ "error": "Disabled" })).await;
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        let ids: std::collections::HashSet<String> = v["ids"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "deleted": 0 })).await;
        }
        let removed_items: Vec<crate::models::CapturedMediaItem> = {
            let mut removed = Vec::new();
            if let Ok(mut lock) = state.captured_media.lock() {
                let mut kept = Vec::with_capacity(lock.len());
                for item in lock.drain(..) {
                    if ids.contains(&item.id) {
                        removed.push(item);
                    } else {
                        kept.push(item);
                    }
                }
                *lock = kept;
                let _ = state.storage.save_captured_media(&lock);
            }
            removed
        };
        let deleted_count = removed_items.len();
        for removed in &removed_items {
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
                let _ = crate::save_vault::delete_media_file(&vault_cfg, removed).await;
            }
        }
        if deleted_count > 0 {
            let sub_hu = format!("{} média elem törölve • {}", deleted_count, client_ip);
            let sub_en = format!("{} media item(s) deleted • {}", deleted_count, client_ip);
            state.web_portal.push_activity(
                &client_ip,
                "warning",
                if lang == "hu" { "Média csoportos törlése" } else { "Batch Media Deleted" },
                if lang == "hu" { &sub_hu } else { &sub_en },
            );
            crate::notify_web_portal_event(
                &app,
                "Média törölve távolról",
                "Media Deleted Remotely",
                &sub_hu,
                &sub_en,
                "warning",
                "WEB PORTAL",
            );
        }
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::json!({ "ok": true, "deleted": deleted_count }),
        )
        .await;
    }

    // --- GAME SAVES & SYSTEM BACKUPS API (Separate Game Saves vs Config/Safety Backups!) ---
    if req.path == "/api/saves" && req.method == "GET" {
        if !portal_cfg.allow_media {
            return write_json(&mut stream, "403 Forbidden", serde_json::json!({ "error": "Disabled" })).await;
        }
        let games = state.games.lock().map(|g| g.clone()).unwrap_or_default();
        let records = state.vault_records.lock().map(|r| r.clone()).unwrap_or_default();
        let base_dir = state.storage.base_dir.clone();
        let all_saves =
            crate::save_vault::list_saved_game_backups(&base_dir, &vault_cfg, &games, &profile_id)
                .await;
        let system_backups =
            crate::save_vault::list_system_backups(&base_dir, &vault_cfg, &profile_id, &records)
                .await;
        let (safety_backups, game_saves): (Vec<_>, Vec<_>) = all_saves
            .into_iter()
            .partition(|e| e.storage_kind == "safety");
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::json!({
                "profileId": profile_id,
                "saveSyncEnabled": vault_cfg.game_save_sync_enabled,
                "vaultEnabled": vault_cfg.enabled,
                "vaultBackend": vault_cfg.backend,
                "gameSaves": game_saves,
                "systemBackups": system_backups,
                "safetyBackups": safety_backups,
            }),
        )
        .await;
    }

    if req.path == "/api/saves/backup-config" && req.method == "POST" {
        if !portal_cfg.allow_media {
            return write_json(&mut stream, "403 Forbidden", serde_json::json!({ "error": "Disabled" })).await;
        }
        let base_dir = state.storage.base_dir.clone();
        match crate::save_vault::backup_primestation_bundle(
            Some(&app),
            &vault_cfg,
            &base_dir,
            &profile_id,
        )
        .await
        {
            Ok(rec) => {
                if let Ok(mut lock) = state.vault_records.lock() {
                    lock.insert(0, rec.clone());
                    lock.truncate(80);
                    let _ = state.storage.save_vault_records(&lock);
                }
                let sub = format!("{} ({}) • {}", profile_id, rec.backend, client_ip);
                state.web_portal.push_activity(
                    &client_ip,
                    "success",
                    if lang == "hu" { "PrimeStation Backup készült" } else { "PrimeStation Backup Created" },
                    &sub,
                );
                crate::notify_web_portal_event(
                    &app,
                    "Rendszer Backup elkészült",
                    "System Backup Completed",
                    &sub,
                    &sub,
                    "success",
                    "SAVE VAULT",
                );
                return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "record": rec })).await;
            }
            Err(e) => {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": e })).await;
            }
        }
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
                // Works for BOTH screenshots AND videos (local OR Save Vault/NAS)!
                // Automatically extracts & caches JPEG video frames via FFmpeg when missing.
                if let Some(thumb_path) = crate::save_vault::ensure_media_thumbnail(
                    &state.storage.base_dir,
                    &vault_cfg,
                    &item,
                )
                .await
                {
                    let tp_str = thumb_path.to_string_lossy().to_string();
                    if item.thumb_path.as_deref() != Some(tp_str.as_str()) {
                        if let Ok(mut lock) = state.captured_media.lock() {
                            if let Some(slot) = lock.iter_mut().find(|m| m.id == item.id) {
                                slot.thumb_path = Some(tp_str);
                            }
                            let _ = state.storage.save_captured_media(&lock);
                        }
                    }
                    return stream_file_with_range(&mut stream, &thumb_path, None, None).await;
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

    // Manual Save Vault reconnect / health check trigger from Web Companion
    if req.path == "/api/vault/reconnect" && req.method == "POST" {
        if !vault_cfg.enabled {
            return write_json(
                &mut stream,
                "200 OK",
                serde_json::json!({ "ok": false, "state": "disabled" }),
            )
            .await;
        }
        let is_hu = lang == "hu";
        match crate::save_vault::test_connection(&vault_cfg, is_hu).await {
            Ok(msg) => {
                crate::save_vault::record_vault_health_connected(Some(&app), &vault_cfg);
                let h = crate::save_vault::get_connection_health(&vault_cfg, &state.storage.base_dir);
                return write_json(
                    &mut stream,
                    "200 OK",
                    serde_json::json!({ "ok": true, "message": msg, "health": h }),
                )
                .await;
            }
            Err(err) => {
                crate::save_vault::record_vault_health_reconnecting(Some(&app), &vault_cfg, &err, 1, 15);
                let h = crate::save_vault::get_connection_health(&vault_cfg, &state.storage.base_dir);
                return write_json(
                    &mut stream,
                    "200 OK",
                    serde_json::json!({ "ok": false, "error": err, "health": h }),
                )
                .await;
            }
        }
    }

    // Fast zero-lock RTT ping endpoint for Web Companion live stream & connection monitor
    if req.path == "/api/ping" && req.method == "GET" {
        return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await;
    }

    // Ultra-lightweight (<0.05ms, zero syscalls) live game FPS probe used during Live Stream
    // to warn when the game's FPS falls below the requested stream target FPS!
    if req.path == "/api/stream/fps" && req.method == "GET" {
        let running = state.launcher.get_running();
        let fps = state.diagnostic_hud.get_fps_snapshot();
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::json!({
                "running": running.is_some(),
                "title": running.as_ref().map(|r| r.title.clone()),
                "fps": fps.fps,
                "avgFps": fps.avg_fps,
                "low1Fps": fps.low_1_fps,
            }),
        )
        .await;
    }

    // --- LIVE SCREEN STREAMING (Zero-Copy DXGI ddagrab + WASAPI Audio + Full Remote Input) ---
    if req.path == "/api/stream/config" && req.method == "GET" {
        let (gp_active, gp_kind) = state.live_stream.remote_gamepad_active();
        let (act_enc, act_cap, act_audio) = state.live_stream.active_info();
        let (shot_en, replay_en) = state
            .settings
            .lock()
            .map(|s| (s.capture.screenshot_enabled, s.capture.instant_replay_enabled))
            .unwrap_or((true, false));
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::json!({
                "enabled": portal_cfg.allow_live_stream,
                "streaming": state.live_stream.is_streaming(),
                "encoder": portal_cfg.stream_encoder,
                "scaler": portal_cfg.stream_scaler,
                "preset": portal_cfg.stream_preset,
                "tune": portal_cfg.stream_tune,
                "rateControl": portal_cfg.stream_rate_control,
                "keyframeSec": portal_cfg.stream_keyframe_sec,
                "cpuThreads": portal_cfg.stream_cpu_threads,
                "mode": portal_cfg.stream_mode,
                "codec": portal_cfg.stream_codec,
                "resolution": portal_cfg.stream_resolution,
                "fps": portal_cfg.stream_fps,
                "bitrateMbps": portal_cfg.stream_bitrate_mbps,
                "audioEnabled": portal_cfg.stream_audio_enabled,
                "audioBitrateKbps": portal_cfg.stream_audio_bitrate_kbps,
                "allowGamepad": portal_cfg.stream_allow_gamepad,
                "showCursor": portal_cfg.stream_show_cursor,
                "screenshotEnabled": shot_en,
                "replayEnabled": replay_en,
                "activeEncoder": act_enc,
                "activeCapture": act_cap,
                "activeAudio": act_audio,
                "remoteGamepadActive": gp_active,
                "remoteGamepadKind": gp_kind,
                "ffmpegAvailable": crate::capture::find_ffmpeg_binary().is_some(),
            }),
        )
        .await;
    }

    if req.path == "/api/stream/config" && req.method == "POST" {
        if !portal_cfg.allow_live_stream {
            return write_json(
                &mut stream,
                "403 Forbidden",
                serde_json::json!({ "error": "Live Stream disabled in PrimeStation Settings" }),
            )
            .await;
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        let updated = {
            let Ok(mut s) = state.settings.lock() else {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": "Lock error" })).await;
            };
            if let Some(e) = v["encoder"].as_str() {
                if matches!(e, "auto" | "nvenc" | "amf" | "qsv" | "cpu") {
                    s.web_portal.stream_encoder = e.to_string();
                }
            }
            if let Some(sc) = v["scaler"].as_str() {
                if matches!(sc, "auto" | "gpu" | "cpu") {
                    s.web_portal.stream_scaler = sc.to_string();
                }
            }
            if let Some(p) = v["preset"].as_str() {
                if matches!(
                    p,
                    "p1" | "p2" | "p3" | "p4" | "p5" | "p6"
                        | "ultrafast" | "superfast" | "veryfast" | "faster" | "fast" | "medium"
                        | "speed" | "balanced" | "quality"
                ) {
                    s.web_portal.stream_preset = p.to_string();
                }
            }
            if let Some(t) = v["tune"].as_str() {
                if matches!(
                    t,
                    "ll" | "ull" | "hq"
                        | "zerolatency" | "fastdecode" | "film" | "animation" | "none"
                        | "ultralowlatency" | "lowlatency" | "transcoding"
                        | "low_power" | "normal"
                ) {
                    s.web_portal.stream_tune = t.to_string();
                }
            }
            if let Some(rc) = v["rateControl"].as_str() {
                if matches!(rc, "cbr" | "vbr" | "cqp") {
                    s.web_portal.stream_rate_control = rc.to_string();
                }
            }
            if let Some(kf) = v["keyframeSec"].as_u64() {
                s.web_portal.stream_keyframe_sec = (kf as u32).clamp(1, 2);
            }
            if let Some(ct) = v["cpuThreads"].as_u64() {
                s.web_portal.stream_cpu_threads = (ct as u32).min(16);
            }
            if let Some(m) = v["mode"].as_str() {
                if matches!(m, "transcode" | "source") {
                    s.web_portal.stream_mode = m.to_string();
                }
            }
            if let Some(c) = v["codec"].as_str() {
                if matches!(c, "h264" | "h265") {
                    s.web_portal.stream_codec = c.to_string();
                }
            }
            if let Some(r) = v["resolution"].as_str() {
                if matches!(r, "720p" | "1080p" | "1440p" | "2160p" | "source") {
                    s.web_portal.stream_resolution = r.to_string();
                    // Keep Mode & Resolution automatically synchronized (selecting 1080p enables Transcode!)
                    s.web_portal.stream_mode = if r == "source" {
                        "source".to_string()
                    } else {
                        "transcode".to_string()
                    };
                }
            }
            if s.web_portal.stream_mode == "source" && s.web_portal.stream_resolution != "source" {
                s.web_portal.stream_resolution = "source".to_string();
            } else if s.web_portal.stream_mode == "transcode" && s.web_portal.stream_resolution == "source" {
                s.web_portal.stream_resolution = "1080p".to_string();
            }
            if let Some(f) = v["fps"].as_u64() {
                s.web_portal.stream_fps = (f as u32).clamp(24, 120);
            }
            if let Some(b) = v["bitrateMbps"].as_f64() {
                s.web_portal.stream_bitrate_mbps = (b as f32).clamp(2.0, 80.0);
            }
            if let Some(a) = v["audioEnabled"].as_bool() {
                s.web_portal.stream_audio_enabled = a;
            }
            if let Some(ab) = v["audioBitrateKbps"].as_u64() {
                s.web_portal.stream_audio_bitrate_kbps = (ab as u32).clamp(96, 320);
            }
            if let Some(g) = v["allowGamepad"].as_bool() {
                s.web_portal.stream_allow_gamepad = g;
            }
            if let Some(cur) = v["showCursor"].as_bool() {
                s.web_portal.stream_show_cursor = cur;
            }
            let _ = state.storage.save_settings(&s);
            s.web_portal.clone()
        };
        // Stop current encoder ONLY if already running; NEVER auto-start without viewer request!
        if state.live_stream.is_streaming() {
            state.live_stream.stop_stream();
        }
        let summary = format!(
            "{} • {} • {} {}fps • {:.0} Mbps • {}",
            updated.stream_encoder.to_uppercase(),
            updated.stream_codec.to_uppercase(),
            updated.stream_resolution,
            updated.stream_fps,
            updated.stream_bitrate_mbps,
            client_ip
        );
        state.web_portal.push_activity(
            &client_ip,
            "info",
            if lang == "hu" { "Élő közvetítés beállítva" } else { "Live Stream Configured" },
            &summary,
        );
        let (shot_en, replay_en) = state
            .settings
            .lock()
            .map(|s| (s.capture.screenshot_enabled, s.capture.instant_replay_enabled))
            .unwrap_or((true, false));
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::json!({
                "ok": true,
                "encoder": updated.stream_encoder,
                "scaler": updated.stream_scaler,
                "preset": updated.stream_preset,
                "tune": updated.stream_tune,
                "rateControl": updated.stream_rate_control,
                "keyframeSec": updated.stream_keyframe_sec,
                "cpuThreads": updated.stream_cpu_threads,
                "mode": updated.stream_mode,
                "codec": updated.stream_codec,
                "resolution": updated.stream_resolution,
                "fps": updated.stream_fps,
                "bitrateMbps": updated.stream_bitrate_mbps,
                "audioEnabled": updated.stream_audio_enabled,
                "audioBitrateKbps": updated.stream_audio_bitrate_kbps,
                "allowGamepad": updated.stream_allow_gamepad,
                "showCursor": updated.stream_show_cursor,
                "screenshotEnabled": shot_en,
                "replayEnabled": replay_en,
            }),
        )
        .await;
    }

    if req.path == "/api/stream/stop" && req.method == "POST" {
        state.live_stream.stop_stream();
        return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await;
    }

    if req.path == "/api/stream/input" && req.method == "POST" {
        if !portal_cfg.allow_live_stream || !portal_cfg.stream_allow_gamepad {
            return write_json(
                &mut stream,
                "403 Forbidden",
                serde_json::json!({ "error": "Remote input disabled" }),
            )
            .await;
        }
        let Ok(payload) = serde_json::from_slice::<crate::live_stream::RemoteInputPayload>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad input payload" })).await;
        };
        state.live_stream.apply_remote_inputs(payload);
        return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await;
    }

    if req.path == "/api/stream/gamepad" && req.method == "POST" {
        if !portal_cfg.allow_live_stream || !portal_cfg.stream_allow_gamepad {
            return write_json(
                &mut stream,
                "403 Forbidden",
                serde_json::json!({ "error": "Remote gamepad disabled" }),
            )
            .await;
        }
        let Ok(frame) = serde_json::from_slice::<crate::live_stream::RemoteGamepadFrame>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad gamepad frame" })).await;
        };
        let in_game_locked =
            state.launcher.get_running().is_some() && !state.launcher.is_overlay_active();
        state
            .live_stream
            .apply_remote_gamepad(&app, &frame, in_game_locked);
        return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true })).await;
    }

    // Independent low-latency WASAPI Loopback stereo i16le PCM audio stream (decoupled from video!)
    if req.path == "/api/stream/audio.pcm" && req.method == "GET" {
        if !portal_cfg.allow_live_stream || !portal_cfg.stream_audio_enabled {
            return write_response(
                &mut stream,
                "403 Forbidden",
                "text/plain",
                &[],
                b"Live stream audio disabled",
            )
            .await;
        }
        let session = match state.live_stream.start_audio_stream() {
            Ok(s) => s,
            Err(e) => {
                return write_response(
                    &mut stream,
                    "503 Service Unavailable",
                    "text/plain",
                    &[],
                    e.as_bytes(),
                )
                .await;
            }
        };
        let headers = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nX-Audio-Sample-Rate: {}\r\nX-Audio-Channels: {}\r\nCache-Control: no-store, no-cache\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
            session.sample_rate, session.channels
        );
        if stream.write_all(headers.as_bytes()).await.is_err() {
            session.stop_flag.store(true, std::sync::atomic::Ordering::SeqCst);
            return Ok(());
        }
        let mut rx = session.rx;
        while let Some(chunk) = rx.recv().await {
            let prefix = format!("{:x}\r\n", chunk.len());
            if stream.write_all(prefix.as_bytes()).await.is_err()
                || stream.write_all(&chunk).await.is_err()
                || stream.write_all(b"\r\n").await.is_err()
                || stream.flush().await.is_err()
            {
                break;
            }
        }
        session.stop_flag.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = stream.write_all(b"0\r\n\r\n").await;
        let _ = stream.flush().await;
        return Ok(());
    }

    // Native Zero-Delay WebRTC UDP RTP H.264 + Unordered UDP DataChannel Signaling Endpoint!
    if req.path == "/api/stream/webrtc" && req.method == "POST" {
        if !portal_cfg.allow_live_stream {
            return write_json(
                &mut stream,
                "403 Forbidden",
                serde_json::json!({ "error": "Live Stream disabled in PrimeStation Settings" }),
            )
            .await;
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
            return write_json(
                &mut stream,
                "400 Bad Request",
                serde_json::json!({ "error": "Bad WebRTC JSON offer" }),
            )
            .await;
        };
        let Some(offer_sdp) = v["sdp"].as_str() else {
            return write_json(
                &mut stream,
                "400 Bad Request",
                serde_json::json!({ "error": "Missing SDP offer" }),
            )
            .await;
        };
        let gpu_vendor = state.telemetry.snapshot().gpu_vendor;
        match state
            .live_stream
            .create_webrtc_session(
                app.clone(),
                portal_cfg.clone(),
                gpu_vendor,
                offer_sdp.to_string(),
            )
            .await
        {
            Ok((answer_sdp, encoder, capture)) => {
                let sub = format!(
                    "WebRTC UDP • {} ({}) • {} {}fps • {}",
                    encoder,
                    capture,
                    portal_cfg.stream_resolution,
                    portal_cfg.stream_fps,
                    client_ip
                );
                state.web_portal.push_activity(
                    &client_ip,
                    "success",
                    if lang == "hu" {
                        "Élő közvetítés (WebRTC UDP)"
                    } else {
                        "Live Stream Active (WebRTC UDP)"
                    },
                    &sub,
                );
                crate::notify_web_portal_event(
                    &app,
                    "Élő közvetítés aktív (WebRTC)",
                    "Live Stream Active (WebRTC)",
                    &sub,
                    &sub,
                    "info",
                    "LIVE STREAM",
                );
                return write_json(
                    &mut stream,
                    "200 OK",
                    serde_json::json!({
                        "type": "answer",
                        "sdp": answer_sdp,
                        "encoder": encoder,
                        "capture": capture,
                        "transport": "webrtc",
                    }),
                )
                .await;
            }
            Err(e) => {
                return write_json(
                    &mut stream,
                    "503 Service Unavailable",
                    serde_json::json!({ "error": e }),
                )
                .await;
            }
        }
    }

    if req.path == "/api/stream/live.mp4" && req.method == "GET" {
        if !portal_cfg.allow_live_stream {
            return write_response(
                &mut stream,
                "403 Forbidden",
                "text/plain",
                &[],
                b"Live Stream disabled in PrimeStation Settings",
            )
            .await;
        }
        let gpu_vendor = state.telemetry.snapshot().gpu_vendor;
        state
            .live_stream
            .set_stream_cursor_override(&app, portal_cfg.stream_show_cursor);
        let spawned = {
            let live_arc = Arc::clone(&state.live_stream);
            let cfg_clone = portal_cfg.clone();
            tokio::task::spawn_blocking(move || {
                live_arc.spawn_live_fmp4(&cfg_clone, gpu_vendor.as_deref())
            })
            .await
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?
        };
        let mut session = match spawned {
            Ok(s) => s,
            Err(e) => {
                return write_response(&mut stream, "503 Service Unavailable", "text/plain", &[], e.as_bytes()).await;
            }
        };
        let pid = session.child.id();
        let gen = session.generation;
        let Some(mut stdout) = session.child.stdout.take() else {
            let _ = session.child.kill();
            state.live_stream.clear_pid_if_matches(pid);
            return write_response(&mut stream, "500 Internal Server Error", "text/plain", &[], b"Stream pipe unavailable").await;
        };

        let sub = format!(
            "{} ({}) • {} {}fps • {}",
            session.encoder,
            session.capture_mode,
            portal_cfg.stream_resolution,
            portal_cfg.stream_fps,
            client_ip
        );
        state.web_portal.push_activity(
            &client_ip,
            "success",
            if lang == "hu" { "Élő közvetítés elindult" } else { "Live Stream Started" },
            &sub,
        );
        crate::notify_web_portal_event(
            &app,
            "Élő közvetítés aktív",
            "Live Stream Active",
            &sub,
            &sub,
            "info",
            "LIVE STREAM",
        );

        let headers = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nX-Stream-Encoder: {}\r\nX-Stream-Capture: {}\r\nCache-Control: no-store, no-cache\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
            session.encoder,
            session.capture_mode
        );
        if stream.write_all(headers.as_bytes()).await.is_err() {
            let _ = session.child.kill();
            state.live_stream.clear_pid_if_matches(pid);
            return Ok(());
        }

        let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(32);
        let live_arc = Arc::clone(&state.live_stream);
        let mut child = session.child;
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = vec![0u8; 16_384];
            loop {
                if live_arc.current_generation() != gen {
                    break;
                }
                match stdout.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.blocking_send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            live_arc.clear_pid_if_matches(pid);
        });

        while let Some(chunk) = rx.recv().await {
            let prefix = format!("{:x}\r\n", chunk.len());
            if stream.write_all(prefix.as_bytes()).await.is_err()
                || stream.write_all(&chunk).await.is_err()
                || stream.write_all(b"\r\n").await.is_err()
                || stream.flush().await.is_err()
            {
                break;
            }
        }
        let _ = stream.write_all(b"0\r\n\r\n").await;
        let _ = stream.flush().await;
        drop(rx);
        if state.live_stream.current_generation() == gen {
            state.live_stream.stop_stream();
        }
        return Ok(());
    }

    // --- APPLE TV / MOONLIGHT ZERO-LATENCY HOST (MANAGED SUNSHINE ENGINE) ---
    if req.path == "/api/appletv/status" && req.method == "GET" {
        let atv_cfg = state
            .settings
            .lock()
            .map(|s| s.apple_tv_stream.clone())
            .unwrap_or_default();
        let st = state.apple_tv_stream.get_status(&atv_cfg).await;
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::json!({ "status": st, "settings": atv_cfg }),
        )
        .await;
    }

    if req.path == "/api/appletv/install" && req.method == "POST" {
        match state.apple_tv_stream.install_engine().await {
            Ok(msg) => {
                let atv_cfg = state
                    .settings
                    .lock()
                    .map(|s| s.apple_tv_stream.clone())
                    .unwrap_or_default();
                let st = state.apple_tv_stream.get_status(&atv_cfg).await;
                state.web_portal.push_activity(
                    &client_ip,
                    "success",
                    if lang == "hu" { "Apple TV motor telepítve" } else { "Apple TV Engine Installed" },
                    &client_ip,
                );
                return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "message": msg, "status": st })).await;
            }
            Err(e) => {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "ok": false, "error": e })).await;
            }
        }
    }

    if req.path == "/api/appletv/start" && req.method == "POST" {
        let (atv_cfg, games) = {
            let Ok(mut s) = state.settings.lock() else {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": "Lock error" })).await;
            };
            s.apple_tv_stream.enabled = true;
            let _ = state.storage.save_settings(&s);
            let gs = state.games.lock().map(|g| g.clone()).unwrap_or_default();
            (s.apple_tv_stream.clone(), gs)
        };
        if crate::appletv_stream::AppleTvStreamManager::find_sunshine_binary().is_none() {
            if let Err(e) = state.apple_tv_stream.install_engine().await {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "ok": false, "error": e })).await;
            }
        }
        let atv_arc = Arc::clone(&state.apple_tv_stream);
        let cfg_c = atv_cfg.clone();
        match tokio::task::spawn_blocking(move || atv_arc.start(&cfg_c, &games)).await {
            Ok(Ok(_)) => {
                let st = state.apple_tv_stream.get_status(&atv_cfg).await;
                let sub = format!("{} • {}", st.host_name, client_ip);
                state.web_portal.push_activity(
                    &client_ip,
                    "success",
                    if lang == "hu" { "Apple TV Host elindítva" } else { "Apple TV Host Started" },
                    &sub,
                );
                crate::notify_web_portal_event(
                    &app,
                    "Apple TV Host elindítva",
                    "Apple TV Host Started",
                    &sub,
                    &sub,
                    "success",
                    "APPLE TV",
                );
                return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "status": st })).await;
            }
            Ok(Err(e)) => {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "ok": false, "error": e })).await;
            }
            Err(e) => {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "ok": false, "error": e.to_string() })).await;
            }
        }
    }

    if req.path == "/api/appletv/stop" && req.method == "POST" {
        let atv_cfg = {
            let Ok(mut s) = state.settings.lock() else {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": "Lock error" })).await;
            };
            s.apple_tv_stream.enabled = false;
            let _ = state.storage.save_settings(&s);
            s.apple_tv_stream.clone()
        };
        state.apple_tv_stream.stop();
        let st = state.apple_tv_stream.get_status(&atv_cfg).await;
        state.web_portal.push_activity(
            &client_ip,
            "info",
            if lang == "hu" { "Apple TV Host leállítva" } else { "Apple TV Host Stopped" },
            &client_ip,
        );
        crate::notify_web_portal_event(
            &app,
            "Apple TV Host leállítva",
            "Apple TV Host Stopped",
            &client_ip,
            &client_ip,
            "info",
            "APPLE TV",
        );
        return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "status": st })).await;
    }

    if req.path == "/api/appletv/pair" && req.method == "POST" {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        let pin = v["pin"].as_str().unwrap_or("");
        let name = v["name"].as_str().unwrap_or("Apple TV");
        match state.apple_tv_stream.pair_pin(pin, name).await {
            Ok(paired_name) => {
                let atv_cfg = state
                    .settings
                    .lock()
                    .map(|s| s.apple_tv_stream.clone())
                    .unwrap_or_default();
                let st = state.apple_tv_stream.get_status(&atv_cfg).await;
                let sub = format!("{} • {}", paired_name, client_ip);
                state.web_portal.push_activity(
                    &client_ip,
                    "success",
                    if lang == "hu" { "Apple TV párosítva" } else { "Apple TV Paired" },
                    &sub,
                );
                crate::notify_web_portal_event(
                    &app,
                    "Apple TV párosítva!",
                    "Apple TV Paired!",
                    &sub,
                    &sub,
                    "success",
                    "APPLE TV",
                );
                return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "status": st })).await;
            }
            Err(e) => {
                return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "ok": false, "error": e })).await;
            }
        }
    }

    if req.path == "/api/appletv/unpair" && req.method == "POST" {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        let uuid = v["uuid"].as_str().unwrap_or("");
        if uuid.is_empty() {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Missing uuid" })).await;
        }
        match state.apple_tv_stream.unpair_client(uuid).await {
            Ok(()) => {
                let atv_cfg = state
                    .settings
                    .lock()
                    .map(|s| s.apple_tv_stream.clone())
                    .unwrap_or_default();
                let st = state.apple_tv_stream.get_status(&atv_cfg).await;
                return write_json(&mut stream, "200 OK", serde_json::json!({ "ok": true, "status": st })).await;
            }
            Err(e) => {
                return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "ok": false, "error": e })).await;
            }
        }
    }

    if req.path == "/api/appletv/config" && req.method == "POST" {
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&req.body) else {
            return write_json(&mut stream, "400 Bad Request", serde_json::json!({ "error": "Bad JSON" })).await;
        };
        let (updated, games) = {
            let Ok(mut s) = state.settings.lock() else {
                return write_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "error": "Lock error" })).await;
            };
            if let Some(h) = v["hostName"].as_str() {
                let t = h.trim();
                if !t.is_empty() {
                    s.apple_tv_stream.host_name = t.chars().take(48).collect();
                }
            }
            if let Some(p) = v["port"].as_u64() {
                s.apple_tv_stream.port = (p as u16).clamp(1029, 65514);
            }
            if let Some(c) = v["captureMethod"].as_str() {
                if matches!(c, "auto" | "ddx" | "wgc") {
                    s.apple_tv_stream.capture_method = c.to_string();
                }
            }
            if let Some(e) = v["encoder"].as_str() {
                if matches!(e, "auto" | "nvenc" | "amf" | "qsv" | "cpu") {
                    s.apple_tv_stream.encoder = e.to_string();
                }
            }
            if let Some(p) = v["nvencPreset"].as_str() {
                if matches!(p, "p1" | "p2" | "p3" | "p4" | "p5" | "p6" | "p7") {
                    s.apple_tv_stream.nvenc_preset = p.to_string();
                }
            }
            if let Some(tp) = v["nvencTwopass"].as_str() {
                if matches!(tp, "disabled" | "quarter_res" | "full_res") {
                    s.apple_tv_stream.nvenc_twopass = tp.to_string();
                }
            }
            if let Some(b) = v["nvencSpatialAq"].as_bool() {
                s.apple_tv_stream.nvenc_spatial_aq = b;
            }
            if let Some(b) = v["nvencRealtimeHags"].as_bool() {
                s.apple_tv_stream.nvenc_realtime_hags = b;
            }
            if let Some(b) = v["nvencLatencyOverPower"].as_bool() {
                s.apple_tv_stream.nvenc_latency_over_power = b;
            }
            if let Some(q) = v["amdQuality"].as_str() {
                if matches!(q, "speed" | "balanced" | "quality") {
                    s.apple_tv_stream.amd_quality = q.to_string();
                }
            }
            if let Some(rc) = v["amdRc"].as_str() {
                if matches!(rc, "auto" | "cbr" | "vbr_latency" | "vbr_peak") {
                    s.apple_tv_stream.amd_rc = rc.to_string();
                }
            }
            if let Some(q) = v["qsvPreset"].as_str() {
                if matches!(q, "veryfast" | "faster" | "fast" | "medium" | "slow") {
                    s.apple_tv_stream.qsv_preset = q.to_string();
                }
            }
            if let Some(sp) = v["swPreset"].as_str() {
                if matches!(sp, "ultrafast" | "superfast" | "veryfast" | "faster" | "fast" | "medium") {
                    s.apple_tv_stream.sw_preset = sp.to_string();
                }
            }
            if let Some(t) = v["minThreads"].as_u64() {
                s.apple_tv_stream.min_threads = (t as u32).clamp(1, 16);
            }
            if let Some(q) = v["qp"].as_u64() {
                s.apple_tv_stream.qp = (q as u32).clamp(18, 36);
            }
            if let Some(mb) = v["maxBitrateMbps"].as_u64() {
                s.apple_tv_stream.max_bitrate_mbps = (mb as u32).min(500);
            }
            if let Some(h) = v["hevcMode"].as_str() {
                if matches!(h, "auto" | "disabled" | "enabled" | "hdr") {
                    s.apple_tv_stream.hevc_mode = h.to_string();
                }
            }
            if let Some(a) = v["av1Mode"].as_str() {
                if matches!(a, "auto" | "disabled" | "enabled" | "hdr") {
                    s.apple_tv_stream.av1_mode = a.to_string();
                }
            }
            if let Some(b) = v["streamAudio"].as_bool() {
                s.apple_tv_stream.stream_audio = b;
            }
            if let Some(b) = v["externalAudio"].as_bool() {
                s.apple_tv_stream.external_audio = b;
            }
            if let Some(b) = v["ddMatchDisplay"].as_bool() {
                s.apple_tv_stream.dd_match_display = b;
            }
            if let Some(g) = v["gamepadMode"].as_str() {
                if matches!(g, "x360" | "ds4" | "auto") {
                    s.apple_tv_stream.gamepad_mode = g.to_string();
                }
            }
            if let Some(b) = v["ds4BackAsTouchpadClick"].as_bool() {
                s.apple_tv_stream.ds4_back_as_touchpad_click = b;
            }
            if let Some(ms) = v["backButtonTimeoutMs"].as_i64() {
                s.apple_tv_stream.back_button_timeout_ms = if ms < 0 {
                    -1
                } else {
                    (ms as i32).clamp(250, 10000)
                };
            }
            if let Some(f) = v["fecPercentage"].as_u64() {
                s.apple_tv_stream.fec_percentage = (f as u32).clamp(5, 80);
            }
            if let Some(enc) = v["lanEncryptionMode"].as_u64() {
                s.apple_tv_stream.lan_encryption_mode = (enc as u32).min(2);
            }
            if let Some(pt) = v["pingTimeoutMs"].as_u64() {
                s.apple_tv_stream.ping_timeout_ms = (pt as u32).clamp(3000, 60000);
            }
            if let Some(a) = v["autoStart"].as_bool() {
                s.apple_tv_stream.auto_start = a;
            }
            if let Some(u) = v["upnp"].as_bool() {
                s.apple_tv_stream.upnp = u;
            }
            if let Some(w) = v["webUiAccess"].as_str() {
                if matches!(w, "pc" | "lan") {
                    s.apple_tv_stream.web_ui_access = w.to_string();
                }
            }
            let _ = state.storage.save_settings(&s);
            let gs = state.games.lock().map(|g| g.clone()).unwrap_or_default();
            (s.apple_tv_stream.clone(), gs)
        };
        if state.apple_tv_stream.is_running() {
            let atv_arc = Arc::clone(&state.apple_tv_stream);
            let cfg_c = updated.clone();
            let _ = tokio::task::spawn_blocking(move || atv_arc.start(&cfg_c, &games)).await;
        }
        let st = state.apple_tv_stream.get_status(&updated).await;
        return write_json(
            &mut stream,
            "200 OK",
            serde_json::json!({ "ok": true, "status": st, "settings": updated }),
        )
        .await;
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

