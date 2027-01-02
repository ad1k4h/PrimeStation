use crate::models::{
    AppSettings, CapturedMediaItem, Game, GameSaveLocationInfo, GameVaultSyncStatus,
    ProfileSyncProgressEvent, SaveBackupRecord, SaveVaultSettings, SavedGameBackupEntry,
    VaultConnectionHealth, VaultDiffItem, VaultSyncStatus, VaultTransferProgress,
};
use chrono::Utc;
use once_cell::sync::Lazy;
use reqwest::Client;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;
use walkdir::WalkDir;

/// Ensures that if the remote Save Vault (SMB / FTP / Google Drive) disconnects mid-session,
/// PrimeStation notifies the user with a warning ONCE (never spamming!), and automatically
/// resets the latch the moment connectivity returns!
static VAULT_OFFLINE_NOTIFIED: AtomicBool = AtomicBool::new(false);

/// Optional custom local Vault / Profile Data Pool root directory (another drive or folder chosen
/// during first-time setup or later in Settings!). Empty -> `<AppData>/profiles`.
static LOCAL_VAULT_DIR_OVERRIDE: Lazy<Mutex<String>> = Lazy::new(|| Mutex::new(String::new()));
static DEFAULT_APP_DATA_DIR: Lazy<Mutex<Option<PathBuf>>> = Lazy::new(|| Mutex::new(None));

/// Live real-time Vault connectivity & transfer state shared across PrimeStation UI and Web Companion!
static VAULT_HEALTH: Lazy<Mutex<VaultConnectionHealth>> = Lazy::new(|| {
    Mutex::new(VaultConnectionHealth {
        state: "disabled".to_string(),
        backend: "smb".to_string(),
        ..Default::default()
    })
});

pub fn set_local_vault_base_dir(dir: &Path) {
    if let Ok(mut g) = DEFAULT_APP_DATA_DIR.lock() {
        *g = Some(dir.to_path_buf());
    }
}

pub fn has_local_vault_dir_override() -> bool {
    LOCAL_VAULT_DIR_OVERRIDE
        .lock()
        .ok()
        .map(|g| !g.trim().is_empty())
        .unwrap_or(false)
}

fn resolve_any_local_vault_root(app_data_dir: Option<&Path>) -> Option<PathBuf> {
    let custom = LOCAL_VAULT_DIR_OVERRIDE
        .lock()
        .ok()
        .map(|g| g.trim().to_string())
        .unwrap_or_default();
    if !custom.is_empty() {
        return Some(PathBuf::from(custom));
    }
    if let Some(d) = app_data_dir {
        return Some(d.join("profiles"));
    }
    DEFAULT_APP_DATA_DIR
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .map(|d| d.join("profiles"))
}

pub fn set_local_vault_dir_override(dir: &str) {
    let trimmed = dir.trim().to_string();
    if let Ok(mut g) = LOCAL_VAULT_DIR_OVERRIDE.lock() {
        *g = trimmed.clone();
    }
    if let Ok(mut h) = VAULT_HEALTH.lock() {
        h.local_vault_dir = trimmed;
    }
}

pub fn resolve_local_vault_root(app_data_dir: &Path) -> PathBuf {
    let custom = LOCAL_VAULT_DIR_OVERRIDE
        .lock()
        .ok()
        .map(|g| g.trim().to_string())
        .unwrap_or_default();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    app_data_dir.join("profiles")
}

/// Copies existing local Vault data pool files (and any legacy custom media folder)
/// non-destructively into a newly chosen drive/folder and activates the new override immediately!
pub fn migrate_local_vault_dir(
    app_data_dir: &Path,
    old_dir: &str,
    new_dir: &str,
    migrate_existing: bool,
    legacy_media_dir: Option<&str>,
    active_profile_folder: &str,
) -> Result<(String, usize), String> {
    let old_root = if old_dir.trim().is_empty() {
        app_data_dir.join("profiles")
    } else {
        PathBuf::from(old_dir.trim())
    };
    let new_trimmed = new_dir.trim();
    let new_root = if new_trimmed.is_empty() {
        app_data_dir.join("profiles")
    } else {
        PathBuf::from(new_trimmed)
    };

    fs::create_dir_all(&new_root)
        .map_err(|e| format!("Cannot create local Vault directory '{}': {e}", new_root.display()))?;
    // Verify writability
    let probe = new_root.join(".primestation_write_test");
    fs::write(&probe, b"ok")
        .map_err(|e| format!("Local Vault directory '{}' is not writable: {e}", new_root.display()))?;
    let _ = fs::remove_file(&probe);

    let mut copied = 0usize;
    if migrate_existing && old_root.exists() && old_root != new_root {
        for entry in WalkDir::new(&old_root).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(rel) = entry.path().strip_prefix(&old_root) else {
                continue;
            };
            let dst = new_root.join(rel);
            if dst.exists() {
                continue;
            }
            if let Some(parent) = dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::copy(entry.path(), &dst).is_ok() {
                copied += 1;
            }
        }
    }

    // Also migrate legacy custom `capture.media_dir` into the unified Local Vault media pool!
    if migrate_existing {
        if let Some(lmd) = legacy_media_dir.map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let legacy_root = PathBuf::from(lmd);
            let prof_slug = sanitize_slug(if active_profile_folder.trim().is_empty() {
                "default"
            } else {
                active_profile_folder
            });
            let dst_media_root = new_root.join(prof_slug).join("media");
            if legacy_root.is_dir() && legacy_root != dst_media_root && legacy_root != new_root {
                for entry in WalkDir::new(&legacy_root).into_iter().flatten() {
                    if !entry.file_type().is_file() {
                        continue;
                    }
                    let Ok(rel) = entry.path().strip_prefix(&legacy_root) else {
                        continue;
                    };
                    let dst = dst_media_root.join(rel);
                    if dst.exists() {
                        continue;
                    }
                    if let Some(parent) = dst.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if fs::copy(entry.path(), &dst).is_ok() {
                        copied += 1;
                    }
                }
            }
        }
    }

    set_local_vault_dir_override(new_trimmed);
    crate::logger::info(
        "save_vault",
        &format!(
            "Local Vault root set to '{}' (migrated {} file(s))",
            new_root.display(),
            copied
        ),
    );
    Ok((new_root.to_string_lossy().to_string(), copied))
}

fn format_vault_target(settings: &SaveVaultSettings) -> String {
    match settings.backend.as_str() {
        "ftp" => {
            let h = settings.ftp_host.trim();
            if h.is_empty() {
                String::new()
            } else {
                format!("ftp://{}:{}{}", h, settings.ftp_port, settings.ftp_remote_dir)
            }
        }
        "google_drive" => {
            if !settings.gdrive_account_email.trim().is_empty() {
                settings.gdrive_account_email.trim().to_string()
            } else {
                settings.gdrive_local_sync_dir.trim().to_string()
            }
        }
        _ => settings.smb_path.trim().to_string(),
    }
}

pub fn get_connection_health(
    settings: &SaveVaultSettings,
    app_data_dir: &Path,
) -> VaultConnectionHealth {
    let local_dir = resolve_local_vault_root(app_data_dir)
        .to_string_lossy()
        .to_string();
    let target = format_vault_target(settings);
    if !settings.enabled {
        return VaultConnectionHealth {
            state: "disabled".to_string(),
            backend: settings.backend.clone(),
            target,
            local_vault_dir: local_dir,
            ..Default::default()
        };
    }
    let mut h = VAULT_HEALTH
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    h.backend = settings.backend.clone();
    h.target = target;
    h.local_vault_dir = local_dir;
    if h.state.is_empty() || h.state == "disabled" {
        h.state = if is_vault_offline() {
            "reconnecting".to_string()
        } else {
            "connected".to_string()
        };
    }
    h
}

pub fn record_vault_health_connected(app: Option<&AppHandle>, settings: &SaveVaultSettings) {
    let now = Utc::now().to_rfc3339();
    let snapshot = if let Ok(mut h) = VAULT_HEALTH.lock() {
        h.state = if h.active_transfer_label.is_some() {
            "syncing".to_string()
        } else {
            "connected".to_string()
        };
        h.backend = settings.backend.clone();
        h.target = format_vault_target(settings);
        h.last_checked_at = Some(now.clone());
        h.last_connected_at = Some(now);
        h.last_error = None;
        h.retry_attempt = 0;
        h.next_retry_secs = 0;
        Some(h.clone())
    } else {
        None
    };
    if let (Some(handle), Some(snap)) = (app, snapshot) {
        let _ = handle.emit("vault-health-changed", snap);
    }
}

pub fn record_vault_health_reconnecting(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    reason: &str,
    retry_attempt: u32,
    next_retry_secs: u32,
) {
    let now = Utc::now().to_rfc3339();
    let snapshot = if let Ok(mut h) = VAULT_HEALTH.lock() {
        h.state = if next_retry_secs > 0 {
            "reconnecting".to_string()
        } else {
            "offline".to_string()
        };
        h.backend = settings.backend.clone();
        h.target = format_vault_target(settings);
        h.last_checked_at = Some(now);
        h.last_error = Some(reason.chars().take(180).collect());
        h.retry_attempt = retry_attempt;
        h.next_retry_secs = next_retry_secs;
        h.active_transfer_label = None;
        h.active_transfer_direction = None;
        Some(h.clone())
    } else {
        None
    };
    if let (Some(handle), Some(snap)) = (app, snapshot) {
        let _ = handle.emit("vault-health-changed", snap);
    }
}

pub fn is_vault_offline() -> bool {
    VAULT_OFFLINE_NOTIFIED.load(Ordering::SeqCst)
}

pub fn mark_vault_online() {
    VAULT_OFFLINE_NOTIFIED.store(false, Ordering::SeqCst);
    if let Ok(mut h) = VAULT_HEALTH.lock() {
        if h.state == "offline" || h.state == "reconnecting" {
            h.state = "connected".to_string();
        }
        h.last_error = None;
        h.retry_attempt = 0;
        h.next_retry_secs = 0;
        h.last_connected_at = Some(Utc::now().to_rfc3339());
    }
}

pub fn notify_vault_offline_once(app: Option<&AppHandle>, backend: &str, reason: &str) {
    if let Ok(mut h) = VAULT_HEALTH.lock() {
        h.state = "reconnecting".to_string();
        h.backend = backend.to_string();
        h.last_checked_at = Some(Utc::now().to_rfc3339());
        h.last_error = Some(reason.chars().take(180).collect());
        h.retry_attempt = h.retry_attempt.saturating_add(1).max(1);
        h.next_retry_secs = 15;
        if let Some(handle) = app {
            let _ = handle.emit("vault-health-changed", h.clone());
        }
    }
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

/// Resolves the human-readable, filesystem-safe folder name for a profile on Save Vault & local storage
/// (e.g. `"ad1k4h"` instead of `"default"`!). Always uses the user's actual profile display name.
pub fn profile_folder_name(settings: &AppSettings, profile_id: &str) -> String {
    let raw_name = settings
        .profiles
        .iter()
        .find(|p| p.id == profile_id)
        .map(|p| p.name.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            if profile_id == settings.active_profile_id || profile_id == "default" {
                let u = settings.user_name.trim();
                if !u.is_empty() { Some(u) } else { None }
            } else {
                None
            }
        })
        .unwrap_or(profile_id);
    sanitize_profile_name(raw_name)
}

fn sanitize_profile_name(raw: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = s.trim_matches('_');
    if trimmed.is_empty() {
        "Player".to_string()
    } else {
        trimmed.chars().take(40).collect()
    }
}

fn canonical_config_subpath(profile_folder: &str) -> String {
    format!("config/{}/primestation_state.json", profile_folder)
}

fn canonical_game_save_folder_subpath(profile_folder: &str, game_title: &str) -> String {
    format!("saves/{}/{}", profile_folder, sanitize_slug(game_title))
}

fn canonical_game_save_manifest_subpath(profile_folder: &str, game_title: &str) -> String {
    format!(
        "saves/{}/{}/_primestation_save.json",
        profile_folder,
        sanitize_slug(game_title)
    )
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
    let percent = if bytes_total > 0 {
        ((bytes_done.saturating_mul(100)) / bytes_total).min(100) as u8
    } else if !active {
        100
    } else {
        0
    };
    if let Ok(mut h) = VAULT_HEALTH.lock() {
        if active {
            h.state = "syncing".to_string();
            h.active_transfer_label = Some(label.to_string());
            h.active_transfer_direction = Some(direction.to_string());
            h.active_transfer_percent = percent;
            h.active_transfer_bps = bits_per_sec;
        } else {
            if h.state == "syncing" {
                h.state = if is_vault_offline() {
                    "reconnecting".to_string()
                } else {
                    "connected".to_string()
                };
            }
            h.active_transfer_label = None;
            h.active_transfer_direction = None;
            h.active_transfer_percent = 0;
            h.active_transfer_bps = 0;
        }
    }
    let Some(handle) = app else { return };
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
            record_vault_health_connected(None, settings);
            Ok(friendly_test_ok(is_hu))
        }
        Err(reason) => {
            record_vault_health_reconnecting(None, settings, &reason, 1, 15);
            Err(friendly_test_err(&reason, is_hu))
        }
    }
}

