use crate::cache;
use crate::models::{Game, GameSource, GameVideo, MetadataCandidate};
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn http_client() -> Client {
    cache::shared_http_client()
}

/// Downloads & permanently caches all game screenshot thumbnails locally on disk
/// so Game Hub renders instantaneously even 100% offline!
async fn cache_game_screenshots(game: &mut Game, game_cache: &Path) {
    let shot_dir = game_cache.join("screenshots");
    let mut cached_list = Vec::with_capacity(game.screenshots.len());
    for url in game.screenshots.iter().take(6) {
        if url.starts_with("http://") || url.starts_with("https://") {
            if let Some(local) = cache::download_and_cache_image(&shot_dir, url, 1024).await {
                cached_list.push(local);
            } else {
                cached_list.push(url.clone());
            }
        } else {
            cached_list.push(url.clone());
        }
    }
    game.screenshots = cached_list;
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
    let mut best_confidence: i32 = 0;

    // 1. Steam Store API (direct AppID if Steam, or fault-tolerant fuzzy title match for any game)
    let mut steam_appid: Option<String> = if game.source == GameSource::Steam {
        best_confidence = 150;
        game.external_id.clone()
    } else {
        None
    };

    if steam_appid.is_none() {
        if let Some((id, score)) = search_steam_appid_with_score(&client, &game.title).await {
            steam_appid = Some(id);
            best_confidence = best_confidence.max(score);
        }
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
            if ok {
                best_confidence = best_confidence.max(105);
            }
            matched = matched || ok;
        }
    }

    // 3. GOG Store Catalog API (zero-key — great for classic/retro/DRM-free games!)
    if game.cover_path.is_none() || game.hero_path.is_none() || game.developer.is_empty() {
        if let Ok(ok) = enrich_from_gog_catalog(&client, game, &game_cache).await {
            if ok {
                best_confidence = best_confidence.max(105);
            }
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
            if ok {
                best_confidence = best_confidence.max(95);
            }
            matched = matched || ok;
        }
    }

    // 6. Zero-key Wikipedia fallback if still missing description or cover art
    if game.description_en.is_empty() || game.cover_path.is_none() {
        let _ = enrich_from_wikipedia(&client, game, &game_cache).await;
    }

    // 7. Cache all game screenshots locally on disk for instant offline Game Hub browsing!
    cache_game_screenshots(game, &game_cache).await;

    // 8. Extract dominant vibrant PS5 accent color from cached hero or cover image
    refresh_accent_from_cached(game);

    game.metadata_fetched = true;
    game.metadata_uncertain = game.cover_path.is_none() || best_confidence < 95;
    Ok(matched)
}

/// Fault-tolerant multi-database search for the interactive Database Match Picker modal.
/// Queries Steam (with progressive fallback queries for typos/CamelCase/exe names),
/// Epic Games Store, and GOG in parallel, caching BOTH search JSON AND candidate thumbnails on disk!
pub async fn search_metadata_candidates(artwork_dir: &Path, raw_query: &str) -> Vec<MetadataCandidate> {
    let queries = build_fault_tolerant_queries(raw_query);
    if queries.is_empty() {
        return Vec::new();
    }
    let primary_query = queries[0].clone();
    let search_cache_dir = artwork_dir.join("metadata_search");
    let thumb_cache_dir = search_cache_dir.join("thumbs");
    let cache_file = search_cache_dir.join(format!("q_{}.json", cache::url_hash(&primary_query.to_lowercase())));

    let attach_thumbs = |mut list: Vec<MetadataCandidate>| -> Vec<MetadataCandidate> {
        for c in &mut list {
            if let Some(ref u) = c.cover_url {
                if let Some(local) = cache::find_cached_image(&thumb_cache_dir, u) {
                    c.cover_url = Some(local);
                }
            }
        }
        list
    };

    // 1. Instant 24-hour disk cache hit!
    if let Some(cached) = cache::read_json_cache::<Vec<MetadataCandidate>>(&cache_file, 24 * 3600) {
        if !cached.is_empty() {
            return attach_thumbs(cached);
        }
    }

    let client = http_client();
    let (steam_list, epic_list, gog_list) = tokio::join!(
        search_steam_candidates(&client, &queries, &primary_query),
        search_epic_candidates(&client, &primary_query),
        search_gog_candidates(&client, &primary_query)
    );

    let mut all: Vec<MetadataCandidate> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for c in steam_list
        .into_iter()
        .chain(epic_list.into_iter())
        .chain(gog_list.into_iter())
    {
        let key = format!("{}:{}", c.provider, c.external_id);
        if seen.insert(key) {
            all.push(c);
        }
    }

    // Sort by fuzzy relevance score descending (tie-break: prefer Steam -> Epic -> GOG for 4K hashed assets + trailers)
    all.sort_by(|a, b| {
        b.score.cmp(&a.score).then_with(|| {
            let rank = |p: &str| match p {
                "steam" => 0,
                "epic" => 1,
                _ => 2,
            };
            rank(&a.provider).cmp(&rank(&b.provider))
        })
    });

    let top: Vec<MetadataCandidate> = all.into_iter().take(14).collect();
    if top.is_empty() {
        // Offline fallback to any older cached search
        if let Some(stale) = cache::read_json_cache::<Vec<MetadataCandidate>>(&cache_file, u64::MAX) {
            return attach_thumbs(stale);
        }
        return Vec::new();
    }

    cache::write_json_cache(&cache_file, &top);

    // Background-cache all candidate thumbnails to disk
    let bg_thumbs: Vec<String> = top.iter().filter_map(|c| c.cover_url.clone()).collect();
    let bg_dir = thumb_cache_dir.clone();
    tauri::async_runtime::spawn(async move {
        for url in bg_thumbs {
            let _ = cache::download_and_cache_image(&bg_dir, &url, 512).await;
        }
    });

    attach_thumbs(top)
}

