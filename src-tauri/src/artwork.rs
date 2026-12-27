//! Monitor-Matched HiDPI Aspect-Preserving Game Tile Scaler (Lanczos3 + Subtle Unsharp Mask).
//!
//! Preserves 100% of every game's REAL original cover artwork and natural aspect ratio
//! (ZERO fake blurred sidebars, ZERO synthetic hero+logo mashups, ZERO cropped titles),
//! scaled cleanly to match the active display resolution (4K / 1440p / 1080p)!

use crate::models::Game;
use image::imageops::FilterType;
use image::{GenericImageView, RgbaImage};
use std::path::{Path, PathBuf};

/// Computes crisp maximum tile dimension matched to the active display resolution.
pub fn target_tile_px_for_resolution(monitor_w: u32, monitor_h: u32) -> u32 {
    let w = monitor_w.max(monitor_h);
    if w >= 3200 {
        600 // 4K UHD (2160p) — razor-sharp HiDPI tiles at original aspect ratio!
    } else if w >= 2200 {
        480 // QHD (1440p)
    } else if w >= 1600 {
        360 // FHD (1080p)
    } else {
        300
    }
}

fn tile_output_path(artwork_dir: &Path, monitor_w: u32, monitor_h: u32, game_id: &str) -> PathBuf {
    let safe_id: String = game_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    // v3 namespace automatically replaces old v2 square/pillarbox composites with clean aspect-preserved covers!
    artwork_dir
        .join(format!("tiles_v3_{}x{}", monitor_w.max(1280), monitor_h.max(720)))
        .join(format!("{}.png", safe_id))
}

fn is_newer_than(dst: &Path, srcs: &[Option<&Path>]) -> bool {
    let Ok(dst_m) = std::fs::metadata(dst).and_then(|m| m.modified()) else {
        return false;
    };
    for src_opt in srcs {
        if let Some(src) = src_opt {
            if let Ok(src_m) = std::fs::metadata(src).and_then(|m| m.modified()) {
                if src_m > dst_m {
                    return false;
                }
            }
        }
    }
    true
}

/// Scales the real artwork via Lanczos3 strictly preserving its exact natural aspect ratio
/// (longest edge scaled to `target_px`), with gentle unsharp masking for 4K TV clarity.
fn scale_preserving_aspect(src_path: &Path, target_px: u32) -> Option<RgbaImage> {
    let img = image::open(src_path).ok()?;
    let (w, h) = img.dimensions();
    if w < 16 || h < 16 {
        return None;
    }

    let longest = w.max(h) as f32;
    let scale = (target_px as f32) / longest;
    let new_w = ((w as f32 * scale).round() as u32).max(1);
    let new_h = ((h as f32 * scale).round() as u32).max(1);

    let resized = if new_w == w && new_h == h {
        img
    } else {
        img.resize_exact(new_w, new_h, FilterType::Lanczos3)
    };

    Some(resized.unsharpen(0.5, 2).to_rgba8())
}

/// Converts a single game's real cover artwork into a razor-sharp Lanczos3 monitor-matched PNG
/// preserving its exact original aspect ratio (never distorted, never pillarboxed!).
pub fn generate_tile_for_game(
    game: &Game,
    artwork_dir: &Path,
    monitor_w: u32,
    monitor_h: u32,
    force: bool,
) -> Option<String> {
    let cover = game
        .cover_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.exists());
    let hero = game
        .hero_path
        .as_deref()
        .map(PathBuf::from)
        .filter(|p| p.exists());

    // Always prefer the real game cover art (`cover_path`); only fall back to `hero_path` if missing!
    let src = cover.as_deref().or(hero.as_deref())?;

    let out_path = tile_output_path(artwork_dir, monitor_w, monitor_h, &game.id);
    if !force && out_path.exists() && is_newer_than(&out_path, &[Some(src)]) {
        return Some(out_path.to_string_lossy().to_string());
    }

    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let target_px = target_tile_px_for_resolution(monitor_w, monitor_h);
    let scaled = scale_preserving_aspect(src, target_px)?;

    let tmp_path = out_path.with_extension("png.tmp");
    if scaled
        .save_with_format(&tmp_path, image::ImageFormat::Png)
        .is_ok()
    {
        if std::fs::rename(&tmp_path, &out_path).is_ok() {
            return Some(out_path.to_string_lossy().to_string());
        }
        let _ = std::fs::remove_file(&tmp_path);
    }
    None
}

/// Rebuilds monitor-matched HiDPI aspect-preserved tiles for all games in the library.
pub fn rebuild_all_game_tiles(
    games: &mut [Game],
    artwork_dir: &Path,
    monitor_w: u32,
    monitor_h: u32,
    force: bool,
) -> usize {
    let mut updated = 0usize;
    for game in games.iter_mut() {
        if game.hidden {
            continue;
        }
        if let Some(tile_p) = generate_tile_for_game(game, artwork_dir, monitor_w, monitor_h, force)
        {
            if game.tile_path.as_deref() != Some(tile_p.as_str()) {
                game.tile_path = Some(tile_p);
                updated += 1;
            } else if force {
                updated += 1;
            }
        }
    }
    updated
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn converts_cover_to_monitor_matched_4k_and_1080p_lanczos_tiles() {
        let tmp = std::env::temp_dir().join(format!("ps_tile_test_{}", uuid::Uuid::new_v4()));
        let _ = std::fs::create_dir_all(&tmp);
        let src_cover = tmp.join("src_cover.png");

        // Create a 600x900 portrait test cover (2:3)
        let mut img = RgbImage::new(600, 900);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgb([(x % 255) as u8, (y % 255) as u8, 180]);
        }
        img.save(&src_cover).expect("save src cover");

        let mut game = crate::scanner::build_manual_game_stub(
            "test-game",
            "Test Game",
            Some(src_cover.to_string_lossy().to_string()),
        );
        game.cover_path = Some(src_cover.to_string_lossy().to_string());

        // 1. 4K monitor -> preserves exact 2:3 aspect ratio (400x600)
        let t4k = generate_tile_for_game(&game, &tmp, 3840, 2160, true).expect("4K tile");
        assert_eq!(image::image_dimensions(&t4k).unwrap(), (400, 600));

        // 2. Resolution switch to 1080p -> preserves exact 2:3 aspect ratio (240x360) in new bucket
        let t1080 = generate_tile_for_game(&game, &tmp, 1920, 1080, true).expect("1080p tile");
        assert_ne!(t4k, t1080);
        assert_eq!(image::image_dimensions(&t1080).unwrap(), (240, 360));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
