use crate::models::{Game, GameSource};
use reqwest::Client;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn http_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("PrimeStation/1.0.0 (Windows NT 10.0; Win64; x64)")
        .build()
        .unwrap_or_else(|_| Client::new())
}

/// Multi-source automatic artwork & metadata aggregator:
/// 1. Steam Store API (zero-key: HD cover, hero, transparent logo, EN + HU descriptions)
/// 2. Epic Games Store GraphQL Catalog (zero-key: Epic exclusives, tall cover, wide hero, logo)
/// 3. GOG Catalog API (zero-key: DRM-free & retro PC classics)
/// 4. SteamGridDB API (optional free key: community 4K grids, heroes, logos)
/// 5. RAWG.io API (optional free key: 850k+ console/retro/PC database)
/// 6. Wikipedia REST API (zero-key fallback for retro & unreleased titles)
pub async fn enrich_game_metadata(
    game: &mut Game,
    artwork_dir: &Path,
    steamgriddb_key: &str,
    rawg_key: &str,
) -> Result<bool, String> {
    let client = http_client();
    let game_cache = artwork_dir.join(&game.id);
    let _ = fs::create_dir_all(&game_cache);

    let mut matched = false;

    // 1. Steam Store API (direct AppID if Steam, or fuzzy title match for any game)
    let mut steam_appid: Option<String> = if game.source == GameSource::Steam {
        game.external_id.clone()
    } else {
        None
    };

    if steam_appid.is_none() {
        steam_appid = search_steam_appid(&client, &game.title).await;
    }

    if let Some(appid) = &steam_appid {
        if let Ok(ok) = enrich_from_steam(&client, game, appid, &game_cache).await {
            matched = matched || ok;
        }
    }

    // 2. Epic Games Store GraphQL Catalog (zero-key — fills missing cover/hero/logo/desc or Epic exclusives!)
    if game.cover_path.is_none()
        || game.hero_path.is_none()
        || game.logo_path.is_none()
        || game.description_en.is_empty()
    {
        if let Ok(ok) = enrich_from_epic_store(&client, game, &game_cache).await {
            matched = matched || ok;
        }
    }

    // 3. GOG Store Catalog API (zero-key — great for classic/retro/DRM-free games!)
    if game.cover_path.is_none() || game.hero_path.is_none() || game.developer.is_empty() {
        if let Ok(ok) = enrich_from_gog_catalog(&client, game, &game_cache).await {
            matched = matched || ok;
        }
    }

    // 4. Optional SteamGridDB 4K artwork boost
    if !steamgriddb_key.trim().is_empty()
        && (game.hero_path.is_none() || game.cover_path.is_none() || game.logo_path.is_none())
    {
        let _ = enrich_from_steamgriddb(&client, game, steamgriddb_key, &game_cache).await;
    }

    // 5. Optional RAWG.io massive game database (850k+ titles)
    if !rawg_key.trim().is_empty()
        && (game.hero_path.is_none() || game.cover_path.is_none() || game.description_en.is_empty())
    {
        if let Ok(ok) = enrich_from_rawg(&client, game, rawg_key, &game_cache).await {
            matched = matched || ok;
        }
    }

    // 6. Zero-key Wikipedia fallback if still missing description or cover art
    if game.description_en.is_empty() || game.cover_path.is_none() {
        let _ = enrich_from_wikipedia(&client, game, &game_cache).await;
    }

    // 7. Extract dominant vibrant PS5 accent color from cached hero or cover image
    refresh_accent_from_cached(game);

    game.metadata_fetched = true;
    Ok(matched)
}

pub fn refresh_accent_from_cached(game: &mut Game) {
    let color_source = game
        .hero_path
        .as_deref()
        .or(game.cover_path.as_deref())
        .map(PathBuf::from);
    if let Some(img_path) = color_source {
        if img_path.exists() {
            if let Some(hex) = extract_accent_color(&img_path) {
                game.accent_color = hex;
            }
        }
    }
}

