use crate::cache;
use crate::models::{CustomNewsFeed, Game, GameTrailerItem, NewsArticle, NewsPortalInfo};
use futures_util::future::join_all;
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn news_client() -> Client {
    cache::shared_http_client()
}

pub fn builtin_news_portals() -> Vec<NewsPortalInfo> {
    vec![
        // Hungarian Gaming & Esports Portals
        NewsPortalInfo {
            id: "esport1".into(),
            name: "Esport1".into(),
            language: "hu".into(),
            url: "https://esport1.hu/rss".into(),
            accent: "#f59e0b".into(),
        },
        NewsPortalInfo {
            id: "pcguru".into(),
            name: "PC Guru".into(),
            language: "hu".into(),
            url: "https://www.pcguru.hu/rss".into(),
            accent: "#ef4444".into(),
        },
        NewsPortalInfo {
            id: "gamestar".into(),
            name: "GameStar HU".into(),
            language: "hu".into(),
            url: "https://www.gamestar.hu/site/rss/rss.xml".into(),
            accent: "#f97316".into(),
        },
        NewsPortalInfo {
            id: "ign_hu".into(),
            name: "IGN Hungary".into(),
            language: "hu".into(),
            url: "https://hu.ign.com/feed.xml".into(),
            accent: "#dc2626".into(),
        },
        NewsPortalInfo {
            id: "gamekapocs".into(),
            name: "Gamekapocs".into(),
            language: "hu".into(),
            url: "https://www.gamekapocs.hu/rss".into(),
            accent: "#38bdf8".into(),
        },
        NewsPortalInfo {
            id: "gamepod".into(),
            name: "GAMEPOD.hu".into(),
            language: "hu".into(),
            url: "https://gamepod.hu/hirfolyam/hirek/rss.xml".into(),
            accent: "#10b981".into(),
        },
        // International Gaming & Hardware Portals
        NewsPortalInfo {
            id: "pcgamer".into(),
            name: "PC Gamer".into(),
            language: "en".into(),
            url: "https://www.pcgamer.com/rss/".into(),
            accent: "#dc2626".into(),
        },
        NewsPortalInfo {
            id: "ign".into(),
            name: "IGN".into(),
            language: "en".into(),
            url: "https://feeds.feedburner.com/ign/games-all".into(),
            accent: "#ef4444".into(),
        },
        NewsPortalInfo {
            id: "vgc".into(),
            name: "VGC".into(),
            language: "en".into(),
            url: "https://www.videogameschronicle.com/feed/".into(),
            accent: "#0ea5e9".into(),
        },
        NewsPortalInfo {
            id: "dsogaming".into(),
            name: "DSOGaming".into(),
            language: "en".into(),
            url: "https://www.dsogaming.com/feed/".into(),
            accent: "#8b5cf6".into(),
        },
        NewsPortalInfo {
            id: "eurogamer".into(),
            name: "Eurogamer".into(),
            language: "en".into(),
            url: "https://www.eurogamer.net/feed".into(),
            accent: "#2563eb".into(),
        },
        NewsPortalInfo {
            id: "gamespot".into(),
            name: "GameSpot".into(),
            language: "en".into(),
            url: "https://www.gamespot.com/feeds/game-news/".into(),
            accent: "#f59e0b".into(),
        },
    ]
}

fn attach_cached_news_images(thumb_dir: &Path, mut list: Vec<NewsArticle>) -> Vec<NewsArticle> {
    for art in &mut list {
        if let Some(ref url) = art.image_url {
            if let Some(local) = cache::find_cached_image(thumb_dir, url) {
                art.image_url = Some(local);
            }
        }
    }
    list
}

async fn eagerly_cache_thumbnails(thumb_dir: &Path, urls: &[String], max_count: usize) {
    let futs = urls
        .iter()
        .take(max_count)
        .filter(|u| u.starts_with("http"))
        .map(|url| {
            let dir = thumb_dir.to_path_buf();
            let u = url.clone();
            async move {
                let _ = tokio::time::timeout(
                    Duration::from_millis(2600),
                    cache::download_and_cache_image(&dir, &u, 800),
                )
                .await;
            }
        })
        .collect::<Vec<_>>();
    let _ = tokio::time::timeout(Duration::from_millis(3200), join_all(futs)).await;
}