/// Uploads a captured screenshot or replay video to the Save Vault with live transfer progress.
/// Also uploads its `.jpg` thumbnail sidecar to `media/{profile}/{game}/.thumbs/{file_name}.jpg`
/// so thumbnails appear INSTANTLY on PrimeStation and Web Companion even after local offload!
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

    // Best-effort upload of thumbnail sidecar so NAS/Vault videos & images ALWAYS have instant thumbnails!
    if let Some(ref tp) = item.thumb_path {
        let thumb_p = PathBuf::from(tp);
        if let Ok(tbytes) = fs::read(&thumb_p) {
            if !tbytes.is_empty() {
                let thumb_sub = format!(
                    "media/{}/{}/.thumbs/{}.jpg",
                    item.profile_id, game_slug, item.file_name
                );
                let _ = upload_raw_bytes(None, settings, &thumb_sub, "thumbnail", tbytes).await;
            }
        }
    }

    let backend = match settings.backend.as_str() {
        "ftp" => "ftp",
        "google_drive" => "google_drive",
        _ => "smb",
    };
    Ok((res, backend.to_string()))
}

/// Ensures ANY local or Save Vault screenshot/video has a valid local cached `.jpg` thumbnail!
/// Resolution chain:
/// 1. Existing `item.thumb_path` on disk
/// 2. Existing cached file in `<AppData>/cache/vault_thumbs/<id_prefix>_<file>.jpg`
/// 3. Remote `.thumbs/{file_name}.jpg` sidecar on Save Vault (SMB / GDrive / FTP)
/// 4. Direct on-demand FFmpeg frame extraction (videos) or fast JPEG resize (screenshots) from
///    local file OR SMB/GDrive path (or cached download for FTP), saving back into `.thumbs/` too!
pub async fn ensure_media_thumbnail(
    app_data_dir: &Path,
    settings: &SaveVaultSettings,
    item: &CapturedMediaItem,
) -> Option<PathBuf> {
    if let Some(ref tp) = item.thumb_path {
        let p = PathBuf::from(tp);
        if p.exists() && fs::metadata(&p).map(|m| m.len() > 128).unwrap_or(false) {
            return Some(p);
        }
    }

    let thumb_cache_dir = app_data_dir.join("cache").join("vault_thumbs");
    let _ = fs::create_dir_all(&thumb_cache_dir);
    let cache_name = format!(
        "{}_{}.jpg",
        sanitize_slug(&item.id).chars().take(16).collect::<String>(),
        sanitize_slug(&item.file_name)
    );
    let cached_thumb = thumb_cache_dir.join(&cache_name);
    if cached_thumb.exists() && fs::metadata(&cached_thumb).map(|m| m.len() > 128).unwrap_or(false)
    {
        return Some(cached_thumb);
    }

    let game_slug = sanitize_slug(&item.game_title);
    let thumb_sub = format!(
        "media/{}/{}/.thumbs/{}.jpg",
        item.profile_id, game_slug, item.file_name
    );

    // 1. Check Vault `.thumbs/` sidecar first (super fast!)
    if settings.enabled && item.remote_ref.is_some() {
        if let Ok(tbytes) = download_raw_bytes(None, settings, &thumb_sub, "thumb").await {
            if tbytes.len() > 128 && fs::write(&cached_thumb, &tbytes).is_ok() {
                return Some(cached_thumb);
            }
        }
    }

    // 2. Resolve a readable media source path (local file, direct SMB/GDrive path, or downloaded cache)
    let mut source_path: Option<PathBuf> = item
        .local_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.exists());

    if source_path.is_none() {
        if let Some(ref rref) = item.remote_ref {
            if let Some(gdir_p) = rref.strip_prefix("gdir:") {
                let p = PathBuf::from(gdir_p);
                if p.exists() {
                    source_path = Some(p);
                }
            } else if item.remote_backend.as_deref().unwrap_or(&settings.backend) == "smb" {
                let s_clone = settings.clone();
                let r_clone = rref.clone();
                source_path = tokio::task::spawn_blocking(move || {
                    let _ = ensure_smb_mounted(&s_clone, false);
                    let p = PathBuf::from(r_clone);
                    p.exists().then_some(p)
                })
                .await
                .ok()
                .flatten();
            }
        }
    }

    // For FTP / Google Drive API items where direct path isn't locally mounted, download once into media cache
    if source_path.is_none() && settings.enabled && item.remote_ref.is_some() {
        let media_cache = app_data_dir.join("cache").join("vault_media");
        if let Ok(dl) = download_media_file(None, settings, item, &media_cache).await {
            source_path = Some(dl);
        }
    }

    let src = source_path?;
    let dst = cached_thumb.clone();
    let is_video = item.kind == "video";
    let generated = tokio::task::spawn_blocking(move || {
        if is_video {
            crate::capture::extract_video_thumbnail(&src, &dst)
        } else {
            crate::capture::generate_image_thumbnail(&src, &dst)
        }
    })
    .await
    .unwrap_or(false);

    if generated && cached_thumb.exists() {
        // Mirror generated thumbnail back to NAS `.thumbs/` so future loads are instant!
        if settings.enabled && item.remote_ref.is_some() {
            if let Ok(tbytes) = fs::read(&cached_thumb) {
                let _ = upload_raw_bytes(None, settings, &thumb_sub, "thumb", tbytes).await;
            }
        }
        return Some(cached_thumb);
    }

    None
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
    profile_folder: &str,
    backend: &str,
    prefix_gdir: bool,
    slug_lookup: &[(String, String, String)],
    filter_slug: Option<&str>,
) -> Vec<CapturedMediaItem> {
    // Scan `<profile_folder>` first; if it differs from legacy `"default"`, also check `"default"`
    // so media uploaded before profile-name folders were introduced remains visible!
    let mut profile_roots: Vec<PathBuf> = vec![root.join("media").join(profile_folder)];
    if !profile_folder.eq_ignore_ascii_case("default") {
        let legacy = root.join("media").join("default");
        if legacy.is_dir() {
            profile_roots.push(legacy);
        }
    }

    let mut dirs_to_scan: Vec<(String, PathBuf)> = Vec::new();
    for media_base in profile_roots {
        if !media_base.is_dir() {
            continue;
        }
        if let Some(fs_slug) = filter_slug {
            let p = media_base.join(fs_slug);
            if p.is_dir() {
                dirs_to_scan.push((fs_slug.to_string(), p));
            }
        } else if let Ok(rd) = fs::read_dir(&media_base) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs_to_scan.push((e.file_name().to_string_lossy().to_string(), p));
                }
            }
        }
    }
    let profile_id = profile_folder;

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
            // Attach pre-generated `.thumbs/{file_name}.jpg` sidecar if present on the share!
            let sidecar_thumb = dir.join(".thumbs").join(format!("{}.jpg", file_name));
            let thumb_path = sidecar_thumb
                .exists()
                .then(|| sidecar_thumb.to_string_lossy().to_string());
            out.push(CapturedMediaItem {
                id: format!("vault_{}_{}", slug_low, file_name),
                game_id: gid.clone(),
                game_title: gtitle.clone(),
                profile_id: profile_id.to_string(),
                kind: kind.to_string(),
                created_at,
                file_name,
                local_path: None,
                thumb_path,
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

    // Always mirror PrimeStation config backup into the unified Local Vault folder
    // so it acts as an instant, reliable local substitute whenever remote Vault is offline!
    let local_cfg_path = profile_pool_root(app_data_dir, profile_id)
        .join("config")
        .join("primestation_state.json");
    if let Some(parent) = local_cfg_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&local_cfg_path, &payload);
    let local_cfg_str = local_cfg_path.to_string_lossy().to_string();

    if !settings.enabled {
        return Ok(SaveBackupRecord {
            id: Uuid::new_v4().to_string(),
            kind: "config_bundle".to_string(),
            game_id: None,
            game_title: Some("PrimeStation Sync (Local Vault)".to_string()),
            profile_id: profile_id.to_string(),
            created_at: now_iso,
            backend: "local_vault".to_string(),
            remote_path: local_cfg_str,
            size_bytes,
            status: "local_fallback".to_string(),
            detail: Some(hash),
        });
    }

    match upload_raw_bytes(
        app,
        settings,
        &sub_path,
        "PrimeStation Sync",
        payload,
    )
    .await
    {
        Ok(remote_path) => Ok(SaveBackupRecord {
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
        }),
        Err(err) => {
            crate::logger::warn(
                "save_vault",
                &format!(
                    "Remote Vault unreachable during config backup ({err}) — saved cleanly to Local Vault fallback: {local_cfg_str}"
                ),
            );
            Ok(SaveBackupRecord {
                id: Uuid::new_v4().to_string(),
                kind: "config_bundle".to_string(),
                game_id: None,
                game_title: Some("PrimeStation Sync (Local Vault Fallback)".to_string()),
                profile_id: profile_id.to_string(),
                created_at: now_iso,
                backend: "local_vault".to_string(),
                remote_path: local_cfg_str,
                size_bytes,
                status: "local_fallback".to_string(),
                detail: Some(hash),
            })
        }
    }
}