/// Applies a user-selected database candidate directly to a library game:
/// Overwrites the official game title, clears stale covers, and downloads 4K cover/hero/logo/trailers/descriptions!
pub async fn apply_metadata_candidate(
    game: &mut Game,
    candidate: &MetadataCandidate,
    artwork_dir: &Path,
    steamgriddb_key: &str,
    rawg_key: &str,
) -> Result<bool, String> {
    let client = http_client();
    let game_cache = artwork_dir.join(&game.id);
    let _ = fs::create_dir_all(&game_cache);

    // Explicitly adopt the official database title chosen by the user
    game.title = candidate.title.clone();
    game.sort_title = candidate.title.to_lowercase();
    game.cover_path = None;
    game.hero_path = None;
    game.logo_path = None;
    game.screenshots.clear();
    game.videos.clear();
    game.description_en.clear();
    game.description_hu.clear();
    game.short_description_en.clear();
    game.short_description_hu.clear();
    game.developer.clear();
    game.publisher.clear();
    game.release_date.clear();
    game.genres.clear();
    game.metacritic = None;

    let mut ok = false;
    match candidate.provider.as_str() {
        "steam" => {
            if game.source == GameSource::Standalone {
                game.external_id = Some(candidate.external_id.clone());
            }
            if let Ok(res) =
                enrich_from_steam(&client, game, &candidate.external_id, &game_cache).await
            {
                ok = res;
            }
        }
        "epic" => {
            if let Ok(res) = enrich_from_epic_store(&client, game, &game_cache).await {
                ok = res;
            }
            if game.cover_path.is_none() {
                if let Some(ref url) = candidate.cover_url {
                    if let Some(saved) =
                        download_first_valid(&client, &[url.clone()], &game_cache.join("cover_epic.jpg"))
                            .await
                    {
                        game.cover_path = Some(saved);
                        ok = true;
                    }
                }
            }
            if game.hero_path.is_none() {
                if let Some(ref url) = candidate.hero_url {
                    if let Some(saved) =
                        download_first_valid(&client, &[url.clone()], &game_cache.join("hero_epic.jpg"))
                            .await
                    {
                        game.hero_path = Some(saved);
                        ok = true;
                    }
                }
            }
        }
        "gog" => {
            if let Ok(res) = enrich_from_gog_catalog(&client, game, &game_cache).await {
                ok = res;
            }
            if game.cover_path.is_none() {
                if let Some(ref url) = candidate.cover_url {
                    if let Some(saved) =
                        download_first_valid(&client, &[url.clone()], &game_cache.join("cover_gog.jpg"))
                            .await
                    {
                        game.cover_path = Some(saved);
                        ok = true;
                    }
                }
            }
            if game.hero_path.is_none() {
                if let Some(ref url) = candidate.hero_url {
                    if let Some(saved) =
                        download_first_valid(&client, &[url.clone()], &game_cache.join("hero_gog.jpg"))
                            .await
                    {
                        game.hero_path = Some(saved);
                        ok = true;
                    }
                }
            }
        }
        _ => {}
    }

    // Optional SteamGridDB / RAWG fill if still missing any slot
    if !steamgriddb_key.trim().is_empty()
        && (game.hero_path.is_none() || game.cover_path.is_none() || game.logo_path.is_none())
    {
        let _ = enrich_from_steamgriddb(&client, game, steamgriddb_key, &game_cache).await;
    }
    if !rawg_key.trim().is_empty() && (game.hero_path.is_none() || game.cover_path.is_none()) {
        let _ = enrich_from_rawg(&client, game, rawg_key, &game_cache).await;
    }

    // Fallback to candidate thumbnail if CDN cover somehow failed
    if game.cover_path.is_none() {
        if let Some(ref url) = candidate.cover_url {
            if let Some(saved) =
                download_first_valid(&client, &[url.clone()], &game_cache.join("cover.jpg")).await
            {
                game.cover_path = Some(saved);
                ok = true;
            }
        }
    }

    cache_game_screenshots(game, &game_cache).await;
    refresh_accent_from_cached(game);
    game.metadata_fetched = true;
    game.metadata_uncertain = false;
    Ok(ok)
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
// FAULT-TOLERANT TITLE NORMALIZATION, CAMELCASE SPLITTING & FUZZY MATCHING
// Handles typos ("Dying Light The Bast"), CamelCase ("DyingLightGame_TheBeast_x64_rwdi"),
// missing punctuation, and rejects unrelated games & DLC/Soundtrack noise!
// =========================================================================
fn split_camel_and_clean(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE")
        .trim_end_matches(".app");

    // Insert space on CamelCase transitions: "DyingLightTheBeast" -> "Dying Light The Beast"
    let chars: Vec<char> = trimmed.chars().collect();
    let mut spaced = String::with_capacity(trimmed.len() + 12);
    for i in 0..chars.len() {
        let c = chars[i];
        if i > 0
            && c.is_uppercase()
            && (chars[i - 1].is_lowercase()
                || (chars[i - 1].is_uppercase()
                    && i + 1 < chars.len()
                    && chars[i + 1].is_lowercase()))
            && !spaced.ends_with(' ')
        {
            spaced.push(' ');
        }
        if c.is_alphanumeric() {
            spaced.push(c);
        } else if !spaced.ends_with(' ') {
            spaced.push(' ');
        }
    }

    const EXE_JUNK: [&str; 26] = [
        "win64",
        "win32",
        "x64",
        "x86",
        "shipping",
        "rwdi",
        "dx11",
        "dx12",
        "vulkan",
        "retail",
        "repack",
        "fitgirl",
        "dodi",
        "elamigos",
        "codex",
        "rune",
        "empress",
        "tenoke",
        "flt",
        "plaza",
        "skidrow",
        "portable",
        "crackfix",
        "launcher",
        "game",
        "bin",
    ];

    let words: Vec<&str> = spaced
        .split_whitespace()
        .filter(|w| {
            let l = w.to_lowercase();
            if EXE_JUNK.contains(&l.as_str()) {
                return false;
            }
            // Strip version tokens like v1, v12
            if l.starts_with('v') && l.len() >= 2 && l[1..].chars().all(|ch| ch.is_ascii_digit()) {
                return false;
            }
            true
        })
        .collect();

    if words.is_empty() {
        spaced.trim().to_string()
    } else {
        words.join(" ")
    }
}

/// Builds progressive fault-tolerant search queries so even typos or messy .exe names find real games!
/// Example: "DyingLightGame_TheBeast_x64_rwdi" -> ["Dying Light The Beast", "Dying Light", "The Beast"]
fn build_fault_tolerant_queries(raw: &str) -> Vec<String> {
    let mut queries: Vec<String> = Vec::new();
    let mut push_unique = |q: String| {
        let trimmed = q.trim().to_string();
        if trimmed.len() >= 2
            && !queries
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(&trimmed))
        {
            queries.push(trimmed);
        }
    };

    let cleaned = split_camel_and_clean(raw);
    push_unique(cleaned.clone());

    let raw_norm = normalize_title(raw);
    if !raw_norm.is_empty() {
        push_unique(raw_norm);
    }

    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    if tokens.len() >= 3 {
        // Drop last word (recovers from typo or suffix in last word like "Dying Light The Bast")
        push_unique(tokens[..tokens.len() - 1].join(" "));
        // First 2 words (e.g., "Dying Light" -> returns Dying Light: The Beast!)
        push_unique(tokens[..2].join(" "));
        // First + last distinctive word (e.g., "Dying Beast")
        if let (Some(first), Some(last)) = (tokens.first(), tokens.last()) {
            if first.len() >= 3 && last.len() >= 3 {
                push_unique(format!("{} {}", first, last));
            }
        }
    } else if tokens.len() == 2 {
        // Try longer word alone as fallback if user misspelled the other word
        let longer = if tokens[0].len() >= tokens[1].len() {
            tokens[0]
        } else {
            tokens[1]
        };
        if longer.len() >= 4 {
            push_unique(longer.to_string());
        }
    }

    queries
}

