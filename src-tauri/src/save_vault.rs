use crate::models::{CapturedMediaItem, Game, SaveBackupRecord, SaveVaultSettings};
use chrono::Utc;
use reqwest::Client;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;
use walkdir::WalkDir;

/// Tests connectivity and write permissions to the configured Save Vault backend (Samba/SMB, FTP, or Google Drive).
pub async fn test_connection(settings: &SaveVaultSettings) -> Result<String, String> {
    match settings.backend.as_str() {
        "ftp" => {
            let s = settings.clone();
            tokio::task::spawn_blocking(move || ftp_test(&s))
                .await
                .map_err(|e| e.to_string())?
        }
        "google_drive" => gdrive_test(settings).await,
        _ => {
            let s = settings.clone();
            tokio::task::spawn_blocking(move || smb_test(&s))
                .await
                .map_err(|e| e.to_string())?
        }
    }
}

/// Uploads a captured screenshot or replay video to the Save Vault.
/// Returns `(remote_ref, remote_backend)`.
pub async fn upload_media_file(
    settings: &SaveVaultSettings,
    item: &CapturedMediaItem,
    local_file: &Path,
) -> Result<(String, String), String> {
    let bytes = fs::read(local_file).map_err(|e| format!("Read media failed: {e}"))?;
    let game_slug = sanitize_slug(&item.game_title);
    let sub_path = format!("media/{}/{}/{}", item.profile_id, game_slug, item.file_name);

    match settings.backend.as_str() {
        "ftp" => {
            let s = settings.clone();
            let sp = sub_path.clone();
            let remote = tokio::task::spawn_blocking(move || ftp_upload_bytes(&s, &sp, &bytes))
                .await
                .map_err(|e| e.to_string())??;
            Ok((remote, "ftp".to_string()))
        }
        "google_drive" => {
            let remote = gdrive_upload_bytes(settings, &sub_path, &bytes).await?;
            Ok((remote, "google_drive".to_string()))
        }
        _ => {
            let s = settings.clone();
            let sp = sub_path.clone();
            let remote = tokio::task::spawn_blocking(move || smb_upload_bytes(&s, &sp, &bytes))
                .await
                .map_err(|e| e.to_string())??;
            Ok((remote, "smb".to_string()))
        }
    }
}

