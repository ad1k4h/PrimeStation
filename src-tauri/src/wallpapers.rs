use crate::models::OnlineWallpaper;
use once_cell::sync::Lazy;
use reqwest::Client;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::Mutex as AsyncMutex;

struct RateGuard {
    last_request: Option<Instant>,
    backoff_until: Option<Instant>,
}

/// Global self-throttling rate guard: guarantees minimum 3s spacing between Wallhaven API requests
/// and automatic 90s cool-down on HTTP 429 so PrimeStation NEVER spams or triggers rate bans!
static WALLHAVEN_RATE: Lazy<AsyncMutex<RateGuard>> = Lazy::new(|| {
    AsyncMutex::new(RateGuard {
        last_request: None,
        backoff_until: None,
    })
});

/// Single serialized thumbnail worker gate so thumbnails download gently 1-by-1 in the background (450ms apart)
static THUMB_WORKER: Lazy<AsyncMutex<()>> = Lazy::new(|| AsyncMutex::new(()));

fn build_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("PrimeStation/1.0.0 (+https://github.com/ad1k4h/PrimeStation)")
        .build()
        .unwrap_or_else(|_| Client::new())
}

fn category_query(category: &str) -> (&'static str, &'static str, bool) {
    match category {
        "esports" => ("gaming setup neon esports rgb", "100", false),
        "cyberpunk" => ("cyberpunk neon city 4k", "110", false),
        "cute_pink" => ("pink pastel aesthetic cute", "110", false),
        "pastel_aesthetic" => ("pastel dreamy sky clouds aesthetic", "110", false),
        "sakura" => ("sakura cherry blossom anime pink", "110", false),
        "winter_christmas" => ("winter snow christmas night cozy", "100", false),
        "cars_supercars" => ("supercar sports car night neon 4k", "100", false),
        "space" => ("space nebula galaxy stars", "100", false),
        "nature" => ("landscape mountains aurora 4k", "100", false),
        "fantasy" => ("dark fantasy sci-fi landscape art", "110", false),
        "abstract" => ("abstract dark minimal gradient", "100", false),
        "mature_anime" => ("anime girl aesthetic art", "010", true),
        "mature_glamour" => ("portrait glamour aesthetic night", "001", true),
        "mature_fantasy" => ("fantasy woman dark art", "110", true),
        _ => ("video games fantasy sci-fi", "110", false),
    }
}

fn cache_json_path(artwork_dir: &Path, category: &str, purity: &str, page: u32) -> PathBuf {
    let dir = artwork_dir.join("wallpapers").join("catalog");
    let _ = fs::create_dir_all(&dir);
    let safe_cat: String = category
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    dir.join(format!("{}_{}_p{}.json", safe_cat, purity, page))
}

fn thumb_cache_path(artwork_dir: &Path, id: &str) -> PathBuf {
    let dir = artwork_dir.join("wallpapers").join("thumbs");
    let _ = fs::create_dir_all(&dir);
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    dir.join(format!("th_{}.jpg", safe_id))
}

fn read_cached_catalog(path: &Path, max_age_secs: u64) -> Option<Vec<OnlineWallpaper>> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let age = SystemTime::now().duration_since(modified).ok()?.as_secs();
    if age > max_age_secs {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    let list: Vec<OnlineWallpaper> = serde_json::from_str(&raw).ok()?;
    if list.is_empty() {
        return None;
    }
    Some(list)
}

fn attach_local_thumbs(artwork_dir: &Path, mut list: Vec<OnlineWallpaper>) -> Vec<OnlineWallpaper> {
    for wp in &mut list {
        let local = thumb_cache_path(artwork_dir, &wp.id);
        if local.exists() && fs::metadata(&local).map(|m| m.len() > 2_000).unwrap_or(false) {
            wp.thumb_url = local.to_string_lossy().to_string();
        }
    }
    list
}

