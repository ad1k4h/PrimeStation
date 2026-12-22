use crate::models::{
    ControllerStatus, DualSenseButtonEvent, DualSenseStickEvent, DualSenseTouchEvent,
};
use hidapi::{HidApi, HidDevice};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const SONY_VID: u16 = 0x054C;
const DUALSENSE_PID: u16 = 0x0CE6;
const DUALSENSE_EDGE_PID: u16 = 0x0DF2;
const DUALSHOCK4_V1_PID: u16 = 0x05C4;
const DUALSHOCK4_V2_PID: u16 = 0x09CC;
const DUALSHOCK4_DONGLE_PID: u16 = 0x0BA0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ControllerKind {
    DualSense,
    DualSenseEdge,
    DualShock4,
}

impl ControllerKind {
    fn is_dualsense(self) -> bool {
        matches!(self, Self::DualSense | Self::DualSenseEdge)
    }

    fn type_str(self) -> &'static str {
        match self {
            Self::DualSense => "dualsense",
            Self::DualSenseEdge => "dualsense_edge",
            Self::DualShock4 => "dualshock4",
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            Self::DualSense => "DualSense Wireless Controller",
            Self::DualSenseEdge => "DualSense Edge Wireless Controller",
            Self::DualShock4 => "DUALSHOCK 4 Wireless Controller",
        }
    }
}

#[derive(Debug, Clone)]
pub enum DualSenseCommand {
    SetLightbar(u8, u8, u8),
    TriggerHaptic { left: u8, right: u8, duration_ms: u64 },
    SetAdaptiveTriggers(bool),
    SetEnabled(bool),
    /// Suppresses high-frequency UI HID IPC wakeups while playing a game (keeps PS long-press overlay working!)
    SetInGameLowPower(bool),
}

pub struct DualSenseManager {
    pub status: Arc<Mutex<ControllerStatus>>,
    cmd_tx: Sender<DualSenseCommand>,
}

impl DualSenseManager {
    pub fn start(app: AppHandle) -> Self {
        let status = Arc::new(Mutex::new(ControllerStatus::default()));
        let status_clone = Arc::clone(&status);
        let (cmd_tx, cmd_rx) = mpsc::channel::<DualSenseCommand>();

        thread::Builder::new()
            .name("primestation-sony-hid".into())
            .spawn(move || {
                run_controller_loop(app, status_clone, cmd_rx);
            })
            .ok();

        Self { status, cmd_tx }
    }

