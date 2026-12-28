use crate::models::{
    CapturedMediaItem, Game, GameVaultSyncStatus, SaveBackupRecord, SaveVaultSettings,
    VaultSyncStatus, VaultTransferProgress,
};
use chrono::Utc;
use reqwest::Client;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;
use walkdir::WalkDir;

/// Ensures that if the remote Save Vault (SMB / FTP / Google Drive) disconnects mid-session,
/// PrimeStation notifies the user with a warning ONCE (never spamming!), and automatically
/// resets the latch the moment connectivity returns!
static VAULT_OFFLINE_NOTIFIED: AtomicBool = AtomicBool::new(false);

pub fn is_vault_offline() -> bool {
    VAULT_OFFLINE_NOTIFIED.load(Ordering::SeqCst)
}

pub fn mark_vault_online() {
    VAULT_OFFLINE_NOTIFIED.store(false, Ordering::SeqCst);
}

pub fn notify_vault_offline_once(app: Option<&AppHandle>, backend: &str, reason: &str) {
    if VAULT_OFFLINE_NOTIFIED.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::logger::warn(
        "save_vault",
        &format!(
            "Save Vault ({}) unreachable — falling back to local folder ({})",
            backend, reason
        ),
    );
    if let Some(handle) = app {
        let _ = handle.emit(
            "vault-connection-lost",
            serde_json::json!({
                "backend": backend,
                "reason": reason,
            }),
        );
    }
}

fn canonical_config_subpath(profile_id: &str) -> String {
    format!("config/{}/primestation_state.json", profile_id)
}

fn canonical_game_save_subpath(profile_id: &str, game_title: &str) -> String {
    format!("saves/{}/{}/save.psvault", profile_id, sanitize_slug(game_title))
}

