#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

//! Native Click-Through Per-Pixel Alpha Windows Diagnostic HUD Overlay (OSD).
//!
//! Renders RivaTuner / MSI Afterburner (`normal`), FPS Monitor (`detailed`), and sleek
//! translucent console pill (`discreet`) telemetry directly over live games & PrimeStation
//! via Win32 `UpdateLayeredWindow` (`WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE |
//! WS_EX_TOOLWINDOW | WS_EX_LAYERED`) — 100% click-through, ZERO DLL injection, ZERO anti-cheat
//! risk, and ZERO WebView2 GPU overhead!

use crate::fps_tracker::{FpsSnapshot, FpsTracker};
use crate::models::{DiagnosticOverlaySettings, HardwareTelemetry};
use crate::system::TelemetryMonitor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct HudSpan {
    pub text: String,
    pub rgb: (u8, u8, u8),
    pub bold: bool,
}

#[derive(Debug, Clone)]
pub struct HudLine {
    pub spans: Vec<HudSpan>,
    pub compact: bool,
}

#[derive(Debug, Clone)]
pub struct HudDocument {
    pub lines: Vec<HudLine>,
    pub is_discreet: bool,
    pub is_horizontal: bool,
    pub font_px: i32,
    pub line_h: i32,
    pub pad_x: i32,
    pub pad_y: i32,
    pub radius: i32,
    pub bg_rgb: (u8, u8, u8),
    pub bg_alpha: u8,
    pub draw_border: bool,
}

pub fn parse_hex_color(hex: &str) -> (u8, u8, u8) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(6);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(9);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(18);
        return (r, g, b);
    }
    (6, 9, 18)
}

fn temp_rgb(c: f32) -> (u8, u8, u8) {
    if c >= 85.0 {
        (255, 86, 98)
    } else if c >= 72.0 {
        (255, 190, 64)
    } else {
        (255, 165, 45)
    }
}

fn load_rgb(pct: f32) -> (u8, u8, u8) {
    if pct >= 85.0 {
        (255, 96, 106)
    } else if pct >= 65.0 {
        (255, 210, 72)
    } else {
        (235, 242, 250)
    }
}

fn sp(text: impl Into<String>, rgb: (u8, u8, u8), bold: bool) -> HudSpan {
    HudSpan {
        text: text.into(),
        rgb,
        bold,
    }
}

fn short_gpu_label(tel: &HardwareTelemetry) -> String {
    if let Some(ref name) = tel.gpu_name {
        let cleaned = name
            .replace("NVIDIA GeForce ", "")
            .replace("AMD Radeon ", "")
            .replace("Intel(R) ", "")
            .trim()
            .to_string();
        if !cleaned.is_empty() && cleaned.len() <= 16 {
            return cleaned;
        }
    }
    "GPU".to_string()
}

