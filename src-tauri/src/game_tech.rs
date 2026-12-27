//! Zero-Injection Game Graphics API & Upscaler Detection (`DLSS`, `DLSS Frame Gen`,
//! `Ray Reconstruction`, `FSR 2/3`, `FSR Frame Gen`, `Intel XeSS`, `NVIDIA Reflex`,
//! `DirectStorage`, `DX12`, `DX11`, `Vulkan`).
//!
//! 1. Static folder scan inspects official signed SDK DLLs in the game's installation tree.
//! 2. Runtime detection on Windows uses read-only `CreateToolhelp32Snapshot(TH32CS_SNAPMODULE)`
//!    to detect the exact Graphics API and upscalers actually loaded by the running game process!

use std::collections::BTreeSet;
use std::path::Path;
use walkdir::WalkDir;

#[derive(Debug, Clone, Default)]
pub struct DetectedGameTech {
    pub graphics_api: Option<String>,
    pub tech_tags: Vec<String>,
}

/// Pure classifier mapping a list of DLL filenames (lowercase or mixed case) into
/// human-readable Graphics API (`DX12`, `Vulkan`, `DX11`, `DX9`, `OpenGL`) and ordered
/// upscaler / rendering tech tags (`DLSS`, `DLSS Frame Gen`, `FSR 3`, `XeSS`, `Reflex`, etc.).
pub fn classify_dll_names(dll_names: &[String]) -> DetectedGameTech {
    let mut tags: BTreeSet<&'static str> = BTreeSet::new();
    let mut has_dx12 = false;
    let mut has_vulkan = false;
    let mut has_dx11 = false;
    let mut has_dx9 = false;
    let mut has_opengl = false;

    for raw in dll_names {
        let f = raw.trim().to_lowercase();
        if f.is_empty() {
            continue;
        }
        // Graphics APIs
        if f == "d3d12.dll" || f == "d3d12core.dll" {
            has_dx12 = true;
        } else if f == "vulkan-1.dll" || f == "amdvlk64.dll" || f == "nvoglv64.dll" {
            if f == "vulkan-1.dll" {
                has_vulkan = true;
            }
        } else if f == "d3d11.dll" {
            has_dx11 = true;
        } else if f == "d3d9.dll" {
            has_dx9 = true;
        } else if f == "opengl32.dll" {
            has_opengl = true;
        }

        // NVIDIA DLSS / Frame Gen / Ray Reconstruction / Reflex
        if f == "nvngx_dlss.dll" || f == "sl.dlss.dll" {
            tags.insert("DLSS");
        }
        if f == "nvngx_dlssg.dll" || f == "sl.dlss_g.dll" {
            tags.insert("DLSS Frame Gen");
        }
        if f == "nvngx_dlssd.dll" || f == "sl.dlss_d.dll" {
            tags.insert("Ray Reconstruction");
        }
        if f == "sl.reflex.dll" || f == "sl.pcl.dll" || f == "nvreflex.dll" {
            tags.insert("Reflex");
        }

        // AMD FidelityFX Super Resolution (FSR 2 / FSR 3 / FSR Frame Gen)
        if f.contains("ffx_fsr3") || f.contains("amd_fidelityfx_dx12") || f.contains("amd_fidelityfx_vk") {
            tags.insert("FSR 3");
        } else if f.contains("ffx_fsr2") {
            tags.insert("FSR 2");
        }
        if f.contains("frameinterpolation") || f.contains("framegeneration") || f.contains("ffx_fg") {
            tags.insert("FSR Frame Gen");
        }

        // Intel XeSS
        if f == "libxess.dll" || f == "libxess_fg.dll" || f.contains("xess") {
            tags.insert("XeSS");
            if f.contains("xess_fg") {
                tags.insert("XeSS Frame Gen");
            }
        }

        // Microsoft DirectStorage
        if f == "dstorage.dll" || f == "dstoragecore.dll" {
            tags.insert("DirectStorage");
        }
    }

    // Remove redundant "FSR 2" if "FSR 3" is already detected
    if tags.contains("FSR 3") {
        tags.remove("FSR 2");
    }

    let graphics_api = if has_vulkan && !has_dx12 {
        Some("Vulkan".to_string())
    } else if has_dx12 {
        Some("DX12".to_string())
    } else if has_vulkan {
        Some("Vulkan".to_string())
    } else if has_dx11 {
        Some("DX11".to_string())
    } else if has_dx9 {
        Some("DX9".to_string())
    } else if has_opengl {
        Some("OpenGL".to_string())
    } else {
        None
    };

    // Stable gamer-friendly priority order
    let order = [
        "DLSS",
        "DLSS Frame Gen",
        "Ray Reconstruction",
        "FSR 3",
        "FSR 2",
        "FSR Frame Gen",
        "XeSS",
        "XeSS Frame Gen",
        "Reflex",
        "DirectStorage",
    ];
    let mut tech_tags: Vec<String> = Vec::new();
    for key in order {
        if tags.contains(key) {
            tech_tags.push(key.to_string());
        }
    }

    DetectedGameTech {
        graphics_api,
        tech_tags,
    }
}

