//! Native Monitor Resolution & Refresh Rate (Hz) Enumeration and Switching.
//!
//! On Windows, uses zero-crate `user32.dll` `EnumDisplaySettingsExW` & `ChangeDisplaySettingsExW`
//! to list all supported resolutions & refresh rates on the active display, test modes safely
//! before applying (`CDS_TEST`), apply live (`CDS_UPDATEREGISTRY`), and atomically revert if the
//! user does not confirm within the 15-second console safety countdown!

use crate::models::{DisplayModeSnapshot, DisplayResolutionOption, DisplaySettingsInfo};
use std::collections::{BTreeMap, BTreeSet};

/// Filters and groups raw `(width, height, hz)` display modes into sorted resolution buckets
/// (highest resolution first, highest refresh rate first within each resolution).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn group_display_modes(raw_modes: &[(u32, u32, u32)]) -> Vec<DisplayResolutionOption> {
    let mut map: BTreeMap<(u32, u32), BTreeSet<u32>> = BTreeMap::new();
    for &(w, h, hz) in raw_modes {
        if w < 1280 || h < 720 || hz < 24 || hz > 540 {
            continue;
        }
        map.entry((w, h)).or_default().insert(hz);
    }

    let mut out: Vec<DisplayResolutionOption> = map
        .into_iter()
        .map(|((width, height), hz_set)| {
            let mut refresh_rates: Vec<u32> = hz_set.into_iter().collect();
            refresh_rates.sort_by(|a, b| b.cmp(a));
            DisplayResolutionOption {
                width,
                height,
                refresh_rates,
            }
        })
        .collect();

    // Sort highest pixel count first, then width descending
    out.sort_by(|a, b| {
        let pa = (a.width as u64) * (a.height as u64);
        let pb = (b.width as u64) * (b.height as u64);
        pb.cmp(&pa).then(b.width.cmp(&a.width))
    });
    out
}

#[cfg(target_os = "windows")]
mod win32_display {
    use super::*;

    const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
    const DM_BITSPERPEL: u32 = 0x0004_0000;
    const DM_PELSWIDTH: u32 = 0x0008_0000;
    const DM_PELSHEIGHT: u32 = 0x0010_0000;
    const DM_DISPLAYFREQUENCY: u32 = 0x0040_0000;
    const CDS_UPDATEREGISTRY: u32 = 0x0000_0001;
    const CDS_TEST: u32 = 0x0000_0002;
    const DISP_CHANGE_SUCCESSFUL: i32 = 0;
    const DISP_CHANGE_RESTART: i32 = 1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DEVMODEW {
        dm_device_name: [u16; 32],
        dm_spec_version: u16,
        dm_driver_version: u16,
        dm_size: u16,
        dm_driver_extra: u16,
        dm_fields: u32,
        dm_union1: [u8; 16],
        dm_color: i16,
        dm_duplex: i16,
        dm_y_resolution: i16,
        dm_tt_option: i16,
        dm_collate: i16,
        dm_form_name: [u16; 32],
        dm_log_pixels: u16,
        dm_bits_per_pel: u32,
        dm_pels_width: u32,
        dm_pels_height: u32,
        dm_display_flags: u32,
        dm_display_frequency: u32,
        dm_icm_method: u32,
        dm_icm_intent: u32,
        dm_media_type: u32,
        dm_dither_type: u32,
        dm_reserved1: u32,
        dm_reserved2: u32,
        dm_panning_width: u32,
        dm_panning_height: u32,
    }

    const _: () = assert!(std::mem::size_of::<DEVMODEW>() == 220);

    impl DEVMODEW {
        fn zeroed() -> Self {
            let mut dm: Self = unsafe { std::mem::zeroed() };
            dm.dm_size = std::mem::size_of::<Self>() as u16;
            dm
        }
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumDisplaySettingsExW(
            lpszDeviceName: *const u16,
            iModeNum: u32,
            lpDevMode: *mut DEVMODEW,
            dwFlags: u32,
        ) -> i32;
        fn ChangeDisplaySettingsExW(
            lpszDeviceName: *const u16,
            lpDevMode: *mut DEVMODEW,
            hwnd: *mut std::ffi::c_void,
            dwflags: u32,
            lParam: *mut std::ffi::c_void,
        ) -> i32;
    }

    pub fn get_info() -> DisplaySettingsInfo {
        let mut cur = DEVMODEW::zeroed();
        let ok_cur = unsafe {
            EnumDisplaySettingsExW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut cur, 0)
        };
        if ok_cur == 0 {
            return DisplaySettingsInfo::default();
        }

        let name_len = cur
            .dm_device_name
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(cur.dm_device_name.len());
        let display_name = {
            let s = String::from_utf16_lossy(&cur.dm_device_name[..name_len])
                .trim()
                .to_string();
            if s.is_empty() {
                "Primary Display".to_string()
            } else {
                s
            }
        };