fn normalize_title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn levenshtein(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    if av.is_empty() {
        return bv.len();
    }
    if bv.is_empty() {
        return av.len();
    }
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    let mut curr = vec![0usize; bv.len() + 1];
    for (i, &ac) in av.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in bv.iter().enumerate() {
            let cost = if ac == bc { 0 } else { 1 };
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bv.len()]
}

fn tokens_fuzzy_equal(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let max_len = a.len().max(b.len());
    if max_len < 4 {
        return false;
    }
    let dist = levenshtein(a, b);
    (max_len <= 6 && dist <= 1) || (max_len > 6 && dist <= 2)
}

fn has_dlc_or_trial_tag(norm: &str) -> bool {
    const TAGS: [&str; 17] = [
        "soundtrack",
        "artbook",
        "demo",
        "free trial",
        "sneak peek",
        "variety pack",
        "wallpaper pack",
        "wallpaper",
        "hunter essentials",
        "essentials",
        "dlc",
        "season pass",
        "expansion pass",
        "costume pack",
        "starter pack",
        "bundle pack",
        "upgrade pack",
    ];
    TAGS.iter().any(|tag| norm.contains(tag)) || norm.ends_with(" pack")
}

/// Fault-tolerant fuzzy relevance score comparing user query against a database candidate title.
fn fuzzy_title_score(query: &str, candidate: &str) -> i32 {
    let q_clean = split_camel_and_clean(query);
    let q = normalize_title(&q_clean);
    let c = normalize_title(candidate);
    if q.is_empty() || c.is_empty() {
        return -100;
    }

    let query_wants_dlc = has_dlc_or_trial_tag(&q);
    let mut score: i32 = 0;

    if q == c {
        score += 150;
    } else {
        let q_tokens: Vec<&str> = q.split_whitespace().collect();
        let c_tokens: Vec<&str> = c.split_whitespace().collect();

        let exact_hits = q_tokens
            .iter()
            .filter(|qt| c_tokens.contains(qt))
            .count();
        let fuzzy_hits = q_tokens
            .iter()
            .filter(|qt| c_tokens.iter().any(|ct| tokens_fuzzy_equal(qt, ct)))
            .count();

        let q_len = q_tokens.len().max(1) as f32;
        let c_len = c_tokens.len().max(1) as f32;
        let recall = fuzzy_hits as f32 / q_len;
        let precision = (fuzzy_hits as f32 / c_len).min(1.0);

        score += (recall * 85.0) as i32;
        score += (precision * 35.0) as i32;
        score += (exact_hits as i32) * 8;

        if c.starts_with(&q) {
            score += 20;
        }
        // Small bonus for close overall edit distance
        let full_dist = levenshtein(&q, &c);
        if full_dist <= 2 {
            score += 30 - (full_dist as i32 * 8);
        }
        // Penalize excess unrelated words (e.g. "Dying Light: The Beast - Some Extra DLC Bundle")
        if c_tokens.len() > q_tokens.len() + 2 {
            score -= ((c_tokens.len() - q_tokens.len() - 2) as i32) * 10;
        }
    }

    if !query_wants_dlc && has_dlc_or_trial_tag(&c) {
        score -= 80;
    }

    score
}

