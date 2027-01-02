//! Managed Apple TV / Moonlight Zero-Latency Streaming Host (powered by LizardByte Sunshine).
//!
//! Why Moonlight/Sunshine for Apple TV instead of raw AirPlay?
//! - Native tvOS AirPlay is strictly one-way (Apple TV never sends Bluetooth controller inputs back)
//!   and uses ~120–250ms buffering + proprietary FairPlay DRM.
//! - With the free official Moonlight app on Apple TV + this managed Sunshine host inside PrimeStation:
//!   * <5–10 ms LAN glass-to-glass latency, 4K 60/120fps, HDR10, H.264 / HEVC / AV1, Stereo / 5.1 / 7.1
//!   * DualSense / Xbox controllers paired DIRECTLY to the Apple TV control BOTH PrimeStation UI
//!     (via ViGEmBus -> XInputGetStateEx at 500 Hz, including Home/Guide long-press Overlay!)
//!     AND every PC game natively with rumble!
//!   * 1-click install, zero manual browser setup, 4-digit PIN pairing directly from PrimeStation
//!     Settings, In-Game Overlay, and Web Companion!

use crate::models::{AppleTvStreamSettings, AppleTvStreamStatus, Game, PairedAppleTvClient};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use uuid::Uuid;

const SUNSHINE_API_USER: &str = "primestation";

static APPLETV_HOST_RUNNING: AtomicBool = AtomicBool::new(false);
static APPLETV_SESSION_ACTIVE: AtomicBool = AtomicBool::new(false);
static APPLETV_POLL_GEN: AtomicU64 = AtomicU64::new(0);

/// Returns true while the managed Apple TV / Moonlight Sunshine host process is running.
pub fn is_appletv_host_running() -> bool {
    APPLETV_HOST_RUNNING.load(Ordering::Relaxed)
}

/// Returns true while an Apple TV / Moonlight client is actively streaming (`SUNSHINE_SERVER_BUSY`).
pub fn is_appletv_session_active() -> bool {
    APPLETV_SESSION_ACTIVE.load(Ordering::Relaxed)
}

/// Lightweight loopback HTTP check against Sunshine's `/serverinfo` (no TLS, <1ms on localhost).
fn probe_sunshine_session_busy(base_port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], base_port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(350)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(450)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(350)));
    let req = format!(
        "GET /serverinfo HTTP/1.1\r\nHost: 127.0.0.1:{base_port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = Vec::with_capacity(2048);
    let _ = stream.take(8192).read_to_end(&mut buf);
    let body = String::from_utf8_lossy(&buf);
    parse_serverinfo_busy(&body)
}

fn parse_serverinfo_busy(xml: &str) -> bool {
    if xml.contains("SUNSHINE_SERVER_BUSY") {
        return true;
    }
    if let Some(start) = xml.find("<currentgame>") {
        let rest = &xml[start + "<currentgame>".len()..];
        if let Some(end) = rest.find("</currentgame>") {
            let val = rest[..end].trim();
            return !val.is_empty() && val != "0";
        }
    }
    false
}

pub struct AppleTvStreamManager {
    base_dir: PathBuf,
    child: Mutex<Option<Child>>,
    installing: AtomicBool,
    active_api_port: AtomicU16,
    last_error: Mutex<Option<String>>,
    active_encoder: Mutex<String>,
}

impl AppleTvStreamManager {
    pub fn new(base_dir: PathBuf) -> Self {
        let cfg_dir = base_dir.join("appletv_host");
        let _ = fs::create_dir_all(&cfg_dir);
        Self {
            base_dir,
            child: Mutex::new(None),
            installing: AtomicBool::new(false),
            active_api_port: AtomicU16::new(47990),
            last_error: Mutex::new(None),
            active_encoder: Mutex::new("auto".to_string()),
        }
    }

    fn api_base_url(&self) -> String {
        let port = self.active_api_port.load(Ordering::SeqCst);
        format!("https://127.0.0.1:{}", if port > 1024 { port } else { 47990 })
    }

    pub fn config_dir(&self) -> PathBuf {
        let d = self.base_dir.join("appletv_host");
        let _ = fs::create_dir_all(&d);
        d
    }

    pub fn sunshine_install_dir() -> PathBuf {
        crate::capture::get_tools_dir().join("sunshine")
    }