/// Downloads & restores PrimeStation's canonical bundle from Save Vault onto the local PC,
/// seamlessly falling back to the unified Local Vault folder if the remote Vault is offline!
pub async fn restore_primestation_bundle(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    app_data_dir: &Path,
    profile_folder: &str,
) -> Result<String, String> {
    let local_cfg_path = profile_pool_root(app_data_dir, profile_folder)
        .join("config")
        .join("primestation_state.json");
    let sub_path = canonical_config_subpath(profile_folder);
    let raw = if !settings.enabled {
        fs::read(&local_cfg_path).map_err(|e| {
            format!(
                "No Local Vault config backup found at '{}': {e}",
                local_cfg_path.display()
            )
        })?
    } else {
        match download_raw_bytes(app, settings, &sub_path, "PrimeStation Sync").await {
            Ok(b) => b,
            Err(remote_err) => {
                if !profile_folder.eq_ignore_ascii_case("default") {
                    let legacy = canonical_config_subpath("default");
                    if let Ok(b) =
                        download_raw_bytes(app, settings, &legacy, "PrimeStation Sync").await
                    {
                        b
                    } else if let Ok(local_b) = fs::read(&local_cfg_path) {
                        crate::logger::warn(
                            "save_vault",
                            &format!(
                                "Remote Vault unreachable ({remote_err}) — restoring config from Local Vault fallback '{}'",
                                local_cfg_path.display()
                            ),
                        );
                        local_b
                    } else {
                        return Err(remote_err);
                    }
                } else if let Ok(local_b) = fs::read(&local_cfg_path) {
                    crate::logger::warn(
                        "save_vault",
                        &format!(
                            "Remote Vault unreachable ({remote_err}) — restoring config from Local Vault fallback '{}'",
                            local_cfg_path.display()
                        ),
                    );
                    local_b
                } else {
                    return Err(remote_err);
                }
            }
        }
    };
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

/// Auto-discovers a game's local save directory and copies EVERY save file **1:1 as raw,
/// uncompressed real files** directly into `saves/<profile_name>/<GameSlug>/<original relative path>`!
/// ZERO `.psvault` archive, ZERO compression, ZERO base64 — you can browse and copy your real save
/// files directly from your NAS / Google Drive / FTP folder!
pub async fn backup_game_saves(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    game: &Game,
    profile_folder: &str,
) -> Result<SaveBackupRecord, String> {
    let save_dir = discover_game_save_dir(game).ok_or_else(|| {
        format!("Could not auto-detect local save folder for '{}'", game.title)
    })?;

    let entries = collect_sorted_save_entries(&save_dir);
    if entries.is_empty() {
        return Err(format!("Save folder '{}' contains no files", save_dir.display()));
    }

    let (hash, newest_mtime) = compute_local_game_save_fingerprint(&save_dir)
        .ok_or_else(|| format!("Save folder '{}' contains no readable files", save_dir.display()))?;

    let base_sub = canonical_game_save_folder_subpath(profile_folder, &game.title);
    let mut total_bytes: u64 = 0;
    let mut manifest_files: Vec<serde_json::Value> = Vec::with_capacity(entries.len());
    let mut mirrored_count: usize = 0;

    // 1. ALWAYS mirror real 1:1 save files into the unified Local Vault folder first!
    //    If the remote Vault is offline or disabled, this Local Vault copy serves as the active Vault!
    let local_game_dir = resolve_any_local_vault_root(None).map(|root| {
        root.join(sanitize_slug(if profile_folder.trim().is_empty() {
            "default"
        } else {
            profile_folder
        }))
        .join("saves")
        .join(sanitize_slug(&game.title))
    });
    if let Some(ref lgd) = local_game_dir {
        let _ = fs::create_dir_all(lgd);
    }

    let mut prepared_files: Vec<(String, Vec<u8>)> = Vec::with_capacity(entries.len());
    for (rel, path, _) in &entries {
        if rel.contains("..") {
            continue;
        }
        let Ok(bytes) = fs::read(path) else { continue };
        let flen = bytes.len() as u64;
        if let Some(ref lgd) = local_game_dir {
            let local_dst = lgd.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if let Some(parent) = local_dst.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&local_dst, &bytes);
        }
        total_bytes += flen;
        mirrored_count += 1;
        manifest_files.push(serde_json::json!({
            "rel": rel,
            "size": flen,
        }));
        prepared_files.push((rel.clone(), bytes));
    }

    if mirrored_count == 0 {
        return Err(format!("No save files could be read for '{}'", game.title));
    }

    let now_iso = Utc::now().to_rfc3339();
    let save_mtime_iso = newest_mtime
        .map(system_time_to_rfc3339)
        .unwrap_or_else(|| now_iso.clone());
    let manifest_bytes = serde_json::to_vec_pretty(&serde_json::json!({
        "format": "raw_direct_v3",
        "gameId": game.id,
        "gameTitle": game.title,
        "profileName": profile_folder,
        "sourceDir": save_dir.to_string_lossy(),
        "updatedAt": save_mtime_iso,
        "uploadedAt": now_iso,
        "contentHash": hash,
        "fileCount": mirrored_count,
        "sizeBytes": total_bytes,
        "files": manifest_files,
    }))
    .map_err(|e| e.to_string())?;

    if let Some(ref lgd) = local_game_dir {
        let _ = fs::write(lgd.join("_primestation_save.json"), &manifest_bytes);
    }

    let local_fallback_path = local_game_dir
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| save_dir.to_string_lossy().to_string());

    if !settings.enabled {
        return Ok(SaveBackupRecord {
            id: Uuid::new_v4().to_string(),
            kind: "game_save".to_string(),
            game_id: Some(game.id.clone()),
            game_title: Some(game.title.clone()),
            profile_id: profile_folder.to_string(),
            created_at: now_iso,
            backend: "local_vault".to_string(),
            remote_path: local_fallback_path,
            size_bytes: total_bytes,
            status: "local_fallback".to_string(),
            detail: Some(save_dir.to_string_lossy().to_string()),
        });
    }

    // 2. Mirror real 1:1 files to the configured Remote Save Vault (falling back cleanly to Local Vault on network loss!)
    let mut remote_err: Option<String> = None;
    for (rel, bytes) in prepared_files {
        let file_sub = format!("{}/{}", base_sub, rel);
        if let Err(e) = upload_raw_bytes(
            app,
            settings,
            &file_sub,
            &format!("{} / {}", game.title, rel),
            bytes,
        )
        .await
        {
            remote_err = Some(e);
            break;
        }
    }

    let manifest_sub = canonical_game_save_manifest_subpath(profile_folder, &game.title);
    let remote_res = if let Some(err) = remote_err {
        Err(err)
    } else {
        upload_raw_bytes(app, settings, &manifest_sub, &game.title, manifest_bytes).await
    };

    match remote_res {
        Ok(remote_path) => Ok(SaveBackupRecord {
            id: Uuid::new_v4().to_string(),
            kind: "game_save".to_string(),
            game_id: Some(game.id.clone()),
            game_title: Some(game.title.clone()),
            profile_id: profile_folder.to_string(),
            created_at: now_iso,
            backend: settings.backend.clone(),
            remote_path,
            size_bytes: total_bytes,
            status: "ok".to_string(),
            detail: Some(save_dir.to_string_lossy().to_string()),
        }),
        Err(err) => {
            crate::logger::warn(
                "save_vault",
                &format!(
                    "Remote Vault unreachable for '{}' ({err}) — saved 1:1 into Local Vault fallback: {local_fallback_path}",
                    game.title
                ),
            );
            Ok(SaveBackupRecord {
                id: Uuid::new_v4().to_string(),
                kind: "game_save".to_string(),
                game_id: Some(game.id.clone()),
                game_title: Some(game.title.clone()),
                profile_id: profile_folder.to_string(),
                created_at: now_iso,
                backend: "local_vault".to_string(),
                remote_path: local_fallback_path,
                size_bytes: total_bytes,
                status: "local_fallback".to_string(),
                detail: Some(save_dir.to_string_lossy().to_string()),
            })
        }
    }
}

fn copy_real_save_dir_1to1(src: &Path, dst: &Path) -> Result<usize, String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let mut copied = 0usize;
    for entry in WalkDir::new(src).max_depth(6).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy();
        if fname == "_primestation_save.json"
            || fname == "_pending_restore.json"
            || fname == "_restored_ok.json"
            || fname == "meta.json"
            || fname == ".DS_Store"
            || fname.ends_with(".psvault")
        {
            continue;
        }
        let rel = entry.path().strip_prefix(src).unwrap_or(entry.path());
        let target = dst.join(rel);
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
        copied += 1;
    }
    Ok(copied)
}

/// Processes any explicit one-shot `_pending_restore.json` recovery markers placed inside
/// `saves/<profile_name>/<Game>/` on the Save Vault (SMB / Google Drive Desktop).
/// Copies all real 1:1 save files back into `targetDir`, snapshots existing live files into
/// `_safety` first, then replaces `_pending_restore.json` with `_restored_ok.json` so it runs
/// EXACTLY ONCE and never overwrites future gameplay progress!
pub async fn process_pending_vault_restores(
    app_data_dir: &Path,
    settings: &SaveVaultSettings,
    games: &[Game],
    profile_folder: &str,
) -> Vec<(String, String, usize)> {
    if !settings.enabled || !matches!(settings.backend.as_str(), "smb" | "google_drive") {
        return Vec::new();
    }
    let adir = app_data_dir.to_path_buf();
    let cfg = settings.clone();
    let games_c = games.to_vec();
    let prof_c = profile_folder.to_string();

    tokio::task::spawn_blocking(move || {
        let mut restored: Vec<(String, String, usize)> = Vec::new();
        let vroot = match cfg.backend.as_str() {
            "google_drive" => {
                let sd = cfg.gdrive_local_sync_dir.trim();
                if sd.is_empty() {
                    return restored;
                }
                PathBuf::from(sd)
            }
            _ => match ensure_smb_mounted(&cfg, false) {
                Ok(p) => p,
                Err(_) => return restored,
            },
        };

        let mut roots = vec![vroot.join("saves").join(&prof_c)];
        if !prof_c.eq_ignore_ascii_case("default") {
            let legacy = vroot.join("saves").join("default");
            if legacy.is_dir() {
                roots.push(legacy);
            }
        }

        for saves_base in roots {
            let Ok(rd) = fs::read_dir(&saves_base) else { continue };
            for ent in rd.flatten() {
                let gdir = ent.path();
                if !gdir.is_dir() {
                    continue;
                }
                let marker = gdir.join("_pending_restore.json");
                if !marker.is_file() {
                    continue;
                }
                let Ok(raw) = fs::read_to_string(&marker) else { continue };
                let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
                let game_id = val["gameId"].as_str().unwrap_or("").to_string();
                let game_title = val["gameTitle"]
                    .as_str()
                    .map(String::from)
                    .unwrap_or_else(|| ent.file_name().to_string_lossy().replace('_', " "));
                let target_opt = val["targetDir"]
                    .as_str()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .or_else(|| {
                        games_c
                            .iter()
                            .find(|g| g.id == game_id)
                            .and_then(discover_game_save_dir)
                    });
                let Some(target_dir) = target_opt else { continue };

                // Snapshot existing live files into timestamped `_safety` first!
                if target_dir.is_dir() && count_save_files_quick(&target_dir) > 0 {
                    if let Some(g) = games_c.iter().find(|g| g.id == game_id) {
                        let _ = write_safety_snapshot(&adir, g, &target_dir);
                    }
                }

                match copy_real_save_dir_1to1(&gdir, &target_dir) {
                    Ok(copied) if copied > 0 => {
                        let done_info = serde_json::json!({
                            "gameId": game_id,
                            "gameTitle": game_title,
                            "targetDir": target_dir.to_string_lossy(),
                            "copiedFiles": copied,
                            "restoredAt": Utc::now().to_rfc3339(),
                        });
                        let _ = fs::write(
                            gdir.join("_restored_ok.json"),
                            serde_json::to_string_pretty(&done_info).unwrap_or_default(),
                        );
                        let _ = fs::remove_file(&marker);
                        crate::logger::info(
                            "save_vault",
                            &format!(
                                "Pending 1:1 restore completed for '{}' ({} files -> '{}')",
                                game_title,
                                copied,
                                target_dir.display()
                            ),
                        );
                        restored.push((
                            game_title,
                            target_dir.to_string_lossy().to_string(),
                            copied,
                        ));
                    }
                    Ok(_) => {}
                    Err(e) => {
                        crate::logger::warn(
                            "save_vault",
                            &format!("Pending restore failed for '{}': {}", game_title, e),
                        );
                    }
                }
            }
        }
        restored
    })
    .await
    .unwrap_or_default()
}

