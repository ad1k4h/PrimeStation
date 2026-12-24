//! Unified System Drivers & Components Update Checker + 1-Click Installer.
//!
//! Checks installed vs. latest official versions in parallel for:
//! - **NVIDIA GeForce Game Ready Driver** (official `AjaxDriverService.php` WHQL feed + direct `.exe`)
//! - **AMD Radeon Software (Adrenalin Edition)** (live Adrenalin release check + official AMD driver page)
//! - **ViGEmBus Virtual Controller Driver** (GitHub `nefarius/ViGEmBus` latest release + 1-click silent update)
//! - **PlayStation Accessories (DualSense Driver & Firmware)** (Sony official support page + direct installer)
//! - **Xbox Accessories & Wireless Adapter** (Windows Appx & PnP driver detection + 1-click launch)
//! - **PawnIO CPU Sensor Driver** (GitHub `namazso/PawnIO.Setup` latest release + 1-click silent update)

use crate::models::{DriverUpdateItem, HardwareTelemetry};
use regex::Regex;
use serde::Serialize;
use std::time::Duration;
use tauri::AppHandle;

#[cfg(target_os = "windows")]
use tauri::{Emitter, Manager};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
struct DriverInstallProgressEvent {
    id: String,
    percent: u8,
}

#[derive(Debug, Clone, Default)]
struct LocalDriverVersions {
    vigembus: Option<String>,
    pawnio: Option<String>,
    ps_accessories: Option<String>,
    nvidia_wmi: Option<String>,
    amd_radeon: Option<String>,
    amd_gpu_detected: bool,
    nvidia_gpu_detected: bool,
    xbox_app_installed: bool,
    xbox_app_version: Option<String>,
    xbox_driver_version: Option<String>,
}

/// Parses dot-separated numeric version components (`"v1.22.0.0"` -> `[1, 22]`), trimming trailing zeros
/// so Windows 4-part file versions (`2.2.1.0`) match 3-part release tags (`2.2.1`) cleanly.
pub fn parse_numeric_version(raw: &str) -> Vec<u64> {
    let trimmed = raw
        .trim()
        .trim_start_matches(|c: char| !c.is_ascii_digit());
    let mut parts: Vec<u64> = Vec::new();
    for seg in trimmed.split(|c: char| c == '.' || c == '-' || c == '_' || c == ' ') {
        if seg.is_empty() {
            continue;
        }
        let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            break;
        }
        if let Ok(n) = digits.parse::<u64>() {
            parts.push(n);
        }
    }
    while parts.len() > 1 && parts.last() == Some(&0) {
        parts.pop();
    }
    parts
}

/// Returns true iff `latest` is strictly newer than `installed`.
pub fn is_version_newer(installed: &str, latest: &str) -> bool {
    let a = parse_numeric_version(installed);
    let b = parse_numeric_version(latest);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let len = a.len().max(b.len());
    for i in 0..len {
        let va = *a.get(i).unwrap_or(&0);
        let vb = *b.get(i).unwrap_or(&0);
        if vb > va {
            return true;
        }
        if vb < va {
            return false;
        }
    }
    false
}

/// Normalizes NVIDIA driver version strings from either `nvidia-smi` (`"566.36"`) or Windows WMI
/// (`"32.0.15.6636"` -> `"566.36"`).
pub fn normalize_nvidia_version(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let segs: Vec<&str> = s.split('.').collect();
    if segs.len() == 2 && segs[0].chars().all(|c| c.is_ascii_digit()) {
        return Some(format!("{}.{}", segs[0], segs[1]));
    }
    // Windows WMI 4-part NVIDIA driver format: e.g. 32.0.15.6636 -> last 5 digits = 56636 -> 566.36
    if segs.len() == 4
        && segs[2].chars().all(|c| c.is_ascii_digit())
        && segs[3].chars().all(|c| c.is_ascii_digit())
    {
        let tail = format!("{}{:0>4}", segs[2], segs[3]);
        if tail.len() >= 5 {
            let last5 = &tail[tail.len() - 5..];
            return Some(format!("{}.{}", &last5[0..3], &last5[3..5]));
        }
    }
    Some(s.to_string())
}

