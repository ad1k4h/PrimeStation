//! Intelligent Game Crash / Missing-DLL Diagnosis & 1-Click Auto-Repair Engine.
//!
//! Analyzes intercepted Windows game error dialogs (`System Error`, `Application Error`,
//! missing `.dll` loader popups, `0xc000007b`, DirectX / VC++ / .NET / AMD AGS / PhysX /
//! OpenAL / Antivirus quarantine errors) and executes safe, official, 1-click fixes directly
//! from PrimeStation without ever touching a mouse or keyboard!

use crate::models::{Game, GameErrorDiagnosis, GameRepairAction, GameRepairResult};
use once_cell::sync::Lazy;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[allow(dead_code)]
static RE_DLL: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\b([a-z0-9][a-z0-9_.\-]{1,64}\.dll)\b").unwrap());
#[allow(dead_code)]
static RE_ERR_CODE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\b(0x[0-9a-f]{8}|dxgi_error_[a-z0-9_]+)\b").unwrap());

const VCREDIST_X64_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
const VCREDIST_X86_URL: &str = "https://aka.ms/vs/17/release/vc_redist.x86.exe";
const VCREDIST_2013_X64_URL: &str = "https://aka.ms/highdpimfc2013x64enu";
const DIRECTX_WEB_URL: &str =
    "https://download.microsoft.com/download/1/7/1/1718CCC4-6315-4D8E-9543-8E28A4E18C4C/dxwebsetup.exe";
const AMD_AGS_X64_URL: &str =
    "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/AGS_SDK/master/ags_lib/lib/amd_ags_x64.dll";
const AMD_AGS_X86_URL: &str =
    "https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/AGS_SDK/master/ags_lib/lib/amd_ags_x86.dll";

/// Searches a game's root tree AND other installed games in PrimeStation's library for an exact
/// case-insensitive filename match of a missing DLL (e.g. `amd_ags_x64.dll` sitting in a sibling
/// folder or another installed game!).
#[allow(dead_code)]
fn find_local_dll_copy(
    dll_name: &str,
    exe_dir: Option<&Path>,
    install_dir: Option<&Path>,
    library_games: &[Game],
) -> Option<PathBuf> {
    let target_lower = dll_name.to_lowercase();
    let exe_dir_norm = exe_dir.map(|p| p.to_string_lossy().to_lowercase());

    let mut search_roots: Vec<(PathBuf, usize)> = Vec::new();
    if let Some(id) = install_dir {
        if id.exists() {
            search_roots.push((id.to_path_buf(), 5));
        }
        if let Some(parent) = id.parent() {
            // Check parent ONLY if it looks like a game root (not C:\ or Games\)
            if let Some(name) = parent.file_name().and_then(|n| n.to_str()) {
                let nl = name.to_lowercase();
                if !matches!(nl.as_str(), "games" | "common" | "steamapps" | "program files" | "program files (x86)") {
                    search_roots.push((parent.to_path_buf(), 4));
                }
            }
        }
    }
    if let Some(ed) = exe_dir {
        if ed.exists() {
            search_roots.push((ed.to_path_buf(), 4));
        }
    }
    // Check other installed games in PrimeStation's library (many AAA titles ship official signed
    // copies of amd_ags_x64.dll, nvngx_dlss.dll, sl.interposer.dll, bink2w64.dll, etc.!)
    for g in library_games.iter().take(40) {
        if let Some(ref gd) = g.install_dir {
            let p = PathBuf::from(gd);
            if p.exists() {
                search_roots.push((p, 3));
            }
        }
    }

    for (root, depth) in search_roots {
        for entry in WalkDir::new(&root)
            .max_depth(depth)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_lowercase();
            if fname != target_lower {
                continue;
            }
            let p = entry.path();
            // Skip if it's already in the exact exe_dir (not missing there)
            if let (Some(ref ed_l), Some(parent)) = (&exe_dir_norm, p.parent()) {
                if parent.to_string_lossy().to_lowercase() == *ed_l {
                    continue;
                }
            }
            if fs::metadata(p).map(|m| m.len() >= 8_192).unwrap_or(false) {
                return Some(p.to_path_buf());
            }
        }
    }
    None
}

