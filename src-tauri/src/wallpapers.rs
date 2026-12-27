use crate::cache;
use crate::models::OnlineWallpaper;
use once_cell::sync::Lazy;
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::Mutex as AsyncMutex;

struct RateGuard {
    last_request: Option<Instant>,
    backoff_until: Option<Instant>,
}

/// Global self-throttling rate guard: keeps Wallhaven API traffic polite while
/// falling through seamlessly to Reddit UHD/4K + Wikimedia/Unsplash 4K providers on 429!
static WALLHAVEN_RATE: Lazy<AsyncMutex<RateGuard>> = Lazy::new(|| {
    AsyncMutex::new(RateGuard {
        last_request: None,
        backoff_until: None,
    })
});

/// Single serialized thumbnail worker gate so thumbnails download cleanly 1-by-1 in the background.
static THUMB_WORKER: Lazy<AsyncMutex<()>> = Lazy::new(|| AsyncMutex::new(()));

fn build_client() -> Client {
    cache::shared_http_client()
}

/// Parses `"3840x2160"` -> `Some((3840, 2160))`.
pub fn parse_resolution_pair(res: &str) -> Option<(u32, u32)> {
    let lower = res.trim().to_lowercase();
    let (w_s, h_s) = lower.split_once('x')?;
    let w: u32 = w_s.trim().parse().ok()?;
    let h: u32 = h_s.trim().parse().ok()?;
    if w > 0 && h > 0 {
        Some((w, h))
    } else {
        None
    }
}

/// Scores how well a wallpaper's `(w, h)` matches the active display's native resolution `(tw, th)`.
/// Exact `3840x2160` matches score highest; ultra-sharp >= target comes next; undersized scores lowest.
pub fn resolution_match_score(w: u32, h: u32, target_w: u32, target_h: u32) -> i64 {
    if target_w == 0 || target_h == 0 {
        return (w as i64) * (h as i64);
    }
    let mut score: i64 = 0;
    if w == target_w && h == target_h {
        score += 1_000_000; // Exact native match (e.g. 3840x2160 on 4K TV!)
    } else if w >= target_w && h >= target_h {
        score += 650_000; // Equal or higher than native resolution
    } else if w >= (target_w * 3) / 4 && h >= (target_h * 3) / 4 {
        score += 250_000;
    } else {
        score -= 200_000;
    }

    // Aspect ratio match bonus (16:9 / 21:9 matching user display)
    let target_ar = target_w as f64 / target_h as f64;
    let wp_ar = w as f64 / (h.max(1) as f64);
    let ar_diff = (target_ar - wp_ar).abs();
    if ar_diff < 0.08 {
        score += 180_000;
    } else if ar_diff < 0.25 {
        score += 60_000;
    }

    score + ((w as i64).min(7680) * 10)
}

fn category_query(category: &str) -> (&'static str, &'static str, bool) {
    match category {
        "esports" => ("gaming setup neon esports rgb", "100", false),
        "cyberpunk" => ("cyberpunk neon city futurism", "110", false),
        "cute_pink" => ("pink pastel aesthetic cute kawaii", "110", false),
        "pastel_aesthetic" => ("pastel dreamy sky clouds aesthetic", "110", false),
        "sakura" => ("sakura cherry blossom pink anime", "110", false),
        "winter_christmas" => ("winter snow christmas night cozy", "100", false),
        "cars_supercars" => ("supercar sports car night neon", "100", false),
        "space" => ("space nebula galaxy stars cosmos", "100", false),
        "nature" => ("landscape mountains aurora forest", "100", false),
        "fantasy" => ("dark fantasy sci-fi landscape art", "110", false),
        "abstract" => ("abstract dark minimal oled gradient", "100", false),
        "mature_anime" => ("anime girl aesthetic art", "010", true),
        "mature_glamour" => ("portrait glamour aesthetic night", "001", true),
        "mature_fantasy" => ("fantasy woman dark art", "110", true),
        _ => ("video games fantasy sci-fi", "110", false),
    }
}