fn spawn_news_thumb_cache(thumb_dir: PathBuf, urls: Vec<String>) {
    tauri::async_runtime::spawn(async move {
        for url in urls.into_iter().take(24) {
            if url.starts_with("http") {
                let _ = cache::download_and_cache_image(&thumb_dir, &url, 800).await;
            }
        }
    });
}

/// Fetches the first ~48KB of an article page to extract `<meta property="og:image">` or
/// `<meta name="twitter:image">` whenever an RSS feed (such as GAMEPOD.hu) omits thumbnails!
async fn fetch_article_og_image(client: &Client, article_url: &str) -> Option<String> {
    let resp = tokio::time::timeout(
        Duration::from_millis(2600),
        client.get(article_url).send(),
    )
    .await
    .ok()?
    .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let html = tokio::time::timeout(Duration::from_millis(1800), resp.text())
        .await
        .ok()?
        .ok()?;
    let head = if html.len() > 48_000 {
        let mut cut = 48_000;
        while cut > 0 && !html.is_char_boundary(cut) {
            cut -= 1;
        }
        &html[..cut]
    } else {
        &html
    };
    extract_og_image_from_html(head)
}

pub fn extract_og_image_from_html(html: &str) -> Option<String> {
    let lower = html.to_lowercase();
    let mut offset = 0usize;
    while let Some(rel) = lower[offset..].find("<meta") {
        let pos = offset + rel;
        let rest_orig = &html[pos..];
        let rest_low = &lower[pos..];
        let Some(gt) = rest_orig.find('>') else {
            break;
        };
        let tag_orig = &rest_orig[..gt + 1];
        let tag_low = &rest_low[..gt + 1];
        offset = pos + gt + 1;

        if tag_low.contains("og:image") || tag_low.contains("twitter:image") {
            if tag_low.contains("og:image:width")
                || tag_low.contains("og:image:height")
                || tag_low.contains("og:image:type")
                || tag_low.contains("og:image:alt")
            {
                continue;
            }
            if let Some(raw_url) = extract_attr_case_insensitive(tag_orig, "content") {
                if let Some(clean) = normalize_image_url(&raw_url) {
                    return Some(clean);
                }
            }
        }
    }
    None
}