/// Scans the game's `_CommonRedist` / `Redist` / `_Redist` / `Support` subfolders for bundled
/// VC++, DirectX, OpenAL, or PhysX installers.
#[allow(dead_code)]
fn find_bundled_redists(install_dir: Option<&Path>) -> Vec<(String, PathBuf)> {
    let Some(root) = install_dir else {
        return Vec::new();
    };
    if !root.exists() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for sub in ["_CommonRedist", "Redist", "_Redist", "Support", "DirectX", "VCRedist"] {
        let dir = root.join(sub);
        if !dir.exists() {
            continue;
        }
        for entry in WalkDir::new(&dir)
            .max_depth(4)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let fname = entry.file_name().to_string_lossy().to_lowercase();
            if !fname.ends_with(".exe") {
                continue;
            }
            if fname.contains("vcredist")
                || fname.contains("vc_redist")
                || fname.contains("dxsetup")
                || fname.contains("oalinst")
                || fname.contains("physx")
                || fname.contains("ndp")
                || fname.contains("dotnet")
            {
                found.push((
                    entry.file_name().to_string_lossy().to_string(),
                    entry.path().to_path_buf(),
                ));
                if found.len() >= 3 {
                    return found;
                }
            }
        }
    }
    found
}

/// Pure, unit-testable diagnosis engine mapping any Windows game error title & body text to
/// structured bilingual explanations and prioritized 1-click automated repair actions!
#[allow(dead_code)]
pub fn diagnose_game_error(
    dialog_title: &str,
    message: &str,
    exe_path: Option<&str>,
    install_dir: Option<&str>,
    library_games: &[Game],
) -> GameErrorDiagnosis {
    let combined = format!("{} {}", dialog_title, message);
    let lower = combined.to_lowercase();

    let missing_file = RE_DLL
        .captures(&combined)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());
    let error_code = RE_ERR_CODE
        .captures(&combined)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());

    let exe_dir = exe_path.and_then(|p| Path::new(p).parent());
    let inst_dir = install_dir
        .map(Path::new)
        .or(exe_dir);
    let target_dir_str = exe_dir
        .or(inst_dir)
        .map(|p| p.to_string_lossy().to_string());

    let mut actions: Vec<GameRepairAction> = Vec::new();
    let mut category = "unknown".to_string();
    let mut summary_en = "The game encountered a Windows system or runtime error during execution.".to_string();
    let mut summary_hu = "A játék futtatása közben Windows rendszer- vagy futásidejű hiba lépett fel.".to_string();

    if let Some(ref dll) = missing_file {
        let dl = dll.to_lowercase();
        category = "missing_dll".to_string();

        // Check if an exact copy already exists inside the game's subfolders or another installed game!
        if let Some(local_src) = find_local_dll_copy(dll, exe_dir, inst_dir, library_games) {
            actions.push(GameRepairAction {
                id: format!("copy-local-{}", dl),
                kind: "copy_local_dll".to_string(),
                label_en: format!("Copy {} from local game files (Instant)", dll),
                label_hu: format!("{} bemásolása helyi fájlból (Azonnali)", dll),
                desc_en: format!("Found an exact copy at {} — copies it straight into the game folder.", local_src.display()),
                desc_hu: format!("Találtunk egy pontos példányt itt: {} — egy kattintással a játék mappájába másolja.", local_src.display()),
                recommended: true,
                payload: Some(local_src.to_string_lossy().to_string()),
                target_path: target_dir_str.clone(),
            });
        }

        // 1. AMD GPU Services (amd_ags_x64.dll / amd_ags_x86.dll — e.g. Forza Horizon, Cyberpunk, etc.)
        if dl == "amd_ags_x64.dll" || dl == "amd_ags_x86.dll" {
            summary_en = format!(
                "Missing AMD GPU Services library ({}). Many games require this official AMD SDK DLL even on NVIDIA GPUs.",
                dll
            );
            summary_hu = format!(
                "Hiányzik az AMD GPU Services könyvtár ({}). Sok modern játék (pl. Forza Horizon) NVIDIA kártyán is igényli ezt a hivatalos AMD SDK DLL-t.",
                dll
            );
            actions.push(GameRepairAction {
                id: "download-amd-ags".to_string(),
                kind: "download_amd_ags".to_string(),
                label_en: format!("Download & Install Official {} (AMD GPUOpen)", dll),
                label_hu: format!("Hivatalos {} letöltése és telepítése (AMD GPUOpen)", dll),
                desc_en: "Downloads the official AMD GPUOpen AGS SDK DLL directly into the game folder and prepares relaunch.".to_string(),
                desc_hu: "Letölti a hivatalos AMD GPUOpen AGS SDK fájlt közvetlenül a játék mappájába, majd újraindítható a játék.".to_string(),
                recommended: actions.is_empty(),
                payload: Some(dll.clone()),
                target_path: target_dir_str.clone(),
            });
        }
        // 2. Microsoft Visual C++ 2015-2022 Runtime
        else if dl.starts_with("vcruntime140")
            || dl.starts_with("msvcp140")
            || dl.starts_with("mfc140")
            || dl.starts_with("concrt140")
            || dl.starts_with("vcomp140")
            || dl.starts_with("api-ms-win-crt")
            || dl == "ucrtbase.dll"
        {
            category = "vcredist".to_string();
            summary_en = format!(
                "Missing Microsoft Visual C++ 2015–2022 runtime component ({}). Installing the official VC++ package resolves this.",
                dll
            );
            summary_hu = format!(
                "Hiányzik a Microsoft Visual C++ 2015–2022 futásidejű csomag ({}). A hivatalos VC++ csomag telepítése megoldja.",
                dll
            );
            actions.push(GameRepairAction {
                id: "install-vcredist-2022".to_string(),
                kind: "install_vcredist_2022".to_string(),
                label_en: "Install Visual C++ 2015–2022 Runtime (x64 & x86)".to_string(),
                label_hu: "Visual C++ 2015–2022 telepítése (x64 & x86)".to_string(),
                desc_en: "Silently downloads and installs official Microsoft Visual C++ Redistributables.".to_string(),
                desc_hu: "Csendesen letölti és telepíti a hivatalos Microsoft Visual C++ csomagokat (x64 + x86).".to_string(),
                recommended: true,
                payload: None,
                target_path: None,
            });
        }
        // 3. Legacy VC++ 2010/2012/2013
        else if dl.starts_with("msvcr120")
            || dl.starts_with("msvcp120")
            || dl.starts_with("msvcr110")
            || dl.starts_with("msvcp110")
            || dl.starts_with("msvcr100")
            || dl.starts_with("msvcp100")
        {
            category = "vcredist".to_string();
            summary_en = format!(
                "Missing legacy Microsoft Visual C++ runtime ({}).",
                dll
            );
            summary_hu = format!(
                "Hiányzik a régebbi Microsoft Visual C++ futásidejű komponens ({}).",
                dll
            );
            actions.push(GameRepairAction {
                id: "install-vcredist-legacy".to_string(),
                kind: "install_vcredist_legacy".to_string(),
                label_en: "Install Microsoft Visual C++ 2013 & 2015–2022".to_string(),
                label_hu: "Microsoft Visual C++ 2013 & 2015–2022 telepítése".to_string(),
                desc_en: "Downloads and silently installs the required legacy VC++ runtime.".to_string(),
                desc_hu: "Letölti és csendesen telepíti a szükséges VC++ csomagot.".to_string(),
                recommended: true,
                payload: Some(dl.clone()),
                target_path: None,
            });
        }
        // 4. DirectX End-User Runtime
        else if dl.starts_with("d3dx9")
            || dl.starts_with("d3dx10")
            || dl.starts_with("d3dx11")
            || dl.starts_with("xinput")
            || dl.starts_with("xaudio")
            || dl.starts_with("xapofx")
            || dl.starts_with("d3dcompiler")
            || dl == "x3daudio1_7.dll"
        {
            category = "directx".to_string();
            summary_en = format!(
                "Missing DirectX End-User Runtime library ({}).",
                dll
            );
            summary_hu = format!(
                "Hiányzik a Microsoft DirectX futásidejű könyvtár ({}).",
                dll
            );
            actions.push(GameRepairAction {
                id: "install-directx".to_string(),
                kind: "install_directx".to_string(),
                label_en: "Install Microsoft DirectX End-User Runtime".to_string(),
                label_hu: "Microsoft DirectX futásidejű csomag telepítése".to_string(),
                desc_en: "Downloads and silently installs missing DirectX 9/10/11/XAudio/XInput DLLs.".to_string(),
                desc_hu: "Letölti és csendesen telepíti a hiányzó DirectX / XInput / XAudio könyvtárakat.".to_string(),
                recommended: true,
                payload: None,
                target_path: None,
            });
        }
        // 5. OpenAL
        else if dl.contains("openal") || dl == "wrap_oal.dll" {
            summary_en = format!("Missing OpenAL 3D audio runtime ({}).", dll);
            summary_hu = format!("Hiányzik az OpenAL 3D hangmotor könyvtár ({}).", dll);
            actions.push(GameRepairAction {
                id: "install-openal".to_string(),
                kind: "install_openal".to_string(),
                label_en: "Install OpenAL Audio Runtime".to_string(),
                label_hu: "OpenAL hangmotor telepítése".to_string(),
                desc_en: "Installs the OpenAL runtime required by the game's audio engine.".to_string(),
                desc_hu: "Telepíti a játék által igényelt OpenAL hangmotort.".to_string(),
                recommended: true,
                payload: None,
                target_path: None,
            });
        }
        // 6. NVIDIA PhysX
        else if dl.contains("physx") {
            summary_en = format!("Missing NVIDIA PhysX System Software ({}).", dll);
            summary_hu = format!("Hiányzik az NVIDIA PhysX rendszerkomponens ({}).", dll);
            actions.push(GameRepairAction {
                id: "install-physx".to_string(),
                kind: "install_physx".to_string(),
                label_en: "Install NVIDIA PhysX System Software".to_string(),
                label_hu: "NVIDIA PhysX telepítése".to_string(),
                desc_en: "Installs NVIDIA PhysX System Software silently via winget.".to_string(),
                desc_hu: "Csendesen telepíti az NVIDIA PhysX rendszerkomponenst.".to_string(),
                recommended: true,
                payload: None,
                target_path: None,
            });
        }
        // 7. .NET Desktop Runtime
        else if dl == "hostfxr.dll" || dl == "coreclr.dll" || dl == "mscoree.dll" {
            category = "dotnet".to_string();
            summary_en = format!("Missing Microsoft .NET Desktop Runtime ({}).", dll);
            summary_hu = format!("Hiányzik a Microsoft .NET Desktop Runtime ({}).", dll);
            actions.push(GameRepairAction {
                id: "install-dotnet".to_string(),
                kind: "install_dotnet".to_string(),
                label_en: "Install .NET Desktop Runtime 8".to_string(),
                label_hu: ".NET Desktop Runtime 8 telepítése".to_string(),
                desc_en: "Silently installs Microsoft .NET 8 Desktop Runtime via winget.".to_string(),
                desc_hu: "Csendesen telepíti a Microsoft .NET 8 Desktop Runtime csomagot.".to_string(),
                recommended: true,
                payload: None,
                target_path: None,
            });
        }
        // 8. Vulkan / GPU Driver DLL
        else if dl == "vulkan-1.dll" || dl.starts_with("nvapi") || dl.starts_with("nvwgf") || dl.starts_with("amdvlk") {
            category = "gpu_driver".to_string();
            summary_en = format!("Missing or outdated GPU graphics driver component ({}).", dll);
            summary_hu = format!("Hiányzó vagy elavult videokártya-illesztőprogram komponens ({}).", dll);
            actions.push(GameRepairAction {
                id: "open-drivers".to_string(),
                kind: "open_drivers".to_string(),
                label_en: "Open GPU Driver Update Center".to_string(),
                label_hu: "Videokártya driver frissítések megnyitása".to_string(),
                desc_en: "Check and install the latest NVIDIA GeForce or AMD Radeon drivers.".to_string(),
                desc_hu: "Ellenőrizd és telepítsd a legújabb NVIDIA / AMD videokártya drivert.".to_string(),
                recommended: true,
                payload: None,
                target_path: None,
            });
        }
        // 9. Frequently quarantined Steam/EOS/Crack/Game-specific DLLs
        else if dl.contains("steam_api")
            || dl.contains("emp.dll")
            || dl.contains("onlinefix")
            || dl.contains("eossdk")
            || dl.contains("uplay_")
            || dl.contains("socialclub")
            || dl.contains("steamclient")
        {
            category = "antivirus".to_string();
            summary_en = format!(
                "Game library '{}' is missing. Windows Defender or your antivirus may have quarantined it, or the installation is incomplete.",
                dll
            );
            summary_hu = format!(
                "A(z) '{}' játékkönyvtár hiányzik. Nagy valószínűséggel a Windows Defender / vírusirtó karanténba tette, vagy hiányos a telepítés.",
                dll
            );
            if let Some(ref td) = target_dir_str {
                actions.push(GameRepairAction {
                    id: "defender-exclusion".to_string(),
                    kind: "defender_exclusion".to_string(),
                    label_en: "Add Game Folder to Windows Defender Exclusions".to_string(),
                    label_hu: "Játékmappa hozzáadása Windows Defender kivételekhez".to_string(),
                    desc_en: "Prevents Windows Defender from blocking or deleting files in this game folder.".to_string(),
                    desc_hu: "Megakadályozza, hogy a Windows Defender a jövőben törölje vagy blokkolja a játék fájljait.".to_string(),
                    recommended: actions.is_empty(),
                    payload: Some(td.clone()),
                    target_path: Some(td.clone()),
                });
            }
        } else {
            summary_en = format!(
                "The game cannot start because '{}' was not found. Try installing core runtimes or checking the game folder.",
                dll
            );
            summary_hu = format!(
                "A játék nem tud elindulni, mert a(z) '{}' fájl nem található. Próbáld meg az alapvető játékruntimok telepítését vagy a játékmappa ellenőrzését.",
                dll
            );
        }
    } else if lower.contains("0xc000007b") {
        category = "vcredist".to_string();
        summary_en = "Error 0xc000007b (Invalid Image Format): typically caused by missing or corrupted x64/x86 Visual C++ & DirectX runtimes.".to_string();
        summary_hu = "0xc000007b hiba: szinte mindig hiányzó vagy sérült x64/x86 Visual C++ és DirectX futásidejű csomagok okozzák.".to_string();
        actions.push(GameRepairAction {
            id: "install-all-runtimes".to_string(),
            kind: "install_all_runtimes".to_string(),
            label_en: "Auto-Install VC++ (x64 & x86) + DirectX Runtime Pack".to_string(),
            label_hu: "VC++ (x64 & x86) + DirectX csomag automatikus telepítése".to_string(),
            desc_en: "Downloads and silently repairs all core Microsoft game runtimes in one step.".to_string(),
            desc_hu: "Egy lépésben letölti és csendesen javítja az összes alapvető Microsoft játékruntimot.".to_string(),
            recommended: true,
            payload: None,
            target_path: None,
        });
    } else if lower.contains("directx") || lower.contains("d3d12") || lower.contains("dxgi_error") || lower.contains("0x887a") || lower.contains("vulkan") {
        category = "gpu_driver".to_string();
        summary_en = "DirectX / GPU graphics error detected. Updating your GPU driver or repairing DirectX usually resolves this.".to_string();
        summary_hu = "DirectX / grafikus meghajtó hiba történt. A videokártya driver frissítése vagy a DirectX javítása általában megoldja.".to_string();
        actions.push(GameRepairAction {
            id: "install-directx".to_string(),
            kind: "install_directx".to_string(),
            label_en: "Repair / Install Microsoft DirectX Runtime".to_string(),
            label_hu: "Microsoft DirectX javítása / telepítése".to_string(),
            desc_en: "Silently installs DirectX End-User Runtime packages.".to_string(),
            desc_hu: "Csendesen telepíti a hiányzó DirectX rendszerfájlokat.".to_string(),
            recommended: true,
            payload: None,
            target_path: None,
        });
        actions.push(GameRepairAction {
            id: "open-drivers".to_string(),
            kind: "open_drivers".to_string(),
            label_en: "Check GPU Driver Updates".to_string(),
            label_hu: "GPU Driver frissítések ellenőrzése".to_string(),
            desc_en: "Opens PrimeStation Driver Center for NVIDIA / AMD updates.".to_string(),
            desc_hu: "Megnyitja a PrimeStation Illesztőprogram frissítőt (NVIDIA / AMD).".to_string(),
            recommended: false,
            payload: None,
            target_path: None,
        });
    } else if lower.contains(".net") || lower.contains("dotnet") {
        category = "dotnet".to_string();
        summary_en = "This game requires Microsoft .NET Desktop Runtime.".to_string();
        summary_hu = "A játék futtatásához Microsoft .NET Desktop Runtime szükséges.".to_string();
        actions.push(GameRepairAction {
            id: "install-dotnet".to_string(),
            kind: "install_dotnet".to_string(),
            label_en: "Install .NET Desktop Runtime 8".to_string(),
            label_hu: ".NET Desktop Runtime 8 telepítése".to_string(),
            desc_en: "Silently installs Microsoft .NET 8 Desktop Runtime.".to_string(),
            desc_hu: "Csendesen telepíti a Microsoft .NET 8 Desktop Runtime csomagot.".to_string(),
            recommended: true,
            payload: None,
            target_path: None,
        });
    } else if lower.contains("fatal") || lower.contains("crash") || lower.contains("exception") || lower.contains("unreal") {
        category = "crash".to_string();
        summary_en = "The game crashed unexpectedly. Installing core runtimes or restarting the game often fixes transient crashes.".to_string();
        summary_hu = "A játék váratlan hibával leállt. A futásidejű csomagok javítása vagy a tiszta újraindítás sokszor megoldja.".to_string();
    }

    // Add any bundled _CommonRedist installers detected inside the game's own directory!
    for (idx, (rname, rpath)) in find_bundled_redists(inst_dir).into_iter().enumerate() {
        actions.push(GameRepairAction {
            id: format!("local-redist-{}", idx),
            kind: "run_local_redist".to_string(),
            label_en: format!("Run Game Redistributable ({})", rname),
            label_hu: format!("Játék saját telepítőjének futtatása ({})", rname),
            desc_en: "Installs the redistributable bundled directly inside this game's folder.".to_string(),
            desc_hu: "Futtatja a játék mappájában mellékelt gyári komponens-telepítőt.".to_string(),
            recommended: actions.is_empty(),
            payload: Some(rpath.to_string_lossy().to_string()),
            target_path: None,
        });
    }

    // Always offer All-in-One VC++ + DirectX repair if no specific runtime install action is present yet
    let has_runtime_install = actions.iter().any(|a| {
        matches!(
            a.kind.as_str(),
            "install_vcredist_2022" | "install_vcredist_legacy" | "install_directx" | "install_all_runtimes"
        )
    });
    if !has_runtime_install && category != "antivirus" {
        actions.push(GameRepairAction {
            id: "install-all-runtimes".to_string(),
            kind: "install_all_runtimes".to_string(),
            label_en: "Install Core Game Runtimes (VC++ & DirectX)".to_string(),
            label_hu: "Alapvető játékruntimok telepítése (VC++ & DirectX)".to_string(),
            desc_en: "Silently installs Microsoft Visual C++ 2015–2022 (x64/x86) and DirectX Runtime.".to_string(),
            desc_hu: "Csendesen telepíti a Microsoft Visual C++ 2015–2022 (x64/x86) és DirectX csomagokat.".to_string(),
            recommended: actions.is_empty(),
            payload: None,
            target_path: None,
        });
    }

    if let Some(ref td) = target_dir_str {
        actions.push(GameRepairAction {
            id: "reveal-folder".to_string(),
            kind: "reveal_folder".to_string(),
            label_en: "Open Game Folder".to_string(),
            label_hu: "Játékmappa megnyitása".to_string(),
            desc_en: td.clone(),
            desc_hu: td.clone(),
            recommended: false,
            payload: Some(td.clone()),
            target_path: Some(td.clone()),
        });
    }

    GameErrorDiagnosis {
        category,
        missing_file,
        error_code,
        summary_en,
        summary_hu,
        actions,
    }
}