/// Strictly category-distinct Reddit UHD/4K endpoints (subreddit + optional search query)
/// so switching categories ALWAYS fetches genuinely different, theme-accurate 4K artwork!
fn reddit_category_sources(category: &str) -> &'static [(&'static str, Option<&'static str>)] {
    match category {
        "esports" => &[
            ("WidescreenWallpaper", Some("rgb OR neon OR gaming OR synthwave")),
            ("battlestations", None),
            ("GamerPorn", None),
        ],
        "cute_pink" => &[
            ("Animewallpaper", Some("pink OR pastel OR cute")),
            ("WidescreenWallpaper", Some("pink OR pastel OR rose")),
            ("VaporwaveAesthetics", None),
        ],
        "pastel_aesthetic" => &[
            ("ImaginarySliceOfLife", None),
            ("WidescreenWallpaper", Some("pastel OR dreamy OR clouds")),
            ("SkyPorn", None),
        ],
        "sakura" => &[
            ("Animewallpaper", Some("sakura OR cherry blossom")),
            ("WidescreenWallpaper", Some("sakura OR japan")),
            ("JapanPics", None),
        ],
        "cyberpunk" => &[
            ("Cyberpunk", None),
            ("WidescreenWallpaper", Some("cyberpunk OR blade runner OR neon city")),
            ("outrun", None),
        ],
        "winter_christmas" => &[
            ("WinterPorn", None),
            ("WidescreenWallpaper", Some("winter OR snow OR christmas")),
        ],
        "cars_supercars" => &[
            ("CarPorn", None),
            ("WidescreenWallpaper", Some("car OR supercar OR porsche OR ferrari")),
        ],
        "space" => &[
            ("spaceporn", None),
            ("astrophotography", None),
            ("WidescreenWallpaper", Some("space OR nebula OR galaxy")),
        ],
        "nature" => &[
            ("EarthPorn", None),
            ("WidescreenWallpaper", Some("nature OR mountain OR aurora")),
        ],
        "fantasy" => &[
            ("ImaginaryLandscapes", None),
            ("ImaginaryWorlds", None),
        ],
        "abstract" => &[
            ("WidescreenWallpaper", Some("abstract OR minimal OR dark OR oled")),
            ("amoledbackgrounds", None),
        ],
        _ => &[
            ("GamerPorn", None),
            ("WidescreenWallpaper", Some("game OR gaming OR fantasy")),
        ],
    }
}

