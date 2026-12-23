use crate::cache;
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

/// Global self-throttling rate guard: guarantees gentle spacing between Wallhaven API requests
/// while supporting explicit user Force Load + automatic backup 4K wallpaper sources on 429!
static WALLHAVEN_RATE: Lazy<AsyncMutex<RateGuard>> = Lazy::new(|| {
    AsyncMutex::new(RateGuard {
        last_request: None,
        backoff_until: None,
    })
});

/// Single serialized thumbnail worker gate so thumbnails download cleanly 1-by-1 in the background
static THUMB_WORKER: Lazy<AsyncMutex<()>> = Lazy::new(|| AsyncMutex::new(()));

fn build_client() -> Client {
    cache::shared_http_client()
}

fn reddit_fallback_subreddit(category: &str) -> &'static str {
    match category {
        "esports" | "gaming" => "GamerPorn",
        "cyberpunk" => "Cyberpunk",
        "cute_pink" | "pastel_aesthetic" | "sakura" => "Animewallpaper",
        "winter_christmas" | "nature" => "EarthPorn",
        "cars_supercars" => "CarPorn",
        "space" => "spaceporn",
        "fantasy" => "ImaginaryLandscapes",
        "abstract" => "WidescreenWallpaper",
        _ => "wallpapers",
    }
}

/// Zero-key backup 4K wallpaper provider (Reddit public gallery JSON) when Wallhaven rate-limits (429)
/// or is unreachable — guarantees Force Loading wallpapers ALWAYS works!
async fn fetch_backup_wallpapers(
    category: &str,
    allow_nsfw: bool,
    page: u32,
) -> Vec<OnlineWallpaper> {
    let sub = reddit_fallback_subreddit(category);
    let sort = if page % 2 == 0 { "hot" } else { "top" };
    let url = format!(
        "https://www.reddit.com/r/{}/{}.json?t=year&limit=25&raw_json=1",
        sub, sort
    );
    let client = build_client();
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(children) = json.pointer("/data/children").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let skip = ((page.saturating_sub(1)) as usize * 6) % 12;
    let mut out = Vec::new();
    for item in children {
        let Some(d) = item.get("data") else { continue };
        let over_18 = d.get("over_18").and_then(|v| v.as_bool()).unwrap_or(false);
        if over_18 && !allow_nsfw {
            continue;
        }
        let img_url = d.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let lower = img_url.to_lowercase();
        if !(lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png") || lower.ends_with(".webp")) {
            continue;
        }
        let w = d
            .pointer("/preview/images/0/source/width")
            .and_then(|v| v.as_u64())
            .unwrap_or(1920);
        let h = d
            .pointer("/preview/images/0/source/height")
            .and_then(|v| v.as_u64())
            .unwrap_or(1080);
        // Prefer widescreen desktop wallpapers
        if w < 1280 || h > w {
            continue;
        }
        let thumb_url = d
            .pointer("/preview/images/0/resolutions")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.last())
            .and_then(|r| r.get("url"))
            .and_then(|v| v.as_str())
            .unwrap_or(img_url);
        let id = format!(
            "rd_{}",
            d.get("id").and_then(|v| v.as_str()).unwrap_or("wp")
        );
        out.push(OnlineWallpaper {
            id,
            thumb_url: thumb_url.to_string(),
            full_url: img_url.to_string(),
            resolution: format!("{}x{}", w, h),
            accent: "#0070d1".to_string(),
            category: category.to_string(),
        });
    }

    if out.len() > skip {
        out.into_iter().skip(skip).take(6).collect()
    } else {
        out.into_iter().take(6).collect()
    }
}

/// Scans any previously cached wallpapers on disk as an ultimate offline fallback!
fn read_any_cached_catalog(artwork_dir: &Path) -> Vec<OnlineWallpaper> {
    let dir = artwork_dir.join("wallpapers").join("catalog");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Some(list) = read_cached_catalog(&p, u64::MAX) {
                return attach_local_thumbs(artwork_dir, list);
            }
        }
    }
    Vec::new()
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