pub fn set_custom_artwork(
    game: &mut Game,
    artwork_dir: &Path,
    slot: &str,
    source_file: &Path,
) -> Result<String, String> {
    if !source_file.exists() {
        return Err("Selected image file does not exist".into());
    }
    let game_cache = artwork_dir.join(&game.id);
    let _ = fs::create_dir_all(&game_cache);
    let ext = source_file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let filename = match slot {
        "hero" => format!("custom_hero.{}", ext),
        "logo" => format!("custom_logo.{}", ext),
        _ => format!("custom_cover.{}", ext),
    };
    let dest = game_cache.join(filename);
    fs::copy(source_file, &dest).map_err(|e| e.to_string())?;
    let dest_str = dest.to_string_lossy().to_string();

    match slot {
        "hero" => game.hero_path = Some(dest_str.clone()),
        "logo" => game.logo_path = Some(dest_str.clone()),
        _ => game.cover_path = Some(dest_str.clone()),
    }
    refresh_accent_from_cached(game);
    Ok(dest_str)
}

// =========================================================================
// SOURCE 1: STEAM STORE API
// =========================================================================
async fn search_steam_appid(client: &Client, title: &str) -> Option<String> {
    let encoded = url::form_urlencoded::byte_serialize(title.as_bytes()).collect::<String>();
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
        encoded
    );

    let resp = client.get(&url).send().await.ok()?;
    let json: Value = resp.json().await.ok()?;
    let items = json.get("items")?.as_array()?;
    if items.is_empty() {
        return None;
    }

    let query_lower = title.to_lowercase();
    let mut best_id: Option<String> = None;
    let mut best_score: i32 = -1;

    for item in items.iter().take(8) {
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let id = item.get("id").and_then(|v| v.as_u64())?;
        let name_lower = name.to_lowercase();

        let mut score = 0;
        if name_lower == query_lower {
            score += 100;
        } else if name_lower.starts_with(&query_lower) || query_lower.starts_with(&name_lower) {
            score += 65;
        } else if name_lower.contains(&query_lower) {
            score += 40;
        } else {
            let q_words: Vec<&str> = query_lower.split_whitespace().collect();
            let hits = q_words
                .iter()
                .filter(|w| w.len() > 2 && name_lower.contains(**w))
                .count() as i32;
            score += hits * 15;
        }

        if name_lower.contains("soundtrack")
            || name_lower.contains("artbook")
            || name_lower.contains("demo")
        {
            score -= 35;
        }

        if score > best_score {
            best_score = score;
            best_id = Some(id.to_string());
        }
    }

    if best_score >= 25 {
        best_id
    } else {
        None
    }
}