    /// Finds either PrimeStation's isolated portable `sunshine.exe` or an existing Windows install.
    pub fn find_sunshine_binary() -> Option<PathBuf> {
        let managed = Self::sunshine_install_dir();
        for rel in ["sunshine.exe", "Sunshine/sunshine.exe", "bin/sunshine.exe", "sunshine"] {
            let p = managed.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
        #[cfg(target_os = "windows")]
        {
            for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
                if let Ok(base) = std::env::var(env_key) {
                    let p = PathBuf::from(base).join("Sunshine").join("sunshine.exe");
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
            if let Ok(out) = Command::new("where").arg("sunshine.exe").output() {
                if out.status.success() {
                    if let Some(first) = String::from_utf8_lossy(&out.stdout).lines().next() {
                        let p = PathBuf::from(first.trim());
                        if p.is_file() {
                            return Some(p);
                        }
                    }
                }
            }
        }
        None
    }

    pub fn installed_version() -> String {
        let vf = Self::sunshine_install_dir().join("version.txt");
        if let Ok(s) = fs::read_to_string(&vf) {
            let t = s.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
        if Self::find_sunshine_binary().is_some() {
            "Installed".to_string()
        } else {
            String::new()
        }
    }

    pub fn is_installing(&self) -> bool {
        self.installing.load(Ordering::SeqCst)
    }

    pub fn is_running(&self) -> bool {
        if let Ok(mut g) = self.child.lock() {
            if let Some(ch) = g.as_mut() {
                match ch.try_wait() {
                    Ok(None) => return true,
                    Ok(Some(_)) | Err(_) => {
                        *g = None;
                    }
                }
            }
        }
        false
    }

    fn set_last_error(&self, err: Option<String>) {
        if let Ok(mut g) = self.last_error.lock() {
            *g = err;
        }
    }

    fn ensure_api_secret(&self) -> String {
        let p = self.config_dir().join("api_secret.txt");
        if let Ok(raw) = fs::read_to_string(&p) {
            let t = raw.trim().to_string();
            if t.len() >= 12 {
                return t;
            }
        }
        let secret = format!("ps{}", Uuid::new_v4().simple());
        let _ = fs::write(&p, &secret);
        secret
    }

    fn build_local_api_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .timeout(Duration::from_secs(timeout_secs))
            .connect_timeout(Duration::from_secs(3))
            .http1_only()
            .build()
            .map_err(|e| format!("Local Sunshine API client error: {e}"))
    }

    /// Writes isolated `sunshine.conf` and `apps.json` (PrimeStation Console + Game Library).
    pub fn sync_config_files(
        &self,
        settings: &AppleTvStreamSettings,
        games: &[Game],
    ) -> Result<PathBuf, String> {
        let cfg_dir = self.config_dir();
        let conf_path = cfg_dir.join("sunshine.conf");
        let apps_path = cfg_dir.join("apps.json");

        let conf_body = render_sunshine_conf(settings, &cfg_dir);
        fs::write(&conf_path, conf_body).map_err(|e| format!("Failed to write sunshine.conf: {e}"))?;

        let apps_json = build_sunshine_apps_json(games);
        fs::write(&apps_path, apps_json).map_err(|e| format!("Failed to write apps.json: {e}"))?;

        Ok(conf_path)
    }

    /// Starts the managed Apple TV / Moonlight Host (Sunshine engine) in the background.
    pub fn start(
        &self,
        settings: &AppleTvStreamSettings,
        games: &[Game],
    ) -> Result<String, String> {
        self.stop();
        self.set_last_error(None);

        let bin = Self::find_sunshine_binary().ok_or_else(|| "SUNSHINE_MISSING".to_string())?;
        let base_port = settings.port.clamp(1029, 65514);
        self.active_api_port.store(base_port.saturating_add(1), Ordering::SeqCst);
        let conf_path = self.sync_config_files(settings, games)?;
        let cfg_dir = self.config_dir();
        let creds_path = cfg_dir.join("credentials.json");
        let secret = self.ensure_api_secret();

        // Initialize internal API credentials cleanly on first run so PIN pairing works with 0 manual setup!
        if !creds_path.is_file() {
            let mut cred_cmd = Command::new(&bin);
            cred_cmd.args([
                conf_path.to_string_lossy().as_ref(),
                "--creds",
                SUNSHINE_API_USER,
                &secret,
            ]);
            if let Some(parent) = bin.parent() {
                cred_cmd.current_dir(parent);
            }
            cred_cmd
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                cred_cmd.creation_flags(0x0800_0000);
            }
            let _ = cred_cmd.status();
        }

        ensure_sunshine_firewall_rules(&bin);

        let log_path = cfg_dir.join("sunshine_proc.log");
        let mut cmd = Command::new(&bin);
        cmd.arg(conf_path.to_string_lossy().as_ref());
        if let Some(parent) = bin.parent() {
            cmd.current_dir(parent);
        }
        cmd.stdin(Stdio::null());
        if let Ok(f) = fs::File::create(&log_path) {
            if let Ok(f2) = f.try_clone() {
                cmd.stdout(Stdio::from(f)).stderr(Stdio::from(f2));
            } else {
                cmd.stdout(Stdio::null()).stderr(Stdio::from(f));
            }
        } else {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | ABOVE_NORMAL_PRIORITY_CLASS for smooth zero-stutter 60/120fps Apple TV pacing!
            cmd.creation_flags(0x0800_0000 | 0x0000_8000);
        }

        let mut child = cmd.spawn().map_err(|e| {
            let msg = format!("Failed to launch Apple TV Host engine: {e}");
            self.set_last_error(Some(msg.clone()));
            msg
        })?;

        // Give Sunshine 700ms to bind ports & verify it didn't exit immediately (e.g. port conflict)
        std::thread::sleep(Duration::from_millis(700));
        if let Ok(Some(st)) = child.try_wait() {
            let tail = fs::read_to_string(&log_path)
                .ok()
                .and_then(|s| {
                    s.lines()
                        .rev()
                        .find(|l| !l.trim().is_empty())
                        .map(|l| l.trim().to_string())
                })
                .unwrap_or_else(|| format!("exited with {st}"));
            let msg = format!("Apple TV Host stopped unexpectedly ({tail})");
            self.set_last_error(Some(msg.clone()));
            crate::logger::warn("appletv", &msg);
            return Err(msg);
        }

        if let Ok(mut g) = self.child.lock() {
            *g = Some(child);
        }
        APPLETV_HOST_RUNNING.store(true, Ordering::SeqCst);
        let gen = APPLETV_POLL_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            while APPLETV_HOST_RUNNING.load(Ordering::Relaxed)
                && APPLETV_POLL_GEN.load(Ordering::Relaxed) == gen
            {
                let busy = probe_sunshine_session_busy(base_port);
                APPLETV_SESSION_ACTIVE.store(busy, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(1200));
            }
            if APPLETV_POLL_GEN.load(Ordering::Relaxed) == gen {
                APPLETV_SESSION_ACTIVE.store(false, Ordering::SeqCst);
            }
        });
        let enc_label = match settings.encoder.as_str() {
            "nvenc" => format!("NVENC ({})", settings.nvenc_preset.to_uppercase()),
            "amf" | "amdvce" => "AMD AMF".to_string(),
            "qsv" | "quicksync" => "Intel QSV".to_string(),
            "software" | "cpu" => "CPU Software".to_string(),
            _ => "Auto (GPU)".to_string(),
        };
        if let Ok(mut e) = self.active_encoder.lock() {
            *e = enc_label.clone();
        }
        crate::logger::info(
            "appletv",
            &format!(
                "Apple TV / Moonlight Host RUNNING as '{}' ({}, gamepad={})",
                settings.host_name, enc_label, settings.gamepad_mode
            ),
        );
        Ok(enc_label)
    }

    /// Stops the managed Apple TV Host process tree immediately -> 0% idle load!
    pub fn stop(&self) {
        APPLETV_HOST_RUNNING.store(false, Ordering::SeqCst);
        APPLETV_SESSION_ACTIVE.store(false, Ordering::SeqCst);
        APPLETV_POLL_GEN.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut g) = self.child.lock() {
            if let Some(mut ch) = g.take() {
                kill_process_tree(&mut ch);
                crate::logger::info("appletv", "Apple TV / Moonlight Host stopped cleanly");
            }
        }
    }

    /// Downloads & installs the official portable LizardByte/Sunshine Windows x64 engine into `<tools>/sunshine/`.
    pub async fn install_engine(&self) -> Result<String, String> {
        if let Some(existing) = Self::find_sunshine_binary() {
            return Ok(format!("Apple TV Host engine already installed ({})", existing.display()));
        }

        #[cfg(not(target_os = "windows"))]
        {
            return Err(
                "Automatic Apple TV Host (Sunshine) installer is supported on Windows x64.".into(),
            );
        }

        #[cfg(target_os = "windows")]
        {
            if self
                .installing
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return Err("Apple TV Host engine installation is already in progress.".into());
            }
            struct ResetFlag<'a>(&'a AtomicBool);
            impl Drop for ResetFlag<'_> {
                fn drop(&mut self) {
                    self.0.store(false, Ordering::SeqCst);
                }
            }
            let _guard = ResetFlag(&self.installing);

            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();

            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(240))
                .connect_timeout(Duration::from_secs(15))
                .user_agent(format!("PrimeStation/{}", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| e.to_string())?;

            // Discover latest portable Windows AMD64 zip from GitHub Releases API (with direct fallback!)
            let mut download_urls: Vec<String> = Vec::new();
            let mut detected_tag = "latest".to_string();

            for api_url in [
                "https://api.github.com/repos/LizardByte/Sunshine/releases/latest",
                "https://api.github.com/repos/SunshineStream/Sunshine/releases/latest",
            ] {
                if let Ok(resp) = client.get(api_url).send().await {
                    if resp.status().is_success() {
                        if let Ok(json) = resp.json::<serde_json::Value>().await {
                            if let Some(tag) = json["tag_name"].as_str() {
                                detected_tag = tag.to_string();
                            }
                            if let Some(assets) = json["assets"].as_array() {
                                for a in assets {
                                    let name = a["name"].as_str().unwrap_or("").to_lowercase();
                                    let url = a["browser_download_url"].as_str().unwrap_or("");
                                    if name.ends_with(".zip")
                                        && name.contains("win")
                                        && !name.contains("arm64")
                                        && (name.contains("amd64")
                                            || name.contains("portable")
                                            || name.contains("lite"))
                                        && !url.is_empty()
                                    {
                                        download_urls.push(url.to_string());
                                    }
                                }
                            }
                            if !download_urls.is_empty() {
                                break;
                            }
                        }
                    }
                }
            }

            // Direct stable fallback URLs
            for fallback in [
                "https://github.com/LizardByte/Sunshine/releases/latest/download/Sunshine-Windows-AMD64-lite.zip",
                "https://github.com/SunshineStream/Sunshine/releases/latest/download/Sunshine-Windows-AMD64-lite.zip",
                "https://github.com/LizardByte/Sunshine/releases/latest/download/sunshine-windows-portable.zip",
            ] {
                if !download_urls.iter().any(|u| u == fallback) {
                    download_urls.push(fallback.to_string());
                }
            }

            let install_dir = Self::sunshine_install_dir();
            fs::create_dir_all(&install_dir).map_err(|e| e.to_string())?;
            let zip_path = std::env::temp_dir().join(format!("ps_sunshine_{}.zip", Uuid::new_v4()));
            let ext_dir = std::env::temp_dir().join(format!("ps_sunshine_ext_{}", Uuid::new_v4()));

            let mut downloaded = false;
            let mut last_err = String::new();
            for url in &download_urls {
                crate::logger::info("appletv", &format!("Downloading Sunshine engine from {url}"));
                match client.get(url).send().await {
                    Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                        Ok(bytes) if bytes.len() > 2_000_000 => {
                            fs::write(&zip_path, &bytes).map_err(|e| e.to_string())?;
                            downloaded = true;
                            break;
                        }
                        Ok(b) => {
                            last_err = format!("Archive too small ({} bytes)", b.len());
                        }
                        Err(e) => last_err = e.to_string(),
                    },
                    Ok(resp) => last_err = format!("HTTP {}", resp.status().as_u16()),
                    Err(e) => last_err = e.to_string(),
                }
            }

            if !downloaded {
                let msg = format!("Failed to download Apple TV Host engine: {last_err}");
                self.set_last_error(Some(msg.clone()));
                return Err(msg);
            }

            let zip_s = zip_path.to_string_lossy().replace('\'', "''");
            let ext_s = ext_dir.to_string_lossy().replace('\'', "''");
            let dst_s = install_dir.to_string_lossy().replace('\'', "''");
            let ps = format!(
                "$ErrorActionPreference='Stop'; \
                Expand-Archive -Path '{}' -DestinationPath '{}' -Force; \
                $exe = Get-ChildItem -Path '{}' -Recurse -Filter 'sunshine.exe' | Select-Object -First 1; \
                if (-not $exe) {{ throw 'sunshine.exe not found inside archive' }}; \
                $srcRoot = $exe.Directory.FullName; \
                if (Test-Path '{}') {{ Get-ChildItem -Path '{}' -Force | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue }}; \
                New-Item -ItemType Directory -Path '{}' -Force | Out-Null; \
                Copy-Item -Path (Join-Path $srcRoot '*') -Destination '{}' -Recurse -Force",
                zip_s, ext_s, ext_s, dst_s, dst_s, dst_s, dst_s
            );

            let status = tokio::task::spawn_blocking(move || {
                use std::os::windows::process::CommandExt;
                Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                    .creation_flags(0x0800_0000)
                    .status()
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

            let _ = fs::remove_file(&zip_path);
            let _ = fs::remove_dir_all(&ext_dir);

            if !status.success() || Self::find_sunshine_binary().is_none() {
                let msg = "Failed to extract sunshine.exe from archive".to_string();
                self.set_last_error(Some(msg.clone()));
                return Err(msg);
            }

            let _ = fs::write(install_dir.join("version.txt"), &detected_tag);
            self.set_last_error(None);
            crate::logger::info(
                "appletv",
                &format!("Apple TV Host engine ({detected_tag}) installed at {}", install_dir.display()),
            );
            Ok(format!("Apple TV Host ({detected_tag}) installed!"))
        }
    }

    /// Submits the 4-digit PIN displayed on the Apple TV Moonlight app directly to Sunshine's local API!
    ///
    /// Modern LizardByte/Sunshine releases require retrieving the active 32-hex `pairing_id`
    /// from `GET /api/pin` (`{"pairings": [{"id": "...", "name": "...", "address": "..."}]}`)
    /// and submitting `{"pairing_id", "pin", "name"}` to `POST /api/pin` (which remains open
    /// while Moonlight finishes the TLS/AES handshake). Older Sunshine versions without
    /// `GET /api/pin` fall back automatically to legacy `{"pin", "name"}`.
    pub async fn pair_pin(&self, pin: &str, device_name: &str) -> Result<String, String> {
        let clean_pin = validate_pairing_pin(pin)?;
        if !self.is_running() {
            return Err("Apple TV Host is not running — enable it first.".to_string());
        }
        let requested_name: String = device_name.trim().chars().take(48).collect();
        let fallback_name = if requested_name.is_empty() {
            "Apple TV".to_string()
        } else {
            requested_name.clone()
        };

        // POST /api/pin stays open up to Sunshine's ping_timeout (10s+) during handshake
        let client = Self::build_local_api_client(25)?;
        let secret = self.ensure_api_secret();
        let api_base = self.api_base_url();

        // Step 1: Query pending pairing requests via `GET /api/pin` (retry briefly in case
        // Moonlight's pairing request just hit the LAN).
        let mut legacy_mode = false;
        let mut pending: Vec<PendingPairing> = Vec::new();
        for attempt in 0..4 {
            let resp = client
                .get(format!("{api_base}/api/pin"))
                .basic_auth(SUNSHINE_API_USER, Some(&secret))
                .send()
                .await
                .map_err(|e| format!("Could not reach Apple TV Host API: {e}"))?;

            let code = resp.status().as_u16();
            if code == 404 || code == 405 {
                legacy_mode = true;
                break;
            }
            if !resp.status().is_success() {
                let txt = resp.text().await.unwrap_or_default();
                return Err(format!("Could not fetch pending Apple TV pairing (HTTP {code}): {txt}"));
            }
            let json: serde_json::Value = resp.json().await.unwrap_or_default();
            pending = parse_pending_pairings(&json);
            if !pending.is_empty() || attempt == 3 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
        }

        // Legacy Sunshine fallback (pre-pairing_id API)
        if legacy_mode {
            let resp = client
                .post(format!("{api_base}/api/pin"))
                .basic_auth(SUNSHINE_API_USER, Some(&secret))
                .json(&serde_json::json!({
                    "pin": clean_pin,
                    "name": fallback_name,
                }))
                .send()
                .await
                .map_err(|e| format!("Could not reach Apple TV Host API: {e}"))?;

            if !resp.status().is_success() {
                let code = resp.status().as_u16();
                let txt = resp.text().await.unwrap_or_default();
                return Err(format!("PIN pairing rejected (HTTP {code}): {txt}"));
            }
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            if body["status"].as_bool() == Some(false) {
                return Err(
                    "PIN pairing failed — make sure the 4-digit PIN dialog is currently open on your Apple TV!"
                        .to_string(),
                );
            }
            crate::logger::info("appletv", &format!("Paired Apple TV / Moonlight client '{fallback_name}' (legacy API)"));
            return Ok(fallback_name);
        }

        if pending.is_empty() {
            return Err(
                "No active Apple TV pairing request detected — open Moonlight on Apple TV, tap your PC so the 4-digit PIN is shown on screen, then submit the PIN immediately."
                    .to_string(),
            );
        }

        // Step 2: Submit the PIN against pending pairing session(s), trying newest first!
        let mut last_err = String::new();
        for p in &pending {
            let final_name = if !requested_name.is_empty() {
                requested_name.clone()
            } else if !p.client_name.is_empty() {
                p.client_name.chars().take(48).collect()
            } else {
                "Apple TV".to_string()
            };

            let resp = client
                .post(format!("{api_base}/api/pin"))
                .basic_auth(SUNSHINE_API_USER, Some(&secret))
                .json(&serde_json::json!({
                    "pairing_id": p.id,
                    "pin": clean_pin,
                    "name": final_name,
                }))
                .send()
                .await
                .map_err(|e| format!("Could not reach Apple TV Host API: {e}"))?;

            let code = resp.status().as_u16();
            let raw_txt = resp.text().await.unwrap_or_default();
            let body: serde_json::Value = serde_json::from_str(&raw_txt).unwrap_or_default();

            if (200..300).contains(&code) && body["status"].as_bool() != Some(false) {
                crate::logger::info(
                    "appletv",
                    &format!(
                        "Paired Apple TV / Moonlight client '{}' (pairing_id={}, addr={})",
                        final_name, p.id, p.address
                    ),
                );
                return Ok(final_name);
            }

            let detail = body["error"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| {
                    if !raw_txt.trim().is_empty() {
                        raw_txt.trim().to_string()
                    } else {
                        format!("HTTP {code}")
                    }
                });
            crate::logger::warn(
                "appletv",
                &format!("PIN attempt failed for pairing_id={} ({}): {}", p.id, p.address, detail),
            );
            last_err = detail;
        }

        if last_err.is_empty() || last_err == "{\"status\":false}" {
            Err(
                "PIN pairing failed — double-check the 4-digit PIN and make sure the pairing popup is still open on your Apple TV."
                    .to_string(),
            )
        } else {
            Err(format!("PIN pairing failed: {last_err}"))
        }
    }

    /// Fetches all currently paired Apple TV / Moonlight clients from Sunshine's local API.
    pub async fn list_paired_clients(&self) -> Vec<PairedAppleTvClient> {
        if !self.is_running() {
            return Vec::new();
        }
        let Ok(client) = Self::build_local_api_client(5) else {
            return Vec::new();
        };
        let secret = self.ensure_api_secret();
        let api_base = self.api_base_url();
        let Ok(resp) = client
            .get(format!("{api_base}/api/clients/list"))
            .basic_auth(SUNSHINE_API_USER, Some(&secret))
            .send()
            .await
        else {
            return Vec::new();
        };
        if !resp.status().is_success() {
            return Vec::new();
        }
        let Ok(json) = resp.json::<serde_json::Value>().await else {
            return Vec::new();
        };
        json["named_certs"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|c| {
                        let uuid = c["uuid"].as_str()?.to_string();
                        let name = c["name"].as_str().unwrap_or("Apple TV").to_string();
                        Some(PairedAppleTvClient { uuid, name })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Unpairs a single Apple TV / Moonlight client by UUID.
    pub async fn unpair_client(&self, uuid: &str) -> Result<(), String> {
        if !self.is_running() {
            return Err("Apple TV Host is not running.".to_string());
        }
        let client = Self::build_local_api_client(8)?;
        let secret = self.ensure_api_secret();
        let api_base = self.api_base_url();
        let resp = client
            .post(format!("{api_base}/api/clients/unpair"))
            .basic_auth(SUNSHINE_API_USER, Some(&secret))
            .json(&serde_json::json!({ "uuid": uuid }))
            .send()
            .await
            .map_err(|e| format!("Unpair request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Unpair failed (HTTP {})", resp.status().as_u16()));
        }
        crate::logger::info("appletv", &format!("Unpaired Apple TV / Moonlight client {uuid}"));
        Ok(())
    }

    /// Builds a complete live status snapshot for Settings, Overlay, and Web Companion.
    pub async fn get_status(&self, settings: &AppleTvStreamSettings) -> AppleTvStreamStatus {
        let bin = Self::find_sunshine_binary();
        let installed = bin.is_some();
        let running = self.is_running();
        let paired_clients = if running {
            self.list_paired_clients().await
        } else {
            Vec::new()
        };
        let lan_ip = crate::web_portal::detect_lan_ip();
        let vigem_installed = tokio::task::spawn_blocking(crate::translator::is_vigembus_installed)
            .await
            .unwrap_or(false);
        let active_encoder = self
            .active_encoder
            .lock()
            .map(|e| e.clone())
            .unwrap_or_else(|_| settings.encoder.clone());
        let last_error = self.last_error.lock().ok().and_then(|e| e.clone());

        AppleTvStreamStatus {
            installed,
            installing: self.is_installing(),
            running,
            engine_version: Self::installed_version(),
            engine_path: bin.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            host_name: if settings.host_name.trim().is_empty() {
                "PrimeStation".to_string()
            } else {
                settings.host_name.clone()
            },
            lan_ip,
            vigem_installed,
            active_encoder,
            paired_clients,
            last_error,
        }
    }
}

impl Drop for AppleTvStreamManager {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingPairing {
    id: String,
    client_name: String,
    address: String,
}

fn is_valid_pairing_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_pending_pairings(val: &serde_json::Value) -> Vec<PendingPairing> {
    let arr = val["pairings"].as_array().or_else(|| val.as_array());
    let Some(items) = arr else {
        return Vec::new();
    };
    let mut out: Vec<PendingPairing> = items
        .iter()
        .filter_map(|item| {
            let id = item["id"]
                .as_str()
                .or_else(|| item["pairing_id"].as_str())?
                .trim()
                .to_string();
            if !is_valid_pairing_id(&id) {
                return None;
            }
            let client_name = item["name"].as_str().unwrap_or("").trim().to_string();
            let address = item["address"].as_str().unwrap_or("").trim().to_string();
            Some(PendingPairing {
                id,
                client_name,
                address,
            })
        })
        .collect();
    // Try the newest pending request first
    out.reverse();
    out
}

pub fn validate_pairing_pin(raw: &str) -> Result<String, String> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() != 4 {
        return Err("PIN must be exactly 4 digits (e.g. 1234).".to_string());
    }
    Ok(digits)
}

fn norm_conf_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Renders a clean, valid LizardByte/Sunshine `sunshine.conf` tailored for zero-latency Apple TV play!
pub fn render_sunshine_conf(settings: &AppleTvStreamSettings, cfg_dir: &Path) -> String {
    let host_name = if settings.host_name.trim().is_empty() {
        "PrimeStation".to_string()
    } else {
        settings.host_name.trim().replace(['\r', '\n'], "")
    };

    let base_port = settings.port.clamp(1029, 65514);
    let hevc_num = match settings.hevc_mode.as_str() {
        "disabled" => 1,
        "enabled" => 2,
        "hdr" => 3,
        _ => 0,
    };
    let av1_num = match settings.av1_mode.as_str() {
        "disabled" => 1,
        "enabled" => 2,
        "hdr" => 3,
        _ => 0,
    };
    let nv_preset_num: u32 = match settings.nvenc_preset.to_lowercase().as_str() {
        "p1" | "1" => 1,
        "p2" | "2" => 2,
        "p3" | "3" => 3,
        "p4" | "4" => 4,
        "p5" | "5" => 5,
        "p6" | "6" => 6,
        "p7" | "7" => 7,
        _ => 1,
    };
    let nv_twopass = match settings.nvenc_twopass.as_str() {
        "disabled" => "disabled",
        "full_res" => "full_res",
        _ => "quarter_res",
    };
    let amd_quality = match settings.amd_quality.as_str() {
        "balanced" => "balanced",
        "quality" => "quality",
        _ => "speed",
    };
    let amd_rc = match settings.amd_rc.as_str() {
        "auto" => "auto",
        "cbr" => "cbr",
        "vbr_peak" => "vbr_peak",
        _ => "vbr_latency",
    };
    let qsv_preset = match settings.qsv_preset.as_str() {
        "faster" => "faster",
        "fast" => "fast",
        "medium" => "medium",
        "slow" => "slow",
        _ => "veryfast",
    };
    let sw_preset = match settings.sw_preset.as_str() {
        "ultrafast" => "ultrafast",
        "veryfast" => "veryfast",
        "faster" => "faster",
        "fast" => "fast",
        "medium" => "medium",
        _ => "superfast",
    };
    let gamepad_val = match settings.gamepad_mode.as_str() {
        "auto" => "auto",
        "ds4" => "ds4",
        _ => "x360",
    };
    let web_ui_allowed = if settings.web_ui_access == "lan" {
        "lan"
    } else {
        "pc"
    };
    let bool_str = |b: bool| if b { "enabled" } else { "disabled" };
    let fec = settings.fec_percentage.clamp(5, 80);
    let qp = settings.qp.clamp(18, 36);
    let min_threads = settings.min_threads.clamp(1, 16);
    let max_bitrate_kbps = settings.max_bitrate_mbps.min(500) * 1000;
    let lan_enc = settings.lan_encryption_mode.min(2);
    let ping_timeout = settings.ping_timeout_ms.clamp(3000, 60000);
    let back_timeout = if settings.back_button_timeout_ms < 0 {
        -1
    } else {
        settings.back_button_timeout_ms.clamp(250, 10000)
    };

    let mut lines = vec![
        "# Auto-managed by PrimeStation — Apple TV / Moonlight Zero-Latency Host".to_string(),
        format!("sunshine_name = {}", host_name),
        format!("origin_web_ui_allowed = {}", web_ui_allowed),
        format!("port = {}", base_port),
        format!("file_apps = {}", norm_conf_path(&cfg_dir.join("apps.json"))),
        format!(
            "credentials_file = {}",
            norm_conf_path(&cfg_dir.join("credentials.json"))
        ),
        format!(
            "file_state = {}",
            norm_conf_path(&cfg_dir.join("sunshine_state.json"))
        ),
        format!("pkey = {}", norm_conf_path(&cfg_dir.join("cert.key"))),
        format!("cert = {}", norm_conf_path(&cfg_dir.join("cert.pem"))),
        format!("log_path = {}", norm_conf_path(&cfg_dir.join("sunshine.log"))),
        format!("qp = {}", qp),
        format!("min_threads = {}", min_threads),
        format!("max_bitrate = {}", max_bitrate_kbps),
        format!("nvenc_preset = {}", nv_preset_num),
        format!("nvenc_twopass = {}", nv_twopass),
        format!("nvenc_spatial_aq = {}", bool_str(settings.nvenc_spatial_aq)),
        format!("nvenc_realtime_hags = {}", bool_str(settings.nvenc_realtime_hags)),
        format!(
            "nvenc_latency_over_power = {}",
            bool_str(settings.nvenc_latency_over_power)
        ),
        format!("qsv_preset = {}", qsv_preset),
        format!("amd_quality = {}", amd_quality),
        format!("amd_rc = {}", amd_rc),
        format!("sw_preset = {}", sw_preset),
        format!("hevc_mode = {}", hevc_num),
        format!("av1_mode = {}", av1_num),
        format!("stream_audio = {}", bool_str(settings.stream_audio)),
        format!("external_audio = {}", bool_str(settings.external_audio)),
        format!("gamepad = {}", gamepad_val),
        format!(
            "ds4_back_as_touchpad_click = {}",
            bool_str(settings.ds4_back_as_touchpad_click)
        ),
        format!("back_button_timeout = {}", back_timeout),
        format!("fec_percentage = {}", fec),
        format!("lan_encryption_mode = {}", lan_enc),
        format!("ping_timeout = {}", ping_timeout),
        format!("upnp = {}", bool_str(settings.upnp)),
        "min_log_level = warning".to_string(),
    ];

    if settings.dd_match_display {
        lines.push("dd_configuration_option = ensure_active".to_string());
        lines.push("dd_resolution_option = auto".to_string());
        lines.push("dd_refresh_rate_option = auto".to_string());
        lines.push("dd_hdr_option = auto".to_string());
        lines.push("dd_config_revert_on_disconnect = enabled".to_string());
    }

    match settings.capture_method.to_lowercase().as_str() {
        "ddx" => lines.push("capture = ddx".to_string()),
        "wgc" => lines.push("capture = wgc".to_string()),
        _ => {}
    }

    match settings.encoder.to_lowercase().as_str() {
        "nvenc" => lines.push("encoder = nvenc".to_string()),
        "amf" | "amdvce" => lines.push("encoder = amdvce".to_string()),
        "qsv" | "quicksync" => lines.push("encoder = quicksync".to_string()),
        "cpu" | "software" => lines.push("encoder = software".to_string()),
        _ => {}
    }

    lines.join("\n") + "\n"
}

/// Generates `apps.json` with a SINGLE direct Desktop entry ("PrimeStation") so Moonlight on
/// Apple TV drops straight into PrimeStation's fullscreen 4K Console UI with zero redundant game list!
pub fn build_sunshine_apps_json(_games: &[Game]) -> String {
    serde_json::to_string_pretty(&serde_json::json!({
        "env": {},
        "apps": [
            {
                "name": "PrimeStation",
                "image-path": "desktop.png",
                "auto-detach": true
            }
        ]
    }))
    .unwrap_or_else(|_| {
        r#"{"env":{},"apps":[{"name":"PrimeStation","image-path":"desktop.png","auto-detach":true}]}"#
            .to_string()
    })
}

fn kill_process_tree(child: &mut Child) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let pid = child.id();
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(target_os = "windows")]
fn ensure_sunshine_firewall_rules(bin_path: &Path) {
    use std::os::windows::process::CommandExt;
    let exe_str = bin_path.to_string_lossy().to_string();
    std::thread::spawn(move || {
        for (rule, proto, ports) in [
            ("PrimeStation Apple TV Host (TCP)", "TCP", "47984,47989,48010"),
            (
                "PrimeStation Apple TV Host (UDP)",
                "UDP",
                "47998,47999,48000,48002,48010,5353",
            ),
        ] {
            let exists = Command::new("netsh")
                .args(["advfirewall", "firewall", "show", "rule", &format!("name={rule}")])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(0x0800_0000)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !exists {
                let _ = Command::new("netsh")
                    .args([
                        "advfirewall",
                        "firewall",
                        "add",
                        "rule",
                        &format!("name={rule}"),
                        "dir=in",
                        "action=allow",
                        &format!("protocol={proto}"),
                        &format!("localport={ports}"),
                        &format!("program={exe_str}"),
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(0x0800_0000)
                    .status();
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
fn ensure_sunshine_firewall_rules(_bin_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_4_digit_pairing_pin() {
        assert_eq!(validate_pairing_pin("1234").unwrap(), "1234");
        assert_eq!(validate_pairing_pin(" 98-76 ").unwrap(), "9876");
        assert!(validate_pairing_pin("123").is_err());
        assert!(validate_pairing_pin("12345").is_err());
        assert!(validate_pairing_pin("abcd").is_err());
    }

    #[test]
    fn renders_valid_sunshine_conf_for_nvenc_and_hdr() {
        let mut s = AppleTvStreamSettings::default();
        s.host_name = "LivingRoom PrimeStation".to_string();
        s.encoder = "nvenc".to_string();
        s.nvenc_preset = "p2".to_string();
        s.hevc_mode = "hdr".to_string();
        s.av1_mode = "disabled".to_string();
        s.gamepad_mode = "x360".to_string();
        s.fec_percentage = 25;

        let conf = render_sunshine_conf(&s, Path::new("C:\\Users\\Test\\appletv_host"));
        assert!(conf.contains("sunshine_name = LivingRoom PrimeStation"));
        assert!(conf.contains("encoder = nvenc"));
        assert!(conf.contains("nvenc_preset = 2"));
        assert!(conf.contains("hevc_mode = 3"));
        assert!(conf.contains("av1_mode = 1"));
        assert!(conf.contains("gamepad = x360"));
        assert!(conf.contains("fec_percentage = 25"));
        assert!(conf.contains("C:/Users/Test/appletv_host/apps.json"));
    }

    #[test]
    fn builds_apps_json_with_single_primestation_desktop_entry() {
        let json_str = build_sunshine_apps_json(&[]);
        let parsed: serde_json::Value = serde_json::from_str(&json_str).unwrap();
        let apps = parsed["apps"].as_array().unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0]["name"], "PrimeStation");
        assert!(parse_serverinfo_busy("<root><state>SUNSHINE_SERVER_BUSY</state><currentgame>123</currentgame></root>"));
        assert!(!parse_serverinfo_busy("<root><state>SUNSHINE_SERVER_FREE</state><currentgame>0</currentgame></root>"));
    }

    #[test]
    fn parses_sunshine_pending_pairings_newest_first_and_validates_hex32() {
        let payload = serde_json::json!({
            "pairings": [
                {
                    "id": "0123456789abcdef0123456789abcdef",
                    "name": "Old iPhone",
                    "address": "192.168.1.10"
                },
                {
                    "id": "not-valid-hex",
                    "name": "Broken",
                    "address": "192.168.1.11"
                },
                {
                    "id": "ABCDEF0123456789abcdef0123456789",
                    "name": "Apple TV 4K",
                    "address": "192.168.1.42"
                }
            ]
        });
        let list = parse_pending_pairings(&payload);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "ABCDEF0123456789abcdef0123456789");
        assert_eq!(list[0].client_name, "Apple TV 4K");
        assert_eq!(list[1].id, "0123456789abcdef0123456789abcdef");
        assert_eq!(list[1].client_name, "Old iPhone");
    }
}