fn compute_content_hash(map: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut h = DefaultHasher::new();
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    for k in keys {
        k.hash(&mut h);
        if let Some(s) = map.get(k).and_then(|v| v.as_str()) {
            s.hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}

/// Computes a stable content hash for PrimeStation's config bundle, ignoring volatile `stats.json`
/// (which ticks uptime every minute) so synced state NEVER flips to false-conflict while idle!
fn compute_config_hash(map: &serde_json::Map<String, serde_json::Value>) -> String {
    let mut h = DefaultHasher::new();
    let mut keys: Vec<&String> = map
        .keys()
        .filter(|k| k.as_str() != "stats.json")
        .collect();
    keys.sort();
    for k in keys {
        k.hash(&mut h);
        if let Some(s) = map.get(k).and_then(|v| v.as_str()) {
            s.hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}

const MAX_GAME_SAVE_BYTES: u64 = 64 * 1024 * 1024;

/// Deterministic sorted list of files inside a game's save directory (capped at 64MB),
/// guaranteeing 100% identical ordering & hashing between `backup_game_saves` and `check_sync_status`!
fn collect_sorted_save_entries(save_dir: &Path) -> Vec<(String, PathBuf, Option<SystemTime>)> {
    let mut entries: Vec<(String, PathBuf, u64, Option<SystemTime>)> = WalkDir::new(save_dir)
        .max_depth(4)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let rel = e
                .path()
                .strip_prefix(save_dir)
                .unwrap_or(e.path())
                .to_string_lossy()
                .replace('\\', "/");
            Some((rel, e.path().to_path_buf(), meta.len(), meta.modified().ok()))
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut total = 0u64;
    let mut out = Vec::with_capacity(entries.len());
    for (rel, path, len, mtime) in entries {
        if total + len > MAX_GAME_SAVE_BYTES {
            break;
        }
        total += len;
        out.push((rel, path, mtime));
    }
    out
}

/// Computes the exact same content hash as `compute_content_hash(&files_map)` directly from disk,
/// returning `None` if the save folder has no readable files.
fn compute_local_game_save_fingerprint(save_dir: &Path) -> Option<(String, Option<SystemTime>)> {
    use base64::Engine;
    let entries = collect_sorted_save_entries(save_dir);
    if entries.is_empty() {
        return None;
    }
    let mut h = DefaultHasher::new();
    let mut newest_mtime: Option<SystemTime> = None;
    let mut count = 0usize;
    for (rel, path, mtime) in entries {
        if let Ok(bytes) = fs::read(&path) {
            rel.hash(&mut h);
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            encoded.hash(&mut h);
            count += 1;
            if let Some(mt) = mtime {
                newest_mtime = Some(match newest_mtime {
                    Some(prev) if prev >= mt => prev,
                    _ => mt,
                });
            }
        }
    }
    if count == 0 {
        return None;
    }
    Some((format!("{:016x}", h.finish()), newest_mtime))
}

fn system_time_to_rfc3339(t: SystemTime) -> String {
    let dt: chrono::DateTime<Utc> = t.into();
    dt.to_rfc3339()
}

fn latest_mtime_in_files(paths: &[PathBuf]) -> Option<SystemTime> {
    paths
        .iter()
        .filter_map(|p| fs::metadata(p).ok()?.modified().ok())
        .max()
}

fn emit_transfer(
    app: Option<&AppHandle>,
    active: bool,
    direction: &str,
    label: &str,
    bytes_done: u64,
    bytes_total: u64,
    bits_per_sec: u64,
) {
    let Some(handle) = app else { return };
    let percent = if bytes_total > 0 {
        ((bytes_done.saturating_mul(100)) / bytes_total).min(100) as u8
    } else if !active {
        100
    } else {
        0
    };
    let _ = handle.emit(
        "vault-transfer-progress",
        VaultTransferProgress {
            active,
            direction: direction.to_string(),
            label: label.to_string(),
            bytes_done,
            bytes_total,
            bits_per_sec,
            percent,
        },
    );
}

fn friendly_test_ok(is_hu: bool) -> String {
    if is_hu {
        "Sikeres tesztelés! A tárhely elérhető és írható.".to_string()
    } else {
        "Connection test succeeded! Storage is reachable and writable.".to_string()
    }
}

fn friendly_test_err(reason: &str, is_hu: bool) -> String {
    if is_hu {
        format!("Sikertelen tesztelés: {}", reason)
    } else {
        format!("Connection test failed: {}", reason)
    }
}

/// Tests connectivity and write permissions to the configured Save Vault backend (Samba/SMB, FTP, or Google Drive).
pub async fn test_connection(settings: &SaveVaultSettings, is_hu: bool) -> Result<String, String> {
    let res = match settings.backend.as_str() {
        "ftp" => {
            let s = settings.clone();
            tokio::task::spawn_blocking(move || ftp_test(&s, is_hu))
                .await
                .map_err(|e| e.to_string())?
        }
        "google_drive" => gdrive_test(settings, is_hu).await,
        _ => {
            let s = settings.clone();
            tokio::task::spawn_blocking(move || smb_test(&s, is_hu))
                .await
                .map_err(|e| e.to_string())?
        }
    };
    match res {
        Ok(()) => {
            mark_vault_online();
            Ok(friendly_test_ok(is_hu))
        }
        Err(reason) => Err(friendly_test_err(&reason, is_hu)),
    }
}

/// Uploads a captured screenshot or replay video to the Save Vault with live transfer progress.
/// Returns `(remote_ref, remote_backend)`. On connection drop, notifies once and preserves the local copy!
pub async fn upload_media_file(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    item: &CapturedMediaItem,
    local_file: &Path,
) -> Result<(String, String), String> {
    let bytes = fs::read(local_file).map_err(|e| format!("Read media failed: {e}"))?;
    let game_slug = sanitize_slug(&item.game_title);
    let sub_path = format!("media/{}/{}/{}", item.profile_id, game_slug, item.file_name);
    let label = item.file_name.clone();

    let res = match upload_raw_bytes(app, settings, &sub_path, &label, bytes).await {
        Ok(r) => {
            mark_vault_online();
            r
        }
        Err(e) => {
            notify_vault_offline_once(app, &settings.backend, &e);
            return Err(e);
        }
    };
    let backend = match settings.backend.as_str() {
        "ftp" => "ftp",
        "google_drive" => "google_drive",
        _ => "smb",
    };
    Ok((res, backend.to_string()))
}

/// Downloads an offloaded screenshot/video from Save Vault into a local cache path with live bitrate progress!
pub async fn download_media_file(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    item: &CapturedMediaItem,
    cache_dir: &Path,
) -> Result<PathBuf, String> {
    if let Some(lp) = &item.local_path {
        let p = PathBuf::from(lp);
        if p.exists() {
            return Ok(p);
        }
    }
    let remote_ref = item
        .remote_ref
        .as_deref()
        .ok_or_else(|| "Media item has neither local file nor Save Vault reference".to_string())?;
    let backend = item
        .remote_backend
        .as_deref()
        .unwrap_or(settings.backend.as_str());

    fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    let dest = cache_dir.join(format!("{}_{}", &item.id[..8.min(item.id.len())], item.file_name));
    if dest.exists() && fs::metadata(&dest).map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(dest);
    }

    let label = item.file_name.clone();
    let expected_size = item.size_bytes;
    emit_transfer(app, true, "download", &label, 0, expected_size, 0);

    let bytes_res = match backend {
        "ftp" => {
            let s = settings.clone();
            let r = remote_ref.to_string();
            let app_c = app.cloned();
            let lbl = label.clone();
            tokio::task::spawn_blocking(move || {
                ftp_download_bytes(app_c.as_ref(), &s, &r, &lbl, expected_size)
            })
            .await
            .map_err(|e| e.to_string())?
        }
        "google_drive" => gdrive_download_bytes(app, settings, remote_ref, &label, expected_size).await,
        _ => {
            let s = settings.clone();
            let r = remote_ref.to_string();
            let app_c = app.cloned();
            let lbl = label.clone();
            tokio::task::spawn_blocking(move || smb_download_bytes(app_c.as_ref(), &s, &r, &lbl))
                .await
                .map_err(|e| e.to_string())?
        }
    };

    emit_transfer(app, false, "download", &label, expected_size, expected_size, 0);
    let bytes = match bytes_res {
        Ok(b) => {
            mark_vault_online();
            b
        }
        Err(e) => {
            notify_vault_offline_once(app, backend, &e);
            return Err(e);
        }
    };
    fs::write(&dest, bytes).map_err(|e| e.to_string())?;
    Ok(dest)
}

fn is_supported_media_file(name: &str) -> Option<&'static str> {
    let low = name.to_lowercase();
    if low.starts_with("thumb_") {
        return None;
    }
    if low.ends_with(".mp4") || low.ends_with(".mkv") || low.ends_with(".webm") {
        Some("video")
    } else if low.ends_with(".png")
        || low.ends_with(".jpg")
        || low.ends_with(".jpeg")
        || low.ends_with(".bmp")
    {
        Some("screenshot")
    } else {
        None
    }
}

/// Scans the configured Save Vault's `media/{profile_id}/` folder fresh on demand (when opening
/// the Media Gallery or a Game page). Runs completely off the UI thread; on connection loss,
/// emits a once-only warning notification so the app cleanly falls back to local files!
pub async fn scan_vault_media_items(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    games: &[Game],
    profile_id: &str,
    filter_game_id: Option<&str>,
) -> Result<Vec<CapturedMediaItem>, String> {
    if !settings.enabled {
        return Ok(Vec::new());
    }
    let slug_lookup: Vec<(String, String, String)> = games
        .iter()
        .map(|g| (sanitize_slug(&g.title).to_lowercase(), g.id.clone(), g.title.clone()))
        .collect();
    let filter_slug: Option<String> = filter_game_id.and_then(|gid| {
        games
            .iter()
            .find(|g| g.id == gid)
            .map(|g| sanitize_slug(&g.title))
    });

    let backend = settings.backend.clone();
    let s = settings.clone();
    let prof = profile_id.to_string();
    let res = match backend.as_str() {
        "ftp" => {
            let lookup = slug_lookup.clone();
            let fslug = filter_slug.clone();
            tokio::task::spawn_blocking(move || {
                ftp_scan_media_dir(&s, &prof, &lookup, fslug.as_deref())
            })
            .await
            .map_err(|e| e.to_string())?
        }
        "google_drive" => {
            let sync_dir = s.gdrive_local_sync_dir.trim().to_string();
            if sync_dir.is_empty() {
                Err("Google Drive folder not configured".to_string())
            } else {
                let lookup = slug_lookup.clone();
                let fslug = filter_slug.clone();
                tokio::task::spawn_blocking(move || {
                    let root = PathBuf::from(&sync_dir);
                    if !root.is_dir() {
                        return Err(format!("Google Drive folder unreachable: {}", sync_dir));
                    }
                    Ok(scan_filesystem_media_dir(
                        &root,
                        &prof,
                        "google_drive",
                        true,
                        &lookup,
                        fslug.as_deref(),
                    ))
                })
                .await
                .map_err(|e| e.to_string())?
            }
        }
        _ => {
            let lookup = slug_lookup.clone();
            let fslug = filter_slug.clone();
            tokio::task::spawn_blocking(move || {
                let root = ensure_smb_mounted(&s, false)?;
                Ok(scan_filesystem_media_dir(
                    &root,
                    &prof,
                    "smb",
                    false,
                    &lookup,
                    fslug.as_deref(),
                ))
            })
            .await
            .map_err(|e| e.to_string())?
        }
    };

    match res {
        Ok(items) => {
            mark_vault_online();
            Ok(items)
        }
        Err(e) => {
            notify_vault_offline_once(app, &backend, &e);
            Err(e)
        }
    }
}

fn scan_filesystem_media_dir(
    root: &Path,
    profile_id: &str,
    backend: &str,
    prefix_gdir: bool,
    slug_lookup: &[(String, String, String)],
    filter_slug: Option<&str>,
) -> Vec<CapturedMediaItem> {
    let media_base = root.join("media").join(profile_id);
    if !media_base.is_dir() {
        return Vec::new();
    }
    let dirs_to_scan: Vec<(String, PathBuf)> = if let Some(fs_slug) = filter_slug {
        let p = media_base.join(fs_slug);
        if p.is_dir() {
            vec![(fs_slug.to_string(), p)]
        } else {
            Vec::new()
        }
    } else {
        fs::read_dir(&media_base)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.is_dir() {
                    Some((e.file_name().to_string_lossy().to_string(), p))
                } else {
                    None
                }
            })
            .collect()
    };

    let mut out = Vec::new();
    for (slug, dir) in dirs_to_scan {
        let slug_low = slug.to_lowercase();
        let (gid, gtitle) = slug_lookup
            .iter()
            .find(|(sl, _, _)| sl == &slug_low)
            .map(|(_, id, title)| (id.clone(), title.clone()))
            .unwrap_or_else(|| (format!("vault_{}", slug_low), slug.replace('_', " ")));

        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            let Some(kind) = is_supported_media_file(&file_name) else {
                continue;
            };
            let meta = entry.metadata().ok();
            let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            if size_bytes == 0 {
                continue;
            }
            let created_at = meta
                .and_then(|m| m.modified().ok())
                .map(system_time_to_rfc3339)
                .unwrap_or_else(|| Utc::now().to_rfc3339());
            let rref = if prefix_gdir {
                format!("gdir:{}", p.to_string_lossy())
            } else {
                p.to_string_lossy().to_string()
            };
            out.push(CapturedMediaItem {
                id: format!("vault_{}_{}", slug_low, file_name),
                game_id: gid.clone(),
                game_title: gtitle.clone(),
                profile_id: profile_id.to_string(),
                kind: kind.to_string(),
                created_at,
                file_name,
                local_path: None,
                thumb_path: None,
                remote_ref: Some(rref),
                remote_backend: Some(backend.to_string()),
                size_bytes,
                duration_secs: if kind == "video" { Some(30) } else { None },
                width: None,
                height: None,
            });
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

fn ftp_nlst(
    stream: &mut TcpStream,
    reader: &mut BufReader<TcpStream>,
    host: &str,
    remote_dir: &str,
) -> Vec<String> {
    let Ok(mut data) = ftp_open_pasv(stream, reader, host) else {
        return Vec::new();
    };
    let Ok((code, _)) = ftp_cmd(stream, reader, &format!("NLST {}", remote_dir)) else {
        return Vec::new();
    };
    if code >= 400 {
        return Vec::new();
    }
    let mut raw = String::new();
    let _ = data.read_to_string(&mut raw);
    drop(data);
    let _ = ftp_read_reply(reader);
    raw.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn ftp_scan_media_dir(
    settings: &SaveVaultSettings,
    profile_id: &str,
    slug_lookup: &[(String, String, String)],
    filter_slug: Option<&str>,
) -> Result<Vec<CapturedMediaItem>, String> {
    let (mut stream, mut reader) = ftp_connect(settings, false)?;
    let host = settings.ftp_host.trim().to_string();
    let base = settings.ftp_remote_dir.trim().trim_end_matches('/');
    let root = if base.is_empty() { "/PrimeStation" } else { base };
    let media_base = format!("{}/media/{}", root, profile_id);

    let slugs: Vec<String> = if let Some(fs_slug) = filter_slug {
        vec![fs_slug.to_string()]
    } else {
        ftp_nlst(&mut stream, &mut reader, &host, &media_base)
            .into_iter()
            .filter_map(|p| {
                let name = p.rsplit('/').next().unwrap_or(&p).trim().to_string();
                if name.is_empty() || name == "." || name == ".." {
                    None
                } else {
                    Some(name)
                }
            })
            .collect()
    };

    let mut out = Vec::new();
    for slug in slugs {
        let slug_low = slug.to_lowercase();
        let (gid, gtitle) = slug_lookup
            .iter()
            .find(|(sl, _, _)| sl == &slug_low)
            .map(|(_, id, title)| (id.clone(), title.clone()))
            .unwrap_or_else(|| (format!("vault_{}", slug_low), slug.replace('_', " ")));
        let dir_path = format!("{}/{}", media_base, slug);
        for entry in ftp_nlst(&mut stream, &mut reader, &host, &dir_path) {
            let file_name = entry.rsplit('/').next().unwrap_or(&entry).trim().to_string();
            let Some(kind) = is_supported_media_file(&file_name) else {
                continue;
            };
            let full_remote = format!("{}/{}", dir_path, file_name);
            out.push(CapturedMediaItem {
                id: format!("vault_{}_{}", slug_low, file_name),
                game_id: gid.clone(),
                game_title: gtitle.clone(),
                profile_id: profile_id.to_string(),
                kind: kind.to_string(),
                created_at: Utc::now().to_rfc3339(),
                file_name,
                local_path: None,
                thumb_path: None,
                remote_ref: Some(full_remote),
                remote_backend: Some("ftp".to_string()),
                size_bytes: 0,
                duration_secs: if kind == "video" { Some(30) } else { None },
                width: None,
                height: None,
            });
        }
    }
    let _ = ftp_cmd(&mut stream, &mut reader, "QUIT");
    Ok(out)
}

/// Deletes an uploaded screenshot or replay clip from the configured Save Vault backend (SMB / FTP / Google Drive)!
pub async fn delete_media_file(
    settings: &SaveVaultSettings,
    item: &CapturedMediaItem,
) -> Result<(), String> {
    let Some(remote_ref) = item.remote_ref.as_deref() else {
        return Ok(());
    };
    let backend = item
        .remote_backend
        .as_deref()
        .unwrap_or(settings.backend.as_str());

    match backend {
        "ftp" => {
            let s = settings.clone();
            let r = remote_ref.to_string();
            tokio::task::spawn_blocking(move || ftp_delete_file(&s, &r))
                .await
                .map_err(|e| e.to_string())?
        }
        "google_drive" => gdrive_delete_file(settings, remote_ref).await,
        _ => {
            let s = settings.clone();
            let r = remote_ref.to_string();
            tokio::task::spawn_blocking(move || {
                let _ = ensure_smb_mounted(&s, false);
                let p = PathBuf::from(&r);
                if p.exists() {
                    let _ = fs::remove_file(p);
                }
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())?
        }
    }
}

fn ftp_delete_file(settings: &SaveVaultSettings, remote_full: &str) -> Result<(), String> {
    let (mut stream, mut reader) = ftp_connect(settings, false)?;
    let _ = ftp_cmd(&mut stream, &mut reader, &format!("DELE {}", remote_full));
    let _ = ftp_cmd(&mut stream, &mut reader, "QUIT");
    Ok(())
}

async fn gdrive_delete_file(settings: &SaveVaultSettings, remote_ref: &str) -> Result<(), String> {
    if let Some(local_p) = remote_ref.strip_prefix("gdir:") {
        let p = PathBuf::from(local_p);
        if p.exists() {
            let _ = fs::remove_file(p);
        }
        return Ok(());
    }
    let fid = remote_ref.strip_prefix("gdrive:").unwrap_or(remote_ref);
    let token = settings.gdrive_access_token.trim();
    if token.is_empty() {
        return Ok(());
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let _ = client
        .delete(format!("https://www.googleapis.com/drive/v3/files/{}", fid))
        .bearer_auth(token)
        .send()
        .await;
    Ok(())
}

/// Syncs PrimeStation's settings, profiles, games catalog, bookmarks, stats, and trophies into ONE canonical file!
pub async fn backup_primestation_bundle(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    app_data_dir: &Path,
    profile_id: &str,
) -> Result<SaveBackupRecord, String> {
    let mut bundle = serde_json::Map::new();
    for file in [
        "settings.json",
        "games.json",
        "bookmarks.json",
        "stats.json",
        "trophies.json",
        "captured_media.json",
    ] {
        let p = app_data_dir.join(file);
        if let Ok(raw) = fs::read_to_string(&p) {
            bundle.insert(file.to_string(), serde_json::Value::String(raw));
        }
    }
    let hash = compute_config_hash(&bundle);
    let now_iso = Utc::now().to_rfc3339();
    let payload = serde_json::to_vec_pretty(&serde_json::json!({
        "version": 2,
        "updatedAt": now_iso,
        "contentHash": hash,
        "profileId": profile_id,
        "files": bundle,
    }))
    .map_err(|e| e.to_string())?;

    let size_bytes = payload.len() as u64;
    let sub_path = canonical_config_subpath(profile_id);

    let remote_path = upload_raw_bytes(
        app,
        settings,
        &sub_path,
        "PrimeStation Sync",
        payload,
    )
    .await?;
    Ok(SaveBackupRecord {
        id: Uuid::new_v4().to_string(),
        kind: "config_bundle".to_string(),
        game_id: None,
        game_title: Some("PrimeStation Sync".to_string()),
        profile_id: profile_id.to_string(),
        created_at: now_iso,
        backend: settings.backend.clone(),
        remote_path,
        size_bytes,
        status: "ok".to_string(),
        detail: Some(hash),
    })
}

/// Downloads & restores PrimeStation's canonical bundle from Save Vault onto the local PC!
pub async fn restore_primestation_bundle(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    app_data_dir: &Path,
    profile_id: &str,
) -> Result<String, String> {
    let sub_path = canonical_config_subpath(profile_id);
    let raw = download_raw_bytes(app, settings, &sub_path, "PrimeStation Sync").await?;
    let val: serde_json::Value = serde_json::from_slice(&raw)
        .map_err(|e| format!("Invalid Vault sync file: {e}"))?;
    let files = val["files"]
        .as_object()
        .ok_or_else(|| "Vault sync bundle missing files object".to_string())?;
    for (fname, content) in files {
        if let Some(s) = content.as_str() {
            if matches!(
                fname.as_str(),
                "settings.json"
                    | "games.json"
                    | "bookmarks.json"
                    | "stats.json"
                    | "trophies.json"
                    | "captured_media.json"
            ) {
                let _ = fs::write(app_data_dir.join(fname), s);
            }
        }
    }
    Ok(val["updatedAt"]
        .as_str()
        .unwrap_or_default()
        .to_string())
}

/// Auto-discovers a game's local save directory and syncs it into ONE canonical `.psvault` file!
pub async fn backup_game_saves(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    game: &Game,
    profile_id: &str,
) -> Result<SaveBackupRecord, String> {
    let save_dir = discover_game_save_dir(game).ok_or_else(|| {
        format!("Could not auto-detect local save folder for '{}'", game.title)
    })?;

    let entries = collect_sorted_save_entries(&save_dir);
    let mut files_map = serde_json::Map::new();
    let mut newest_mtime: Option<SystemTime> = None;

    for (rel, path, mtime) in entries {
        if let Ok(bytes) = fs::read(&path) {
            use base64::Engine;
            files_map.insert(
                rel,
                serde_json::Value::String(base64::engine::general_purpose::STANDARD.encode(bytes)),
            );
            if let Some(mt) = mtime {
                newest_mtime = Some(match newest_mtime {
                    Some(prev) if prev >= mt => prev,
                    _ => mt,
                });
            }
        }
    }

    if files_map.is_empty() {
        return Err(format!("Save folder '{}' contains no files", save_dir.display()));
    }

    let hash = compute_content_hash(&files_map);
    let now_iso = Utc::now().to_rfc3339();
    let save_mtime_iso = newest_mtime
        .map(system_time_to_rfc3339)
        .unwrap_or_else(|| now_iso.clone());
    let payload = serde_json::to_vec(&serde_json::json!({
        "gameId": game.id,
        "gameTitle": game.title,
        "profileId": profile_id,
        "sourceDir": save_dir.to_string_lossy(),
        "updatedAt": save_mtime_iso,
        "uploadedAt": now_iso,
        "contentHash": hash,
        "files": files_map,
    }))
    .map_err(|e| e.to_string())?;

    let size_bytes = payload.len() as u64;
    let sub_path = canonical_game_save_subpath(profile_id, &game.title);

    let remote_path = upload_raw_bytes(app, settings, &sub_path, &game.title, payload).await?;
    Ok(SaveBackupRecord {
        id: Uuid::new_v4().to_string(),
        kind: "game_save".to_string(),
        game_id: Some(game.id.clone()),
        game_title: Some(game.title.clone()),
        profile_id: profile_id.to_string(),
        created_at: now_iso,
        backend: settings.backend.clone(),
        remote_path,
        size_bytes,
        status: "ok".to_string(),
        detail: Some(save_dir.to_string_lossy().to_string()),
    })
}

/// Downloads & restores a game's canonical `.psvault` save bundle back to its local save folder!
pub async fn restore_game_saves(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    game: &Game,
    profile_id: &str,
) -> Result<String, String> {
    let sub_path = canonical_game_save_subpath(profile_id, &game.title);
    let raw = download_raw_bytes(app, settings, &sub_path, &game.title).await?;
    let val: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|e| format!("Invalid game save bundle: {e}"))?;
    let target_dir = discover_game_save_dir(game)
        .or_else(|| val["sourceDir"].as_str().map(PathBuf::from))
        .ok_or_else(|| format!("Target save folder unknown for '{}'", game.title))?;
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let files = val["files"]
        .as_object()
        .ok_or_else(|| "Save bundle missing files".to_string())?;
    use base64::Engine;
    for (rel, b64) in files {
        if rel.contains("..") {
            continue;
        }
        if let Some(encoded) = b64.as_str() {
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) {
                let dst = target_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
                if let Some(parent) = dst.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&dst, bytes);
            }
        }
    }
    Ok(target_dir.to_string_lossy().to_string())
}

/// Checks single-slot sync state between local files and Save Vault, detecting whether local or
/// Vault is newer so the user can choose to Upload Local or Download from Vault!
pub async fn check_sync_status(
    settings: &SaveVaultSettings,
    app_data_dir: &Path,
    games: &[Game],
    profile_id: &str,
) -> VaultSyncStatus {
    if !settings.enabled {
        return VaultSyncStatus {
            state: "disabled".into(),
            backend: settings.backend.clone(),
            local_updated_at: None,
            vault_updated_at: None,
            detail: None,
            game_conflicts: Vec::new(),
        };
    }

    let tracked_files: Vec<PathBuf> = [
        "settings.json",
        "games.json",
        "bookmarks.json",
        "stats.json",
        "trophies.json",
        "captured_media.json",
    ]
    .iter()
    .map(|f| app_data_dir.join(f))
    .collect();

    let mut local_bundle = serde_json::Map::new();
    for p in &tracked_files {
        if let (Some(name), Ok(raw)) = (p.file_name().and_then(|n| n.to_str()), fs::read_to_string(p))
        {
            local_bundle.insert(name.to_string(), serde_json::Value::String(raw));
        }
    }
    let local_hash = compute_config_hash(&local_bundle);
    let config_mtime_files: Vec<PathBuf> = tracked_files
        .iter()
        .filter(|p| p.file_name().and_then(|n| n.to_str()) != Some("stats.json"))
        .cloned()
        .collect();
    let local_ts = latest_mtime_in_files(&config_mtime_files)
        .or_else(|| latest_mtime_in_files(&tracked_files))
        .map(system_time_to_rfc3339);

    // Quick connectivity check
    if let Err(reason) = test_connection(settings, false).await {
        return VaultSyncStatus {
            state: "unreachable".into(),
            backend: settings.backend.clone(),
            local_updated_at: local_ts,
            vault_updated_at: None,
            detail: Some(reason),
            game_conflicts: Vec::new(),
        };
    }

    let sub_path = canonical_config_subpath(profile_id);
    let (state, vault_ts) = match download_raw_bytes(None, settings, &sub_path, "Sync Check").await {
        Ok(raw) => {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&raw) {
                // Recompute canonical config hash directly from the Vault's `files` object (ignoring
                // volatile `stats.json`) so both newly uploaded AND legacy bundles match accurately!
                let v_hash = val["files"]
                    .as_object()
                    .map(compute_config_hash)
                    .unwrap_or_else(|| val["contentHash"].as_str().unwrap_or("").to_string());
                let v_ts = val["updatedAt"]
                    .as_str()
                    .or_else(|| val["createdAt"].as_str())
                    .map(|s| s.to_string());
                if !v_hash.is_empty() && v_hash == local_hash {
                    ("synced".to_string(), v_ts)
                } else {
                    // Compare timestamps (with 15s skew tolerance)
                    let l_dt = local_ts
                        .as_deref()
                        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                    let v_dt = v_ts
                        .as_deref()
                        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                    match (l_dt, v_dt) {
                        (Some(l), Some(v)) if l.timestamp() > v.timestamp() + 15 => {
                            ("local_newer".to_string(), v_ts)
                        }
                        (Some(l), Some(v)) if v.timestamp() > l.timestamp() + 15 => {
                            ("vault_newer".to_string(), v_ts)
                        }
                        _ => ("local_newer".to_string(), v_ts),
                    }
                }
            } else {
                ("not_synced".to_string(), None)
            }
        }
        Err(_) => ("not_synced".to_string(), None),
    };

    // Check per-game saves using EXACT content-hash matching FIRST (so uploading a local save or
    // restoring from Vault ALWAYS transitions straight to `synced`, regardless of mtime/clock skew!)
    let mut game_conflicts: Vec<GameVaultSyncStatus> = Vec::new();
    for g in games.iter().filter(|x| !x.hidden).take(48) {
        let Some(save_dir) = discover_game_save_dir(g) else { continue };
        let Some((local_g_hash, local_g_mtime)) = compute_local_game_save_fingerprint(&save_dir)
        else {
            continue;
        };
        let l_ts = local_g_mtime.map(system_time_to_rfc3339);
        let g_sub = canonical_game_save_subpath(profile_id, &g.title);
        match download_raw_bytes(None, settings, &g_sub, &g.title).await {
            Ok(raw) => {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&raw) {
                    let v_hash = val["contentHash"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string())
                        .or_else(|| val["files"].as_object().map(compute_content_hash))
                        .unwrap_or_default();
                    let v_ts = val["updatedAt"]
                        .as_str()
                        .or_else(|| val["uploadedAt"].as_str())
                        .or_else(|| val["createdAt"].as_str())
                        .map(|s| s.to_string());

                    // Exact content match -> 100% synced!
                    if !v_hash.is_empty() && v_hash == local_g_hash {
                        continue;
                    }

                    let l_dt = l_ts
                        .as_deref()
                        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                    let v_dt = v_ts
                        .as_deref()
                        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                    let g_state = match (l_dt, v_dt) {
                        (Some(l), Some(v)) if v.timestamp() > l.timestamp() + 15 => "vault_newer",
                        _ => "local_newer",
                    };
                    game_conflicts.push(GameVaultSyncStatus {
                        game_id: g.id.clone(),
                        game_title: g.title.clone(),
                        state: g_state.to_string(),
                        local_updated_at: l_ts,
                        vault_updated_at: v_ts,
                        save_dir: Some(save_dir.to_string_lossy().to_string()),
                    });
                }
            }
            Err(_) => {
                // Local save folder exists but has not been uploaded to Save Vault yet
                game_conflicts.push(GameVaultSyncStatus {
                    game_id: g.id.clone(),
                    game_title: g.title.clone(),
                    state: "not_synced".to_string(),
                    local_updated_at: l_ts,
                    vault_updated_at: None,
                    save_dir: Some(save_dir.to_string_lossy().to_string()),
                });
            }
        }
    }

    VaultSyncStatus {
        state,
        backend: settings.backend.clone(),
        local_updated_at: local_ts,
        vault_updated_at: vault_ts,
        detail: None,
        game_conflicts,
    }
}