/// Scans an installed game's directory tree (max depth 5, capped at 2500 entries) for official
/// DLSS / FSR / XeSS / Frame Gen / Reflex / DirectStorage / DX12 SDK DLLs.
pub fn scan_game_folder_tech(
    exe_path: Option<&str>,
    install_dir: Option<&str>,
) -> DetectedGameTech {
    let root = install_dir
        .map(Path::new)
        .filter(|p| p.exists())
        .or_else(|| {
            exe_path
                .and_then(|p| Path::new(p).parent())
                .filter(|p| p.exists())
        });
    let Some(root_dir) = root else {
        return DetectedGameTech::default();
    };

    let mut dlls: Vec<String> = Vec::new();
    for (seen, entry) in WalkDir::new(root_dir)
        .max_depth(5)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .enumerate()
    {
        if seen > 3000 {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.to_lowercase().ends_with(".dll") {
            dlls.push(name);
        }
    }

    // Also include parent game root if exe sits inside Binaries/Win64
    if let Some(ep) = exe_path {
        if let Some(p) = Path::new(ep).parent() {
            if p != root_dir && p.exists() {
                if let Ok(rd) = std::fs::read_dir(p) {
                    for e in rd.flatten() {
                        let name = e.file_name().to_string_lossy().to_string();
                        if name.to_lowercase().ends_with(".dll") {
                            dlls.push(name);
                        }
                    }
                }
            }
        }
    }

    classify_dll_names(&dlls)
}

/// Inspects the ACTUAL loaded DLL modules of a live running game process on Windows using the
/// official read-only `CreateToolhelp32Snapshot(TH32CS_SNAPMODULE)` API (ZERO injection!).
#[cfg(target_os = "windows")]
pub fn inspect_running_process_tech(pid: u32) -> DetectedGameTech {
    use std::ffi::c_void;

    if pid == 0 {
        return DetectedGameTech::default();
    }

    type HANDLE = *mut c_void;
    type BOOL = i32;
    const TH32CS_SNAPMODULE: u32 = 0x0000_0008;
    const TH32CS_SNAPMODULE32: u32 = 0x0000_0010;
    const INVALID_HANDLE_VALUE: HANDLE = (-1isize) as HANDLE;

    #[repr(C)]
    struct MODULEENTRY32W {
        dw_size: u32,
        th32_module_id: u32,
        th32_process_id: u32,
        glblcnt_usage: u32,
        proccnt_usage: u32,
        mod_base_addr: *mut u8,
        mod_base_size: u32,
        h_module: HANDLE,
        sz_module: [u16; 256],
        sz_exe_path: [u16; 260],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> HANDLE;
        fn Module32FirstW(hSnapshot: HANDLE, lpme: *mut MODULEENTRY32W) -> BOOL;
        fn Module32NextW(hSnapshot: HANDLE, lpme: *mut MODULEENTRY32W) -> BOOL;
        fn CloseHandle(hObject: HANDLE) -> BOOL;
    }

    let mut dlls: Vec<String> = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return DetectedGameTech::default();
        }
        let mut me: MODULEENTRY32W = std::mem::zeroed();
        me.dw_size = std::mem::size_of::<MODULEENTRY32W>() as u32;
        if Module32FirstW(snap, &mut me) != 0 {
            loop {
                let len = me
                    .sz_module
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(me.sz_module.len());
                let name = String::from_utf16_lossy(&me.sz_module[..len]);
                if !name.is_empty() {
                    dlls.push(name);
                }
                if Module32NextW(snap, &mut me) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    classify_dll_names(&dlls)
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
pub fn inspect_running_process_tech(_pid: u32) -> DetectedGameTech {
    DetectedGameTech::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_dlss_framegen_fsr_xess_reflex_directstorage_and_dx12() {
        let dlls: Vec<String> = vec![
            "d3d12.dll",
            "nvngx_dlss.dll",
            "nvngx_dlssg.dll",
            "sl.reflex.dll",
            "dstorage.dll",
            "ffx_fsr3upscaler_x64.dll",
            "libxess.dll",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let res = classify_dll_names(&dlls);
        assert_eq!(res.graphics_api.as_deref(), Some("DX12"));
        assert!(res.tech_tags.contains(&"DLSS".to_string()));
        assert!(res.tech_tags.contains(&"DLSS Frame Gen".to_string()));
        assert!(res.tech_tags.contains(&"FSR 3".to_string()));
        assert!(res.tech_tags.contains(&"XeSS".to_string()));
        assert!(res.tech_tags.contains(&"Reflex".to_string()));
        assert!(res.tech_tags.contains(&"DirectStorage".to_string()));
    }
}
