//! Lightweight, zero-backend anonymous startup & 2-minute live activity heartbeat client.
//!
//! - Uses the immutable machine UUID (`install_id.txt`) that NEVER changes across auto-updates.
//! - Sends a compact `GET https://primestation.ad1k4h.com/ping?...` on startup (`evt=launch`)
//!   and every 2 minutes (120s) while running (`evt=hb`), recorded directly by Nginx `access_log`
//!   into `/stats/events.log` (`204 No Content`).
//! - Uses fresh HTTP/1.1 non-pooled connections so Nginx's 65s keepalive timeout never causes
//!   stale-socket drops between 2-minute heartbeats, and retries cleanly on transient errors.

use crate::AppState;
use once_cell::sync::OnceCell;
use reqwest::Client;
use std::time::Duration;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
use tauri::{AppHandle, Manager};

const ANALYTICS_ENDPOINT: &str = "https://primestation.ad1k4h.com/ping";
const HEARTBEAT_INTERVAL_SECS: u64 = 120;

static STATIC_HW_CACHE: OnceCell<(String, u32, String)> = OnceCell::new();

fn detect_os_label() -> String {
    let name = System::name().unwrap_or_else(|| std::env::consts::OS.to_string());
    let ver = System::os_version().unwrap_or_default();
    if ver.is_empty() {
        name
    } else {
        format!("{} {}", name, ver)
    }
}

/// One-time lightweight CPU brand + RAM + OS probe (NEVER calls `System::new_all()` per ping!).
fn cached_static_hw() -> &'static (String, u32, String) {
    STATIC_HW_CACHE.get_or_init(|| {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        sys.refresh_memory();
        let cpu = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown CPU".to_string());
        let ram_gb = ((sys.total_memory() as f64) / (1024.0 * 1024.0 * 1024.0)).round() as u32;
        let os = detect_os_label();
        (cpu, ram_gb, os)
    })
}

fn trim_len(s: &str, max: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= max {
        t.to_string()
    } else {
        t.chars().take(max).collect()
    }
}

fn collect_query_params(app: &AppHandle, event: &str) -> Option<Vec<(&'static str, String)>> {
    let state = app.try_state::<AppState>()?;
    let (enabled, raw_id, lang, ui_scale, vault_on, portal_on, dvr_on, trophies_on, oled_on, appletv_on) =
        state.settings.lock().ok().map(|s| {
            (
                s.usage_analytics_enabled,
                s.install_id.clone(),
                s.language.clone(),
                s.appearance.ui_scale.clone(),
                s.save_vault.enabled,
                s.web_portal.enabled,
                s.capture.instant_replay_enabled,
                s.trophies.enabled,
                s.oled_protection.enabled,
                s.apple_tv_stream.enabled,
            )
        })?;

    if !enabled {
        return None;
    }

    // Always resolve from permanent `install_id.txt` so it is guaranteed non-empty and immutable across updates!
    let install_id = state.storage.ensure_persistent_install_id(Some(&raw_id));

    let tel = state.telemetry.snapshot();
    let (cached_cpu, cached_ram_gb, cached_os) = cached_static_hw();
    let ctrl = state.dualsense.get_status();
    let in_game = state.launcher.get_running().is_some();
    let games_count = state
        .games
        .lock()
        .map(|g| g.iter().filter(|x| !x.hidden).count())
        .unwrap_or(0);

    let (resolution, refresh_hz) = {
        let dm = crate::display::get_display_modes();
        let res = if dm.current_width > 0 && dm.current_height > 0 {
            format!("{}x{}", dm.current_width, dm.current_height)
        } else {
            let (dw, dh) = crate::capture::detect_primary_monitor_dims();
            format!("{}x{}", dw, dh)
        };
        (res, dm.current_refresh_hz)
    };

    let cpu_brand = cached_cpu.as_str();
    let ram_gb = if tel.ram_total_gb > 0.5 {
        tel.ram_total_gb.round() as u32
    } else {
        *cached_ram_gb
    };

    let gpu_name = tel
        .gpu_name
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_default();
    let gpu_vendor = tel
        .gpu_vendor
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            let low = gpu_name.to_lowercase();
            if low.contains("nvidia")
                || low.contains("geforce")
                || low.contains("rtx")
                || low.contains("gtx")
            {
                "NVIDIA".to_string()
            } else if low.contains("amd") || low.contains("radeon") {
                "AMD".to_string()
            } else if low.contains("intel") || low.contains("arc") {
                "Intel".to_string()
            } else {
                "Other".to_string()
            }
        });
    let gpu_vram_gb = tel
        .gpu_vram_total_mb
        .map(|mb| format!("{:.1}", (mb as f64) / 1024.0))
        .unwrap_or_default();
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);

    let mut feats: Vec<&str> = Vec::new();
    if vault_on { feats.push("v"); }
    if portal_on { feats.push("w"); }
    if dvr_on { feats.push("d"); }
    if trophies_on { feats.push("t"); }
    if oled_on { feats.push("o"); }
    if appletv_on { feats.push("a"); }

    Some(vec![
        ("id", trim_len(&install_id, 64)),
        ("evt", event.to_string()),
        ("ig", if in_game { "1".to_string() } else { "0".to_string() }),
        ("v", env!("CARGO_PKG_VERSION").to_string()),
        ("l", trim_len(&lang, 8)),
        ("os", trim_len(cached_os, 48)),
        ("cpu", trim_len(cpu_brand, 72)),
        ("cc", cpu_cores.to_string()),
        ("gpu", trim_len(&gpu_name, 72)),
        ("gv", trim_len(&gpu_vendor, 16)),
        ("vr", gpu_vram_gb),
        ("ram", ram_gb.to_string()),
        ("res", trim_len(&resolution, 24)),
        ("hz", refresh_hz.to_string()),
        (
            "ct",
            if ctrl.connected {
                trim_len(&ctrl.controller_type, 24)
            } else {
                "none".to_string()
            },
        ),
        ("gc", games_count.to_string()),
        ("f", feats.join(",")),
        ("sc", trim_len(&ui_scale, 16)),
    ])
}

