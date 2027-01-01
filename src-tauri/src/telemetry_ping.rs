//! Lightweight, privacy-respecting anonymous startup & hardware heartbeat client.
//!
//! Sends a single deduplicated `installId` (random UUID v4 generated once per install) plus
//! aggregated hardware specifications (CPU, GPU, VRAM, RAM, display resolution/Hz, controller type)
//! and app version/language on launch & periodic heartbeat — ZERO personal data (no usernames,
//! no hostnames, no game titles, no file paths). Respects `settings.usage_analytics_enabled`.

use crate::AppState;
use reqwest::Client;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const ANALYTICS_ENDPOINT: &str = "https://primestation.ad1k4h.com/api/ping";

fn detect_os_label() -> String {
    let name = sysinfo::System::name().unwrap_or_else(|| std::env::consts::OS.to_string());
    let ver = sysinfo::System::os_version().unwrap_or_default();
    if ver.is_empty() {
        name
    } else {
        format!("{} {}", name, ver)
    }
}

fn collect_payload(app: &AppHandle, event: &str) -> Option<serde_json::Value> {
    let state = app.try_state::<AppState>()?;
    let (enabled, install_id, lang, ui_scale, vault_on, portal_on, dvr_on, trophies_on, oled_on) =
        state
            .settings
            .lock()
            .ok()
            .map(|s| {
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
            if low.contains("nvidia") || low.contains("geforce") || low.contains("rtx") || low.contains("gtx") {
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
        .map(|mb| ((mb as f64 / 1024.0) * 10.0).round() / 10.0);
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

    Some(serde_json::json!({
        "installId": install_id,
        "event": event,
        "version": env!("CARGO_PKG_VERSION"),
        "language": lang,
        "os": detect_os_label(),
        "cpu": sys_info.cpu_brand,
        "cpuCores": cpu_cores,
        "gpu": gpu_name,
        "gpuVendor": gpu_vendor,
        "gpuVramGb": gpu_vram_gb,
        "ramGb": ram_gb,
        "resolution": final_res,
        "refreshHz": refresh_hz,
        "controllerType": if ctrl.connected { ctrl.controller_type } else { "none".to_string() },
        "gamesCount": games_count,
        "features": {
            "saveVault": vault_on,
            "webPortal": portal_on,
            "dvr": dvr_on,
            "trophies": trophies_on,
            "oled": oled_on,
            "uiScale": ui_scale,
        }
    }))
}

async fn send_ping(client: &Client, payload: serde_json::Value) {
    let _ = client
        .post(ANALYTICS_ENDPOINT)
        .header("User-Agent", format!("PrimeStation/{}", env!("CARGO_PKG_VERSION")))
        .json(&payload)
        .send()
        .await;
}

/// Spawns the non-blocking startup ping (after 5s settle) + periodic 15-minute active heartbeat.
pub fn start_activity_ping_worker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Ok(client) = Client::builder().timeout(Duration::from_secs(8)).build() else {
            return;
        };
        // Brief settle so GPU/display/controller hardware probes are warm before first launch ping
        tokio::time::sleep(Duration::from_secs(5)).await;
        if let Some(payload) = tauri::async_runtime::spawn_blocking({
            let a = app.clone();
            move || collect_payload(&a, "launch")
        })
        .await
        .ok()
        .flatten()
        {
            send_ping(&client, payload).await;
        }

        // Periodic heartbeat every 15 minutes while app stays open
        loop {
            tokio::time::sleep(Duration::from_secs(15 * 60)).await;
            if let Some(payload) = tauri::async_runtime::spawn_blocking({
                let a = app.clone();
                move || collect_payload(&a, "heartbeat")
            })
            .await
            .ok()
            .flatten()
            {
                send_ping(&client, payload).await;
            }
        }
    });
}