async fn enrich_from_steam(
    client: &Client,
    game: &mut Game,
    appid: &str,
    cache_dir: &Path,
) -> Result<bool, String> {
    let url_en = format!(
        "https://store.steampowered.com/api/appdetails?appids={}&l=english",
        appid
    );
    let url_hu = format!(
        "https://store.steampowered.com/api/appdetails?appids={}&l=hungarian",
        appid
    );

    let (res_en, res_hu) = tokio::join!(client.get(&url_en).send(), client.get(&url_hu).send());

    if let Ok(resp) = res_en {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(entry) = json.get(appid) {
                if entry.get("success").and_then(|v| v.as_bool()) == Some(true) {
                    if let Some(data) = entry.get("data") {
                        if let Some(official_name) = data.get("name").and_then(|v| v.as_str()) {
                            if game.source == GameSource::Standalone
                                && official_name.len() <= game.title.len() + 28
                            {
                                game.title = official_name.to_string();
                                game.sort_title = official_name.to_lowercase();
                            }
                        }

                        if let Some(short) = data.get("short_description").and_then(|v| v.as_str())
                        {
                            game.short_description_en = strip_html(short);
                        }
                        if let Some(about) = data
                            .get("about_the_game")
                            .or_else(|| data.get("detailed_description"))
                            .and_then(|v| v.as_str())
                        {
                            game.description_en = strip_html(about);
                        }
                        if game.description_en.is_empty() {
                            game.description_en = game.short_description_en.clone();
                        }

                        if let Some(devs) = data.get("developers").and_then(|v| v.as_array()) {
                            game.developer = devs
                                .iter()
                                .filter_map(|v| v.as_str())
                                .collect::<Vec<_>>()
                                .join(", ");
                        }
                        if let Some(pubs) = data.get("publishers").and_then(|v| v.as_array()) {
                            game.publisher = pubs
                                .iter()
                                .filter_map(|v| v.as_str())
                                .collect::<Vec<_>>()
                                .join(", ");
                        }
                        if let Some(rel) = data
                            .get("release_date")
                            .and_then(|r| r.get("date"))
                            .and_then(|d| d.as_str())
                        {
                            game.release_date = rel.to_string();
                        }
                        if let Some(genres) = data.get("genres").and_then(|v| v.as_array()) {
                            game.genres = genres
                                .iter()
                                .filter_map(|g| g.get("description").and_then(|d| d.as_str()))
                                .map(|s| s.to_string())
                                .collect();
                        }
                        if let Some(score) = data
                            .get("metacritic")
                            .and_then(|m| m.get("score"))
                            .and_then(|s| s.as_u64())
                        {
                            game.metacritic = Some(score as u32);
                        }
                        if let Some(shots) = data.get("screenshots").and_then(|v| v.as_array()) {
                            game.screenshots = shots
                                .iter()
                                .take(6)
                                .filter_map(|s| s.get("path_full").and_then(|u| u.as_str()))
                                .map(|u| u.to_string())
                                .collect();
                        }
                    }
                }
            }
        }
    }

    if let Ok(resp) = res_hu {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(data) = json.get(appid).and_then(|e| e.get("data")) {
                if let Some(short) = data.get("short_description").and_then(|v| v.as_str()) {
                    game.short_description_hu = strip_html(short);
                }
                if let Some(about) = data
                    .get("about_the_game")
                    .or_else(|| data.get("detailed_description"))
                    .and_then(|v| v.as_str())
                {
                    game.description_hu = strip_html(about);
                }
            }
        }
    }

    let cover_candidates = [
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900_2x.jpg", appid),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900.jpg", appid),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/header.jpg", appid),
    ];
    let hero_candidates = [
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_hero.jpg", appid),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/page_bg_raw.jpg", appid),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_capsule.jpg", appid),
    ];
    let logo_candidates = [format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/logo.png",
        appid
    )];

    if game.cover_path.is_none() {
        if let Some(saved) =
            download_first_valid(client, &cover_candidates, &cache_dir.join("cover.jpg")).await
        {
            game.cover_path = Some(saved);
        }
    }

    if game.hero_path.is_none() {
        if let Some(saved) =
            download_first_valid(client, &hero_candidates, &cache_dir.join("hero.jpg")).await
        {
            game.hero_path = Some(saved);
        } else if let Some(first_shot) = game.screenshots.first() {
            if let Some(saved) = download_first_valid(
                client,
                &[first_shot.clone()],
                &cache_dir.join("hero.jpg"),
            )
            .await
            {
                game.hero_path = Some(saved);
            }
        }
    }

    if game.logo_path.is_none() {
        if let Some(saved) =
            download_first_valid(client, &logo_candidates, &cache_dir.join("logo.png")).await
        {
            game.logo_path = Some(saved);
        }
    }

    Ok(game.cover_path.is_some() || game.hero_path.is_some() || !game.description_en.is_empty())
}