/// Parses NVIDIA's official `AjaxDriverService.php` JSON payload into
/// `(version, release_date, download_url, details_url)`.
pub fn parse_nvidia_ajax_response(
    body: &str,
) -> Option<(String, Option<String>, Option<String>, Option<String>)> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let info = v.get("IDS")?.as_array()?.first()?.get("downloadInfo")?;
    let version = info.get("Version")?.as_str()?.trim().to_string();
    if version.is_empty() {
        return None;
    }
    let release_date = info
        .get("ReleaseDateTime")
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let download_url = info
        .get("DownloadURL")
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with("https://"));
    let details_url = info
        .get("DetailsURL")
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with("https://"));
    Some((version, release_date, download_url, details_url))
}

/// Parses the latest PlayStation Accessories version from Sony's official support page HTML.
pub fn parse_sony_accessories_version_html(html: &str) -> Option<String> {
    let re = Regex::new(r"(?i)Version\s*[:.]?\s*(\d+\.\d+(?:\.\d+)*)").ok()?;
    re.captures(html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
}

/// Extracts the latest AMD Radeon Software Adrenalin version (`YY.M.R`, e.g. `26.12.1`) from HTML.
pub fn parse_amd_adrenalin_version_html(html: &str) -> Option<String> {
    let re = Regex::new(r"\b(2[4-9]\.(?:1[0-2]|[1-9])\.\d+)\b").ok()?;
    let mut best: Option<String> = None;
    for cap in re.captures_iter(html) {
        let candidate = cap[1].to_string();
        if best
            .as_deref()
            .map(|cur| is_version_newer(cur, &candidate))
            .unwrap_or(true)
        {
            best = Some(candidate);
        }
    }
    best
}

fn probe_local_windows_driver_versions() -> LocalDriverVersions {
    #[cfg(not(target_os = "windows"))]
    {
        LocalDriverVersions::default()
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$vigem = $null
$pawn = $null
$psAcc = $null
$nvVer = $null
$amdVer = $null
$amdGpu = $false
$nvGpu = $false
$xbApp = $false
$xbAppVer = $null
$xbDrvVer = $null

function Get-FileVer($p) {
  if (Test-Path $p) {
    $vi = (Get-Item $p).VersionInfo
    if ($vi.ProductVersion -and $vi.ProductVersion.Trim()) { return $vi.ProductVersion.Trim() }
    if ($vi.FileVersion -and $vi.FileVersion.Trim()) { return $vi.FileVersion.Trim() }
  }
  return $null
}

$vigem = Get-FileVer 'C:\Windows\System32\drivers\ViGEmBus.sys'
$pawn = Get-FileVer 'C:\Windows\System32\drivers\PawnIO.sys'

$regRoots = @(
  'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
)
foreach ($root in $regRoots) {
  Get-ItemProperty $root | ForEach-Object {
    $dn = [string]$_.DisplayName
    $dv = [string]$_.DisplayVersion
    if (-not $dv) { return }
    if (-not $vigem -and $dn -match 'ViGEm') { $vigem = $dv.Trim() }
    if (-not $pawn -and $dn -match 'PawnIO') { $pawn = $dv.Trim() }
    if (-not $psAcc -and $dn -match 'PlayStation.*Accessories|DualSense.*Updater') { $psAcc = $dv.Trim() }
  }
}

$amdCn = Get-ItemProperty 'HKLM:\SOFTWARE\AMD\CN'
if ($amdCn -and $amdCn.RadeonSoftwareVersion) { $amdVer = [string]$amdCn.RadeonSoftwareVersion }
if (-not $amdVer) {
  $amdDch = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' | Where-Object { $_.RadeonSoftwareVersion } | Select-Object -First 1
  if ($amdDch) { $amdVer = [string]$amdDch.RadeonSoftwareVersion }
}

Get-CimInstance Win32_VideoController | ForEach-Object {
  $n = [string]$_.Name
  $dv = [string]$_.DriverVersion
  if ($n -match 'NVIDIA|GeForce|RTX|GTX') {
    $nvGpu = $true
    if (-not $nvVer -and $dv) { $nvVer = $dv.Trim() }
  }
  if ($n -match 'AMD|Radeon') {
    $amdGpu = $true
    if (-not $amdVer -and $dv) { $amdVer = $dv.Trim() }
  }
}

$xbPkg = Get-AppxPackage -Name '*XboxAccessories*' | Select-Object -First 1
if ($xbPkg) {
  $xbApp = $true
  $xbAppVer = [string]$xbPkg.Version
}
$xbDrv = Get-CimInstance Win32_PnPSignedDriver | Where-Object { $_.DeviceName -match 'Xbox Wireless Adapter|Xbox.*Controller|Xbox ACC' } | Select-Object -First 1
if ($xbDrv -and $xbDrv.DriverVersion) { $xbDrvVer = [string]$xbDrv.DriverVersion }

[PSCustomObject]@{
  vigem = $vigem
  pawn = $pawn
  psAcc = $psAcc
  nvVer = $nvVer
  amdVer = $amdVer
  amdGpu = $amdGpu
  nvGpu = $nvGpu
  xbApp = $xbApp
  xbAppVer = $xbAppVer
  xbDrvVer = $xbDrvVer
} | ConvertTo-Json -Compress
"#;

        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);
        let Some(raw) = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(6)) else {
            return LocalDriverVersions::default();
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(raw.trim()) else {
            return LocalDriverVersions::default();
        };
        let s = |k: &str| {
            v.get(k)
                .and_then(|x| x.as_str())
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
        };
        LocalDriverVersions {
            vigembus: s("vigem"),
            pawnio: s("pawn"),
            ps_accessories: s("psAcc"),
            nvidia_wmi: s("nvVer"),
            amd_radeon: s("amdVer"),
            amd_gpu_detected: v.get("amdGpu").and_then(|x| x.as_bool()).unwrap_or(false),
            nvidia_gpu_detected: v.get("nvGpu").and_then(|x| x.as_bool()).unwrap_or(false),
            xbox_app_installed: v.get("xbApp").and_then(|x| x.as_bool()).unwrap_or(false),
            xbox_app_version: s("xbAppVer"),
            xbox_driver_version: s("xbDrvVer"),
        }
    }
}