async fn download_raw_bytes(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    sub_path: &str,
    label: &str,
) -> Result<Vec<u8>, String> {
    if app.is_some() {
        emit_transfer(app, true, "download", label, 0, 0, 0);
    }
    let res = match settings.backend.as_str() {
        "ftp" => {
            let s = settings.clone();
            let base = s.ftp_remote_dir.trim().trim_end_matches('/');
            let full = format!(
                "{}/{}",
                if base.is_empty() { "/PrimeStation" } else { base },
                sub_path
            );
            let app_c = app.cloned();
            let lbl = label.to_string();
            tokio::task::spawn_blocking(move || {
                ftp_download_bytes(app_c.as_ref(), &s, &full, &lbl, 0)
            })
            .await
            .map_err(|e| e.to_string())?
        }
        "google_drive" => {
            if !settings.gdrive_local_sync_dir.trim().is_empty() {
                let root = PathBuf::from(settings.gdrive_local_sync_dir.trim());
                let full = root.join(sub_path.replace('/', std::path::MAIN_SEPARATOR_STR));
                let rref = format!("gdir:{}", full.to_string_lossy());
                gdrive_download_bytes(app, settings, &rref, label, 0).await
            } else {
                Err("Google Drive folder not configured".into())
            }
        }
        _ => {
            let s = settings.clone();
            let sp = sub_path.to_string();
            let app_c = app.cloned();
            let lbl = label.to_string();
            tokio::task::spawn_blocking(move || {
                let root = ensure_smb_mounted(&s, false)?;
                let full = root.join(sp.replace('/', std::path::MAIN_SEPARATOR_STR));
                smb_download_bytes(app_c.as_ref(), &s, &full.to_string_lossy(), &lbl)
            })
            .await
            .map_err(|e| e.to_string())?
        }
    };
    if app.is_some() {
        emit_transfer(app, false, "download", label, 0, 0, 0);
    }
    res
}

