use crate::models::{
    TorrentFile, TorrentInspectFile, TorrentInspectInfo, TorrentItem, TransmissionSettings,
    TransmissionState,
};
use base64::Engine;
use librqbit::{
    api::TorrentIdOrHash, generate_azereus_style, limits::LimitsConfig, AddTorrent,
    AddTorrentOptions, DhtSessionConfig, ListenerMode, ListenerOptions, Session, SessionOptions,
    SessionPersistenceConfig, TorrentStatsState,
};
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex as AsyncMutex;

const PEER_CLIENT_NAME: &str = "PrimeStation 1.1.0";
const PEER_ID_PREFIX_LABEL: &str = "-PS1100- (PrimeStation 1.1.0)";

pub struct TransmissionManager {
    session: AsyncMutex<Option<Arc<Session>>>,
    session_dir: PathBuf,
    queue_order_path: PathBuf,
    queue_order: Arc<Mutex<Vec<String>>>,
    rpc_session_id: Arc<Mutex<String>>,
    completed_hashes: Arc<Mutex<HashSet<String>>>,
    paused_for_game_ids: Arc<Mutex<Vec<usize>>>,
    paused_for_game_active: Arc<AtomicBool>,
    suspended_for_iso: Arc<AtomicBool>,
    last_cached_state: Arc<Mutex<Option<TransmissionState>>>,
    client: Client,
    alt_speed_flag: Arc<Mutex<bool>>,
}

impl TransmissionManager {
    pub fn new(config_dir: PathBuf) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent(PEER_CLIENT_NAME)
            .build()
            .unwrap_or_else(|_| Client::new());

        let session_dir = config_dir.join("primetorrent-session");
        let queue_order_path = config_dir.join("queue_order.json");
        let _ = fs::create_dir_all(&session_dir);

        let initial_order: Vec<String> = fs::read_to_string(&queue_order_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        Self {
            session: AsyncMutex::new(None),
            session_dir,
            queue_order_path,
            queue_order: Arc::new(Mutex::new(initial_order)),
            rpc_session_id: Arc::new(Mutex::new(String::new())),
            completed_hashes: Arc::new(Mutex::new(HashSet::new())),
            paused_for_game_ids: Arc::new(Mutex::new(Vec::new())),
            paused_for_game_active: Arc::new(AtomicBool::new(false)),
            suspended_for_iso: Arc::new(AtomicBool::new(false)),
            last_cached_state: Arc::new(Mutex::new(None)),
            client,
            alt_speed_flag: Arc::new(Mutex::new(false)),
        }
    }

    /// Cleanly suspends the built-in librqbit session and drops ALL OS file handles
    /// so Windows `Mount-DiskImage` NEVER fails with `HRESULT 0x80070020` (file in use by another process)!
    pub async fn suspend_for_iso(&self, settings: &TransmissionSettings) {
        self.suspended_for_iso.store(true, Ordering::SeqCst);
        crate::logger::info(
            "torrent",
            "Suspending PrimeTorrent engine to release ALL OS file handles for ISO mount...",
        );
        if settings.engine_mode == "external_rpc" {
            let _ = self
                .rpc_call(settings, "torrent-stop", serde_json::json!({}))
                .await;
            return;
        }
        let old = {
            let mut guard = self.session.lock().await;
            guard.take()
        };
        if let Some(sess) = old {
            sess.stop().await;
            drop(sess);
            crate::logger::info("torrent", "PrimeTorrent session stopped & ISO file handles released cleanly");
        }
    }

    /// Resumes PrimeTorrent cleanly from fastresume after the ISO is unmounted (or if mount failed).
    pub async fn resume_after_iso(&self, settings: &TransmissionSettings) {
        if !self.suspended_for_iso.swap(false, Ordering::SeqCst) {
            return;
        }
        crate::logger::info("torrent", "Resuming PrimeTorrent engine after ISO unmount");
        if settings.engine_mode == "external_rpc" {
            let _ = self
                .rpc_call(settings, "torrent-start", serde_json::json!({}))
                .await;
            return;
        }
        if self.has_persisted_torrents() {
            let _ = self.ensure_builtin_session(settings).await;
        }
    }

    fn save_queue_order(&self, order: &[String]) {
        if let Ok(json) = serde_json::to_string_pretty(order) {
            let _ = fs::write(&self.queue_order_path, json);
        }
    }

    pub fn move_queue_order(&self, hash: &str, direction: &str) -> Result<(), String> {
        let mut order = self.queue_order.lock().map_err(|e| e.to_string())?;
        let Some(pos) = order.iter().position(|h| h == hash) else {
            return Ok(());
        };
        match direction {
            "up" if pos > 0 => {
                order.swap(pos, pos - 1);
            }
            "down" if pos + 1 < order.len() => {
                order.swap(pos, pos + 1);
            }
            "top" if pos > 0 => {
                let item = order.remove(pos);
                order.insert(0, item);
            }
            "bottom" if pos + 1 < order.len() => {
                let item = order.remove(pos);
                order.push(item);
            }
            _ => {}
        }
        self.save_queue_order(&order);
        Ok(())
    }

    fn build_session_options(&self, settings: &TransmissionSettings) -> SessionOptions {
        let peer_id = generate_azereus_style(*b"PS", (1, 0, 0, 0));

        let listen_addr: SocketAddr = if settings.ipv4_only {
            (Ipv4Addr::UNSPECIFIED, settings.listen_port).into()
        } else {
            (Ipv6Addr::UNSPECIFIED, settings.listen_port).into()
        };

        let listener = ListenerOptions {
            mode: if settings.enable_utp {
                ListenerMode::TcpAndUtp
            } else {
                ListenerMode::TcpOnly
            },
            listen_addr,
            enable_upnp_port_forwarding: settings.enable_upnp,
            ipv4_only: settings.ipv4_only,
            ..Default::default()
        };

        let alt_on = self.alt_speed_flag.lock().map(|g| *g).unwrap_or(false);
        let dl_kbps = if alt_on && settings.max_download_kbps == 0 {
            2048
        } else if alt_on {
            (settings.max_download_kbps / 3).max(256)
        } else {
            settings.max_download_kbps
        };
        let ul_kbps = if alt_on && settings.max_upload_kbps == 0 {
            512
        } else if alt_on {
            (settings.max_upload_kbps / 3).max(128)
        } else {
            settings.max_upload_kbps
        };

        let download_bps = NonZeroU32::new(dl_kbps.saturating_mul(1024));
        let upload_bps = NonZeroU32::new(ul_kbps.saturating_mul(1024));

        SessionOptions {
            dht: if settings.enable_dht {
                Some(DhtSessionConfig::default())
            } else {
                None
            },
            fastresume: true,
            persistence: Some(SessionPersistenceConfig::Json {
                folder: Some(self.session_dir.clone()),
            }),
            peer_id: Some(peer_id),
            listen: Some(listener),
            ratelimits: LimitsConfig {
                download_bps,
                upload_bps,
            },
            peer_limit: Some(settings.peer_limit.clamp(10, 500)),
            runtime_worker_threads: Some(settings.worker_threads.clamp(1, 32)),
            concurrent_init_limit: Some(settings.concurrent_init_limit.clamp(1, 16)),
            disable_local_service_discovery: !settings.enable_lsd,
            ipv4_only: settings.ipv4_only,
            client_name_and_version: Some(PEER_CLIENT_NAME.to_string()),
            ..Default::default()
        }
    }

    pub async fn ensure_builtin_session(
        &self,
        settings: &TransmissionSettings,
    ) -> Result<Arc<Session>, String> {
        let mut guard = self.session.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Ok(Arc::clone(existing));
        }

