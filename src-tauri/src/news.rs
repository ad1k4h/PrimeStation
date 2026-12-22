use crate::models::NewsArticle;
use reqwest::Client;
use std::time::Duration;

fn news_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("PrimeStation/1.0.0 (+https://github.com/ad1k4h/PrimeStation)")
        .build()
        .unwrap_or_else(|_| Client::new())
}

pub async fn fetch_gaming_news(language: &str) -> Vec<NewsArticle> {
    let client = news_client();

    let feeds: Vec<(&str, &str)> = if language == "hu" {
        vec![
            ("GameStar HU", "https://www.gamestar.hu/site/rss/rss.xml"),
            ("IGN Hungary", "https://hu.ign.com/feed.xml"),
            ("PC Gamer", "https://www.pcgamer.com/rss/"),
        ]
    } else {
        vec![
            ("IGN", "https://feeds.feedburner.com/ign/games-all"),
            ("PC Gamer", "https://www.pcgamer.com/rss/"),
            ("GameSpot", "https://www.gamespot.com/feeds/game-news/"),
        ]
    };

    let mut all: Vec<NewsArticle> = Vec::new();

    for (source_name, url) in feeds {
        if let Ok(items) = fetch_single_rss(&client, source_name, url).await {
            all.extend(items.into_iter().take(6));
        }
        if all.len() >= 12 {
            break;
        }
    }

    // Fallback to English PC Gamer / IGN if Hungarian feeds were unreachable
    if all.is_empty() && language == "hu" {
        for (source_name, url) in [
            ("IGN", "https://feeds.feedburner.com/ign/games-all"),
            ("PC Gamer", "https://www.pcgamer.com/rss/"),
        ] {
            if let Ok(items) = fetch_single_rss(&client, source_name, url).await {
                all.extend(items.into_iter().take(6));
            }
        }
    }

    all.truncate(12);
    all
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
    Ok(parse_rss_items(&xml, source_name))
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
        let pub_date = extract_tag_text(block, "pubDate").unwrap_or_default();
        let image_url = extract_image_url(block).or_else(|| extract_img_src(&raw_desc));

        idx += 1;
        articles.push(NewsArticle {
            id: format!("{}-{}", source_name.to_lowercase().replace(' ', "-"), idx),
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
            let end = slice.find('>').unwrap_or(slice.len().min(400));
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
    let end = slice.find('>').unwrap_or(slice.len().min(400));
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
    // Example: "Tue, 22 Dec 2026 19:30:00 +0000" -> "22 Dec 19:30"
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.len() >= 5 {
        let time_short = parts[4].get(..5).unwrap_or(parts[4]);
        return format!("{} {} {}", parts[1], parts[2], time_short);
    }
    raw.chars().take(16).collect()
}