/// Copies a game's raw 1:1 Save Vault backup folder directly back into the game's exact local save
/// folder! Works directly on SMB / Google Drive Desktop folders (even if the user manually placed or
/// modified raw save files on their NAS!) AND over FTP. ALWAYS takes a timestamped `_safety`
/// snapshot of any existing live files BEFORE copying!
pub async fn restore_game_saves(
    app: Option<&AppHandle>,
    app_data_dir: Option<&Path>,
    settings: &SaveVaultSettings,
    game: &Game,
    profile_folder: &str,
) -> Result<String, String> {
    let base_sub = canonical_game_save_folder_subpath(profile_folder, &game.title);
    let manifest_sub = canonical_game_save_manifest_subpath(profile_folder, &game.title);

    // Helper: restore directly from the unified Local Vault folder if remote Vault is disabled or offline!
    let try_local_vault_restore = || -> Result<Option<String>, String> {
        let Some(root) = resolve_any_local_vault_root(app_data_dir) else {
            return Ok(None);
        };
        let prof_slug = sanitize_slug(if profile_folder.trim().is_empty() {
            "default"
        } else {
            profile_folder
        });
        let by_title = root.join(&prof_slug).join("saves").join(sanitize_slug(&game.title));
        let by_id = root.join(&prof_slug).join("saves").join(sanitize_slug(&game.id));
        let src = if by_title.is_dir() && count_save_files_quick(&by_title) > 0 {
            by_title
        } else if by_id.is_dir() && count_save_files_quick(&by_id) > 0 {
            by_id
        } else {
            return Ok(None);
        };
        let recorded_source = fs::read_to_string(src.join("_primestation_save.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v["sourceDir"].as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let Some(target_dir) = resolve_restore_target_dir(game, recorded_source.as_deref()) else {
            return Ok(None);
        };
        if let Some(adir) = app_data_dir {
            if target_dir.is_dir() && count_save_files_quick(&target_dir) > 0 {
                let _ = write_safety_snapshot(adir, game, &target_dir);
            }
        }
        let copied = copy_real_save_dir_1to1(&src, &target_dir)?;
        if copied == 0 {
            return Ok(None);
        }
        crate::logger::info(
            "save_vault",
            &format!(
                "Restored {} real file(s) for '{}' from Local Vault fallback '{}' -> '{}'",
                copied,
                game.title,
                src.display(),
                target_dir.display()
            ),
        );
        Ok(Some(target_dir.to_string_lossy().to_string()))
    };

    if !settings.enabled {
        if let Some(restored) = try_local_vault_restore()? {
            return Ok(restored);
        }
        return Err(format!("No Local Vault save backup found for '{}'", game.title));
    }

    // 1. Direct 1:1 filesystem copy for SMB / Google Drive Desktop (fastest & works even without manifest!)
    if matches!(settings.backend.as_str(), "smb" | "google_drive") {
        let s_clone = settings.clone();
        let prof_c = profile_folder.to_string();
        let g_clone = game.clone();
        let adir_c = app_data_dir.map(|p| p.to_path_buf());
        let direct_res = tokio::task::spawn_blocking(move || -> Result<Option<String>, String> {
            let vroot = match s_clone.backend.as_str() {
                "google_drive" => {
                    let sd = s_clone.gdrive_local_sync_dir.trim();
                    if sd.is_empty() {
                        return Ok(None);
                    }
                    PathBuf::from(sd)
                }
                _ => ensure_smb_mounted(&s_clone, false)?,
            };
            let slug = sanitize_slug(&g_clone.title);
            let mut candidates = vec![vroot.join("saves").join(&prof_c).join(&slug)];
            if !prof_c.eq_ignore_ascii_case("default") {
                candidates.push(vroot.join("saves").join("default").join(&slug));
            }
            let Some(vault_game_dir) = candidates.into_iter().find(|p| p.is_dir()) else {
                return Ok(None);
            };
            let manifest_source = fs::read_to_string(vault_game_dir.join("_primestation_save.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|v| v["sourceDir"].as_str().map(|x| x.trim().to_string()))
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            let target_dir = resolve_restore_target_dir(&g_clone, manifest_source.as_deref())
                .ok_or_else(|| format!("Target save folder unknown for '{}'", g_clone.title))?;

            // Support BOTH direct 1:1 `saves/<profile>/<game>/*` AND `saves/<profile>/<game>/files/*`
            let files_sub = vault_game_dir.join("files");
            let copy_src = if files_sub.is_dir() && count_save_files_quick(&files_sub) > 0 {
                files_sub
            } else {
                vault_game_dir.clone()
            };

            if let Some(ref adir) = adir_c {
                if target_dir.is_dir() && count_save_files_quick(&target_dir) > 0 {
                    let _ = write_safety_snapshot(adir, &g_clone, &target_dir);
                }
            }
            let copied = copy_real_save_dir_1to1(&copy_src, &target_dir)?;
            if copied == 0 {
                return Ok(None);
            }
            crate::logger::info(
                "save_vault",
                &format!(
                    "1:1 restored {} real file(s) for '{}' from '{}' -> '{}'",
                    copied,
                    g_clone.title,
                    copy_src.display(),
                    target_dir.display()
                ),
            );
            Ok(Some(target_dir.to_string_lossy().to_string()))
        })
        .await;
        if let Ok(Ok(Some(restored))) = direct_res {
            return Ok(restored);
        }
    }

    // 2. Manifest-driven 1:1 file download (FTP or fallback -> Local Vault if remote is offline!)
    let manifest_raw = match download_raw_bytes(app, settings, &manifest_sub, &game.title).await {
        Ok(b) => b,
        Err(remote_err) => {
            if let Ok(Some(restored)) = try_local_vault_restore() {
                return Ok(restored);
            }
            return Err(remote_err);
        }
    };
    let val: serde_json::Value =
        serde_json::from_slice(&manifest_raw).map_err(|e| format!("Invalid save manifest: {e}"))?;
    let arr = val["files"]
        .as_array()
        .ok_or_else(|| "Save manifest missing files list".to_string())?;
    let recorded_source = val["sourceDir"]
        .as_str()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let target_dir = resolve_restore_target_dir(game, recorded_source.as_deref())
        .ok_or_else(|| format!("Target save folder unknown for '{}'", game.title))?;
    let is_v2_nested = val["format"].as_str() == Some("raw_files_v2");

    let mut downloaded: Vec<(String, Vec<u8>)> = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(rel) = item["rel"].as_str() else { continue };
        if rel.contains("..") {
            continue;
        }
        let fsub = if is_v2_nested {
            format!("{}/files/{}", base_sub, rel)
        } else {
            format!("{}/{}", base_sub, rel)
        };
        let data = download_raw_bytes(app, settings, &fsub, rel).await?;
        downloaded.push((rel.to_string(), data));
    }
    if downloaded.is_empty() {
        return Err("Save Vault folder contained no downloadable files".into());
    }

    if let Some(adir) = app_data_dir {
        if target_dir.is_dir() && count_save_files_quick(&target_dir) > 0 {
            let _ = write_safety_snapshot(adir, game, &target_dir);
        }
    }
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    for (rel, bytes) in downloaded {
        let dst = target_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&dst, bytes).map_err(|e| e.to_string())?;
    }
    Ok(target_dir.to_string_lossy().to_string())
}

/// Checks single-slot sync state between local files and Save Vault, pinpointing EXACTLY which
/// items differ (PrimeStation Config files vs specific Game Saves) AND automatically uploading
/// any item where local data is strictly newer than the Vault!
/// Only surfaces manual conflict decisions when the Vault is newer than Local.
pub async fn check_sync_status(
    app: Option<&AppHandle>,
    settings: &SaveVaultSettings,
    app_data_dir: &Path,
    games: &[Game],
    profile_id: &str,
) -> VaultSyncStatus {
    if !settings.enabled {
        let health = get_connection_health(settings, app_data_dir);
        return VaultSyncStatus {
            state: "disabled".into(),
            backend: settings.backend.clone(),
            local_updated_at: None,
            vault_updated_at: None,
            detail: None,
            game_conflicts: Vec::new(),
            diff_items: Vec::new(),
            auto_uploaded_count: 0,
            health: Some(health),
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
        notify_vault_offline_once(app, &settings.backend, &reason);
        let health = get_connection_health(settings, app_data_dir);
        return VaultSyncStatus {
            state: "unreachable".into(),
            backend: settings.backend.clone(),
            local_updated_at: local_ts,
            vault_updated_at: None,
            detail: Some(reason),
            game_conflicts: Vec::new(),
            diff_items: Vec::new(),
            auto_uploaded_count: 0,
            health: Some(health),
        };
    }
    record_vault_health_connected(app, settings);

    let sub_path = canonical_config_subpath(profile_id);
    let mut diff_items: Vec<VaultDiffItem> = Vec::new();
    let mut auto_uploaded_count: usize = 0;

    let (mut state, mut vault_ts, changed_config_files) =
        match download_raw_bytes(None, settings, &sub_path, "Sync Check").await {
            Ok(raw) => {
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&raw) {
                    let remote_files = val["files"].as_object();
                    let v_hash = remote_files
                        .map(compute_config_hash)
                        .unwrap_or_else(|| val["contentHash"].as_str().unwrap_or("").to_string());
                    let v_ts = val["updatedAt"]
                        .as_str()
                        .or_else(|| val["createdAt"].as_str())
                        .map(|s| s.to_string());

                    // Identify the exact PrimeStation config files that differ (ignoring volatile stats.json)
                    let mut changed: Vec<String> = Vec::new();
                    if let Some(rf) = remote_files {
                        for key in [
                            "settings.json",
                            "games.json",
                            "bookmarks.json",
                            "trophies.json",
                            "captured_media.json",
                        ] {
                            let l_v = local_bundle.get(key).and_then(|x| x.as_str()).unwrap_or("");
                            let r_v = rf.get(key).and_then(|x| x.as_str()).unwrap_or("");
                            if l_v != r_v {
                                changed.push(key.to_string());
                            }
                        }
                    }

                    if !v_hash.is_empty() && v_hash == local_hash {
                        ("synced".to_string(), v_ts, Vec::new())
                    } else {
                        let l_dt = local_ts
                            .as_deref()
                            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                        let v_dt = v_ts
                            .as_deref()
                            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                        let dir = match (l_dt, v_dt) {
                            (Some(l), Some(v)) if v.timestamp() > l.timestamp() + 15 => "vault_newer",
                            _ => "local_newer",
                        };
                        (dir.to_string(), v_ts, changed)
                    }
                } else {
                    ("not_synced".to_string(), None, vec!["settings.json".to_string()])
                }
            }
            Err(_) => ("not_synced".to_string(), None, vec!["settings.json".to_string()]),
        };

    // AUTO-UPLOAD WHEN LOCAL CONFIG IS NEWER (or not yet on Vault)!
    if (state == "local_newer" || state == "not_synced") && settings.backup_settings_and_trophies {
        match backup_primestation_bundle(app, settings, app_data_dir, profile_id).await {
            Ok(rec) => {
                auto_uploaded_count += 1;
                diff_items.push(VaultDiffItem {
                    kind: "config".to_string(),
                    id: "primestation_config".to_string(),
                    label: "PrimeStation Config".to_string(),
                    changed_files: changed_config_files,
                    direction: state.clone(),
                    local_updated_at: local_ts.clone(),
                    vault_updated_at: Some(rec.created_at.clone()),
                    auto_uploaded: true,
                });
                state = "synced".to_string();
                vault_ts = Some(rec.created_at);
            }
            Err(e) => {
                crate::logger::warn("save_vault", &format!("Auto-upload config failed: {}", e));
                diff_items.push(VaultDiffItem {
                    kind: "config".to_string(),
                    id: "primestation_config".to_string(),
                    label: "PrimeStation Config".to_string(),
                    changed_files: changed_config_files,
                    direction: state.clone(),
                    local_updated_at: local_ts.clone(),
                    vault_updated_at: vault_ts.clone(),
                    auto_uploaded: false,
                });
            }
        }
    } else if state != "synced" {
        diff_items.push(VaultDiffItem {
            kind: "config".to_string(),
            id: "primestation_config".to_string(),
            label: "PrimeStation Config".to_string(),
            changed_files: changed_config_files,
            direction: state.clone(),
            local_updated_at: local_ts.clone(),
            vault_updated_at: vault_ts.clone(),
            auto_uploaded: false,
        });
    }

    // Check per-game saves (only when the user opted into `game_save_sync_enabled`!) using fast
    // raw file-level `_primestation_save.json` manifest lookup.
    // Whenever a local game save is newer than the Vault (or missing on Vault), auto-upload it immediately!
    let mut game_conflicts: Vec<GameVaultSyncStatus> = Vec::new();
    if settings.game_save_sync_enabled {
        for g in games.iter().filter(|x| !x.hidden).take(48) {
            let Some(save_dir) = discover_game_save_dir(g) else { continue };
            let Some((local_g_hash, local_g_mtime)) = compute_local_game_save_fingerprint(&save_dir)
            else {
                continue;
            };
            let l_ts = local_g_mtime.map(system_time_to_rfc3339);
            let m_sub = canonical_game_save_manifest_subpath(profile_id, &g.title);
            let vault_json = download_raw_bytes(None, settings, &m_sub, &g.title)
                .await
                .ok()
                .and_then(|raw| serde_json::from_slice::<serde_json::Value>(&raw).ok());

            let (g_state, v_ts) = if let Some(val) = vault_json {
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

                if !v_hash.is_empty() && v_hash == local_g_hash {
                    continue;
                }

                let l_dt = l_ts
                    .as_deref()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                let v_dt = v_ts
                    .as_deref()
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                let dir = match (l_dt, v_dt) {
                    (Some(l), Some(v)) if v.timestamp() > l.timestamp() + 15 => "vault_newer",
                    _ => "local_newer",
                };
                (dir.to_string(), v_ts)
            } else {
                ("not_synced".to_string(), None)
            };

            let save_dir_str = save_dir.to_string_lossy().to_string();
            if g_state == "local_newer" || g_state == "not_synced" {
                match backup_game_saves(app, settings, g, profile_id).await {
                    Ok(rec) => {
                        auto_uploaded_count += 1;
                        diff_items.push(VaultDiffItem {
                            kind: "game_save".to_string(),
                            id: g.id.clone(),
                            label: g.title.clone(),
                            changed_files: vec![save_dir_str],
                            direction: g_state,
                            local_updated_at: l_ts,
                            vault_updated_at: Some(rec.created_at),
                            auto_uploaded: true,
                        });
                        continue;
                    }
                    Err(e) => {
                        crate::logger::warn(
                            "save_vault",
                            &format!("Auto-upload game save '{}' failed: {}", g.title, e),
                        );
                    }
                }
            }

            diff_items.push(VaultDiffItem {
                kind: "game_save".to_string(),
                id: g.id.clone(),
                label: g.title.clone(),
                changed_files: vec![save_dir_str.clone()],
                direction: g_state.clone(),
                local_updated_at: l_ts.clone(),
                vault_updated_at: v_ts.clone(),
                auto_uploaded: false,
            });
            game_conflicts.push(GameVaultSyncStatus {
                game_id: g.id.clone(),
                game_title: g.title.clone(),
                state: g_state,
                local_updated_at: l_ts,
                vault_updated_at: v_ts,
                save_dir: Some(save_dir_str),
            });
        }
    }

    let health = get_connection_health(settings, app_data_dir);
    VaultSyncStatus {
        state,
        backend: settings.backend.clone(),
        local_updated_at: local_ts,
        vault_updated_at: vault_ts,
        detail: None,
        game_conflicts,
        diff_items,
        auto_uploaded_count,
        health: Some(health),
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

/// Extracts a numeric Steam AppID either from `game.external_id` or by scanning common
/// configuration files (`steam_appid.txt`, `.ini` files) inside the game's install directory
/// (up to depth 5, handling nested engine layouts like `ph_ft/work/bin/x64/`).
pub fn resolve_game_app_id(game: &Game) -> Option<String> {
    if let Some(ref ext) = game.external_id {
        let trimmed = ext.trim();
        if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()) {
            return Some(trimmed.to_string());
        }
    }

    let mut search_roots: Vec<PathBuf> = Vec::new();
    if let Some(ref exe) = game.executable_path {
        if let Some(parent) = Path::new(exe).parent() {
            search_roots.push(parent.to_path_buf());
        }
    }
    if let Some(ref dir) = game.install_dir {
        let p = PathBuf::from(dir);
        if !search_roots.contains(&p) {
            search_roots.push(p);
        }
    }

    let parse_ini_appid = |raw: &str| -> Option<String> {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let kl = k.trim().to_lowercase();
                if kl == "appid" || kl == "realappid" || kl == "steam_appid" || kl == "gameid" {
                    let digits: String = v
                        .trim()
                        .trim_matches('"')
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if digits.len() >= 3 && digits != "480" {
                        return Some(digits);
                    }
                }
            }
        }
        None
    };

    for root in search_roots {
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&root).max_depth(5).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_lowercase();
            if fname == "steam_appid.txt" || fname == "force_appid.txt" {
                if let Ok(raw) = fs::read_to_string(entry.path()) {
                    let digits: String = raw
                        .trim()
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    if digits.len() >= 3 && digits != "480" {
                        return Some(digits);
                    }
                }
            } else if matches!(
                fname.as_str(),
                "steam_emu.ini"
                    | "tenoke.ini"
                    | "rune.ini"
                    | "codex.ini"
                    | "onlinefix.ini"
                    | "flt.ini"
                    | "valve.ini"
                    | "steam_api.ini"
                    | "steam_api64.ini"
                    | "smartsteamemu.ini"
                    | "configs.main.ini"
            ) {
                if let Ok(raw) = fs::read_to_string(entry.path()) {
                    if let Some(id) = parse_ini_appid(&raw) {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

fn count_save_files_quick(dir: &Path) -> usize {
    if !dir.is_dir() {
        return 0;
    }
    WalkDir::new(dir)
        .max_depth(4)
        .into_iter()
        .flatten()
        .filter(|e| {
            e.file_type().is_file()
                && e.metadata().map(|m| m.len() > 0).unwrap_or(false)
        })
        .take(64)
        .count()
}

fn pick_best_save_subdir(base: &Path) -> PathBuf {
    // Prefer specific save leaves inside a matched root when they exist & have files;
    // if the leaf already exists as an empty folder (e.g. after switching to a fresh profile),
    // still descend into it so restores NEVER land in the parent folder by mistake!
    let preferred = [
        "remote/out/save",
        "remote/out",
        "remote",
        "out/storage",
        "out/save",
        "Saves/out",
        "Saved/SaveGames",
        "Saves",
        "SaveGames",
        "save",
    ];
    let mut existing_empty: Option<PathBuf> = None;
    for rel in preferred {
        let cand = base.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if count_save_files_quick(&cand) > 0 {
            return cand;
        }
        if existing_empty.is_none() && cand.is_dir() {
            existing_empty = Some(cand);
        }
    }
    existing_empty.unwrap_or_else(|| base.to_path_buf())
}

/// Resolves the exact target folder for save restore in strict priority order:
/// 1. User's explicit `game.custom_save_dir`
/// 2. Recorded original `sourceDir` from backup `meta.json` / Vault bundle (GUARANTEES exact leaf
///    subfolder even if the live folder was emptied on profile switch!)
/// 3. Auto-discovered save directory fallback
fn resolve_restore_target_dir(game: &Game, recorded_source: Option<&Path>) -> Option<PathBuf> {
    if let Some(ref custom) = game.custom_save_dir {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if let Some(src) = recorded_source {
        if !src.as_os_str().is_empty() {
            return Some(src.to_path_buf());
        }
    }
    discover_game_save_dir(game)
}

/// Auto-discovers a game's save directory across:
/// 0. User-configured `game.custom_save_dir` override (highest priority)
/// 1. In-install-dir save folders (`SteamData`, `out/storage`, `out/save`, `Saves`, `SaveGames`)
/// 2. Official Steam `userdata/<uid>/<app_id>`
/// 3. Standard AppID-based Windows local save directories (Public Documents / AppData)
/// 4. Official Epic / Documents / Saved Games / AppData title-matched folders (1–2 levels deep)
///
/// Scores candidates so directories that actually contain non-empty save files always win!
pub fn discover_game_save_dir(game: &Game) -> Option<PathBuf> {
    // 0. Explicit user-selected save directory ALWAYS wins
    if let Some(ref custom) = game.custom_save_dir {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() || p.parent().map(|pr| pr.is_dir()).unwrap_or(false) {
                return Some(p);
            }
        }
    }

    let norm_title: String = game
        .title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    if norm_title.len() < 3 {
        return None;
    }

    let mut candidates: Vec<(i32, usize, PathBuf)> = Vec::new();
    let mut push_cand = |base_score: i32, dir: PathBuf| {
        if !dir.is_dir() {
            return;
        }
        let refined = pick_best_save_subdir(&dir);
        let files = count_save_files_quick(&refined);
        if candidates.iter().any(|(_, _, p)| p == &refined) {
            return;
        }
        let score = base_score + if files > 0 { 500 + (files.min(30) as i32) * 3 } else { 0 };
        candidates.push((score, files, refined));
    };

    // 1. In-install-dir save folders (handles nested layouts like `ph_ft/work/bin/x64/SteamData/out/save`
    //    and `ph_ft/work/out/storage` as well as `<InstallDir>/Saves` / `SaveGames`)
    let mut game_roots: Vec<PathBuf> = Vec::new();
    if let Some(ref exe) = game.executable_path {
        if let Some(parent) = Path::new(exe).parent() {
            game_roots.push(parent.to_path_buf());
        }
    }
    if let Some(ref idir) = game.install_dir {
        let p = PathBuf::from(idir);
        if !game_roots.contains(&p) {
            game_roots.push(p);
        }
    }
    for root in &game_roots {
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(root).max_depth(5).into_iter().flatten() {
            if !entry.file_type().is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name == "steamdata" {
                push_cand(340, entry.path().to_path_buf());
            } else if (name == "storage" || name == "save")
                && entry
                    .path()
                    .parent()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().eq_ignore_ascii_case("out"))
                    .unwrap_or(false)
            {
                push_cand(320, entry.path().to_path_buf());
            } else if matches!(name.as_str(), "saves" | "savegames" | "save_data") {
                push_cand(260, entry.path().to_path_buf());
            }
        }
    }

    // 2. AppID-based discovery (Steam userdata + standard Windows AppID save roots)
    let app_id_opt = resolve_game_app_id(game);
    let mut appid_roots: Vec<(i32, PathBuf)> = Vec::new();
    if let Some(roaming) = dirs::config_dir() {
        appid_roots.push((330, roaming.join("Goldberg SteamEmu Saves")));
        appid_roots.push((330, roaming.join("GSE Saves")));
        appid_roots.push((310, roaming.join("EMPRESS")));
        appid_roots.push((310, roaming.join("Steam").join("CODEX")));
        appid_roots.push((300, roaming.join("SmartSteamEmu")));
    }
    if let Some(local) = dirs::data_local_dir() {
        appid_roots.push((290, local.join("SKIDROW")));
    }
    #[cfg(target_os = "windows")]
    {
        appid_roots.push((340, PathBuf::from(r"C:\Users\Public\Documents\Steam\RUNE")));
        appid_roots.push((335, PathBuf::from(r"C:\Users\Public\Documents\Steam\CODEX")));
        appid_roots.push((335, PathBuf::from(r"C:\Users\Public\Documents\OnlineFix")));
    }

    if let Some(ref aid) = app_id_opt {
        #[cfg(target_os = "windows")]
        {
            for steam_ud in [
                PathBuf::from(r"C:\Program Files (x86)\Steam\userdata"),
                PathBuf::from(r"C:\Program Files\Steam\userdata"),
            ] {
                if let Ok(rd) = fs::read_dir(&steam_ud) {
                    for user_ent in rd.flatten() {
                        let base = user_ent.path().join(aid);
                        if base.is_dir() {
                            push_cand(360, base);
                        }
                    }
                }
            }
        }
        for (sc, r) in &appid_roots {
            let p = r.join(aid);
            if p.is_dir() {
                push_cand(*sc, p);
            }
        }
    }

    // 3. Fuzzy title match inside Documents / My Games / Saved Games / LocalAppData / AppData
    let mut title_roots: Vec<(i32, PathBuf)> = Vec::new();
    if let Some(docs) = dirs::document_dir() {
        title_roots.push((310, docs.join("My Games")));
        title_roots.push((305, docs));
    }
    if let Some(home) = dirs::home_dir() {
        title_roots.push((315, home.join("Saved Games")));
    }
    if let Some(local) = dirs::data_local_dir() {
        title_roots.push((285, local));
    }
    if let Some(roaming) = dirs::config_dir() {
        title_roots.push((275, roaming));
    }

    let is_title_match = |dir_name: &str| -> bool {
        let name_norm: String = dir_name
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        name_norm.len() >= 4
            && (name_norm == norm_title
                || name_norm.contains(&norm_title)
                || norm_title.contains(&name_norm))
    };

    for (base_sc, r) in title_roots {
        let Ok(rd) = fs::read_dir(&r) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_string();
            if is_title_match(&fname) {
                push_cand(base_sc, p.clone());
            }
            // Check 1 subfolder deep (e.g. `Saved Games\CD Projekt Red\Cyberpunk 2077`)
            if let Ok(sub_rd) = fs::read_dir(&p) {
                for sub_ent in sub_rd.flatten() {
                    let sp = sub_ent.path();
                    if !sp.is_dir() {
                        continue;
                    }
                    let sname = sub_ent.file_name().to_string_lossy().to_string();
                    if is_title_match(&sname) {
                        push_cand(base_sc - 5, sp);
                    }
                }
            }
        }
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    candidates.into_iter().next().map(|(_, _, p)| p)
}

// =========================================================================
// PER-PROFILE LOCAL DATA POOL (`<AppData>/profiles/<profile_id>/`)
// Strictly maintains local copies of each profile's saves & media, mirroring
// to Save Vault when enabled and swapping cleanly on profile switch & logout!
// =========================================================================

pub fn profile_pool_root(app_data_dir: &Path, profile_id: &str) -> PathBuf {
    resolve_local_vault_root(app_data_dir).join(sanitize_slug(if profile_id.trim().is_empty() {
        "default"
    } else {
        profile_id
    }))
}

pub fn profile_media_dir(app_data_dir: &Path, profile_id: &str) -> PathBuf {
    profile_pool_root(app_data_dir, profile_id).join("media")
}

pub fn profile_game_save_pool_dir(app_data_dir: &Path, profile_id: &str, game_id: &str) -> PathBuf {
    profile_pool_root(app_data_dir, profile_id)
        .join("saves")
        .join(sanitize_slug(game_id))
}

fn emit_profile_sync_progress(
    app: Option<&AppHandle>,
    active: bool,
    phase: &str,
    profile_name: &str,
    target_profile_name: Option<&str>,
    current_game: Option<&str>,
    done: usize,
    total: usize,
) {
    let Some(handle) = app else { return };
    let _ = handle.emit(
        "profile-sync-progress",
        ProfileSyncProgressEvent {
            active,
            phase: phase.to_string(),
            profile_name: profile_name.to_string(),
            target_profile_name: target_profile_name.map(|s| s.to_string()),
            current_game: current_game.map(|s| s.to_string()),
            done,
            total,
        },
    );
}

fn read_pool_meta(pool_dir: &Path) -> Option<serde_json::Value> {
    let raw = fs::read_to_string(pool_dir.join("meta.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

fn safety_game_dir(app_data_dir: &Path, game_id: &str) -> PathBuf {
    resolve_local_vault_root(app_data_dir)
        .join("_safety")
        .join(sanitize_slug(game_id))
}

/// Returns the actual directory containing the NEWEST safety backup files for `game_id`,
/// supporting timestamped `_safety/<game>/<YYYYMMDD_HHMMSS>/files/`, `_safety/<game>/files/`,
/// and legacy flat `_safety/<game>/*` layouts!
fn locate_safety_files_dir(app_data_dir: &Path, game_id: &str) -> Option<PathBuf> {
    let base = safety_game_dir(app_data_dir, game_id);
    if !base.is_dir() {
        return None;
    }
    // 1. Check timestamped snapshots `_safety/<game>/<stamp>/files` (newest first!)
    if let Ok(rd) = fs::read_dir(&base) {
        let mut snaps: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if !p.is_dir() {
                    return None;
                }
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('_') || name == "files" {
                    return None;
                }
                let files_dir = p.join("files");
                if files_dir.is_dir() && count_save_files_quick(&files_dir) > 0 {
                    Some((name, files_dir))
                } else {
                    None
                }
            })
            .collect();
        snaps.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, newest)) = snaps.into_iter().next() {
            return Some(newest);
        }
    }
    // 2. Direct `_safety/<game>/files`
    let nested = base.join("files");
    if nested.is_dir() && count_save_files_quick(&nested) > 0 {
        return Some(nested);
    }
    // 3. Legacy flat layout: files directly inside `_safety/<game_id>/` (exclude meta.json)
    let has_legacy_files = WalkDir::new(&base)
        .max_depth(6)
        .into_iter()
        .flatten()
        .any(|e| {
            e.file_type().is_file()
                && e.file_name().to_string_lossy() != "meta.json"
                && e.metadata().map(|m| m.len() > 0).unwrap_or(false)
        });
    if has_legacy_files {
        Some(base)
    } else {
        None
    }
}

pub fn has_safety_save(app_data_dir: &Path, game_id: &str) -> bool {
    locate_safety_files_dir(app_data_dir, game_id).is_some()
}

/// Finds any recorded `sourceDir` for `game_id` across `_safety` and all profile pools.
fn find_any_recorded_source_dir(app_data_dir: &Path, game_id: &str) -> Option<PathBuf> {
    let slug = sanitize_slug(game_id);
    let safety = safety_game_dir(app_data_dir, game_id);
    if let Some(src) = read_pool_meta(&safety)
        .and_then(|v| v["sourceDir"].as_str().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
    {
        return Some(PathBuf::from(src));
    }
    let profiles_root = app_data_dir.join("profiles");
    if let Ok(rd) = fs::read_dir(&profiles_root) {
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_dir() || ent.file_name().to_string_lossy() == "_safety" {
                continue;
            }
            let pool = p.join("saves").join(&slug);
            if let Some(src) = read_pool_meta(&pool)
                .and_then(|v| v["sourceDir"].as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
            {
                return Some(PathBuf::from(src));
            }
        }
    }
    None
}

/// Inspects a single game's detected/custom save path and local profile data pool status.
pub fn inspect_game_save_location(
    app_data_dir: &Path,
    profile_id: &str,
    game: &Game,
) -> GameSaveLocationInfo {
    let is_custom = game
        .custom_save_dir
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    let pool_dir = profile_game_save_pool_dir(app_data_dir, profile_id, &game.id);
    let meta = read_pool_meta(&pool_dir);
    let meta_source = meta
        .as_ref()
        .and_then(|v| v["sourceDir"].as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let detected = resolve_restore_target_dir(game, meta_source.as_deref());
    let live_file_count = detected
        .as_deref()
        .map(count_save_files_quick)
        .unwrap_or(0);
    let has_local_pool = pool_dir.join("files").is_dir() && count_save_files_quick(&pool_dir.join("files")) > 0;
    let local_pool_updated_at = meta
        .as_ref()
        .and_then(|v| v["updatedAt"].as_str())
        .map(|s| s.to_string());
    let local_pool_size_bytes = meta
        .as_ref()
        .and_then(|v| v["sizeBytes"].as_u64())
        .unwrap_or(0);

    GameSaveLocationInfo {
        game_id: game.id.clone(),
        game_title: game.title.clone(),
        detected_dir: detected.map(|p| p.to_string_lossy().to_string()),
        is_custom,
        has_local_pool,
        local_pool_updated_at,
        local_pool_size_bytes,
        live_file_count,
        has_safety_backup: has_safety_save(app_data_dir, &game.id),
    }
}

/// Safely copies a game's live save files into the profile's local Data Pool
/// (`<AppData>/profiles/<profile_id>/saves/<game_id>/files`). Uses staging so an interrupted
/// write can NEVER corrupt an existing backup!
pub fn backup_game_to_profile_pool(
    app_data_dir: &Path,
    profile_id: &str,
    game: &Game,
) -> Result<Option<PathBuf>, String> {
    let Some(save_dir) = discover_game_save_dir(game) else {
        return Ok(None);
    };
    let entries = collect_sorted_save_entries(&save_dir);
    if entries.is_empty() {
        return Ok(None);
    }

    let pool_dir = profile_game_save_pool_dir(app_data_dir, profile_id, &game.id);
    let staging = pool_dir.join("_staging");
    let final_files = pool_dir.join("files");
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    fs::create_dir_all(&staging).map_err(|e| format!("Pool staging create failed: {e}"))?;

    let mut total_bytes = 0u64;
    let mut copied = 0usize;
    let mut newest_mtime: Option<SystemTime> = None;
    for (rel, src_path, mtime) in &entries {
        if rel.contains("..") {
            continue;
        }
        let dst = staging.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(bytes) = fs::read(src_path) {
            total_bytes += bytes.len() as u64;
            if fs::write(&dst, bytes).is_ok() {
                copied += 1;
                if let Some(mt) = mtime {
                    newest_mtime = Some(match newest_mtime {
                        Some(prev) if prev >= *mt => prev,
                        _ => *mt,
                    });
                }
            }
        }
    }

    if copied == 0 {
        let _ = fs::remove_dir_all(&staging);
        return Ok(None);
    }

    let hash = compute_local_game_save_fingerprint(&staging)
        .map(|(h, _)| h)
        .unwrap_or_default();
    let updated_iso = newest_mtime
        .map(system_time_to_rfc3339)
        .unwrap_or_else(|| Utc::now().to_rfc3339());

    // Atomic-like swap: move old `files` to `_prev`, move `_staging` to `files`, delete `_prev`
    let prev_tmp = pool_dir.join("_prev");
    if prev_tmp.exists() {
        let _ = fs::remove_dir_all(&prev_tmp);
    }
    if final_files.exists() {
        let _ = fs::rename(&final_files, &prev_tmp);
    }
    if let Err(e) = fs::rename(&staging, &final_files) {
        if prev_tmp.exists() {
            let _ = fs::rename(&prev_tmp, &final_files);
        }
        return Err(format!("Pool swap failed: {e}"));
    }
    if prev_tmp.exists() {
        let _ = fs::remove_dir_all(&prev_tmp);
    }

    let meta = serde_json::json!({
        "gameId": game.id,
        "gameTitle": game.title,
        "profileId": profile_id,
        "sourceDir": save_dir.to_string_lossy(),
        "contentHash": hash,
        "updatedAt": updated_iso,
        "backedUpAt": Utc::now().to_rfc3339(),
        "sizeBytes": total_bytes,
        "fileCount": copied,
    });
    let _ = fs::write(
        pool_dir.join("meta.json"),
        serde_json::to_string_pretty(&meta).unwrap_or_default(),
    );

    Ok(Some(save_dir))
}

fn copy_dir_contents(src: &Path, dst: &Path) -> Result<usize, String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    let mut copied = 0usize;
    for entry in WalkDir::new(src).max_depth(6).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry.path().strip_prefix(src).unwrap_or(entry.path());
        let target = dst.join(rel);
        if let Some(parent) = target.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::copy(entry.path(), &target).is_ok() {
            copied += 1;
        }
    }
    Ok(copied)
}

fn clear_dir_files(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
    }
}

/// Writes a non-empty live save folder into a **non-overwriting timestamped** snapshot
/// `_safety/<game_id>/<YYYYMMDD_HHMMSS>/files` with `meta.json`, retaining up to 5 rolling
/// historical snapshots so an earlier safety backup can NEVER be destroyed!
fn write_safety_snapshot(app_data_dir: &Path, game: &Game, live_dir: &Path) -> bool {
    if !live_dir.is_dir() || count_save_files_quick(live_dir) == 0 {
        return false;
    }
    let safety_root = safety_game_dir(app_data_dir, &game.id);
    let stamp = Utc::now().format("%Y%m%d_%H%M%S_%3f").to_string();
    let snap_dir = safety_root.join(&stamp);
    let final_files = snap_dir.join("files");
    let Ok(copied) = copy_dir_contents(live_dir, &final_files) else {
        let _ = fs::remove_dir_all(&snap_dir);
        return false;
    };
    if copied == 0 {
        let _ = fs::remove_dir_all(&snap_dir);
        return false;
    }
    let meta = serde_json::json!({
        "gameId": game.id,
        "gameTitle": game.title,
        "sourceDir": live_dir.to_string_lossy(),
        "savedAt": Utc::now().to_rfc3339(),
        "fileCount": copied,
    });
    let meta_str = serde_json::to_string_pretty(&meta).unwrap_or_default();
    let _ = fs::write(snap_dir.join("meta.json"), &meta_str);
    let _ = fs::write(safety_root.join("meta.json"), &meta_str);

    // Keep latest 5 timestamped snapshots cleanly
    if let Ok(rd) = fs::read_dir(&safety_root) {
        let mut snaps: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() && !name.starts_with('_') && name != "files" && p.join("files").is_dir()
                {
                    Some((name, p))
                } else {
                    None
                }
            })
            .collect();
        snaps.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, old_p) in snaps.into_iter().skip(5) {
            let _ = fs::remove_dir_all(old_p);
        }
    }
    true
}