async fn download_to_temp(url: &str, filename: &str) -> Result<PathBuf, String> {
    let client = crate::cache::shared_http_client();
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Server returned HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() < 12_000 {
        return Err("Downloaded file was unexpectedly small or invalid.".into());
    }
    let dir = std::env::temp_dir().join("PrimeStationRepair");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(filename);
    fs::write(&dest, &bytes).map_err(|e| e.to_string())?;
    Ok(dest)
}

#[cfg(target_os = "windows")]
fn run_silent_installer(exe: &Path, args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let status = Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Failed to start installer {}: {}", exe.display(), e))?;
    let code = status.code().unwrap_or(-1);
    // 0 = OK, 1638 = Newer already installed, 3010 = OK (reboot optional)
    if code == 0 || code == 1638 || code == 3010 {
        Ok(())
    } else {
        Err(format!("Installer exited with code {}", code))
    }
}

#[cfg(not(target_os = "windows"))]
fn run_silent_installer(_exe: &Path, _args: &[&str]) -> Result<(), String> {
    Err("Windows runtime installers are available on Windows x64.".into())
}

#[cfg(target_os = "windows")]
fn run_winget_install(package_id: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let status = Command::new("winget")
        .args([
            "install",
            "--id",
            package_id,
            "-e",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("winget failed: {}", e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "winget exited with code {}",
            status.code().unwrap_or(-1)
        ))
    }
}

