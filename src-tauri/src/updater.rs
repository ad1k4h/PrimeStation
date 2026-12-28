use crate::models::UpdateInfo;
use chrono::DateTime;
use futures_util::StreamExt;
use once_cell::sync::Lazy;
use reqwest::Client;
use semver::Version;
use serde_json::Value;
use std::fs::File;
use std::io::Write;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

static UPDATE_ETAG_CACHE: Lazy<Mutex<Option<(String, String, UpdateInfo)>>> =
    Lazy::new(|| Mutex::new(None));

const REPO_OWNER: &str = "ad1k4h";
const REPO_NAME: &str = "PrimeStation";
const BUILD_NUMBER_STR: &str = env!("PRIMESTATION_BUILD_NUMBER");
const BUILD_SHA: &str = env!("PRIMESTATION_BUILD_SHA");
const BUILD_EPOCH_STR: &str = env!("PRIMESTATION_BUILD_EPOCH");

fn extract_build_number(release: &Value) -> u64 {
    if let Some(body) = release.get("body").and_then(|v| v.as_str()) {
        if let Some(pos) = body.find("[build-num:") {
            let rest = &body[pos + 11..];
            if let Some(end) = rest.find(']') {
                if let Ok(n) = rest[..end].trim().parse::<u64>() {
                    return n;
                }
            }
        }
    }
    if let Some(name) = release.get("name").and_then(|v| v.as_str()) {
        if let Some(pos) = name.find("Build #") {
            let digits: String = name[pos + 7..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(n) = digits.parse::<u64>() {
                return n;
            }
        }
    }
    0
}

fn extract_build_sha(release: &Value) -> String {
    if let Some(body) = release.get("body").and_then(|v| v.as_str()) {
        if let Some(pos) = body.find("[build:") {
            let rest = &body[pos + 7..];
            if let Some(end) = rest.find(']') {
                let sha = rest[..end].trim();
                if !sha.is_empty() {
                    return sha.chars().take(7).collect();
                }
            }
        }
    }
    if let Some(commit) = release.get("target_commitish").and_then(|v| v.as_str()) {
        if commit.len() >= 7 && commit.chars().all(|c| c.is_ascii_hexdigit()) {
            return commit.chars().take(7).collect();
        }
    }
    String::new()
}

pub async fn check_github_update(github_token: &str) -> Result<UpdateInfo, String> {
    let current_ver_str = env!("CARGO_PKG_VERSION").to_string();
    let current_build_number: u64 = BUILD_NUMBER_STR.parse().unwrap_or(0);
    let current_build = BUILD_SHA.to_string();
    let build_epoch: i64 = BUILD_EPOCH_STR.parse().unwrap_or(0);
    let token = github_token.trim();

    let client = Client::builder()
        .timeout(Duration::from_secs(14))
        .user_agent("PrimeStation-Updater/1.1.0")
        .build()
        .map_err(|e| e.to_string())?;

    let cached_etag = UPDATE_ETAG_CACHE.lock().ok().and_then(|g| {
        g.as_ref()
            .filter(|(tok, _, _)| tok == token)
            .map(|(_, etag, info)| (etag.clone(), info.clone()))
    });

    // Try /releases/latest first with If-None-Match ETag (HTTP 304 costs ZERO GitHub rate-limit quota!)
    let latest_url = format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        REPO_OWNER, REPO_NAME
    );
    let mut req = client
        .get(&latest_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if !token.is_empty() {
        req = req.bearer_auth(token);
    }
    if let Some((ref etag, _)) = cached_etag {
        if !etag.is_empty() {
            req = req.header("If-None-Match", etag);
        }
    }

    let resp = req.send().await.map_err(|e| format!("Network error: {}", e))?;
    let status = resp.status().as_u16();

    // 304 Not Modified -> Zero API rate limit consumed, return fresh cached UpdateInfo immediately!
    if status == 304 {
        if let Some((_, cached_info)) = cached_etag {
            return Ok(cached_info);
        }
    }

    let response_etag = resp
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_default();

    let release_json: Value = if status == 200 {
        resp.json().await.map_err(|e| e.to_string())?
    } else if status == 404 {
        // Fallback to /releases list
        let list_url = format!(
            "https://api.github.com/repos/{}/{}/releases?per_page=5",
            REPO_OWNER, REPO_NAME
        );
        let mut lreq = client
            .get(&list_url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if !token.is_empty() {
            lreq = lreq.bearer_auth(token);
        }
        let lresp = lreq.send().await.map_err(|e| format!("Network error: {}", e))?;
        if !lresp.status().is_success() {
            // Try tokenless HTML release page fallback before giving up
            if let Some(html_info) =
                check_public_release_html_fallback(&client, &current_ver_str, current_build_number, &current_build).await
            {
                return Ok(html_info);
            }
            return Ok(UpdateInfo {
                current_version: current_ver_str.clone(),
                latest_version: current_ver_str,
                current_build_number,
                latest_build_number: current_build_number,
                current_build,
                latest_build: String::new(),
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
        let arr: Vec<Value> = lresp.json().await.unwrap_or_default();
        let Some(first) = arr.into_iter().find(|r| {
            !r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false)
        }) else {
            return Ok(UpdateInfo {
                current_version: current_ver_str.clone(),
                latest_version: current_ver_str,
                current_build_number,
                latest_build_number: current_build_number,
                current_build,
                latest_build: String::new(),
                update_available: false,
                release_name: "No published releases yet".into(),
                release_notes: String::new(),
                published_at: String::new(),
                download_url: None,
                asset_name: None,
                asset_size: 0,
                html_url: format!("https://github.com/{}/{}/releases", REPO_OWNER, REPO_NAME),
            });
        };
        first
    } else if status == 403 && token.is_empty() {
        // Public repo unauthenticated GitHub API rate-limit hit -> seamless zero-rate-limit HTML release fallback!
        if let Some(html_info) =
            check_public_release_html_fallback(&client, &current_ver_str, current_build_number, &current_build).await
        {
            return Ok(html_info);
        }
        return Err("GitHub API rate limit reached. Try again shortly.".to_string());
    } else if status == 401 || status == 403 {
        // Invalid user-supplied token on a public repo -> retry completely tokenless!
        if !token.is_empty() {
            if let Some(html_info) =
                check_public_release_html_fallback(&client, &current_ver_str, current_build_number, &current_build).await
            {
                return Ok(html_info);
            }
        }
        return Err(
            "GitHub authentication failed (HTTP 401/403). Leave the GitHub token empty for public updates, or verify your token."
                .to_string(),
        );
    } else {
        return Err(format!("GitHub API returned HTTP {}", status));
    };

    let tag_name = release_json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&current_ver_str)
        .trim_start_matches('v')
        .to_string();

    let latest_build_number = extract_build_number(&release_json);
    let latest_build = extract_build_sha(&release_json);
    let published_at = release_json
        .get("published_at")
        .or_else(|| release_json.get("created_at"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    // Select Windows x64 NSIS (.exe) installer preferentially, then MSI
    let mut download_url: Option<String> = None;
    let mut asset_name: Option<String> = None;
    let mut asset_size: u64 = 0;
    let mut asset_updated_epoch: i64 = 0;

    if let Some(assets) = release_json.get("assets").and_then(|v| v.as_array()) {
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
            // CRITICAL FOR PRIVATE REPOS: browser_download_url returns 404 on private repos even with Bearer token!
            // Using GitHub API asset URL (`asset["url"]`) with `Accept: application/octet-stream` works for BOTH private & public repos!
            download_url = if !token.is_empty() {
                asset
                    .get("url")
                    .or_else(|| asset.get("browser_download_url"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            } else {
                asset
                    .get("browser_download_url")
                    .or_else(|| asset.get("url"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            };
            asset_name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            asset_size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            if let Some(upd) = asset.get("updated_at").and_then(|v| v.as_str()) {
                if let Ok(dt) = DateTime::parse_from_rfc3339(upd) {
                    asset_updated_epoch = dt.timestamp();
                }
            }
        }
    }

    let release_epoch = DateTime::parse_from_rfc3339(&published_at)
        .map(|dt| dt.timestamp())
        .unwrap_or(0)
        .max(asset_updated_epoch);

    let current_semver = Version::parse(&current_ver_str).unwrap_or_else(|_| Version::new(1, 0, 0));
    let latest_semver = Version::parse(&tag_name).unwrap_or_else(|_| current_semver.clone());

    // Detect updates deterministically via:
    // 1. Semver version bump (e.g. 1.0.1 > 1.0.0)
    // 2. Monotonic numeric CI Build Number (e.g. Build #21 > Build #20 on rolling v1.0.0)
    // 3. Fallback commit SHA + newer timestamp if no numeric build tag present
    let newer_build_number = latest_semver == current_semver
        && download_url.is_some()
        && latest_build_number > 0
        && latest_build_number > current_build_number;

    let newer_rolling_sha = latest_semver == current_semver
        && download_url.is_some()
        && latest_build_number == 0
        && !latest_build.is_empty()
        && current_build != "dev"
        && latest_build != current_build
        && (release_epoch == 0 || release_epoch > build_epoch + 60);

    let update_available = (latest_semver > current_semver && download_url.is_some())
        || newer_build_number
        || newer_rolling_sha;

    let info = UpdateInfo {
        current_version: current_ver_str,
        latest_version: tag_name,
        current_build_number,
        latest_build_number,
        current_build,
        latest_build,
        update_available,
        release_name: release_json
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("PrimeStation Update")
            .to_string(),
        release_notes: release_json
            .get("body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        published_at,
        download_url,
        asset_name,
        asset_size,
        html_url: release_json
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://github.com/ad1k4h/PrimeStation/releases")
            .to_string(),
    };
    if !response_etag.is_empty() {
        if let Ok(mut guard) = UPDATE_ETAG_CACHE.lock() {
            *guard = Some((token.to_string(), response_etag, info.clone()));
        }
    }
    Ok(info)
}

pub async fn download_and_install_update(
    app: &AppHandle,
    download_url: &str,
    asset_name: &str,
    github_token: &str,
) -> Result<String, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent("PrimeStation-Updater/1.1.0")
        .build()
        .map_err(|e| e.to_string())?;

    let token = github_token.trim();
    let mut req = client.get(download_url);
    if download_url.contains("api.github.com/") {
        req = req
            .header("Accept", "application/octet-stream")
            .header("X-GitHub-Api-Version", "2022-11-28");
    }
    if !token.is_empty() {
        req = req.bearer_auth(token);
    }

    let _ = app.emit("update-download-progress", 1u8);
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!(
            "Download failed with HTTP {} while fetching update package.",
            resp.status()
        ));
    }

    let total = resp.content_length().unwrap_or(0);
    let safe_name = asset_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
        .collect::<String>();
    let final_name = if safe_name.is_empty() {
        "PrimeStation_Update_Setup.exe".to_string()
    } else {
        safe_name
    };
    let temp_path = std::env::temp_dir().join(&final_name);
    let mut file = File::create(&temp_path).map_err(|e| e.to_string())?;

    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();
    let mut last_percent: u8 = 1;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| e.to_string())?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        downloaded += bytes.len() as u64;
        if total > 0 {
            let pct = ((downloaded as f64 / total as f64) * 98.0).clamp(1.0, 98.0) as u8;
            if pct != last_percent {
                last_percent = pct;
                let _ = app.emit("update-download-progress", pct);
            }
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    let _ = app.emit("update-download-progress", 100u8);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let current_pid = std::process::id();
        let current_exe = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let installer_str = temp_path.to_string_lossy().to_string();
        let is_msi = final_name.to_lowercase().ends_with(".msi");

        // Silent install + automatic relaunch script:
        // 1. Waits for current PrimeStation process to exit cleanly
        // 2. Runs NSIS (/S) or MSI (/qn) installer and waits for completion
        // 3. Automatically relaunches the freshly updated PrimeStation.exe!
        let esc = |s: &str| s.replace('\'', "''");
        let install_step = if is_msi {
            format!(
                "Start-Process -FilePath 'msiexec.exe' -ArgumentList '/i','{}','/qn','/norestart' -Wait",
                esc(&installer_str)
            )
        } else {
            format!(
                "Start-Process -FilePath '{}' -ArgumentList '/S' -Wait",
                esc(&installer_str)
            )
        };

        let script = format!(
            r#"
$ErrorActionPreference = 'SilentlyContinue'
Wait-Process -Id {pid} -Timeout 12
Start-Sleep -Milliseconds 700
{install_step}
Start-Sleep -Milliseconds 600
$candidates = @(
  '{cur_exe}',
  (Join-Path $env:LOCALAPPDATA 'PrimeStation\PrimeStation.exe'),
  (Join-Path $env:LOCALAPPDATA 'Programs\PrimeStation\PrimeStation.exe'),
  (Join-Path $env:ProgramFiles 'PrimeStation\PrimeStation.exe')
)
foreach ($exe in $candidates) {{
  if ($exe -and (Test-Path $exe)) {{
    Start-Process -FilePath $exe
    break
  }}
}}
Remove-Item -LiteralPath '{inst}' -Force
"#,
            pid = current_pid,
            install_step = install_step,
            cur_exe = esc(&current_exe),
            inst = esc(&installer_str),
        );

        let ps_path = std::env::temp_dir().join("primestation_apply_update.ps1");
        let _ = std::fs::write(&ps_path, script);

        std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
                &ps_path.to_string_lossy(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to launch updater script: {}", e))?;

        // Give the UI a moment to show 100%, then exit cleanly so NSIS can replace PrimeStation.exe!
        let app_exit = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(450));
            app_exit.exit(0);
        });
    }

    Ok(temp_path.to_string_lossy().to_string())
}

/// Tokenless, zero-API-rate-limit fallback for public GitHub releases:
/// Reads `https://github.com/ad1k4h/PrimeStation/releases/latest` HTML directly when the
/// unauthenticated GitHub REST API hits its 60 req/hr IP cap, so public patching NEVER fails!
async fn check_public_release_html_fallback(
    client: &Client,
    current_ver_str: &str,
    current_build_number: u64,
    current_build: &str,
) -> Option<UpdateInfo> {
    let page_url = format!(
        "https://github.com/{}/{}/releases/latest",
        REPO_OWNER, REPO_NAME
    );
    let resp = client
        .get(&page_url)
        .header("Accept", "text/html")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let final_url = resp.url().to_string();
    let html = resp.text().await.ok()?;

    // Extract tag from redirected URL `/releases/tag/v1.0.0`
    let tag = final_url
        .split("/releases/tag/")
        .nth(1)
        .map(|s| s.split(['?', '#', '/']).next().unwrap_or("v1.1.0"))
        .unwrap_or("v1.1.0")
        .to_string();
    let latest_ver = tag.trim_start_matches('v').to_string();

    // Extract `Build #NN` from release title / body
    let latest_build_number = html
        .find("Build #")
        .map(|pos| {
            html[pos + 7..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        })
        .unwrap_or(0);

    let asset_name = format!("PrimeStation_{}_x64-setup.exe", latest_ver);
    let download_url = format!(
        "https://github.com/{}/{}/releases/download/{}/{}",
        REPO_OWNER, REPO_NAME, tag, asset_name
    );

    let current_semver = Version::parse(current_ver_str).unwrap_or_else(|_| Version::new(1, 0, 0));
    let latest_semver = Version::parse(&latest_ver).unwrap_or_else(|_| current_semver.clone());
    let update_available = latest_semver > current_semver
        || (latest_semver == current_semver
            && latest_build_number > 0
            && latest_build_number > current_build_number);

    Some(UpdateInfo {
        current_version: current_ver_str.to_string(),
        latest_version: latest_ver.clone(),
        current_build_number,
        latest_build_number,
        current_build: current_build.to_string(),
        latest_build: String::new(),
        update_available,
        release_name: if latest_build_number > 0 {
            format!("PrimeStation v{} (Build #{})", latest_ver, latest_build_number)
        } else {
            format!("PrimeStation v{}", latest_ver)
        },
        release_notes: String::new(),
        published_at: String::new(),
        download_url: Some(download_url),
        asset_name: Some(asset_name),
        asset_size: 0,
        html_url: final_url,
    })
}