#[derive(Debug, Default)]
struct GitHubReleaseBrief {
    version: Option<String>,
    release_date: Option<String>,
    download_url: Option<String>,
    html_url: Option<String>,
}

async fn fetch_github_latest_release(
    repo: &str,
    asset_suffix: &str,
    github_token: &str,
) -> GitHubReleaseBrief {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    let client = crate::cache::shared_http_client();
    let mut req = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "PrimeStation/1.0")
        .timeout(Duration::from_secs(7));
    if !github_token.trim().is_empty() {
        req = req.header("Authorization", format!("Bearer {}", github_token.trim()));
    }
    let Ok(resp) = req.send().await else {
        return GitHubReleaseBrief::default();
    };
    if !resp.status().is_success() {
        return GitHubReleaseBrief::default();
    }
    let Ok(v) = resp.json::<serde_json::Value>().await else {
        return GitHubReleaseBrief::default();
    };
    let version = v
        .get("tag_name")
        .and_then(|x| x.as_str())
        .map(|t| t.trim().trim_start_matches(['v', 'V']).to_string())
        .filter(|s| !s.is_empty());
    let release_date = v
        .get("published_at")
        .and_then(|x| x.as_str())
        .map(|s| s.split('T').next().unwrap_or(s).to_string());
    let html_url = v
        .get("html_url")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());
    let download_url = v
        .get("assets")
        .and_then(|x| x.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|a| {
                    a.get("name")
                        .and_then(|n| n.as_str())
                        .map(|n| n.to_lowercase().ends_with(asset_suffix))
                        .unwrap_or(false)
                })
                .and_then(|a| a.get("browser_download_url"))
                .and_then(|u| u.as_str())
                .map(|s| s.to_string())
        });
    GitHubReleaseBrief {
        version,
        release_date,
        download_url,
        html_url,
    }
}