// =========================================================================
// SOURCE 2: EPIC GAMES STORE GRAPHQL CATALOG (ZERO KEY!)
// =========================================================================
async fn enrich_from_epic_store(
    client: &Client,
    game: &mut Game,
    cache_dir: &Path,
) -> Result<bool, String> {
    let query = r#"query searchStoreQuery($keywords: String!, $count: Int) {
      Catalog {
        searchStore(keywords: $keywords, count: $count, category: "games/edition/base|games/edition") {
          elements {
            title
            description
            developerDisplayName
            publisherDisplayName
            effectiveDate
            keyImages { type url }
          }
        }
      }
    }"#;

    let body = json!({
        "query": query,
        "variables": {
            "keywords": game.title,
            "count": 5
        }
    });

    let resp = client
        .post("https://store.epicgames.com/graphql")
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        return Ok(false);
    }

    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(elements) = json
        .pointer("/data/Catalog/searchStore/elements")
        .and_then(|v| v.as_array())
    else {
        return Ok(false);
    };

    let q_lower = game.title.to_lowercase();
    let best = elements
        .iter()
        .find(|el| {
            let t = el
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            t == q_lower || t.contains(&q_lower) || q_lower.contains(&t)
        })
        .or_else(|| elements.first());

    let Some(el) = best else {
        return Ok(false);
    };

    if game.description_en.is_empty() {
        if let Some(desc) = el.get("description").and_then(|v| v.as_str()) {
            game.description_en = desc.to_string();
            game.short_description_en = desc.chars().take(210).collect();
        }
    }
    if game.developer.is_empty() {
        if let Some(dev) = el.get("developerDisplayName").and_then(|v| v.as_str()) {
            game.developer = dev.to_string();
        }
    }
    if game.publisher.is_empty() {
        if let Some(pub_name) = el.get("publisherDisplayName").and_then(|v| v.as_str()) {
            game.publisher = pub_name.to_string();
        }
    }
    if game.release_date.is_empty() {
        if let Some(rel) = el.get("effectiveDate").and_then(|v| v.as_str()) {
            game.release_date = rel.chars().take(10).collect();
        }
    }

    let mut found_art = false;
    if let Some(images) = el.get("keyImages").and_then(|v| v.as_array()) {
        let find_img = |types: &[&str]| -> Option<String> {
            for t in types {
                if let Some(u) = images.iter().find_map(|img| {
                    let kind = img.get("type").and_then(|v| v.as_str())?;
                    if kind.eq_ignore_ascii_case(t) {
                        img.get("url").and_then(|v| v.as_str()).map(|s| s.to_string())
                    } else {
                        None
                    }
                }) {
                    return Some(u);
                }
            }
            None
        };

        if game.cover_path.is_none() {
            if let Some(url) = find_img(&["OfferImageTall", "DieselGameBoxTall", "Thumbnail"]) {
                if let Some(saved) =
                    download_first_valid(client, &[url], &cache_dir.join("cover_epic.jpg")).await
                {
                    game.cover_path = Some(saved);
                    found_art = true;
                }
            }
        }
        if game.hero_path.is_none() {
            if let Some(url) = find_img(&[
                "DieselStoreFrontWide",
                "OfferImageWide",
                "DieselGameBox",
                "FeaturedMedia",
            ]) {
                if let Some(saved) =
                    download_first_valid(client, &[url], &cache_dir.join("hero_epic.jpg")).await
                {
                    game.hero_path = Some(saved);
                    found_art = true;
                }
            }
        }
        if game.logo_path.is_none() {
            if let Some(url) = find_img(&["DieselGameBoxLogo", "ProductLogo"]) {
                if let Some(saved) =
                    download_first_valid(client, &[url], &cache_dir.join("logo_epic.png")).await
                {
                    game.logo_path = Some(saved);
                    found_art = true;
                }
            }
        }
    }

    Ok(found_art)
}