/// Fetches live 4K / UHD wallpapers from Reddit public JSON across category-distinct subreddits.
async fn fetch_reddit_wallpapers(
    category: &str,
    allow_nsfw: bool,
    page: u32,
    target_w: u32,
    target_h: u32,
    match_resolution: bool,
) -> Vec<OnlineWallpaper> {
    let sources = reddit_category_sources(category);
    let client = build_client();
    let mut candidates: Vec<(i64, OnlineWallpaper)> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for (sub_idx, (sub, search_q)) in sources.iter().enumerate() {
        let url = if let Some(q) = search_q {
            let sort = match page % 3 {
                0 => "new",
                1 => "top",
                _ => "relevance",
            };
            format!(
                "https://www.reddit.com/r/{}/search.json?q={}&restrict_sr=1&sort={}&t=all&limit=50&raw_json=1",
                sub,
                urlencoding_minimal(q),
                sort
            )
        } else {
            let (sort, t_param) = match (page + sub_idx as u32) % 3 {
                0 => ("top", "all"),
                1 => ("hot", "month"),
                _ => ("top", "year"),
            };
            format!(
                "https://www.reddit.com/r/{}/{}.json?t={}&limit=50&raw_json=1",
                sub, sort, t_param
            )
        };

        let Ok(resp) = client
            .get(&url)
            .header(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) PrimeStation-Console/1.0",
            )
            .header("Accept", "application/json")
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(json) = resp.json::<Value>().await else {
            continue;
        };
        let Some(children) = json.pointer("/data/children").and_then(|v| v.as_array()) else {
            continue;
        };

        for item in children {
            let Some(d) = item.get("data") else { continue };
            let over_18 = d.get("over_18").and_then(|v| v.as_bool()).unwrap_or(false);
            if over_18 && !allow_nsfw {
                continue;
            }
            let img_url = d.get("url").and_then(|v| v.as_str()).unwrap_or("");
            let lower = img_url.to_lowercase();
            if !(lower.ends_with(".jpg")
                || lower.ends_with(".jpeg")
                || lower.ends_with(".png")
                || lower.ends_with(".webp"))
            {
                continue;
            }
            let w = d
                .pointer("/preview/images/0/source/width")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let h = d
                .pointer("/preview/images/0/source/height")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;

            // Strictly landscape desktop wallpapers (at least 1920x1080)
            if w < 1920 || h < 1080 || h >= w {
                continue;
            }
            if match_resolution && target_w >= 3200 && w < 2560 {
                continue;
            }

            let raw_id = d.get("id").and_then(|v| v.as_str()).unwrap_or("wp");
            let id = format!("rd_{}_{}", category, raw_id);
            if !seen_ids.insert(id.clone()) {
                continue;
            }

            let thumb_url = d
                .pointer("/preview/images/0/resolutions")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.last())
                .and_then(|r| r.get("url"))
                .and_then(|v| v.as_str())
                .unwrap_or(img_url);

            let score = resolution_match_score(w, h, target_w, target_h);
            candidates.push((
                score,
                OnlineWallpaper {
                    id,
                    thumb_url: thumb_url.to_string(),
                    full_url: img_url.to_string(),
                    resolution: format!("{}x{}", w, h),
                    accent: category_accent(category).to_string(),
                    category: category.to_string(),
                    source: format!("Reddit r/{}", sub),
                },
            ));
        }

        if candidates.len() >= 48 {
            break;
        }
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    let page_size = 12usize;
    let skip = ((page.saturating_sub(1)) as usize * page_size) % candidates.len().max(1);
    let ordered: Vec<OnlineWallpaper> = candidates.into_iter().map(|(_, wp)| wp).collect();
    if ordered.len() > skip {
        ordered.into_iter().skip(skip).take(page_size).collect()
    } else {
        ordered.into_iter().take(page_size).collect()
    }
}

/// Official Steam 4K / UHD Game Hero Backdrop Gallery (for gaming / esports / fantasy / cyberpunk!)
fn steam_4k_game_wallpapers(category: &str, page: u32) -> Vec<OnlineWallpaper> {
    let entries: &[(&str, &str)] = match category {
        "gaming" | "esports" => &[
            ("1091500", "Cyberpunk 2077"),
            ("1245620", "ELDEN RING"),
            ("1174180", "Red Dead Redemption 2"),
            ("292030", "The Witcher 3"),
            ("2358720", "Black Myth: Wukong"),
            ("2215430", "Ghost of Tsushima"),
            ("1888930", "The Last of Us Part I"),
            ("1551360", "Forza Horizon 5"),
            ("2246340", "Monster Hunter Wilds"),
            ("1771300", "Kingdom Come: Deliverance II"),
            ("2694490", "Path of Exile 2"),
            ("1593500", "God of War"),
        ],
        "cyberpunk" => &[
            ("1091500", "Cyberpunk 2077"),
            ("1332010", "Stray"),
            ("1139900", "Ghostrunner"),
            ("2144740", "Ghostrunner 2"),
            ("337000", "Deus Ex: Mankind Divided"),
            ("1293830", "Forza Horizon 4"),
        ],
        "fantasy" => &[
            ("1245620", "ELDEN RING"),
            ("1086940", "Baldur's Gate 3"),
            ("292030", "The Witcher 3"),
            ("2358720", "Black Myth: Wukong"),
            ("1771300", "Kingdom Come: Deliverance II"),
            ("1593500", "God of War"),
        ],
        "cars_supercars" => &[
            ("1551360", "Forza Horizon 5"),
            ("1293830", "Forza Horizon 4"),
            ("2440510", "Forza Motorsport"),
            ("1846380", "Need for Speed Unbound"),
            ("805550", "Assetto Corsa Competizione"),
            ("2108330", "F1 23"),
        ],
        _ => return Vec::new(),
    };

    let rot = ((page.saturating_sub(1)) as usize * 3) % entries.len();
    let accent = category_accent(category);
    let mut out = Vec::new();
    for i in 0..entries.len().min(6) {
        let (appid, _name) = entries[(i + rot) % entries.len()];
        let hero_url = format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_hero_2x.jpg",
            appid
        );
        out.push(OnlineWallpaper {
            id: format!("stm_{}_{}", category, appid),
            thumb_url: format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{}/library_hero.jpg",
                appid
            ),
            full_url: hero_url,
            resolution: "3840x1240".to_string(),
            accent: accent.to_string(),
            category: category.to_string(),
            source: "Steam 4K Art".to_string(),
        });
    }
    out
}