/// Returns `true` ONLY when `candidate` is genuinely the same game as `query` (tolerant of minor typos & CamelCase!).
fn titles_match(query: &str, candidate: &str) -> bool {
    let q_clean = split_camel_and_clean(query);
    let q = normalize_title(&q_clean);
    let c = normalize_title(candidate);
    if q.is_empty() || c.is_empty() {
        return false;
    }
    if q == c {
        return true;
    }
    if has_dlc_or_trial_tag(&c) && !has_dlc_or_trial_tag(&q) {
        return false;
    }

    let q_tokens: Vec<&str> = q.split_whitespace().filter(|w| !w.is_empty()).collect();
    let c_tokens: Vec<&str> = c.split_whitespace().filter(|w| !w.is_empty()).collect();
    if q_tokens.is_empty() || c_tokens.is_empty() {
        return false;
    }

    // Single-word game title (e.g. "Pragmata"): require exact or typo-1 match with max +2 edition words
    if q_tokens.len() == 1 {
        let word = q_tokens[0];
        if tokens_fuzzy_equal(word, c_tokens[0]) && c_tokens.len() <= 3 {
            return true;
        }
        return false;
    }

    let matched = q_tokens
        .iter()
        .filter(|qt| c_tokens.iter().any(|ct| tokens_fuzzy_equal(qt, ct)))
        .count();
    let ratio = matched as f32 / q_tokens.len() as f32;
    ratio >= 0.75 && c_tokens.len() <= q_tokens.len() + 4
}

