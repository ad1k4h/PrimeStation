use once_cell::sync::Lazy;
use reqwest::Client;
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// Single globally shared pooled HTTP client with strict connect + total timeouts.
/// Prevents Windows ephemeral socket exhaustion & connection pool leaks across all modules!
static SHARED_HTTP: Lazy<Client> = Lazy::new(|| {
    Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(11))
        .pool_max_idle_per_host(4)
        .pool_idle_timeout(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) PrimeStation/1.1.0")
        .build()
        .unwrap_or_else(|_| Client::new())
});

pub fn shared_http_client() -> Client {
    SHARED_HTTP.clone()
}

/// Deterministic 64-bit FNV-1a hex hash for safe cross-platform cache filenames.
pub fn url_hash(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

/// Atomic file write: writes to `.tmp` then renames cleanly so crashes never corrupt cache files.
pub fn atomic_write_bytes(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = target.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, target).is_err() {
        fs::write(target, bytes).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

/// Reads a JSON object from disk if it exists and is younger than `max_age_secs` (or any age if `max_age_secs == u64::MAX`).
pub fn read_json_cache<T: DeserializeOwned>(path: &Path, max_age_secs: u64) -> Option<T> {
    let meta = fs::metadata(path).ok()?;
    if max_age_secs < u64::MAX {
        let modified = meta.modified().ok()?;
        let age = SystemTime::now().duration_since(modified).ok()?.as_secs();
        if age > max_age_secs {
            return None;
        }
    }
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Atomically persists a JSON object to disk cache.
pub fn write_json_cache<T: Serialize>(path: &Path, value: &T) {
    if let Ok(json) = serde_json::to_string(value) {
        let _ = atomic_write_bytes(path, json.as_bytes());
    }
}

fn infer_image_ext(url: &str, content_type: Option<&str>) -> &'static str {
    if let Some(ct) = content_type {
        let l = ct.to_lowercase();
        if l.contains("png") {
            return "png";
        }
        if l.contains("webp") {
            return "webp";
        }
        if l.contains("icon") || l.contains("ico") {
            return "ico";
        }
        if l.contains("svg") {
            return "svg";
        }
    }
    let clean = url.split('?').next().unwrap_or(url).to_lowercase();
    if clean.ends_with(".png") {
        "png"
    } else if clean.ends_with(".webp") {
        "webp"
    } else if clean.ends_with(".ico") {
        "ico"
    } else {
        "jpg"
    }
}

/// Checks if a remote URL is ALREADY cached on disk under `bucket_dir` (0 network requests!).
pub fn find_cached_image(bucket_dir: &Path, url: &str) -> Option<String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let h = url_hash(url);
    for ext in ["jpg", "png", "webp", "ico"] {
        let p = bucket_dir.join(format!("{}.{}", h, ext));
        if p.exists() && fs::metadata(&p).map(|m| m.len() > 128).unwrap_or(false) {
            return Some(p.to_string_lossy().to_string());
        }
    }
    None
}

/// Downloads & permanently caches any remote image/thumbnail/screenshot/favicon to disk.
/// Returns the local filesystem path (served instantly via Tauri `asset://` protocol!).
pub async fn download_and_cache_image(
    bucket_dir: &Path,
    url: &str,
    min_bytes: usize,
) -> Option<String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Some(url.to_string());
    }
    if let Some(hit) = find_cached_image(bucket_dir, url) {
        return Some(hit);
    }
    let _ = fs::create_dir_all(bucket_dir);

    let client = shared_http_client();
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let ct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    let ext = infer_image_ext(url, ct.as_deref());
    let bytes = resp.bytes().await.ok()?;
    if bytes.len() < min_bytes {
        return None;
    }
    let target = bucket_dir.join(format!("{}.{}", url_hash(url), ext));
    atomic_write_bytes(&target, &bytes).ok()?;
    Some(target.to_string_lossy().to_string())
}

/// Downloads and permanently caches a website favicon (e.g. `youtube.com`) with multi-source fallback.
pub async fn get_or_cache_favicon(base_cache_dir: &Path, raw_url: &str) -> Option<String> {
    let normalized = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
        raw_url.to_string()
    } else if raw_url.contains('.') {
        format!("https://{}", raw_url.trim())
    } else {
        return None;
    };
    let parsed = url::Url::parse(&normalized).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    let fav_dir = base_cache_dir.join("favicons");
    let _ = fs::create_dir_all(&fav_dir);

    let safe_host: String = host
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    for ext in ["png", "ico", "jpg", "webp"] {
        let p = fav_dir.join(format!("fav_{}.{}", safe_host, ext));
        if p.exists() && fs::metadata(&p).map(|m| m.len() > 100).unwrap_or(false) {
            return Some(p.to_string_lossy().to_string());
        }
    }

    let candidates = [
        format!("https://www.google.com/s2/favicons?domain={}&sz=128", host),
        format!("https://icons.duckduckgo.com/ip3/{}.ico", host),
        format!("https://{}/favicon.ico", host),
    ];

    let client = shared_http_client();
    for u in candidates {
        if let Ok(resp) = client.get(&u).send().await {
            if !resp.status().is_success() {
                continue;
            }
            let ct = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let ext = infer_image_ext(&u, ct.as_deref());
            if let Ok(bytes) = resp.bytes().await {
                if bytes.len() > 100 {
                    let target = fav_dir.join(format!("fav_{}.{}", safe_host, ext));
                    if atomic_write_bytes(&target, &bytes).is_ok() {
                        return Some(target.to_string_lossy().to_string());
                    }
                }
            }
        }
    }
    None
}

/// Runs a subprocess with a strict wall-clock timeout and kills it if it hangs!
/// Guarantees PowerShell / netsh / nvidia-smi can NEVER permanently wedge any background thread.
pub fn run_command_with_timeout(mut cmd: Command, timeout: Duration) -> Option<String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let stdout_handle = child.stdout.take();
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        if let Some(mut s) = stdout_handle {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let bytes = reader.join().unwrap_or_default();
                if status.success() {
                    return Some(String::from_utf8_lossy(&bytes).to_string());
                }
                return None;
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(_) => {
                let _ = child.kill();
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_and_hash_cache_roundtrip() {
        let dir = std::env::temp_dir().join(format!("primestation_cache_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let p = dir.join("sample.json");
        let data = vec!["Pragmata".to_string(), "Dying Light: The Beast".to_string()];
        write_json_cache(&p, &data);
        let loaded: Vec<String> = read_json_cache(&p, 3600).expect("should hit cache");
        assert_eq!(loaded, data);
        assert_eq!(url_hash("https://example.com").len(), 16);
        let _ = fs::remove_dir_all(&dir);
    }
}