/// Builds the complete structured HUD layout for `discreet`, `normal`, or `detailed` mode.
/// Platform-independent so layout & formatting are verified by unit tests on all OSes.
pub fn build_hud_document(
    cfg: &DiagnosticOverlaySettings,
    tel: &HardwareTelemetry,
    fps: &FpsSnapshot,
) -> HudDocument {
    let mode = cfg.mode.as_str();
    let scale = cfg.scale.clamp(0.75, 1.50);
    let bg_rgb = parse_hex_color(&cfg.bg_color);
    let bg_alpha = ((cfg.bg_opacity.min(100) as f32 / 100.0) * 255.0).round() as u8;

    let c_green = (78, 224, 132);
    let c_orange = (255, 168, 48);
    let c_sky = (72, 196, 255);
    let c_violet = (196, 146, 255);
    let c_rose = (251, 148, 164);
    let c_white = (248, 251, 255);
    let c_dim = (176, 190, 212);
    let c_sep = (108, 124, 152);

    let mut lines: Vec<HudLine> = Vec::new();

    if mode == "discreet" {
        let is_horiz = cfg.discreet_layout != "vertical";
        let font_px = (14.0 * scale).round() as i32;
        let line_h = (20.0 * scale).round() as i32;

        if is_horiz {
            let mut spans: Vec<HudSpan> = Vec::new();
            let push_sep = |v: &mut Vec<HudSpan>| {
                if !v.is_empty() {
                    v.push(sp("  |  ", c_sep, false));
                }
            };

            if cfg.show_fps {
                push_sep(&mut spans);
                spans.push(sp("FPS ", c_rose, true));
                let fps_str = fps.fps.map(|f| f.to_string()).unwrap_or_else(|| "—".into());
                spans.push(sp(fps_str, c_white, true));
                if cfg.show_frametime {
                    if let Some(ft) = fps.frametime_ms {
                        spans.push(sp(format!(" {:.1}ms", ft), c_dim, false));
                    }
                }
                if cfg.show_fps_lows {
                    if let Some(l1) = fps.low_1_fps {
                        spans.push(sp(format!(" 1%:{}", l1), c_orange, false));
                    }
                    if let Some(l01) = fps.low_01_fps {
                        spans.push(sp(format!(" 0.1%:{}", l01), c_dim, false));
                    }
                }
            }

            if cfg.show_gpu_temp || cfg.show_gpu_usage || cfg.show_gpu_clock || cfg.show_gpu_fan || cfg.show_gpu_power {
                push_sep(&mut spans);
                spans.push(sp("GPU", c_green, true));
                if cfg.show_gpu_temp {
                    if let Some(t) = tel.gpu_temp_c {
                        spans.push(sp(format!(" {}°C", t.round() as i32), temp_rgb(t), true));
                    }
                }
                if cfg.show_gpu_usage {
                    if let Some(u) = tel.gpu_usage_percent {
                        spans.push(sp(format!(" {}%", u.round() as i32), c_orange, true));
                    }
                }
                if cfg.show_gpu_clock {
                    if let Some(c) = tel.gpu_clock_mhz {
                        spans.push(sp(format!(" {}MHz", c), c_white, false));
                    }
                }
                if cfg.show_gpu_fan {
                    if let Some(rpm) = tel.gpu_fan_rpm.filter(|&r| r > 0) {
                        spans.push(sp(format!(" {}RPM", rpm), c_dim, false));
                    } else if let Some(fp) = tel.gpu_fan_percent {
                        spans.push(sp(format!(" {}%", fp), c_dim, false));
                    }
                }
                if cfg.show_gpu_power {
                    if let Some(w) = tel.gpu_power_w {
                        spans.push(sp(format!(" {:.0}W", w), c_dim, false));
                    }
                }
            }

            if cfg.show_vram {
                if let Some(tot) = tel.gpu_vram_total_mb {
                    push_sep(&mut spans);
                    spans.push(sp("VRAM ", c_green, true));
                    let used = tel.gpu_vram_used_mb.unwrap_or(0);
                    spans.push(sp(format!("{}/{}MB", used, tot), c_orange, true));
                }
            }

            if cfg.show_cpu_temp || cfg.show_cpu_usage || cfg.show_cpu_clock {
                push_sep(&mut spans);
                spans.push(sp("CPU", c_sky, true));
                if cfg.show_cpu_temp {
                    if let Some(t) = tel.cpu_temp_c {
                        spans.push(sp(format!(" {}°C", t.round() as i32), temp_rgb(t), true));
                    }
                }
                if cfg.show_cpu_usage {
                    spans.push(sp(
                        format!(" {}%", tel.cpu_usage_percent.round() as i32),
                        c_orange,
                        true,
                    ));
                }
                if cfg.show_cpu_clock {
                    if let Some(mhz) = tel.cpu_boost_clock_mhz.or(tel.cpu_clock_mhz) {
                        spans.push(sp(format!(" {:.2}GHz", mhz as f32 / 1000.0), c_white, false));
                    }
                }
            }

            if cfg.show_ram && tel.ram_total_gb > 0.0 {
                push_sep(&mut spans);
                spans.push(sp("RAM ", c_violet, true));
                spans.push(sp(
                    format!("{:.1}/{:.0}GB", tel.ram_used_gb, tel.ram_total_gb),
                    c_white,
                    true,
                ));
            }

            if !spans.is_empty() {
                lines.push(HudLine {
                    spans,
                    compact: true,
                });
            }
        } else {
            // Discreet Vertical compact stack
            if cfg.show_fps {
                let mut s = vec![
                    sp("FPS   ", c_rose, true),
                    sp(
                        fps.fps.map(|f| format!("{:>4}", f)).unwrap_or_else(|| "   —".into()),
                        c_white,
                        true,
                    ),
                ];
                if cfg.show_frametime {
                    if let Some(ft) = fps.frametime_ms {
                        s.push(sp(format!("  {:.1} ms", ft), c_dim, false));
                    }
                }
                lines.push(HudLine { spans: s, compact: true });
                if cfg.show_fps_lows && (fps.low_1_fps.is_some() || fps.low_01_fps.is_some()) {
                    let mut ls = vec![sp("LOWS  ", c_rose, true)];
                    if let Some(l1) = fps.low_1_fps {
                        ls.push(sp(format!("1%:{}  ", l1), c_orange, true));
                    }
                    if let Some(l01) = fps.low_01_fps {
                        ls.push(sp(format!("0.1%:{}", l01), c_dim, false));
                    }
                    lines.push(HudLine { spans: ls, compact: true });
                }
            }
            if cfg.show_gpu_temp || cfg.show_gpu_usage || cfg.show_gpu_clock {
                let mut s = vec![sp("GPU   ", c_green, true)];
                if cfg.show_gpu_temp {
                    if let Some(t) = tel.gpu_temp_c {
                        s.push(sp(format!("{:>3}°C ", t.round() as i32), temp_rgb(t), true));
                    }
                }
                if cfg.show_gpu_usage {
                    if let Some(u) = tel.gpu_usage_percent {
                        s.push(sp(format!("{:>3}% ", u.round() as i32), c_orange, true));
                    }
                }
                if cfg.show_gpu_clock {
                    if let Some(c) = tel.gpu_clock_mhz {
                        s.push(sp(format!("{} MHz", c), c_white, false));
                    }
                }
                lines.push(HudLine { spans: s, compact: true });
            }
            if cfg.show_vram {
                if let Some(tot) = tel.gpu_vram_total_mb {
                    let used = tel.gpu_vram_used_mb.unwrap_or(0);
                    lines.push(HudLine {
                        spans: vec![
                            sp("VRAM  ", c_green, true),
                            sp(format!("{} / {} MB", used, tot), c_orange, true),
                        ],
                        compact: true,
                    });
                }
            }
            if cfg.show_cpu_temp || cfg.show_cpu_usage || cfg.show_cpu_clock {
                let mut s = vec![sp("CPU   ", c_sky, true)];
                if cfg.show_cpu_temp {
                    if let Some(t) = tel.cpu_temp_c {
                        s.push(sp(format!("{:>3}°C ", t.round() as i32), temp_rgb(t), true));
                    }
                }
                if cfg.show_cpu_usage {
                    s.push(sp(
                        format!("{:>3}% ", tel.cpu_usage_percent.round() as i32),
                        c_orange,
                        true,
                    ));
                }
                if cfg.show_cpu_clock {
                    if let Some(mhz) = tel.cpu_boost_clock_mhz.or(tel.cpu_clock_mhz) {
                        s.push(sp(format!("{} MHz", mhz), c_white, false));
                    }
                }
                lines.push(HudLine { spans: s, compact: true });
            }
            if cfg.show_ram && tel.ram_total_gb > 0.0 {
                lines.push(HudLine {
                    spans: vec![
                        sp("RAM   ", c_violet, true),
                        sp(
                            format!("{:.1} / {:.0} GB", tel.ram_used_gb, tel.ram_total_gb),
                            c_white,
                            true,
                        ),
                    ],
                    compact: true,
                });
            }
        }

        return HudDocument {
            lines,
            is_discreet: true,
            is_horizontal: is_horiz,
            font_px,
            line_h,
            pad_x: (12.0 * scale).round() as i32,
            pad_y: (8.0 * scale).round() as i32,
            radius: (12.0 * scale).round() as i32,
            bg_rgb,
            bg_alpha,
            draw_border: cfg.bg_opacity >= 15,
        };
    }

    if mode == "detailed" {
        // Reference Image #2: High-density FPS Monitor style with per-core CPU clocks/loads!
        let font_px = (14.5 * scale).round() as i32;
        let line_h = (20.0 * scale).round() as i32;

        if cfg.show_fps {
            let mut s = vec![
                sp("FPS      ", c_white, true),
                sp(
                    fps.fps.map(|f| format!("{:>4}", f)).unwrap_or_else(|| "   —".into()),
                    c_white,
                    true,
                ),
            ];
            if cfg.show_frametime {
                if let Some(ft) = fps.frametime_ms {
                    s.push(sp(format!("   {:>4.1} ms", ft), c_dim, false));
                }
            }
            if cfg.show_fps_lows {
                if let Some(l1) = fps.low_1_fps {
                    s.push(sp(format!("   1% {}", l1), c_orange, true));
                }
                if let Some(l01) = fps.low_01_fps {
                    s.push(sp(format!("   0.1% {}", l01), c_rose, false));
                }
            }
            if cfg.show_frametime {
                if let (Some(mn), Some(av), Some(mx)) = (fps.min_fps, fps.avg_fps, fps.max_fps) {
                    s.push(sp(
                        format!("   {} min   {} avg   {} max", mn, av, mx),
                        c_dim,
                        false,
                    ));
                }
            }
            lines.push(HudLine { spans: s, compact: false });
        }

        if cfg.show_cpu_temp || cfg.show_cpu_usage || cfg.show_cpu_clock {
            let mut s = vec![sp("CPU avg  ", c_sky, true)];
            if cfg.show_cpu_temp {
                let ts = tel
                    .cpu_temp_c
                    .map(|t| format!("{:>2}°C  ", t.round() as i32))
                    .unwrap_or_else(|| " —°C  ".into());
                s.push(sp(ts, tel.cpu_temp_c.map(temp_rgb).unwrap_or(c_dim), true));
            }
            if cfg.show_cpu_usage {
                s.push(sp(
                    format!("{:>3}%  ", tel.cpu_usage_percent.round() as i32),
                    load_rgb(tel.cpu_usage_percent),
                    true,
                ));
            }
            if cfg.show_cpu_clock {
                if let Some(mhz) = tel.cpu_boost_clock_mhz.or(tel.cpu_clock_mhz) {
                    s.push(sp(format!("{:>4} MHz", mhz), c_white, false));
                }
            }
            lines.push(HudLine { spans: s, compact: false });
        }

        // Per-core CPU clocks & usage % (arranged in 2 columns when >8 cores so 16 threads stay super compact!)
        if cfg.show_cpu_per_core {
            let n_cores = tel.cpu_core_clocks_mhz.len().max(tel.cpu_core_usages.len()).min(16);
            if n_cores > 0 {
                let two_col = n_cores > 8;
                let rows = if two_col { (n_cores + 1) / 2 } else { n_cores };
                for r in 0..rows {
                    let mut s: Vec<HudSpan> = Vec::new();
                    let left_i = r;
                    s.push(sp(format!("CPU {:<2}   ", left_i + 1), c_sky, true));
                    if let Some(&u) = tel.cpu_core_usages.get(left_i) {
                        s.push(sp(format!("{:>3}%  ", u.round() as i32), load_rgb(u), true));
                    }
                    if let Some(&mhz) = tel.cpu_core_clocks_mhz.get(left_i) {
                        s.push(sp(format!("{:>4} MHz", mhz), c_white, false));
                    }
                    if two_col {
                        let right_i = r + rows;
                        if right_i < n_cores {
                            s.push(sp("    ", c_sep, false));
                            s.push(sp(format!("CPU {:<2}   ", right_i + 1), c_sky, true));
                            if let Some(&u) = tel.cpu_core_usages.get(right_i) {
                                s.push(sp(format!("{:>3}%  ", u.round() as i32), load_rgb(u), true));
                            }
                            if let Some(&mhz) = tel.cpu_core_clocks_mhz.get(right_i) {
                                s.push(sp(format!("{:>4} MHz", mhz), c_white, false));
                            }
                        }
                    }
                    lines.push(HudLine { spans: s, compact: true });
                }
            }
        }

        // GPU Full Row
        if cfg.show_gpu_temp
            || cfg.show_gpu_usage
            || cfg.show_gpu_clock
            || cfg.show_gpu_mem_clock
            || cfg.show_gpu_fan
            || cfg.show_gpu_power
            || cfg.show_vram
        {
            let mut s = vec![sp("GPU      ", c_green, true)];
            if cfg.show_gpu_temp {
                if let Some(t) = tel.gpu_temp_c {
                    s.push(sp(format!("{:>2}°C  ", t.round() as i32), temp_rgb(t), true));
                }
            }
            if cfg.show_gpu_usage {
                if let Some(u) = tel.gpu_usage_percent {
                    s.push(sp(format!("{:>3}%  ", u.round() as i32), c_orange, true));
                }
            }
            if cfg.show_gpu_clock {
                if let Some(c) = tel.gpu_clock_mhz {
                    s.push(sp(format!("{:>4} MHz  ", c), c_white, false));
                }
            }
            if cfg.show_gpu_mem_clock {
                if let Some(mc) = tel.gpu_mem_clock_mhz {
                    s.push(sp(format!("{:>4} MHz  ", mc), c_dim, false));
                }
            }
            if cfg.show_gpu_fan {
                if let Some(rpm) = tel.gpu_fan_rpm.filter(|&r| r > 0) {
                    s.push(sp(format!("{} RPM  ", rpm), c_white, false));
                } else if let Some(fp) = tel.gpu_fan_percent {
                    s.push(sp(format!("{}%  ", fp), c_white, false));
                }
            }
            if cfg.show_gpu_power {
                if let Some(w) = tel.gpu_power_w {
                    s.push(sp(format!("{:.0} W  ", w), c_orange, false));
                }
            }
            if cfg.show_vram {
                if let Some(tot) = tel.gpu_vram_total_mb {
                    let used = tel.gpu_vram_used_mb.unwrap_or(0);
                    s.push(sp(format!("{}/{} MB", used, tot), c_orange, true));
                }
            }
            lines.push(HudLine { spans: s, compact: false });
        }

        if cfg.show_ram && tel.ram_total_gb > 0.0 {
            let ram_used_mb = (tel.ram_used_gb * 1024.0).round() as u64;
            lines.push(HudLine {
                spans: vec![
                    sp("RAM      ", c_violet, true),
                    sp(
                        format!("{:.1} / {:.0} GB", tel.ram_used_gb, tel.ram_total_gb),
                        c_white,
                        true,
                    ),
                    sp(format!("   ({} MB)", ram_used_mb), c_dim, false),
                ],
                compact: false,
            });
        }

        return HudDocument {
            lines,
            is_discreet: false,
            is_horizontal: false,
            font_px,
            line_h,
            pad_x: (14.0 * scale).round() as i32,
            pad_y: (10.0 * scale).round() as i32,
            radius: (10.0 * scale).round() as i32,
            bg_rgb,
            bg_alpha,
            draw_border: cfg.bg_opacity >= 25,
        };
    }

    // DEFAULT: "normal" (Reference Image #1 — Iconic RivaTuner / MSI Afterburner bold layout!)
    let font_px = (19.0 * scale).round() as i32;
    let line_h = (26.0 * scale).round() as i32;
    let gpu_lbl = short_gpu_label(tel);

    if cfg.show_gpu_temp || cfg.show_gpu_usage {
        let mut s = vec![sp(format!("{:<12} ", gpu_lbl), c_green, true)];
        if cfg.show_gpu_temp {
            if let Some(t) = tel.gpu_temp_c {
                s.push(sp(format!("{:>3} °C   ", t.round() as i32), temp_rgb(t), true));
            }
        }
        if cfg.show_gpu_usage {
            if let Some(u) = tel.gpu_usage_percent {
                s.push(sp(format!("{:>3} %", u.round() as i32), c_orange, true));
            }
        }
        lines.push(HudLine { spans: s, compact: false });
    }
    if cfg.show_gpu_clock {
        if let Some(c) = tel.gpu_clock_mhz {
            let mut s = vec![
                sp(format!("{:<12} ", "GPU Clock"), c_green, true),
                sp(format!("{:>4} MHz", c), c_orange, true),
            ];
            if cfg.show_gpu_mem_clock {
                if let Some(mc) = tel.gpu_mem_clock_mhz {
                    s.push(sp(format!("  /{} MHz", mc), c_dim, false));
                }
            }
            lines.push(HudLine { spans: s, compact: false });
        }
    }
    if cfg.show_gpu_fan {
        if let Some(rpm) = tel.gpu_fan_rpm.filter(|&r| r > 0) {
            let pct_tail = tel
                .gpu_fan_percent
                .map(|p| format!("  {} %", p))
                .unwrap_or_default();
            lines.push(HudLine {
                spans: vec![
                    sp(format!("{:<12} ", "GPU Fan"), c_green, true),
                    sp(format!("{} RPM{}", rpm, pct_tail), c_orange, true),
                ],
                compact: false,
            });
        } else if let Some(fp) = tel.gpu_fan_percent {
            lines.push(HudLine {
                spans: vec![
                    sp(format!("{:<12} ", "GPU Fan"), c_green, true),
                    sp(format!("{:>3} %", fp), c_orange, true),
                ],
                compact: false,
            });
        }
    }
    if cfg.show_gpu_power {
        if let Some(w) = tel.gpu_power_w {
            lines.push(HudLine {
                spans: vec![
                    sp(format!("{:<12} ", "GPU Power"), c_green, true),
                    sp(format!("{:>4.0} W", w), c_orange, true),
                ],
                compact: false,
            });
        }
    }
    if cfg.show_vram {
        if let Some(tot) = tel.gpu_vram_total_mb {
            let used = tel.gpu_vram_used_mb.unwrap_or(0);
            lines.push(HudLine {
                spans: vec![
                    sp(format!("{:<12} ", "VRAM"), c_green, true),
                    sp(format!("{} / {} MB", used, tot), c_orange, true),
                ],
                compact: false,
            });
        }
    }
    if cfg.show_cpu_temp || cfg.show_cpu_usage {
        let mut s = vec![sp(format!("{:<12} ", "CPU"), c_sky, true)];
        if cfg.show_cpu_temp {
            if let Some(t) = tel.cpu_temp_c {
                s.push(sp(format!("{:>3} °C   ", t.round() as i32), temp_rgb(t), true));
            }
        }
        if cfg.show_cpu_usage {
            s.push(sp(
                format!("{:>3} %", tel.cpu_usage_percent.round() as i32),
                c_orange,
                true,
            ));
        }
        lines.push(HudLine { spans: s, compact: false });
    }
    if cfg.show_cpu_clock {
        if let Some(mhz) = tel.cpu_boost_clock_mhz.or(tel.cpu_clock_mhz) {
            lines.push(HudLine {
                spans: vec![
                    sp(format!("{:<12} ", "CPU Clock"), c_sky, true),
                    sp(format!("{:>4} MHz", mhz), c_orange, true),
                ],
                compact: false,
            });
        }
    }
    if cfg.show_cpu_per_core && !tel.cpu_core_clocks_mhz.is_empty() {
        let max_show = tel.cpu_core_clocks_mhz.len().min(8);
        for i in 0..max_show {
            let mhz = tel.cpu_core_clocks_mhz[i];
            let u_str = tel
                .cpu_core_usages
                .get(i)
                .map(|u| format!("{:>3}%  ", u.round() as i32))
                .unwrap_or_default();
            lines.push(HudLine {
                spans: vec![
                    sp(format!("CPU {:<8} ", i + 1), c_sky, true),
                    sp(format!("{}{} MHz", u_str, mhz), c_orange, false),
                ],
                compact: true,
            });
        }
    }
    if cfg.show_ram && tel.ram_total_gb > 0.0 {
        let ram_used_mb = (tel.ram_used_gb * 1024.0).round() as u64;
        let ram_total_mb = (tel.ram_total_gb * 1024.0).round() as u64;
        lines.push(HudLine {
            spans: vec![
                sp(format!("{:<12} ", "RAM"), c_sky, true),
                sp(format!("{} / {} MB", ram_used_mb, ram_total_mb), c_orange, true),
            ],
            compact: false,
        });
    }
    if cfg.show_fps {
        let mut s = vec![
            sp(format!("{:<12} ", "FPS"), c_rose, true),
            sp(
                fps.fps.map(|f| format!("{:>4} FPS", f)).unwrap_or_else(|| "   — FPS".into()),
                c_white,
                true,
            ),
        ];
        if cfg.show_frametime {
            if let Some(ft) = fps.frametime_ms {
                s.push(sp(format!("  {:.1} ms", ft), c_dim, false));
            }
        }
        lines.push(HudLine { spans: s, compact: false });
        if cfg.show_fps_lows {
            lines.push(HudLine {
                spans: vec![
                    sp(format!("{:<12} ", "1% Low"), c_rose, true),
                    sp(
                        fps.low_1_fps
                            .map(|f| format!("{:>4} FPS", f))
                            .unwrap_or_else(|| "   — FPS".into()),
                        c_orange,
                        true,
                    ),
                ],
                compact: false,
            });
            lines.push(HudLine {
                spans: vec![
                    sp(format!("{:<12} ", "0.1% Low"), c_rose, true),
                    sp(
                        fps.low_01_fps
                            .map(|f| format!("{:>4} FPS", f))
                            .unwrap_or_else(|| "   — FPS".into()),
                        c_dim,
                        true,
                    ),
                ],
                compact: false,
            });
        }
    }

    HudDocument {
        lines,
        is_discreet: false,
        is_horizontal: false,
        font_px,
        line_h,
        pad_x: (14.0 * scale).round() as i32,
        pad_y: (10.0 * scale).round() as i32,
        radius: (10.0 * scale).round() as i32,
        bg_rgb,
        bg_alpha,
        draw_border: cfg.bg_opacity >= 25,
    }
}