async fn upload_raw_bytes(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    sub_path: &str,
    label: &str,
    bytes: Vec<u8>,
) -> Result<String, String> {
    let total = bytes.len() as u64;
    emit_transfer(app, true, "upload", label, 0, total, 0);

    let res = match settings.backend.as_str() {
        "ftp" => {
            let s = settings.clone();
            let sp = sub_path.to_string();
            let app_c = app.cloned();
            let lbl = label.to_string();
            tokio::task::spawn_blocking(move || ftp_upload_bytes(app_c.as_ref(), &s, &sp, &lbl, &bytes))
                .await
                .map_err(|e| e.to_string())?
        }
        "google_drive" => gdrive_upload_bytes(app, settings, sub_path, label, &bytes).await,
        _ => {
            let s = settings.clone();
            let sp = sub_path.to_string();
            let app_c = app.cloned();
            let lbl = label.to_string();
            tokio::task::spawn_blocking(move || smb_upload_bytes(app_c.as_ref(), &s, &sp, &lbl, &bytes))
                .await
                .map_err(|e| e.to_string())?
        }
    };

    emit_transfer(app, false, "upload", label, total, total, 0);
    res
}

/// Auto-discovers a game's save directory across common Windows locations, Steam userdata,
/// developer subfolders (e.g. `Saved Games\CD Projekt Red\Cyberpunk 2077`), and emulator save folders.
pub fn discover_game_save_dir(game: &Game) -> Option<PathBuf> {
    let norm_title: String = game
        .title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if norm_title.len() < 3 {
        return None;
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(docs) = dirs::document_dir() {
        roots.push(docs.join("My Games"));
        roots.push(docs);
    }
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Saved Games"));
    }
    if let Some(local) = dirs::data_local_dir() {
        roots.push(local);
    }
    if let Some(roaming) = dirs::config_dir() {
        roots.push(roaming.join("Goldberg SteamEmu Saves"));
        roots.push(roaming.join("GSE Saves"));
        roots.push(roaming.join("EMPRESS"));
        roots.push(roaming);
    }
    #[cfg(target_os = "windows")]
    {
        roots.push(PathBuf::from(r"C:\Users\Public\Documents\Steam\RUNE"));
        roots.push(PathBuf::from(r"C:\Users\Public\Documents\Steam\CODEX"));
        roots.push(PathBuf::from(r"C:\Users\Public\Documents\OnlineFix"));
    }

    // 1. Direct AppID match in Steam userdata & Goldberg / RUNE / CODEX save dirs
    if let Some(aid) = &game.external_id {
        #[cfg(target_os = "windows")]
        {
            for steam_ud in [
                PathBuf::from(r"C:\Program Files (x86)\Steam\userdata"),
                PathBuf::from(r"C:\Program Files\Steam\userdata"),
            ] {
                if let Ok(rd) = fs::read_dir(&steam_ud) {
                    for user_ent in rd.flatten() {
                        let remote = user_ent.path().join(aid).join("remote");
                        if remote.is_dir() {
                            return Some(remote);
                        }
                        let base = user_ent.path().join(aid);
                        if base.is_dir() {
                            return Some(base);
                        }
                    }
                }
            }
        }
        for r in &roots {
            let p = r.join(aid);
            if p.is_dir() {
                return Some(p);
            }
        }
    }

    // 2. Fuzzy title match inside Documents / Saved Games / AppData (1 and 2 levels deep for Publisher\Game!)
    for r in roots {
        let Ok(rd) = fs::read_dir(&r) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let name_norm: String = entry
                .file_name()
                .to_string_lossy()
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect();
            if name_norm.len() >= 4
                && (name_norm == norm_title
                    || name_norm.contains(&norm_title)
                    || norm_title.contains(&name_norm))
            {
                return Some(p);
            }
            // Check 1 subfolder deep (e.g. `Saved Games\CD Projekt Red\Cyberpunk 2077`)
            if let Ok(sub_rd) = fs::read_dir(&p) {
                for sub_ent in sub_rd.flatten() {
                    let sp = sub_ent.path();
                    if !sp.is_dir() {
                        continue;
                    }
                    let sub_norm: String = sub_ent
                        .file_name()
                        .to_string_lossy()
                        .to_lowercase()
                        .chars()
                        .filter(|c| c.is_alphanumeric())
                        .collect();
                    if sub_norm.len() >= 4
                        && (sub_norm == norm_title
                            || sub_norm.contains(&norm_title)
                            || norm_title.contains(&sub_norm))
                    {
                        return Some(sp);
                    }
                }
            }
        }
    }
    None
}