fn category_accent(category: &str) -> &'static str {
    match category {
        "esports" => "#22d3ee",
        "cute_pink" | "sakura" => "#f472b6",
        "pastel_aesthetic" => "#c084fc",
        "cyberpunk" => "#ec4899",
        "winter_christmas" => "#38bdf8",
        "cars_supercars" => "#f97316",
        "space" => "#8b5cf6",
        "nature" => "#10b981",
        "fantasy" => "#a855f7",
        "abstract" => "#60a5fa",
        _ => "#0070d1",
    }
}

/// Curated 100% category-distinct 4K UHD (`3840x2160` / native display matched) fallback library
/// via Unsplash high-res CDN (zero API key, zero 429, crisp native monitor aspect ratio!).
/// Guarantees eSport & RGB, Cute & Pink, Cyberpunk, Nature, Space, etc. NEVER collide!
pub fn curated_category_wallpapers(
    category: &str,
    target_w: u32,
    target_h: u32,
    page: u32,
) -> Vec<OnlineWallpaper> {
    let w = target_w.clamp(1920, 3840);
    let h = target_h.clamp(1080, 2160);
    let res_label = format!("{}x{}", w, h);
    let accent = category_accent(category);

    let photos: &[(&str, &str)] = match category {
        "esports" => &[
            ("esp_1", "photo-1542751371-adc38448a05e"),
            ("esp_2", "photo-1612287230202-1ff1d85d1bdf"),
            ("esp_3", "photo-1593305841991-05c297ba4575"),
            ("esp_4", "photo-1598550476439-6847785fcea6"),
            ("esp_5", "photo-1550745165-9bc0b252726f"),
            ("esp_6", "photo-1603481588273-2f908a9a7a1b"),
        ],
        "cute_pink" => &[
            ("pnk_1", "photo-1518199266791-5375a83190b7"),
            ("pnk_2", "photo-1557682250-33bd709cbe85"),
            ("pnk_3", "photo-1579546929518-9e396f3cc809"),
            ("pnk_4", "photo-1513151233558-d860c5398176"),
            ("pnk_5", "photo-1490750967868-88aa4486c946"),
            ("pnk_6", "photo-1528459801416-a9e53bbf4e17"),
        ],
        "pastel_aesthetic" => &[
            ("pas_1", "photo-1507525428034-b723cf961d3e"),
            ("pas_2", "photo-1513002749550-c59d786b8e6c"),
            ("pas_3", "photo-1534088568595-a066f410bcda"),
            ("pas_4", "photo-1517483000871-1dbf64a6e1c6"),
            ("pas_5", "photo-1508739773434-c26b3d09e071"),
            ("pas_6", "photo-1525127752301-99b0b6379811"),
        ],
        "sakura" => &[
            ("sak_1", "photo-1522383225653-ed111181a951"),
            ("sak_2", "photo-1493976040374-85c8e12f0c0e"),
            ("sak_3", "photo-1524413840807-0c3cb6fa808d"),
            ("sak_4", "photo-1545569341-9eb8b30979d9"),
            ("sak_5", "photo-1528360983277-13d401cdc186"),
            ("sak_6", "photo-1557409518-691ebcd96038"),
        ],
        "cyberpunk" => &[
            ("cyb_1", "photo-1519608487953-e999c86e7455"),
            ("cyb_2", "photo-1515630278258-407f66498911"),
            ("cyb_3", "photo-1555680202-c86f0e12f086"),
            ("cyb_4", "photo-1534447677768-be436bb09401"),
            ("cyb_5", "photo-1506703719100-a0f3a48c0f86"),
            ("cyb_6", "photo-1518709268805-4e9042af9f23"),
        ],
        "winter_christmas" => &[
            ("win_1", "photo-1512389142860-9c449e58a543"),
            ("win_2", "photo-1482517967863-00e15c9b44be"),
            ("win_3", "photo-1517299321609-52687d1bc55a"),
            ("win_4", "photo-1491002052546-bf38f186af56"),
            ("win_5", "photo-1478265409131-1f65c88f965c"),
            ("win_6", "photo-1544273677-c433136021d4"),
        ],
        "cars_supercars" => &[
            ("car_1", "photo-1544636331-e26879cd4d9b"),
            ("car_2", "photo-1503376780353-7e6692767b70"),
            ("car_3", "photo-1552519507-da3b142c6e3d"),
            ("car_4", "photo-1525609004556-c46c7d6cf023"),
            ("car_5", "photo-1583121274602-3e2820c69888"),
            ("car_6", "photo-1492144534655-ae79c964c9d7"),
        ],
        "space" => &[
            ("spc_1", "photo-1462331940025-496dfbfc7564"),
            ("spc_2", "photo-1451187580459-43490279c0fa"),
            ("spc_3", "photo-1444703686981-a3abbc4d4fe3"),
            ("spc_4", "photo-1419242902214-272b3f66ee7a"),
            ("spc_5", "photo-1506318137071-a8e063b4bec0"),
            ("spc_6", "photo-1534796636912-3b95b3ab5986"),
        ],
        "nature" => &[
            ("nat_1", "photo-1531366936337-7c912a4589a7"),
            ("nat_2", "photo-1470071459604-3b5ec3a7fe05"),
            ("nat_3", "photo-1464822759023-fed622ff2c3b"),
            ("nat_4", "photo-1506744038136-46273834b3fb"),
            ("nat_5", "photo-1472214103451-9374bd1c798e"),
            ("nat_6", "photo-1519681393784-d120267933ba"),
        ],
        "fantasy" => &[
            ("fan_1", "photo-1518709766631-a6a7f45921c3"),
            ("fan_2", "photo-1509198397868-475647b2a1e5"),
            ("fan_3", "photo-1500534314209-a25ddb2bd429"),
            ("fan_4", "photo-1469474968028-56623f02e42e"),
            ("fan_5", "photo-1507400492013-162706c8c05e"),
            ("fan_6", "photo-1536440136628-849c177e76a1"),
        ],
        "abstract" => &[
            ("abs_1", "photo-1618005182384-a83a8bd57fbe"),
            ("abs_2", "photo-1634017839464-5c339ebe3cb4"),
            ("abs_3", "photo-1614850523459-c2f4c699c52e"),
            ("abs_4", "photo-1557672172-298e090bd0f1"),
            ("abs_5", "photo-1550684848-fac1c5b4e853"),
            ("abs_6", "photo-1620121692029-d088224ddc74"),
        ],
        _ => &[
            ("gam_1", "photo-1538481199705-c710c4e965fc"),
            ("gam_2", "photo-1511512578047-dfb367046420"),
            ("gam_3", "photo-1552820728-8b83bb6b773f"),
            ("gam_4", "photo-1560253023-3ec5d502959f"),
            ("gam_5", "photo-1580327344181-c1163234e5a0"),
            ("gam_6", "photo-1542751110-97427bbecf20"),
        ],
    };

    let rot = ((page.saturating_sub(1)) as usize * 2) % photos.len();
    let mut rotated = Vec::with_capacity(photos.len());
    for i in 0..photos.len() {
        let (id_part, photo_id) = photos[(i + rot) % photos.len()];
        rotated.push(OnlineWallpaper {
            id: format!("uns_{}_{}_{}x{}", category, id_part, w, h),
            thumb_url: format!(
                "https://images.unsplash.com/{}?auto=format&fit=crop&w=640&h=360&q=82",
                photo_id
            ),
            full_url: format!(
                "https://images.unsplash.com/{}?auto=format&fit=crop&w={}&h={}&q=92",
                photo_id, w, h
            ),
            resolution: res_label.clone(),
            accent: accent.to_string(),
            category: category.to_string(),
            source: "Unsplash 4K".to_string(),
        });
    }
    rotated
}

