//! Multi-tier Windows & cross-platform CPU/GPU hardware temperature sensor engine.
//!
//! Designed specifically so modern desktop CPUs like the **AMD Ryzen 7 5800X3D** (Zen 3 / Vermeer,
//! Family 19h Model 21h) — whose motherboard BIOS almost never exposes accurate ACPI thermal zones
//! to standard Windows APIs (`sysinfo` / `MSAcpi_ThermalZoneTemperature`) — report exact live
//! `Tctl/Tdie` and `CCD1 (Tdie)` temperatures out of the box.
//!
//! Priority cascade on Windows:
//! 1. **Native PawnIO Direct SMU / MSR** (`\\?\GLOBALROOT\Device\PawnIO` with embedded official signed
//!    `AMDFamily17.bin` & `IntelMSR.bin` modules — exact same register math as Linux `k10temp` &
//!    LibreHardwareMonitor `Amd17Cpu.cs`, <0.1ms, zero external processes!).
//! 2. **HWiNFO64 Shared Memory** (`Global\HWiNFO_SENS_SM2` — zero Admin required, <0.1ms).
//! 3. **MSI Afterburner / RTSS Shared Memory** (`MAHMSharedMemory` — zero Admin required, <0.1ms).
//! 4. **CoreTemp Shared Memory** (`CoreTempMappingObjectEx` / `CoreTempMappingObject` — zero Admin).
//! 5. **AIDA64 Shared Memory** (`AIDA64_SensorValues` XML — zero Admin).
//! 6. **Windows WMI & PerfCounter Cascade** (`root\LibreHardwareMonitor`, `root\OpenHardwareMonitor`,
//!    `root\WMI` `MSAcpi_ThermalZoneTemperature`, and non-admin `ThermalZoneInformation` counters).