#[derive(Debug, Clone, Default)]
pub struct SessionHardwareSummary {
    pub avg_gpu_temp_c: Option<f32>,
    pub max_gpu_temp_c: Option<f32>,
    pub avg_cpu_temp_c: Option<f32>,
    pub max_cpu_temp_c: Option<f32>,
    pub avg_gpu_usage_pct: Option<f32>,
    pub avg_cpu_usage_pct: Option<f32>,
    pub peak_vram_mb: Option<u64>,
    pub avg_gpu_power_w: Option<f32>,
    pub graphics_api: Option<String>,
    pub detected_tech: Vec<String>,
}

#[derive(Default)]
struct LiveSessionHwAccumulator {
    samples: u32,
    gpu_temp_sum: f64,
    gpu_temp_n: u32,
    gpu_temp_max: f32,
    cpu_temp_sum: f64,
    cpu_temp_n: u32,
    cpu_temp_max: f32,
    gpu_load_sum: f64,
    gpu_load_n: u32,
    cpu_load_sum: f64,
    cpu_load_n: u32,
    peak_vram_mb: u64,
    gpu_power_sum: f64,
    gpu_power_n: u32,
    graphics_api: Option<String>,
    detected_tech: Vec<String>,
    tech_probed: bool,
}

impl LiveSessionHwAccumulator {
    fn reset(&mut self) {
        *self = Self::default();
    }