async fn fetch_nvidia_latest(gpu_name: Option<&str>) -> Option<(String, Option<String>, Option<String>, Option<String>)> {
    let is_notebook = gpu_name
        .map(|n| {
            let l = n.to_lowercase();
            l.contains("laptop") || l.contains("mobile") || l.contains("max-q")
        })
        .unwrap_or(false);
    // All modern GeForce RTX 20/30/40/50 desktop cards share NVIDIA's unified Game Ready Driver package!
    let (psid, pfid) = if is_notebook {
        (129, 1007) // GeForce RTX 40 Series (Notebooks)
    } else {
        (127, 995) // GeForce RTX 40 Series Desktop
    };
    let url = format!(
        "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&psid={}&pfid={}&osID=135&languageCode=1033&beta=0&isWHQL=1&dltype=-1&dch=1&upCRD=0&qnf=0&ctk=null&sort1=0&numberOfResults=1",
        psid, pfid
    );
    let resp = crate::cache::shared_http_client()
        .get(&url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) PrimeStation/1.0")
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;
    parse_nvidia_ajax_response(&body)
}

async fn fetch_amd_radeon_latest() -> Option<String> {
    let client = crate::cache::shared_http_client();
    if let Ok(resp) = client
        .get("https://www.techpowerup.com/download/amd-radeon-graphics-drivers/")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .timeout(Duration::from_secs(7))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                if let Some(ver) = parse_amd_adrenalin_version_html(&html) {
                    return Some(ver);
                }
            }
        }
    }
    // Fallback: Wikipedia AMD Software Adrenalin summary
    if let Ok(resp) = client
        .get("https://en.wikipedia.org/w/api.php?action=query&prop=revisions&rvprop=content&format=json&titles=AMD_Software")
        .header("User-Agent", "PrimeStation/1.0")
        .timeout(Duration::from_secs(7))
        .send()
        .await
    {
        if let Ok(text) = resp.text().await {
            return parse_amd_adrenalin_version_html(&text);
        }
    }
    None
}

async fn fetch_sony_ps_accessories_latest() -> Option<String> {
    let resp = crate::cache::shared_http_client()
        .get("https://controller.dl.playstation.net/controller/lang/en/2100004.html")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) PrimeStation/1.0")
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let html = resp.text().await.ok()?;
    parse_sony_accessories_version_html(&html)
}

