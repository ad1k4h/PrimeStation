use crate::models::{
    ControllerStatus, DualSenseButtonEvent, DualSenseStickEvent, DualSenseTouchEvent,
};
use hidapi::{HidApi, HidDevice};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const SONY_VID: u16 = 0x054C;
const DUALSENSE_PID: u16 = 0x0CE6;
const DUALSENSE_EDGE_PID: u16 = 0x0DF2;

#[derive(Debug, Clone)]
pub enum DualSenseCommand {
    SetLightbar(u8, u8, u8),
    TriggerHaptic { left: u8, right: u8, duration_ms: u64 },
    SetAdaptiveTriggers(bool),
    SetEnabled(bool),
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
            .name("primestation-dualsense-hid".into())
            .spawn(move || {
                run_dualsense_loop(app, status_clone, cmd_rx);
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

fn parse_buttons(b0: u8, b1: u8, b2: u8) -> ButtonSnapshot {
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
        mute: (b2 & 0x04) != 0,
    }
}

fn emit_button_diffs(app: &AppHandle, prev: ButtonSnapshot, curr: ButtonSnapshot) {
    let checks: [(&str, bool, bool); 19] = [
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
        ("ps", prev.ps, curr.ps),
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

fn send_output_report(
    dev: &HidDevice,
    is_bt: bool,
    rgb: (u8, u8, u8),
    rumble: (u8, u8),
    adaptive_triggers: bool,
) {
    let mut payload = [0u8; 47];
    // valid_flag0: bit0=rumble_compat, bit1=haptics_compat, bit2=right_trigger, bit3=left_trigger
    payload[0] = 0x03 | 0x04 | 0x08;
    // valid_flag1: bit0=mic_led, bit2=lightbar_setup, bit4=player_led, bit5=lightbar_rgb
    payload[1] = 0x04 | 0x10 | 0x20;
    // Motors: right (high-freq), left (low-freq)
    payload[2] = rumble.1;
    payload[3] = rumble.0;

    // Right trigger (R2) at payload[10..21], Left trigger (L2) at payload[21..32]
    if adaptive_triggers {
        // Subtle PS5 crisp tactile resistance snap point
        payload[10] = 0x02; // Weapon / click section
        payload[11] = 0x22;
        payload[12] = 0x44;
        payload[13] = 0x60;

        payload[21] = 0x02;
        payload[22] = 0x22;
        payload[23] = 0x44;
        payload[24] = 0x60;
    } else {
        payload[10] = 0x05; // Off
        payload[21] = 0x05; // Off
    }

    // Lightbar brightness + Player 1 center LED
    payload[38] = 0x02; // Fade lightbar in
    payload[42] = 0x00; // Full brightness
    payload[43] = 0x04; // Center player LED (Player 1)
    // Lightbar RGB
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

fn open_dualsense(api: &mut HidApi) -> Option<(HidDevice, String, bool)> {
    let _ = api.refresh_devices();
    for info in api.device_list() {
        if info.vendor_id() == SONY_VID
            && (info.product_id() == DUALSENSE_PID || info.product_id() == DUALSENSE_EDGE_PID)
        {
            if let Ok(dev) = info.open_device(api) {
                let _ = dev.set_blocking_mode(false);
                let name = if info.product_id() == DUALSENSE_EDGE_PID {
                    "DualSense Edge Wireless Controller".to_string()
                } else {
                    "DualSense Wireless Controller".to_string()
                };
                // Reading Feature Report 0x05 wakes Bluetooth DualSense into full 0x31 report mode
                let mut feat = [0u8; 41];
                feat[0] = 0x05;
                let _ = dev.get_feature_report(&mut feat);

                // Heuristic: interface_number == -1 on BT on macOS/Windows HID, or check first input report ID
                let is_bt = info.interface_number() == -1;
                return Some((dev, name, is_bt));
            }
        }
    }
    None
}

fn run_dualsense_loop(
    app: AppHandle,
    status_arc: Arc<Mutex<ControllerStatus>>,
    cmd_rx: Receiver<DualSenseCommand>,
) {
    let mut enabled = true;
    let mut lightbar_rgb: (u8, u8, u8) = (0, 112, 209); // Iconic PS5 Cobalt Blue
    let mut adaptive_triggers = true;
    let mut active_rumble: Option<((u8, u8), Instant)> = None;

    let mut api = match HidApi::new() {
        Ok(api) => api,
        Err(_) => return,
    };

    loop {
        // Drain pending commands while disconnected
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                DualSenseCommand::SetLightbar(r, g, b) => lightbar_rgb = (r, g, b),
                DualSenseCommand::SetAdaptiveTriggers(v) => adaptive_triggers = v,
                DualSenseCommand::SetEnabled(v) => enabled = v,
                DualSenseCommand::TriggerHaptic { .. } => {}
            }
        }

        if !enabled {
            thread::sleep(Duration::from_millis(400));
            continue;
        }

        let Some((dev, name, mut is_bt)) = open_dualsense(&mut api) else {
            thread::sleep(Duration::from_millis(1200));
            continue;
        };

        // Mark connected
        {
            if let Ok(mut st) = status_arc.lock() {
                st.connected = true;
                st.name = name.clone();
                st.is_dualsense = true;
                st.connection_type = if is_bt { "bluetooth" } else { "usb" }.to_string();
                st.lightbar_color = format!(
                    "#{:02x}{:02x}{:02x}",
                    lightbar_rgb.0, lightbar_rgb.1, lightbar_rgb.2
                );
                let _ = app.emit("dualsense-status", st.clone());
            }
        }

        // Send initial PS5 lightbar + center player LED
        send_output_report(&dev, is_bt, lightbar_rgb, (0, 0), adaptive_triggers);

        let mut buf = [0u8; 128];
        let mut prev_buttons = ButtonSnapshot::default();
        let mut prev_touch: Option<(u16, u16)> = None;
        let mut last_stick_emit = Instant::now();
        let mut last_battery: u8 = 255;
        let mut last_charging: bool = false;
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
                }
            }

            if !enabled {
                break;
            }

            // Expire rumble pulse automatically
            if let Some((_, until)) = active_rumble {
                if Instant::now() >= until {
                    active_rumble = None;
                    needs_output_refresh = true;
                }
            }

            if needs_output_refresh {
                let rumble = active_rumble.map(|(m, _)| m).unwrap_or((0, 0));
                send_output_report(&dev, is_bt, lightbar_rgb, rumble, adaptive_triggers);
            }

            match dev.read(&mut buf) {
                Ok(n) if n >= 12 => {
                    empty_reads = 0;
                    let report_id = buf[0];
                    let offset = if report_id == 0x31 && n >= 55 {
                        if !is_bt {
                            is_bt = true;
                            if let Ok(mut st) = status_arc.lock() {
                                st.connection_type = "bluetooth".to_string();
                                let _ = app.emit("dualsense-status", st.clone());
                            }
                            send_output_report(&dev, true, lightbar_rgb, (0, 0), adaptive_triggers);
                        }
                        1usize
                    } else if report_id == 0x01 && n >= 12 {
                        0usize
                    } else {
                        thread::sleep(Duration::from_millis(4));
                        continue;
                    };

                    // Parse buttons
                    let curr_buttons =
                        parse_buttons(buf[8 + offset], buf[9 + offset], buf[10 + offset]);
                    emit_button_diffs(&app, prev_buttons, curr_buttons);
                    prev_buttons = curr_buttons;

                    // Parse analog sticks & triggers (throttled ~45Hz when moved)
                    if last_stick_emit.elapsed() >= Duration::from_millis(22) {
                        let norm = |v: u8| -> f32 {
                            let f = (v as f32 - 127.5) / 127.5;
                            if f.abs() < 0.14 {
                                0.0
                            } else {
                                f.clamp(-1.0, 1.0)
                            }
                        };
                        let lx = norm(buf[1 + offset]);
                        let ly = norm(buf[2 + offset]);
                        let rx = norm(buf[3 + offset]);
                        let ry = norm(buf[4 + offset]);
                        let l2 = buf[5 + offset] as f32 / 255.0;
                        let r2 = buf[6 + offset] as f32 / 255.0;

                        if lx != 0.0 || ly != 0.0 || rx != 0.0 || ry != 0.0 || l2 > 0.15 || r2 > 0.15
                        {
                            let _ = app.emit(
                                "dualsense-sticks",
                                DualSenseStickEvent {
                                    lx,
                                    ly,
                                    rx,
                                    ry,
                                    l2,
                                    r2,
                                },
                            );
                            last_stick_emit = Instant::now();
                        }
                    }

                    // Parse Touchpad finger 0 (if full report)
                    if n >= 38 + offset {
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
                                            clicked: curr_buttons.touchpad,
                                        },
                                    );
                                }
                            }
                            prev_touch = Some((x, y));
                        } else {
                            prev_touch = None;
                        }
                    }

                    // Parse Battery (byte 53 USB / byte 54 BT)
                    if n >= 54 + offset {
                        let bat_byte = buf[53 + offset];
                        let level_raw = bat_byte & 0x0F;
                        let charge_status = (bat_byte >> 4) & 0x0F;
                        let percent = ((level_raw as u16 * 10 + 5).min(100)) as u8;
                        let charging = charge_status == 1 || charge_status == 2;

                        if percent != last_battery || charging != last_charging {
                            last_battery = percent;
                            last_charging = charging;
                            if let Ok(mut st) = status_arc.lock() {
                                st.battery_percent = percent;
                                st.charging = charging;
                                let _ = app.emit("dualsense-status", st.clone());
                            }
                        }
                    }
                }
                Ok(_) => {
                    empty_reads += 1;
                    if empty_reads > 1200 {
                        // Verify controller is still attached
                        let _ = api.refresh_devices();
                        let still_present = api.device_list().any(|d| {
                            d.vendor_id() == SONY_VID
                                && (d.product_id() == DUALSENSE_PID
                                    || d.product_id() == DUALSENSE_EDGE_PID)
                        });
                        if !still_present {
                            break;
                        }
                        empty_reads = 0;
                    }
                }
                Err(_) => {
                    break;
                }
            }

            thread::sleep(Duration::from_millis(8));
        }

        // Disconnected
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