    fn record_sample(&mut self, tel: &HardwareTelemetry) {
        self.samples += 1;
        if let Some(gt) = tel.gpu_temp_c {
            if gt > 10.0 && gt < 130.0 {
                self.gpu_temp_sum += gt as f64;
                self.gpu_temp_n += 1;
                if gt > self.gpu_temp_max {
                    self.gpu_temp_max = gt;
                }
            }
        }
        if let Some(ct) = tel.cpu_temp_c {
            if ct > 10.0 && ct < 130.0 {
                self.cpu_temp_sum += ct as f64;
                self.cpu_temp_n += 1;
                if ct > self.cpu_temp_max {
                    self.cpu_temp_max = ct;
                }
            }
        }
        if let Some(gu) = tel.gpu_usage_percent {
            self.gpu_load_sum += gu as f64;
            self.gpu_load_n += 1;
        }
        self.cpu_load_sum += tel.cpu_usage_percent as f64;
        self.cpu_load_n += 1;
        if let Some(vram) = tel.gpu_vram_used_mb {
            if vram > self.peak_vram_mb {
                self.peak_vram_mb = vram;
            }
        }
        if let Some(pw) = tel.gpu_power_w {
            if pw > 1.0 {
                self.gpu_power_sum += pw as f64;
                self.gpu_power_n += 1;
            }
        }
    }