    pub fn send(&self, cmd: DualSenseCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn get_status(&self) -> ControllerStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct ButtonSnapshot {
    dpad_up: bool,
    dpad_down: bool,
    dpad_left: bool,
    dpad_right: bool,
    cross: bool,
    circle: bool,
    square: bool,
    triangle: bool,
    l1: bool,
    r1: bool,
    l2: bool,
    r2: bool,
    create: bool,
    options: bool,
    l3: bool,
    r3: bool,
    ps: bool,
    touchpad: bool,
    mute: bool,
}

fn parse_buttons(b0: u8, b1: u8, b2: u8, is_ds4: bool) -> ButtonSnapshot {
    let hat = b0 & 0x0F;
    ButtonSnapshot {
        dpad_up: matches!(hat, 0 | 1 | 7),
        dpad_right: matches!(hat, 1 | 2 | 3),
        dpad_down: matches!(hat, 3 | 4 | 5),
        dpad_left: matches!(hat, 5 | 6 | 7),
        square: (b0 & 0x10) != 0,
        cross: (b0 & 0x20) != 0,
        circle: (b0 & 0x40) != 0,
        triangle: (b0 & 0x80) != 0,
        l1: (b1 & 0x01) != 0,
        r1: (b1 & 0x02) != 0,
        l2: (b1 & 0x04) != 0,
        r2: (b1 & 0x08) != 0,
        create: (b1 & 0x10) != 0,
        options: (b1 & 0x20) != 0,
        l3: (b1 & 0x40) != 0,
        r3: (b1 & 0x80) != 0,
        ps: (b2 & 0x01) != 0,
        touchpad: (b2 & 0x02) != 0,
        mute: !is_ds4 && (b2 & 0x04) != 0,
    }
}

fn emit_button_diffs(app: &AppHandle, prev: ButtonSnapshot, curr: ButtonSnapshot) {
    // Note: "ps" button is handled separately in the main loop to cleanly distinguish
    // short-tap (in-app toggle) vs long-press (>= 500ms, summons Bottom Overlay even in-game).
    let checks: [(&str, bool, bool); 18] = [
        ("dpad_up", prev.dpad_up, curr.dpad_up),
        ("dpad_down", prev.dpad_down, curr.dpad_down),
        ("dpad_left", prev.dpad_left, curr.dpad_left),
        ("dpad_right", prev.dpad_right, curr.dpad_right),
        ("cross", prev.cross, curr.cross),
        ("circle", prev.circle, curr.circle),
        ("square", prev.square, curr.square),
        ("triangle", prev.triangle, curr.triangle),
        ("l1", prev.l1, curr.l1),
        ("r1", prev.r1, curr.r1),
        ("l2", prev.l2, curr.l2),
        ("r2", prev.r2, curr.r2),
        ("create", prev.create, curr.create),
        ("options", prev.options, curr.options),
        ("l3", prev.l3, curr.l3),
        ("r3", prev.r3, curr.r3),
        ("touchpad", prev.touchpad, curr.touchpad),
        ("mute", prev.mute, curr.mute),
    ];

    for (name, old_v, new_v) in checks {
        if old_v != new_v {
            let _ = app.emit(
                "dualsense-button",
                DualSenseButtonEvent {
                    button: name.to_string(),
                    pressed: new_v,
                },
            );
        }
    }
}

fn send_dualsense_output(
    dev: &HidDevice,
    is_bt: bool,
    rgb: (u8, u8, u8),
    rumble: (u8, u8),
    adaptive_triggers: bool,
) {
    let mut payload = [0u8; 47];
    payload[0] = 0x03 | 0x04 | 0x08;
    payload[1] = 0x04 | 0x10 | 0x20;
    payload[2] = rumble.1;
    payload[3] = rumble.0;

    if adaptive_triggers {
        payload[10] = 0x02;
        payload[11] = 0x22;
        payload[12] = 0x44;
        payload[13] = 0x60;

        payload[21] = 0x02;
        payload[22] = 0x22;
        payload[23] = 0x44;
        payload[24] = 0x60;
    } else {
        payload[10] = 0x05;
        payload[21] = 0x05;
    }

    payload[38] = 0x02;
    payload[42] = 0x00;
    payload[43] = 0x04;
    payload[44] = rgb.0;
    payload[45] = rgb.1;
    payload[46] = rgb.2;

    if !is_bt {
        let mut usb_report = [0u8; 48];
        usb_report[0] = 0x02;
        usb_report[1..48].copy_from_slice(&payload);
        let _ = dev.write(&usb_report);
    } else {
        let mut bt_report = [0u8; 78];
        bt_report[0] = 0x31;
        bt_report[1] = 0x02;
        bt_report[2..49].copy_from_slice(&payload);

        let mut hasher = crc32fast::Hasher::new();
        hasher.update(&[0xA2]);
        hasher.update(&bt_report[0..74]);
        let crc = hasher.finalize();
        bt_report[74..78].copy_from_slice(&crc.to_le_bytes());
        let _ = dev.write(&bt_report);
    }
}

fn send_ds4_output(dev: &HidDevice, is_bt: bool, rgb: (u8, u8, u8), rumble: (u8, u8)) {
    if !is_bt {
        let mut usb = [0u8; 32];
        usb[0] = 0x05;
        usb[1] = 0xFF; // enable rumble + LED + flash
        usb[4] = rumble.1; // weak/right motor
        usb[5] = rumble.0; // strong/left motor
        usb[6] = rgb.0;
        usb[7] = rgb.1;
        usb[8] = rgb.2;
        let _ = dev.write(&usb);
    } else {
        let mut bt = [0u8; 78];
        bt[0] = 0x11;
        bt[1] = 0xC0;
        bt[3] = 0x07;
        bt[6] = rumble.1;
        bt[7] = rumble.0;
        bt[8] = rgb.0;
        bt[9] = rgb.1;
        bt[10] = rgb.2;

        let mut hasher = crc32fast::Hasher::new();
        hasher.update(&[0xA2]);
        hasher.update(&bt[0..74]);
        let crc = hasher.finalize();
        bt[74..78].copy_from_slice(&crc.to_le_bytes());
        let _ = dev.write(&bt);
    }
}

fn send_output(
    dev: &HidDevice,
    kind: ControllerKind,
    is_bt: bool,
    rgb: (u8, u8, u8),
    rumble: (u8, u8),
    adaptive_triggers: bool,
) {
    if kind.is_dualsense() {
        send_dualsense_output(dev, is_bt, rgb, rumble, adaptive_triggers);
    } else {
        send_ds4_output(dev, is_bt, rgb, rumble);
    }
}

fn classify_sony_pid(pid: u16) -> Option<ControllerKind> {
    match pid {
        DUALSENSE_PID => Some(ControllerKind::DualSense),
        DUALSENSE_EDGE_PID => Some(ControllerKind::DualSenseEdge),
        DUALSHOCK4_V1_PID | DUALSHOCK4_V2_PID | DUALSHOCK4_DONGLE_PID => {
            Some(ControllerKind::DualShock4)
        }
        _ => None,
    }
}

fn open_sony_controller(api: &mut HidApi) -> Option<(HidDevice, ControllerKind, bool)> {
    let _ = api.refresh_devices();
    for info in api.device_list() {
        if info.vendor_id() != SONY_VID {
            continue;
        }
        let Some(kind) = classify_sony_pid(info.product_id()) else {
            continue;
        };
        if let Ok(dev) = info.open_device(api) {
            let _ = dev.set_blocking_mode(false);
            let is_bt = info.interface_number() == -1;

            if kind.is_dualsense() {
                // Reading Feature Report 0x05 wakes Bluetooth DualSense into full 0x31 report mode (with battery!)
                let mut feat = [0u8; 41];
                feat[0] = 0x05;
                let _ = dev.get_feature_report(&mut feat);
            } else {
                // Reading Feature Report 0x02 wakes Bluetooth DualShock 4 into full 0x11 report mode (with battery!)
                let mut feat = [0u8; 37];
                feat[0] = 0x02;
                let _ = dev.get_feature_report(&mut feat);
            }

            return Some((dev, kind, is_bt));
        }
    }
    None
}

fn run_controller_loop(
    app: AppHandle,
    status_arc: Arc<Mutex<ControllerStatus>>,
    cmd_rx: Receiver<DualSenseCommand>,
) {
    let mut enabled = true;
    let mut in_game_low_power = false;
    let mut lightbar_rgb: (u8, u8, u8) = (0, 112, 209);
    let mut adaptive_triggers = true;
    let mut active_rumble: Option<((u8, u8), Instant)> = None;

    let mut api = match HidApi::new() {
        Ok(api) => api,
        Err(_) => return,
    };

    loop {
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                DualSenseCommand::SetLightbar(r, g, b) => lightbar_rgb = (r, g, b),
                DualSenseCommand::SetAdaptiveTriggers(v) => adaptive_triggers = v,
                DualSenseCommand::SetEnabled(v) => enabled = v,
                DualSenseCommand::SetInGameLowPower(v) => in_game_low_power = v,
                DualSenseCommand::TriggerHaptic { .. } => {}
            }
        }

        if !enabled {
            thread::sleep(Duration::from_millis(400));
            continue;
        }

        let Some((dev, kind, mut is_bt)) = open_sony_controller(&mut api) else {
            thread::sleep(Duration::from_millis(1200));
            continue;
        };

        // Mark connected
        if let Ok(mut st) = status_arc.lock() {
            st.connected = true;
            st.name = kind.display_name().to_string();
            st.controller_type = kind.type_str().to_string();
            st.is_dualsense = true;
            st.connection_type = if is_bt { "bluetooth" } else { "usb" }.to_string();
            st.battery_percent = 100;
            st.charging = !is_bt;
            st.battery_state = if is_bt { "discharging" } else { "charging" }.to_string();
            st.lightbar_color = format!(
                "#{:02x}{:02x}{:02x}",
                lightbar_rgb.0, lightbar_rgb.1, lightbar_rgb.2
            );
            let _ = app.emit("dualsense-status", st.clone());
        }

        send_output(&dev, kind, is_bt, lightbar_rgb, (0, 0), adaptive_triggers);

        let mut buf = [0u8; 128];
        let mut prev_buttons = ButtonSnapshot::default();
        let mut ps_pressed_since: Option<Instant> = None;
        let mut ps_long_fired = false;
        let mut prev_touch: Option<(u16, u16)> = None;
        let mut last_stick_emit = Instant::now();
        let mut last_battery: u8 = 255;
        let mut last_state_str = String::new();
        let mut empty_reads: u32 = 0;

        loop {
            let mut needs_output_refresh = false;

            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    DualSenseCommand::SetLightbar(r, g, b) => {
                        lightbar_rgb = (r, g, b);
                        needs_output_refresh = true;
                        if let Ok(mut st) = status_arc.lock() {
                            st.lightbar_color = format!("#{:02x}{:02x}{:02x}", r, g, b);
                            let _ = app.emit("dualsense-status", st.clone());
                        }
                    }
                    DualSenseCommand::TriggerHaptic {
                        left,
                        right,
                        duration_ms,
                    } => {
                        active_rumble = Some((
                            (left, right),
                            Instant::now() + Duration::from_millis(duration_ms.min(600)),
                        ));
                        needs_output_refresh = true;
                    }
                    DualSenseCommand::SetAdaptiveTriggers(v) => {
                        adaptive_triggers = v;
                        needs_output_refresh = true;
                    }
                    DualSenseCommand::SetEnabled(v) => {
                        enabled = v;
                    }
                    DualSenseCommand::SetInGameLowPower(v) => {
                        in_game_low_power = v;
                    }
                }
            }