fn cache_json_path(
    artwork_dir: &Path,
    category: &str,
    purity: &str,
    res_key: &str,
    page: u32,
) -> PathBuf {
    let dir = artwork_dir.join("wallpapers").join("catalog");
    let _ = fs::create_dir_all(&dir);
    let safe_cat: String = category
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    dir.join(format!("v2_{}_{}_{}_p{}.json", safe_cat, purity, res_key, page))
}

fn thumb_cache_path(artwork_dir: &Path, id: &str) -> PathBuf {
    let dir = artwork_dir.join("wallpapers").join("thumbs");
    let _ = fs::create_dir_all(&dir);
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(56)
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

fn spawn_gentle_thumb_prefetch(artwork_dir: PathBuf, items: Vec<(String, String)>) {
    tauri::async_runtime::spawn(async move {
        let _lock = THUMB_WORKER.lock().await;
        let client = build_client();
        for (id, url) in items.into_iter().take(18) {
            if !url.starts_with("http") {
                continue;
            }
            let target = thumb_cache_path(&artwork_dir, &id);
            if target.exists() && fs::metadata(&target).map(|m| m.len() > 2_000).unwrap_or(false) {
                continue;
            }
            tokio::time::sleep(Duration::from_millis(180)).await;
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
                Ok(resp) if resp.status().as_u16() == 429 => break,
                _ => {}
            }
        }
    });
}