    fn finish(&mut self) -> SessionHardwareSummary {
        let out = SessionHardwareSummary {
            avg_gpu_temp_c: (self.gpu_temp_n > 0)
                .then(|| ((self.gpu_temp_sum / self.gpu_temp_n as f64) * 10.0).round() as f32 / 10.0),
            max_gpu_temp_c: (self.gpu_temp_n > 0).then(|| self.gpu_temp_max.round()),
            avg_cpu_temp_c: (self.cpu_temp_n > 0)
                .then(|| ((self.cpu_temp_sum / self.cpu_temp_n as f64) * 10.0).round() as f32 / 10.0),
            max_cpu_temp_c: (self.cpu_temp_n > 0).then(|| self.cpu_temp_max.round()),
            avg_gpu_usage_pct: (self.gpu_load_n > 0)
                .then(|| (self.gpu_load_sum / self.gpu_load_n as f64).round() as f32),
            avg_cpu_usage_pct: (self.cpu_load_n > 0)
                .then(|| (self.cpu_load_sum / self.cpu_load_n as f64).round() as f32),
            peak_vram_mb: (self.peak_vram_mb > 0).then_some(self.peak_vram_mb),
            avg_gpu_power_w: (self.gpu_power_n > 0)
                .then(|| (self.gpu_power_sum / self.gpu_power_n as f64).round() as f32),
            graphics_api: self.graphics_api.clone(),
            detected_tech: self.detected_tech.clone(),
        };
        self.reset();
        out
    }
}

pub struct DiagnosticHudManager {
    settings: Arc<Mutex<DiagnosticOverlaySettings>>,
    game_running: Arc<AtomicBool>,
    ui_overlay_active: Arc<AtomicBool>,
    active_game_pid: Arc<std::sync::atomic::AtomicU32>,
    fps_tracker: Arc<FpsTracker>,
    session_hw: Arc<Mutex<LiveSessionHwAccumulator>>,
}

impl DiagnosticHudManager {
    pub fn start(telemetry: Arc<TelemetryMonitor>) -> Self {
        let settings = Arc::new(Mutex::new(DiagnosticOverlaySettings::default()));
        let game_running = Arc::new(AtomicBool::new(false));
        let ui_overlay_active = Arc::new(AtomicBool::new(false));
        let active_game_pid = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let fps_tracker = Arc::new(FpsTracker::new());
        let session_hw = Arc::new(Mutex::new(LiveSessionHwAccumulator::default()));

        // Lightweight in-game hardware + DLSS/FSR/DX12 module sampler (sleeps completely when no game runs!)
        {
            let game_s = Arc::clone(&game_running);
            let pid_s = Arc::clone(&active_game_pid);
            let tel_s = Arc::clone(&telemetry);
            let acc_s = Arc::clone(&session_hw);
            std::thread::Builder::new()
                .name("primestation-session-bench".into())
                .spawn(move || loop {
                    if !game_s.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(900));
                        continue;
                    }
                    let snap = tel_s.snapshot();
                    let cur_pid = pid_s.load(Ordering::Relaxed);
                    let need_tech = acc_s
                        .lock()
                        .map(|mut a| {
                            a.record_sample(&snap);
                            !a.tech_probed && a.samples >= 3 && cur_pid > 0
                        })
                        .unwrap_or(false);
                    if need_tech {
                        let tech = crate::game_tech::inspect_running_process_tech(cur_pid);
                        if let Ok(mut a) = acc_s.lock() {
                            a.tech_probed = true;
                            if tech.graphics_api.is_some() {
                                a.graphics_api = tech.graphics_api;
                            }
                            if !tech.tech_tags.is_empty() {
                                a.detected_tech = tech.tech_tags;
                            }
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_secs(3));
                })
                .ok();
        }

        #[cfg(target_os = "windows")]
        {
            let cfg_bg = Arc::clone(&settings);
            let game_bg = Arc::clone(&game_running);
            let ui_bg = Arc::clone(&ui_overlay_active);
            let fps_bg = Arc::clone(&fps_tracker);
            let tel_bg = Arc::clone(&telemetry);
            std::thread::Builder::new()
                .name("primestation-diag-hud".into())
                .spawn(move || {
                    win32_diag_hud::run_diag_hud_thread(cfg_bg, game_bg, ui_bg, tel_bg, fps_bg);
                })
                .ok();
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = telemetry;
        }

        Self {
            settings,
            game_running,
            ui_overlay_active,
            active_game_pid,
            fps_tracker,
            session_hw,
        }
    }

    pub fn set_ui_overlay_active(&self, active: bool) {
        self.ui_overlay_active.store(active, Ordering::SeqCst);
    }

    pub fn apply_settings(
        &self,
        next: DiagnosticOverlaySettings,
        telemetry: &TelemetryMonitor,
    ) {
        let game_on = self.game_running.load(Ordering::Relaxed);
        let should_show = next.enabled && (next.visibility != "in_game_only" || game_on);
        telemetry.set_diagnostic_hud(should_show, next.refresh_ms);
        // Always keep ETW FPS tracking active while a game runs so per-game Avg / 1% / 0.1% Lows record automatically!
        self.fps_tracker
            .set_active(game_on || (should_show && next.show_fps));
        if let Ok(mut lock) = self.settings.lock() {
            *lock = next;
        }
    }

    pub fn set_game_state(
        &self,
        running: bool,
        pid: Option<u32>,
        telemetry: &TelemetryMonitor,
    ) {
        self.game_running.store(running, Ordering::SeqCst);
        let p = if running { pid.unwrap_or(0) } else { 0 };
        self.active_game_pid.store(p, Ordering::Relaxed);
        self.fps_tracker.set_target_pid(p);
        if running {
            if let Ok(mut a) = self.session_hw.lock() {
                a.reset();
            }
            self.fps_tracker.begin_game_session();
        }
        if let Ok(cfg) = self.settings.lock() {
            let should_show = cfg.enabled && (cfg.visibility != "in_game_only" || running);
            telemetry.set_diagnostic_hud(should_show, cfg.refresh_ms);
            self.fps_tracker
                .set_active(running || (should_show && cfg.show_fps));
        }
    }

    pub fn finish_game_benchmark(
        &self,
    ) -> (
        Option<crate::fps_tracker::SessionBenchmarkResult>,
        SessionHardwareSummary,
    ) {
        let fps = self.fps_tracker.finish_game_session();
        let hw = self
            .session_hw
            .lock()
            .map(|mut a| a.finish())
            .unwrap_or_default();
        (fps, hw)
    }

    #[allow(dead_code)]
    pub fn get_fps_snapshot(&self) -> FpsSnapshot {
        self.fps_tracker.snapshot()
    }
}