        let dl_dir = PathBuf::from(&settings.download_dir);
        let _ = fs::create_dir_all(&dl_dir);
        let _ = fs::create_dir_all(&self.session_dir);

        crate::logger::info(
            "torrent",
            &format!(
                "Starting PrimeTorrent session (dir={}, port={}, peers={}, dht={}, utp={})",
                dl_dir.display(),
                settings.listen_port,
                settings.peer_limit,
                settings.enable_dht,
                settings.enable_utp
            ),
        );

        let opts = self.build_session_options(settings);
        let sess = Session::new_with_opts(dl_dir, opts)
            .await
            .map_err(|e| {
                let msg = format!("Failed to start PrimeStation Torrent Engine: {}", e);
                crate::logger::error("torrent", &msg);
                msg
            })?;

        crate::logger::info("torrent", "PrimeTorrent session started cleanly");
        *guard = Some(Arc::clone(&sess));
        Ok(sess)
    }

    pub async fn reconfigure_session(&self, settings: &TransmissionSettings) -> Result<(), String> {
        {
            let mut guard = self.session.lock().await;
            if let Some(old) = guard.take() {
                old.stop().await;
            }
        }
        if settings.engine_mode == "builtin" {
            let _ = self.ensure_builtin_session(settings).await?;
        }
        Ok(())
    }

    pub fn is_paused_for_game(&self) -> bool {
        self.paused_for_game_active.load(Ordering::SeqCst)
    }

    pub fn is_suspended_for_iso(&self) -> bool {
        self.suspended_for_iso.load(Ordering::SeqCst)
    }

    pub async fn pause_active_for_game(&self, settings: &TransmissionSettings) {
        self.paused_for_game_active.store(true, Ordering::SeqCst);
        if settings.engine_mode == "external_rpc" {
            let _ = self
                .rpc_call(settings, "torrent-stop", serde_json::json!({}))
                .await;
            return;
        }
        let guard = self.session.lock().await;
        let Some(sess) = guard.as_ref() else {
            return;
        };
        let active: Vec<(usize, _)> = sess.with_torrents(|iter| {
            iter.filter_map(|(id, h)| {
                let st = h.stats();
                if matches!(
                    st.state,
                    TorrentStatsState::Live | TorrentStatsState::Initializing { paused: false }
                ) {
                    Some((id, h.clone()))
                } else {
                    None
                }
            })
            .collect()
        });
        let mut paused_ids = Vec::new();
        for (id, h) in active {
            if sess.pause(&h).await.is_ok() {
                paused_ids.push(id);
            }
        }
        if !paused_ids.is_empty() {
            if let Ok(mut lock) = self.paused_for_game_ids.lock() {
                for id in paused_ids {
                    if !lock.contains(&id) {
                        lock.push(id);
                    }
                }
            }
        }
    }

    pub async fn resume_paused_for_game(&self, settings: &TransmissionSettings) {
        self.paused_for_game_active.store(false, Ordering::SeqCst);
        let ids: Vec<usize> = self
            .paused_for_game_ids
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default();
        if settings.engine_mode == "external_rpc" {
            let _ = self
                .rpc_call(settings, "torrent-start", serde_json::json!({}))
                .await;
            return;
        }
        if ids.is_empty() {
            return;
        }
        let guard = self.session.lock().await;
        let Some(sess) = guard.as_ref() else {
            return;
        };
        for id in ids {
            if let Some(handle) = sess.get(TorrentIdOrHash::Id(id)) {
                let _ = sess.unpause(&handle).await;
            }
        }
    }

    pub fn shutdown_daemon(&self) {
        if let Ok(mut guard) = self.session.try_lock() {
            if let Some(sess) = guard.take() {
                let _ = std::thread::spawn(move || {
                    if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        rt.block_on(async {
                            sess.stop().await;
                        });
                    }
                });
            }
        }
    }

    /// Returns true if persisted torrents exist on disk so we only boot the heavy DHT/BitTorrent
    /// network engine when the user actually has torrents (prevents idle UDP/NAT table exhaustion!).
    fn has_persisted_torrents(&self) -> bool {
        let session_json = self.session_dir.join("session.json");
        if let Ok(raw) = fs::read_to_string(&session_json) {
            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                if let Some(obj) = v.get("torrents").and_then(|t| t.as_object()) {
                    return !obj.is_empty();
                }
            }
        }
        false
    }

    pub async fn fetch_state(
        &self,
        app: &AppHandle,
        settings: &TransmissionSettings,
    ) -> (TransmissionState, Vec<String>) {
        if settings.engine_mode == "external_rpc" {
            return self.fetch_external_rpc_state(app, settings).await;
        }

        // While an ISO is mounted, keep librqbit stopped so it NEVER re-locks the mounted .iso file!
        if self.suspended_for_iso.load(Ordering::SeqCst) {
            if let Ok(guard) = self.last_cached_state.lock() {
                if let Some(mut cached) = guard.clone() {
                    cached.download_speed = 0;
                    cached.upload_speed = 0;
                    cached.active_count = 0;
                    for t in &mut cached.torrents {
                        t.status = 0;
                        t.rate_download = 0;
                        t.rate_upload = 0;
                    }
                    return (cached, Vec::new());
                }
            }
            return (
                TransmissionState {
                    connected: true,
                    daemon_managed: true,
                    daemon_available: true,
                    engine_name: "PrimeStation BitTorrent".into(),
                    peer_identity: PEER_ID_PREFIX_LABEL.into(),
                    version: PEER_CLIENT_NAME.into(),
                    download_dir: settings.download_dir.clone(),
                    listen_port: settings.listen_port,
                    dht_enabled: settings.enable_dht,
                    peer_limit: settings.peer_limit,
                    max_active_torrents: settings.max_active_torrents,
                    worker_threads: settings.worker_threads,
                    error: None,
                    ..Default::default()
                },
                Vec::new(),
            );
        }

        // CRITICAL STABILITY FIX:
        // Do NOT spin up librqbit DHT/uTP/UPnP sockets in the background if the session isn't running
        // AND there are 0 persisted torrents! This prevents home router NAT/conntrack exhaustion!
        let existing_sess = self.session.lock().await.clone();
        let sess = match existing_sess {
            Some(s) => s,
            None => {
                if !self.has_persisted_torrents() {
                    return (
                        TransmissionState {
                            connected: true,
                            daemon_managed: true,
                            daemon_available: true,
                            engine_name: "PrimeStation BitTorrent".into(),
                            peer_identity: PEER_ID_PREFIX_LABEL.into(),
                            version: PEER_CLIENT_NAME.into(),
                            download_dir: settings.download_dir.clone(),
                            listen_port: settings.listen_port,
                            dht_enabled: settings.enable_dht,
                            peer_limit: settings.peer_limit,
                            max_active_torrents: settings.max_active_torrents,
                            worker_threads: settings.worker_threads,
                            error: None,
                            ..Default::default()
                        },
                        Vec::new(),
                    );
                }
                match self.ensure_builtin_session(settings).await {
                    Ok(s) => s,
                    Err(err) => {
                        return (
                            TransmissionState {
                                connected: false,
                                daemon_managed: true,
                                daemon_available: true,
                                engine_name: "PrimeStation BitTorrent".into(),
                                peer_identity: PEER_ID_PREFIX_LABEL.into(),
                                version: PEER_CLIENT_NAME.into(),
                                download_dir: settings.download_dir.clone(),
                                listen_port: settings.listen_port,
                                dht_enabled: settings.enable_dht,
                                peer_limit: settings.peer_limit,
                                max_active_torrents: settings.max_active_torrents,
                                worker_threads: settings.worker_threads,
                                error: Some(err),
                                ..Default::default()
                            },
                            Vec::new(),
                        );
                    }
                }
            }
        };

        let default_dl = settings.download_dir.clone();

        let (mut torrents, newly_completed_dirs, newly_completed_names) = sess.with_torrents(|iter| {
            let mut torrents: Vec<TorrentItem> = Vec::new();
            let mut newly_completed_dirs: Vec<String> = Vec::new();
            let mut newly_completed_names: Vec<String> = Vec::new();

            for (id, handle) in iter {
                let stats = handle.stats();
                let hash_string = handle.info_hash().as_string();
                let name = handle
                    .name()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("Torrent #{}", id));

                let total_size = stats.total_bytes;
                let downloaded_ever = stats.progress_bytes;
                let uploaded_ever = stats.uploaded_bytes;
                let percent_done = if stats.finished {
                    1.0
                } else if total_size > 0 {
                    (downloaded_ever as f64 / total_size as f64).clamp(0.0, 1.0)
                } else {
                    0.0
                };

                let status: i64 = match stats.state {
                    TorrentStatsState::Paused => 0,
                    TorrentStatsState::Initializing { paused } => {
                        if paused {
                            0
                        } else {
                            2
                        }
                    }
                    TorrentStatsState::Live => {
                        if stats.finished {
                            6
                        } else {
                            4
                        }
                    }
                    TorrentStatsState::Error => 0,
                };

                let (rate_download, rate_upload, eta, peers_connected, peers_seeders) =
                    if let Some(live) = &stats.live {
                        let dl = live.download_speed.as_bytes();
                        let ul = live.upload_speed.as_bytes();
                        let eta_secs = if dl > 0 && total_size > downloaded_ever {
                            ((total_size - downloaded_ever) / dl) as i64
                        } else {
                            -1
                        };
                        let p_live = live.snapshot.peer_stats.live as i64;
                        let p_seeders = live.snapshot.peer_stats.live_seeders as i64;
                        (dl, ul, eta_secs, p_live, p_seeders)
                    } else {
                        (0, 0, -1, 0, 0)
                    };

                let upload_ratio = if downloaded_ever > 0 {
                    uploaded_ever as f64 / downloaded_ever as f64
                } else {
                    0.0
                };

                let files: Vec<TorrentFile> = handle
                    .with_metadata(|meta| {
                        meta.file_infos
                            .iter()
                            .enumerate()
                            .map(|(i, f)| TorrentFile {
                                name: f.relative_filename.to_string_lossy().to_string(),
                                length: f.len,
                                bytes_completed: stats.file_progress.get(i).copied().unwrap_or(0),
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                let torrent_dir = {
                    let out = handle.output_folder().to_string_lossy().to_string();
                    if out.trim().is_empty() {
                        default_dl.clone()
                    } else {
                        out
                    }
                };

                let item = TorrentItem {
                    id: id as i64,
                    hash_string: hash_string.clone(),
                    name: name.clone(),
                    status,
                    percent_done,
                    total_size,
                    downloaded_ever,
                    uploaded_ever,
                    rate_download,
                    rate_upload,
                    eta,
                    peers_connected,
                    peers_sending_to_us: peers_seeders,
                    peers_getting_from_us: (peers_connected - peers_seeders).max(0),
                    upload_ratio,
                    download_dir: torrent_dir.clone(),
                    error_string: stats.error.unwrap_or_default(),
                    added_date: id as i64,
                    files,
                };

                if stats.finished && !hash_string.is_empty() {
                    if let Ok(mut done_set) = self.completed_hashes.lock() {
                        if done_set.insert(hash_string) {
                            newly_completed_names.push(name);
                            if !torrent_dir.is_empty() {
                                newly_completed_dirs.push(torrent_dir);
                            }
                        }
                    }
                }

                torrents.push(item);
            }
            (torrents, newly_completed_dirs, newly_completed_names)
        });

        // Notify frontend overlay immediately when any torrent finishes downloading
        for name in newly_completed_names {
            let _ = app.emit("torrent-completed", name);
        }

        // Sync persistent queue_order and sort torrents by user's priority order
        let rank_map: HashMap<String, usize> = {
            if let Ok(mut order) = self.queue_order.lock() {
                let live_hashes: HashSet<String> =
                    torrents.iter().map(|t| t.hash_string.clone()).collect();
                let mut changed = false;
                let before_len = order.len();
                order.retain(|h| live_hashes.contains(h));
                if order.len() != before_len {
                    changed = true;
                }
                for t in &torrents {
                    if !t.hash_string.is_empty() && !order.contains(&t.hash_string) {
                        order.push(t.hash_string.clone());
                        changed = true;
                    }
                }
                if changed {
                    self.save_queue_order(&order);
                }
                order
                    .iter()
                    .enumerate()
                    .map(|(i, h)| (h.clone(), i))
                    .collect()
            } else {
                HashMap::new()
            }
        };

        torrents.sort_by_key(|t| {
            rank_map
                .get(&t.hash_string)
                .copied()
                .unwrap_or(usize::MAX)
        });

        // Enforce max_active_torrents limit cleanly in queue order (only pauses excess active downloads)
        if settings.max_active_torrents > 0 {
            let active_downloading: Vec<usize> = torrents
                .iter()
                .filter(|t| t.status == 4 || t.status == 2)
                .map(|t| t.id as usize)
                .collect();
            if active_downloading.len() > settings.max_active_torrents {
                for excess_id in active_downloading.into_iter().skip(settings.max_active_torrents) {
                    if let Some(handle) = sess.get(TorrentIdOrHash::Id(excess_id)) {
                        let _ = sess.pause(&handle).await;
                    }
                }
            }
        }

        let download_speed: u64 = torrents.iter().map(|t| t.rate_download).sum();
        let upload_speed: u64 = torrents.iter().map(|t| t.rate_upload).sum();
        let active_count = torrents.iter().filter(|t| t.status != 0).count();
        let paused_count = torrents.iter().filter(|t| t.status == 0).count();
        let alt_speed = self.alt_speed_flag.lock().map(|g| *g).unwrap_or(false);

        let state = TransmissionState {
            connected: true,
            daemon_managed: true,
            daemon_available: true,
            engine_name: "PrimeStation BitTorrent".into(),
            peer_identity: PEER_ID_PREFIX_LABEL.into(),
            version: PEER_CLIENT_NAME.into(),
            download_speed,
            upload_speed,
            active_count,
            paused_count,
            alt_speed_enabled: alt_speed,
            download_dir: settings.download_dir.clone(),
            listen_port: settings.listen_port,
            dht_enabled: settings.enable_dht,
            peer_limit: settings.peer_limit,
            max_active_torrents: settings.max_active_torrents,
            worker_threads: settings.worker_threads,
            error: None,
            torrents,
        };

        if let Ok(mut cached) = self.last_cached_state.lock() {
            *cached = Some(state.clone());
        }

        (state, newly_completed_dirs)
    }

    /// Checks whether `iso_path` belongs to any tracked torrent that has NOT yet reached 100%
    /// completion (`percent_done < 0.9999`). Used to block mounting partial/corrupt ISO files!
    pub fn find_incomplete_torrent_for_iso(&self, iso_path: &str) -> Option<(String, f64)> {
        let guard = self.last_cached_state.lock().ok()?;
        let st = guard.as_ref()?;
        let target_norm = normalize_path_key(iso_path);
        if target_norm.is_empty() {
            return None;
        }
        for t in &st.torrents {
            if t.percent_done >= 0.9999 {
                continue;
            }
            if torrent_owns_iso_path(t, &target_norm) {
                return Some((t.name.clone(), (t.percent_done * 100.0).clamp(0.0, 99.9)));
            }
        }
        None
    }

    pub async fn add_magnet(
        &self,
        settings: &TransmissionSettings,
        magnet_or_url: &str,
        download_dir: Option<String>,
    ) -> Result<(), String> {
        self.suspended_for_iso.store(false, Ordering::SeqCst);
        let base_dir = download_dir
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| settings.download_dir.clone());
        let folder_label = extract_magnet_folder_name(magnet_or_url);
        let per_torrent_dir = build_torrent_subfolder_path(&base_dir, &folder_label, false);
        let _ = fs::create_dir_all(&per_torrent_dir);

        if settings.engine_mode == "external_rpc" {
            let mut args = json!({ "filename": magnet_or_url.trim() });
            if !per_torrent_dir.trim().is_empty() {
                args["download-dir"] = json!(per_torrent_dir);
            }
            self.rpc_call(settings, "torrent-add", args).await?;
            return Ok(());
        }

        let sess = self.ensure_builtin_session(settings).await?;
        let opts = AddTorrentOptions {
            overwrite: true,
            output_folder: if per_torrent_dir.trim().is_empty() {
                None
            } else {
                Some(per_torrent_dir)
            },
            ..Default::default()
        };
        sess.add_torrent(AddTorrent::from_url(magnet_or_url.trim()), Some(opts))
            .await
            .map_err(|e| format!("Failed to add magnet/URL: {}", e))?;
        Ok(())
    }

    pub async fn add_torrent_file(
        &self,
        settings: &TransmissionSettings,
        file_path: &Path,
        download_dir: Option<String>,
        only_files: Option<Vec<usize>>,
    ) -> Result<(), String> {
        self.suspended_for_iso.store(false, Ordering::SeqCst);
        let bytes = fs::read(file_path).map_err(|e| e.to_string())?;
        let selected_files = only_files.filter(|v| !v.is_empty());
        let inspected = inspect_torrent_bytes(&bytes).ok();

        let base_dir = download_dir
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| settings.download_dir.clone());
        let (torrent_name, is_single_file) = match &inspected {
            Some(info) => (info.name.clone(), info.files.len() <= 1),
            None => (
                file_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Torrent")
                    .to_string(),
                false,
            ),
        };
        let per_torrent_dir =
            build_torrent_subfolder_path(&base_dir, &torrent_name, is_single_file);
        let _ = fs::create_dir_all(&per_torrent_dir);

        crate::logger::info(
            "torrent",
            &format!(
                "Adding .torrent file '{}' -> subfolder='{}', only_files={:?}",
                file_path.display(),
                per_torrent_dir,
                selected_files.as_ref().map(|v| v.len())
            ),
        );

        if settings.engine_mode == "external_rpc" {
            let metainfo = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let mut args = json!({ "metainfo": metainfo });
            if !per_torrent_dir.trim().is_empty() {
                args["download-dir"] = json!(per_torrent_dir);
            }
            if let Some(ref wanted) = selected_files {
                if let Some(ref info) = inspected {
                    let wanted_set: HashSet<usize> = wanted.iter().copied().collect();
                    let unwanted: Vec<usize> = info
                        .files
                        .iter()
                        .map(|f| f.index)
                        .filter(|i| !wanted_set.contains(i))
                        .collect();
                    if !unwanted.is_empty() {
                        args["files-unwanted"] = json!(unwanted);
                    }
                }
            }
            self.rpc_call(settings, "torrent-add", args).await?;
            return Ok(());
        }

        let sess = self.ensure_builtin_session(settings).await?;
        let opts = AddTorrentOptions {
            overwrite: true,
            output_folder: if per_torrent_dir.trim().is_empty() {
                None
            } else {
                Some(per_torrent_dir)
            },
            only_files: selected_files,
            ..Default::default()
        };
        sess.add_torrent(AddTorrent::from_bytes(bytes), Some(opts))
            .await
            .map_err(|e| format!("Failed to add .torrent file: {}", e))?;
        Ok(())
    }

    pub async fn control_torrent(
        &self,
        settings: &TransmissionSettings,
        id: i64,
        action: &str,
        delete_local_data: bool,
    ) -> Result<(), String> {
        // Snapshot cached metadata for this torrent BEFORE touching the engine (works even while
        // `suspended_for_iso` is true or if librqbit renumbered IDs after a suspend/restart!)
        let cached_item: Option<TorrentItem> = self.last_cached_state.lock().ok().and_then(|g| {
            g.as_ref()
                .and_then(|st| st.torrents.iter().find(|t| t.id == id).cloned())
        });

        if settings.engine_mode == "external_rpc" {
            if action == "remove" {
                if let Some(ref item) = cached_item {
                    let (iso_paths, folders) = collect_torrent_iso_targets(item, settings);
                    let _ = tokio::task::spawn_blocking(move || {
                        crate::iso::unmount_isos_for_paths(&iso_paths, &folders)
                    })
                    .await;
                }
            }
            return self
                .control_external_rpc(settings, id, action, delete_local_data)
                .await;
        }

        if matches!(action, "start" | "start-now" | "start-all" | "remove") {
            self.suspended_for_iso.store(false, Ordering::SeqCst);
        }

        if action == "remove" {
            return self
                .remove_builtin_torrent(settings, id, cached_item, delete_local_data)
                .await;
        }

        let sess = self.ensure_builtin_session(settings).await?;
        let target_hash = cached_item
            .as_ref()
            .map(|c| c.hash_string.clone())
            .unwrap_or_default();

        let resolve_handle = |sess: &Arc<Session>| -> Option<Arc<librqbit::ManagedTorrent>> {
            if let Some(h) = sess.get(TorrentIdOrHash::Id(id as usize)) {
                if target_hash.is_empty()
                    || h.info_hash().as_string().eq_ignore_ascii_case(&target_hash)
                {
                    return Some(h);
                }
            }
            if !target_hash.is_empty() {
                return sess.with_torrents(|iter| {
                    for (_, h) in iter {
                        if h.info_hash().as_string().eq_ignore_ascii_case(&target_hash) {
                            return Some(h.clone());
                        }
                    }
                    None
                });
            }
            sess.get(TorrentIdOrHash::Id(id as usize))
        };

        match action {
            "start" | "start-now" => {
                if let Some(handle) = resolve_handle(&sess) {
                    sess.unpause(&handle).await.map_err(|e| e.to_string())?;
                }
            }
            "stop" => {
                if let Some(handle) = resolve_handle(&sess) {
                    sess.pause(&handle).await.map_err(|e| e.to_string())?;
                }
            }
            "verify" => {
                if let Some(handle) = resolve_handle(&sess) {
                    let _ = sess.pause(&handle).await;
                    sess.unpause(&handle).await.map_err(|e| e.to_string())?;
                }
            }
            "start-all" => {
                let handles: Vec<_> = sess.with_torrents(|it| it.map(|(_, h)| h.clone()).collect());
                for h in handles {
                    let _ = sess.unpause(&h).await;
                }
            }
            "stop-all" => {
                let handles: Vec<_> = sess.with_torrents(|it| it.map(|(_, h)| h.clone()).collect());
                for h in handles {
                    let _ = sess.pause(&h).await;
                }
            }
            _ => return Err(format!("Unknown torrent action: {}", action)),
        }
        Ok(())
    }

    /// Bulletproof, idempotent torrent removal:
    /// 1. Resolves the torrent by ID OR info-hash (never fails with "torrent with id 0 did not exist"
    ///    after ISO suspend/resume or ID renumbering!).
    /// 2. Automatically dismounts ANY mounted `.iso` belonging to this torrent BEFORE deleting files.
    /// 3. Deletes from librqbit + persistence DB AND verifies/cleans up any leftover local files on disk.
    /// 4. Immediately purges `last_cached_state`, `queue_order`, and `completed_hashes`.
    async fn remove_builtin_torrent(
        &self,
        settings: &TransmissionSettings,
        id: i64,
        cached_item: Option<TorrentItem>,
        delete_local_data: bool,
    ) -> Result<(), String> {
        let cached_hash = cached_item
            .as_ref()
            .map(|c| c.hash_string.clone())
            .unwrap_or_default();

        crate::logger::info(
            "torrent",
            &format!(
                "Removing torrent id={} hash='{}' delete_local_data={}",
                id, cached_hash, delete_local_data
            ),
        );

        // Obtain session only if already running OR persisted torrents exist
        let existing_sess = self.session.lock().await.clone();
        let sess_opt = match existing_sess {
            Some(s) => Some(s),
            None if self.has_persisted_torrents() => self.ensure_builtin_session(settings).await.ok(),
            None => None,
        };

        // Find live torrent ID + real output_folder + file paths (matching by ID or info-hash!)
        let mut live_id: Option<usize> = None;
        let mut resolved_hash = cached_hash.clone();
        let mut base_dirs: Vec<PathBuf> = Vec::new();
        let mut rel_files: Vec<String> = Vec::new();
        let mut iso_paths: Vec<PathBuf> = Vec::new();
        let mut folder_prefixes: Vec<PathBuf> = Vec::new();

        if let Some(ref sess) = sess_opt {
            let found = sess.with_torrents(|iter| {
                let mut by_id = None;
                let mut by_hash = None;
                for (tid, h) in iter {
                    let h_str = h.info_hash().as_string();
                    if !cached_hash.is_empty() && h_str.eq_ignore_ascii_case(&cached_hash) {
                        by_hash = Some((tid, h.clone()));
                    }
                    if tid as i64 == id {
                        by_id = Some((tid, h.clone()));
                    }
                }
                by_hash.or(by_id)
            });

            if let Some((tid, handle)) = found {
                live_id = Some(tid);
                resolved_hash = handle.info_hash().as_string();
                let out_dir = handle.output_folder().to_path_buf();
                if !out_dir.as_os_str().is_empty() {
                    base_dirs.push(out_dir.clone());
                }
                if let Ok(files) = handle.with_metadata(|meta| {
                    meta.file_infos
                        .iter()
                        .map(|f| f.relative_filename.to_string_lossy().to_string())
                        .collect::<Vec<_>>()
                }) {
                    for rf in files {
                        if !rf.is_empty() {
                            let full = out_dir.join(&rf);
                            if rf.to_lowercase().ends_with(".iso") {
                                iso_paths.push(full);
                            }
                            rel_files.push(rf);
                        }
                    }
                }
                if let Some(tname) = handle.name().filter(|s| !s.trim().is_empty()) {
                    let sub = out_dir.join(tname);
                    if sub.is_dir() {
                        folder_prefixes.push(sub);
                    }
                }
            }
        }

        // Merge cached metadata as well (critical when torrent was suspended for ISO or already deleted from DB!)
        if let Some(ref item) = cached_item {
            let (c_isos, c_folders) = collect_torrent_iso_targets(item, settings);
            for p in c_isos {
                if !iso_paths.contains(&p) {
                    iso_paths.push(p);
                }
            }
            for f in c_folders {
                if !folder_prefixes.contains(&f) {
                    folder_prefixes.push(f);
                }
            }
            if !item.download_dir.trim().is_empty() {
                let d = PathBuf::from(&item.download_dir);
                if !base_dirs.contains(&d) {
                    base_dirs.push(d);
                }
            }
            for f in &item.files {
                if !f.name.is_empty() && !rel_files.contains(&f.name) {
                    rel_files.push(f.name.clone());
                }
            }
        }
        if !settings.download_dir.trim().is_empty() {
            let d = PathBuf::from(&settings.download_dir);
            if !base_dirs.contains(&d) {
                base_dirs.push(d);
            }
        }

        // 1. AUTO-UNMOUNT ANY MOUNTED `.iso` BELONGING TO THIS TORRENT BEFORE DELETING!
        if !iso_paths.is_empty() || !folder_prefixes.is_empty() {
            let iso_clone = iso_paths.clone();
            let dir_clone = folder_prefixes.clone();
            let _ = tokio::task::spawn_blocking(move || {
                crate::iso::unmount_isos_for_paths(&iso_clone, &dir_clone)
            })
            .await;
        }

        // 2. DELETE FROM LIBRQBIT SESSION (idempotent — never fails on stale/already-deleted IDs!)
        if let (Some(sess), Some(tid)) = (&sess_opt, live_id) {
            if let Err(e) = sess.delete(TorrentIdOrHash::Id(tid), delete_local_data).await {
                let msg = e.to_string();
                let lower = msg.to_lowercase();
                if lower.contains("did not exist") || lower.contains("no such torrent") {
                    crate::logger::info(
                        "torrent",
                        &format!("Torrent id={} already absent in librqbit ({}) — continuing cleanup", tid, msg),
                    );
                } else if !delete_local_data {
                    return Err(msg);
                } else {
                    // Torrent entry may have been deleted while file deletion hit a transient OS lock;
                    // continue to our retry-capable disk cleanup below!
                    crate::logger::warn(
                        "torrent",
                        &format!("librqbit delete reported '{}'; proceeding with guaranteed file cleanup", msg),
                    );
                }
            }
        } else {
            crate::logger::info(
                "torrent",
                &format!(
                    "Torrent id={} hash='{}' not present in active session; purging stale cache & leftover files",
                    id, resolved_hash
                ),
            );
        }

        // 3. GUARANTEED LOCAL FILE CLEANUP (handles leftover .iso files that were mounted on an earlier attempt!)
        if delete_local_data && (!rel_files.is_empty() || !iso_paths.is_empty()) {
            let files_to_clean: Vec<PathBuf> = {
                let mut set: Vec<PathBuf> = Vec::new();
                for base in &base_dirs {
                    for rf in &rel_files {
                        let p = base.join(rf);
                        if !set.contains(&p) {
                            set.push(p);
                        }
                    }
                }
                for p in &iso_paths {
                    if !set.contains(p) {
                        set.push(p.clone());
                    }
                }
                set
            };
            let protected_roots: Vec<PathBuf> = {
                // Only protect the user's top-level configured download roots so empty per-torrent
                // subfolders (e.g. D:\Downloads\AwesomeGame-RUNE) ARE cleaned up cleanly on delete!
                let mut roots: Vec<PathBuf> = Vec::new();
                if !settings.download_dir.trim().is_empty() {
                    roots.push(PathBuf::from(&settings.download_dir));
                }
                for d in &settings.download_dirs {
                    if !d.trim().is_empty() {
                        let p = PathBuf::from(d);
                        if !roots.contains(&p) {
                            roots.push(p);
                        }
                    }
                }
                roots
            };

            let _ = tokio::task::spawn_blocking(move || {
                cleanup_torrent_files_with_retry(&files_to_clean, &protected_roots);
            })
            .await;
        }

        // 4. IMMEDIATELY PURGE STALE CACHED STATE, QUEUE ORDER & COMPLETED HASHES
        if let Ok(mut cached) = self.last_cached_state.lock() {
            if let Some(ref mut st) = *cached {
                st.torrents.retain(|t| {
                    let same_id = t.id == id;
                    let same_hash = !resolved_hash.is_empty()
                        && t.hash_string.eq_ignore_ascii_case(&resolved_hash);
                    !(same_id || same_hash)
                });
                st.active_count = st.torrents.iter().filter(|t| t.status != 0).count();
                st.paused_count = st.torrents.iter().filter(|t| t.status == 0).count();
            }
        }
        if !resolved_hash.is_empty() {
            if let Ok(mut order) = self.queue_order.lock() {
                let before = order.len();
                order.retain(|h| !h.eq_ignore_ascii_case(&resolved_hash));
                if order.len() != before {
                    self.save_queue_order(&order);
                }
            }
            if let Ok(mut done) = self.completed_hashes.lock() {
                done.remove(&resolved_hash);
            }
        }

        // 5. If 0 torrents remain in librqbit, cleanly stop idle engine so zero OS handles linger!
        if let Some(ref sess) = sess_opt {
            let remaining = sess.with_torrents(|it| it.count());
            if remaining == 0 {
                let old = {
                    let mut guard = self.session.lock().await;
                    guard.take()
                };
                if let Some(s) = old {
                    s.stop().await;
                }
            }
        }

        Ok(())
    }

    pub async fn set_session_options(
        &self,
        settings: &TransmissionSettings,
        alt_speed_enabled: Option<bool>,
        download_dir: Option<String>,
    ) -> Result<(), String> {
        if let Some(alt) = alt_speed_enabled {
            if let Ok(mut g) = self.alt_speed_flag.lock() {
                *g = alt;
            }
        }
        if settings.engine_mode == "external_rpc" {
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
        } else {
            if let Some(ref dir) = download_dir {
                let _ = fs::create_dir_all(dir);
            }
            if alt_speed_enabled.is_some() {
                let mut updated = settings.clone();
                if let Some(dir) = download_dir {
                    updated.download_dir = dir;
                }
                let _ = self.reconfigure_session(&updated).await;
            }
        }
        Ok(())
    }

    async fn rpc_call(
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
                .rpc_session_id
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

            let resp = req
                .send()
                .await
                .map_err(|e| format!("RPC connection failed: {}", e))?;

            if resp.status().as_u16() == 409 && attempt == 0 {
                if let Some(new_sid) = resp
                    .headers()
                    .get("X-Transmission-Session-Id")
                    .and_then(|v| v.to_str().ok())
                {
                    if let Ok(mut lock) = self.rpc_session_id.lock() {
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

    async fn fetch_external_rpc_state(
        &self,
        app: &AppHandle,
        settings: &TransmissionSettings,
    ) -> (TransmissionState, Vec<String>) {
        let session_res = self.rpc_call(settings, "session-get", json!({})).await;
        let Ok(session) = session_res else {
            return (
                TransmissionState {
                    connected: false,
                    daemon_managed: false,
                    daemon_available: true,
                    engine_name: "External Transmission RPC".into(),
                    peer_identity: "External RPC".into(),
                    download_dir: settings.download_dir.clone(),
                    error: session_res.err(),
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
                        "files"
                    ]
                }),
            )
            .await;

        let mut torrents = Vec::new();
        let mut newly_completed_dirs = Vec::new();

        if let Ok(args) = torrents_res {
            if let Some(arr) = args.get("torrents").and_then(|v| v.as_array()) {
                for t in arr {
                    let files = t
                        .get("files")
                        .and_then(|f| f.as_array())
                        .map(|farr| {
                            farr.iter()
                                .map(|f| TorrentFile {
                                    name: f.get("name").and_then(|v| v.as_str()).unwrap_or("").into(),
                                    length: f.get("length").and_then(|v| v.as_u64()).unwrap_or(0),
                                    bytes_completed: f.get("bytesCompleted").and_then(|v| v.as_u64()).unwrap_or(0),
                                })
                                .collect()
                        })
                        .unwrap_or_default();

                    let item = TorrentItem {
                        id: t.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
                        hash_string: t.get("hashString").and_then(|v| v.as_str()).unwrap_or("").into(),
                        name: t.get("name").and_then(|v| v.as_str()).unwrap_or("Unknown").into(),
                        status: t.get("status").and_then(|v| v.as_i64()).unwrap_or(0),
                        percent_done: t.get("percentDone").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        total_size: t.get("totalSize").and_then(|v| v.as_u64()).unwrap_or(0),
                        downloaded_ever: t.get("downloadedEver").and_then(|v| v.as_u64()).unwrap_or(0),
                        uploaded_ever: t.get("uploadedEver").and_then(|v| v.as_u64()).unwrap_or(0),
                        rate_download: t.get("rateDownload").and_then(|v| v.as_u64()).unwrap_or(0),
                        rate_upload: t.get("rateUpload").and_then(|v| v.as_u64()).unwrap_or(0),
                        eta: t.get("eta").and_then(|v| v.as_i64()).unwrap_or(-1),
                        peers_connected: t.get("peersConnected").and_then(|v| v.as_i64()).unwrap_or(0),
                        peers_sending_to_us: t.get("peersSendingToUs").and_then(|v| v.as_i64()).unwrap_or(0),
                        peers_getting_from_us: t.get("peersGettingFromUs").and_then(|v| v.as_i64()).unwrap_or(0),
                        upload_ratio: t.get("uploadRatio").and_then(|v| v.as_f64()).unwrap_or(0.0),
                        download_dir: t.get("downloadDir").and_then(|v| v.as_str()).unwrap_or("").into(),
                        error_string: t.get("errorString").and_then(|v| v.as_str()).unwrap_or("").into(),
                        added_date: t.get("addedDate").and_then(|v| v.as_i64()).unwrap_or(0),
                        files,
                    };

                    if item.percent_done >= 0.9999 && !item.hash_string.is_empty() {
                        if let Ok(mut done_set) = self.completed_hashes.lock() {
                            if done_set.insert(item.hash_string.clone()) {
                                let _ = app.emit("torrent-completed", item.name.clone());
                                if !item.download_dir.is_empty() {
                                    newly_completed_dirs.push(item.download_dir.clone());
                                }
                            }
                        }
                    }

                    torrents.push(item);
                }
            }
        }

        let download_speed: u64 = torrents.iter().map(|t| t.rate_download).sum();
        let upload_speed: u64 = torrents.iter().map(|t| t.rate_upload).sum();
        let active_count = torrents.iter().filter(|t| t.status != 0).count();
        let paused_count = torrents.iter().filter(|t| t.status == 0).count();

        (
            TransmissionState {
                connected: true,
                daemon_managed: false,
                daemon_available: true,
                engine_name: "External Transmission RPC".into(),
                peer_identity: "External RPC".into(),
                version: session
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Transmission")
                    .into(),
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
                    .into(),
                listen_port: settings.listen_port,
                dht_enabled: settings.enable_dht,
                peer_limit: settings.peer_limit,
                max_active_torrents: settings.max_active_torrents,
                worker_threads: settings.worker_threads,
                error: None,
                torrents,
            },
            newly_completed_dirs,
        )
    }

    async fn control_external_rpc(
        &self,
        settings: &TransmissionSettings,
        id: i64,
        action: &str,
        delete_local_data: bool,
    ) -> Result<(), String> {
        match action {
            "start" => {
                self.rpc_call(settings, "torrent-start", json!({ "ids": [id] })).await?;
            }
            "start-now" => {
                self.rpc_call(settings, "torrent-start-now", json!({ "ids": [id] })).await?;
            }
            "stop" => {
                self.rpc_call(settings, "torrent-stop", json!({ "ids": [id] })).await?;
            }
            "verify" => {
                self.rpc_call(settings, "torrent-verify", json!({ "ids": [id] })).await?;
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
            _ => return Err(format!("Unknown action: {}", action)),
        }
        Ok(())
    }
}

// =========================================================================
// FAST ZERO-DEPENDENCY BENCODE .TORRENT INSPECTOR
// Parses single-file & multi-file .torrent metadata in <1ms completely offline
// so PrimeStation can show every file + size BEFORE starting the download!
// =========================================================================
#[derive(Debug)]
enum BVal {
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<BVal>),
    Dict(Vec<(Vec<u8>, BVal)>),
}

impl BVal {
    fn as_dict(&self) -> Option<&[(Vec<u8>, BVal)]> {
        if let BVal::Dict(d) = self {
            Some(d)
        } else {
            None
        }
    }

    fn dict_get(&self, key: &[u8]) -> Option<&BVal> {
        self.as_dict()?
            .iter()
            .find(|(k, _)| k.as_slice() == key)
            .map(|(_, v)| v)
    }

    fn as_str_lossy(&self) -> Option<String> {
        if let BVal::Bytes(b) = self {
            Some(String::from_utf8_lossy(b).to_string())
        } else {
            None
        }
    }

    fn as_u64(&self) -> Option<u64> {
        if let BVal::Int(i) = self {
            u64::try_from(*i).ok()
        } else {
            None
        }
    }
}

fn parse_bencode(data: &[u8], pos: &mut usize, depth: usize) -> Option<BVal> {
    if depth > 32 || *pos >= data.len() {
        return None;
    }
    match data[*pos] {
        b'i' => {
            *pos += 1;
            let start = *pos;
            while *pos < data.len() && data[*pos] != b'e' {
                *pos += 1;
            }
            if *pos >= data.len() {
                return None;
            }
            let s = std::str::from_utf8(&data[start..*pos]).ok()?;
            *pos += 1;
            Some(BVal::Int(s.parse::<i64>().ok()?))
        }
        b'l' => {
            *pos += 1;
            let mut list = Vec::new();
            while *pos < data.len() && data[*pos] != b'e' {
                list.push(parse_bencode(data, pos, depth + 1)?);
            }
            if *pos >= data.len() {
                return None;
            }
            *pos += 1;
            Some(BVal::List(list))
        }
        b'd' => {
            *pos += 1;
            let mut entries = Vec::new();
            while *pos < data.len() && data[*pos] != b'e' {
                let key = match parse_bencode(data, pos, depth + 1)? {
                    BVal::Bytes(b) => b,
                    _ => return None,
                };
                let val = parse_bencode(data, pos, depth + 1)?;
                entries.push((key, val));
            }
            if *pos >= data.len() {
                return None;
            }
            *pos += 1;
            Some(BVal::Dict(entries))
        }
        b'0'..=b'9' => {
            let start = *pos;
            while *pos < data.len() && data[*pos] != b':' {
                *pos += 1;
            }
            if *pos >= data.len() {
                return None;
            }
            let len: usize = std::str::from_utf8(&data[start..*pos]).ok()?.parse().ok()?;
            *pos += 1;
            if *pos + len > data.len() {
                return None;
            }
            let bytes = data[*pos..*pos + len].to_vec();
            *pos += len;
            Some(BVal::Bytes(bytes))
        }
        _ => None,
    }
}

pub fn inspect_torrent_bytes(bytes: &[u8]) -> Result<TorrentInspectInfo, String> {
    let mut pos = 0usize;
    let root = parse_bencode(bytes, &mut pos, 0)
        .ok_or_else(|| "Invalid or corrupted .torrent file".to_string())?;
    let info = root
        .dict_get(b"info")
        .ok_or_else(|| "Missing 'info' dictionary in .torrent file".to_string())?;

    let name = info
        .dict_get(b"name.utf-8")
        .or_else(|| info.dict_get(b"name"))
        .and_then(|v| v.as_str_lossy())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Torrent".to_string());

    let mut files = Vec::new();
    let mut total_bytes: u64 = 0;

    if let Some(BVal::List(file_entries)) = info.dict_get(b"files") {
        for (idx, entry) in file_entries.iter().enumerate() {
            let size = entry
                .dict_get(b"length")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let path_parts: Vec<String> = entry
                .dict_get(b"path.utf-8")
                .or_else(|| entry.dict_get(b"path"))
                .and_then(|v| {
                    if let BVal::List(parts) = v {
                        Some(
                            parts
                                .iter()
                                .filter_map(|p| p.as_str_lossy())
                                .collect::<Vec<_>>(),
                        )
                    } else {
                        None
                    }
                })
                .unwrap_or_default();
            let path = if path_parts.is_empty() {
                format!("file_{}", idx)
            } else {
                path_parts.join("/")
            };
            total_bytes = total_bytes.saturating_add(size);
            files.push(TorrentInspectFile {
                index: idx,
                path,
                size,
            });
        }
    } else {
        let size = info
            .dict_get(b"length")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        total_bytes = size;
        files.push(TorrentInspectFile {
            index: 0,
            path: name.clone(),
            size,
        });
    }

    Ok(TorrentInspectInfo {
        name,
        total_bytes,
        files,
    })
}

pub fn inspect_torrent_file(path: &Path) -> Result<TorrentInspectInfo, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read .torrent file: {}", e))?;
    inspect_torrent_bytes(&bytes)
}

fn sanitize_torrent_folder_name(raw: &str, strip_single_file_ext: bool) -> String {
    let mut name = raw.trim().to_string();
    if strip_single_file_ext {
        let lower = name.to_lowercase();
        for ext in [
            ".iso", ".rar", ".zip", ".7z", ".tar", ".gz", ".mkv", ".mp4", ".avi", ".exe", ".bin",
            ".img", ".torrent",
        ] {
            if lower.ends_with(ext) && name.len() > ext.len() {
                name.truncate(name.len() - ext.len());
                break;
            }
        }
    }
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => ' ',
            other => other,
        })
        .collect();
    let trimmed = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c| c == '.' || c == ' ' || c == '_')
        .to_string();
    let truncated: String = trimmed.chars().take(120).collect();
    let final_name = truncated
        .trim_matches(|c| c == '.' || c == ' ')
        .to_string();
    if final_name.is_empty() || final_name == "." || final_name == ".." {
        "Torrent".to_string()
    } else {
        final_name
    }
}

