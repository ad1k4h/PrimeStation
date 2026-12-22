use crate::models::OnlineWallpaper;
use reqwest::Client;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::Duration;

fn build_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("PrimeStation/1.0.0 (+https://github.com/ad1k4h/PrimeStation)")
        .build()
        .unwrap_or_else(|_| Client::new())
}

fn category_query(category: &str) -> (&'static str, &'static str) {
    // Returns (search query, Wallhaven categories bitmask: General/Anime/People -> 100, 110, 010)
    match category {
        "cyberpunk" => ("cyberpunk neon city 4k", "110"),
        "cute_pink" => ("pink pastel aesthetic cute", "110"),
        "sakura" => ("sakura cherry blossom anime pink", "110"),
        "winter_christmas" => ("winter snow christmas night cozy", "100"),
        "space" => ("space nebula galaxy stars", "100"),
        "nature" => ("landscape mountains aurora 4k", "100"),
        "abstract" => ("abstract dark minimal gradient", "100"),
        _ => ("video games fantasy sci-fi", "110"),
    }
}

/// Fetches live 4K / Full-HD SFW dynamic wallpapers from Wallhaven.cc (no API key required).
pub async fn fetch_dynamic_wallpapers(
    category: &str,
    page: u32,
) -> Result<Vec<OnlineWallpaper>, String> {
    let client = build_client();
    let (query, cats) = category_query(category);
    let page_num = page.max(1);

    let url = format!(
        "https://wallhaven.cc/api/v1/search?q={}&categories={}&purity=100&atleast=1920x1080&ratios=16x9,16x10,21x9&sorting=toplist&topRange=1y&page={}",
        urlencoding_minimal(query),
        cats,
        page_num
    );

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Wallpaper service unreachable: {}", e))?;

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
    for item in items {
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

    Ok(out)
}

/// Downloads a chosen online 4K wallpaper into PrimeStation's local cache directory so it renders
/// instantaneously at native speed and continues working completely offline.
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