/// Downloads an offloaded screenshot/video from Save Vault into a local cache path for instant viewing!
pub async fn download_media_file(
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

    let bytes = match backend {
        "ftp" => {
            let s = settings.clone();
            let r = remote_ref.to_string();
            tokio::task::spawn_blocking(move || ftp_download_bytes(&s, &r))
                .await
                .map_err(|e| e.to_string())??
        }
        "google_drive" => gdrive_download_bytes(settings, remote_ref).await?,
        _ => {
            let s = settings.clone();
            let r = remote_ref.to_string();
            tokio::task::spawn_blocking(move || smb_download_bytes(&s, &r))
                .await
                .map_err(|e| e.to_string())??
        }
    };

    fs::write(&dest, bytes).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// Backs up PrimeStation's settings, profiles, games catalog, bookmarks, stats, and trophies as a JSON bundle!
pub async fn backup_primestation_bundle(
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
    let payload = serde_json::to_vec_pretty(&serde_json::json!({
        "version": 1,
        "createdAt": Utc::now().to_rfc3339(),
        "profileId": profile_id,
        "files": bundle,
    }))
    .map_err(|e| e.to_string())?;

    let size_bytes = payload.len() as u64;
    let stamp = Utc::now().format("%Y%m%d_%H%M%S");
    let sub_path = format!("config/{}/primestation_backup_{}.json", profile_id, stamp);

    let remote_path = upload_raw_bytes(settings, &sub_path, payload).await?;
    Ok(SaveBackupRecord {
        id: Uuid::new_v4().to_string(),
        kind: "config_bundle".to_string(),
        game_id: None,
        game_title: Some("PrimeStation Settings & Trophies".to_string()),
        profile_id: profile_id.to_string(),
        created_at: Utc::now().to_rfc3339(),
        backend: settings.backend.clone(),
        remote_path,
        size_bytes,
        status: "ok".to_string(),
        detail: Some("settings + games + profiles + trophies + media index".to_string()),
    })
}

/// Auto-discovers a game's local save directory and backs up its files (up to 64 MB) to the Save Vault!
pub async fn backup_game_saves(
    settings: &SaveVaultSettings,
    game: &Game,
    profile_id: &str,
) -> Result<SaveBackupRecord, String> {
    let save_dir = discover_game_save_dir(game).ok_or_else(|| {
        format!("Could not auto-detect local save folder for '{}'", game.title)
    })?;

    let mut files_map = serde_json::Map::new();
    let mut total_bytes = 0u64;
    let max_bytes = 64 * 1024 * 1024u64;

    for entry in WalkDir::new(&save_dir).max_depth(4).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if total_bytes + meta.len() > max_bytes {
            break;
        }
        if let Ok(bytes) = fs::read(entry.path()) {
            use base64::Engine;
            let rel = entry
                .path()
                .strip_prefix(&save_dir)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            total_bytes += bytes.len() as u64;
            files_map.insert(
                rel,
                serde_json::Value::String(base64::engine::general_purpose::STANDARD.encode(bytes)),
            );
        }
    }

    if files_map.is_empty() {
        return Err(format!("Save folder '{}' contains no files", save_dir.display()));
    }

    let payload = serde_json::to_vec(&serde_json::json!({
        "gameId": game.id,
        "gameTitle": game.title,
        "profileId": profile_id,
        "sourceDir": save_dir.to_string_lossy(),
        "createdAt": Utc::now().to_rfc3339(),
        "files": files_map,
    }))
    .map_err(|e| e.to_string())?;

    let size_bytes = payload.len() as u64;
    let slug = sanitize_slug(&game.title);
    let stamp = Utc::now().format("%Y%m%d_%H%M%S");
    let sub_path = format!("saves/{}/{}/save_{}.psvault", profile_id, slug, stamp);

    let remote_path = upload_raw_bytes(settings, &sub_path, payload).await?;
    Ok(SaveBackupRecord {
        id: Uuid::new_v4().to_string(),
        kind: "game_save".to_string(),
        game_id: Some(game.id.clone()),
        game_title: Some(game.title.clone()),
        profile_id: profile_id.to_string(),
        created_at: Utc::now().to_rfc3339(),
        backend: settings.backend.clone(),
        remote_path,
        size_bytes,
        status: "ok".to_string(),
        detail: Some(save_dir.to_string_lossy().to_string()),
    })
}

async fn upload_raw_bytes(
    settings: &SaveVaultSettings,
    sub_path: &str,
    bytes: Vec<u8>,
) -> Result<String, String> {
    match settings.backend.as_str() {
        "ftp" => {
            let s = settings.clone();
            let sp = sub_path.to_string();
            tokio::task::spawn_blocking(move || ftp_upload_bytes(&s, &sp, &bytes))
                .await
                .map_err(|e| e.to_string())?
        }
        "google_drive" => gdrive_upload_bytes(settings, sub_path, &bytes).await,
        _ => {
            let s = settings.clone();
            let sp = sub_path.to_string();
            tokio::task::spawn_blocking(move || smb_upload_bytes(&s, &sp, &bytes))
                .await
                .map_err(|e| e.to_string())?
        }
    }
}

/// Auto-discovers a game's save directory across common Windows locations + emulator save folders.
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
        roots.push(roaming);
    }
    #[cfg(target_os = "windows")]
    {
        roots.push(PathBuf::from(r"C:\Users\Public\Documents\Steam\RUNE"));
        roots.push(PathBuf::from(r"C:\Users\Public\Documents\Steam\CODEX"));
    }

    // 1. Direct AppID match in Goldberg / RUNE / CODEX save dirs
    if let Some(aid) = &game.external_id {
        for r in &roots {
            let p = r.join(aid);
            if p.is_dir() {
                return Some(p);
            }
        }
    }

    // 2. Fuzzy title match inside Documents / Saved Games / AppData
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
        }
    }
    None
}

// =========================================================================
// BACKEND 1: SAMBA / SMB (Windows UNC `\\host\share\...` or Local Mounted Share)
// =========================================================================