/// Checks ALL system & controller drivers concurrently (GPU, ViGEmBus, PlayStation Accessories,
/// Xbox Accessories, PawnIO CPU Sensor) and returns structured update status rows!
pub async fn check_all_driver_updates(
    telemetry: HardwareTelemetry,
    github_token: String,
) -> Vec<DriverUpdateItem> {
    let local_fut = tauri::async_runtime::spawn_blocking(probe_local_windows_driver_versions);
    let ps_acc_fut = tauri::async_runtime::spawn_blocking(crate::system::get_dualsense_accessories_status);
    let vigem_installed_fut = tauri::async_runtime::spawn_blocking(crate::translator::is_vigembus_installed);

    let (local_res, ps_acc_res, vigem_inst_res) =
        tokio::join!(local_fut, ps_acc_fut, vigem_installed_fut);

    let local = local_res.unwrap_or_default();
    let ps_acc_status = ps_acc_res.unwrap_or(crate::system::DualSenseAccessoriesStatus {
        installed: false,
        exe_path: None,
    });
    let vigem_installed = vigem_inst_res.unwrap_or(false) || local.vigembus.is_some();

    let gpu_vendor_upper = telemetry
        .gpu_vendor
        .as_deref()
        .unwrap_or("")
        .to_ascii_uppercase();
    let has_nvidia = local.nvidia_gpu_detected || gpu_vendor_upper.contains("NVIDIA");
    let has_amd = local.amd_gpu_detected
        || gpu_vendor_upper.contains("AMD")
        || gpu_vendor_upper.contains("RADEON");

    let (vigem_gh, pawnio_gh, ps_latest, nv_latest, amd_latest) = tokio::join!(
        fetch_github_latest_release("nefarius/ViGEmBus", ".exe", &github_token),
        fetch_github_latest_release("namazso/PawnIO.Setup", ".exe", &github_token),
        fetch_sony_ps_accessories_latest(),
        async {
            if has_nvidia {
                fetch_nvidia_latest(telemetry.gpu_name.as_deref()).await
            } else {
                None
            }
        },
        async {
            if has_amd {
                fetch_amd_radeon_latest().await
            } else {
                None
            }
        }
    );

    let mut items: Vec<DriverUpdateItem> = Vec::new();

    // 1. NVIDIA GeForce Game Ready Driver (when NVIDIA GPU is present)
    if has_nvidia {
        let installed_ver = telemetry
            .gpu_driver
            .as_deref()
            .and_then(normalize_nvidia_version)
            .or_else(|| local.nvidia_wmi.as_deref().and_then(normalize_nvidia_version));
        let (latest_ver, rel_date, dl_url, details_url) = match nv_latest {
            Some((v, d, dl, det)) => (Some(v), d, dl, det),
            None => (None, None, None, None),
        };
        let update_avail = match (&installed_ver, &latest_ver) {
            (Some(inst), Some(lat)) => is_version_newer(inst, lat),
            _ => false,
        };
        let gpu_label = telemetry
            .gpu_name
            .clone()
            .unwrap_or_else(|| "NVIDIA GeForce GPU".to_string());
        items.push(DriverUpdateItem {
            id: "nvidia".to_string(),
            name: "NVIDIA GeForce Game Ready Driver".to_string(),
            category: "gpu".to_string(),
            vendor: "NVIDIA".to_string(),
            installed: installed_ver.is_some(),
            installed_version: installed_ver,
            latest_version: latest_ver,
            update_available: update_avail,
            release_date: rel_date,
            download_url: dl_url,
            info_url: details_url
                .or_else(|| Some("https://www.nvidia.com/en-us/drivers/".to_string())),
            install_kind: "direct_exe".to_string(),
            summary_en: format!("Official WHQL Game Ready driver for {}.", gpu_label),
            summary_hu: format!("Hivatalos WHQL Game Ready illesztőprogram ({}).", gpu_label),
        });
    }

    // 2. AMD Radeon Software (Adrenalin Edition) (when AMD GPU is present)
    if has_amd {
        let installed_ver = local
            .amd_radeon
            .clone()
            .or_else(|| telemetry.gpu_driver.clone());
        let update_avail = match (&installed_ver, &amd_latest) {
            (Some(inst), Some(lat)) => is_version_newer(inst, lat),
            _ => false,
        };
        let gpu_label = telemetry
            .gpu_name
            .clone()
            .unwrap_or_else(|| "AMD Radeon GPU".to_string());
        let info_url = amd_latest.as_ref().map(|ver| {
            format!(
                "https://www.amd.com/en/resources/support-articles/release-notes/RN-RAD-WIN-{}.html",
                ver.replace('.', "-")
            )
        });
        items.push(DriverUpdateItem {
            id: "amd_radeon".to_string(),
            name: "AMD Software: Adrenalin Edition".to_string(),
            category: "gpu".to_string(),
            vendor: "AMD".to_string(),
            installed: installed_ver.is_some(),
            installed_version: installed_ver,
            latest_version: amd_latest,
            update_available: update_avail,
            release_date: None,
            download_url: Some("https://www.amd.com/en/support/download/drivers.html".to_string()),
            info_url,
            install_kind: "open_url".to_string(),
            summary_en: format!("Official Radeon Adrenalin graphics driver for {}.", gpu_label),
            summary_hu: format!("Hivatalos Radeon Adrenalin grafikus driver ({}).", gpu_label),
        });
    }

    // 3. ViGEmBus Virtual Controller Driver (Xbox 360 / DUALSHOCK 4 Translation)
    {
        let latest_ver = vigem_gh.version.or_else(|| Some("1.22.0".to_string()));
        let update_avail = match (&local.vigembus, &latest_ver) {
            (Some(inst), Some(lat)) => is_version_newer(inst, lat),
            _ => false,
        };
        items.push(DriverUpdateItem {
            id: "vigembus".to_string(),
            name: "ViGEmBus Virtual Controller Driver".to_string(),
            category: "controller".to_string(),
            vendor: "Nefarius".to_string(),
            installed: vigem_installed,
            installed_version: local.vigembus.clone(),
            latest_version: latest_ver,
            update_available: update_avail,
            release_date: vigem_gh.release_date,
            download_url: vigem_gh.download_url.or_else(|| {
                Some("https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe".to_string())
            }),
            info_url: vigem_gh
                .html_url
                .or_else(|| Some("https://github.com/nefarius/ViGEmBus/releases".to_string())),
            install_kind: "vigembus".to_string(),
            summary_en: "Kernel driver for Xbox <-> DualSense / DUALSHOCK 4 input translation."
                .to_string(),
            summary_hu: "Kernel driver az Xbox ↔ DualSense / DUALSHOCK 4 bemenet-átfordításhoz."
                .to_string(),
        });
    }

    // 4. PlayStation Accessories (DualSense / DualSense Edge Driver & Firmware Updater)
    {
        let installed = ps_acc_status.installed || local.ps_accessories.is_some();
        let update_avail = match (&local.ps_accessories, &ps_latest) {
            (Some(inst), Some(lat)) => is_version_newer(inst, lat),
            _ => false,
        };
        items.push(DriverUpdateItem {
            id: "ps_accessories".to_string(),
            name: "PlayStation Accessories (DualSense Driver)".to_string(),
            category: "controller".to_string(),
            vendor: "Sony".to_string(),
            installed,
            installed_version: local.ps_accessories.clone(),
            latest_version: ps_latest,
            update_available: update_avail,
            release_date: None,
            download_url: Some(
                "https://fwupdater.dl.playstation.net/fwupdater/PlayStationAccessoriesInstaller.exe"
                    .to_string(),
            ),
            info_url: Some("https://controller.dl.playstation.net/controller/lang/en/2100004.html".to_string()),
            install_kind: "ps_accessories".to_string(),
            summary_en: "Official DualSense / DualSense Edge Windows driver & firmware updater."
                .to_string(),
            summary_hu: "Hivatalos DualSense / DualSense Edge Windows driver és firmware frissítő."
                .to_string(),
        });
    }

    // 5. Xbox Accessories & Wireless Adapter Driver
    {
        let installed_ver = local
            .xbox_app_version
            .clone()
            .or_else(|| local.xbox_driver_version.clone());
        items.push(DriverUpdateItem {
            id: "xbox_accessories".to_string(),
            name: "Xbox Accessories & Wireless Adapter".to_string(),
            category: "controller".to_string(),
            vendor: "Microsoft".to_string(),
            installed: local.xbox_app_installed || local.xbox_driver_version.is_some(),
            installed_version: installed_ver,
            latest_version: None,
            update_available: false,
            release_date: None,
            download_url: Some("ms-windows-store://pdp/?productid=9nblggh30xj3".to_string()),
            info_url: Some("https://apps.microsoft.com/detail/9nblggh30xj3".to_string()),
            install_kind: "xbox_app".to_string(),
            summary_en: "Official Microsoft Xbox controller firmware & Wireless Adapter tool."
                .to_string(),
            summary_hu: "Hivatalos Microsoft Xbox kontroller firmware és Wireless Adapter eszköz."
                .to_string(),
        });
    }

    // 6. PawnIO CPU Hardware Sensor Driver (AMD Ryzen / Intel Temperatures)
    {
        let installed = telemetry.pawnio_installed || local.pawnio.is_some();
        let update_avail = match (&local.pawnio, &pawnio_gh.version) {
            (Some(inst), Some(lat)) => is_version_newer(inst, lat),
            _ => false,
        };
        items.push(DriverUpdateItem {
            id: "pawnio".to_string(),
            name: "PawnIO CPU Sensor Driver (Ryzen / Intel)".to_string(),
            category: "sensor".to_string(),
            vendor: "PawnIO".to_string(),
            installed,
            installed_version: local.pawnio,
            latest_version: pawnio_gh.version,
            update_available: update_avail,
            release_date: pawnio_gh.release_date,
            download_url: pawnio_gh.download_url,
            info_url: pawnio_gh
                .html_url
                .or_else(|| Some("https://github.com/namazso/PawnIO.Setup/releases".to_string())),
            install_kind: "pawnio".to_string(),
            summary_en: "Signed WHQL sensor driver for accurate AMD Ryzen & Intel CPU temperatures."
                .to_string(),
            summary_hu: "Aláírt WHQL szenzor driver pontos AMD Ryzen és Intel CPU hőmérséklethez."
                .to_string(),
        });
    }

    items
}