/// Gently caches up to 6 wallpaper thumbnails 1-by-1 in the background (500ms spacing)
/// so Wallhaven CDN never sees burst traffic or throws HTTP 429!
fn spawn_gentle_thumb_prefetch(artwork_dir: PathBuf, items: Vec<(String, String)>) {
    tauri::async_runtime::spawn(async move {
        let _lock = THUMB_WORKER.lock().await;
        let client = build_client();
        for (id, url) in items.into_iter().take(6) {
            if !url.starts_with("http") {
                continue;
            }
            let target = thumb_cache_path(&artwork_dir, &id);
            if target.exists() && fs::metadata(&target).map(|m| m.len() > 2_000).unwrap_or(false) {
                continue;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
            match client.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(bytes) = resp.bytes().await {
                        if bytes.len() > 2_000 {
                            let tmp = target.with_extension("tmp");
                            if fs::write(&tmp, &bytes).is_ok() {
                                if fs::rename(&tmp, &target).is_err() {
                                    let _ = fs::write(&target, &bytes);
                                    let _ = fs::remove_file(&tmp);
                                }
                            }
                        }
                    }
                }
                Ok(resp) if resp.status().as_u16() == 429 => {
                    // Stop prefetching immediately on 429
                    break;
                }
                _ => {}
            }
        }
    });
}