            if !enabled {
                break;
            }

            if let Some((_, until)) = active_rumble {
                if Instant::now() >= until {
                    active_rumble = None;
                    needs_output_refresh = true;
                }
            }

            // Long-press PS button detection (>= 500ms) — summons PrimeStation Bottom Overlay EVEN IN-GAME!
            // Short tap (release < 500ms) toggles the overlay only when PrimeStation is visible.
            if prev_buttons.ps {
                let started = ps_pressed_since.get_or_insert_with(Instant::now);
                if !ps_long_fired && started.elapsed() >= Duration::from_millis(500) {
                    ps_long_fired = true;
                    in_game_low_power = false;
                    active_rumble = Some(((95, 95), Instant::now() + Duration::from_millis(95)));
                    needs_output_refresh = true;
                    if let Some(win) = app.get_webview_window("main") {
                        let _ = win.unminimize();
                        let _ = win.show();
                        let _ = win.set_always_on_top(true);
                        let _ = win.set_focus();
                    }
                    let _ = app.emit("ps-long-overlay", true);
                }
            } else if ps_pressed_since.is_some() {
                if !ps_long_fired {
                    let minimized = app
                        .get_webview_window("main")
                        .and_then(|w| w.is_minimized().ok())
                        .unwrap_or(false);
                    if !minimized {
                        let _ = app.emit(
                            "dualsense-button",
                            DualSenseButtonEvent {
                                button: "ps".to_string(),
                                pressed: true,
                            },
                        );
                    }
                }
                ps_pressed_since = None;
                ps_long_fired = false;
            }