// =========================================================================
// BACKEND 1: SAMBA / SMB (Windows UNC `\\host\share\...` or Local Mounted Share)
// =========================================================================

fn ensure_smb_mounted(settings: &SaveVaultSettings, is_hu: bool) -> Result<PathBuf, String> {
    let raw = settings.smb_path.trim();
    if raw.is_empty() {
        return Err(if is_hu {
            "Nincs megadva Samba / SMB útvonal (pl. \\\\192.168.1.10\\Backup\\PrimeStation)".into()
        } else {
            "Samba / SMB path is empty (e.g. \\\\192.168.1.10\\Backup\\PrimeStation)".into()
        });
    }
    #[cfg(target_os = "windows")]
    {
        if raw.starts_with(r"\\") && !settings.smb_username.trim().is_empty() {
            let parts: Vec<&str> = raw.trim_start_matches('\\').split('\\').collect();
            if parts.len() >= 2 {
                let share_root = format!(r"\\{}\{}", parts[0], parts[1]);
                let mut cmd = std::process::Command::new("net");
                cmd.args(["use", &share_root, &format!("/user:{}", settings.smb_username.trim())]);
                if !settings.smb_password.is_empty() {
                    cmd.arg(&settings.smb_password);
                }
                cmd.arg("/persistent:no");
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
                let _ = cmd.status();
            }
        }
    }
    let root = PathBuf::from(raw);
    fs::create_dir_all(&root).map_err(|e| {
        if is_hu {
            format!("Az SMB megosztás nem érhető el ({e})")
        } else {
            format!("Cannot access SMB share ({e})")
        }
    })?;
    Ok(root)
}