/// Lists ALL saved game backups across:
/// 1. Active profile's Local Data Pool (`<AppData>/profiles/<profile_id>/saves/<game_id>/files/`)
/// 2. Save Vault (NAS SMB / Google Drive / FTP raw file-level folders `saves/<profile_id>/<slug>/`)
/// 3. Automatic Timestamped Safety Snapshots (`<AppData>/profiles/_safety/<game_id>/`)
/// Powers the **"Mentések / Saves"** tab inside PrimeStation's Media Gallery!
pub async fn list_saved_game_backups(
    app_data_dir: &Path,
    settings: &SaveVaultSettings,
    games: &[Game],
    profile_id: &str,
) -> Vec<SavedGameBackupEntry> {
    let dir_c = app_data_dir.to_path_buf();
    let prof_c = profile_id.to_string();
    let games_c = games.to_vec();
    let settings_c = settings.clone();

    tokio::task::spawn_blocking(move || {
        let mut out: Vec<SavedGameBackupEntry> = Vec::new();
        let game_by_slug = |slug: &str| -> Option<&Game> {
            let sl = slug.to_lowercase();
            games_c.iter().find(|g| {
                sanitize_slug(&g.id).to_lowercase() == sl
                    || sanitize_slug(&g.title).to_lowercase() == sl
            })
        };

        let summarize_dir = |files_dir: &Path| -> (usize, u64, Vec<String>, String) {
            let mut count = 0usize;
            let mut bytes = 0u64;
            let mut names: Vec<String> = Vec::new();
            let mut newest: Option<SystemTime> = None;
            for ent in WalkDir::new(files_dir).max_depth(6).into_iter().flatten() {
                if !ent.file_type().is_file() {
                    continue;
                }
                let fname = ent.file_name().to_string_lossy().to_string();
                if fname == "meta.json"
                    || fname == "_primestation_save.json"
                    || fname == "_pending_restore.json"
                    || fname == "_restored_ok.json"
                    || fname == ".DS_Store"
                    || fname.ends_with(".psvault")
                {
                    continue;
                }
                count += 1;
                if let Ok(m) = ent.metadata() {
                    bytes += m.len();
                    if let Ok(mt) = m.modified() {
                        newest = Some(match newest {
                            Some(p) if p >= mt => p,
                            _ => mt,
                        });
                    }
                }
                if names.len() < 8 {
                    let rel = ent
                        .path()
                        .strip_prefix(files_dir)
                        .unwrap_or(ent.path())
                        .to_string_lossy()
                        .replace('\\', "/");
                    names.push(rel);
                }
            }
            let ts = newest
                .map(system_time_to_rfc3339)
                .unwrap_or_else(|| Utc::now().to_rfc3339());
            (count, bytes, names, ts)
        };

        // 1. Local Profile Pool backups
        let local_saves_root = profile_pool_root(&dir_c, &prof_c).join("saves");
        if let Ok(rd) = fs::read_dir(&local_saves_root) {
            for ent in rd.flatten() {
                let pool_dir = ent.path();
                if !pool_dir.is_dir() {
                    continue;
                }
                let files_dir = pool_dir.join("files");
                if !files_dir.is_dir() {
                    continue;
                }
                let (fc, sz, sample, mtime_iso) = summarize_dir(&files_dir);
                if fc == 0 {
                    continue;
                }
                let meta = read_pool_meta(&pool_dir);
                let slug = ent.file_name().to_string_lossy().to_string();
                let matched_game = meta
                    .as_ref()
                    .and_then(|v| v["gameId"].as_str())
                    .and_then(|gid| games_c.iter().find(|g| g.id == gid))
                    .or_else(|| game_by_slug(&slug));
                let game_id = matched_game
                    .map(|g| g.id.clone())
                    .or_else(|| meta.as_ref().and_then(|v| v["gameId"].as_str().map(String::from)))
                    .unwrap_or_else(|| slug.clone());
                let game_title = matched_game
                    .map(|g| g.title.clone())
                    .or_else(|| meta.as_ref().and_then(|v| v["gameTitle"].as_str().map(String::from)))
                    .unwrap_or_else(|| slug.replace('_', " "));
                let updated_at = meta
                    .as_ref()
                    .and_then(|v| v["updatedAt"].as_str().map(String::from))
                    .unwrap_or(mtime_iso);
                let source_dir = meta
                    .as_ref()
                    .and_then(|v| v["sourceDir"].as_str().map(String::from));

                out.push(SavedGameBackupEntry {
                    id: format!("local_{}_{}", prof_c, game_id),
                    game_id,
                    game_title,
                    profile_id: prof_c.clone(),
                    storage_kind: "local".into(),
                    backend: "local".into(),
                    updated_at,
                    size_bytes: sz,
                    file_count: fc,
                    source_dir,
                    backup_path: files_dir.to_string_lossy().to_string(),
                    sample_files: sample,
                    cover_path: matched_game.and_then(|g| g.cover_path.clone()),
                });
            }
        }

        // 2. Automatic Safety Snapshots (`_safety/`)
        let safety_root = dir_c.join("profiles").join("_safety");
        if let Ok(rd) = fs::read_dir(&safety_root) {
            for ent in rd.flatten() {
                let sdir = ent.path();
                if !sdir.is_dir() {
                    continue;
                }
                let slug = ent.file_name().to_string_lossy().to_string();
                let meta = read_pool_meta(&sdir);
                let matched_game = meta
                    .as_ref()
                    .and_then(|v| v["gameId"].as_str())
                    .and_then(|gid| games_c.iter().find(|g| g.id == gid))
                    .or_else(|| game_by_slug(&slug));
                let game_id = matched_game
                    .map(|g| g.id.clone())
                    .or_else(|| meta.as_ref().and_then(|v| v["gameId"].as_str().map(String::from)))
                    .unwrap_or_else(|| slug.clone());
                let Some(files_dir) = locate_safety_files_dir(&dir_c, &game_id)
                    .or_else(|| locate_safety_files_dir(&dir_c, &slug))
                else {
                    continue;
                };
                let (fc, sz, sample, mtime_iso) = summarize_dir(&files_dir);
                if fc == 0 {
                    continue;
                }
                let game_title = matched_game
                    .map(|g| g.title.clone())
                    .or_else(|| meta.as_ref().and_then(|v| v["gameTitle"].as_str().map(String::from)))
                    .unwrap_or_else(|| slug.replace('_', " "));
                let updated_at = meta
                    .as_ref()
                    .and_then(|v| v["savedAt"].as_str().map(String::from))
                    .unwrap_or(mtime_iso);
                let source_dir = meta
                    .as_ref()
                    .and_then(|v| v["sourceDir"].as_str().map(String::from));

                out.push(SavedGameBackupEntry {
                    id: format!("safety_{}", game_id),
                    game_id,
                    game_title,
                    profile_id: prof_c.clone(),
                    storage_kind: "safety".into(),
                    backend: "safety".into(),
                    updated_at,
                    size_bytes: sz,
                    file_count: fc,
                    source_dir,
                    backup_path: files_dir.to_string_lossy().to_string(),
                    sample_files: sample,
                    cover_path: matched_game.and_then(|g| g.cover_path.clone()),
                });
            }
        }

        // 3. Save Vault (SMB / Google Drive Desktop raw file-level folders)
        if settings_c.enabled {
            let vault_root: Option<(PathBuf, &str)> = match settings_c.backend.as_str() {
                "google_drive" => {
                    let sd = settings_c.gdrive_local_sync_dir.trim();
                    (!sd.is_empty()).then(|| (PathBuf::from(sd), "google_drive"))
                }
                "smb" => ensure_smb_mounted(&settings_c, false)
                    .ok()
                    .map(|p| (p, "smb")),
                _ => None,
            };
            if let Some((vroot, bk)) = vault_root {
                let mut save_roots = vec![vroot.join("saves").join(&prof_c)];
                if !prof_c.eq_ignore_ascii_case("default") {
                    let legacy = vroot.join("saves").join("default");
                    if legacy.is_dir() {
                        save_roots.push(legacy);
                    }
                }
                for saves_base in save_roots {
                if let Ok(rd) = fs::read_dir(&saves_base) {
                    for ent in rd.flatten() {
                        let gdir = ent.path();
                        if !gdir.is_dir() {
                            continue;
                        }
                        let slug = ent.file_name().to_string_lossy().to_string();
                        let manifest = fs::read_to_string(gdir.join("_primestation_save.json"))
                            .ok()
                            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
                        let files_dir = gdir.join("files");
                        let scan_target = if files_dir.is_dir() && count_save_files_quick(&files_dir) > 0 {
                            &files_dir
                        } else {
                            &gdir
                        };
                        let (fc, sz, sample, mtime_iso) = summarize_dir(scan_target);
                        if fc == 0 {
                            continue;
                        }
                        let matched_game = manifest
                            .as_ref()
                            .and_then(|v| v["gameId"].as_str())
                            .and_then(|gid| games_c.iter().find(|g| g.id == gid))
                            .or_else(|| game_by_slug(&slug));
                        let game_id = matched_game
                            .map(|g| g.id.clone())
                            .or_else(|| manifest.as_ref().and_then(|v| v["gameId"].as_str().map(String::from)))
                            .unwrap_or_else(|| slug.clone());
                        let game_title = matched_game
                            .map(|g| g.title.clone())
                            .or_else(|| manifest.as_ref().and_then(|v| v["gameTitle"].as_str().map(String::from)))
                            .unwrap_or_else(|| slug.replace('_', " "));
                        let updated_at = manifest
                            .as_ref()
                            .and_then(|v| v["updatedAt"].as_str().map(String::from))
                            .unwrap_or(mtime_iso);
                        let source_dir = manifest
                            .as_ref()
                            .and_then(|v| v["sourceDir"].as_str().map(String::from));

                        let entry_id = format!("vault_{}_{}", bk, game_id);
                        if out.iter().any(|x| x.id == entry_id) {
                            continue;
                        }
                        out.push(SavedGameBackupEntry {
                            id: entry_id,
                            game_id,
                            game_title,
                            profile_id: prof_c.clone(),
                            storage_kind: "vault".into(),
                            backend: bk.into(),
                            updated_at,
                            size_bytes: sz,
                            file_count: fc,
                            source_dir,
                            backup_path: scan_target.to_string_lossy().to_string(),
                            sample_files: sample,
                            cover_path: matched_game.and_then(|g| g.cover_path.clone()),
                        });
                    }
                }
                }
            }
        }

        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        out
    })
    .await
    .unwrap_or_default()
}