pub async fn fetch_gaming_news(
    cache_dir: &Path,
    language: &str,
    selected_portals: &[String],
    custom_feeds: &[CustomNewsFeed],
) -> Vec<NewsArticle> {
    let news_cache_dir = cache_dir.join("news");
    let thumb_dir = news_cache_dir.join("thumbs");
    let key_src = format!(
        "{}|{}|{}",
        language,
        selected_portals.join(","),
        custom_feeds
            .iter()
            .map(|c| c.url.as_str())
            .collect::<Vec<_>>()
            .join(",")
    );
    // v2 key ensures legacy imageless cache entries auto-refresh cleanly!
    let cache_file = news_cache_dir.join(format!("feed_v2_{}.json", cache::url_hash(&key_src)));

    // 1. Fast hit from 25-minute local disk cache (also eagerly caches any missing local thumb files!)
    if let Some(cached) = cache::read_json_cache::<Vec<NewsArticle>>(&cache_file, 25 * 60) {
        if !cached.is_empty() {
            let missing_local: Vec<String> = cached
                .iter()
                .filter_map(|a| a.image_url.clone())
                .filter(|u| u.starts_with("http") && cache::find_cached_image(&thumb_dir, u).is_none())
                .collect();
            if !missing_local.is_empty() {
                eagerly_cache_thumbnails(&thumb_dir, &missing_local, 12).await;
                spawn_news_thumb_cache(thumb_dir.clone(), missing_local);
            }
            return attach_cached_news_images(&thumb_dir, cached);
        }
    }

    let client = news_client();
    let catalog = builtin_news_portals();

    let mut targets: Vec<(String, String)> = Vec::new();

    if selected_portals.is_empty() {
        for portal in &catalog {
            if portal.language == language {
                targets.push((portal.name.clone(), portal.url.clone()));
            }
        }
    } else {
        for pid in selected_portals {
            if let Some(p) = catalog.iter().find(|c| &c.id == pid) {
                targets.push((p.name.clone(), p.url.clone()));
            }
        }
    }

    for custom in custom_feeds {
        if !custom.url.trim().is_empty() {
            targets.push((custom.name.clone(), custom.url.clone()));
        }
    }

    let futures = targets
        .into_iter()
        .map(|(name, url)| {
            let c = client.clone();
            async move { fetch_single_rss(&c, &name, &url).await.unwrap_or_default() }
        })
        .collect::<Vec<_>>();

    let batches: Vec<Vec<NewsArticle>> = join_all(futures).await;

    let mut merged: Vec<NewsArticle> = Vec::new();
    let max_per_source = 6usize;
    for round in 0..max_per_source {
        for batch in &batches {
            if let Some(art) = batch.get(round) {
                merged.push(art.clone());
            }
        }
        if merged.len() >= 24 {
            break;
        }
    }

    merged.truncate(24);

    if merged.is_empty() {
        if let Some(stale) = cache::read_json_cache::<Vec<NewsArticle>>(&cache_file, u64::MAX) {
            return attach_cached_news_images(&thumb_dir, stale);
        }
        return Vec::new();
    }

    // 2. Enrich ANY article lacking an RSS image via parallel OpenGraph `og:image` scraping!
    // (Solves GAMEPOD.hu and text-only feeds so every single news card has a crisp 16:9 photo!)
    let og_indices: Vec<usize> = merged
        .iter()
        .enumerate()
        .filter(|(_, a)| a.image_url.is_none())
        .map(|(i, _)| i)
        .take(10)
        .collect();
    if !og_indices.is_empty() {
        let og_futs = og_indices.iter().map(|&idx| {
            let c = client.clone();
            let u = merged[idx].url.clone();
            async move { (idx, fetch_article_og_image(&c, &u).await) }
        });
        if let Ok(results) = tokio::time::timeout(Duration::from_millis(3200), join_all(og_futs)).await {
            for (idx, img) in results {
                if let Some(url) = img {
                    merged[idx].image_url = Some(url);
                }
            }
        }
    }

    // 3. Persist enriched articles & eagerly cache top 16 thumbnails to local disk BEFORE returning
    // so WebView2 renders 100% crisp local images with ZERO hotlink / Referer failures!
    cache::write_json_cache(&cache_file, &merged);
    let urls: Vec<String> = merged.iter().filter_map(|a| a.image_url.clone()).collect();
    eagerly_cache_thumbnails(&thumb_dir, &urls, 16).await;
    if urls.len() > 16 {
        spawn_news_thumb_cache(thumb_dir.clone(), urls[16..].to_vec());
    }
    attach_cached_news_images(&thumb_dir, merged)
}

// =========================================================================
// OFFICIAL NEW & UPCOMING GAME TRAILERS FEED (Steam IStoreQueryService + Top New Releases!)
// =========================================================================
const IGNORED_OLD_OR_NON_GAME_APPIDS: &[u32] = &[
    431960,  // Wallpaper Engine
    1675200, // Steam Deck hardware
    4165910, // Steam Machine hardware
    250820,  // SteamVR
    1493710, // Proton
    228980,  // Steamworks Common Redistributables
    730,     // Counter-Strike 2 (older evergreen)
    570,     // Dota 2 (older evergreen)
    578080,  // PUBG (older evergreen)
    230410,  // Warframe (older evergreen)
    1172470, // Apex Legends (older evergreen)
    271590,  // GTA V Legacy
];