fn smb_test(settings: &SaveVaultSettings, is_hu: bool) -> Result<(), String> {
    let root = ensure_smb_mounted(settings, is_hu)?;
    let probe = root.join(".primestation_vault_probe");
    fs::write(&probe, b"ok").map_err(|e| {
        if is_hu {
            format!("Nincs írási jogosultság a mappára ({e})")
        } else {
            format!("Write permission denied ({e})")
        }
    })?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

fn smb_upload_bytes(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    sub_path: &str,
    label: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let root = ensure_smb_mounted(settings, false)?;
    let full = root.join(sub_path.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut f = fs::File::create(&full).map_err(|e| e.to_string())?;
    let total = bytes.len() as u64;
    let start = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut done: u64 = 0;

    for chunk in bytes.chunks(65_536) {
        f.write_all(chunk).map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) || done == total {
            let secs = start.elapsed().as_secs_f64().max(0.005);
            let bps = ((done as f64 * 8.0) / secs) as u64;
            emit_transfer(app, true, "upload", label, done, total, bps);
            last_emit = Instant::now();
        }
    }
    let _ = f.flush();
    Ok(full.to_string_lossy().to_string())
}

fn smb_download_bytes(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    remote_ref: &str,
    label: &str,
) -> Result<Vec<u8>, String> {
    let _ = ensure_smb_mounted(settings, false);
    let mut f = fs::File::open(remote_ref).map_err(|e| format!("SMB read failed: {e}"))?;
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut out = Vec::with_capacity(total as usize);
    let mut buf = [0u8; 65_536];
    let start = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut done: u64 = 0;

    loop {
        let n = f.read(&mut buf).map_err(|e| format!("SMB read failed: {e}"))?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        done += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) || (total > 0 && done >= total) {
            let secs = start.elapsed().as_secs_f64().max(0.005);
            let bps = ((done as f64 * 8.0) / secs) as u64;
            emit_transfer(app, true, "download", label, done, total.max(done), bps);
            last_emit = Instant::now();
        }
    }
    Ok(out)
}

// =========================================================================
// BACKEND 2: PURE-RUST PASSIVE FTP (RFC 959 — ZERO EXTRA CRATES!)
// =========================================================================

fn ftp_read_reply(reader: &mut BufReader<TcpStream>) -> Result<(u16, String), String> {
    let mut line = String::new();
    let mut full = String::new();
    let mut code: u16;
    loop {
        line.clear();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("FTP server closed connection".into());
        }
        full.push_str(&line);
        if line.len() >= 4 {
            if let Ok(c) = line[..3].parse::<u16>() {
                code = c;
                if line.as_bytes()[3] == b' ' {
                    return Ok((code, full));
                }
            }
        }
    }
}

fn ftp_cmd(
    stream: &mut TcpStream,
    reader: &mut BufReader<TcpStream>,
    cmd: &str,
) -> Result<(u16, String), String> {
    stream
        .write_all(format!("{}\r\n", cmd).as_bytes())
        .map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;
    ftp_read_reply(reader)
}

fn ftp_connect(
    settings: &SaveVaultSettings,
    is_hu: bool,
) -> Result<(TcpStream, BufReader<TcpStream>), String> {
    let host = settings.ftp_host.trim();
    if host.is_empty() {
        return Err(if is_hu {
            "Nincs megadva FTP szerver cím".into()
        } else {
            "FTP host is empty".into()
        });
    }
    let port = if settings.ftp_port == 0 { 21 } else { settings.ftp_port };
    let addr = format!("{}:{}", host, port);
    let sock = addr
        .to_socket_addrs()
        .map_err(|e| {
            if is_hu {
                format!("Nem sikerült feloldani a szerver címet ({}): {e}", addr)
            } else {
                format!("Cannot resolve {} ({e})", addr)
            }
        })?
        .next()
        .ok_or_else(|| format!("Cannot resolve {}", addr))?;
    let mut stream = TcpStream::connect_timeout(&sock, Duration::from_secs(4)).map_err(|e| {
        if is_hu {
            format!("Nem sikerült csatlakozni a szerverhez ({}): {e}", addr)
        } else {
            format!("Cannot connect to {} ({e})", addr)
        }
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(8)));
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);

    let (code, msg) = ftp_read_reply(&mut reader)?;
    if code >= 400 {
        return Err(format!("FTP {}: {}", code, msg.trim()));
    }
    let user = if settings.ftp_username.trim().is_empty() {
        "anonymous"
    } else {
        settings.ftp_username.trim()
    };
    let (u_code, u_msg) = ftp_cmd(&mut stream, &mut reader, &format!("USER {}", user))?;
    if u_code == 331 {
        let (p_code, p_msg) =
            ftp_cmd(&mut stream, &mut reader, &format!("PASS {}", settings.ftp_password))?;
        if p_code >= 400 {
            return Err(if is_hu {
                format!("Hibás FTP felhasználónév vagy jelszó ({})", p_code)
            } else {
                format!("FTP authentication failed ({}): {}", p_code, p_msg.trim())
            });
        }
    } else if u_code >= 400 {
        return Err(if is_hu {
            format!("Az FTP szerver elutasította a felhasználónevet ({})", u_code)
        } else {
            format!("FTP USER rejected ({}): {}", u_code, u_msg.trim())
        });
    }
    let _ = ftp_cmd(&mut stream, &mut reader, "TYPE I");
    Ok((stream, reader))
}

fn ftp_open_pasv(
    stream: &mut TcpStream,
    reader: &mut BufReader<TcpStream>,
    fallback_host: &str,
) -> Result<TcpStream, String> {
    let (code, msg) = ftp_cmd(stream, reader, "PASV")?;
    if code != 227 {
        return Err(format!("FTP PASV failed ({}): {}", code, msg.trim()));
    }
    let start = msg.find('(').ok_or("Invalid PASV response")? + 1;
    let end = msg.find(')').ok_or("Invalid PASV response")?;
    let nums: Vec<u16> = msg[start..end]
        .split(',')
        .filter_map(|n| n.trim().parse::<u16>().ok())
        .collect();
    if nums.len() != 6 {
        return Err("Invalid PASV address".into());
    }
    let data_port = nums[4] * 256 + nums[5];
    let ip = format!("{}.{}.{}.{}", nums[0], nums[1], nums[2], nums[3]);
    let target = if ip == "0.0.0.0" {
        format!("{}:{}", fallback_host, data_port)
    } else {
        format!("{}:{}", ip, data_port)
    };
    let ds = TcpStream::connect(&target)
        .or_else(|_| TcpStream::connect(format!("{}:{}", fallback_host, data_port)))
        .map_err(|e| format!("FTP data channel failed: {e}"))?;
    let _ = ds.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = ds.set_write_timeout(Some(Duration::from_secs(30)));
    Ok(ds)
}

fn ftp_ensure_dirs(stream: &mut TcpStream, reader: &mut BufReader<TcpStream>, full_dir: &str) {
    let mut acc = String::new();
    for seg in full_dir.split('/').filter(|s| !s.is_empty()) {
        acc.push('/');
        acc.push_str(seg);
        let _ = ftp_cmd(stream, reader, &format!("MKD {}", acc));
    }
}