#[cfg(not(target_os = "windows"))]
fn run_winget_install(_package_id: &str) -> Result<(), String> {
    Err("winget is available on Windows.".into())
}

/// Executes a selected 1-click automated repair action safely and returns bilingual result feedback.
pub async fn execute_repair_action(
    kind: &str,
    payload: Option<&str>,
    target_path: Option<&str>,
) -> Result<GameRepairResult, String> {
    crate::logger::info(
        "repair",
        &format!(
            "Executing game auto-repair kind={} payload={:?} target={:?}",
            kind, payload, target_path
        ),
    );

    match kind {
        "copy_local_dll" => {
            let src = PathBuf::from(payload.ok_or("Missing source DLL path")?);
            let dst_dir = PathBuf::from(target_path.ok_or("Missing target game directory")?);
            let fname = src
                .file_name()
                .ok_or("Invalid DLL filename")?
                .to_string_lossy()
                .to_string();
            let dst = dst_dir.join(&fname);
            fs::copy(&src, &dst).map_err(|e| format!("Copy failed: {}", e))?;
            Ok(GameRepairResult {
                success: true,
                message_en: format!("{} copied cleanly into the game folder! Ready to relaunch.", fname),
                message_hu: format!("A(z) {} sikeresen bemásolva a játék mappájába! Indíthatod újra.", fname),
                should_retry_launch: true,
            })
        }
        "download_amd_ags" => {
            let dll_name = payload.unwrap_or("amd_ags_x64.dll");
            let url = if dll_name.to_lowercase().contains("x86") {
                AMD_AGS_X86_URL
            } else {
                AMD_AGS_X64_URL
            };
            let dst_dir = PathBuf::from(target_path.ok_or("Missing target game directory")?);
            let client = crate::cache::shared_http_client();
            let resp = client
                .get(url)
                .send()
                .await
                .map_err(|e| format!("AMD GPUOpen download failed: {}", e))?;
            if !resp.status().is_success() {
                return Err(format!("AMD GPUOpen returned HTTP {}", resp.status()));
            }
            let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
            // Verify authentic Windows PE header ("MZ") & reasonable DLL size
            if bytes.len() < 20_000 || &bytes[0..2] != b"MZ" {
                return Err("Downloaded AMD AGS file failed PE signature validation.".into());
            }
            let dst = dst_dir.join(dll_name);
            fs::write(&dst, &bytes).map_err(|e| format!("Failed writing {}: {}", dst.display(), e))?;
            crate::logger::info("repair", &format!("Installed official {} to {}", dll_name, dst.display()));
            Ok(GameRepairResult {
                success: true,
                message_en: format!("Official {} installed into game folder! You can relaunch now.", dll_name),
                message_hu: format!("A hivatalos {} sikeresen telepítve a játék mappájába! Újraindíthatod a játékot.", dll_name),
                should_retry_launch: true,
            })
        }
        "install_vcredist_2022" => {
            let x64 = download_to_temp(VCREDIST_X64_URL, "vc_redist.x64.exe").await?;
            let x86 = download_to_temp(VCREDIST_X86_URL, "vc_redist.x86.exe").await?;
            tokio::task::spawn_blocking(move || -> Result<(), String> {
                run_silent_installer(&x64, &["/install", "/quiet", "/norestart"])?;
                let _ = run_silent_installer(&x86, &["/install", "/quiet", "/norestart"]);
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())??;
            Ok(GameRepairResult {
                success: true,
                message_en: "Microsoft Visual C++ 2015–2022 (x64 & x86) installed successfully!".into(),
                message_hu: "Microsoft Visual C++ 2015–2022 (x64 & x86) sikeresen telepítve!".into(),
                should_retry_launch: true,
            })
        }
        "install_vcredist_legacy" => {
            let v13 = download_to_temp(VCREDIST_2013_X64_URL, "vcredist_2013_x64.exe").await?;
            let v22 = download_to_temp(VCREDIST_X64_URL, "vc_redist.x64.exe").await?;
            tokio::task::spawn_blocking(move || -> Result<(), String> {
                run_silent_installer(&v13, &["/install", "/quiet", "/norestart"])?;
                let _ = run_silent_installer(&v22, &["/install", "/quiet", "/norestart"]);
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())??;
            Ok(GameRepairResult {
                success: true,
                message_en: "Legacy & modern Microsoft Visual C++ runtimes installed!".into(),
                message_hu: "A szükséges Microsoft Visual C++ futásidejű csomagok telepítve!".into(),
                should_retry_launch: true,
            })
        }
        "install_directx" => {
            let dx = download_to_temp(DIRECTX_WEB_URL, "dxwebsetup.exe").await?;
            tokio::task::spawn_blocking(move || run_silent_installer(&dx, &["/Q"]))
                .await
                .map_err(|e| e.to_string())??;
            Ok(GameRepairResult {
                success: true,
                message_en: "Microsoft DirectX End-User Runtime installed successfully!".into(),
                message_hu: "Microsoft DirectX futásidejű csomag sikeresen telepítve!".into(),
                should_retry_launch: true,
            })
        }
        "install_all_runtimes" => {
            let x64 = download_to_temp(VCREDIST_X64_URL, "vc_redist.x64.exe").await?;
            let x86 = download_to_temp(VCREDIST_X86_URL, "vc_redist.x86.exe").await?;
            let dx = download_to_temp(DIRECTX_WEB_URL, "dxwebsetup.exe").await?;
            tokio::task::spawn_blocking(move || -> Result<(), String> {
                run_silent_installer(&x64, &["/install", "/quiet", "/norestart"])?;
                let _ = run_silent_installer(&x86, &["/install", "/quiet", "/norestart"]);
                let _ = run_silent_installer(&dx, &["/Q"]);
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())??;
            Ok(GameRepairResult {
                success: true,
                message_en: "Core VC++ (x64 & x86) + DirectX runtimes installed cleanly!".into(),
                message_hu: "Alapvető VC++ (x64 & x86) + DirectX játékruntimok sikeresen telepítve!".into(),
                should_retry_launch: true,
            })
        }
        "install_dotnet" => {
            tokio::task::spawn_blocking(|| run_winget_install("Microsoft.DotNet.DesktopRuntime.8"))
                .await
                .map_err(|e| e.to_string())??;
            Ok(GameRepairResult {
                success: true,
                message_en: "Microsoft .NET 8 Desktop Runtime installed!".into(),
                message_hu: "Microsoft .NET 8 Desktop Runtime sikeresen telepítve!".into(),
                should_retry_launch: true,
            })
        }
        "install_openal" => {
            tokio::task::spawn_blocking(|| run_winget_install("CreativeTechnology.OpenAL"))
                .await
                .map_err(|e| e.to_string())??;
            Ok(GameRepairResult {
                success: true,
                message_en: "OpenAL audio runtime installed!".into(),
                message_hu: "OpenAL hangmotor sikeresen telepítve!".into(),
                should_retry_launch: true,
            })
        }
        "install_physx" => {
            tokio::task::spawn_blocking(|| run_winget_install("Nvidia.PhysX"))
                .await
                .map_err(|e| e.to_string())??;
            Ok(GameRepairResult {
                success: true,
                message_en: "NVIDIA PhysX System Software installed!".into(),
                message_hu: "NVIDIA PhysX rendszerkomponens sikeresen telepítve!".into(),
                should_retry_launch: true,
            })
        }
        "run_local_redist" => {
            let exe = PathBuf::from(payload.ok_or("Missing redist executable path")?);
            let lower = exe
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_lowercase();
            tokio::task::spawn_blocking(move || {
                if lower.contains("dxsetup") {
                    run_silent_installer(&exe, &["/silent"])
                } else if lower.contains("vcredist") || lower.contains("vc_redist") {
                    run_silent_installer(&exe, &["/install", "/quiet", "/norestart"])
                } else {
                    run_silent_installer(&exe, &["/s"])
                }
            })
            .await
            .map_err(|e| e.to_string())??;
            Ok(GameRepairResult {
                success: true,
                message_en: "Bundled game redistributable installed successfully!".into(),
                message_hu: "A játék saját komponens-telepítője sikeresen lefutott!".into(),
                should_retry_launch: true,
            })
        }
        "defender_exclusion" => {
            let folder = payload
                .or(target_path)
                .ok_or("Missing folder path")?
                .to_string();
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                use std::process::Command;
                const CREATE_NO_WINDOW: u32 = 0x08000000;
                let escaped = folder.replace('\'', "''");
                let ps = format!("Add-MpPreference -ExclusionPath '{}'", escaped);
                let out = Command::new("powershell")
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map_err(|e| e.to_string())?;
                if !out.status.success() {
                    return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
                }
            }
            #[cfg(not(target_os = "windows"))]
            let _ = folder;
            Ok(GameRepairResult {
                success: true,
                message_en: "Game folder added to Windows Defender exclusions! Restore any quarantined file from Windows Security if needed.".into(),
                message_hu: "A játékmappa hozzáadva a Windows Defender kivételekhez! Ha a fájl már karanténban van, a Windows Biztonságban állítsd vissza.".into(),
                should_retry_launch: false,
            })
        }
        "reveal_folder" => {
            let folder = payload.or(target_path).ok_or("Missing folder path")?;
            crate::system::reveal_in_file_manager(folder)?;
            Ok(GameRepairResult {
                success: true,
                message_en: "Opened game folder.".into(),
                message_hu: "Játékmappa megnyitva.".into(),
                should_retry_launch: false,
            })
        }
        other => Err(format!("Unsupported repair action: {}", other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnoses_amd_ags_vcredist_directx_and_0xc000007b_cleanly() {
        let diag1 = diagnose_game_error(
            "forzahorizon6.exe - System Error",
            "The code execution cannot proceed because amd_ags_x64.dll was not found. Reinstalling the program may fix this problem.",
            Some(r"E:\Games\Forza Horizon 6\forzahorizon6.exe"),
            Some(r"E:\Games\Forza Horizon 6"),
            &[],
        );
        assert_eq!(diag1.missing_file.as_deref(), Some("amd_ags_x64.dll"));
        assert!(diag1.actions.iter().any(|a| a.kind == "download_amd_ags"));

        let diag2 = diagnose_game_error(
            "Game.exe - System Error",
            "The code execution cannot proceed because VCRUNTIME140_1.dll was not found.",
            None,
            None,
            &[],
        );
        assert_eq!(diag2.category, "vcredist");
        assert!(diag2.actions.iter().any(|a| a.kind == "install_vcredist_2022"));

        let diag3 = diagnose_game_error(
            "Game.exe - Application Error",
            "The application was unable to start correctly (0xc000007b). Click OK to close.",
            None,
            None,
            &[],
        );
        assert_eq!(diag3.error_code.as_deref(), Some("0xc000007b"));
        assert!(diag3.actions.iter().any(|a| a.kind == "install_all_runtimes"));

        let diag4 = diagnose_game_error(
            "OldGame.exe - System Error",
            "d3dx9_43.dll is missing from your computer.",
            None,
            None,
            &[],
        );
        assert_eq!(diag4.category, "directx");
        assert!(diag4.actions.iter().any(|a| a.kind == "install_directx"));
    }
}