async fn send_ping(client: &Client, params: Vec<(&'static str, String)>, event: &str) -> bool {
    match client
        .get(ANALYTICS_ENDPOINT)
        .query(&params)
        .header(
            "User-Agent",
            format!("PrimeStation/{}", env!("CARGO_PKG_VERSION")),
        )
        .header("Connection", "close")
        .header("Cache-Control", "no-cache")
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let ok = resp.status().is_success();
            if event == "launch" {
                crate::logger::info(
                    "telemetry",
                    &format!("Startup usage ping HTTP {}", status),
                );
            } else if !ok {
                crate::logger::warn(
                    "telemetry",
                    &format!("2-min heartbeat ping returned HTTP {}", status),
                );
            }
            ok
        }
        Err(e) => {
            crate::logger::warn(
                "telemetry",
                &format!("Usage {} ping failed (will retry): {}", event, e),
            );
            false
        }
    }
}

/// Spawns the resilient startup ping (2s settle + auto-retry) + continuous 2-minute (120s) heartbeat!
pub fn start_activity_ping_worker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();

        let client = match Client::builder()
            .timeout(Duration::from_secs(12))
            .connect_timeout(Duration::from_secs(8))
            .pool_max_idle_per_host(0)
            .http1_only()
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                crate::logger::error(
                    "telemetry",
                    &format!("Failed to build telemetry HTTP client: {}", e),
                );
                return;
            }
        };

        // Brief 2s settle so initial GPU/display/controller probes populate cleanly
        tokio::time::sleep(Duration::from_secs(2)).await;

        let mut launch_acked = false;
        let mut retry_delay_secs: u64 = 15;

        loop {
            let ev = if launch_acked { "hb" } else { "launch" };
            let params_opt = tauri::async_runtime::spawn_blocking({
                let a = app.clone();
                move || collect_query_params(&a, ev)
            })
            .await
            .ok()
            .flatten();

            let wait = if let Some(params) = params_opt {
                if send_ping(&client, params, ev).await {
                    launch_acked = true;
                    retry_delay_secs = 20;
                    HEARTBEAT_INTERVAL_SECS
                } else if !launch_acked {
                    let cur = retry_delay_secs;
                    retry_delay_secs = (retry_delay_secs * 2).min(60);
                    cur
                } else {
                    // Heartbeat failed transiently -> retry in 20s instead of waiting 2 full minutes!
                    20
                }
            } else {
                // Analytics disabled in settings -> re-check quietly every 2 minutes
                HEARTBEAT_INTERVAL_SECS
            };

            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
    });
}