#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use crate::models::{FanReading, SensorReading};
#[cfg(target_os = "windows")]
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct CpuTempSample {
    pub cpu_temp_c: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub source: Option<String>,
    pub extra_sensors: Vec<SensorReading>,
    pub fans: Vec<FanReading>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuVendor {
    Amd,
    Intel,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub struct CpuIdentity {
    pub vendor: CpuVendor,
    pub family: u32,
    pub model: u32,
}

impl Default for CpuIdentity {
    fn default() -> Self {
        Self {
            vendor: CpuVendor::Other,
            family: 0,
            model: 0,
        }
    }
}

/// Decodes AMD Family 17h / 19h / 1Ah `THM_TCON_CUR_TMP` (SMN register `0x00059800`) into `(tctl_c, tdie_c)`.
/// Matches Linux kernel `drivers/hwmon/k10temp.c` and LibreHardwareMonitor `Amd17Cpu.cs` bit-for-bit.
pub fn decode_amd_f17_tctl_tdie(raw: u32, cpu_brand: &str) -> Option<(f32, f32)> {
    if raw == 0 || raw == 0xFFFF_FFFF {
        return None;
    }
    const F17H_TEMP_RANGE_SEL_MASK: u32 = 0x80000;
    const F17H_TEMP_TJ_SEL_MASK: u32 = 0x30000;

    let temp_offset_flag = (raw & F17H_TEMP_RANGE_SEL_MASK) != 0
        || (raw & F17H_TEMP_TJ_SEL_MASK) == F17H_TEMP_TJ_SEL_MASK;
    let mut tctl = ((raw >> 21) * 125) as f32 * 0.001;
    if temp_offset_flag {
        tctl -= 49.0;
    }

    // Legacy Zen 1 / Zen+ X-SKU Tctl offsets (Zen 2/3/4/5 including Ryzen 7 5800X3D have 0.0°C offset)
    let offset = if cpu_brand.contains("1600X")
        || cpu_brand.contains("1700X")
        || cpu_brand.contains("1800X")
    {
        -20.0f32
    } else if cpu_brand.contains("Threadripper 19") || cpu_brand.contains("Threadripper 29") {
        -27.0f32
    } else if cpu_brand.contains("2700X") {
        -10.0f32
    } else {
        0.0f32
    };

    let tdie = (tctl + offset).clamp(-40.0, 140.0);
    if !tdie.is_finite() || tdie <= 1.0 || tdie > 130.0 {
        return None;
    }
    let round1 = |v: f32| (v * 10.0).round() / 10.0;
    Some((round1(tctl), round1(tdie)))
}

/// Decodes AMD Zen 2 / Zen 3 / Zen 4 / Zen 5 per-CCD die temperature register (`CCD1..CCD8`).
/// Verified against Ryzen 7 5800X3D (Family 19h Model 21h -> base `0x00059954`) and `k10temp.c` / `Amd17Cpu.cs`.
pub fn decode_amd_ccd_temp(raw: u32, require_valid_bit: bool) -> Option<f32> {
    if raw == 0 || raw == 0xFFFF_FFFF {
        return None;
    }
    const F17H_CCD_TEMP_VALID: u32 = 0x800;
    let valid = if require_valid_bit {
        (raw & F17H_CCD_TEMP_VALID) != 0
    } else {
        (raw & 0xFFF) > 0 && (raw & F17H_CCD_TEMP_VALID) != 0
    };
    if !valid {
        return None;
    }
    // Identical to Linux k10temp ((raw & 0x7FF) * 125 - 49_000) and LHM Amd17Cpu.cs ((raw & 0xFFF) * 125 - 305_000)
    let cur = raw & 0xFFF;
    let temp = ((cur as i32 * 125) - 305_000) as f32 * 0.001;
    if !temp.is_finite() || temp <= 1.0 || temp > 125.0 {
        return None;
    }
    Some((temp * 10.0).round() / 10.0)
}

/// Decodes Intel `IA32_PACKAGE_THERM_STATUS` (`0x1B1`) or `IA32_THERM_STATUS` (`0x19C`)
/// given `IA32_TEMPERATURE_TARGET` (`0x1A2`).
pub fn decode_intel_msr_temp(therm_status: u64, temp_target: Option<u64>) -> Option<f32> {
    // Bit 31 = Reading Valid
    if (therm_status & (1u64 << 31)) == 0 {
        return None;
    }
    let tj_max = temp_target
        .map(|v| ((v >> 16) & 0xFF) as f32)
        .filter(|&t| (60.0..=125.0).contains(&t))
        .unwrap_or(100.0);
    let digital_readout = ((therm_status >> 16) & 0x7F) as f32;
    let temp = tj_max - digital_readout;
    if !temp.is_finite() || temp <= 1.0 || temp > 130.0 {
        return None;
    }
    Some((temp * 10.0).round() / 10.0)
}

/// Scores how strongly a sensor label represents the primary CPU die/package temperature.
/// Returns `0` for non-CPU sensors (GPU, NVMe, VRM, PCH, motherboard, fan, etc.).
pub fn score_cpu_temp_label(label: &str) -> u32 {
    let l = label.to_lowercase();
    // Reject obvious non-CPU sensors
    if l.contains("gpu")
        || l.contains("vram")
        || l.contains("hotspot")
        || l.contains("hot spot")
        || l.contains("nvme")
        || l.contains("ssd")
        || l.contains("drive")
        || l.contains("disk")
        || l.contains("dimm")
        || l.contains("memory")
        || l.contains("pch")
        || l.contains("chipset")
        || l.contains("vrm")
        || l.contains("mos")
        || l.contains("ambient")
        || l.contains("water")
        || l.contains("liquid")
        || l.contains("fan")
        || l.contains("distance to tjmax")
        || l.contains("tjmax")
    {
        return 0;
    }

    if l.contains("tctl/tdie") || l.contains("tctl / tdie") {
        return 100;
    }
    if l.contains("cpu die (average)") || l.contains("core (tdie)") || l == "tdie" {
        return 96;
    }
    if l.contains("ccd1 (tdie)") || l.contains("cpu ccd1") {
        return 92;
    }
    if l.contains("cpu package") || l.contains("package id") || l == "package" {
        return 90;
    }
    if l.contains("tctl") || l.contains("tdie") {
        return 88;
    }
    if l == "cpu temperature" || l == "cpu" || l == "cpu1 temperature" || l.contains("cpu diode") {
        return 85;
    }
    if l.contains("core max") || l.contains("core average") || l.contains("cores (average)") {
        return 80;
    }
    if l.contains("ccd") && !l.contains("soc") {
        return 76;
    }
    if l.contains("cpu") && !l.contains("socket") && !l.contains("aux") && !l.contains("peci") {
        return 70;
    }
    if l.contains("cpu") {
        return 55;
    }
    if l.contains("pcore") || l.contains("core #0") || l.contains("core 0") {
        return 50;
    }
    0
}

pub fn score_gpu_temp_label(label: &str) -> u32 {
    let l = label.to_lowercase();
    if l.contains("memory") || l.contains("vram") || l.contains("vrm") {
        return 0;
    }
    if l == "gpu temperature" || l == "gpu core" || l.contains("gpu core") || l.contains("gpu edge")
    {
        return 95;
    }
    if l.contains("gpu") && !l.contains("hot spot") && !l.contains("hotspot") {
        return 80;
    }
    if l.contains("gpu") {
        return 50;
    }
    0
}

fn read_cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

/// Pure parser for HWiNFO64 Shared Memory (`Global\HWiNFO_SENS_SM2`, `#pragma pack(1)`).
pub fn parse_hwinfo_sm2(buf: &[u8]) -> Option<CpuTempSample> {
    if buf.len() < 44 {
        return None;
    }
    let sig = u32::from_le_bytes(buf[0..4].try_into().ok()?);
    // "HWiS" in little-endian = 0x53695748
    if sig != 0x5369_5748 {
        return None;
    }
    let reading_offset = u32::from_le_bytes(buf[32..36].try_into().ok()?) as usize;
    let reading_size = u32::from_le_bytes(buf[36..40].try_into().ok()?) as usize;
    let reading_count = u32::from_le_bytes(buf[40..44].try_into().ok()?) as usize;

    // Minimum v1 _HWiNFO_SENSORS_READING_ELEMENT size is 316 bytes
    if reading_size < 316 || reading_count == 0 || reading_count > 8192 {
        return None;
    }

    let mut best_cpu: Option<(u32, f32, String)> = None;
    let mut best_gpu: Option<(u32, f32)> = None;
    let mut extra_sensors: Vec<SensorReading> = Vec::new();
    let mut fans: Vec<FanReading> = Vec::new();

    for i in 0..reading_count {
        let start = reading_offset.checked_add(i.checked_mul(reading_size)?)?;
        let end = start.checked_add(316)?;
        if end > buf.len() {
            break;
        }
        let rec = &buf[start..end];
        let reading_type = u32::from_le_bytes(rec[0..4].try_into().ok()?);
        let label_orig = read_cstr(&rec[12..140]);
        let label_user = read_cstr(&rec[140..268]);
        let label = if !label_user.is_empty() {
            label_user
        } else {
            label_orig.clone()
        };
        if label.is_empty() {
            continue;
        }
        let val = f64::from_le_bytes(rec[284..292].try_into().ok()?);

        // SENSOR_TYPE_FAN == 3 (RPM)
        if reading_type == 3 {
            if val.is_finite() && (0.0..=15_000.0).contains(&val) && fans.len() < 12 {
                let rpm = val.round() as u32;
                if rpm > 0 || label.to_lowercase().contains("gpu") {
                    fans.push(FanReading {
                        label,
                        rpm,
                        percent: None,
                    });
                }
            }
            continue;
        }

        // SENSOR_TYPE_TEMP == 1
        if reading_type != 1 {
            continue;
        }
        if !val.is_finite() || val <= 1.0 || val > 130.0 {
            continue;
        }
        let temp_c = ((val as f32) * 10.0).round() / 10.0;
        let temp_label = if !label_orig.is_empty() {
            label_orig
        } else {
            label
        };

        let cpu_score = score_cpu_temp_label(&temp_label);
        if cpu_score > 0 {
            if best_cpu.as_ref().map(|(s, _, _)| cpu_score > *s).unwrap_or(true) {
                best_cpu = Some((cpu_score, temp_c, temp_label.clone()));
            }
            if extra_sensors.len() < 8 {
                extra_sensors.push(SensorReading {
                    label: temp_label.clone(),
                    temp_c,
                });
            }
        }
        let gpu_score = score_gpu_temp_label(&temp_label);
        if gpu_score > 0 && best_gpu.as_ref().map(|(s, _)| gpu_score > *s).unwrap_or(true) {
            best_gpu = Some((gpu_score, temp_c));
        }
    }

    if best_cpu.is_none() && best_gpu.is_none() && fans.is_empty() {
        return None;
    }
    Some(CpuTempSample {
        cpu_temp_c: best_cpu.map(|(_, t, _)| t),
        gpu_temp_c: best_gpu.map(|(_, t)| t),
        source: Some("HWiNFO64".to_string()),
        extra_sensors,
        fans,
    })
}

/// Pure parser for MSI Afterburner / RTSS Shared Memory (`MAHMSharedMemory`).
pub fn parse_afterburner_mahm(buf: &[u8]) -> Option<CpuTempSample> {
    if buf.len() < 24 {
        return None;
    }
    let sig = u32::from_le_bytes(buf[0..4].try_into().ok()?);
    // Accept both little-endian 'MAHM' (0x4D48414D) and multi-char literal (0x4D41484D)
    if sig != 0x4D41_484D && sig != 0x4D48_414D {
        return None;
    }
    let header_size = u32::from_le_bytes(buf[8..12].try_into().ok()?) as usize;
    let entry_count = u32::from_le_bytes(buf[12..16].try_into().ok()?) as usize;
    let entry_size = u32::from_le_bytes(buf[16..20].try_into().ok()?) as usize;

    // 5 * 260 bytes of strings + 4-byte f32 data = 1304 minimum
    if header_size < 20 || entry_size < 1304 || entry_count == 0 || entry_count > 1024 {
        return None;
    }

    let mut best_cpu: Option<(u32, f32)> = None;
    let mut best_gpu: Option<(u32, f32)> = None;
    let mut extra_sensors: Vec<SensorReading> = Vec::new();
    let mut fans: Vec<FanReading> = Vec::new();

    for i in 0..entry_count {
        let start = header_size.checked_add(i.checked_mul(entry_size)?)?;
        let end = start.checked_add(1304)?;
        if end > buf.len() {
            break;
        }
        let rec = &buf[start..end];
        let name = read_cstr(&rec[0..260]);
        let units = read_cstr(&rec[260..520]);
        let val = f32::from_le_bytes(rec[1300..1304].try_into().ok()?);
        if !val.is_finite() {
            continue;
        }
        let units_l = units.to_lowercase();
        let name_l = name.to_lowercase();

        if units_l.contains("rpm") || name_l.contains("tachometer") {
            if (0.0..=15_000.0).contains(&val) && fans.len() < 8 {
                fans.push(FanReading {
                    label: name.clone(),
                    rpm: val.round() as u32,
                    percent: None,
                });
            }
            continue;
        }

        if val <= 1.0 || val > 130.0 {
            continue;
        }
        // Only temperature entries
        if !units_l.contains('c') && !units.contains('°') && !name_l.contains("temp") {
            continue;
        }
        let temp_c = (val * 10.0).round() / 10.0;
        let cpu_score = score_cpu_temp_label(&name);
        if cpu_score > 0 {
            if best_cpu.as_ref().map(|(s, _)| cpu_score > *s).unwrap_or(true) {
                best_cpu = Some((cpu_score, temp_c));
            }
            if extra_sensors.len() < 8 {
                extra_sensors.push(SensorReading {
                    label: name.clone(),
                    temp_c,
                });
            }
        }
        let gpu_score = score_gpu_temp_label(&name);
        if gpu_score > 0 && best_gpu.as_ref().map(|(s, _)| gpu_score > *s).unwrap_or(true) {
            best_gpu = Some((gpu_score, temp_c));
        }
    }

    if best_cpu.is_none() && best_gpu.is_none() && fans.is_empty() {
        return None;
    }
    Some(CpuTempSample {
        cpu_temp_c: best_cpu.map(|(_, t)| t),
        gpu_temp_c: best_gpu.map(|(_, t)| t),
        source: Some("MSI Afterburner".to_string()),
        extra_sensors,
        fans,
    })
}

/// Pure parser for CoreTemp Shared Memory (`CoreTempMappingObjectEx` / `CoreTempMappingObject`).
pub fn parse_coretemp_shm(buf: &[u8]) -> Option<CpuTempSample> {
    // sizeof(CoreTempSharedData) == 2688 bytes
    if buf.len() < 2688 {
        return None;
    }
    let core_cnt = u32::from_le_bytes(buf[1536..1540].try_into().ok()?) as usize;
    let cpu_cnt = u32::from_le_bytes(buf[1540..1544].try_into().ok()?) as usize;
    let total_entries = core_cnt.saturating_mul(cpu_cnt.max(1)).clamp(1, 256);
    let is_fahrenheit = buf[2684] != 0;
    let is_delta = buf[2685] != 0;

    let mut max_temp: Option<f32> = None;
    let mut extra_sensors: Vec<SensorReading> = Vec::new();

    for i in 0..total_entries {
        let off = 1544 + i * 4;
        let raw = f32::from_le_bytes(buf[off..off + 4].try_into().ok()?);
        if !raw.is_finite() || raw == 0.0 {
            continue;
        }
        let mut temp_c = raw;
        if is_delta {
            let tj_max = u32::from_le_bytes(buf[1024..1028].try_into().ok()?) as f32;
            if (60.0..=125.0).contains(&tj_max) {
                temp_c = tj_max - raw;
            }
        } else if is_fahrenheit {
            temp_c = (raw - 32.0) * (5.0 / 9.0);
        }
        if !temp_c.is_finite() || temp_c <= 1.0 || temp_c > 130.0 {
            continue;
        }
        let rounded = (temp_c * 10.0).round() / 10.0;
        if max_temp.map(|m| rounded > m).unwrap_or(true) {
            max_temp = Some(rounded);
        }
        if extra_sensors.len() < 4 {
            extra_sensors.push(SensorReading {
                label: format!("Core #{}", i),
                temp_c: rounded,
            });
        }
    }

    let cpu_temp_c = max_temp?;
    Some(CpuTempSample {
        cpu_temp_c: Some(cpu_temp_c),
        gpu_temp_c: None,
        source: Some("CoreTemp".to_string()),
        extra_sensors,
        fans: Vec::new(),
    })
}

/// Pure parser for AIDA64 Shared Memory (`AIDA64_SensorValues` XML fragment).
pub fn parse_aida64_xml(xml: &str) -> Option<CpuTempSample> {
    if !xml.contains("<temp>") && !xml.contains("<fan>") {
        return None;
    }
    let mut best_cpu: Option<(u32, f32)> = None;
    let mut best_gpu: Option<(u32, f32)> = None;
    let mut extra_sensors: Vec<SensorReading> = Vec::new();
    let mut fans: Vec<FanReading> = Vec::new();

    let extract_tag = |block: &str, tag: &str| -> Option<String> {
        let open = format!("<{}>", tag);
        let close = format!("</{}>", tag);
        let s = block.find(&open)? + open.len();
        let e = block[s..].find(&close)?;
        Some(block[s..s + e].trim().to_string())
    };

    let mut rest = xml;
    while let Some(start) = rest.find("<temp>") {
        let after = &rest[start + 6..];
        let Some(end) = after.find("</temp>") else {
            break;
        };
        let block = &after[..end];
        rest = &after[end + 7..];

        let id = extract_tag(block, "id").unwrap_or_default();
        let label = extract_tag(block, "label").unwrap_or_else(|| id.clone());
        let val_str = extract_tag(block, "value").unwrap_or_default();
        let Ok(val) = val_str.replace(',', ".").parse::<f32>() else {
            continue;
        };
        if !val.is_finite() || val <= 1.0 || val > 130.0 {
            continue;
        }
        let temp_c = (val * 10.0).round() / 10.0;
        let id_up = id.to_uppercase();

        let id_score = match id_up.as_str() {
            "TCPUDIODE" => 100,
            "TCPUCCD1" => 95,
            "TCPUPKG" => 92,
            "TCPU" => 88,
            _ if id_up.starts_with("TCC-") => 78,
            _ => 0,
        };
        let cpu_score = id_score.max(score_cpu_temp_label(&label));
        if cpu_score > 0 {
            if best_cpu.as_ref().map(|(s, _)| cpu_score > *s).unwrap_or(true) {
                best_cpu = Some((cpu_score, temp_c));
            }
            if extra_sensors.len() < 8 {
                extra_sensors.push(SensorReading {
                    label: label.clone(),
                    temp_c,
                });
            }
        }
        let gpu_score = if id_up == "TGPU1DIO" || id_up == "TGPU1" {
            95
        } else {
            score_gpu_temp_label(&label)
        };
        if gpu_score > 0 && best_gpu.as_ref().map(|(s, _)| gpu_score > *s).unwrap_or(true) {
            best_gpu = Some((gpu_score, temp_c));
        }
    }

    // Also extract AIDA64 `<fan>` RPM blocks
    let mut fan_rest = xml;
    while let Some(start) = fan_rest.find("<fan>") {
        let after = &fan_rest[start + 5..];
        let Some(end) = after.find("</fan>") else {
            break;
        };
        let block = &after[..end];
        fan_rest = &after[end + 6..];
        let label = extract_tag(block, "label")
            .or_else(|| extract_tag(block, "id"))
            .unwrap_or_default();
        let val_str = extract_tag(block, "value").unwrap_or_default();
        if let Ok(rpm_f) = val_str.replace(',', ".").parse::<f32>() {
            if !label.is_empty()
                && rpm_f.is_finite()
                && (0.0..=15_000.0).contains(&rpm_f)
                && fans.len() < 12
            {
                fans.push(FanReading {
                    label,
                    rpm: rpm_f.round() as u32,
                    percent: None,
                });
            }
        }
    }

    if best_cpu.is_none() && best_gpu.is_none() && fans.is_empty() {
        return None;
    }
    Some(CpuTempSample {
        cpu_temp_c: best_cpu.map(|(_, t)| t),
        gpu_temp_c: best_gpu.map(|(_, t)| t),
        source: Some("AIDA64".to_string()),
        extra_sensors,
        fans,
    })
}

/// Detects CPU vendor, family, and model using hardware CPUID on x86_64.
pub fn detect_cpu_identity() -> CpuIdentity {
    #[cfg(target_arch = "x86_64")]
    {
        #[allow(unused_unsafe)]
        unsafe {
            let l0 = std::arch::x86_64::__cpuid(0);
            let mut vendor_bytes = [0u8; 12];
            vendor_bytes[0..4].copy_from_slice(&l0.ebx.to_le_bytes());
            vendor_bytes[4..8].copy_from_slice(&l0.edx.to_le_bytes());
            vendor_bytes[8..12].copy_from_slice(&l0.ecx.to_le_bytes());
            let vendor = match &vendor_bytes {
                b"AuthenticAMD" => CpuVendor::Amd,
                b"GenuineIntel" => CpuVendor::Intel,
                _ => CpuVendor::Other,
            };

            let l1 = std::arch::x86_64::__cpuid(1);
            let base_family = (l1.eax >> 8) & 0x0F;
            let ext_family = (l1.eax >> 20) & 0xFF;
            let base_model = (l1.eax >> 4) & 0x0F;
            let ext_model = (l1.eax >> 16) & 0x0F;

            let family = if base_family == 0x0F {
                base_family + ext_family
            } else {
                base_family
            };
            let model = if base_family == 0x06 || base_family == 0x0F {
                (ext_model << 4) | base_model
            } else {
                base_model
            };

            CpuIdentity {
                vendor,
                family,
                model,
            }
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        CpuIdentity::default()
    }
}

/// Checks whether the official Microsoft WHQL-signed PawnIO kernel sensor driver is installed on Windows.
pub fn is_pawnio_installed() -> bool {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;

        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let uninstall_paths = [
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PawnIO",
            "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PawnIO",
            "SYSTEM\\CurrentControlSet\\Services\\PawnIO",
        ];
        for path in uninstall_paths {
            if hklm.open_subkey_with_flags(path, KEY_READ).is_ok() {
                return true;
            }
            if hklm
                .open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY)
                .is_ok()
            {
                return true;
            }
        }
        win32_sensors::can_open_pawnio_device()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Downloads and silently installs the official Microsoft WHQL-signed PawnIO driver (`namazso/PawnIO.Setup`)
/// so PrimeStation can read AMD Ryzen (5800X3D, Zen 1-5) & Intel Core temperatures directly from hardware!
pub async fn install_pawnio_driver() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let urls = [
            "https://github.com/namazso/PawnIO.Setup/releases/latest/download/PawnIO_setup.exe",
            "https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe",
        ];

        crate::logger::info("sensors", "Downloading official WHQL-signed PawnIO_setup.exe...");
        let client = crate::cache::shared_http_client();
        let mut bytes_opt: Option<Vec<u8>> = None;
        let mut last_err = String::new();
        for url in urls {
            match client
                .get(url)
                .timeout(Duration::from_secs(45))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(b) if b.len() > 32_768 => {
                        bytes_opt = Some(b.to_vec());
                        break;
                    }
                    Ok(b) => last_err = format!("Downloaded PawnIO_setup.exe too small ({} bytes)", b.len()),
                    Err(e) => last_err = e.to_string(),
                },
                Ok(resp) => last_err = format!("HTTP {}", resp.status()),
                Err(e) => last_err = e.to_string(),
            }
        }
        let bytes = bytes_opt.ok_or_else(|| {
            format!(
                "Failed to download PawnIO driver setup ({})",
                if last_err.is_empty() { "network error" } else { &last_err }
            )
        })?;

        let tmp_path = std::env::temp_dir().join("PrimeStation_PawnIO_setup.exe");
        std::fs::write(&tmp_path, &bytes).map_err(|e| e.to_string())?;
        let path_str = tmp_path.to_string_lossy().to_string();

        crate::logger::info(
            "sensors",
            &format!("Running PawnIO_setup.exe -install -silent (elevated={})", crate::system::is_process_elevated()),
        );

        let install_res = tokio::task::spawn_blocking(move || -> Result<(), String> {
            let status = if crate::system::is_process_elevated() {
                std::process::Command::new(&path_str)
                    .args(["-install", "-silent"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status()
                    .map_err(|e| e.to_string())?
            } else {
                let ps = r#"$p = Start-Process -FilePath $env:PRIME_PAWNIO_EXE -ArgumentList '-install','-silent' -Verb RunAs -PassThru -Wait; exit $p.ExitCode"#;
                std::process::Command::new("powershell")
                    .env("PRIME_PAWNIO_EXE", &path_str)
                    .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status()
                    .map_err(|e| e.to_string())?
            };
            let _ = std::fs::remove_file(&path_str);
            // Exit code 0 = success, 3010 = ERROR_SUCCESS_REBOOT_REQUIRED
            let code = status.code().unwrap_or(-1);
            if status.success() || code == 3010 {
                Ok(())
            } else {
                Err(format!(
                    "PawnIO installer exited with code {} (UAC cancelled or failed)",
                    code
                ))
            }
        })
        .await
        .map_err(|e| e.to_string())?;

        install_res?;
        crate::logger::info("sensors", "PawnIO driver installed successfully!");
        Ok("PawnIO installed".to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("PawnIO hardware sensor driver is only needed on Windows.".to_string())
    }
}

/// Stateful background Windows CPU sensor engine owned by `TelemetryMonitor`.
pub struct WindowsSensorEngine {
    #[cfg(target_os = "windows")]
    cpu_identity: CpuIdentity,
    #[cfg(target_os = "windows")]
    cpu_brand: String,
    #[cfg(target_os = "windows")]
    pawnio: Option<win32_sensors::PawnIoCpuSession>,
    #[cfg(target_os = "windows")]
    last_pawnio_attempt: Instant,
    #[cfg(target_os = "windows")]
    last_wmi_poll: Instant,
    #[cfg(target_os = "windows")]
    last_wmi_sample: Option<CpuTempSample>,
    #[cfg(target_os = "windows")]
    wmi_empty_streak: u32,
    #[cfg(target_os = "windows")]
    last_wmi_fan_poll: Instant,
    #[cfg(target_os = "windows")]
    cached_wmi_fans: Vec<FanReading>,
    #[cfg(target_os = "windows")]
    wmi_fan_empty_streak: u32,
    #[cfg(target_os = "windows")]
    logged_source: Option<String>,
}

impl WindowsSensorEngine {
    pub fn new(cpu_brand: String) -> Self {
        #[cfg(target_os = "windows")]
        {
            let cpu_identity = detect_cpu_identity();
            crate::logger::info(
                "sensors",
                &format!(
                    "CPU sensor engine init: brand='{}' vendor={:?} family=0x{:X} model=0x{:X} elevated={} pawnio_installed={}",
                    cpu_brand,
                    cpu_identity.vendor,
                    cpu_identity.family,
                    cpu_identity.model,
                    crate::system::is_process_elevated(),
                    is_pawnio_installed()
                ),
            );
            Self {
                cpu_identity,
                cpu_brand,
                pawnio: None,
                last_pawnio_attempt: Instant::now() - Duration::from_secs(60),
                last_wmi_poll: Instant::now() - Duration::from_secs(60),
                last_wmi_sample: None,
                wmi_empty_streak: 0,
                last_wmi_fan_poll: Instant::now() - Duration::from_secs(60),
                cached_wmi_fans: Vec::new(),
                wmi_fan_empty_streak: 0,
                logged_source: None,
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = cpu_brand;
            Self {}
        }
    }

    pub fn force_reprobe(&mut self) {
        #[cfg(target_os = "windows")]
        {
            self.pawnio = None;
            self.last_pawnio_attempt = Instant::now() - Duration::from_secs(60);
            self.last_wmi_poll = Instant::now() - Duration::from_secs(60);
            self.wmi_empty_streak = 0;
        }
    }

    pub fn poll(&mut self) -> Option<CpuTempSample> {
        #[cfg(target_os = "windows")]
        {
            // TIER 1: Direct PawnIO Hardware Driver (AMD Ryzen 5800X3D SMN 0x59800 / Intel MSR 0x1B1)
            if self.pawnio.is_none()
                && self.last_pawnio_attempt.elapsed() >= Duration::from_secs(12)
            {
                self.last_pawnio_attempt = Instant::now();
                self.pawnio = win32_sensors::PawnIoCpuSession::open(self.cpu_identity);
            }
            if let Some(ref session) = self.pawnio {
                if let Some(mut sample) = session.read_temperature(&self.cpu_brand) {
                    self.log_source_once(sample.source.as_deref());
                    sample.fans = self.poll_fans_only();
                    return Some(sample);
                }
            }

            // TIER 2-5: Zero-overhead, Zero-Admin Native Shared Memory Readers (<0.1ms)
            if let Some(sample) = win32_sensors::read_hwinfo_shared_memory() {
                if sample.cpu_temp_c.is_some() {
                    self.log_source_once(sample.source.as_deref());
                    return Some(sample);
                }
            }
            if let Some(sample) = win32_sensors::read_afterburner_shared_memory() {
                if sample.cpu_temp_c.is_some() {
                    self.log_source_once(sample.source.as_deref());
                    return Some(sample);
                }
            }
            if let Some(sample) = win32_sensors::read_coretemp_shared_memory() {
                if sample.cpu_temp_c.is_some() {
                    self.log_source_once(sample.source.as_deref());
                    return Some(sample);
                }
            }
            if let Some(sample) = win32_sensors::read_aida64_shared_memory() {
                if sample.cpu_temp_c.is_some() {
                    self.log_source_once(sample.source.as_deref());
                    return Some(sample);
                }
            }

            // TIER 6: WMI (LibreHardwareMonitor / OpenHardwareMonitor / MSAcpi / Non-admin PerfCounter)
            // Smart-throttled: 8s when active, 25s backoff when empty so PowerShell never uses CPU!
            let interval = if self.wmi_empty_streak >= 2 {
                Duration::from_secs(25)
            } else {
                Duration::from_secs(8)
            };
            if self.last_wmi_poll.elapsed() >= interval {
                self.last_wmi_poll = Instant::now();
                let res = win32_sensors::query_wmi_and_perfcounter_cpu_temp();
                if res.as_ref().and_then(|s| s.cpu_temp_c).is_some() {
                    self.wmi_empty_streak = 0;
                    self.log_source_once(res.as_ref().and_then(|s| s.source.as_deref()));
                    self.last_wmi_sample = res;
                } else {
                    self.wmi_empty_streak = self.wmi_empty_streak.saturating_add(1);
                    self.last_wmi_sample = None;
                }
            }
            return self.last_wmi_sample.clone();
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }

    /// Collects live Fan RPM sensors from HWiNFO64 / MSI Afterburner / AIDA64 zero-CPU shared memory
    /// and smart-throttled LibreHardwareMonitor / OpenHardwareMonitor WMI even when PawnIO handles CPU °C!
    #[cfg(target_os = "windows")]
    pub fn poll_fans_only(&mut self) -> Vec<FanReading> {
        let mut out: Vec<FanReading> = Vec::new();
        let mut merge = |list: Vec<FanReading>| {
            for f in list {
                if !out.iter().any(|e| e.label.eq_ignore_ascii_case(&f.label)) && out.len() < 10 {
                    out.push(f);
                }
            }
        };
        if let Some(s) = win32_sensors::read_hwinfo_shared_memory() {
            merge(s.fans);
        }
        if let Some(s) = win32_sensors::read_afterburner_shared_memory() {
            merge(s.fans);
        }
        if let Some(s) = win32_sensors::read_aida64_shared_memory() {
            merge(s.fans);
        }
        if !out.is_empty() {
            return out;
        }
        let interval = if self.wmi_fan_empty_streak >= 2 {
            Duration::from_secs(30)
        } else {
            Duration::from_secs(6)
        };
        if self.last_wmi_fan_poll.elapsed() >= interval {
            self.last_wmi_fan_poll = Instant::now();
            let fans = win32_sensors::query_wmi_fan_rpms();
            if fans.is_empty() {
                self.wmi_fan_empty_streak = self.wmi_fan_empty_streak.saturating_add(1);
            } else {
                self.wmi_fan_empty_streak = 0;
            }
            self.cached_wmi_fans = fans;
        }
        self.cached_wmi_fans.clone()
    }

    #[cfg(target_os = "windows")]
    fn log_source_once(&mut self, source: Option<&str>) {
        let Some(src) = source else {
            return;
        };
        if self.logged_source.as_deref() != Some(src) {
            self.logged_source = Some(src.to_string());
            crate::logger::info("sensors", &format!("Active CPU temperature source -> {}", src));
        }
    }
}

#[cfg(target_os = "windows")]
mod win32_sensors {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    type HANDLE = *mut c_void;
    type BOOL = i32;

    const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
    const FILE_MAP_READ: u32 = 0x0004;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const WAIT_ABANDONED: u32 = 0x0000_0080;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // Official PawnIO IOCTLs (namazso/PawnIO pawnio_um.h)
    const PAWNIO_DEVICE_TYPE: u32 = 41394u32 << 16;
    const IOCTL_PIO_LOAD_BINARY: u32 = PAWNIO_DEVICE_TYPE | (0x821u32 << 2);
    const IOCTL_PIO_EXECUTE_FN: u32 = PAWNIO_DEVICE_TYPE | (0x841u32 << 2);
    const FN_NAME_LENGTH: usize = 32;

    // Official signed LGPL-2.1 PawnIO bytecode modules from namazso/PawnIO.Modules
    static AMD_FAMILY17_MOD: &[u8] = include_bytes!("../resources/pawnio/AMDFamily17.bin");
    static INTEL_MSR_MOD: &[u8] = include_bytes!("../resources/pawnio/IntelMSR.bin");

    // AMD Family 17h / 19h / 1Ah SMN temperature registers (k10temp / Amd17Cpu.cs)
    const F17H_THM_TCON_CUR_TMP: u64 = 0x0005_9800;
    const F17H_M70H_CCD1_TEMP: u64 = 0x0005_9954; // Zen 2 & Zen 3 (incl. Ryzen 7 5800X3D!)
    const F17H_M61H_CCD1_TEMP: u64 = 0x0005_9B08; // Zen 4 Raphael & Zen 5 Granite Ridge
    const F1AH_M00H_CCD1_TEMP: u64 = 0x0005_99F0; // Zen 5 Turin

    #[repr(C)]
    struct MemoryBasicInformation {
        base_address: *mut c_void,
        allocation_base: *mut c_void,
        allocation_protect: u32,
        partition_id: u16,
        _pad: u16,
        region_size: usize,
        state: u32,
        protect: u32,
        type_: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *mut c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: HANDLE,
        ) -> HANDLE;
        fn DeviceIoControl(
            hDevice: HANDLE,
            dwIoControlCode: u32,
            lpInBuffer: *const c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> BOOL;
        fn OpenMutexW(dwDesiredAccess: u32, bInheritHandle: BOOL, lpName: *const u16) -> HANDLE;
        fn CreateMutexW(
            lpMutexAttributes: *mut c_void,
            bInitialOwner: BOOL,
            lpName: *const u16,
        ) -> HANDLE;
        fn WaitForSingleObject(hHandle: HANDLE, dwMilliseconds: u32) -> u32;
        fn ReleaseMutex(hMutex: HANDLE) -> BOOL;
        fn OpenFileMappingW(
            dwDesiredAccess: u32,
            bInheritHandle: BOOL,
            lpName: *const u16,
        ) -> HANDLE;
        fn MapViewOfFile(
            hFileMappingObject: HANDLE,
            dwDesiredAccess: u32,
            dwFileOffsetHigh: u32,
            dwFileOffsetLow: u32,
            dwNumberOfBytesToMap: usize,
        ) -> *const c_void;
        fn UnmapViewOfFile(lpBaseAddress: *const c_void) -> BOOL;
        fn VirtualQuery(
            lpAddress: *const c_void,
            lpBuffer: *mut MemoryBasicInformation,
            dwLength: usize,
        ) -> usize;
        fn CloseHandle(hObject: HANDLE) -> BOOL;
    }

    fn to_wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open_pawnio_raw_handle() -> Option<HANDLE> {
        for dev_path in [r"\\?\GLOBALROOT\Device\PawnIO", r"\\.\PawnIO"] {
            let wide = to_wide_z(dev_path);
            let h = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null_mut(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    std::ptr::null_mut(),
                )
            };
            if !h.is_null() && h != INVALID_HANDLE_VALUE {
                return Some(h);
            }
        }
        None
    }

    pub fn can_open_pawnio_device() -> bool {
        if let Some(h) = open_pawnio_raw_handle() {
            unsafe {
                CloseHandle(h);
            }
            true
        } else {
            false
        }
    }

    struct ScopedMutex(HANDLE);
    impl ScopedMutex {
        fn lock(name: &str, create_if_missing: bool, timeout_ms: u32) -> Option<Self> {
            let wide = to_wide_z(name);
            let h = unsafe {
                let opened = OpenMutexW(SYNCHRONIZE, 0, wide.as_ptr());
                if !opened.is_null() && opened != INVALID_HANDLE_VALUE {
                    opened
                } else if create_if_missing {
                    CreateMutexW(std::ptr::null_mut(), 0, wide.as_ptr())
                } else {
                    std::ptr::null_mut()
                }
            };
            if h.is_null() || h == INVALID_HANDLE_VALUE {
                return None;
            }
            let wait = unsafe { WaitForSingleObject(h, timeout_ms) };
            if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
                Some(Self(h))
            } else {
                unsafe {
                    CloseHandle(h);
                }
                None
            }
        }
    }
    impl Drop for ScopedMutex {
        fn drop(&mut self) {
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }

    pub struct PawnIoCpuSession {
        handle: HANDLE,
        identity: CpuIdentity,
    }

    // SAFETY: PawnIO kernel device handle is safe to keep on the dedicated telemetry thread.
    unsafe impl Send for PawnIoCpuSession {}

    impl Drop for PawnIoCpuSession {
        fn drop(&mut self) {
            if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
                unsafe {
                    CloseHandle(self.handle);
                }
            }
        }
    }

    impl PawnIoCpuSession {
        pub fn open(identity: CpuIdentity) -> Option<Self> {
            let module_bytes: &[u8] = match identity.vendor {
                CpuVendor::Amd if identity.family >= 0x17 => AMD_FAMILY17_MOD,
                CpuVendor::Intel => INTEL_MSR_MOD,
                _ => return None,
            };

            let handle = open_pawnio_raw_handle()?;
            let mut returned: u32 = 0;
            let loaded = unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_PIO_LOAD_BINARY,
                    module_bytes.as_ptr() as *const c_void,
                    module_bytes.len() as u32,
                    std::ptr::null_mut(),
                    0,
                    &mut returned,
                    std::ptr::null_mut(),
                )
            };
            if loaded == 0 {
                unsafe {
                    CloseHandle(handle);
                }
                crate::logger::warn("sensors", "PawnIO opened but failed to load CPU bytecode module");
                return None;
            }

            crate::logger::info(
                "sensors",
                &format!(
                    "PawnIO direct CPU sensor module loaded ({:?}, family=0x{:X}, model=0x{:X})",
                    identity.vendor, identity.family, identity.model
                ),
            );
            Some(Self { handle, identity })
        }

        fn execute_u64(&self, fn_name: &str, input: &[u64]) -> Option<u64> {
            let name_bytes = fn_name.as_bytes();
            if name_bytes.len() >= FN_NAME_LENGTH {
                return None;
            }
            let mut in_buf = vec![0u8; FN_NAME_LENGTH + input.len() * 8];
            in_buf[..name_bytes.len()].copy_from_slice(name_bytes);
            for (i, &val) in input.iter().enumerate() {
                let off = FN_NAME_LENGTH + i * 8;
                in_buf[off..off + 8].copy_from_slice(&val.to_le_bytes());
            }

            let mut out_val: u64 = 0;
            let mut bytes_ret: u32 = 0;
            let ok = unsafe {
                DeviceIoControl(
                    self.handle,
                    IOCTL_PIO_EXECUTE_FN,
                    in_buf.as_ptr() as *const c_void,
                    in_buf.len() as u32,
                    (&mut out_val as *mut u64) as *mut c_void,
                    8,
                    &mut bytes_ret,
                    std::ptr::null_mut(),
                )
            };
            if ok != 0 && bytes_ret >= 8 {
                Some(out_val)
            } else {
                None
            }
        }

        pub fn read_temperature(&self, cpu_brand: &str) -> Option<CpuTempSample> {
            match self.identity.vendor {
                CpuVendor::Amd => self.read_amd_ryzen_temp(cpu_brand),
                CpuVendor::Intel => self.read_intel_temp(),
                CpuVendor::Other => None,
            }
        }

        fn read_amd_ryzen_temp(&self, cpu_brand: &str) -> Option<CpuTempSample> {
            // Respect the standard cross-tool PCI bus mutex (shared with HWiNFO / LHM / Ryzen Master)
            let _pci_guard = ScopedMutex::lock("Global\\Access_PCI", true, 50);

            let raw_tctl = self.execute_u64("ioctl_read_smn", &[F17H_THM_TCON_CUR_TMP])? as u32;
            let mut sensors: Vec<SensorReading> = Vec::new();
            let mut primary_temp: Option<f32> = None;

            if let Some((tctl, tdie)) = decode_amd_f17_tctl_tdie(raw_tctl, cpu_brand) {
                primary_temp = Some(tdie);
                if (tctl - tdie).abs() >= 0.5 {
                    sensors.push(SensorReading {
                        label: "CPU (Tdie)".to_string(),
                        temp_c: tdie,
                    });
                    sensors.push(SensorReading {
                        label: "CPU (Tctl)".to_string(),
                        temp_c: tctl,
                    });
                } else {
                    sensors.push(SensorReading {
                        label: "CPU (Tctl/Tdie)".to_string(),
                        temp_c: tdie,
                    });
                }
            }

            // Per-CCD die temperatures (Zen 2 / Zen 3 Vermeer 5800X3D / Zen 4 / Zen 5)
            let is_zen5_turin = self.identity.family == 0x1A && self.identity.model <= 0x2F;
            let (ccd_base, ccd_count) = if is_zen5_turin {
                (F1AH_M00H_CCD1_TEMP, 8u64)
            } else if (self.identity.family == 0x19 && self.identity.model == 0x61)
                || (self.identity.family == 0x1A && self.identity.model >= 0x40)
            {
                (F17H_M61H_CCD1_TEMP, 8u64)
            } else {
                // Family 17h (Zen 2) & Family 19h Model 21h (Zen 3 Vermeer — Ryzen 7 5800X3D!)
                (F17H_M70H_CCD1_TEMP, 8u64)
            };

            let mut max_ccd: Option<f32> = None;
            for i in 0..ccd_count {
                if let Some(raw_ccd) = self.execute_u64("ioctl_read_smn", &[ccd_base + i * 4]) {
                    if let Some(ccd_t) = decode_amd_ccd_temp(raw_ccd as u32, is_zen5_turin) {
                        sensors.push(SensorReading {
                            label: format!("CCD{} (Tdie)", i + 1),
                            temp_c: ccd_t,
                        });
                        if max_ccd.map(|m| ccd_t > m).unwrap_or(true) {
                            max_ccd = Some(ccd_t);
                        }
                    }
                }
            }

            let cpu_temp_c = primary_temp.or(max_ccd)?;
            Some(CpuTempSample {
                cpu_temp_c: Some(cpu_temp_c),
                gpu_temp_c: None,
                source: Some("PawnIO (AMD Ryzen SMU)".to_string()),
                extra_sensors: sensors,
                fans: Vec::new(),
            })
        }

        fn read_intel_temp(&self) -> Option<CpuTempSample> {
            let target = self.execute_u64("ioctl_read_msr", &[0x1A2]);
            // Prefer IA32_PACKAGE_THERM_STATUS (0x1B1), fallback to IA32_THERM_STATUS (0x19C)
            let pkg = self
                .execute_u64("ioctl_read_msr", &[0x1B1])
                .and_then(|v| decode_intel_msr_temp(v, target));
            let core0 = if pkg.is_none() {
                self.execute_u64("ioctl_read_msr", &[0x19C])
                    .and_then(|v| decode_intel_msr_temp(v, target))
            } else {
                None
            };
            let temp = pkg.or(core0)?;
            Some(CpuTempSample {
                cpu_temp_c: Some(temp),
                gpu_temp_c: None,
                source: Some("PawnIO (Intel MSR)".to_string()),
                extra_sensors: vec![SensorReading {
                    label: "CPU Package".to_string(),
                    temp_c: temp,
                }],
                fans: Vec::new(),
            })
        }
    }

    /// Safely copies bytes out of a named Windows shared memory block using `VirtualQuery` bounds.
    fn read_shared_memory_bytes(name: &str, max_bytes: usize) -> Option<Vec<u8>> {
        let wide = to_wide_z(name);
        let h_map = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, wide.as_ptr()) };
        if h_map.is_null() || h_map == INVALID_HANDLE_VALUE {
            return None;
        }
        let ptr = unsafe { MapViewOfFile(h_map, FILE_MAP_READ, 0, 0, 0) };
        if ptr.is_null() {
            unsafe {
                CloseHandle(h_map);
            }
            return None;
        }

        let mut mbi = std::mem::MaybeUninit::<MemoryBasicInformation>::zeroed();
        let queried = unsafe {
            VirtualQuery(
                ptr,
                mbi.as_mut_ptr(),
                std::mem::size_of::<MemoryBasicInformation>(),
            )
        };
        let copy_len = if queried > 0 {
            let info = unsafe { mbi.assume_init() };
            info.region_size.min(max_bytes)
        } else {
            0
        };

        let out = if copy_len > 0 {
            let mut vec = vec![0u8; copy_len];
            unsafe {
                std::ptr::copy_nonoverlapping(ptr as *const u8, vec.as_mut_ptr(), copy_len);
            }
            Some(vec)
        } else {
            None
        };

        unsafe {
            UnmapViewOfFile(ptr);
            CloseHandle(h_map);
        }
        out
    }

    pub fn read_hwinfo_shared_memory() -> Option<CpuTempSample> {
        let _guard = ScopedMutex::lock("Global\\HWiNFO_SM2_MUTEX", false, 30);
        let bytes = read_shared_memory_bytes("Global\\HWiNFO_SENS_SM2", 2 * 1024 * 1024)?;
        parse_hwinfo_sm2(&bytes)
    }

    pub fn read_afterburner_shared_memory() -> Option<CpuTempSample> {
        let bytes = read_shared_memory_bytes("MAHMSharedMemory", 2 * 1024 * 1024)?;
        parse_afterburner_mahm(&bytes)
    }

    pub fn read_coretemp_shared_memory() -> Option<CpuTempSample> {
        let bytes = read_shared_memory_bytes("CoreTempMappingObjectEx", 65_536)
            .or_else(|| read_shared_memory_bytes("CoreTempMappingObject", 65_536))?;
        parse_coretemp_shm(&bytes)
    }

    pub fn read_aida64_shared_memory() -> Option<CpuTempSample> {
        let bytes = read_shared_memory_bytes("AIDA64_SensorValues", 512 * 1024)?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let xml = String::from_utf8_lossy(&bytes[..end]);
        parse_aida64_xml(&xml)
    }

    /// Queries LibreHardwareMonitor WMI, OpenHardwareMonitor WMI, MSAcpi_ThermalZoneTemperature,
    /// and non-admin Windows ThermalZoneInformation Performance Counters in a single fast call.
    pub fn query_wmi_and_perfcounter_cpu_temp() -> Option<CpuTempSample> {
        let ps = r#"
$best = $null; $bestScore = 0; $src = $null; $extras = @()
foreach ($ns in @('root\LibreHardwareMonitor', 'root\OpenHardwareMonitor')) {
  if ($best -ne $null) { break }
  try {
    $sens = Get-CimInstance -Namespace $ns -ClassName Sensor -ErrorAction SilentlyContinue | Where-Object { $_.SensorType -eq 'Temperature' -and $_.Identifier -match 'cpu' }
    foreach ($s in $sens) {
      $val = [double]$s.Value
      if ($val -le 1 -or $val -gt 130) { continue }
      $n = [string]$s.Name
      $sc = 50
      if ($n -match 'Tctl/Tdie') { $sc = 100 }
      elseif ($n -match 'Core \(Tdie\)|Die \(average\)') { $sc = 95 }
      elseif ($n -match 'CCD1') { $sc = 92 }
      elseif ($n -match 'Package|Tctl|Tdie') { $sc = 88 }
      elseif ($n -match 'Core Max|Core Average') { $sc = 80 }
      $extras += [PSCustomObject]@{ label = $n; tempC = [math]::Round($val, 1) }
      if ($sc -gt $bestScore) { $bestScore = $sc; $best = [math]::Round($val, 1); $src = ($ns -replace '^root\\','') }
    }
  } catch {}
}
if ($best -eq $null) {
  try {
    $zones = Get-CimInstance -Namespace 'root\WMI' -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue
    $cands = @()
    foreach ($z in $zones) {
      $c = [math]::Round(([double]$z.CurrentTemperature / 10.0) - 273.15, 1)
      if ($c -gt 15 -and $c -lt 125) { $cands += $c }
    }
    $nonDummy = $cands | Where-Object { [math]::Abs($_ - 27.8) -gt 0.2 }
    if ($nonDummy.Count -gt 0) { $best = ($nonDummy | Measure-Object -Maximum).Maximum; $src = 'ACPI Thermal Zone' }
    elseif ($cands.Count -gt 0) { $best = ($cands | Measure-Object -Maximum).Maximum; $src = 'ACPI Thermal Zone' }
  } catch {}
}
if ($best -eq $null) {
  try {
    $tz = Get-CimInstance -ClassName Win32_PerfFormattedData_Counters_ThermalZoneInformation -ErrorAction SilentlyContinue
    $cands = @()
    foreach ($z in $tz) {
      $c = 0.0
      if ($z.HighPrecisionTemperature -and $z.HighPrecisionTemperature -gt 2731) {
        $c = [math]::Round(([double]$z.HighPrecisionTemperature / 10.0) - 273.15, 1)
      } elseif ($z.Temperature -and $z.Temperature -gt 273) {
        $c = [math]::Round([double]$z.Temperature - 273.15, 1)
      }
      if ($c -gt 15 -and $c -lt 125) { $cands += $c }
    }
    $nonDummy = $cands | Where-Object { [math]::Abs($_ - 27.8) -gt 0.2 }
    if ($nonDummy.Count -gt 0) { $best = ($nonDummy | Measure-Object -Maximum).Maximum; $src = 'Windows Thermal Zone' }
  } catch {}
}
if ($best -ne $null) {
  [PSCustomObject]@{ temp = $best; source = $src; extras = ($extras | Select-Object -First 6) } | ConvertTo-Json -Compress
}
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);
        let txt = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(6))?;
        let trimmed = txt.trim();
        if trimmed.is_empty() {
            return None;
        }
        let v: serde_json::Value = serde_json::from_str(trimmed).ok()?;
        let temp = v.get("temp")?.as_f64()? as f32;
        if !temp.is_finite() || temp <= 1.0 || temp > 130.0 {
            return None;
        }
        let source = v
            .get("source")
            .and_then(|s| s.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "Windows WMI".to_string());
        let mut extra_sensors = Vec::new();
        if let Some(arr) = v.get("extras").and_then(|x| x.as_array()) {
            for item in arr {
                if let (Some(label), Some(t)) = (
                    item.get("label").and_then(|x| x.as_str()),
                    item.get("tempC").and_then(|x| x.as_f64()),
                ) {
                    extra_sensors.push(SensorReading {
                        label: label.to_string(),
                        temp_c: t as f32,
                    });
                }
            }
        }
        Some(CpuTempSample {
            cpu_temp_c: Some((temp * 10.0).round() / 10.0),
            gpu_temp_c: None,
            source: Some(source),
            extra_sensors,
            fans: query_wmi_fan_rpms(),
        })
    }

    pub fn query_wmi_fan_rpms() -> Vec<FanReading> {
        let ps = r#"
$fans = @()
foreach ($ns in @('root\LibreHardwareMonitor', 'root\OpenHardwareMonitor')) {
  if ($fans.Count -gt 0) { break }
  try {
    $sens = Get-CimInstance -Namespace $ns -ClassName Sensor -ErrorAction SilentlyContinue | Where-Object { $_.SensorType -eq 'Fan' }
    foreach ($s in $sens) {
      $rpm = [int][math]::Round([double]$s.Value)
      if ($rpm -ge 0 -and $rpm -le 15000 -and ($rpm -gt 0 -or $s.Identifier -match 'gpu')) {
        $fans += [PSCustomObject]@{ label = [string]$s.Name; rpm = $rpm }
      }
    }
  } catch {}
}
if ($fans.Count -gt 0) { $fans | Select-Object -First 10 | ConvertTo-Json -Compress }
"#;
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);
        let Some(txt) = crate::cache::run_command_with_timeout(cmd, Duration::from_secs(4)) else {
            return Vec::new();
        };
        let trimmed = txt.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let arr: Vec<&serde_json::Value> = match &v {
            serde_json::Value::Array(a) => a.iter().collect(),
            serde_json::Value::Object(_) => vec![&v],
            _ => Vec::new(),
        };
        for item in arr {
            if let (Some(label), Some(rpm)) = (
                item.get("label").and_then(|x| x.as_str()),
                item.get("rpm").and_then(|x| x.as_u64()),
            ) {
                if !label.trim().is_empty() && rpm <= 15_000 {
                    out.push(FanReading {
                        label: label.trim().to_string(),
                        rpm: rpm as u32,
                        percent: None,
                    });
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_ryzen_5800x3d_tctl_tdie_and_ccd1_accurately() {
        // Ryzen 7 5800X3D (Zen 3 Vermeer, 0°C model offset)
        // Normal range: 62.5°C -> raw bits[31:21] = 500 (500 * 0.125 = 62.5°C)
        let raw_normal: u32 = 500u32 << 21;
        let (tctl, tdie) =
            decode_amd_f17_tctl_tdie(raw_normal, "AMD Ryzen 7 5800X3D 8-Core Processor").unwrap();
        assert!((tctl - 62.5).abs() < 0.01);
        assert!((tdie - 62.5).abs() < 0.01);

        // Range-shifted (-49°C flag bit 19 set): raw bits[31:21] = 892 -> 111.5 - 49.0 = 62.5°C
        let raw_shifted: u32 = (892u32 << 21) | 0x80000;
        let (_, tdie2) =
            decode_amd_f17_tctl_tdie(raw_shifted, "AMD Ryzen 7 5800X3D 8-Core Processor").unwrap();
        assert!((tdie2 - 62.5).abs() < 0.01);

        // Legacy 2700X (-10°C Tctl offset)
        let (tctl_2700x, tdie_2700x) =
            decode_amd_f17_tctl_tdie(raw_normal, "AMD Ryzen 7 2700X Eight-Core Processor").unwrap();
        assert!((tctl_2700x - 62.5).abs() < 0.01);
        assert!((tdie_2700x - 52.5).abs() < 0.01);

        // CCD1 register: valid bit 0x800 + cur = 2956 -> (2956 * 125 - 305000) / 1000 = 64.5°C
        let raw_ccd: u32 = 0x800 | 2956;
        let ccd_temp = decode_amd_ccd_temp(raw_ccd, false).unwrap();
        assert!((ccd_temp - 64.5).abs() < 0.01);
    }

    #[test]
    fn decodes_intel_msr_and_shared_memory_formats() {
        // Intel: TjMax = 100°C (0x64 << 16), Digital Readout = 43°C below TjMax -> 57°C
        let target = 100u64 << 16;
        let status = (1u64 << 31) | (43u64 << 16);
        assert_eq!(decode_intel_msr_temp(status, Some(target)), Some(57.0));

        // HWiNFO64 SM2 synthetic buffer with GPU + Ryzen 5800X3D CPU (Tctl/Tdie) + CPU Fan RPM
        let mut buf = vec![0u8; 44 + 316 * 3];
        buf[0..4].copy_from_slice(&0x5369_5748u32.to_le_bytes()); // "HWiS"
        buf[32..36].copy_from_slice(&44u32.to_le_bytes()); // reading offset
        buf[36..40].copy_from_slice(&316u32.to_le_bytes()); // reading size
        buf[40..44].copy_from_slice(&3u32.to_le_bytes()); // 3 readings

        // Entry 0: GPU Temperature = 51.0°C
        let r0 = &mut buf[44..44 + 316];
        r0[0..4].copy_from_slice(&1u32.to_le_bytes());
        r0[12..27].copy_from_slice(b"GPU Temperature");
        r0[284..292].copy_from_slice(&51.0f64.to_le_bytes());

        // Entry 1: CPU (Tctl/Tdie) = 63.4°C
        let r1 = &mut buf[44 + 316..44 + 632];
        r1[0..4].copy_from_slice(&1u32.to_le_bytes());
        r1[12..27].copy_from_slice(b"CPU (Tctl/Tdie)");
        r1[284..292].copy_from_slice(&63.4f64.to_le_bytes());

        // Entry 2: CPU Fan = 1420 RPM (SENSOR_TYPE_FAN == 3)
        let r2 = &mut buf[44 + 632..44 + 948];
        r2[0..4].copy_from_slice(&3u32.to_le_bytes());
        r2[12..19].copy_from_slice(b"CPU Fan");
        r2[284..292].copy_from_slice(&1420.0f64.to_le_bytes());

        let hw = parse_hwinfo_sm2(&buf).unwrap();
        assert_eq!(hw.cpu_temp_c, Some(63.4));
        assert_eq!(hw.gpu_temp_c, Some(51.0));
        assert_eq!(hw.source.as_deref(), Some("HWiNFO64"));
        assert_eq!(hw.fans.len(), 1);
        assert_eq!(hw.fans[0].label, "CPU Fan");
        assert_eq!(hw.fans[0].rpm, 1420);

        // AIDA64 XML (temps + fans)
        let xml = "<temp><id>TMOBO</id><label>Motherboard</label><value>34</value></temp><temp><id>TCPUDIODE</id><label>CPU Diode</label><value>61.5</value></temp><fan><id>FCPU</id><label>CPU Fan</label><value>1320</value></fan>";
        let aida = parse_aida64_xml(xml).unwrap();
        assert_eq!(aida.cpu_temp_c, Some(61.5));
        assert_eq!(aida.source.as_deref(), Some("AIDA64"));
        assert_eq!(aida.fans.len(), 1);
        assert_eq!(aida.fans[0].rpm, 1320);
    }
}