pub async fn fetch_game_trailers(
    cache_dir: &Path,
    _library_games: &[Game],
    allow_nsfw: bool,
) -> Vec<GameTrailerItem> {
    let trailers_dir = cache_dir.join("trailers");
    let thumb_dir = trailers_dir.join("thumbs");
    // v2 prioritizes brand-new & upcoming AAA game releases first!
    let cache_file = trailers_dir.join(format!("feed_v2_{}.json", if allow_nsfw { "all" } else { "sfw" }));

    // 1. Check 2-hour local disk cache for new & upcoming trailers
    if let Some(mut cached) = cache::read_json_cache::<Vec<GameTrailerItem>>(&cache_file, 2 * 3600) {
        if !cached.is_empty() {
            for item in &mut cached {
                if let Some(local) = cache::find_cached_image(&thumb_dir, &item.thumbnail) {
                    item.thumbnail = local;
                }
            }
            return cached;
        }
    }

    let client = news_client();
    let mut candidate_appids: Vec<(u32, &'static str)> = Vec::new();
    let mut seen_ids: HashSet<u32> = HashSet::new();

    // Query Steam's official New & Trending + Most Wishlisted Upcoming AAA Games + Latest Monthly Top Releases!
    let url_upcoming = "https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json=%7B%22query%22%3A%7B%22count%22%3A14%2C%22sort%22%3A10%2C%22filters%22%3A%7B%22coming_soon_only%22%3Atrue%2C%22type_filters%22%3A%7B%22include_games%22%3Atrue%7D%7D%7D%2C%22context%22%3A%7B%22language%22%3A%22english%22%2C%22country_code%22%3A%22US%22%7D%2C%22data_request%22%3A%7B%22include_basic_info%22%3Atrue%7D%7D";
    let url_trending_new = "https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json=%7B%22query%22%3A%7B%22count%22%3A14%2C%22sort%22%3A12%2C%22filters%22%3A%7B%22released_only%22%3Atrue%2C%22type_filters%22%3A%7B%22include_games%22%3Atrue%7D%7D%7D%2C%22context%22%3A%7B%22language%22%3A%22english%22%2C%22country_code%22%3A%22US%22%7D%2C%22data_request%22%3A%7B%22include_basic_info%22%3Atrue%7D%7D";
    let url_top_releases = "https://api.steampowered.com/ISteamChartsService/GetTopReleasesPages/v1/";

    let (upcoming_res, trending_res, top_rel_res) = tokio::join!(
        tokio::time::timeout(Duration::from_secs(4), client.get(url_upcoming).send()),
        tokio::time::timeout(Duration::from_secs(4), client.get(url_trending_new).send()),
        tokio::time::timeout(Duration::from_secs(4), client.get(url_top_releases).send()),
    );

    let mut upcoming_ids: Vec<u32> = Vec::new();
    let mut new_rel_ids: Vec<u32> = Vec::new();

    if let Ok(Ok(resp)) = upcoming_res {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(items) = json.pointer("/response/store_items").and_then(|v| v.as_array()) {
                for it in items {
                    if let Some(id) = it.get("appid").and_then(|v| v.as_u64()) {
                        let id32 = id as u32;
                        if !IGNORED_OLD_OR_NON_GAME_APPIDS.contains(&id32) {
                            upcoming_ids.push(id32);
                        }
                    }
                }
            }
        }
    }

    if let Ok(Ok(resp)) = trending_res {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(items) = json.pointer("/response/store_items").and_then(|v| v.as_array()) {
                for it in items {
                    if let Some(id) = it.get("appid").and_then(|v| v.as_u64()) {
                        let id32 = id as u32;
                        if !IGNORED_OLD_OR_NON_GAME_APPIDS.contains(&id32) {
                            new_rel_ids.push(id32);
                        }
                    }
                }
            }
        }
    }

    if let Ok(Ok(resp)) = top_rel_res {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(pages) = json.pointer("/response/pages").and_then(|v| v.as_array()) {
                if let Some(first_page) = pages.first() {
                    if let Some(items) = first_page.get("item_ids").and_then(|v| v.as_array()) {
                        for it in items.iter().take(10) {
                            if let Some(id) = it.get("appid").and_then(|v| v.as_u64()) {
                                let id32 = id as u32;
                                if !IGNORED_OLD_OR_NON_GAME_APPIDS.contains(&id32) {
                                    new_rel_ids.push(id32);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Interleave Upcoming AAA & Brand-New Releases strictly FIRST!
    let max_len = upcoming_ids.len().max(new_rel_ids.len());
    for i in 0..max_len {
        if let Some(&id) = new_rel_ids.get(i) {
            if seen_ids.insert(id) {
                candidate_appids.push((id, "NewRelease"));
            }
        }
        if let Some(&id) = upcoming_ids.get(i) {
            if seen_ids.insert(id) {
                candidate_appids.push((id, "Upcoming"));
            }
        }
        if candidate_appids.len() >= 18 {
            break;
        }
    }

    // Fallback recent & upcoming AAA AppIDs if API was briefly rate-limited
    for (fallback_id, tag) in [
        (2769570u32, "Upcoming"),   // Fable
        (2590240, "Upcoming"),      // Metro 2039
        (4115450, "NewRelease"),    // Phantom Blade Zero
        (2246340, "NewRelease"),    // Monster Hunter Wilds
        (1771300, "NewRelease"),    // Kingdom Come: Deliverance II
        (3558670, "Upcoming"),      // Tomb Raider: Legacy of Atlantis
        (3357650, "Upcoming"),      // Pragmata
        (2694490, "NewRelease"),    // Path of Exile 2
    ] {
        if seen_ids.insert(fallback_id) {
            candidate_appids.push((fallback_id, tag));
        }
    }

    candidate_appids.truncate(16);

    // Fetch Steam appdetails concurrently (bounded timeout) & extract HLS/MP4 HD trailers
    let detail_futs = candidate_appids.into_iter().map(|(appid, source)| {
        let c = client.clone();
        async move { fetch_steam_trailer_for_app(&c, appid, source, allow_nsfw).await }
    });

    let fetched: Vec<GameTrailerItem> =
        match tokio::time::timeout(Duration::from_secs(7), join_all(detail_futs)).await {
            Ok(results) => results.into_iter().flatten().collect(),
            Err(_) => Vec::new(),
        };

    if fetched.is_empty() {
        if let Some(mut stale) = cache::read_json_cache::<Vec<GameTrailerItem>>(&cache_file, u64::MAX) {
            for item in &mut stale {
                if let Some(local) = cache::find_cached_image(&thumb_dir, &item.thumbnail) {
                    item.thumbnail = local;
                }
            }
            return stale;
        }
        return Vec::new();
    }

    let mut trimmed = fetched;
    trimmed.truncate(12);

    // Cache trailer feed & eagerly cache 16:9 thumbnails locally!
    cache::write_json_cache(&cache_file, &trimmed);
    let thumb_urls: Vec<String> = trimmed.iter().map(|t| t.thumbnail.clone()).collect();
    eagerly_cache_thumbnails(&thumb_dir, &thumb_urls, 12).await;

    for item in &mut trimmed {
        if let Some(local) = cache::find_cached_image(&thumb_dir, &item.thumbnail) {
            item.thumbnail = local;
        }
    }

    trimmed
}

async fn fetch_steam_trailer_for_app(
    client: &Client,
    appid: u32,
    source: &str,
    allow_nsfw: bool,
) -> Option<GameTrailerItem> {
    let url = format!(
        "https://store.steampowered.com/api/appdetails?appids={}&l=english",
        appid
    );
    let resp = tokio::time::timeout(Duration::from_millis(3200), client.get(&url).send())
        .await
        .ok()?
        .ok()?;
    let json: Value = resp.json().await.ok()?;
    let entry = json.get(appid.to_string())?;
    if entry.get("success").and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    let data = entry.get("data")?;
    let app_type = data.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if app_type != "game" {
        return None;
    }
    if !allow_nsfw {
        if let Some(ids) = data.pointer("/content_descriptors/ids").and_then(|v| v.as_array()) {
            let is_adult = ids.iter().any(|x| x.as_u64() == Some(3) || x.as_u64() == Some(4));
            if is_adult {
                return None;
            }
        }
    }

    let game_title = data.get("name").and_then(|v| v.as_str())?.trim().to_string();
    let header_fallback = data
        .get("header_image")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .replace("http://", "https://");
    let movies = data.get("movies").and_then(|v| v.as_array())?;

    for m in movies {
        let stream_url = m
            .get("hls_h264")
            .or_else(|| m.pointer("/mp4/max"))
            .or_else(|| m.pointer("/mp4/480"))
            .or_else(|| m.pointer("/webm/max"))
            .or_else(|| m.pointer("/webm/480"))
            .and_then(|v| v.as_str())
            .map(|u| u.replace("http://", "https://"));

        if let Some(stream) = stream_url {
            let trailer_title = m
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("Official Trailer")
                .trim()
                .to_string();
            let thumb = m
                .get("thumbnail")
                .and_then(|v| v.as_str())
                .filter(|u| u.starts_with("http"))
                .map(|u| u.replace("http://", "https://"))
                .unwrap_or(header_fallback);
            return Some(GameTrailerItem {
                id: format!("steam-trailer-{}", appid),
                game_title,
                trailer_title,
                stream_url: stream,
                thumbnail: thumb,
                source: source.to_string(),
                steam_app_id: Some(appid.to_string()),
                game_id: None,
            });
        }
    }
    None
}

async fn fetch_single_rss(
    client: &Client,
    source_name: &str,
    url: &str,
) -> Result<Vec<NewsArticle>, String> {
    let resp = tokio::time::timeout(Duration::from_secs(5), client.get(url).send())
        .await
        .map_err(|_| "RSS timeout".to_string())?
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let xml = resp.text().await.map_err(|e| e.to_string())?;
    let mut items = parse_rss_items(&xml, source_name);
    if items.is_empty() {
        items = parse_atom_entries(&xml, source_name);
    }
    Ok(items)
}

fn parse_rss_items(xml: &str, source_name: &str) -> Vec<NewsArticle> {
    let mut articles = Vec::new();
    let mut cursor = xml;
    let mut idx = 0usize;

    while let Some(start) = cursor.find("<item") {
        let after_start = &cursor[start..];
        let Some(end) = after_start.find("</item>") else {
            break;
        };
        let block = &after_start[..end];
        cursor = &after_start[end + 7..];

        let title = extract_tag_text(block, "title").unwrap_or_default();
        let link = extract_tag_text(block, "link").unwrap_or_default();
        if title.is_empty() || link.is_empty() {
            continue;
        }

        let raw_desc = extract_tag_text(block, "description").unwrap_or_default();
        let raw_content = extract_tag_text(block, "content:encoded").unwrap_or_default();
        let summary_src = if raw_desc.is_empty() { &raw_content } else { &raw_desc };
        let summary = clean_html_text(summary_src);
        let pub_date = extract_tag_text(block, "pubDate")
            .or_else(|| extract_tag_text(block, "dc:date"))
            .unwrap_or_default();
        let image_url = extract_image_url(block)
            .or_else(|| extract_img_src(&raw_content))
            .or_else(|| extract_img_src(&raw_desc))
            .or_else(|| extract_tag_text(block, "image").and_then(|u| normalize_image_url(&u)));

        idx += 1;
        articles.push(NewsArticle {
            id: format!("{}-{}", source_name.to_lowercase().replace([' ', '.'], "-"), idx),
            title: decode_entities(&title),
            summary: summary.chars().take(180).collect(),
            url: decode_entities(link.trim()),
            image_url,
            source: source_name.to_string(),
            published_at: format_pub_date(&pub_date),
        });

        if articles.len() >= 8 {
            break;
        }
    }

    articles
}

fn parse_atom_entries(xml: &str, source_name: &str) -> Vec<NewsArticle> {
    let mut articles = Vec::new();
    let mut cursor = xml;
    let mut idx = 0usize;

    while let Some(start) = cursor.find("<entry") {
        let after_start = &cursor[start..];
        let Some(end) = after_start.find("</entry>") else {
            break;
        };
        let block = &after_start[..end];
        cursor = &after_start[end + 8..];

        let title = extract_tag_text(block, "title").unwrap_or_default();
        let link = extract_atom_link(block).unwrap_or_default();
        if title.is_empty() || link.is_empty() {
            continue;
        }

        let raw_summary = extract_tag_text(block, "summary").unwrap_or_default();
        let raw_content = extract_tag_text(block, "content").unwrap_or_default();
        let summary_src = if raw_summary.is_empty() { &raw_content } else { &raw_summary };
        let summary = clean_html_text(summary_src);
        let pub_date = extract_tag_text(block, "updated")
            .or_else(|| extract_tag_text(block, "published"))
            .unwrap_or_default();
        let image_url = extract_image_url(block)
            .or_else(|| extract_img_src(&raw_content))
            .or_else(|| extract_img_src(&raw_summary));

        idx += 1;
        articles.push(NewsArticle {
            id: format!("{}-a{}", source_name.to_lowercase().replace([' ', '.'], "-"), idx),
            title: decode_entities(&title),
            summary: summary.chars().take(180).collect(),
            url: decode_entities(link.trim()),
            image_url,
            source: source_name.to_string(),
            published_at: format_pub_date(&pub_date),
        });

        if articles.len() >= 8 {
            break;
        }
    }

    articles
}

fn normalize_image_url(raw: &str) -> Option<String> {
    let clean = decode_entities(raw.trim());
    if clean.is_empty() || clean.starts_with("data:") {
        return None;
    }
    let full = if clean.starts_with("//") {
        format!("https:{}", clean)
    } else if clean.starts_with("http://") || clean.starts_with("https://") {
        clean
    } else {
        return None;
    };
    let lower = full.to_lowercase();
    if lower.contains("1x1.") || lower.contains("pixel.") || lower.contains("gravatar.com/avatar") {
        return None;
    }
    Some(full)
}

fn extract_atom_link(block: &str) -> Option<String> {
    let mut cursor = block;
    while let Some(pos) = cursor.find("<link") {
        let slice = &cursor[pos..];
        let end = slice.find('>').unwrap_or(slice.len().min(300));
        let tag = &slice[..end];
        cursor = &slice[end..];
        if let Some(href) = extract_attr_case_insensitive(tag, "href") {
            if href.starts_with("http") {
                return Some(href);
            }
        }
    }
    None
}

fn extract_tag_text(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let pos = block.find(&open)?;
    let rest = &block[pos + open.len()..];
    let gt = rest.find('>')?;
    let content_start = &rest[gt + 1..];
    let end = content_start.find(&close)?;
    let raw = content_start[..end].trim();
    let stripped = if let Some(inner) = raw.strip_prefix("<![CDATA[") {
        inner.strip_suffix("]]>").unwrap_or(inner)
    } else {
        raw
    };
    Some(stripped.trim().to_string())
}

fn extract_image_url(block: &str) -> Option<String> {
    for marker in ["<media:content", "<media:thumbnail", "<enclosure", "<itunes:image"] {
        let mut cursor = block;
        while let Some(pos) = cursor.find(marker) {
            let slice = &cursor[pos..];
            let end = slice.find('>').unwrap_or(slice.len().min(600));
            let tag_str = &slice[..end];
            cursor = &slice[end..];
            let lower_tag = tag_str.to_lowercase();
            // Skip audio/video enclosures so we don't mistake an MP3 podcast for a thumbnail
            if marker == "<enclosure"
                && (lower_tag.contains("audio/") || lower_tag.contains("video/"))
            {
                continue;
            }
            if let Some(url) = extract_attr_case_insensitive(tag_str, "url")
                .or_else(|| extract_attr_case_insensitive(tag_str, "href"))
                .and_then(|u| normalize_image_url(&u))
            {
                return Some(url);
            }
        }
    }
    None
}

fn extract_img_src(html: &str) -> Option<String> {
    let decoded = if html.contains("&lt;img") {
        decode_entities(html)
    } else {
        html.to_string()
    };
    let lower = decoded.to_lowercase();
    let mut offset = 0usize;
    while let Some(rel) = lower[offset..].find("<img") {
        let pos = offset + rel;
        let slice = &decoded[pos..];
        let end = slice.find('>').unwrap_or(slice.len().min(600));
        let tag_str = &slice[..end];
        offset = pos + end;
        for attr in ["data-src", "data-lazy-src", "data-original", "src"] {
            if let Some(url) = extract_attr_case_insensitive(tag_str, attr)
                .and_then(|u| normalize_image_url(&u))
            {
                return Some(url);
            }
        }
    }
    None
}

fn extract_attr_case_insensitive(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let attr_l = attr.to_lowercase();
    for quote in ['"', '\''] {
        let needle = format!("{}={}", attr_l, quote);
        if let Some(p) = lower.find(&needle) {
            let start = p + needle.len();
            let rest = &tag[start..];
            if let Some(e) = rest.find(quote) {
                return Some(rest[..e].to_string());
            }
        }
    }
    None
}

fn clean_html_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for c in input.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&ndash;", "–")
        .replace("&mdash;", "—")
        .replace("&rsquo;", "’")
        .replace("&lsquo;", "‘")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
}

fn format_pub_date(raw: &str) -> String {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.len() >= 5 {
        let time_short = parts[4].get(..5).unwrap_or(parts[4]);
        return format!("{} {} {}", parts[1], parts[2], time_short);
    }
    raw.chars().take(16).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_rss_and_og_images_cleanly() {
        let html = r#"<html><head>
            <meta property="og:image:width" content="1280" />
            <meta property="og:image" content="https://cdn.rios.hu/dl/cnt/2026-12/365277i1280x720.jpg" />
        </head></html>"#;
        assert_eq!(
            extract_og_image_from_html(html).as_deref(),
            Some("https://cdn.rios.hu/dl/cnt/2026-12/365277i1280x720.jpg")
        );

        let rss = r#"<rss><channel><item>
            <title>Test News</title>
            <link>https://example.com/a</link>
            <content:encoded><![CDATA[<p><img data-src="//cdn.example.com/hero.jpg?a=1&amp;b=2" /></p>]]></content:encoded>
        </item></channel></rss>"#;
        let parsed = parse_rss_items(rss, "Test");
        assert_eq!(parsed.len(), 1);
        assert_eq!(
            parsed[0].image_url.as_deref(),
            Some("https://cdn.example.com/hero.jpg?a=1&b=2")
        );
    }
}