/// Downloads & executes an official driver installer (e.g. NVIDIA GeForce WHQL `.exe`),
/// streaming `driver-install-progress` events and enabling Controller-Mouse Mode during setup!
pub async fn download_and_launch_driver_exe(
    app: &AppHandle,
    driver_id: &str,
    download_url: &str,
) -> Result<String, String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, driver_id, download_url);
        Err("Driver installers are only supported on Windows.".into())
    }

    #[cfg(target_os = "windows")]
    {
        use futures_util::StreamExt;
        use std::io::Write;
        use std::process::Command;

        if !download_url.starts_with("https://") {
            return Err("Invalid driver download URL.".into());
        }

        let _ = app.emit(
            "driver-install-progress",
            DriverInstallProgressEvent {
                id: driver_id.to_string(),
                percent: 1,
            },
        );
        crate::logger::info(
            "drivers",
            &format!("Downloading driver '{}' from {}", driver_id, download_url),
        );

        let resp = crate::cache::shared_http_client()
            .get(download_url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) PrimeStation/1.0")
            .timeout(Duration::from_secs(600))
            .send()
            .await
            .map_err(|e| format!("Driver download failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Server returned HTTP {}", resp.status().as_u16()));
        }

        let total = resp.content_length().unwrap_or(0);
        let safe_id: String = driver_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let tmp_path = std::env::temp_dir().join(format!("PrimeStation_Driver_{}.exe", safe_id));
        let mut file = std::fs::File::create(&tmp_path)
            .map_err(|e| format!("Failed to create installer file: {}", e))?;

        let mut downloaded: u64 = 0;
        let mut last_pct: u8 = 1;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| format!("Download interrupted: {}", e))?;
            file.write_all(&bytes)
                .map_err(|e| format!("Write failed: {}", e))?;
            downloaded += bytes.len() as u64;
            if total > 0 {
                let pct = ((downloaded as f64 / total as f64) * 98.0).clamp(1.0, 98.0) as u8;
                if pct >= last_pct + 2 {
                    last_pct = pct;
                    let _ = app.emit(
                        "driver-install-progress",
                        DriverInstallProgressEvent {
                            id: driver_id.to_string(),
                            percent: pct,
                        },
                    );
                }
            }
        }
        file.flush().map_err(|e| e.to_string())?;
        drop(file);

        let _ = app.emit(
            "driver-install-progress",
            DriverInstallProgressEvent {
                id: driver_id.to_string(),
                percent: 100,
            },
        );

        // Drop Always-on-Top & enable Controller-Mouse Mode so user can control the driver wizard!
        crate::launcher::set_primestation_topmost(app, false, false);
        crate::set_main_cursor_visible(app, true);
        if let Some(st) = app.try_state::<crate::AppState>() {
            st.dualsense
                .send(crate::dualsense::DualSenseCommand::SetDesktopMouseMode(true));
        }

        let installer_str = tmp_path.to_string_lossy().to_string();
        let app_clone = app.clone();
        let id_owned = driver_id.to_string();
        std::thread::spawn(move || {
            let _ = Command::new(&installer_str).status();
            let _ = std::fs::remove_file(&installer_str);
            if let Some(st) = app_clone.try_state::<crate::AppState>() {
                st.dualsense
                    .send(crate::dualsense::DualSenseCommand::SetDesktopMouseMode(false));
            }
            let _ = app_clone.emit("driver-install-finished", id_owned);
            crate::restore_main_window_from_taskbar(&app_clone);
        });

        Ok("installing".to_string())
    }
}