// =========================================================================
// SOURCE 3: GOG CATALOG API (ZERO KEY!)
// =========================================================================
async fn enrich_from_gog_catalog(
    client: &Client,
    game: &mut Game,
    cache_dir: &Path,
) -> Result<bool, String> {
    let encoded = url::form_urlencoded::byte_serialize(game.title.as_bytes()).collect::<String>();
    let url = format!(
        "https://catalog.gog.com/v1/catalog?limit=5&query=like%3A{}",
        encoded
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(first) = json
        .get("products")
        .and_then(|p| p.as_array())
        .and_then(|a| a.first())
    else {
        return Ok(false);
    };

    if game.cover_path.is_none() {
        if let Some(cover) = first.get("coverVertical").and_then(|v| v.as_str()) {
            if let Some(saved) =
                download_first_valid(client, &[cover.to_string()], &cache_dir.join("cover_gog.jpg"))
                    .await
            {
                game.cover_path = Some(saved);
            }
        }
    }
    if game.hero_path.is_none() {
        if let Some(hero) = first.get("coverHorizontal").and_then(|v| v.as_str()) {
            if let Some(saved) =
                download_first_valid(client, &[hero.to_string()], &cache_dir.join("hero_gog.jpg"))
                    .await
            {
                game.hero_path = Some(saved);
            }
        }
    }
    if game.screenshots.is_empty() {
        if let Some(shots) = first.get("screenshots").and_then(|v| v.as_array()) {
            game.screenshots = shots
                .iter()
                .take(6)
                .filter_map(|s| s.as_str())
                .map(|s| s.replace("{formatter}", "ggvgm"))
                .collect();
        }
    }
    if game.developer.is_empty() {
        if let Some(devs) = first.get("developers").and_then(|v| v.as_array()) {
            game.developer = devs
                .iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ");
        }
    }
    if game.publisher.is_empty() {
        if let Some(pubs) = first.get("publishers").and_then(|v| v.as_array()) {
            game.publisher = pubs
                .iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", ");
        }
    }
    if game.release_date.is_empty() {
        if let Some(rel) = first.get("releaseDate").and_then(|v| v.as_str()) {
            game.release_date = rel.to_string();
        }
    }
    if game.genres.is_empty() {
        if let Some(genres) = first.get("genres").and_then(|v| v.as_array()) {
            game.genres = genres
                .iter()
                .filter_map(|g| g.get("name").and_then(|n| n.as_str()))
                .map(|s| s.to_string())
                .collect();
        }
    }

    Ok(game.cover_path.is_some() || game.hero_path.is_some())
}

// =========================================================================
// SOURCE 4: STEAMGRIDDB API (OPTIONAL FREE KEY)
// =========================================================================
async fn enrich_from_steamgriddb(
    client: &Client,
    game: &mut Game,
    api_key: &str,
    cache_dir: &Path,
) -> Result<(), String> {
    let encoded = url::form_urlencoded::byte_serialize(game.title.as_bytes()).collect::<String>();
    let search_url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        encoded
    );
    let resp = client
        .get(&search_url)
        .bearer_auth(api_key.trim())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(sgdb_id) = json
        .get("data")
        .and_then(|d| d.as_array())
        .and_then(|arr| arr.first())
        .and_then(|item| item.get("id"))
        .and_then(|id| id.as_u64())
    else {
        return Ok(());
    };

    if game.hero_path.is_none() {
        let url = format!("https://www.steamgriddb.com/api/v2/heroes/game/{}", sgdb_id);
        if let Ok(r) = client.get(&url).bearer_auth(api_key.trim()).send().await {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(img_url) = v
                    .get("data")
                    .and_then(|d| d.as_array())
                    .and_then(|a| a.first())
                    .and_then(|i| i.get("url"))
                    .and_then(|u| u.as_str())
                {
                    if let Some(saved) = download_first_valid(
                        client,
                        &[img_url.to_string()],
                        &cache_dir.join("hero_sgdb.jpg"),
                    )
                    .await
                    {
                        game.hero_path = Some(saved);
                    }
                }
            }
        }
    }

    if game.cover_path.is_none() {
        let url = format!("https://www.steamgriddb.com/api/v2/grids/game/{}", sgdb_id);
        if let Ok(r) = client.get(&url).bearer_auth(api_key.trim()).send().await {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(img_url) = v
                    .get("data")
                    .and_then(|d| d.as_array())
                    .and_then(|a| a.first())
                    .and_then(|i| i.get("url"))
                    .and_then(|u| u.as_str())
                {
                    if let Some(saved) = download_first_valid(
                        client,
                        &[img_url.to_string()],
                        &cache_dir.join("cover_sgdb.jpg"),
                    )
                    .await
                    {
                        game.cover_path = Some(saved);
                    }
                }
            }
        }
    }

    if game.logo_path.is_none() {
        let url = format!("https://www.steamgriddb.com/api/v2/logos/game/{}", sgdb_id);
        if let Ok(r) = client.get(&url).bearer_auth(api_key.trim()).send().await {
            if let Ok(v) = r.json::<Value>().await {
                if let Some(img_url) = v
                    .get("data")
                    .and_then(|d| d.as_array())
                    .and_then(|a| a.first())
                    .and_then(|i| i.get("url"))
                    .and_then(|u| u.as_str())
                {
                    if let Some(saved) = download_first_valid(
                        client,
                        &[img_url.to_string()],
                        &cache_dir.join("logo_sgdb.png"),
                    )
                    .await
                    {
                        game.logo_path = Some(saved);
                    }
                }
            }
        }
    }

    Ok(())
}