#[cfg(target_os = "windows")]
mod win32_diag_hud {
    use super::{build_hud_document, HudDocument};
    use crate::fps_tracker::FpsTracker;
    use crate::models::DiagnosticOverlaySettings;
    use crate::system::TelemetryMonitor;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    type HWND = isize;
    type HDC = isize;
    type HBITMAP = isize;
    type HFONT = isize;
    type HGDIOBJ = isize;
    type HINSTANCE = isize;
    type LRESULT = isize;
    type WPARAM = usize;
    type LPARAM = isize;
    type BOOL = i32;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

    const SW_HIDE: i32 = 0;
    const HWND_TOPMOST: HWND = -1;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const ULW_ALPHA: u32 = 0x0000_0002;
    const AC_SRC_OVER: u8 = 0x00;
    const AC_SRC_ALPHA: u8 = 0x01;
    const DIB_RGB_COLORS: u32 = 0;
    const BI_RGB: u32 = 0;
    const TRANSPARENT: i32 = 1;
    const FW_BOLD: i32 = 700;
    const FW_SEMIBOLD: i32 = 600;
    const ANTIALIASED_QUALITY: u32 = 4;
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const PM_REMOVE: u32 = 0x0001;

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct SIZE {
        cx: i32,
        cy: i32,
    }

    #[repr(C)]
    struct WNDCLASSEXW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINSTANCE,
        h_icon: isize,
        h_cursor: isize,
        h_br_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: isize,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MSG {
        hwnd: HWND,
        message: u32,
        w_param: WPARAM,
        l_param: LPARAM,
        time: u32,
        pt: POINT,
    }

    #[repr(C)]
    struct BLENDFUNCTION {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }

    #[repr(C)]
    struct BITMAPINFOHEADER {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BITMAPINFO {
        bmi_header: BITMAPINFOHEADER,
        bmi_colors: [u32; 1],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
        fn CreateWindowExW(
            dwExStyle: u32,
            lpClassName: *const u16,
            lpWindowName: *const u16,
            dwStyle: u32,
            x: i32,
            y: i32,
            nWidth: i32,
            nHeight: i32,
            hWndParent: HWND,
            hMenu: isize,
            hInstance: HINSTANCE,
            lpParam: *mut c_void,
        ) -> HWND;
        fn DefWindowProcW(hWnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
        fn PeekMessageW(
            lpMsg: *mut MSG,
            hWnd: HWND,
            wMsgFilterMin: u32,
            wMsgFilterMax: u32,
            wRemoveMsg: u32,
        ) -> BOOL;
        fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
        fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
        fn SetWindowPos(
            hWnd: HWND,
            hWndInsertAfter: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            uFlags: u32,
        ) -> BOOL;
        fn UpdateLayeredWindow(
            hWnd: HWND,
            hdcDst: HDC,
            pptDst: *const POINT,
            psize: *const SIZE,
            hdcSrc: HDC,
            pptSrc: *const POINT,
            crKey: u32,
            pblend: *const BLENDFUNCTION,
            dwFlags: u32,
        ) -> BOOL;
        fn GetSystemMetrics(nIndex: i32) -> i32;
        fn GetForegroundWindow() -> HWND;
        fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut u32) -> u32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: HDC) -> HDC;
        fn DeleteDC(hdc: HDC) -> BOOL;
        fn CreateDIBSection(
            hdc: HDC,
            pbmi: *const BITMAPINFO,
            usage: u32,
            ppvBits: *mut *mut c_void,
            hSection: isize,
            offset: u32,
        ) -> HBITMAP;
        fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
        fn DeleteObject(ho: HGDIOBJ) -> BOOL;
        fn CreateFontW(
            cHeight: i32,
            cWidth: i32,
            cEscapement: i32,
            cOrientation: i32,
            cWeight: i32,
            bItalic: u32,
            bUnderline: u32,
            bStrikeOut: u32,
            iCharSet: u32,
            iOutPrecision: u32,
            iClipPrecision: u32,
            iQuality: u32,
            iPitchAndFamily: u32,
            pszFaceName: *const u16,
        ) -> HFONT;
        fn SetBkMode(hdc: HDC, mode: i32) -> i32;
        fn SetTextColor(hdc: HDC, color: u32) -> u32;
        fn TextOutW(hdc: HDC, x: i32, y: i32, lpString: *const u16, c: i32) -> BOOL;
        fn GetTextExtentPoint32W(hdc: HDC, lpString: *const u16, c: i32, psizl: *mut SIZE) -> BOOL;
    }

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn diag_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    #[inline]
    fn blend_over(dst: u32, sr: u8, sg: u8, sb: u8, sa: u8) -> u32 {
        if sa == 0 {
            return dst;
        }
        let da = (dst >> 24) & 0xFF;
        let dr = (dst >> 16) & 0xFF;
        let dg = (dst >> 8) & 0xFF;
        let db = dst & 0xFF;
        let sa_u = sa as u32;
        let inv = 255 - sa_u;
        let sr_p = (sr as u32 * sa_u + 127) / 255;
        let sg_p = (sg as u32 * sa_u + 127) / 255;
        let sb_p = (sb as u32 * sa_u + 127) / 255;
        let oa = (sa_u + (da * inv + 127) / 255).min(255);
        let or = (sr_p + (dr * inv + 127) / 255).min(255);
        let og = (sg_p + (dg * inv + 127) / 255).min(255);
        let ob = (sb_p + (db * inv + 127) / 255).min(255);
        (oa << 24) | (or << 16) | (og << 8) | ob
    }

    /// Paints an antialiased rounded rectangle with subtle 1px border into premultiplied BGRA DIB.
    fn draw_rounded_bg(
        pixels: &mut [u32],
        w: i32,
        h: i32,
        radius: i32,
        rgb: (u8, u8, u8),
        alpha: u8,
        draw_border: bool,
    ) {
        if alpha == 0 {
            return;
        }
        let r = radius.clamp(0, (w.min(h)) / 2) as f32;
        let wf = w as f32;
        let hf = h as f32;
        for y in 0..h {
            for x in 0..w {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let dx = (r - px).max(0.0).max(px - (wf - r));
                let dy = (r - py).max(0.0).max(py - (hf - r));
                let dist = (dx * dx + dy * dy).sqrt() - r;
                if dist >= 0.75 {
                    continue;
                }
                let cov = (0.75 - dist).clamp(0.0, 1.0);
                let a = ((alpha as f32) * cov).round() as u8;
                let idx = (y * w + x) as usize;
                pixels[idx] = blend_over(pixels[idx], rgb.0, rgb.1, rgb.2, a);
                if draw_border && dist > -1.35 && dist < 0.35 {
                    let b_a = (46.0 * cov).round() as u8;
                    pixels[idx] = blend_over(pixels[idx], 220, 236, 255, b_a);
                }
            }
        }
    }