fn ftp_test(settings: &SaveVaultSettings, is_hu: bool) -> Result<(), String> {
    let (mut stream, mut reader) = ftp_connect(settings, is_hu)?;
    let base = settings.ftp_remote_dir.trim().trim_end_matches('/');
    let dir = if base.is_empty() { "/PrimeStation" } else { base };
    ftp_ensure_dirs(&mut stream, &mut reader, dir);
    let _ = ftp_cmd(&mut stream, &mut reader, "QUIT");
    Ok(())
}

fn ftp_upload_bytes(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    sub_path: &str,
    label: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let (mut stream, mut reader) = ftp_connect(settings, false)?;
    let base = settings.ftp_remote_dir.trim().trim_end_matches('/');
    let remote_full = format!(
        "{}/{}",
        if base.is_empty() { "/PrimeStation" } else { base },
        sub_path
    );
    if let Some((dir, _)) = remote_full.rsplit_once('/') {
        ftp_ensure_dirs(&mut stream, &mut reader, dir);
    }
    let mut data = ftp_open_pasv(&mut stream, &mut reader, settings.ftp_host.trim())?;
    let (c, m) = ftp_cmd(&mut stream, &mut reader, &format!("STOR {}", remote_full))?;
    if c >= 400 {
        return Err(format!("FTP STOR rejected ({}): {}", c, m.trim()));
    }
    let total = bytes.len() as u64;
    let start = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut done: u64 = 0;

    for chunk in bytes.chunks(32_768) {
        data.write_all(chunk).map_err(|e| e.to_string())?;
        done += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) || done == total {
            let secs = start.elapsed().as_secs_f64().max(0.005);
            let bps = ((done as f64 * 8.0) / secs) as u64;
            emit_transfer(app, true, "upload", label, done, total, bps);
            last_emit = Instant::now();
        }
    }
    drop(data);
    let (done_c, done_m) = ftp_read_reply(&mut reader)?;
    let _ = ftp_cmd(&mut stream, &mut reader, "QUIT");
    if done_c >= 400 {
        return Err(format!("FTP transfer failed ({}): {}", done_c, done_m.trim()));
    }
    Ok(remote_full)
}

fn ftp_download_bytes(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    remote_full: &str,
    label: &str,
    expected_size: u64,
) -> Result<Vec<u8>, String> {
    let (mut stream, mut reader) = ftp_connect(settings, false)?;
    let mut data = ftp_open_pasv(&mut stream, &mut reader, settings.ftp_host.trim())?;
    let (c, m) = ftp_cmd(&mut stream, &mut reader, &format!("RETR {}", remote_full))?;
    if c >= 400 {
        return Err(format!("FTP RETR rejected ({}): {}", c, m.trim()));
    }
    let mut out = Vec::with_capacity(expected_size as usize);
    let mut buf = [0u8; 32_768];
    let start = Instant::now();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut done: u64 = 0;

    loop {
        let n = data.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        done += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            let secs = start.elapsed().as_secs_f64().max(0.005);
            let bps = ((done as f64 * 8.0) / secs) as u64;
            emit_transfer(app, true, "download", label, done, expected_size.max(done), bps);
            last_emit = Instant::now();
        }
    }
    drop(data);
    let _ = ftp_read_reply(&mut reader);
    let _ = ftp_cmd(&mut stream, &mut reader, "QUIT");
    Ok(out)
}