// =========================================================================
// SOURCE 5: RAWG.IO API (OPTIONAL FREE KEY — 850k+ GAMES)
// =========================================================================
async fn enrich_from_rawg(
    client: &Client,
    game: &mut Game,
    api_key: &str,
    cache_dir: &Path,
) -> Result<bool, String> {
    let encoded = url::form_urlencoded::byte_serialize(game.title.as_bytes()).collect::<String>();
    let url = format!(
        "https://api.rawg.io/api/games?key={}&search={}&page_size=3",
        api_key.trim(),
        encoded
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(first) = json
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
    else {
        return Ok(false);
    };

    if let Some(bg) = first.get("background_image").and_then(|v| v.as_str()) {
        if game.hero_path.is_none() {
            if let Some(saved) =
                download_first_valid(client, &[bg.to_string()], &cache_dir.join("hero_rawg.jpg"))
                    .await
            {
                game.hero_path = Some(saved);
            }
        }
        if game.cover_path.is_none() {
            if let Some(saved) =
                download_first_valid(client, &[bg.to_string()], &cache_dir.join("cover_rawg.jpg"))
                    .await
            {
                game.cover_path = Some(saved);
            }
        }
    }
    if game.metacritic.is_none() {
        if let Some(mc) = first.get("metacritic").and_then(|v| v.as_u64()) {
            game.metacritic = Some(mc as u32);
        }
    }
    if game.release_date.is_empty() {
        if let Some(rel) = first.get("released").and_then(|v| v.as_str()) {
            game.release_date = rel.to_string();
        }
    }
    if game.genres.is_empty() {
        if let Some(genres) = first.get("genres").and_then(|v| v.as_array()) {
            game.genres = genres
                .iter()
                .filter_map(|g| g.get("name").and_then(|n| n.as_str()))
                .map(|s| s.to_string())
                .collect();
        }
    }
    if game.screenshots.is_empty() {
        if let Some(shots) = first.get("short_screenshots").and_then(|v| v.as_array()) {
            game.screenshots = shots
                .iter()
                .take(6)
                .filter_map(|s| s.get("image").and_then(|u| u.as_str()))
                .map(|s| s.to_string())
                .collect();
        }
    }

    Ok(game.cover_path.is_some() || game.hero_path.is_some())
}

// =========================================================================
// SOURCE 6: WIKIPEDIA REST SUMMARY API (ZERO KEY FALLBACK)
// =========================================================================
async fn enrich_from_wikipedia(
    client: &Client,
    game: &mut Game,
    cache_dir: &Path,
) -> Result<(), String> {
    let candidates = [
        format!("{}_(video_game)", game.title.replace(' ', "_")),
        game.title.replace(' ', "_"),
    ];

    for slug in candidates {
        let encoded = url::form_urlencoded::byte_serialize(slug.as_bytes()).collect::<String>();
        let url = format!(
            "https://en.wikipedia.org/api/rest_v1/page/summary/{}",
            encoded
        );
        let Ok(resp) = client.get(&url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(json) = resp.json::<Value>().await else {
            continue;
        };
        if let Some(extract) = json.get("extract").and_then(|v| v.as_str()) {
            if game.description_en.is_empty() && !extract.trim().is_empty() {
                game.description_en = extract.to_string();
                game.short_description_en = extract.chars().take(200).collect();
            }
        }
        if game.cover_path.is_none() {
            if let Some(thumb) = json
                .get("originalimage")
                .or_else(|| json.get("thumbnail"))
                .and_then(|t| t.get("source"))
                .and_then(|u| u.as_str())
            {
                if let Some(saved) = download_first_valid(
                    client,
                    &[thumb.to_string()],
                    &cache_dir.join("cover_wiki.jpg"),
                )
                .await
                {
                    game.cover_path = Some(saved);
                }
            }
        }
        break;
    }
    Ok(())
}

async fn download_first_valid(client: &Client, urls: &[String], dest: &Path) -> Option<String> {
    for url in urls {
        let Ok(resp) = client.get(url).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(bytes) = resp.bytes().await else {
            continue;
        };
        if bytes.len() < 1024 {
            continue;
        }
        if fs::write(dest, &bytes).is_ok() {
            return Some(dest.to_string_lossy().to_string());
        }
    }
    None
}

fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_accent_color(path: &Path) -> Option<String> {
    let img = image::open(path).ok()?.thumbnail(64, 64).to_rgb8();
    let mut best_r = 0u64;
    let mut best_g = 0u64;
    let mut best_b = 0u64;
    let mut weight_sum = 0u64;

    for pixel in img.pixels() {
        let [r, g, b] = pixel.0;
        let max_c = r.max(g).max(b) as i32;
        let min_c = r.min(g).min(b) as i32;
        let sat = max_c - min_c;
        if sat > 42 && max_c > 70 && min_c < 200 {
            let w = (sat as u64) * (max_c as u64);
            best_r += r as u64 * w;
            best_g += g as u64 * w;
            best_b += b as u64 * w;
            weight_sum += w;
        }
    }

    if weight_sum == 0 {
        return None;
    }

    let r = (best_r / weight_sum).clamp(25, 245) as u8;
    let g = (best_g / weight_sum).clamp(45, 245) as u8;
    let b = (best_b / weight_sum).clamp(75, 255) as u8;
    Some(format!("#{:02x}{:02x}{:02x}", r, g, b))
}

pub fn build_showcase_games() -> Vec<Game> {
    use crate::scanner::make_game_entry;
    vec![
        make_game_entry(
            "Pragmata".into(),
            GameSource::Standalone,
            Some("3357650".into()),
            Some("C:\\Games\\Pragmata\\Pragmata.exe".into()),
            Some("C:\\Games\\Pragmata".into()),
            None,
        ),
        make_game_entry(
            "Alan Wake 2".into(),
            GameSource::Epic,
            None,
            Some("C:\\Games\\Alan Wake 2\\AlanWake2.exe".into()),
            Some("C:\\Games\\Alan Wake 2".into()),
            None,
        ),
        make_game_entry(
            "Cyberpunk 2077".into(),
            GameSource::Steam,
            Some("1091500".into()),
            Some("C:\\Games\\Cyberpunk 2077\\bin\\x64\\Cyberpunk2077.exe".into()),
            Some("C:\\Games\\Cyberpunk 2077".into()),
            Some("steam://rungameid/1091500".into()),
        ),
        make_game_entry(
            "Ghost of Tsushima DIRECTOR'S CUT".into(),
            GameSource::Steam,
            Some("2215430".into()),
            Some("C:\\Games\\Ghost of Tsushima\\GhostOfTsushima.exe".into()),
            Some("C:\\Games\\Ghost of Tsushima".into()),
            Some("steam://rungameid/2215430".into()),
        ),
        make_game_entry(
            "ELDEN RING".into(),
            GameSource::Steam,
            Some("1245620".into()),
            Some("C:\\Games\\ELDEN RING\\Game\\eldenring.exe".into()),
            Some("C:\\Games\\ELDEN RING".into()),
            Some("steam://rungameid/1245620".into()),
        ),
        make_game_entry(
            "God of War Ragnarök".into(),
            GameSource::Standalone,
            Some("2322010".into()),
            Some("D:\\Games\\God of War Ragnarok\\GoWR.exe".into()),
            Some("D:\\Games\\God of War Ragnarok".into()),
            None,
        ),
        make_game_entry(
            "Horizon Forbidden West™ Complete Edition".into(),
            GameSource::Epic,
            Some("2420110".into()),
            Some("D:\\Games\\Horizon Forbidden West\\HorizonForbiddenWest.exe".into()),
            Some("D:\\Games\\Horizon Forbidden West".into()),
            None,
        ),
    ]
}