/// Fetches live 4K / Full-HD dynamic wallpapers from Wallhaven.cc with strict self-throttling,
/// 12-hour persistent disk caching, 90s 429 back-off, and gentle background thumbnail caching.
pub async fn fetch_dynamic_wallpapers(
    artwork_dir: &Path,
    category: &str,
    page: u32,
    allow_nsfw: bool,
    wallhaven_api_key: &str,
) -> Result<Vec<OnlineWallpaper>, String> {
    let (query, cats, is_mature_cat) = category_query(category);
    let page_num = page.max(1);
    let api_key = wallhaven_api_key.trim();

    if is_mature_cat && !allow_nsfw {
        return Err("Enable 18+ / NSFW wallpapers in Appearance Settings first.".into());
    }

    let purity = if !allow_nsfw {
        "100"
    } else if is_mature_cat {
        if !api_key.is_empty() {
            "011"
        } else {
            "010"
        }
    } else if !api_key.is_empty() {
        "111"
    } else {
        "110"
    };

    let cache_file = cache_json_path(artwork_dir, category, purity, page_num);

    // 1. Instant hit from 12-hour local disk cache (0 network requests!)
    if let Some(cached) = read_cached_catalog(&cache_file, 12 * 3600) {
        let thumb_pairs: Vec<(String, String)> = cached
            .iter()
            .map(|w| (w.id.clone(), w.thumb_url.clone()))
            .collect();
        spawn_gentle_thumb_prefetch(artwork_dir.to_path_buf(), thumb_pairs);
        return Ok(attach_local_thumbs(artwork_dir, cached));
    }

    // 2. Enforce strict global self-throttling (3.0s minimum spacing + 90s 429 backoff!)
    {
        let mut guard = WALLHAVEN_RATE.lock().await;
        let now = Instant::now();
        if let Some(until) = guard.backoff_until {
            if now < until {
                // If we have ANY older cached page on disk, serve it gracefully instead of erroring!
                if let Some(stale) = read_cached_catalog(&cache_file, 30 * 86400) {
                    return Ok(attach_local_thumbs(artwork_dir, stale));
                }
                let secs = until.saturating_duration_since(now).as_secs().max(1);
                return Err(format!(
                    "Wallhaven cooldown active ({}s remaining) — gentle rate-limiting prevents 429 errors.",
                    secs
                ));
            }
            guard.backoff_until = None;
        }
        if let Some(prev) = guard.last_request {
            let min_gap = Duration::from_millis(3000);
            if now.duration_since(prev) < min_gap {
                let wait = min_gap - now.duration_since(prev);
                tokio::time::sleep(wait).await;
            }
        }
        guard.last_request = Some(Instant::now());
    }

    let mut url = format!(
        "https://wallhaven.cc/api/v1/search?q={}&categories={}&purity={}&atleast=1920x1080&ratios=16x9,16x10,21x9&sorting=toplist&topRange=1y&page={}",
        urlencoding_minimal(query),
        cats,
        purity,
        page_num
    );
    if allow_nsfw && !api_key.is_empty() {
        url.push_str("&apikey=");
        url.push_str(&urlencoding_minimal(api_key));
    }

    let client = build_client();
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Wallpaper service unreachable: {}", e))?;

    if resp.status().as_u16() == 429 {
        if let Ok(mut guard) = WALLHAVEN_RATE.try_lock() {
            guard.backoff_until = Some(Instant::now() + Duration::from_secs(90));
        }
        if let Some(stale) = read_cached_catalog(&cache_file, 30 * 86400) {
            return Ok(attach_local_thumbs(artwork_dir, stale));
        }
        return Err("Wallhaven rate limit (HTTP 429) — cooling down automatically for 90s.".into());
    }

    if !resp.status().is_success() {
        return Err(format!("Wallpaper API HTTP {}", resp.status()));
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid wallpaper response: {}", e))?;

    let items = json
        .get("data")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    for item in items.into_iter().take(6) {
        let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(full_url) = item.get("path").and_then(|v| v.as_str()) else {
            continue;
        };
        let thumb_url = item
            .get("thumbs")
            .and_then(|t| t.get("large").or_else(|| t.get("original")))
            .and_then(|v| v.as_str())
            .unwrap_or(full_url);
        let resolution = item
            .get("resolution")
            .and_then(|v| v.as_str())
            .unwrap_or("1920x1080");
        let accent = item
            .get("colors")
            .and_then(|c| c.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .unwrap_or("#0070d1");

        out.push(OnlineWallpaper {
            id: id.to_string(),
            thumb_url: thumb_url.to_string(),
            full_url: full_url.to_string(),
            resolution: resolution.to_string(),
            accent: accent.to_string(),
            category: category.to_string(),
        });
    }

    if !out.is_empty() {
        if let Ok(serialized) = serde_json::to_string_pretty(&out) {
            let _ = fs::write(&cache_file, serialized);
        }
        let thumb_pairs: Vec<(String, String)> = out
            .iter()
            .map(|w| (w.id.clone(), w.thumb_url.clone()))
            .collect();
        spawn_gentle_thumb_prefetch(artwork_dir.to_path_buf(), thumb_pairs);
    }

    Ok(attach_local_thumbs(artwork_dir, out))
}

pub async fn download_and_cache_wallpaper(
    artwork_dir: &Path,
    wallpaper_id: &str,
    full_url: &str,
) -> Result<String, String> {
    let wp_dir = artwork_dir.join("wallpapers");
    fs::create_dir_all(&wp_dir).map_err(|e| e.to_string())?;

    let safe_id: String = wallpaper_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    let ext = if full_url.to_lowercase().ends_with(".png") {
        "png"
    } else if full_url.to_lowercase().ends_with(".webp") {
        "webp"
    } else {
        "jpg"
    };
    let target = wp_dir.join(format!("wh_{}.{}", safe_id, ext));

    if target.exists() && fs::metadata(&target).map(|m| m.len() > 10_000).unwrap_or(false) {
        return Ok(target.to_string_lossy().to_string());
    }

    let client = build_client();
    let resp = client
        .get(full_url)
        .send()
        .await
        .map_err(|e| format!("Failed to download wallpaper: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Wallpaper download HTTP {}", resp.status()));
    }

    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() < 4_000 {
        return Err("Downloaded wallpaper file was empty or corrupted".into());
    }

    let tmp = target.with_extension("tmp");
    fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, &target).is_err() {
        fs::write(&target, &bytes).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&tmp);
    }

    Ok(target.to_string_lossy().to_string())
}

fn urlencoding_minimal(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