/// Builds a dedicated per-torrent subfolder strictly inside the chosen download directory
/// (e.g. `D:\Games` + `AwesomeGame-RUNE` -> `D:\Games\AwesomeGame-RUNE`), avoiding duplicate
/// nesting if `base_dir` already ends with that folder name!
pub fn build_torrent_subfolder_path(
    base_dir: &str,
    torrent_name: &str,
    is_single_file: bool,
) -> String {
    let base_trimmed = base_dir.trim();
    if base_trimmed.is_empty() {
        return String::new();
    }
    let folder = sanitize_torrent_folder_name(torrent_name, is_single_file);
    let base_path = Path::new(base_trimmed);
    if let Some(last) = base_path.file_name().and_then(|s| s.to_str()) {
        if last.eq_ignore_ascii_case(&folder) {
            return base_trimmed.to_string();
        }
    }
    base_path.join(folder).to_string_lossy().to_string()
}

fn percent_decode_url_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn extract_magnet_folder_name(magnet_or_url: &str) -> String {
    let raw = magnet_or_url.trim();
    if let Some(query_pos) = raw.find('?') {
        let query = &raw[query_pos + 1..];
        let mut dn_name: Option<String> = None;
        let mut hash_fallback: Option<String> = None;
        for part in query.split('&') {
            if let Some(v) = part.strip_prefix("dn=") {
                let dec = percent_decode_url_component(v);
                if !dec.trim().is_empty() {
                    dn_name = Some(dec);
                }
            } else if let Some(v) = part.strip_prefix("xt=") {
                if let Some(h) = v.rsplit(':').next() {
                    if h.len() >= 8 {
                        hash_fallback = Some(format!("Torrent-{}", &h[..h.len().min(12)]));
                    }
                }
            }
        }
        if let Some(dn) = dn_name {
            return dn;
        }
        if let Some(h) = hash_fallback {
            return h;
        }
    }
    raw.rsplit(['/', '\\'])
        .next()
        .map(|s| s.split('?').next().unwrap_or(s))
        .filter(|s| !s.trim().is_empty())
        .map(|s| percent_decode_url_component(s))
        .unwrap_or_else(|| "Torrent".to_string())
}