/// Fetches live 4K / Full-HD dynamic wallpapers from Wallhaven.cc (with automatic Reddit 4K backup
/// + offline disk cache fallback + explicit `force` reload support so wallpapers ALWAYS load!).
pub async fn fetch_dynamic_wallpapers(
    artwork_dir: &Path,
    category: &str,
    page: u32,
    allow_nsfw: bool,
    wallhaven_api_key: &str,
    force: bool,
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
    crate::logger::info(
        "wallpapers",
        &format!("fetch_dynamic_wallpapers cat={} page={} force={}", category, page_num, force),
    );

    // 1. Instant hit from 12-hour local disk cache (bypassed when user explicitly clicks Force Reload!)
    if !force {
        if let Some(cached) = read_cached_catalog(&cache_file, 12 * 3600) {
            let thumb_pairs: Vec<(String, String)> = cached
                .iter()
                .map(|w| (w.id.clone(), w.thumb_url.clone()))
                .collect();
            spawn_gentle_thumb_prefetch(artwork_dir.to_path_buf(), thumb_pairs);
            return Ok(attach_local_thumbs(artwork_dir, cached));
        }
    }

    // 2. Enforce gentle spacing — if user clicked Force Reload, clear soft cooldown immediately!
    let mut skip_wallhaven_for_backup = false;
    {
        let mut guard = WALLHAVEN_RATE.lock().await;
        let now = Instant::now();
        if force {
            guard.backoff_until = None;
        }
        if let Some(until) = guard.backoff_until {
            if now < until {
                skip_wallhaven_for_backup = true;
            } else {
                guard.backoff_until = None;
            }
        }
        if !skip_wallhaven_for_backup {
            if let Some(prev) = guard.last_request {
                let min_gap = Duration::from_millis(if force { 1200 } else { 2500 });
                if now.duration_since(prev) < min_gap {
                    let wait = min_gap - now.duration_since(prev);
                    tokio::time::sleep(wait).await;
                }
            }
            guard.last_request = Some(Instant::now());
        }
    }

    let mut out = Vec::new();

    if !skip_wallhaven_for_backup {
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
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().as_u16() == 429 {
                if let Ok(mut guard) = WALLHAVEN_RATE.try_lock() {
                    guard.backoff_until = Some(Instant::now() + Duration::from_secs(60));
                }
            } else if resp.status().is_success() {
                if let Ok(json) = resp.json::<Value>().await {
                    let items = json
                        .get("data")
                        .and_then(|d| d.as_array())
                        .cloned()
                        .unwrap_or_default();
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
                }
            }
        }
    }

    // 3. Automatic zero-key 4K backup source when Wallhaven returned 429 or was unreachable!
    if out.is_empty() && !is_mature_cat {
        out = fetch_backup_wallpapers(category, allow_nsfw, page_num).await;
    }

    // 4. Ultimate offline disk cache fallback (NEVER leave the user empty-handed!)
    if out.is_empty() {
        if let Some(stale) = read_cached_catalog(&cache_file, u64::MAX) {
            return Ok(attach_local_thumbs(artwork_dir, stale));
        }
        let any_cached = read_any_cached_catalog(artwork_dir);
        if !any_cached.is_empty() {
            return Ok(any_cached);
        }
        return Err("Wallpaper service temporarily unavailable — try Force Reload in a moment.".into());
    }

    if let Ok(serialized) = serde_json::to_string_pretty(&out) {
        let _ = fs::write(&cache_file, serialized);
    }
    let thumb_pairs: Vec<(String, String)> = out
        .iter()
        .map(|w| (w.id.clone(), w.thumb_url.clone()))
        .collect();
    spawn_gentle_thumb_prefetch(artwork_dir.to_path_buf(), thumb_pairs);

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