/// Multi-provider 4K / Native-Resolution Wallpaper Fetcher:
/// 1. Wallhaven API (`atleast={W}x{H}` when monitor-resolution matching is enabled!)
/// 2. Reddit UHD/4K Multi-Subreddit JSON (category-distinct subreddits + resolution scoring)
/// 3. Unsplash 4K Curated Category Collection (100% category-distinct fallback — ZERO cross-category collision!)
pub async fn fetch_dynamic_wallpapers(
    artwork_dir: &Path,
    category: &str,
    page: u32,
    allow_nsfw: bool,
    wallhaven_api_key: &str,
    force: bool,
    min_width: u32,
    min_height: u32,
    match_resolution: bool,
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

    let target_w = if match_resolution && min_width >= 1280 {
        min_width
    } else {
        1920
    };
    let target_h = if match_resolution && min_height >= 720 {
        min_height
    } else {
        1080
    };
    let res_key = if match_resolution {
        format!("fit_{}x{}", target_w, target_h)
    } else {
        "any_hd".to_string()
    };

    let cache_file = cache_json_path(artwork_dir, category, purity, &res_key, page_num);
    crate::logger::info(
        "wallpapers",
        &format!(
            "fetch_dynamic_wallpapers cat={} page={} force={} match_res={} target={}x{}",
            category, page_num, force, match_resolution, target_w, target_h
        ),
    );

    // 1. Instant hit from 12-hour category+resolution-specific local disk cache!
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

    // 2. Polite spacing for Wallhaven API
    let mut skip_wallhaven = false;
    {
        let mut guard = WALLHAVEN_RATE.lock().await;
        let now = Instant::now();
        if force {
            guard.backoff_until = None;
        }
        if let Some(until) = guard.backoff_until {
            if now < until {
                skip_wallhaven = true;
            } else {
                guard.backoff_until = None;
            }
        }
        if !skip_wallhaven {
            if let Some(prev) = guard.last_request {
                let min_gap = Duration::from_millis(if force { 1000 } else { 2000 });
                if now.duration_since(prev) < min_gap {
                    tokio::time::sleep(min_gap - now.duration_since(prev)).await;
                }
            }
            guard.last_request = Some(Instant::now());
        }
    }

    let mut out: Vec<OnlineWallpaper> = Vec::new();

    if !skip_wallhaven {
        // When user has 3840x2160 and Match Monitor Resolution is enabled, filter directly for >= 3840x2160!
        let atleast_str = format!("{}x{}", target_w, target_h);
        let ratios = if target_w * 9 > target_h * 20 {
            "21x9,32x9,16x9"
        } else {
            "16x9,16x10"
        };
        let mut url = format!(
            "https://wallhaven.cc/api/v1/search?q={}&categories={}&purity={}&atleast={}&ratios={}&sorting=toplist&topRange=1y&page={}",
            urlencoding_minimal(query),
            cats,
            purity,
            atleast_str,
            ratios,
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
                    guard.backoff_until = Some(Instant::now() + Duration::from_secs(45));
                }
            } else if resp.status().is_success() {
                if let Ok(json) = resp.json::<Value>().await {
                    let items = json
                        .get("data")
                        .and_then(|d| d.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let mut scored: Vec<(i64, OnlineWallpaper)> = Vec::new();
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
                            .unwrap_or(&atleast_str);
                        let (rw, rh) = parse_resolution_pair(resolution).unwrap_or((target_w, target_h));
                        let accent = item
                            .get("colors")
                            .and_then(|c| c.as_array())
                            .and_then(|arr| arr.first())
                            .and_then(|v| v.as_str())
                            .unwrap_or_else(|| category_accent(category));
                        let score = resolution_match_score(rw, rh, target_w, target_h);
                        scored.push((
                            score,
                            OnlineWallpaper {
                                id: format!("wh_{}", id),
                                thumb_url: thumb_url.to_string(),
                                full_url: full_url.to_string(),
                                resolution: resolution.to_string(),
                                accent: accent.to_string(),
                                category: category.to_string(),
                                source: "Wallhaven.cc".to_string(),
                            },
                        ));
                    }
                    scored.sort_by(|a, b| b.0.cmp(&a.0));
                    out = scored.into_iter().take(12).map(|(_, w)| w).collect();
                }
            }
        }
    }

    // 3. Provider #2: Live Category-Specific Reddit 4K UHD Galleries (always blended for multi-source variety!)
    if out.len() < 18 && !is_mature_cat {
        let reddit = fetch_reddit_wallpapers(
            category,
            allow_nsfw,
            page_num,
            target_w,
            target_h,
            match_resolution,
        )
        .await;
        for wp in reddit {
            if out.len() >= 18 {
                break;
            }
            if !out.iter().any(|x| x.id == wp.id) {
                out.push(wp);
            }
        }
    }

    // 4. Provider #3: Official Steam 4K Game Artworks (for gaming/esports/cyberpunk/fantasy/cars!)
    if out.len() < 18 && !is_mature_cat {
        for wp in steam_4k_game_wallpapers(category, page_num) {
            if out.len() >= 18 {
                break;
            }
            if !out.iter().any(|x| x.id == wp.id) {
                out.push(wp);
            }
        }
    }

    // 5. Provider #4: Strictly Category-Specific Native-Resolution Unsplash 4K Curated Collection!
    // Fills up to 18 crisp 4K wallpapers per page with ZERO cross-category collision!
    if out.len() < 12 && !is_mature_cat {
        for wp in curated_category_wallpapers(category, target_w, target_h, page_num) {
            if out.len() >= 18 {
                break;
            }
            if !out.iter().any(|x| x.id == wp.id) {
                out.push(wp);
            }
        }
    }

    // 5. Same-category stale offline cache fallback (ONLY for the exact requested category!)
    if out.is_empty() {
        if let Some(stale) = read_cached_catalog(&cache_file, u64::MAX) {
            return Ok(attach_local_thumbs(artwork_dir, stale));
        }
        return Err("No wallpapers available for this category right now. Try Refresh.".into());
    }

    // Persist this category+resolution catalog to local disk cache
    if let Ok(json_str) = serde_json::to_string(&out) {
        let tmp = cache_file.with_extension("tmp");
        if fs::write(&tmp, &json_str).is_ok() {
            if fs::rename(&tmp, &cache_file).is_err() {
                let _ = fs::write(&cache_file, &json_str);
                let _ = fs::remove_file(&tmp);
            }
        }
    }

    let thumb_pairs: Vec<(String, String)> = out
        .iter()
        .map(|w| (w.id.clone(), w.thumb_url.clone()))
        .collect();
    spawn_gentle_thumb_prefetch(artwork_dir.to_path_buf(), thumb_pairs);

    Ok(attach_local_thumbs(artwork_dir, out))
}

