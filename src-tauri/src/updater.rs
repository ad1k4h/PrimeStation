use crate::models::UpdateInfo;
use futures_util::StreamExt;
use reqwest::Client;
use semver::Version;
use serde_json::Value;
use std::fs::File;
use std::io::Write;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const REPO_OWNER: &str = "ad1k4h";
const REPO_NAME: &str = "PrimeStation";

pub async fn check_github_update(github_token: &str) -> Result<UpdateInfo, String> {
    let current_ver_str = env!("CARGO_PKG_VERSION").to_string();
    let url = format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        REPO_OWNER, REPO_NAME
    );

    let client = Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("PrimeStation-Updater/1.0.0")
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client
        .get(&url)
        .header("Accept", "application/vnd.github+json");
    if !github_token.trim().is_empty() {
        req = req.bearer_auth(github_token.trim());
    }

    let resp = req.send().await.map_err(|e| format!("Network error: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Ok(UpdateInfo {
            current_version: current_ver_str.clone(),
            latest_version: current_ver_str,
            update_available: false,
            release_name: "No published releases yet".into(),
            release_notes: String::new(),
            published_at: String::new(),
            download_url: None,
            asset_name: None,
            asset_size: 0,
            html_url: format!("https://github.com/{}/{}/releases", REPO_OWNER, REPO_NAME),
        });
    }

    if !resp.status().is_success() {
        return Err(format!("GitHub API returned HTTP {}", resp.status()));
    }

    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let tag_name = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&current_ver_str)
        .trim_start_matches('v')
        .to_string();

    let current_semver = Version::parse(&current_ver_str).unwrap_or_else(|_| Version::new(0, 1, 0));
    let latest_semver = Version::parse(&tag_name).unwrap_or_else(|_| current_semver.clone());
    let update_available = latest_semver > current_semver;

    // Select Windows x64 NSIS (.exe) installer preferentially, then MSI
    let mut download_url: Option<String> = None;
    let mut asset_name: Option<String> = None;
    let mut asset_size: u64 = 0;

    if let Some(assets) = json.get("assets").and_then(|v| v.as_array()) {
        let pick = assets
            .iter()
            .find(|a| {
                let n = a
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_lowercase();
                n.ends_with(".exe") && (n.contains("setup") || n.contains("x64"))
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let n = a
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    n.ends_with(".exe") || n.ends_with(".msi")
                })
            });

        if let Some(asset) = pick {
            download_url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            asset_name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            asset_size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        }
    }

    Ok(UpdateInfo {
        current_version: current_ver_str,
        latest_version: tag_name,
        update_available,
        release_name: json
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("PrimeStation Update")
            .to_string(),
        release_notes: json
            .get("body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        published_at: json
            .get("published_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        download_url,
        asset_name,
        asset_size,
        html_url: json
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://github.com/ad1k4h/PrimeStation/releases")
            .to_string(),
    })
}

pub async fn download_and_install_update(
    app: &AppHandle,
    download_url: &str,
    asset_name: &str,
    github_token: &str,
) -> Result<String, String> {
    let client = Client::builder()
        .user_agent("PrimeStation-Updater/1.0.0")
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client.get(download_url);
    if !github_token.trim().is_empty() {
        req = req.bearer_auth(github_token.trim());
    }

    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Download failed with HTTP {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let temp_path = std::env::temp_dir().join(asset_name);
    let mut file = File::create(&temp_path).map_err(|e| e.to_string())?;

    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();
    let mut last_percent: u8 = 0;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        downloaded += bytes.len() as u64;
        if total > 0 {
            let pct = ((downloaded as f64 / total as f64) * 100.0).min(100.0) as u8;
            if pct != last_percent {
                last_percent = pct;
                let _ = app.emit("update-download-progress", pct);
            }
        }
    }
    let _ = app.emit("update-download-progress", 100u8);
    drop(file);

    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new(&temp_path);
        // NSIS silent update + auto-relaunch on Windows
        if asset_name.to_lowercase().ends_with(".exe") {
            cmd.arg("/S");
        }
        cmd.spawn().map_err(|e| e.to_string())?;
        app.exit(0);
    }

    Ok(temp_path.to_string_lossy().to_string())
}