fn normalize_path_key(p: &str) -> String {
    p.trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn torrent_owns_iso_path(item: &TorrentItem, target_norm: &str) -> bool {
    let base = normalize_path_key(&item.download_dir);
    for f in &item.files {
        if !f.name.to_lowercase().ends_with(".iso") {
            continue;
        }
        let rel = f.name.replace('/', "\\").trim_start_matches('\\').to_lowercase();
        let full = if base.is_empty() {
            rel
        } else {
            format!("{}\\{}", base, rel)
        };
        if full == target_norm {
            return true;
        }
    }
    if !base.is_empty() && target_norm.starts_with(&format!("{}\\", base)) {
        return true;
    }
    false
}

fn collect_torrent_iso_targets(
    item: &TorrentItem,
    settings: &TransmissionSettings,
) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut isos: Vec<PathBuf> = Vec::new();
    let mut folders: Vec<PathBuf> = Vec::new();

    let mut roots: Vec<PathBuf> = Vec::new();
    if !item.download_dir.trim().is_empty() {
        roots.push(PathBuf::from(&item.download_dir));
    }
    if !settings.download_dir.trim().is_empty() {
        let d = PathBuf::from(&settings.download_dir);
        if !roots.contains(&d) {
            roots.push(d);
        }
    }
    for extra in &settings.download_dirs {
        if !extra.trim().is_empty() {
            let d = PathBuf::from(extra);
            if !roots.contains(&d) {
                roots.push(d);
            }
        }
    }

    for root in &roots {
        for f in &item.files {
            if f.name.to_lowercase().ends_with(".iso") {
                let p = root.join(&f.name);
                if !isos.contains(&p) {
                    isos.push(p);
                }
            }
        }
        if !item.name.trim().is_empty() {
            let named = root.join(&item.name);
            if item.name.to_lowercase().ends_with(".iso") {
                if !isos.contains(&named) {
                    isos.push(named);
                }
            } else if named.is_dir() && !folders.contains(&named) {
                folders.push(named);
            }
        }
    }

    (isos, folders)
}