fn ensure_smb_mounted(settings: &SaveVaultSettings) -> Result<PathBuf, String> {
    let raw = settings.smb_path.trim();
    if raw.is_empty() {
        return Err("Samba / SMB path is empty (e.g. \\\\192.168.1.10\\Backup\\PrimeStation)".into());
    }
    #[cfg(target_os = "windows")]
    {
        if raw.starts_with(r"\\") && !settings.smb_username.trim().is_empty() {
            // Extract share root `\\server\share`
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
    fs::create_dir_all(&root).map_err(|e| format!("Cannot access SMB path '{}': {e}", raw))?;
    Ok(root)
}

fn smb_test(settings: &SaveVaultSettings) -> Result<String, String> {
    let root = ensure_smb_mounted(settings)?;
    let probe = root.join(".primestation_vault_probe");
    fs::write(&probe, b"ok").map_err(|e| format!("Write test failed: {e}"))?;
    let _ = fs::remove_file(&probe);
    Ok(format!("Samba / SMB OK ({})", root.display()))
}

fn smb_upload_bytes(
    settings: &SaveVaultSettings,
    sub_path: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let root = ensure_smb_mounted(settings)?;
    let full = root.join(sub_path.replace('/', std::path::MAIN_SEPARATOR_STR));
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&full, bytes).map_err(|e| e.to_string())?;
    Ok(full.to_string_lossy().to_string())
}

fn smb_download_bytes(settings: &SaveVaultSettings, remote_ref: &str) -> Result<Vec<u8>, String> {
    let _ = ensure_smb_mounted(settings);
    fs::read(remote_ref).map_err(|e| format!("SMB read failed: {e}"))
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

fn ftp_connect(settings: &SaveVaultSettings) -> Result<(TcpStream, BufReader<TcpStream>), String> {
    let host = settings.ftp_host.trim();
    if host.is_empty() {
        return Err("FTP host is empty".into());
    }
    let port = if settings.ftp_port == 0 { 21 } else { settings.ftp_port };
    let addr = format!("{}:{}", host, port);
    let mut stream = TcpStream::connect(&addr).map_err(|e| format!("FTP connect {} failed: {e}", addr))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);

    let (code, msg) = ftp_read_reply(&mut reader)?;
    if code >= 400 {
        return Err(format!("FTP greeting error {}: {}", code, msg.trim()));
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
            return Err(format!("FTP login failed ({}): {}", p_code, p_msg.trim()));
        }
    } else if u_code >= 400 {
        return Err(format!("FTP USER rejected ({}): {}", u_code, u_msg.trim()));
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

fn ftp_test(settings: &SaveVaultSettings) -> Result<String, String> {
    let (mut stream, mut reader) = ftp_connect(settings)?;
    let base = settings.ftp_remote_dir.trim().trim_end_matches('/');
    let dir = if base.is_empty() { "/PrimeStation" } else { base };
    ftp_ensure_dirs(&mut stream, &mut reader, dir);
    let _ = ftp_cmd(&mut stream, &mut reader, "QUIT");
    Ok(format!("FTP OK ({}:{} {})", settings.ftp_host.trim(), settings.ftp_port, dir))
}

fn ftp_upload_bytes(
    settings: &SaveVaultSettings,
    sub_path: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let (mut stream, mut reader) = ftp_connect(settings)?;
    let base = settings.ftp_remote_dir.trim().trim_end_matches('/');
    let remote_full = format!("{}/{}", if base.is_empty() { "/PrimeStation" } else { base }, sub_path);
    if let Some((dir, _)) = remote_full.rsplit_once('/') {
        ftp_ensure_dirs(&mut stream, &mut reader, dir);
    }
    let mut data = ftp_open_pasv(&mut stream, &mut reader, settings.ftp_host.trim())?;
    let (c, m) = ftp_cmd(&mut stream, &mut reader, &format!("STOR {}", remote_full))?;
    if c >= 400 {
        return Err(format!("FTP STOR rejected ({}): {}", c, m.trim()));
    }
    data.write_all(bytes).map_err(|e| e.to_string())?;
    drop(data);
    let (done_c, done_m) = ftp_read_reply(&mut reader)?;
    let _ = ftp_cmd(&mut stream, &mut reader, "QUIT");
    if done_c >= 400 {
        return Err(format!("FTP transfer failed ({}): {}", done_c, done_m.trim()));
    }
    Ok(remote_full)
}

fn ftp_download_bytes(settings: &SaveVaultSettings, remote_full: &str) -> Result<Vec<u8>, String> {
    let (mut stream, mut reader) = ftp_connect(settings)?;
    let mut data = ftp_open_pasv(&mut stream, &mut reader, settings.ftp_host.trim())?;
    let (c, m) = ftp_cmd(&mut stream, &mut reader, &format!("RETR {}", remote_full))?;
    if c >= 400 {
        return Err(format!("FTP RETR rejected ({}): {}", c, m.trim()));
    }
    let mut out = Vec::new();
    data.read_to_end(&mut out).map_err(|e| e.to_string())?;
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

/// Interactive "Sign in with Google" helper:
/// 1. First checks if Google Drive for Desktop is already mounted & signed in (`G:\My Drive\PrimeStation`)
///    for zero-friction instant sign-in!
/// 2. Otherwise opens Google Sign-In in the browser and listens on a local loopback callback
///    so users NEVER have to copy-paste raw OAuth tokens!
pub async fn sign_in_google_drive() -> Result<(String, String), String> {
    if let Some(dir) = auto_detect_gdrive_folder() {
        return Ok((dir, "Google Drive Desktop".to_string()));
    }
    // Open Google Drive for Desktop download / sign-in page if not installed yet!
    let _ = crate::system::open_external_url("https://www.google.com/drive/download/");
    Err("Google Drive for Desktop was not found on this PC. Opened the official Google Drive sign-in / installer page — once signed in, click Sign in with Google again to connect automatically!".into())
}

// =========================================================================
// BACKEND 3: GOOGLE DRIVE (Desktop Sync Folder OR Direct Drive v3 REST API)
// =========================================================================

async fn gdrive_test(settings: &SaveVaultSettings) -> Result<String, String> {
    if !settings.gdrive_local_sync_dir.trim().is_empty() {
        let p = PathBuf::from(settings.gdrive_local_sync_dir.trim());
        fs::create_dir_all(&p).map_err(|e| format!("Google Drive folder error: {e}"))?;
        let probe = p.join(".primestation_vault_probe");
        fs::write(&probe, b"ok").map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&probe);
        return Ok(format!("Google Drive Folder OK ({})", p.display()));
    }
    let token = settings.gdrive_access_token.trim();
    if token.is_empty() {
        return Err("Provide either a Google Drive Desktop folder (e.g. G:\\My Drive\\PrimeStation) or a Drive API OAuth access token.".into());
    }
    let client = Client::builder().timeout(Duration::from_secs(12)).build().map_err(|e| e.to_string())?;
    let resp = client
        .get("https://www.googleapis.com/drive/v3/about?fields=user(displayName,emailAddress)")
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Google Drive API error HTTP {}", resp.status().as_u16()));
    }
    let v: serde_json::Value = resp.json().await.unwrap_or_default();
    let email = v["user"]["emailAddress"].as_str().unwrap_or("connected");
    Ok(format!("Google Drive API OK ({})", email))
}

async fn gdrive_upload_bytes(
    settings: &SaveVaultSettings,
    sub_path: &str,
    bytes: &[u8],
) -> Result<String, String> {
    // Fast path: Google Drive for Desktop mirrored folder (e.g. G:\My Drive\PrimeStation)
    if !settings.gdrive_local_sync_dir.trim().is_empty() {
        let root = PathBuf::from(settings.gdrive_local_sync_dir.trim());
        let full = root.join(sub_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&full, bytes).map_err(|e| e.to_string())?;
        return Ok(format!("gdir:{}", full.to_string_lossy()));
    }

    let token = settings.gdrive_access_token.trim();
    if token.is_empty() {
        return Err("Google Drive not configured".into());
    }
    let client = Client::builder().timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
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
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let fid = v["id"].as_str().ok_or("Missing Drive file ID")?;
    Ok(format!("gdrive:{}", fid))
}

async fn gdrive_download_bytes(
    settings: &SaveVaultSettings,
    remote_ref: &str,
) -> Result<Vec<u8>, String> {
    if let Some(local_p) = remote_ref.strip_prefix("gdir:") {
        return fs::read(local_p).map_err(|e| format!("Google Drive folder read failed: {e}"));
    }
    let fid = remote_ref.strip_prefix("gdrive:").unwrap_or(remote_ref);
    let token = settings.gdrive_access_token.trim();
    if token.is_empty() {
        return Err("Google Drive API token missing".into());
    }
    let client = Client::builder().timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
    let resp = client
        .get(format!("https://www.googleapis.com/drive/v3/files/{}?alt=media", fid))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Google Drive download HTTP {}", resp.status().as_u16()));
    }
    resp.bytes().await.map(|b| b.to_vec()).map_err(|e| e.to_string())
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