        let mut raw: Vec<(u32, u32, u32)> = Vec::new();
        let mut mode_idx: u32 = 0;
        loop {
            let mut dm = DEVMODEW::zeroed();
            let ok = unsafe { EnumDisplaySettingsExW(std::ptr::null(), mode_idx, &mut dm, 0) };
            if ok == 0 {
                break;
            }
            mode_idx += 1;
            if dm.dm_bits_per_pel >= 32 {
                raw.push((dm.dm_pels_width, dm.dm_pels_height, dm.dm_display_frequency));
            }
            if mode_idx > 2048 {
                break;
            }
        }
        // Always include the currently active mode
        raw.push((
            cur.dm_pels_width,
            cur.dm_pels_height,
            cur.dm_display_frequency,
        ));

        DisplaySettingsInfo {
            supported: true,
            display_name,
            current_width: cur.dm_pels_width,
            current_height: cur.dm_pels_height,
            current_refresh_hz: cur.dm_display_frequency,
            resolutions: group_display_modes(&raw),
        }
    }

    pub fn apply(width: u32, height: u32, refresh_hz: u32) -> Result<DisplayModeSnapshot, String> {
        let mut cur = DEVMODEW::zeroed();
        if unsafe { EnumDisplaySettingsExW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut cur, 0) }
            == 0
        {
            return Err("Could not query current display mode.".into());
        }
        let prev_w = cur.dm_pels_width;
        let prev_h = cur.dm_pels_height;
        let prev_hz = cur.dm_display_frequency;

        let mut target = cur;
        target.dm_size = std::mem::size_of::<DEVMODEW>() as u16;
        target.dm_bits_per_pel = 32;
        target.dm_pels_width = width;
        target.dm_pels_height = height;
        target.dm_display_frequency = refresh_hz;
        target.dm_fields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;

        // Dry-run validation first so unsupported timings never black-screen the TV!
        let test_rc = unsafe {
            ChangeDisplaySettingsExW(
                std::ptr::null(),
                &mut target,
                std::ptr::null_mut(),
                CDS_TEST,
                std::ptr::null_mut(),
            )
        };
        if test_rc != DISP_CHANGE_SUCCESSFUL && test_rc != DISP_CHANGE_RESTART {
            return Err(format!(
                "Display rejected mode {}x{} @ {}Hz (code {}).",
                width, height, refresh_hz, test_rc
            ));
        }

        let rc = unsafe {
            ChangeDisplaySettingsExW(
                std::ptr::null(),
                &mut target,
                std::ptr::null_mut(),
                CDS_UPDATEREGISTRY,
                std::ptr::null_mut(),
            )
        };
        if rc != DISP_CHANGE_SUCCESSFUL && rc != DISP_CHANGE_RESTART {
            return Err(format!(
                "Failed to apply display mode {}x{} @ {}Hz (code {}).",
                width, height, refresh_hz, rc
            ));
        }

        crate::logger::info(
            "display",
            &format!(
                "Applied display mode {}x{} @ {}Hz (previous: {}x{} @ {}Hz)",
                width, height, refresh_hz, prev_w, prev_h, prev_hz
            ),
        );

        Ok(DisplayModeSnapshot {
            width,
            height,
            refresh_hz,
            previous_width: prev_w,
            previous_height: prev_h,
            previous_refresh_hz: prev_hz,
        })
    }

    pub fn revert(width: u32, height: u32, refresh_hz: u32) -> Result<(), String> {
        let _ = apply(width, height, refresh_hz)?;
        Ok(())
    }
}

pub fn get_display_modes() -> DisplaySettingsInfo {
    #[cfg(target_os = "windows")]
    {
        win32_display::get_info()
    }
    #[cfg(not(target_os = "windows"))]
    {
        DisplaySettingsInfo {
            supported: false,
            display_name: "System Display".to_string(),
            current_width: 1920,
            current_height: 1080,
            current_refresh_hz: 60,
            resolutions: vec![DisplayResolutionOption {
                width: 1920,
                height: 1080,
                refresh_rates: vec![60],
            }],
        }
    }
}

pub fn apply_display_mode(
    width: u32,
    height: u32,
    refresh_hz: u32,
) -> Result<DisplayModeSnapshot, String> {
    #[cfg(target_os = "windows")]
    {
        win32_display::apply(width, height, refresh_hz)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (width, height, refresh_hz);
        Err("Display mode switching is supported on Windows.".into())
    }
}

pub fn revert_display_mode(width: u32, height: u32, refresh_hz: u32) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win32_display::revert(width, height, refresh_hz)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (width, height, refresh_hz);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_and_sorts_display_resolutions_and_refresh_rates_descending() {
        let raw = vec![
            (1920, 1080, 60),
            (3840, 2160, 60),
            (3840, 2160, 120),
            (2560, 1440, 144),
            (2560, 1440, 60),
            (800, 600, 60), // filtered out
            (3840, 2160, 120), // duplicate
        ];
        let grouped = group_display_modes(&raw);
        assert_eq!(grouped.len(), 3);
        assert_eq!(grouped[0].width, 3840);
        assert_eq!(grouped[0].height, 2160);
        assert_eq!(grouped[0].refresh_rates, vec![120, 60]);
        assert_eq!(grouped[1].width, 2560);
        assert_eq!(grouped[1].refresh_rates, vec![144, 60]);
        assert_eq!(grouped[2].width, 1920);
        assert_eq!(grouped[2].refresh_rates, vec![60]);
    }
}
