use crate::models::HowLongToBeatInfo;
use chrono::Utc;
use regex::Regex;
use reqwest::Client;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Fetches HowLongToBeat completion time estimates (Main Story, Main + Extra, Completionist)
/// using HLTB's live Next.js App Router endpoint (`/api/search/site` + `/init?t=...` `x-auth-token`)
/// with dynamic chunk route discovery as fallback.
pub async fn fetch_how_long_to_beat(title: &str) -> Option<HowLongToBeatInfo> {
    let clean = clean_hltb_query(title);
    if clean.len() < 2 {
        return None;
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .build()
        .ok()?;

    let terms: Vec<&str> = clean.split_whitespace().collect();
    let payload = serde_json::json!({
        "searchType": "games",
        "searchTerms": terms,
        "searchPage": 1,
        "size": 10,
        "searchOptions": {
            "games": {
                "userId": 0,
                "platform": "",
                "sortCategory": "popular",
                "rangeCategory": "main",
                "rangeTime": { "min": null, "max": null },
                "gameplay": { "perspective": "", "flow": "", "genre": "", "difficulty": "" },
                "rangeYear": { "min": "", "max": "" },
                "modifier": ""
            },
            "users": { "sortCategory": "postcount" },
            "lists": { "sortCategory": "follows" },
            "filter": "",
            "sort": 0,
            "randomizer": 0
        },
        "useCache": true
    });

    // Primary current HLTB endpoint + dynamically discovered chunk endpoint if HLTB rotates it
    let mut endpoints = vec!["https://howlongtobeat.com/api/search/site".to_string()];
    if let Some(dyn_ep) = discover_hltb_endpoint(&client).await {
        if !endpoints.contains(&dyn_ep) {
            endpoints.insert(0, dyn_ep);
        }
    }

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);

    for url in endpoints {
        // 1. Fetch HLTB security token from `<endpoint>/init?t=<ms>`
        let init_url = format!("{}/init?t={}", url.trim_end_matches('/'), now_ms);
        let token = match client
            .get(&init_url)
            .header("Referer", "https://howlongtobeat.com/")
            .header("Origin", "https://howlongtobeat.com")
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|v| v.get("token").and_then(|t| t.as_str()).map(|s| s.to_string())),
            _ => None,
        };

        let mut req = client
            .post(&url)
            .header("Referer", "https://howlongtobeat.com/")
            .header("Origin", "https://howlongtobeat.com")
            .header("Content-Type", "application/json")
            .json(&payload);

        if let Some(ref tok) = token {
            req = req.header("x-auth-token", tok);
        }

        let Ok(resp) = req.send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(json) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        if let Some(info) = pick_best_hltb_match(&clean, &json) {
            return Some(info);
        }
    }

    None
}

async fn discover_hltb_endpoint(client: &Client) -> Option<String> {
    let html = client
        .get("https://howlongtobeat.com/")
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;

    let re_chunk = Regex::new(r#"/_next/static/chunks/[^"']+\.js"#).ok()?;
    let re_api = Regex::new(r#"fetch\s*\(\s*["'](/api/search[a-zA-Z0-9_/-]*)["']"#).ok()?;

    for m in re_chunk.find_iter(&html).take(12) {
        let url = format!("https://howlongtobeat.com{}", m.as_str());
        let Ok(resp) = client.get(&url).send().await else {
            continue;
        };
        let Ok(js) = resp.text().await else {
            continue;
        };
        if let Some(caps) = re_api.captures(&js) {
            if let Some(ep) = caps.get(1) {
                let p = ep.as_str().trim_end_matches('/');
                if !p.ends_with("/init") {
                    return Some(format!("https://howlongtobeat.com{}", p));
                }
            }
        }
    }
    None
}

fn clean_hltb_query(raw: &str) -> String {
    raw.replace(['™', '®', '©', ':', '–', '—'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn pick_best_hltb_match(query: &str, json: &serde_json::Value) -> Option<HowLongToBeatInfo> {
    let arr = json.get("data")?.as_array()?;
    let q_low = query.to_lowercase();
    let q_tokens: Vec<&str> = q_low.split_whitespace().collect();

    let mut best_score = -1i32;
    let mut best_item: Option<&serde_json::Value> = None;

    for item in arr {
        let name = item.get("game_name").and_then(|v| v.as_str()).unwrap_or("");
        if name.is_empty() {
            continue;
        }
        let n_low = clean_hltb_query(name).to_lowercase();
        let mut score = 0i32;
        if n_low == q_low {
            score += 100;
        } else if n_low.contains(&q_low) || q_low.contains(&n_low) {
            score += 55;
        }
        for tok in &q_tokens {
            if tok.len() >= 2 && n_low.contains(tok) {
                score += 12;
            }
        }
        let comp_main = item.get("comp_main").and_then(|v| v.as_f64()).unwrap_or(0.0);
        if comp_main > 0.0 {
            score += 10;
        }
        if score > best_score {
            best_score = score;
            best_item = Some(item);
        }
    }

    let item = best_item?;
    if best_score < 20 {
        return None;
    }

    let secs_to_hours = |key: &str| -> Option<f32> {
        let secs = item.get(key).and_then(|v| v.as_f64())?;
        if secs <= 60.0 {
            None
        } else {
            Some(((secs / 3600.0) * 10.0).round() as f32 / 10.0)
        }
    };

    let main_hours = secs_to_hours("comp_main");
    let main_extra_hours = secs_to_hours("comp_plus");
    let completionist_hours = secs_to_hours("comp_100");
    if main_hours.is_none() && main_extra_hours.is_none() && completionist_hours.is_none() {
        return None;
    }

    let game_id = item.get("game_id").and_then(|v| v.as_u64());
    let matched_name = item
        .get("game_name")
        .and_then(|v| v.as_str())
        .unwrap_or(query)
        .to_string();

    Some(HowLongToBeatInfo {
        main_hours,
        main_extra_hours,
        completionist_hours,
        matched_name,
        source_url: game_id.map(|id| format!("https://howlongtobeat.com/game/{}", id)),
        fetched_at: Utc::now().to_rfc3339(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_best_hltb_result_and_converts_seconds_to_hours() {
        let sample = serde_json::json!({
            "data": [
                {
                    "game_id": 12345,
                    "game_name": "Dying Light: The Beast",
                    "comp_main": 72000,
                    "comp_plus": 126000,
                    "comp_100": 198000
                }
            ]
        });
        let parsed = pick_best_hltb_match("Dying Light The Beast", &sample).unwrap();
        assert_eq!(parsed.main_hours, Some(20.0));
        assert_eq!(parsed.main_extra_hours, Some(35.0));
        assert_eq!(parsed.completionist_hours, Some(55.0));
        assert_eq!(
            parsed.source_url.as_deref(),
            Some("https://howlongtobeat.com/game/12345")
        );
    }
}