            if needs_output_refresh {
                let rumble = active_rumble.map(|(m, _)| m).unwrap_or((0, 0));
                send_output(&dev, kind, is_bt, lightbar_rgb, rumble, adaptive_triggers);
            }

            match dev.read(&mut buf) {
                Ok(n) if n >= 10 => {
                    empty_reads = 0;
                    let report_id = buf[0];

                    let norm = |v: u8| -> f32 {
                        let f = (v as f32 - 127.5) / 127.5;
                        if f.abs() < 0.14 {
                            0.0
                        } else {
                            f.clamp(-1.0, 1.0)
                        }
                    };

                    if kind.is_dualsense() {
                        // ====================================================
                        // DUALSENSE / DUALSENSE EDGE PARSING (USB 0x01 / BT 0x31)
                        // ====================================================
                        let offset = if report_id == 0x31 && n >= 55 {
                            if !is_bt {
                                is_bt = true;
                                if let Ok(mut st) = status_arc.lock() {
                                    st.connection_type = "bluetooth".to_string();
                                    let _ = app.emit("dualsense-status", st.clone());
                                }
                                send_output(&dev, kind, true, lightbar_rgb, (0, 0), adaptive_triggers);
                            }
                            1usize
                        } else if report_id == 0x01 && n >= 12 {
                            0usize
                        } else {
                            thread::sleep(Duration::from_millis(4));
                            continue;
                        };

                        let curr = parse_buttons(
                            buf[8 + offset],
                            buf[9 + offset],
                            buf[10 + offset],
                            false,
                        );
                        if !in_game_low_power {
                            emit_button_diffs(&app, prev_buttons, curr);
                        }
                        prev_buttons = curr;

                        if !in_game_low_power && last_stick_emit.elapsed() >= Duration::from_millis(22) {
                            let lx = norm(buf[1 + offset]);
                            let ly = norm(buf[2 + offset]);
                            let rx = norm(buf[3 + offset]);
                            let ry = norm(buf[4 + offset]);
                            let l2 = buf[5 + offset] as f32 / 255.0;
                            let r2 = buf[6 + offset] as f32 / 255.0;
                            if lx != 0.0 || ly != 0.0 || rx != 0.0 || ry != 0.0 || l2 > 0.15 || r2 > 0.15 {
                                let _ = app.emit(
                                    "dualsense-sticks",
                                    DualSenseStickEvent { lx, ly, rx, ry, l2, r2 },
                                );
                                last_stick_emit = Instant::now();
                            }
                        }

                        if !in_game_low_power && n >= 38 + offset {
                            let tp_active = (buf[33 + offset] & 0x80) == 0;
                            if tp_active {
                                let x = (buf[34 + offset] as u16)
                                    | (((buf[35 + offset] & 0x0F) as u16) << 8);
                                let y = ((buf[35 + offset] >> 4) as u16)
                                    | ((buf[36 + offset] as u16) << 4);
                                if let Some((px, py)) = prev_touch {
                                    let dx = x as f32 - px as f32;
                                    let dy = y as f32 - py as f32;
                                    if dx.abs() > 1.5 || dy.abs() > 1.5 {
                                        let _ = app.emit(
                                            "dualsense-touch",
                                            DualSenseTouchEvent {
                                                dx,
                                                dy,
                                                active: true,
                                                clicked: curr.touchpad,
                                            },
                                        );
                                    }
                                }
                                prev_touch = Some((x, y));
                            } else {
                                prev_touch = None;
                            }
                        }

                        // DualSense Battery byte: 53 (USB) / 54 (BT)
                        if n >= 54 + offset {
                            let bat = buf[53 + offset];
                            let level_raw = bat & 0x0F;
                            let charge_status = (bat >> 4) & 0x0F;
                            let (percent, charging, state_str) = match charge_status {
                                0x0 => (((level_raw as u16 * 10 + 5).min(100)) as u8, false, "discharging"),
                                0x1 => (((level_raw as u16 * 10 + 5).min(100)) as u8, true, "charging"),
                                0x2 => (100u8, true, "full"),
                                _ => (((level_raw as u16 * 10 + 5).min(100)) as u8, false, "discharging"),
                            };
                            if percent != last_battery || state_str != last_state_str {
                                last_battery = percent;
                                last_state_str = state_str.to_string();
                                if let Ok(mut st) = status_arc.lock() {
                                    st.battery_percent = percent;
                                    st.charging = charging;
                                    st.battery_state = state_str.to_string();
                                    let _ = app.emit("dualsense-status", st.clone());
                                }
                            }
                        }
                    } else {
                        // ====================================================
                        // DUALSHOCK 4 (PS4) PARSING (USB 0x01 / BT 0x11)
                        // ====================================================
                        let offset = if report_id == 0x11 && n >= 34 {
                            if !is_bt {
                                is_bt = true;
                                if let Ok(mut st) = status_arc.lock() {
                                    st.connection_type = "bluetooth".to_string();
                                    let _ = app.emit("dualsense-status", st.clone());
                                }
                                send_output(&dev, kind, true, lightbar_rgb, (0, 0), false);
                            }
                            2usize
                        } else if report_id == 0x01 && n >= 10 {
                            0usize
                        } else {
                            thread::sleep(Duration::from_millis(4));
                            continue;
                        };

                        let curr = parse_buttons(
                            buf[5 + offset],
                            buf[6 + offset],
                            buf[7 + offset],
                            true,
                        );
                        if !in_game_low_power {
                            emit_button_diffs(&app, prev_buttons, curr);
                        }
                        prev_buttons = curr;

                        if !in_game_low_power && last_stick_emit.elapsed() >= Duration::from_millis(22) {
                            let lx = norm(buf[1 + offset]);
                            let ly = norm(buf[2 + offset]);
                            let rx = norm(buf[3 + offset]);
                            let ry = norm(buf[4 + offset]);
                            let l2 = buf[8 + offset] as f32 / 255.0;
                            let r2 = buf[9 + offset] as f32 / 255.0;
                            if lx != 0.0 || ly != 0.0 || rx != 0.0 || ry != 0.0 || l2 > 0.15 || r2 > 0.15 {
                                let _ = app.emit(
                                    "dualsense-sticks",
                                    DualSenseStickEvent { lx, ly, rx, ry, l2, r2 },
                                );
                                last_stick_emit = Instant::now();
                            }
                        }

                        // DS4 Touchpad point 0 at byte 35 (USB) / 37 (BT)
                        if !in_game_low_power && n >= 40 + offset {
                            let tp_active = (buf[35 + offset] & 0x80) == 0;
                            if tp_active {
                                let x = (buf[36 + offset] as u16)
                                    | (((buf[37 + offset] & 0x0F) as u16) << 8);
                                let y = ((buf[37 + offset] >> 4) as u16)
                                    | ((buf[38 + offset] as u16) << 4);
                                if let Some((px, py)) = prev_touch {
                                    let dx = x as f32 - px as f32;
                                    let dy = y as f32 - py as f32;
                                    if dx.abs() > 1.5 || dy.abs() > 1.5 {
                                        let _ = app.emit(
                                            "dualsense-touch",
                                            DualSenseTouchEvent {
                                                dx,
                                                dy,
                                                active: true,
                                                clicked: curr.touchpad,
                                            },
                                        );
                                    }
                                }
                                prev_touch = Some((x, y));
                            } else {
                                prev_touch = None;
                            }
                        }

                        // DualShock 4 Battery byte: 30 (USB) / 32 (BT)
                        if n >= 31 + offset {
                            let bat = buf[30 + offset];
                            let cable_connected = (bat & 0x10) != 0;
                            let level_raw = bat & 0x0F;
                            let (percent, charging, state_str) = if cable_connected {
                                if level_raw >= 11 {
                                    (100u8, true, "full")
                                } else {
                                    (((level_raw as u16 * 10).min(100)) as u8, true, "charging")
                                }
                            } else {
                                (((level_raw as u16 * 10 + 5).min(100)) as u8, false, "discharging")
                            };

                            if percent != last_battery || state_str != last_state_str {
                                last_battery = percent;
                                last_state_str = state_str.to_string();
                                if let Ok(mut st) = status_arc.lock() {
                                    st.battery_percent = percent;
                                    st.charging = charging;
                                    st.battery_state = state_str.to_string();
                                    let _ = app.emit("dualsense-status", st.clone());
                                }
                            }
                        }
                    }
                }
                Ok(_) => {
                    empty_reads += 1;
                    if empty_reads > 1200 {
                        let _ = api.refresh_devices();
                        let still_present = api.device_list().any(|d| {
                            d.vendor_id() == SONY_VID && classify_sony_pid(d.product_id()).is_some()
                        });
                        if !still_present {
                            break;
                        }
                        empty_reads = 0;
                    }
                }
                Err(_) => break,
            }

            thread::sleep(Duration::from_millis(if in_game_low_power { 22 } else { 8 }));
        }

        if let Ok(mut st) = status_arc.lock() {
            *st = ControllerStatus::default();
            let _ = app.emit("dualsense-status", st.clone());
        }
        thread::sleep(Duration::from_millis(800));
    }
}

pub fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(112);
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(209);
        return (r, g, b);
    }
    (0, 112, 209)
}