/// Auto-detects Google Drive for Desktop mirrored folder (e.g. `G:\My Drive\PrimeStation`)
/// so Windows users already signed into Google Drive need ZERO manual OAuth setup!
pub fn auto_detect_gdrive_folder() -> Option<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "windows")]
    {
        for letter in ['G', 'H', 'I', 'D', 'E', 'F'] {
            for sub in ["My Drive", "Saját meghajtó", "Sajat meghajto", "Google Drive"] {
                candidates.push(PathBuf::from(format!("{}:\\{}", letter, sub)));
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Google Drive").join("My Drive"));
        candidates.push(home.join("Google Drive"));
    }
    for base in candidates {
        if base.is_dir() {
            let ps_dir = base.join("PrimeStation");
            let _ = fs::create_dir_all(&ps_dir);
            return Some(ps_dir.to_string_lossy().to_string());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn find_google_drive_exe() -> Option<PathBuf> {
    for base in [
        PathBuf::from(r"C:\Program Files\Google\Drive File Stream"),
        PathBuf::from(r"C:\Program Files (x86)\Google\Drive File Stream"),
    ] {
        if let Ok(rd) = fs::read_dir(&base) {
            let mut dirs: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            dirs.reverse();
            for d in dirs {
                let exe = d.join("GoogleDriveFS.exe");
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
        let direct = base.join("GoogleDriveFS.exe");
        if direct.is_file() {
            return Some(direct);
        }
    }
    None
}

pub async fn install_google_drive_app(app: Option<&AppHandle>, is_hu: bool) -> Result<String, String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        return Err(if is_hu {
            "Az automatikus Google Drive telepítő csak Windows rendszeren támogatott.".into()
        } else {
            "Automatic Google Drive installer is supported on Windows.".into()
        });
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(exe) = find_google_drive_exe() {
            let _ = std::process::Command::new(&exe).spawn();
            return Ok(if is_hu {
                "A Google Drive már telepítve van — elindítottuk a bejelentkezéshez!".into()
            } else {
                "Google Drive is already installed — launched for sign-in!".into()
            });
        }

        let installer_path = std::env::temp_dir().join("PrimeStation_GoogleDriveSetup.exe");
        let url = "https://dl.google.com/drive-file-stream/GoogleDriveSetup.exe";
        crate::logger::info("save_vault", "Downloading official Google Drive for Desktop installer...");

        let client = Client::builder()
            .timeout(Duration::from_secs(300))
            .user_agent("PrimeStation/1.1.0")
            .build()
            .map_err(|e| e.to_string())?;

        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| {
                if is_hu {
                    format!("Nem sikerült letölteni a Google Drive telepítőt: {e}")
                } else {
                    format!("Failed to download Google Drive installer: {e}")
                }
            })?;
        if !resp.status().is_success() {
            return Err(format!(
                "Google Drive installer HTTP {}",
                resp.status().as_u16()
            ));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        if bytes.len() < 1_000_000 {
            return Err(if is_hu {
                "A letöltött Google Drive telepítő sérült vagy túl kicsi.".into()
            } else {
                "Downloaded Google Drive installer appears incomplete.".into()
            });
        }
        fs::write(&installer_path, &bytes).map_err(|e| e.to_string())?;

        if let Some(handle) = app {
            crate::launcher::set_primestation_topmost(handle, false, false);
        }

        let inst_p = installer_path.clone();
        let silent_ok = tokio::task::spawn_blocking(move || {
            use std::os::windows::process::CommandExt;
            std::process::Command::new(&inst_p)
                .args(["--silent", "--skip_launch_new"])
                .creation_flags(0x0800_0000)
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        })
        .await
        .unwrap_or(false);

        if silent_ok {
            if let Some(exe) = find_google_drive_exe() {
                let _ = std::process::Command::new(&exe).spawn();
            }
            let _ = fs::remove_file(&installer_path);
            crate::logger::info("save_vault", "Google Drive for Desktop installed silently!");
            return Ok(if is_hu {
                "Google Drive sikeresen telepítve! Jelentkezz be a Google-fiókodba, majd kattints a Csatlakoztatás gombra.".into()
            } else {
                "Google Drive installed successfully! Sign in to your Google account, then click Connect.".into()
            });
        }

        // Fallback: launch interactive installer visibly so user can complete setup smoothly
        let _ = std::process::Command::new(&installer_path).spawn();
        Ok(if is_hu {
            "A Google Drive telepítő letöltve és elindítva! A telepítés és bejelentkezés után kattints a Csatlakoztatás gombra.".into()
        } else {
            "Google Drive installer downloaded and launched! After setup & sign-in, click Connect.".into()
        })
    }
}

#[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
pub async fn sign_in_google_drive(is_hu: bool) -> Result<(String, String), String> {
    if let Some(dir) = auto_detect_gdrive_folder() {
        return Ok((dir, "Google Drive Desktop".to_string()));
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(exe) = find_google_drive_exe() {
            let _ = std::process::Command::new(&exe).spawn();
            return Err(if is_hu {
                "A Google Drive alkalmazás elindult — jelentkezz be a Google-fiókodba, majd kattints ide újra a csatlakoztatáshoz!".into()
            } else {
                "Google Drive Desktop launched — sign in to your Google account, then click Sign in again to connect!".into()
            });
        }
    }
    Err("GDRIVE_NOT_INSTALLED".into())
}

// =========================================================================
// BACKEND 3: GOOGLE DRIVE (Desktop Sync Folder OR Direct Drive v3 REST API)
// =========================================================================

async fn gdrive_test(settings: &SaveVaultSettings, is_hu: bool) -> Result<(), String> {
    if !settings.gdrive_local_sync_dir.trim().is_empty() {
        let p = PathBuf::from(settings.gdrive_local_sync_dir.trim());
        fs::create_dir_all(&p).map_err(|e| {
            if is_hu {
                format!("A Google Drive mappa nem érhető el ({e})")
            } else {
                format!("Google Drive folder error ({e})")
            }
        })?;
        let probe = p.join(".primestation_vault_probe");
        fs::write(&probe, b"ok").map_err(|e| {
            if is_hu {
                format!("Nincs írási jog a Google Drive mappára ({e})")
            } else {
                format!("Write permission denied ({e})")
            }
        })?;
        let _ = fs::remove_file(&probe);
        return Ok(());
    }
    let token = settings.gdrive_access_token.trim();
    if token.is_empty() {
        return Err(if is_hu {
            "Nincs csatlakoztatott Google-fiók vagy Google Drive mappa.".into()
        } else {
            "No Google account or Google Drive sync folder connected.".into()
        });
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get("https://www.googleapis.com/drive/v3/about?fields=user(displayName,emailAddress)")
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(if is_hu {
            format!("Google Drive hitelesítési hiba (HTTP {})", resp.status().as_u16())
        } else {
            format!("Google Drive API error HTTP {}", resp.status().as_u16())
        });
    }
    Ok(())
}

async fn gdrive_upload_bytes(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    sub_path: &str,
    label: &str,
    bytes: &[u8],
) -> Result<String, String> {
    if !settings.gdrive_local_sync_dir.trim().is_empty() {
        let root = PathBuf::from(settings.gdrive_local_sync_dir.trim());
        let full = root.join(sub_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut f = fs::File::create(&full).map_err(|e| e.to_string())?;
        let total = bytes.len() as u64;
        let start = Instant::now();
        let mut last_emit = Instant::now() - Duration::from_secs(1);
        let mut done: u64 = 0;
        for chunk in bytes.chunks(65_536) {
            f.write_all(chunk).map_err(|e| e.to_string())?;
            done += chunk.len() as u64;
            if last_emit.elapsed() >= Duration::from_millis(120) || done == total {
                let secs = start.elapsed().as_secs_f64().max(0.005);
                let bps = ((done as f64 * 8.0) / secs) as u64;
                emit_transfer(app, true, "upload", label, done, total, bps);
                last_emit = Instant::now();
            }
        }
        return Ok(format!("gdir:{}", full.to_string_lossy()));
    }

    let token = settings.gdrive_access_token.trim();
    if token.is_empty() {
        return Err("Google Drive not configured".into());
    }
    let start = Instant::now();
    let total = bytes.len() as u64;
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let file_name = sub_path.replace('/', "_");
    let mut meta = serde_json::json!({ "name": file_name });
    if !settings.gdrive_folder_id.trim().is_empty() {
        meta["parents"] = serde_json::json!([settings.gdrive_folder_id.trim()]);
    }

    let boundary = format!("psvault_{}", Uuid::new_v4().simple());
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{b}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{m}\r\n--{b}\r\nContent-Type: application/octet-stream\r\n\r\n",
            b = boundary,
            m = meta
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());

    let resp = client
        .post("https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart&fields=id,name")
        .bearer_auth(token)
        .header(
            "Content-Type",
            format!("multipart/related; boundary={}", boundary),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        return Err(format!("Google Drive upload HTTP {}", resp.status().as_u16()));
    }
    let secs = start.elapsed().as_secs_f64().max(0.005);
    emit_transfer(app, true, "upload", label, total, total, ((total as f64 * 8.0) / secs) as u64);
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let fid = v["id"].as_str().ok_or("Missing Drive file ID")?;
    Ok(format!("gdrive:{}", fid))
}

async fn gdrive_download_bytes(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    remote_ref: &str,
    label: &str,
    expected_size: u64,
) -> Result<Vec<u8>, String> {
    if let Some(local_p) = remote_ref.strip_prefix("gdir:") {
        let mut f = fs::File::open(local_p).map_err(|e| format!("Google Drive read failed: {e}"))?;
        let total = f.metadata().map(|m| m.len()).unwrap_or(expected_size);
        let mut out = Vec::with_capacity(total as usize);
        let mut buf = [0u8; 65_536];
        let start = Instant::now();
        let mut last_emit = Instant::now() - Duration::from_secs(1);
        let mut done: u64 = 0;
        loop {
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
            done += n as u64;
            if last_emit.elapsed() >= Duration::from_millis(120) {
                let secs = start.elapsed().as_secs_f64().max(0.005);
                emit_transfer(app, true, "download", label, done, total.max(done), ((done as f64 * 8.0) / secs) as u64);
                last_emit = Instant::now();
            }
        }
        return Ok(out);
    }
    let fid = remote_ref.strip_prefix("gdrive:").unwrap_or(remote_ref);
    let token = settings.gdrive_access_token.trim();
    if token.is_empty() {
        return Err("Google Drive API token missing".into());
    }
    let start = Instant::now();
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(format!("https://www.googleapis.com/drive/v3/files/{}?alt=media", fid))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Google Drive download HTTP {}", resp.status().as_u16()));
    }
    let total = resp.content_length().unwrap_or(expected_size);
    let mut out = Vec::with_capacity(total as usize);
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        out.extend_from_slice(&chunk);
        let done = out.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            let secs = start.elapsed().as_secs_f64().max(0.005);
            emit_transfer(app, true, "download", label, done, total.max(done), ((done as f64 * 8.0) / secs) as u64);
            last_emit = Instant::now();
        }
    }
    Ok(out)
}

fn sanitize_slug(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let trimmed = s.trim_matches('_');
    if trimmed.is_empty() {
        "Game".to_string()
    } else {
        trimmed.chars().take(40).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_save_fingerprint_matches_uploaded_bundle_hash_identically() {
        let dir = std::env::temp_dir().join(format!("ps_vault_test_{}", Uuid::new_v4()));
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("slot1.sav"), b"hello-save-data-1").unwrap();
        fs::write(dir.join("sub").join("meta.bin"), b"\x01\x02\x03\x04").unwrap();

        let (fp_hash, fp_mtime) = compute_local_game_save_fingerprint(&dir).unwrap();
        assert!(fp_mtime.is_some());

        // Simulate `backup_game_saves` map hashing
        let mut files_map = serde_json::Map::new();
        for (rel, path, _) in collect_sorted_save_entries(&dir) {
            use base64::Engine;
            let bytes = fs::read(path).unwrap();
            files_map.insert(
                rel,
                serde_json::Value::String(base64::engine::general_purpose::STANDARD.encode(bytes)),
            );
        }
        let map_hash = compute_content_hash(&files_map);
        assert_eq!(fp_hash, map_hash);

        // Verify config hash ignores volatile stats.json
        let mut cfg_a = serde_json::Map::new();
        cfg_a.insert("settings.json".into(), serde_json::Value::String("{\"a\":1}".into()));
        cfg_a.insert("stats.json".into(), serde_json::Value::String("{\"uptime\":10}".into()));
        let mut cfg_b = cfg_a.clone();
        cfg_b.insert("stats.json".into(), serde_json::Value::String("{\"uptime\":999}".into()));
        assert_eq!(compute_config_hash(&cfg_a), compute_config_hash(&cfg_b));

        let _ = fs::remove_dir_all(&dir);
    }
}
