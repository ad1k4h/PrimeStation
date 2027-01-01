//! Lightweight, zero-backend anonymous startup & live activity heartbeat client.
//!
//! - Uses a persistent random `installId` (UUID v4) so every PC is counted once (deduplicated).
//! - Sends a compact `GET https://primestation.ad1k4h.com/ping?...` request so plain Nginx
//!   `access_log` records every launch & 60s heartbeat into `/stats/events.log` (returning 204)
//!   with ZERO server daemon, ZERO PHP, ZERO Node, and ZERO Cloudflare.
//! - Automatically retries if temporarily unreachable and never blocks or slows down the UI.

use crate::AppState;
use reqwest::Client;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const ANALYTICS_ENDPOINT: &str = "https://primestation.ad1k4h.com/ping";

fn detect_os_label() -> String {
    let name = sysinfo::System::name().unwrap_or_else(|| std::env::consts::OS.to_string());
    let ver = sysinfo::System::os_version().unwrap_or_default();
    if ver.is_empty() {
        name
    } else {
        format!("{} {}", name, ver)
    }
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
    let (enabled, install_id, lang, ui_scale, vault_on, portal_on, dvr_on, trophies_on, oled_on) =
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
            )
        })?;

    if !enabled || install_id.trim().is_empty() {
        return None;
    }

    let tel = state.telemetry.snapshot();
    let sys_info = crate::system::get_system_info();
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
            String::new()
        };
        (res, dm.current_refresh_hz)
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
    let ram_gb = sys_info.total_memory_gb.round() as u32;
    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);
    let final_res = if !resolution.is_empty() {
        resolution
    } else if sys_info.display_width > 0 && sys_info.display_height > 0 {
        format!("{}x{}", sys_info.display_width, sys_info.display_height)
    } else {
        String::new()
    };

    let mut feats: Vec<&str> = Vec::new();
    if vault_on { feats.push("v"); }
    if portal_on { feats.push("w"); }
    if dvr_on { feats.push("d"); }
    if trophies_on { feats.push("t"); }
    if oled_on { feats.push("o"); }

    Some(vec![
        ("id", trim_len(&install_id, 64)),
        ("evt", event.to_string()),
        ("ig", if in_game { "1".to_string() } else { "0".to_string() }),
        ("v", env!("CARGO_PKG_VERSION").to_string()),
        ("l", trim_len(&lang, 8)),
        ("os", trim_len(&detect_os_label(), 48)),
        ("cpu", trim_len(&sys_info.cpu_brand, 72)),
        ("cc", cpu_cores.to_string()),
        ("gpu", trim_len(&gpu_name, 72)),
        ("gv", trim_len(&gpu_vendor, 16)),
        ("vr", gpu_vram_gb),
        ("ram", ram_gb.to_string()),
        ("res", trim_len(&final_res, 24)),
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

async fn send_ping(client: &Client, params: Vec<(&'static str, String)>) -> bool {
    match client
        .get(ANALYTICS_ENDPOINT)
        .query(&params)
        .header(
            "User-Agent",
            format!("PrimeStation/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
    {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

/// Spawns the resilient startup ping (with automatic retry if unreachable!) + 60-second live heartbeat.
pub fn start_activity_ping_worker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Ok(client) = Client::builder().timeout(Duration::from_secs(8)).build() else {
            return;
        };

        // Brief settle so GPU/display/controller hardware probes are warm before first launch ping
        tokio::time::sleep(Duration::from_secs(5)).await;

        let mut launch_acked = false;
        let mut retry_delay_secs: u64 = 30;

        loop {
            let ev = if launch_acked { "hb" } else { "launch" };
            let params_opt = tauri::async_runtime::spawn_blocking({
                let a = app.clone();
                move || collect_query_params(&a, ev)
            })
            .await
            .ok()
            .flatten();

            if let Some(params) = params_opt {
                if send_ping(&client, params).await {
                    launch_acked = true;
                    retry_delay_secs = 60;
                } else if !launch_acked {
                    // Server temporarily unreachable — back off smoothly up to 120s and retry silently!
                    retry_delay_secs = (retry_delay_secs * 2).min(120);
                }
            }

            let wait = if launch_acked { 60 } else { retry_delay_secs };
            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
    });
}
