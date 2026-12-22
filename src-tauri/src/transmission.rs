use crate::models::{TorrentFile, TorrentItem, TransmissionSettings, TransmissionState};
use base64::Engine;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub struct TransmissionManager {
    daemon_child: Arc<Mutex<Option<Child>>>,
    session_id: Arc<Mutex<String>>,
    completed_hashes: Arc<Mutex<HashSet<String>>>,
    client: Client,
    config_dir: PathBuf,
}

impl TransmissionManager {
    pub fn new(config_dir: PathBuf) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(6))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            daemon_child: Arc::new(Mutex::new(None)),
            session_id: Arc::new(Mutex::new(String::new())),
            completed_hashes: Arc::new(Mutex::new(HashSet::new())),
            client,
            config_dir,
        }
    }

    pub fn locate_daemon_binary(&self, app: &AppHandle) -> Option<PathBuf> {
        // 1. Bundled inside Tauri resources (Windows x64 CI automatically packages transmission-daemon.exe here!)
        if let Ok(res_dir) = app.path().resource_dir() {
            let candidates = [
                res_dir.join("resources").join("transmission").join("transmission-daemon.exe"),
                res_dir.join("transmission").join("transmission-daemon.exe"),
                res_dir.join("transmission-daemon.exe"),
                res_dir.join("resources").join("transmission").join("transmission-daemon"),
                res_dir.join("transmission").join("transmission-daemon"),
            ];
            for c in candidates {
                if c.exists() {
                    return Some(c);
                }
            }
        }

        // 2. Local dev tree resources
        let dev_candidates = [
            PathBuf::from("src-tauri/resources/transmission/transmission-daemon.exe"),
            PathBuf::from("resources/transmission/transmission-daemon.exe"),
        ];
        for c in dev_candidates {
            if c.exists() {
                return Some(c);
            }
        }

        // 3. System installed Transmission paths (Windows / macOS Homebrew / Linux)
        #[cfg(target_os = "windows")]
        {
            for p in [
                "C:\\Program Files\\Transmission\\transmission-daemon.exe",
                "C:\\Program Files (x86)\\Transmission\\transmission-daemon.exe",
            ] {
                let pb = PathBuf::from(p);
                if pb.exists() {
                    return Some(pb);
                }
            }
        }

        #[cfg(target_os = "macos")]
        {
            for p in [
                "/opt/homebrew/bin/transmission-daemon",
                "/usr/local/bin/transmission-daemon",
                "/Applications/Transmission.app/Contents/MacOS/Transmission",
            ] {
                let pb = PathBuf::from(p);
                if pb.exists() {
                    return Some(pb);
                }
            }
        }

        // 4. Check PATH
        let bin_name = if cfg!(target_os = "windows") {
            "transmission-daemon.exe"
        } else {
            "transmission-daemon"
        };
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(bin_name);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }

        None
    }

    pub fn ensure_daemon_started(
        &self,
        app: &AppHandle,
        settings: &TransmissionSettings,
    ) -> Result<bool, String> {
        if !settings.auto_start {
            return Ok(false);
        }

        // Only auto-spawn if targeting localhost
        if !settings.rpc_url.contains("127.0.0.1") && !settings.rpc_url.contains("localhost") {
            return Ok(false);
        }

        if let Ok(mut guard) = self.daemon_child.lock() {
            if let Some(child) = guard.as_mut() {
                if child.try_wait().ok().flatten().is_none() {
                    return Ok(true); // Already running
                }
            }

            let Some(bin_path) = self.locate_daemon_binary(app) else {
                return Ok(false);
            };

            let dl_dir = PathBuf::from(&settings.download_dir);
            let _ = fs::create_dir_all(&dl_dir);
            let _ = fs::create_dir_all(&self.config_dir);

            let mut cmd = Command::new(&bin_path);
            if let Some(parent) = bin_path.parent() {
                cmd.current_dir(parent);
            }
            cmd.args([
                "-f", // Foreground child so PrimeStation owns its lifecycle cleanly
                "-g",
                &self.config_dir.to_string_lossy(),
                "-w",
                &dl_dir.to_string_lossy(),
                "-p",
                "9091",
                "--no-auth",
                "--allowed",
                "127.0.0.1,::1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x08000000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }

            match cmd.spawn() {
                Ok(child) => {
                    *guard = Some(child);
                    Ok(true)
                }
                Err(e) => Err(format!("Failed to launch transmission-daemon: {}", e)),
            }
        } else {
            Ok(false)
        }
    }

    pub fn shutdown_daemon(&self) {
        if let Ok(mut guard) = self.daemon_child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    pub fn is_daemon_managed(&self) -> bool {
        self.daemon_child
            .lock()
            .ok()
            .map(|mut g| g.as_mut().map(|c| c.try_wait().ok().flatten().is_none()).unwrap_or(false))
            .unwrap_or(false)
    }

    pub async fn rpc_call(
        &self,
        settings: &TransmissionSettings,
        method: &str,
        arguments: Value,
    ) -> Result<Value, String> {
        let body = json!({
            "method": method,
            "arguments": arguments,
        });

        for attempt in 0..2 {
            let sid = self
                .session_id
                .lock()
                .map(|s| s.clone())
                .unwrap_or_default();

            let mut req = self
                .client
                .post(&settings.rpc_url)
                .header("X-Transmission-Session-Id", sid)
                .json(&body);

            if !settings.username.is_empty() {
                req = req.basic_auth(&settings.username, Some(&settings.password));
            }

            let resp = req.send().await.map_err(|e| format!("RPC connection failed: {}", e))?;

            if resp.status().as_u16() == 409 && attempt == 0 {
                if let Some(new_sid) = resp
                    .headers()
                    .get("X-Transmission-Session-Id")
                    .and_then(|v| v.to_str().ok())
                {
                    if let Ok(mut lock) = self.session_id.lock() {
                        *lock = new_sid.to_string();
                    }
                    continue;
                }
            }

            if !resp.status().is_success() {
                return Err(format!("Transmission RPC HTTP {}", resp.status()));
            }

            let payload: Value = resp.json().await.map_err(|e| e.to_string())?;
            let result_str = payload
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or("error");
            if result_str != "success" {
                return Err(format!("Transmission RPC error: {}", result_str));
            }
            return Ok(payload.get("arguments").cloned().unwrap_or_else(|| json!({})));
        }

        Err("Transmission session negotiation failed".to_string())
    }

    pub async fn fetch_state(
        &self,
        app: &AppHandle,
        settings: &TransmissionSettings,
    ) -> (TransmissionState, Vec<String>) {
        let daemon_available = self.locate_daemon_binary(app).is_some();
        let daemon_managed = self.is_daemon_managed();

        let session_res = self.rpc_call(settings, "session-get", json!({})).await;
        let Ok(session) = session_res else {
            let err_msg = session_res.err();
            return (
                TransmissionState {
                    connected: false,
                    daemon_managed,
                    daemon_available,
                    download_dir: settings.download_dir.clone(),
                    error: err_msg,
                    ..Default::default()
                },
                Vec::new(),
            );
        };

        let torrents_res = self
            .rpc_call(
                settings,
                "torrent-get",
                json!({
                    "fields": [
                        "id", "hashString", "name", "status", "percentDone",
                        "totalSize", "downloadedEver", "uploadedEver",
                        "rateDownload", "rateUpload", "eta",
                        "peersConnected", "peersSendingToUs", "peersGettingFromUs",
                        "uploadRatio", "downloadDir", "errorString", "addedDate",
                        "files", "fileStats"
                    ]
                }),
            )
            .await;

        let mut torrents: Vec<TorrentItem> = Vec::new();
        let mut newly_completed_dirs: Vec<String> = Vec::new();

        if let Ok(args) = torrents_res {
            if let Some(arr) = args.get("torrents").and_then(|v| v.as_array()) {
                for t in arr {
                    let files = t
                        .get("files")
                        .and_then(|f| f.as_array())
                        .map(|farr| {
                            farr.iter()
                                .map(|f| TorrentFile {
                                    name: f
                                        .get("name")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    length: f.get("length").and_then(|v| v.as_u64()).unwrap_or(0),
                                    bytes_completed: f
                                        .get("bytesCompleted")
                                        .and_then(|v| v.as_u64())
                                        .unwrap_or(0),
                                })
                                .collect()
                        })
                        .unwrap_or_default();

                    let item = TorrentItem {
                        id: t.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
                        hash_string: t
                            .get("hashString")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        name: t
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Unknown")
                            .to_string(),
                        status: t.get("status").and_then(|v| v.as_i64()).unwrap_or(0),
                        percent_done: t.get("percentDone").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        total_size: t.get("totalSize").and_then(|v| v.as_u64()).unwrap_or(0),
                        downloaded_ever: t
                            .get("downloadedEver")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0),
                        uploaded_ever: t
                            .get("uploadedEver")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0),
                        rate_download: t.get("rateDownload").and_then(|v| v.as_u64()).unwrap_or(0),
                        rate_upload: t.get("rateUpload").and_then(|v| v.as_u64()).unwrap_or(0),
                        eta: t.get("eta").and_then(|v| v.as_i64()).unwrap_or(-1),
                        peers_connected: t
                            .get("peersConnected")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0),
                        peers_sending_to_us: t
                            .get("peersSendingToUs")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0),
                        peers_getting_from_us: t
                            .get("peersGettingFromUs")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0),
                        upload_ratio: t.get("uploadRatio").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        download_dir: t
                            .get("downloadDir")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        error_string: t
                            .get("errorString")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        added_date: t.get("addedDate").and_then(|v| v.as_i64()).unwrap_or(0),
                        files,
                    };

                    if item.percent_done >= 0.9999 && !item.hash_string.is_empty() {
                        if let Ok(mut done_set) = self.completed_hashes.lock() {
                            if done_set.insert(item.hash_string.clone())
                                && !item.download_dir.is_empty()
                            {
                                newly_completed_dirs.push(item.download_dir.clone());
                            }
                        }
                    }

                    torrents.push(item);
                }
            }
        }

        // Newest torrents first
        torrents.sort_by(|a, b| b.added_date.cmp(&a.added_date));

        let download_speed: u64 = torrents.iter().map(|t| t.rate_download).sum();
        let upload_speed: u64 = torrents.iter().map(|t| t.rate_upload).sum();
        let active_count = torrents.iter().filter(|t| t.status != 0).count();
        let paused_count = torrents.iter().filter(|t| t.status == 0).count();

        let state = TransmissionState {
            connected: true,
            daemon_managed,
            daemon_available,
            version: session
                .get("version")
                .and_then(|v| v.as_str())
                .unwrap_or("Transmission")
                .to_string(),
            download_speed,
            upload_speed,
            active_count,
            paused_count,
            alt_speed_enabled: session
                .get("alt-speed-enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            download_dir: session
                .get("download-dir")
                .and_then(|v| v.as_str())
                .unwrap_or(&settings.download_dir)
                .to_string(),
            error: None,
            torrents,
        };

        (state, newly_completed_dirs)
    }

    pub async fn add_magnet(
        &self,
        settings: &TransmissionSettings,
        magnet_or_url: &str,
        download_dir: Option<String>,
    ) -> Result<Value, String> {
        let mut args = json!({
            "filename": magnet_or_url.trim()
        });
        if let Some(dir) = download_dir.filter(|d| !d.trim().is_empty()) {
            let _ = fs::create_dir_all(&dir);
            args["download-dir"] = json!(dir);
        }
        self.rpc_call(settings, "torrent-add", args).await
    }

    pub async fn add_torrent_file(
        &self,
        settings: &TransmissionSettings,
        file_path: &Path,
        download_dir: Option<String>,
    ) -> Result<Value, String> {
        let bytes = fs::read(file_path).map_err(|e| e.to_string())?;
        let metainfo = base64::engine::general_purpose::STANDARD.encode(bytes);
        let mut args = json!({
            "metainfo": metainfo
        });
        if let Some(dir) = download_dir.filter(|d| !d.trim().is_empty()) {
            let _ = fs::create_dir_all(&dir);
            args["download-dir"] = json!(dir);
        }
        self.rpc_call(settings, "torrent-add", args).await
    }

    pub async fn control_torrent(
        &self,
        settings: &TransmissionSettings,
        id: i64,
        action: &str,
        delete_local_data: bool,
    ) -> Result<(), String> {
        match action {
            "start" => {
                self.rpc_call(settings, "torrent-start", json!({ "ids": [id] }))
                    .await?;
            }
            "start-now" => {
                self.rpc_call(settings, "torrent-start-now", json!({ "ids": [id] }))
                    .await?;
            }
            "stop" => {
                self.rpc_call(settings, "torrent-stop", json!({ "ids": [id] }))
                    .await?;
            }
            "verify" => {
                self.rpc_call(settings, "torrent-verify", json!({ "ids": [id] }))
                    .await?;
            }
            "remove" => {
                self.rpc_call(
                    settings,
                    "torrent-remove",
                    json!({ "ids": [id], "delete-local-data": delete_local_data }),
                )
                .await?;
            }
            "start-all" => {
                self.rpc_call(settings, "torrent-start", json!({})).await?;
            }
            "stop-all" => {
                self.rpc_call(settings, "torrent-stop", json!({})).await?;
            }
            _ => return Err(format!("Unknown torrent action: {}", action)),
        }
        Ok(())
    }

    pub async fn set_session_options(
        &self,
        settings: &TransmissionSettings,
        alt_speed_enabled: Option<bool>,
        download_dir: Option<String>,
    ) -> Result<(), String> {
        let mut args = serde_json::Map::new();
        if let Some(alt) = alt_speed_enabled {
            args.insert("alt-speed-enabled".into(), json!(alt));
        }
        if let Some(dir) = download_dir {
            let _ = fs::create_dir_all(&dir);
            args.insert("download-dir".into(), json!(dir));
        }
        self.rpc_call(settings, "session-set", Value::Object(args))
            .await?;
        Ok(())
    }
}
