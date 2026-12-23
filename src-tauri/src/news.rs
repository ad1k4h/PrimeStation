use crate::cache;
use crate::models::{CustomNewsFeed, NewsArticle, NewsPortalInfo};
use futures_util::future::join_all;
use reqwest::Client;
use std::path::{Path, PathBuf};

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

fn spawn_news_thumb_cache(thumb_dir: PathBuf, urls: Vec<String>) {
    tauri::async_runtime::spawn(async move {
        for url in urls.into_iter().take(18) {
            let _ = cache::download_and_cache_image(&thumb_dir, &url, 800).await;
        }
    });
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
    let cache_file = news_cache_dir.join(format!("feed_{}.json", cache::url_hash(&key_src)));

    // 1. Instant hit from 25-minute local disk cache (0 network latency, instant Dashboard load!)
    if let Some(cached) = cache::read_json_cache::<Vec<NewsArticle>>(&cache_file, 25 * 60) {
        if !cached.is_empty() {
            let urls: Vec<String> = cached.iter().filter_map(|a| a.image_url.clone()).collect();
            spawn_news_thumb_cache(thumb_dir.clone(), urls);
            return attach_cached_news_images(&thumb_dir, cached);
        }
    }

    let client = news_client();
    let catalog = builtin_news_portals();

    let mut targets: Vec<(String, String)> = Vec::new();

    if selected_portals.is_empty() {
        // Smart defaults by active language (HU automatically includes Esport1, PC Guru, GameStar, IGN HU, Gamekapocs, GAMEPOD!)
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

    // Fetch all selected portals concurrently for blazing-fast load times
    let futures = targets
        .into_iter()
        .map(|(name, url)| {
            let c = client.clone();
            async move { fetch_single_rss(&c, &name, &url).await.unwrap_or_default() }
        })
        .collect::<Vec<_>>();

    let batches: Vec<Vec<NewsArticle>> = join_all(futures).await;

    // Round-robin interleave articles across portals so the feed always showcases a rich variety!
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
        // Offline / network failure fallback: ALWAYS return last cached news from disk!
        if let Some(stale) = cache::read_json_cache::<Vec<NewsArticle>>(&cache_file, u64::MAX) {
            return attach_cached_news_images(&thumb_dir, stale);
        }
        return Vec::new();
    }

    // Persist news feed to disk & cache all article thumbnails locally in background!
    cache::write_json_cache(&cache_file, &merged);
    let urls: Vec<String> = merged.iter().filter_map(|a| a.image_url.clone()).collect();
    spawn_news_thumb_cache(thumb_dir.clone(), urls);
    attach_cached_news_images(&thumb_dir, merged)
}

async fn fetch_single_rss(
    client: &Client,
    source_name: &str,
    url: &str,
) -> Result<Vec<NewsArticle>, String> {
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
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

        let raw_desc = extract_tag_text(block, "description")
            .or_else(|| extract_tag_text(block, "content:encoded"))
            .unwrap_or_default();
        let summary = clean_html_text(&raw_desc);
        let pub_date = extract_tag_text(block, "pubDate")
            .or_else(|| extract_tag_text(block, "dc:date"))
            .unwrap_or_default();
        let image_url = extract_image_url(block)
            .or_else(|| extract_img_src(&raw_desc))
            .or_else(|| extract_tag_text(block, "image").filter(|u| u.starts_with("http")));

        idx += 1;
        articles.push(NewsArticle {
            id: format!("{}-{}", source_name.to_lowercase().replace([' ', '.'], "-"), idx),
            title: decode_entities(&title),
            summary: summary.chars().take(180).collect(),
            url: link.trim().to_string(),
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

        let raw_desc = extract_tag_text(block, "summary")
            .or_else(|| extract_tag_text(block, "content"))
            .unwrap_or_default();
        let summary = clean_html_text(&raw_desc);
        let pub_date = extract_tag_text(block, "updated")
            .or_else(|| extract_tag_text(block, "published"))
            .unwrap_or_default();
        let image_url = extract_image_url(block).or_else(|| extract_img_src(&raw_desc));

        idx += 1;
        articles.push(NewsArticle {
            id: format!("{}-a{}", source_name.to_lowercase().replace([' ', '.'], "-"), idx),
            title: decode_entities(&title),
            summary: summary.chars().take(180).collect(),
            url: link.trim().to_string(),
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

fn extract_atom_link(block: &str) -> Option<String> {
    let mut cursor = block;
    while let Some(pos) = cursor.find("<link") {
        let slice = &cursor[pos..];
        let end = slice.find('>').unwrap_or(slice.len().min(300));
        let tag = &slice[..end];
        cursor = &slice[end..];
        if let Some(href) = extract_attr(tag, "href") {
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
    for marker in ["<media:content", "<media:thumbnail", "<enclosure"] {
        if let Some(pos) = block.find(marker) {
            let slice = &block[pos..];
            let end = slice.find('>').unwrap_or(slice.len().min(450));
            let tag_str = &slice[..end];
            if let Some(url) = extract_attr(tag_str, "url") {
                if url.starts_with("http") {
                    return Some(url);
                }
            }
        }
    }
    None
}

fn extract_img_src(html: &str) -> Option<String> {
    let pos = html.find("<img")?;
    let slice = &html[pos..];
    let end = slice.find('>').unwrap_or(slice.len().min(450));
    let tag_str = &slice[..end];
    extract_attr(tag_str, "src").filter(|u| u.starts_with("http"))
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{}={}", attr, quote);
        if let Some(p) = tag.find(&needle) {
            let rest = &tag[p + needle.len()..];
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