/// Downloads and permanently caches an online wallpaper into `<artwork_dir>/wallpapers/`
pub async fn download_and_cache_wallpaper(
    artwork_dir: &Path,
    wallpaper_id: &str,
    full_url: &str,
) -> Result<String, String> {
    let dir = artwork_dir.join("wallpapers");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let safe_id: String = wallpaper_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(56)
        .collect();
    let ext = if full_url.to_lowercase().contains(".png") {
        "png"
    } else if full_url.to_lowercase().contains(".webp") {
        "webp"
    } else {
        "jpg"
    };
    let target = dir.join(format!("wp_{}.{}", safe_id, ext));

    if target.exists() && fs::metadata(&target).map(|m| m.len() > 20_000).unwrap_or(false) {
        return Ok(target.to_string_lossy().to_string());
    }

    let client = build_client();
    let resp = client
        .get(full_url)
        .send()
        .await
        .map_err(|e| format!("Wallpaper download failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Wallpaper CDN returned HTTP {}", resp.status()));
    }

    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() < 10_000 {
        return Err("Downloaded wallpaper image was too small or invalid.".into());
    }

    let tmp = target.with_extension("tmp");
    fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    if fs::rename(&tmp, &target).is_err() {
        fs::write(&target, &bytes).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&tmp);
    }

    Ok(target.to_string_lossy().to_string())
}

fn urlencoding_minimal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_never_overlap_and_match_4k_monitor_resolution() {
        let esports = curated_category_wallpapers("esports", 3840, 2160, 1);
        let cute = curated_category_wallpapers("cute_pink", 3840, 2160, 1);
        assert_eq!(esports.len(), 6);
        assert_eq!(cute.len(), 6);
        let esp_urls: HashSet<&str> = esports.iter().map(|w| w.full_url.as_str()).collect();
        for w in &cute {
            assert!(!esp_urls.contains(w.full_url.as_str()));
            assert_eq!(w.resolution, "3840x2160");
            assert!(w.full_url.contains("w=3840&h=2160"));
        }

        // Exact 4K match strictly outscores 1080p
        let s4k = resolution_match_score(3840, 2160, 3840, 2160);
        let s1080 = resolution_match_score(1920, 1080, 3840, 2160);
        assert!(s4k > s1080);
    }
}