fn cleanup_torrent_files_with_retry(files: &[PathBuf], protected_roots: &[PathBuf]) {
    let canonical_roots: Vec<PathBuf> = protected_roots
        .iter()
        .map(|r| fs::canonicalize(r).unwrap_or_else(|_| r.clone()))
        .collect();

    let mut parent_dirs: Vec<PathBuf> = Vec::new();
    for path in files {
        if !path.exists() {
            continue;
        }
        for attempt in 0..4 {
            match fs::remove_file(path) {
                Ok(()) => {
                    crate::logger::info(
                        "torrent",
                        &format!("Cleaned up local torrent file: {}", path.display()),
                    );
                    if let Some(parent) = path.parent() {
                        parent_dirs.push(parent.to_path_buf());
                    }
                    break;
                }
                Err(e) => {
                    if attempt == 3 {
                        crate::logger::warn(
                            "torrent",
                            &format!("Could not remove '{}' after retries: {}", path.display(), e),
                        );
                    } else {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        }
    }

    // Remove now-empty subdirectories strictly inside protected download roots (deepest first!)
    parent_dirs.sort_by(|a, b| b.components().count().cmp(&a.components().count()));
    parent_dirs.dedup();
    for dir in parent_dirs {
        let mut cur = Some(dir);
        while let Some(d) = cur {
            let canon = fs::canonicalize(&d).unwrap_or_else(|_| d.clone());
            if canonical_roots.iter().any(|r| r == &canon) {
                break;
            }
            if fs::remove_dir(&d).is_ok() {
                cur = d.parent().map(|p| p.to_path_buf());
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_multifile_and_singlefile_bencode_torrents() {
        let multi = b"d8:announce19:http://example.test4:infod5:filesld6:lengthi1048576e4:pathl8:game.isoee\
d6:lengthi2048e4:pathl4:docs10:readme.nfoeee4:name16:AwesomeGame-RUNEe";
        // Close top dict with 'e'
        let mut multi_bytes = multi.to_vec();
        multi_bytes.push(b'e');
        let info = inspect_torrent_bytes(&multi_bytes).expect("should parse multi-file torrent");
        assert_eq!(info.name, "AwesomeGame-RUNE");
        assert_eq!(info.total_bytes, 1_048_576 + 2048);
        assert_eq!(info.files.len(), 2);
        assert_eq!(info.files[0].path, "game.iso");
        assert_eq!(info.files[1].path, "docs/readme.nfo");

        let single = b"d4:infod6:lengthi4096e4:name9:setup.exeee";
        let sinfo = inspect_torrent_bytes(single).expect("should parse single-file torrent");
        assert_eq!(sinfo.name, "setup.exe");
        assert_eq!(sinfo.total_bytes, 4096);
        assert_eq!(sinfo.files.len(), 1);
    }

    #[test]
    fn cleanup_torrent_files_removes_subfolders_but_protects_download_root() {
        let root = std::env::temp_dir().join(format!("primestation_tx_clean_{}", std::process::id()));
        let sub = root.join("GameRelease-RUNE");
        let _ = fs::create_dir_all(&sub);
        let iso = sub.join("game.iso");
        fs::write(&iso, b"dummy iso").unwrap();

        cleanup_torrent_files_with_retry(&[iso.clone()], &[root.clone()]);
        assert!(!iso.exists());
        assert!(!sub.exists());
        assert!(root.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn builds_clean_per_torrent_subfolder_and_parses_magnet_names() {
        let p_multi = build_torrent_subfolder_path("D:\\Games", "Cyberpunk 2077: Ultimate Edition [RUNE]", false);
        assert!(p_multi.ends_with("Cyberpunk 2077_ Ultimate Edition [RUNE]"));

        // Single-file ISO torrent gets a clean folder name without .iso suffix!
        let p_single = build_torrent_subfolder_path("D:\\Games", "Dying.Light.The.Beast-RUNE.iso", true);
        assert!(p_single.ends_with("Dying.Light.The.Beast-RUNE"));
        assert!(!p_single.to_lowercase().ends_with(".iso"));

        // Avoid double-nesting when base_dir already matches
        let p_nodup = build_torrent_subfolder_path(&p_single, "Dying.Light.The.Beast-RUNE.iso", true);
        assert_eq!(p_nodup, p_single);

        // Magnet dn= extraction
        let dn = extract_magnet_folder_name(
            "magnet:?xt=urn:btih:0123456789ABCDEF0123456789ABCDEF01234567&dn=Elden+Ring%20Shadow%20of%20the%20Erdtree",
        );
        assert_eq!(dn, "Elden Ring Shadow of the Erdtree");
    }
}