/// Launches Microsoft Xbox Accessories (or opens its Microsoft Store listing if not installed).
pub fn launch_xbox_accessories(app: &AppHandle) -> Result<String, String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Err("Xbox Accessories is only available on Windows.".into())
    }

    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        let local = probe_local_windows_driver_versions();
        let uri = if local.xbox_app_installed {
            "ms-xboxaccessories:"
        } else {
            "ms-windows-store://pdp/?productid=9nblggh30xj3"
        };
        crate::launcher::set_primestation_topmost(app, false, false);
        crate::set_main_cursor_visible(app, true);
        if let Some(st) = app.try_state::<crate::AppState>() {
            st.dualsense
                .send(crate::dualsense::DualSenseCommand::SetDesktopMouseMode(true));
        }
        Command::new("cmd")
            .args(["/C", "start", "", uri])
            .spawn()
            .map_err(|e| format!("Failed to open Xbox Accessories: {}", e))?;
        Ok(if local.xbox_app_installed {
            "launched".to_string()
        } else {
            "store_opened".to_string()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_driver_versions_across_all_vendor_formats() {
        // ViGEmBus / PawnIO / PlayStation Accessories semver & Windows 4-part versions
        assert!(is_version_newer("1.21.442", "1.22.0"));
        assert!(!is_version_newer("1.22.0.0", "1.22.0"));
        assert!(!is_version_newer("1.22.0", "1.22.0"));
        assert!(is_version_newer("2.1.0", "2.2.1"));
        assert!(!is_version_newer("2.2.1.0", "2.2.1"));
        assert!(is_version_newer("2.0.0", "2.2.0"));

        // NVIDIA Game Ready Driver
        assert!(is_version_newer("566.36", "621.47"));
        assert!(!is_version_newer("621.47", "621.47"));
        assert_eq!(
            normalize_nvidia_version("32.0.15.6636").as_deref(),
            Some("566.36")
        );
        assert_eq!(
            normalize_nvidia_version("621.47").as_deref(),
            Some("621.47")
        );

        // AMD Radeon Software Adrenalin
        assert!(is_version_newer("26.11.2", "26.12.1"));
        assert!(!is_version_newer("26.12.1", "26.12.1"));
    }

    #[test]
    fn parses_nvidia_sony_and_amd_live_payloads() {
        let nv_json = r#"{ "Success": "1", "IDS": [{ "downloadInfo": {
            "Version": "621.47",
            "ReleaseDateTime": "Tue Dec 01, 2026",
            "DetailsURL": "https://www.nvidia.com/en-us/drivers/details/288950/",
            "DownloadURL": "https://us.download.nvidia.com/Windows/621.47/621.47-desktop-win10-win11-64bit-international-dch-whql.exe"
        }}]}"#;
        let (ver, dt, dl, det) = parse_nvidia_ajax_response(nv_json).unwrap();
        assert_eq!(ver, "621.47");
        assert_eq!(dt.as_deref(), Some("Tue Dec 01, 2026"));
        assert!(dl.unwrap().ends_with(".exe"));
        assert!(det.unwrap().contains("288950"));

        let sony_html = r#"<h2>PlayStation Accessories</h2><p>Version: 2.2.1: Updated DualSense support</p>"#;
        assert_eq!(
            parse_sony_accessories_version_html(sony_html).as_deref(),
            Some("2.2.1")
        );

        let amd_html = r#"<div>AMD Radeon Adrenalin 26.11.2</div><div>AMD Radeon Adrenalin 26.12.1 WHQL</div>"#;
        assert_eq!(
            parse_amd_adrenalin_version_html(amd_html).as_deref(),
            Some("26.12.1")
        );
    }
}
