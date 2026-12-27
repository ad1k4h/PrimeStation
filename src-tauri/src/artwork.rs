//! Monitor-Matched HiDPI Game Tile Converter (Lanczos3 + Subtle Unsharp Mask).
//!
//! Converts every game's highest-resolution cover/hero artwork into razor-sharp square tiles
//! scaled specifically to the active monitor's pixel resolution (`tiles_<W>x<H>/<game_id>.png`),
//! and automatically re-converts whenever the user changes display resolution!

use crate::models::Game;
use image::imageops::FilterType;
use image::GenericImageView;
use std::path::{Path, PathBuf};

/// Computes the crisp square tile pixel target matched to the active display resolution.
pub fn target_tile_px_for_resolution(monitor_w: u32, monitor_h: u32) -> u32 {
    let w = monitor_w.max(monitor_h);
    if w >= 3200 {
        448 // 4K UHD (2160p) — ultra-crisp 1:1 HiDPI tiles!
    } else if w >= 2200 {
        320 // QHD (1440p)
    } else if w >= 1600 {
        256 // FHD (1080p)
    } else {
        224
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
    artwork_dir
        .join(format!("tiles_{}x{}", monitor_w.max(1280), monitor_h.max(720)))
        .join(format!("{}.png", safe_id))
}

/// Picks the sharpest highest-resolution source image available for a square Top Ribbon tile.
fn pick_best_tile_source(game: &Game) -> Option<PathBuf> {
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

    match (cover, hero) {
        (Some(c), Some(h)) => {
            let c_min = image::image_dimensions(&c)
                .map(|(w, h)| w.min(h))
                .unwrap_or(0);
            let h_min = image::image_dimensions(&h)
                .map(|(w, h)| w.min(h))
                .unwrap_or(0);
            // Prefer vertical cover art whenever it is reasonably high-res (>= 360px wide),
            // otherwise fall back to the sharper hero artwork!
            if c_min >= 360 || c_min >= h_min {
                Some(c)
            } else {
                Some(h)
            }
        }
        (Some(c), None) => Some(c),
        (None, Some(h)) => Some(h),
        (None, None) => None,
    }
}

/// Converts a single game's best artwork into a razor-sharp Lanczos3 monitor-matched PNG tile.
pub fn generate_tile_for_game(
    game: &Game,
    artwork_dir: &Path,
    monitor_w: u32,
    monitor_h: u32,
    force: bool,
) -> Option<String> {
    let source_path = pick_best_tile_source(game)?;
    let out_path = tile_output_path(artwork_dir, monitor_w, monitor_h, &game.id);

    if !force && out_path.exists() {
        // Re-use cached tile if it is newer than or equal to the source artwork file
        let src_mtime = std::fs::metadata(&source_path).and_then(|m| m.modified()).ok();
        let dst_mtime = std::fs::metadata(&out_path).and_then(|m| m.modified()).ok();
        if let (Some(sm), Some(dm)) = (src_mtime, dst_mtime) {
            if dm >= sm {
                return Some(out_path.to_string_lossy().to_string());
            }
        } else {
            return Some(out_path.to_string_lossy().to_string());
        }
    }

    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let img = image::open(&source_path).ok()?;
    let (w, h) = img.dimensions();
    if w < 16 || h < 16 {
        return None;
    }

    // Smart framing square crop:
    // - Portrait covers (h > w): upper-weighted crop (18% down) keeps faces & top titles centered!
    // - Landscape heroes (w > h): horizontally centered crop.
    let side = w.min(h);
    let (crop_x, crop_y) = if h > w {
        (0, (((h - side) as f32) * 0.18).round() as u32)
    } else {
        ((w - side) / 2, 0)
    };
    let cropped = img.crop_imm(crop_x, crop_y, side, side);

    let target_px = target_tile_px_for_resolution(monitor_w, monitor_h);
    let resized = cropped.resize_exact(target_px, target_px, FilterType::Lanczos3);
    // Gentle micro-sharpen restores crispness after Lanczos3 resampling on 4K/1440p displays
    let sharpened = resized.unsharpen(0.7, 2);

    let tmp_path = out_path.with_extension("png.tmp");
    if sharpened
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

/// Rebuilds monitor-matched HiDPI square tiles for all games in the library.
/// Returns the number of games whose `tile_path` was generated or updated.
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

        // Create a 600x900 portrait test cover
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

        // 1. 4K monitor -> 448x448 crisp PNG tile
        let t4k = generate_tile_for_game(&game, &tmp, 3840, 2160, true).expect("4K tile");
        assert_eq!(image::image_dimensions(&t4k).unwrap(), (448, 448));

        // 2. Resolution switch to 1080p -> 256x256 crisp PNG tile in new bucket
        let t1080 = generate_tile_for_game(&game, &tmp, 1920, 1080, true).expect("1080p tile");
        assert_ne!(t4k, t1080);
        assert_eq!(image::image_dimensions(&t1080).unwrap(), (256, 256));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