    unsafe fn render_and_commit_hud(hwnd: HWND, doc: &HudDocument, position: &str) {
        if doc.lines.is_empty() {
            ShowWindow(hwnd, SW_HIDE);
            return;
        }

        let dc_main = CreateCompatibleDC(0);
        let dc_mask = CreateCompatibleDC(0);
        if dc_main == 0 || dc_mask == 0 {
            if dc_main != 0 {
                DeleteDC(dc_main);
            }
            if dc_mask != 0 {
                DeleteDC(dc_mask);
            }
            return;
        }

        let face = wide_z("Consolas");
        let font_bold = CreateFontW(
            -doc.font_px,
            0,
            0,
            0,
            FW_BOLD,
            0,
            0,
            0,
            0,
            0,
            0,
            ANTIALIASED_QUALITY,
            0,
            face.as_ptr(),
        );
        let font_reg = CreateFontW(
            -doc.font_px,
            0,
            0,
            0,
            FW_SEMIBOLD,
            0,
            0,
            0,
            0,
            0,
            0,
            ANTIALIASED_QUALITY,
            0,
            face.as_ptr(),
        );

        // Measure exact width & height of every line
        let mut max_line_w: i32 = 80;
        let mut line_widths: Vec<Vec<(Vec<u16>, i32, (u8, u8, u8), bool)>> =
            Vec::with_capacity(doc.lines.len());

        let old_m_font = SelectObject(dc_mask, font_bold);
        for line in &doc.lines {
            let mut row_w = 0i32;
            let mut row_spans = Vec::with_capacity(line.spans.len());
            for span in &line.spans {
                SelectObject(dc_mask, if span.bold { font_bold } else { font_reg });
                let u16s: Vec<u16> = span.text.encode_utf16().collect();
                let mut sz = SIZE::default();
                if !u16s.is_empty() {
                    GetTextExtentPoint32W(dc_mask, u16s.as_ptr(), u16s.len() as i32, &mut sz);
                }
                row_w += sz.cx;
                row_spans.push((u16s, sz.cx, span.rgb, span.bold));
            }
            if row_w > max_line_w {
                max_line_w = row_w;
            }
            line_widths.push(row_spans);
        }

        let width = (max_line_w + doc.pad_x * 2 + 4).clamp(100, 1800);
        let height = (doc.lines.len() as i32 * doc.line_h + doc.pad_y * 2 + 2).clamp(28, 1200);

        let make_dib = |dc: HDC| -> (HBITMAP, *mut u32) {
            let bmi = BITMAPINFO {
                bmi_header: BITMAPINFOHEADER {
                    bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    bi_width: width,
                    bi_height: -height,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: BI_RGB,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0],
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
            (hbmp, bits as *mut u32)
        };

        let (hbmp_main, ptr_main) = make_dib(dc_main);
        let (hbmp_mask, ptr_mask) = make_dib(dc_mask);
        if hbmp_main == 0 || ptr_main.is_null() || hbmp_mask == 0 || ptr_mask.is_null() {
            SelectObject(dc_mask, old_m_font);
            if hbmp_main != 0 {
                DeleteObject(hbmp_main);
            }
            if hbmp_mask != 0 {
                DeleteObject(hbmp_mask);
            }
            DeleteObject(font_bold);
            DeleteObject(font_reg);
            DeleteDC(dc_main);
            DeleteDC(dc_mask);
            return;
        }

        let old_main_bmp = SelectObject(dc_main, hbmp_main);
        let old_mask_bmp = SelectObject(dc_mask, hbmp_mask);

        let main_pixels =
            std::slice::from_raw_parts_mut(ptr_main, (width * height) as usize);
        let mask_pixels =
            std::slice::from_raw_parts_mut(ptr_mask, (width * height) as usize);
        main_pixels.fill(0);

        draw_rounded_bg(
            main_pixels,
            width,
            height,
            doc.radius,
            doc.bg_rgb,
            doc.bg_alpha,
            doc.draw_border,
        );

        SetBkMode(dc_mask, TRANSPARENT);
        SetTextColor(dc_mask, 0x00FF_FFFF); // Pure white onto black scratch DIB -> coverage mask!

        // Draw each span into the scratch coverage DIB, then composite crisp 1px shadow + colored glyph
        let text_y_off = ((doc.line_h - doc.font_px) / 2).max(0);
        for (row_idx, row_spans) in line_widths.iter().enumerate() {
            let y0 = doc.pad_y + row_idx as i32 * doc.line_h;
            let y_text = y0 + text_y_off;
            let mut x_cur = doc.pad_x;
            for (u16s, span_w, rgb, is_bold) in row_spans {
                if u16s.is_empty() || *span_w <= 0 {
                    continue;
                }
                let rx0 = (x_cur - 1).max(0);
                let ry0 = (y0 - 1).max(0);
                let rx1 = (x_cur + *span_w + 3).min(width);
                let ry1 = (y0 + doc.line_h + 2).min(height);

                for y in ry0..ry1 {
                    let row_off = (y * width) as usize;
                    for x in rx0..rx1 {
                        mask_pixels[row_off + x as usize] = 0;
                    }
                }

                SelectObject(dc_mask, if *is_bold { font_bold } else { font_reg });
                TextOutW(dc_mask, x_cur, y_text, u16s.as_ptr(), u16s.len() as i32);

                // Pass 1: crisp dark outline / drop shadow (+1px, +1px) for 100% legibility at 0% bg opacity
                for y in ry0..ry1 {
                    let row_off = (y * width) as usize;
                    for x in rx0..rx1 {
                        let px = mask_pixels[row_off + x as usize];
                        let cov = ((px >> 16) & 0xFF).max((px >> 8) & 0xFF).max(px & 0xFF) as u8;
                        if cov == 0 {
                            continue;
                        }
                        let sh_a = ((cov as u32 * 215) / 255) as u8;
                        let sx = x + 1;
                        let sy = y + 1;
                        if sx < width && sy < height {
                            let sidx = (sy * width + sx) as usize;
                            main_pixels[sidx] = blend_over(main_pixels[sidx], 0, 0, 0, sh_a);
                        }
                    }
                }
                // Pass 2: antialiased foreground glyph color
                for y in ry0..ry1 {
                    let row_off = (y * width) as usize;
                    for x in rx0..rx1 {
                        let px = mask_pixels[row_off + x as usize];
                        let cov = ((px >> 16) & 0xFF).max((px >> 8) & 0xFF).max(px & 0xFF) as u8;
                        if cov == 0 {
                            continue;
                        }
                        let idx = row_off + x as usize;
                        main_pixels[idx] = blend_over(main_pixels[idx], rgb.0, rgb.1, rgb.2, cov);
                    }
                }

                x_cur += *span_w;
            }
        }

        let scr_w = GetSystemMetrics(SM_CXSCREEN).max(640);
        let scr_h = GetSystemMetrics(SM_CYSCREEN).max(480);
        let margin = 18;
        let (dst_x, dst_y) = match position {
            "top_right" => ((scr_w - width - margin).max(margin), margin),
            "top_center" => (((scr_w - width) / 2).max(margin), margin),
            "bottom_left" => (margin, (scr_h - height - margin).max(margin)),
            "bottom_right" => (
                (scr_w - width - margin).max(margin),
                (scr_h - height - margin).max(margin),
            ),
            _ => (margin, margin), // top_left default
        };

        let pt_dst = POINT { x: dst_x, y: dst_y };
        let sz = SIZE {
            cx: width,
            cy: height,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            blend_op: AC_SRC_OVER,
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: AC_SRC_ALPHA,
        };

        UpdateLayeredWindow(hwnd, 0, &pt_dst, &sz, dc_main, &pt_src, 0, &blend, ULW_ALPHA);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            dst_x,
            dst_y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );

        SelectObject(dc_main, old_main_bmp);
        SelectObject(dc_mask, old_mask_bmp);
        SelectObject(dc_mask, old_m_font);
        DeleteObject(hbmp_main);
        DeleteObject(hbmp_mask);
        DeleteObject(font_bold);
        DeleteObject(font_reg);
        DeleteDC(dc_main);
        DeleteDC(dc_mask);
    }

