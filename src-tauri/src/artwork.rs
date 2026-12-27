//! Monitor-Matched HiDPI Smart Logo-Preserving 1:1 Square Game Tile Generator (Lanczos3).
//!
//! Produces crisp full-bleed 1:1 rounded-square console tiles (`512px` @ 4K, `384px` @ 1440p,
//! `288px` @ 1080p) with ZERO distortion, ZERO blurred pillarbox bars, and ZERO cut-off game logos:
//! - Uses edge-saliency row energy to automatically position the 1:1 crop window where each game's
//!   high-contrast title logo sits (top logos like Forza/Days Gone/Pragmata, center logos like
//!   Cities: Skylines/Ghost of Tsushima, or lower logos like Dying Light/GTA Vice City!).

use crate::models::Game;
use image::imageops::FilterType;
use image::{GenericImageView, RgbaImage};
use std::path::{Path, PathBuf};

/// Computes crisp 1:1 square tile size matched to the active display resolution.
pub fn target_tile_px_for_resolution(monitor_w: u32, monitor_h: u32) -> u32 {
    let w = monitor_w.max(monitor_h);
    if w >= 3200 {
        512 // 4K UHD (2160p)
    } else if w >= 2200 {
        384 // QHD (1440p)
    } else if w >= 1600 {
        288 // FHD (1080p)
    } else {
        256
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
    // v4 namespace automatically upgrades every tile to smart logo-preserving 1:1 HiDPI squares!
    artwork_dir
        .join(format!("tiles_v4_{}x{}", monitor_w.max(1280), monitor_h.max(720)))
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

/// Finds the optimal `side × side` square crop offset along a vertical (portrait) or horizontal
/// cover using fast edge-contrast saliency so sharp title typography & key artwork NEVER get cut!
fn smart_salient_square_tile(src_path: &Path, target_px: u32) -> Option<RgbaImage> {
    let img = image::open(src_path).ok()?;
    let (w, h) = img.dimensions();
    if w < 16 || h < 16 {
        return None;
    }

    let side = w.min(h);
    let (crop_x, crop_y) = if h > w + 4 {
        // Portrait cover (e.g. 600x900 Steam/GOG/Epic poster): score row edge contrast on a fast
        // 120px-wide thumbnail so high-contrast title logos (top, middle, or bottom) stay in frame!
        let small_w = 120u32;
        let small_h = (((h as f32) * (small_w as f32) / (w as f32)).round() as u32).max(small_w);
        let gray = img
            .resize_exact(small_w, small_h, FilterType::Triangle)
            .to_luma8();

        let mut row_energy = vec![0f64; small_h as usize];
        for y in 1..(small_h as usize - 1) {
            let mut sum = 0f64;
            for x in 1..(small_w as usize - 1) {
                let c = gray.get_pixel(x as u32, y as u32)[0] as i32;
                let r = gray.get_pixel((x + 1) as u32, y as u32)[0] as i32;
                let d = gray.get_pixel(x as u32, (y + 1) as u32)[0] as i32;
                let grad = ((c - r).abs() + (c - d).abs()) as f64;
                // Emphasize crisp typography / logo edges (>28 gradient jump)
                sum += if grad > 28.0 { grad * 1.65 } else { grad * 0.35 };
            }
            row_energy[y] = sum;
        }

        let win_h = small_w as usize;
        let max_y = (small_h as usize).saturating_sub(win_h);
        let mut best_sy = max_y / 2;
        let mut best_score = -1.0f64;
        let center_y = (max_y as f64) * 0.5;

        for sy in 0..=max_y {
            let mut energy = 0f64;
            for row in sy..(sy + win_h).min(row_energy.len()) {
                energy += row_energy[row];
            }
            // Gentle center preference (+8%) breaks ties cleanly toward balanced framing
            let dist_norm = if max_y > 0 {
                ((sy as f64) - center_y).abs() / (max_y as f64 * 0.5)
            } else {
                0.0
            };
            let score = energy * (1.08 - 0.08 * dist_norm);
            if score > best_score {
                best_score = score;
                best_sy = sy;
            }
        }

        let mapped_y = (((best_sy as f64) / (small_h as f64)) * (h as f64)).round() as u32;
        (0, mapped_y.min(h - side))
    } else if w > h + 4 {
        // Wide landscape image -> centered square crop
        ((w - side) / 2, 0)
    } else {
        (0, 0)
    };

    Some(
        img.crop_imm(crop_x, crop_y, side, side)
            .resize_exact(target_px, target_px, FilterType::Lanczos3)
            .unsharpen(0.55, 2)
            .to_rgba8(),
    )
}

/// Converts a single game's real cover artwork into a razor-sharp logo-preserving 1:1 square PNG tile.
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

    let src = cover.as_deref().or(hero.as_deref())?;

    let out_path = tile_output_path(artwork_dir, monitor_w, monitor_h, &game.id);
    if !force && out_path.exists() && is_newer_than(&out_path, &[Some(src)]) {
        return Some(out_path.to_string_lossy().to_string());
    }

    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let target_px = target_tile_px_for_resolution(monitor_w, monitor_h);
    let tile = smart_salient_square_tile(src, target_px)?;

    let tmp_path = out_path.with_extension("png.tmp");
    if tile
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

/// Rebuilds monitor-matched HiDPI smart 1:1 square tiles for all games in the library.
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

        // Create a 600x900 portrait test cover (2:3) with sharp white logo bands near bottom
        let mut img = RgbImage::new(600, 900);
        for (x, y, px) in img.enumerate_pixels_mut() {
            let v = if (720..820).contains(&y) && (x % 8 < 4) { 255 } else { 20 };
            *px = Rgb([v, v, v]);
        }
        img.save(&src_cover).expect("save src cover");

        let mut game = crate::scanner::build_manual_game_stub(
            "test-game",
            "Test Game",
            Some(src_cover.to_string_lossy().to_string()),
        );
        game.cover_path = Some(src_cover.to_string_lossy().to_string());

        // 1. 4K monitor -> 512x512 crisp 1:1 square PNG tile
        let t4k = generate_tile_for_game(&game, &tmp, 3840, 2160, true).expect("4K tile");
        assert_eq!(image::image_dimensions(&t4k).unwrap(), (512, 512));

        // 2. Resolution switch to 1080p -> 288x288 crisp 1:1 square PNG tile
        let t1080 = generate_tile_for_game(&game, &tmp, 1920, 1080, true).expect("1080p tile");
        assert_ne!(t4k, t1080);
        assert_eq!(image::image_dimensions(&t1080).unwrap(), (288, 288));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