fn resolve_steam_browse_asset_url(asset_format: &str, filename: &str) -> Option<String> {
    let f = filename.trim();
    if f.is_empty() {
        return None;
    }
    if f.starts_with("http://") || f.starts_with("https://") {
        return Some(f.to_string());
    }
    let rel = if asset_format.contains("${FILENAME}") {
        asset_format.replace("${FILENAME}", f)
    } else {
        f.to_string()
    };
    Some(format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/{}",
        rel.trim_start_matches('/')
    ))
}

async fn fetch_steam_browse_assets(
    client: &Client,
    appid: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let Ok(appid_num) = appid.trim().parse::<u64>() else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let input = json!({
        "ids": [{ "appid": appid_num }],
        "context": { "language": "english", "country_code": "US" },
        "data_request": { "include_assets": true }
    })
    .to_string();
    let encoded = url::form_urlencoded::byte_serialize(input.as_bytes()).collect::<String>();
    let url = format!(
        "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}",
        encoded
    );

    let Ok(resp) = client.get(&url).send().await else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    if !resp.status().is_success() {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let Ok(json) = resp.json::<Value>().await else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let Some(assets) = json.pointer("/response/store_items/0/assets") else {
        return (Vec::new(), Vec::new(), Vec::new());
    };

    let fmt = assets
        .get("asset_url_format")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let pick = |keys: &[&str]| -> Vec<String> {
        let mut urls = Vec::new();
        for k in keys {
            if let Some(val) = assets.get(*k).and_then(|v| v.as_str()) {
                if let Some(u) = resolve_steam_browse_asset_url(fmt, val) {
                    urls.push(u);
                }
            }
        }
        urls
    };

    // Modern 2025/2026+ Steam games (like PRAGMATA 3357650) use content-hashed paths!
    let covers = pick(&[
        "library_capsule_2x",
        "library_capsule",
        "hero_capsule_2x",
        "hero_capsule",
        "main_capsule_2x",
        "main_capsule",
        "header_2x",
        "header",
    ]);
    let heroes = pick(&[
        "library_hero_2x",
        "library_hero",
        "raw_page_background",
        "page_background",
        "header_2x",
        "main_capsule_2x",
    ]);
    let logos = pick(&["library_logo_2x", "library_logo"]);

    (covers, heroes, logos)
}

// =========================================================================
// SOURCE 1: STEAM STORE API (WITH FAULT-TOLERANT QUERIES & 2026 HASHED ASSETS!)
// =========================================================================
async fn search_steam_candidates(
    client: &Client,
    queries: &[String],
    score_against: &str,
) -> Vec<MetadataCandidate> {
    let mut results: Vec<MetadataCandidate> = Vec::new();
    let mut seen_ids: HashSet<u64> = HashSet::new();

    for (q_idx, q) in queries.iter().take(4).enumerate() {
        let encoded = url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>();
        let url = format!(
            "https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US",
            encoded
        );
        let Ok(resp) = client.get(&url).send().await else {
            continue;
        };
        let Ok(json) = resp.json::<Value>().await else {
            continue;
        };
        let Some(items) = json.get("items").and_then(|v| v.as_array()) else {
            continue;
        };

        for item in items.iter().take(10) {
            let Some(id) = item.get("id").and_then(|v| v.as_u64()) else {
                continue;
            };
            if !seen_ids.insert(id) {
                continue;
            }
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let score = fuzzy_title_score(score_against, name);
            let tiny = item
                .get("tiny_image")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            results.push(MetadataCandidate {
                provider: "steam".to_string(),
                external_id: id.to_string(),
                title: name.to_string(),
                cover_url: tiny.clone(),
                hero_url: tiny,
                release_date: String::new(),
                developer: String::new(),
                score,
            });
        }

        // Stop early if primary query already produced a strong high-confidence match!
        if q_idx == 0 && results.iter().any(|c| c.score >= 120) {
            break;
        }
    }

    results
}

async fn search_epic_candidates(client: &Client, query: &str) -> Vec<MetadataCandidate> {
    let gql = r#"query searchStoreQuery($keywords: String!, $count: Int) {
      Catalog {
        searchStore(keywords: $keywords, count: $count, category: "games/edition/base|games/edition") {
          elements {
            id
            title
            developerDisplayName
            effectiveDate
            keyImages { type url }
          }
        }
      }
    }"#;
    let body = json!({
        "query": gql,
        "variables": { "keywords": query, "count": 6 }
    });
    let Ok(resp) = client
        .post("https://store.epicgames.com/graphql")
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(json) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(elements) = json
        .pointer("/data/Catalog/searchStore/elements")
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for el in elements {
        let title = el.get("title").and_then(|v| v.as_str()).unwrap_or("");
        if title.is_empty() {
            continue;
        }
        let id = el
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or(title)
            .to_string();
        let dev = el
            .get("developerDisplayName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let rel = el
            .get("effectiveDate")
            .and_then(|v| v.as_str())
            .map(|s| s.chars().take(10).collect())
            .unwrap_or_default();
        let images = el.get("keyImages").and_then(|v| v.as_array());
        let find_img = |types: &[&str]| -> Option<String> {
            let imgs = images?;
            for t in types {
                if let Some(u) = imgs.iter().find_map(|img| {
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
        let cover_url = find_img(&["OfferImageTall", "DieselGameBoxTall", "Thumbnail", "OfferImageWide"]);
        let hero_url = find_img(&["DieselStoreFrontWide", "OfferImageWide", "DieselGameBox"]);
        let score = fuzzy_title_score(query, title);
        if score >= 25 {
            out.push(MetadataCandidate {
                provider: "epic".to_string(),
                external_id: id,
                title: title.to_string(),
                cover_url,
                hero_url,
                release_date: rel,
                developer: dev,
                score,
            });
        }
    }
    out
}

async fn search_gog_candidates(client: &Client, query: &str) -> Vec<MetadataCandidate> {
    let encoded = url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>();
    let url = format!(
        "https://catalog.gog.com/v1/catalog?limit=6&query=like%3A{}",
        encoded
    );
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(json) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(products) = json.get("products").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for p in products {
        let title = p.get("title").and_then(|v| v.as_str()).unwrap_or("");
        if title.is_empty() {
            continue;
        }
        let score = fuzzy_title_score(query, title);
        if score < 40 {
            continue;
        }
        let id = p
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or(title)
            .to_string();
        let cover_url = p
            .get("coverVertical")
            .or_else(|| p.get("coverHorizontal"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let hero_url = p
            .get("coverHorizontal")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let rel = p
            .get("releaseDate")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let dev = p
            .get("developers")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        out.push(MetadataCandidate {
            provider: "gog".to_string(),
            external_id: id,
            title: title.to_string(),
            cover_url,
            hero_url,
            release_date: rel,
            developer: dev,
            score,
        });
    }
    out
}

async fn search_steam_appid_with_score(client: &Client, title: &str) -> Option<(String, i32)> {
    let queries = build_fault_tolerant_queries(title);
    if queries.is_empty() {
        return None;
    }
    let candidates = search_steam_candidates(client, &queries, &queries[0]).await;
    let best = candidates.into_iter().max_by_key(|c| c.score)?;
    if best.score >= 55 {
        Some((best.external_id, best.score))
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

    let (res_en, res_hu, (browse_covers, browse_heroes, browse_logos)) = tokio::join!(
        client.get(&url_en).send(),
        client.get(&url_hu).send(),
        fetch_steam_browse_assets(client, appid)
    );

    let mut appdetails_cover_urls: Vec<String> = Vec::new();
    let mut appdetails_hero_urls: Vec<String> = Vec::new();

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

                        for field in ["header_image", "capsule_image", "capsule_imagev5"] {
                            if let Some(u) = data.get(field).and_then(|v| v.as_str()) {
                                if u.starts_with("http") {
                                    appdetails_cover_urls.push(u.to_string());
                                }
                            }
                        }
                        for field in ["background_raw", "background", "header_image"] {
                            if let Some(u) = data.get(field).and_then(|v| v.as_str()) {
                                if u.starts_with("http") {
                                    appdetails_hero_urls.push(u.to_string());
                                }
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
                        if let Some(movies) = data.get("movies").and_then(|v| v.as_array()) {
                            let mut vids: Vec<GameVideo> = Vec::new();
                            for m in movies.iter().take(4) {
                                let title = m
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("Trailer")
                                    .to_string();
                                let thumbnail = m
                                    .get("thumbnail")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let stream_url = m
                                    .pointer("/mp4/max")
                                    .or_else(|| m.pointer("/mp4/480"))
                                    .or_else(|| m.pointer("/webm/max"))
                                    .or_else(|| m.pointer("/webm/480"))
                                    .or_else(|| m.get("hls_h264"))
                                    .and_then(|v| v.as_str())
                                    .map(|u| u.replace("http://", "https://"));
                                if let Some(url) = stream_url {
                                    vids.push(GameVideo {
                                        title,
                                        thumbnail: thumbnail.replace("http://", "https://"),
                                        url,
                                    });
                                }
                            }
                            if !vids.is_empty() {
                                game.videos = vids;
                            }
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

    let mut cover_candidates: Vec<String> = Vec::new();
    cover_candidates.extend(browse_covers);
    cover_candidates.extend([
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900_2x.jpg", appid),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_600x900.jpg", appid),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/header.jpg", appid),
    ]);
    cover_candidates.extend(appdetails_cover_urls);

    let mut hero_candidates: Vec<String> = Vec::new();
    hero_candidates.extend(browse_heroes);
    hero_candidates.extend([
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_hero.jpg", appid),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/page_bg_raw.jpg", appid),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_capsule.jpg", appid),
    ]);
    hero_candidates.extend(appdetails_hero_urls);

    let mut logo_candidates: Vec<String> = Vec::new();
    logo_candidates.extend(browse_logos);
    logo_candidates.push(format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/logo.png",
        appid
    ));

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

    // STRICT title match — NEVER fall back blindly to elements.first() for an unrelated game!
    let best = elements.iter().find(|el| {
        let t = el.get("title").and_then(|v| v.as_str()).unwrap_or("");
        titles_match(&game.title, t)
    });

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
    let Some(products) = json.get("products").and_then(|p| p.as_array()) else {
        return Ok(false);
    };
    // STRICT title match — prevents GOG fuzzy search returning unrelated titles (e.g. "Liberated Free Trial" for "Pragmata"!)
    let Some(first) = products.iter().find(|p| {
        let t = p.get("title").and_then(|v| v.as_str()).unwrap_or("");
        titles_match(&game.title, t)
    }) else {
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
        .and_then(|arr| {
            arr.iter().find(|item| {
                let n = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                titles_match(&game.title, n)
            })
        })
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
        .and_then(|a| {
            a.iter().find(|item| {
                let n = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                titles_match(&game.title, n)
            })
        })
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
        let wiki_title = json.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let extract_text = json.get("extract").and_then(|v| v.as_str()).unwrap_or("");
        let desc_text = json.get("description").and_then(|v| v.as_str()).unwrap_or("");
        let combined_lower = format!("{} {}", extract_text, desc_text).to_lowercase();
        let looks_like_game = combined_lower.contains("video game")
            || combined_lower.contains("action-adventure")
            || combined_lower.contains("role-playing")
            || combined_lower.contains("shooter game")
            || combined_lower.contains("developed by")
            || combined_lower.contains("published by");
        if !titles_match(&game.title, wiki_title) || !looks_like_game {
            continue;
        }
        if !extract_text.trim().is_empty() && game.description_en.is_empty() {
            game.description_en = extract_text.to_string();
            game.short_description_en = extract_text.chars().take(200).collect();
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

/// Fetches official Steam HD trailers (`hls_h264` + `mp4`/`webm`) for any game in the user's
/// library (even standalone/Epic/GOG games!) so EVERY installed game displays playable videos
/// right next to Screenshots in its Game Hub!
pub async fn fetch_videos_for_game(game: &Game) -> Vec<GameVideo> {
    let client = http_client();
    let mut appid = game
        .external_id
        .as_deref()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
        .map(|s| s.to_string());

    if appid.is_none() {
        if let Some((found_id, _score)) = search_steam_appid_with_score(&client, &game.title).await {
            appid = Some(found_id);
        }
    }

    let Some(sid) = appid else {
        return Vec::new();
    };
    let url = format!(
        "https://store.steampowered.com/api/appdetails?appids={}&l=english",
        sid
    );
    let Ok(resp) = client.get(&url).send().await else {
        return Vec::new();
    };
    let Ok(json) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(movies) = json
        .get(&sid)
        .and_then(|e| e.get("data"))
        .and_then(|d| d.get("movies"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };

    let mut vids: Vec<GameVideo> = Vec::new();
    for m in movies.iter().take(4) {
        let title = m
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Official Trailer")
            .to_string();
        let thumbnail = m
            .get("thumbnail")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .replace("http://", "https://");
        let stream_url = m
            .get("hls_h264")
            .or_else(|| m.pointer("/mp4/max"))
            .or_else(|| m.pointer("/mp4/480"))
            .or_else(|| m.pointer("/webm/max"))
            .or_else(|| m.pointer("/webm/480"))
            .and_then(|v| v.as_str())
            .map(|u| u.replace("http://", "https://"));
        if let Some(u) = stream_url {
            vids.push(GameVideo {
                title,
                thumbnail,
                url: u,
            });
        }
    }
    vids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_title_matching_accepts_pragmata_and_rejects_mismatches() {
        assert!(titles_match("Pragmata", "PRAGMATA"));
        assert!(titles_match("Pragmata", "Pragmata"));
        assert!(!titles_match("Pragmata", "Liberated Free Trial"));
        assert!(!titles_match("Pragmata", "PRAGMATA: Shelter Variety Pack"));
        assert!(!titles_match("Pragmata", "PRAGMATA: CUPNOODLES PACK"));
        assert!(titles_match("Cyberpunk 2077", "Cyberpunk 2077"));
        assert!(titles_match("God of War Ragnarök", "God of War Ragnarök"));
        assert!(!titles_match("Elden Ring", "Elden Ring Original Soundtrack"));
    }

    #[test]
    fn steam_browse_hashed_asset_url_builder_resolves_pragmata() {
        let u = resolve_steam_browse_asset_url(
            "steam/apps/3357650/${FILENAME}?t=1797909207",
            "2c65f388cb3ac6631c8a38ff1a59903263fc70e9/library_capsule_2x.jpg",
        )
        .unwrap();
        assert_eq!(
            u,
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/3357650/2c65f388cb3ac6631c8a38ff1a59903263fc70e9/library_capsule_2x.jpg?t=1797909207"
        );
    }

    #[test]
    fn fault_tolerant_search_handles_dying_light_the_beast_camelcase_and_typos() {
        let queries = build_fault_tolerant_queries("DyingLightGame_TheBeast_x64_rwdi.exe");
        assert_eq!(queries[0], "Dying Light The Beast");
        assert!(queries.iter().any(|q| q == "Dying Light"));

        // Even with a typo ("Bast" instead of "Beast"), the base game beats DLCs and Wallpaper Packs!
        let s_base = fuzzy_title_score("Dying Light The Bast", "Dying Light: The Beast");
        let s_orig = fuzzy_title_score("Dying Light The Bast", "Dying Light");
        let s_dlc = fuzzy_title_score(
            "Dying Light The Bast",
            "Dying Light: The Beast - Wallpaper Pack",
        );
        let s_ost = fuzzy_title_score(
            "Dying Light The Bast",
            "Dying Light: The Beast - Official Soundtrack",
        );
        assert!(s_base > s_orig, "base={s_base} should beat orig={s_orig}");
        assert!(s_base > s_dlc, "base={s_base} should beat dlc={s_dlc}");
        assert!(s_base > s_ost, "base={s_base} should beat ost={s_ost}");
        assert!(titles_match("Dying Light The Bast", "Dying Light: The Beast"));
    }
}