    pub fn run_diag_hud_thread(
        settings: Arc<Mutex<DiagnosticOverlaySettings>>,
        game_running: Arc<AtomicBool>,
        ui_overlay_active: Arc<AtomicBool>,
        telemetry: Arc<TelemetryMonitor>,
        fps_tracker: Arc<FpsTracker>,
    ) {
        let my_pid = std::process::id();
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let cls = wide_z("PrimeStationDiagHudOverlay");
            let wc = WNDCLASSEXW {
                cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfn_wnd_proc: diag_wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: 0,
                h_cursor: 0,
                h_br_background: 0,
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: cls.as_ptr(),
                h_icon_sm: 0,
            };
            RegisterClassExW(&wc);

            let empty = wide_z("");
            let ex = WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TRANSPARENT
                | WS_EX_LAYERED;
            let hwnd = CreateWindowExW(
                ex,
                cls.as_ptr(),
                empty.as_ptr(),
                WS_POPUP,
                18,
                18,
                320,
                160,
                0,
                0,
                hinst,
                std::ptr::null_mut(),
            );
            if hwnd == 0 {
                return;
            }
            ShowWindow(hwnd, SW_HIDE);

            let mut was_visible = false;
            let mut last_draw = Instant::now() - Duration::from_secs(10);

            loop {
                // Drain any pending window messages without blocking
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let cfg = settings
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let is_game = game_running.load(Ordering::Relaxed);
                let in_ui = ui_overlay_active.load(Ordering::Relaxed);
                let fg = GetForegroundWindow();
                let mut fg_pid: u32 = 0;
                if fg != 0 {
                    GetWindowThreadProcessId(fg, &mut fg_pid);
                }
                let primestation_focused = fg_pid == my_pid;
                // Strictly display Diagnostic FPS Overlay ONLY while a game is running AND we are actually
                // inside the game (immediately hidden on PrimeStation Dashboard, Settings, or Overlay!).
                let should_show = cfg.enabled && is_game && !in_ui && !primestation_focused;

                if !should_show {
                    if was_visible {
                        ShowWindow(hwnd, SW_HIDE);
                        was_visible = false;
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }

                let refresh = Duration::from_millis(cfg.refresh_ms.clamp(250, 2000) as u64);
                if !was_visible || last_draw.elapsed() >= refresh {
                    let tel = telemetry.snapshot();
                    let fps = fps_tracker.snapshot();
                    let doc = build_hud_document(&cfg, &tel, &fps);
                    render_and_commit_hud(hwnd, &doc, &cfg.position);
                    was_visible = true;
                    last_draw = Instant::now();
                }

                std::thread::sleep(Duration::from_millis(80));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_telemetry() -> HardwareTelemetry {
        HardwareTelemetry {
            cpu_usage_percent: 42.5,
            cpu_temp_c: Some(61.0),
            cpu_clock_mhz: Some(4350),
            cpu_boost_clock_mhz: Some(4450),
            cpu_core_clocks_mhz: vec![4450; 16],
            cpu_core_usages: vec![30.0; 16],
            gpu_name: Some("NVIDIA GeForce RTX 4080".into()),
            gpu_temp_c: Some(58.0),
            gpu_usage_percent: Some(92.0),
            gpu_clock_mhz: Some(2610),
            gpu_mem_clock_mhz: Some(11200),
            gpu_fan_rpm: Some(1480),
            gpu_fan_percent: Some(48),
            gpu_power_w: Some(245.0),
            gpu_vram_used_mb: Some(6420),
            gpu_vram_total_mb: Some(16384),
            ram_used_gb: 14.2,
            ram_total_gb: 32.0,
            ..Default::default()
        }
    }

    #[test]
    fn renders_discreet_normal_and_detailed_hud_modes_accurately() {
        let tel = sample_telemetry();
        let fps = FpsSnapshot {
            fps: Some(120),
            frametime_ms: Some(8.3),
            low_1_fps: Some(96),
            low_01_fps: Some(74),
            min_fps: Some(98),
            avg_fps: Some(118),
            max_fps: Some(144),
        };

        // 1. Discreet horizontal single-line bar
        let mut cfg = DiagnosticOverlaySettings::default();
        cfg.enabled = true;
        cfg.mode = "discreet".into();
        cfg.discreet_layout = "horizontal".into();
        cfg.bg_opacity = 78;
        let d1 = build_hud_document(&cfg, &tel, &fps);
        assert!(d1.is_discreet);
        assert_eq!(d1.lines.len(), 1);
        let text1: String = d1.lines[0].spans.iter().map(|s| s.text.as_str()).collect();
        assert!(text1.contains("120"));
        assert!(text1.contains("1%:96"));
        assert!(text1.contains("0.1%:74"));
        assert!(text1.contains("6420/16384MB"));

        // 2. Normal RivaTuner mode
        cfg.mode = "normal".into();
        let d2 = build_hud_document(&cfg, &tel, &fps);
        assert!(d2.lines.len() >= 8);
        let all2: String = d2
            .lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.text.as_str()))
            .collect();
        assert!(all2.contains("RTX 4080"));
        assert!(all2.contains("6420 / 16384 MB"));
        assert!(all2.contains("120 FPS"));
        assert!(all2.contains("1% Low"));
        assert!(all2.contains("96 FPS"));
        assert!(all2.contains("0.1% Low"));
        assert!(all2.contains("74 FPS"));

        // 3. Detailed FPS Monitor mode with 16-thread 2-column per-core rows
        cfg.mode = "detailed".into();
        cfg.show_cpu_per_core = true;
        cfg.show_gpu_mem_clock = true;
        let d3 = build_hud_document(&cfg, &tel, &fps);
        let all3: String = d3
            .lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.text.as_str()))
            .collect();
        assert!(all3.contains("min"));
        assert!(all3.contains("CPU 16"));
        assert!(all3.contains("11200 MHz"));
    }
}