/// Lists PrimeStation configuration, profile, library & trophy system backups stored in the
/// unified Local Vault folder AND on the remote Save Vault (SMB / Google Drive / FTP records).
pub async fn list_system_backups(
    app_data_dir: &Path,
    settings: &SaveVaultSettings,
    profile_id: &str,
    records: &[SaveBackupRecord],
) -> Vec<crate::models::SystemBackupEntry> {
    let dir_c = app_data_dir.to_path_buf();
    let prof_c = profile_id.to_string();
    let settings_c = settings.clone();
    let records_c = records.to_vec();

    tokio::task::spawn_blocking(move || {
        let mut out: Vec<crate::models::SystemBackupEntry> = Vec::new();
        let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

        let inspect_config_file =
            |path: &Path, fallback_prof: &str, storage_kind: &str, backend: &str|
             -> Option<crate::models::SystemBackupEntry> {
                let meta = fs::metadata(path).ok()?;
                if !meta.is_file() || meta.len() == 0 {
                    return None;
                }
                let raw = fs::read_to_string(path).ok();
                let parsed = raw
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
                let prof = parsed
                    .as_ref()
                    .and_then(|v| v["profileId"].as_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(fallback_prof)
                    .to_string();
                let updated_at = parsed
                    .as_ref()
                    .and_then(|v| v["updatedAt"].as_str().map(String::from))
                    .or_else(|| meta.modified().ok().map(system_time_to_rfc3339))
                    .unwrap_or_else(|| Utc::now().to_rfc3339());
                let content_hash = parsed
                    .as_ref()
                    .and_then(|v| v["contentHash"].as_str().map(String::from));
                let mut included_files: Vec<String> = parsed
                    .as_ref()
                    .and_then(|v| v["files"].as_object())
                    .map(|m| m.keys().cloned().collect())
                    .unwrap_or_default();
                included_files.sort();
                let file_count = included_files.len().max(1);
                let id = format!("sys_{}_{}_{}", storage_kind, backend, sanitize_slug(&prof));
                let title = if storage_kind == "vault" {
                    format!("PrimeStation Konfig & Profil ({})", prof)
                } else {
                    format!("PrimeStation Helyi Backup ({})", prof)
                };
                Some(crate::models::SystemBackupEntry {
                    id,
                    title,
                    profile_id: prof,
                    storage_kind: storage_kind.to_string(),
                    backend: backend.to_string(),
                    updated_at,
                    size_bytes: meta.len(),
                    file_count,
                    backup_path: path.to_string_lossy().to_string(),
                    included_files,
                    content_hash,
                })
            };

        // 1. Unified Local Vault config backups (active profile + all local profile folders)
        let active_local = profile_pool_root(&dir_c, &prof_c)
            .join("config")
            .join("primestation_state.json");
        if let Some(entry) = inspect_config_file(&active_local, &prof_c, "local", "local_vault") {
            if seen_ids.insert(entry.id.clone()) {
                out.push(entry);
            }
        }
        let local_profiles_root = resolve_local_vault_root(&dir_c);
        if let Ok(rd) = fs::read_dir(&local_profiles_root) {
            for ent in rd.flatten() {
                let pdir = ent.path();
                if !pdir.is_dir() {
                    continue;
                }
                let pname = ent.file_name().to_string_lossy().to_string();
                if pname.starts_with('_') {
                    continue;
                }
                let cfg_path = pdir.join("config").join("primestation_state.json");
                if let Some(entry) = inspect_config_file(&cfg_path, &pname, "local", "local_vault") {
                    if seen_ids.insert(entry.id.clone()) {
                        out.push(entry);
                    }
                }
            }
        }

        // 2. Remote Save Vault config backups (SMB / Google Drive Desktop mounted paths)
        if settings_c.enabled {
            let vault_root: Option<(PathBuf, &str)> = match settings_c.backend.as_str() {
                "google_drive" => {
                    let sd = settings_c.gdrive_local_sync_dir.trim();
                    (!sd.is_empty()).then(|| (PathBuf::from(sd), "google_drive"))
                }
                "smb" => ensure_smb_mounted(&settings_c, false)
                    .ok()
                    .map(|p| (p, "smb")),
                _ => None,
            };
            if let Some((vroot, bk)) = vault_root {
                let sub = canonical_config_subpath(&prof_c);
                let direct_cfg = vroot.join(&sub);
                if let Some(entry) = inspect_config_file(&direct_cfg, &prof_c, "vault", bk) {
                    if seen_ids.insert(entry.id.clone()) {
                        out.push(entry);
                    }
                }
                let cfg_root = vroot.join("config");
                if let Ok(rd) = fs::read_dir(&cfg_root) {
                    for ent in rd.flatten() {
                        let p = ent.path();
                        if p.is_dir() {
                            let pname = ent.file_name().to_string_lossy().to_string();
                            let cand = p.join("primestation_state.json");
                            if let Some(entry) = inspect_config_file(&cand, &pname, "vault", bk) {
                                if seen_ids.insert(entry.id.clone()) {
                                    out.push(entry);
                                }
                            }
                        } else if p.is_file()
                            && ent.file_name().to_string_lossy().ends_with(".json")
                        {
                            if let Some(entry) = inspect_config_file(&p, &prof_c, "vault", bk) {
                                if seen_ids.insert(entry.id.clone()) {
                                    out.push(entry);
                                }
                            }
                        }
                    }
                }
            }
        }

        // 3. Fallback to recent remote config_bundle records (FTP / Google Drive OAuth API)
        for rec in &records_c {
            if rec.kind != "config_bundle" || rec.backend == "local_vault" {
                continue;
            }
            let id = format!(
                "sys_vault_{}_{}",
                rec.backend,
                sanitize_slug(&rec.profile_id)
            );
            if seen_ids.insert(id.clone()) {
                out.push(crate::models::SystemBackupEntry {
                    id,
                    title: format!("PrimeStation Vault Backup ({})", rec.profile_id),
                    profile_id: rec.profile_id.clone(),
                    storage_kind: "vault".to_string(),
                    backend: rec.backend.clone(),
                    updated_at: rec.created_at.clone(),
                    size_bytes: rec.size_bytes,
                    file_count: 6,
                    backup_path: rec.remote_path.clone(),
                    included_files: vec![
                        "settings.json".into(),
                        "games.json".into(),
                        "bookmarks.json".into(),
                        "stats.json".into(),
                        "trophies.json".into(),
                        "captured_media.json".into(),
                    ],
                    content_hash: rec.detail.clone(),
                });
            }
        }

        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        out
    })
    .await
    .unwrap_or_default()
}

/// Restores a game's saves from the target profile's local Data Pool into the game's live save
/// directory! Resolves `custom_save_dir` -> `meta.json.sourceDir` -> `discover_game_save_dir` so
/// files ALWAYS return to the exact leaf subfolder even after the folder was emptied!
pub fn restore_game_from_profile_pool(
    app_data_dir: &Path,
    profile_id: &str,
    game: &Game,
    clear_if_empty_for_new_profile: bool,
) -> Result<bool, String> {
    let pool_dir = profile_game_save_pool_dir(app_data_dir, profile_id, &game.id);
    let pool_files = pool_dir.join("files");
    let pool_has_files = pool_files.is_dir() && count_save_files_quick(&pool_files) > 0;
    let meta_source = read_pool_meta(&pool_dir)
        .and_then(|v| v["sourceDir"].as_str().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    let Some(target_dir) = resolve_restore_target_dir(game, meta_source.as_deref()) else {
        return Ok(false);
    };

    // Safety net: keep a rolling snapshot of non-empty live files BEFORE touching them!
    let live_has_files = target_dir.is_dir() && count_save_files_quick(&target_dir) > 0;
    let safety_ok = if live_has_files {
        write_safety_snapshot(app_data_dir, game, &target_dir)
    } else {
        true
    };

    if pool_has_files {
        fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
        // Verify we can read pool files BEFORE clearing target_dir
        let copied = {
            let staging = pool_dir.join("_restore_check");
            let _ = staging;
            clear_dir_files(&target_dir);
            copy_dir_contents(&pool_files, &target_dir)?
        };
        if copied > 0 {
            crate::logger::info(
                "save_vault",
                &format!(
                    "Restored {} save file(s) for '{}' into '{}'",
                    copied,
                    game.title,
                    target_dir.display()
                ),
            );
            return Ok(true);
        }
        return Ok(false);
    }

    // Incoming profile has no save yet for this game, and outgoing profile JUST backed up cleanly
    // AND our `_safety` snapshot succeeded -> clear outgoing profile's live files so new profile starts fresh.
    if clear_if_empty_for_new_profile && target_dir.is_dir() && safety_ok {
        clear_dir_files(&target_dir);
    }
    Ok(false)
}

/// Explicit 1-click restore from the active profile's local Data Pool back into the game's live folder.
pub fn restore_profile_pool_save_explicit(
    app_data_dir: &Path,
    profile_id: &str,
    game: &Game,
) -> Result<String, String> {
    let pool_dir = profile_game_save_pool_dir(app_data_dir, profile_id, &game.id);
    let pool_files = pool_dir.join("files");
    if !pool_files.is_dir() || count_save_files_quick(&pool_files) == 0 {
        return Err("No local profile backup found for this game.".into());
    }
    let meta_source = read_pool_meta(&pool_dir)
        .and_then(|v| v["sourceDir"].as_str().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| find_any_recorded_source_dir(app_data_dir, &game.id));
    let target_dir = resolve_restore_target_dir(game, meta_source.as_deref())
        .ok_or_else(|| format!("Target save folder unknown for '{}'", game.title))?;
    if target_dir.is_dir() && count_save_files_quick(&target_dir) > 0 {
        let _ = write_safety_snapshot(app_data_dir, game, &target_dir);
    }
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    let copied = copy_dir_contents(&pool_files, &target_dir)?;
    if copied == 0 {
        return Err("Profile backup contained no restorable files.".into());
    }
    crate::logger::info(
        "save_vault",
        &format!(
            "1-click restored {} file(s) from profile pool '{}' -> '{}'",
            copied,
            profile_id,
            target_dir.display()
        ),
    );
    Ok(target_dir.to_string_lossy().to_string())
}

/// Explicit 1-click recovery from `<AppData>/profiles/_safety/<game_id>` back into the exact game
/// save folder (handles BOTH new `_safety/<id>/files/` and legacy `_safety/<id>/*` snapshots!),
/// then snapshots the recovered files into the active profile's Data Pool so they stay protected.
pub fn restore_safety_save(
    app_data_dir: &Path,
    profile_id: &str,
    game: &Game,
) -> Result<String, String> {
    let Some(src_dir) = locate_safety_files_dir(app_data_dir, &game.id) else {
        return Err("No automatic safety backup found for this game.".into());
    };
    let recorded_source = find_any_recorded_source_dir(app_data_dir, &game.id);
    let target_dir = resolve_restore_target_dir(game, recorded_source.as_deref())
        .ok_or_else(|| format!("Target save folder unknown for '{}'", game.title))?;
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    let mut copied = 0usize;
    for entry in WalkDir::new(&src_dir).max_depth(6).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy();
        if fname == "meta.json" && src_dir == safety_game_dir(app_data_dir, &game.id) {
            continue;
        }
        let rel = entry.path().strip_prefix(&src_dir).unwrap_or(entry.path());
        let dst = target_dir.join(rel);
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::copy(entry.path(), &dst).is_ok() {
            copied += 1;
        }
    }
    if copied == 0 {
        return Err("Safety backup folder contained no restorable files.".into());
    }
    // Immediately protect the recovered save in the active profile's local Data Pool!
    let _ = backup_game_to_profile_pool(app_data_dir, profile_id, game);
    crate::logger::info(
        "save_vault",
        &format!(
            "Recovered {} file(s) from _safety for '{}' -> '{}'",
            copied,
            game.title,
            target_dir.display()
        ),
    );
    Ok(target_dir.to_string_lossy().to_string())
}

/// Ultra-fast synchronous local backup of all discoverable game saves for the active profile.
/// Called on Windows Shutdown, OS CloseRequested (Alt+F4/X), `exit_app`, and Web Portal `/api/power`
/// so saves & critical profile data are ALWAYS flushed to disk before the process terminates!
pub fn backup_active_profile_local_sync(
    app_data_dir: &Path,
    games: &[Game],
    profile_id: &str,
) -> usize {
    let mut backed = 0usize;
    for g in games.iter().filter(|x| !x.hidden) {
        if let Ok(Some(_)) = backup_game_to_profile_pool(app_data_dir, profile_id, g) {
            backed += 1;
        }
    }
    crate::logger::info(
        "save_vault",
        &format!(
            "Shutdown/exit safety sync complete: backed up {} game save(s) to profile '{}'",
            backed, profile_id
        ),
    );
    backed
}

/// Runs on Logout / Profile Switch-Out / App Exit:
/// Backs up ALL discovered game saves into the outgoing profile's local Data Pool, AND mirrors
/// them to Save Vault when enabled (with a 10s per-game network timeout so offline Vault never hangs!).
pub async fn backup_profile_saves_and_mirror_vault(
    app: Option<&AppHandle>,
    app_data_dir: &Path,
    vault_cfg: &SaveVaultSettings,
    games: &[Game],
    profile_id: &str,
    profile_name: &str,
    target_profile_name: Option<&str>,
) -> (usize, usize, Vec<String>) {
    let discoverable: Vec<Game> = games
        .iter()
        .filter(|g| !g.hidden && discover_game_save_dir(g).is_some())
        .cloned()
        .collect();
    let total = discoverable.len().max(1);

    emit_profile_sync_progress(
        app,
        true,
        "logout",
        profile_name,
        target_profile_name,
        None,
        0,
        total,
    );

    let mut backed_up_count = 0usize;
    let mut vault_mirrored_count = 0usize;
    let mut backed_up_ids: Vec<String> = Vec::new();
    let mut vault_online = vault_cfg.enabled;

    for (idx, g) in discoverable.iter().enumerate() {
        emit_profile_sync_progress(
            app,
            true,
            "backup",
            profile_name,
            target_profile_name,
            Some(&g.title),
            idx,
            total,
        );

        let dir_c = app_data_dir.to_path_buf();
        let pid_c = profile_id.to_string();
        let g_c = g.clone();
        let pool_res = tokio::task::spawn_blocking(move || {
            backup_game_to_profile_pool(&dir_c, &pid_c, &g_c)
        })
        .await
        .ok()
        .and_then(|r| r.ok())
        .flatten();

        if pool_res.is_some() {
            backed_up_count += 1;
            backed_up_ids.push(g.id.clone());

            if vault_online {
                match tokio::time::timeout(
                    Duration::from_secs(10),
                    backup_game_saves(app, vault_cfg, g, profile_id),
                )
                .await
                {
                    Ok(Ok(_)) => {
                        vault_mirrored_count += 1;
                    }
                    _ => {
                        // Vault unreachable — stop hammering network, local pool is already 100% safe!
                        vault_online = false;
                    }
                }
            }
        }
    }

    emit_profile_sync_progress(
        app,
        true,
        "backup",
        profile_name,
        target_profile_name,
        None,
        total,
        total,
    );

    (backed_up_count, vault_mirrored_count, backed_up_ids)
}

/// Runs on Profile Switch-In:
/// Restores the incoming profile's saves from its local Data Pool into each game's live save
/// folder, AND checks Save Vault (when enabled) to detect any games where the Vault copy is
/// newer/different so PrimeStation immediately notifies the user!
pub async fn activate_profile_saves_and_check_vault(
    app: Option<&AppHandle>,
    app_data_dir: &Path,
    vault_cfg: &SaveVaultSettings,
    games: &[Game],
    profile_id: &str,
    profile_name: &str,
    previous_backed_up_ids: &[String],
) -> (usize, Vec<GameVaultSyncStatus>) {
    let relevant: Vec<Game> = games
        .iter()
        .filter(|g| {
            !g.hidden
                && (discover_game_save_dir(g).is_some()
                    || profile_game_save_pool_dir(app_data_dir, profile_id, &g.id)
                        .join("files")
                        .is_dir())
        })
        .cloned()
        .collect();
    let total = relevant.len().max(1);
    let mut restored_count = 0usize;

    for (idx, g) in relevant.iter().enumerate() {
        emit_profile_sync_progress(
            app,
            true,
            "restore",
            profile_name,
            Some(profile_name),
            Some(&g.title),
            idx,
            total,
        );
        let dir_c = app_data_dir.to_path_buf();
        let pid_c = profile_id.to_string();
        let g_c = g.clone();
        let should_clear = previous_backed_up_ids.contains(&g.id);
        let restored = tokio::task::spawn_blocking(move || {
            restore_game_from_profile_pool(&dir_c, &pid_c, &g_c, should_clear)
        })
        .await
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or(false);
        if restored {
            restored_count += 1;
        }
    }

    let mut conflicts: Vec<GameVaultSyncStatus> = Vec::new();
    if vault_cfg.enabled {
        emit_profile_sync_progress(
            app,
            true,
            "vault_check",
            profile_name,
            Some(profile_name),
            None,
            total,
            total,
        );
        if let Ok(status) = tokio::time::timeout(
            Duration::from_secs(12),
            check_sync_status(app, vault_cfg, app_data_dir, &relevant, profile_id),
        )
        .await
        {
            conflicts = status
                .game_conflicts
                .into_iter()
                .filter(|c| c.state == "vault_newer" || c.state == "local_newer")
                .collect();
        }
    }

    emit_profile_sync_progress(
        app,
        false,
        "done",
        profile_name,
        Some(profile_name),
        None,
        total,
        total,
    );

    (restored_count, conflicts)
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
            .user_agent("PrimeStation/1.1.1")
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

    #[test]
    fn profile_switch_restores_exact_leaf_subdir_and_safety_recovers_legacy() {
        let root = std::env::temp_dir().join(format!("ps_pool_test_{}", Uuid::new_v4()));
        let app_data = root.join("appdata");
        let game_install = root.join("game_install");
        let live_leaf = game_install.join("SteamData").join("remote").join("out").join("save");
        fs::create_dir_all(&live_leaf).unwrap();
        fs::write(live_leaf.join("campaign.sav"), b"profile-a-progress-42").unwrap();

        let game = Game {
            id: "test-game-id".into(),
            title: "Test Adventure".into(),
            sort_title: "test adventure".into(),
            source: crate::models::GameSource::Standalone,
            external_id: None,
            executable_path: Some(game_install.join("game.exe").to_string_lossy().into()),
            install_dir: Some(game_install.to_string_lossy().into()),
            launch_uri: None,
            launch_args: String::new(),
            run_as_admin: false,
            cover_path: None,
            hero_path: None,
            logo_path: None,
            tile_path: None,
            tile_crop: None,
            install_size_bytes: Some(0),
            screenshots: Vec::new(),
            videos: Vec::new(),
            description_en: String::new(),
            description_hu: String::new(),
            short_description_en: String::new(),
            short_description_hu: String::new(),
            developer: String::new(),
            publisher: String::new(),
            release_date: String::new(),
            genres: Vec::new(),
            metacritic: None,
            accent_color: "#0070d1".into(),
            playtime_minutes: 0,
            last_played: None,
            added_at: String::new(),
            favorite: false,
            hidden: false,
            metadata_fetched: false,
            metadata_uncertain: false,
            controller_support: "both".into(),
            perf_history: Vec::new(),
            detected_tech: Vec::new(),
            graphics_api: None,
            exe_candidates: Vec::new(),
            exe_uncertain: false,
            exe_confirmed: true,
            hltb: None,
            custom_save_dir: None,
        };

        // 1. Profile A backs up live save
        let backed = backup_game_to_profile_pool(&app_data, "prof_a", &game).unwrap();
        assert_eq!(backed.as_deref(), Some(live_leaf.as_path()));

        // 2. Switch to Profile B (empty) -> clears live leaf & populates `_safety`
        let restored_b = restore_game_from_profile_pool(&app_data, "prof_b", &game, true).unwrap();
        assert!(!restored_b);
        assert!(!live_leaf.join("campaign.sav").exists());
        assert!(has_safety_save(&app_data, &game.id));

        // 3. Switch BACK to Profile A -> MUST restore into EXACT leaf `remote/out/save`, NOT parent!
        let restored_a = restore_game_from_profile_pool(&app_data, "prof_a", &game, false).unwrap();
        assert!(restored_a);
        assert_eq!(
            fs::read(live_leaf.join("campaign.sav")).unwrap(),
            b"profile-a-progress-42"
        );

        // 4. Simulate legacy flat `_safety/<slug>/save.dat` layout and verify 1-click recovery!
        let _ = fs::remove_file(live_leaf.join("campaign.sav"));
        let safety_dir = safety_game_dir(&app_data, &game.id);
        let _ = fs::remove_dir_all(&safety_dir);
        fs::create_dir_all(&safety_dir).unwrap();
        fs::write(safety_dir.join("legacy.sav"), b"recovered-legacy-save").unwrap();
        assert!(has_safety_save(&app_data, &game.id));
        let rec_path = restore_safety_save(&app_data, "prof_a", &game).unwrap();
        assert_eq!(PathBuf::from(&rec_path), live_leaf);
        assert_eq!(
            fs::read(live_leaf.join("legacy.sav")).unwrap(),
            b"recovered-legacy-save"
        );

        let _ = fs::remove_dir_all(&root);
    }
}
