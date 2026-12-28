use crate::models::DiscordRpcSettings;
use std::io::{Read, Write};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Zero-dependency native Rust Discord Local IPC Rich Presence client.
/// Speaks Discord's official binary IPC frame protocol (`\\.\pipe\discord-ipc-0..9` on Windows,
/// `$XDG_RUNTIME_DIR/discord-ipc-0..9` on Unix) — silently no-ops when Discord isn't open!
pub struct DiscordRpcManager {
    inner: Mutex<RpcInner>,
}

struct RpcInner {
    settings: DiscordRpcSettings,
    connected_client_id: Option<String>,
    #[cfg(target_os = "windows")]
    pipe: Option<std::fs::File>,
    #[cfg(not(target_os = "windows"))]
    stream: Option<std::os::unix::net::UnixStream>,
    nonce: u64,
}

impl DiscordRpcManager {
    pub fn new(settings: DiscordRpcSettings) -> Self {
        Self {
            inner: Mutex::new(RpcInner {
                settings,
                connected_client_id: None,
                #[cfg(target_os = "windows")]
                pipe: None,
                #[cfg(not(target_os = "windows"))]
                stream: None,
                nonce: 1,
            }),
        }
    }

    pub fn update_settings(&self, settings: DiscordRpcSettings) {
        if let Ok(mut g) = self.inner.lock() {
            let disabled = !settings.enabled;
            let client_changed = g.connected_client_id.as_deref() != Some(settings.client_id.as_str());
            g.settings = settings;
            if disabled || client_changed {
                g.disconnect();
            }
        }
    }

    pub fn set_menu_presence(&self, game_count: usize, profile_name: &str) {
        let Ok(mut g) = self.inner.lock() else { return };
        if !g.settings.enabled || !g.settings.show_menu_status {
            g.disconnect();
            return;
        }
        let details = format!("In PrimeStation Console • {}", profile_name);
        let state = format!("Browsing {} games", game_count);
        let _ = g.send_activity(&details, &state, None);
    }

    pub fn set_game_presence(&self, game_title: &str, fps: Option<u32>, started_epoch: Option<i64>) {
        let Ok(mut g) = self.inner.lock() else { return };
        if !g.settings.enabled {
            g.disconnect();
            return;
        }
        let details = format!("Playing {}", game_title);
        let state = match (g.settings.show_fps, fps) {
            (true, Some(f)) if f > 0 => format!("PrimeStation Console • {} FPS", f),
            _ => "PrimeStation Living-Room Console".to_string(),
        };
        let _ = g.send_activity(&details, &state, started_epoch);
    }

    pub fn clear_presence(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.disconnect();
        }
    }
}

impl RpcInner {
    fn disconnect(&mut self) {
        #[cfg(target_os = "windows")]
        {
            self.pipe = None;
        }
        #[cfg(not(target_os = "windows"))]
        {
            self.stream = None;
        }
        self.connected_client_id = None;
    }

    fn ensure_connected(&mut self) -> Result<(), String> {
        let cid = if self.settings.client_id.trim().is_empty() {
            "1326598014764912721".to_string()
        } else {
            self.settings.client_id.trim().to_string()
        };

        #[cfg(target_os = "windows")]
        let is_open = self.pipe.is_some();
        #[cfg(not(target_os = "windows"))]
        let is_open = self.stream.is_some();

        if is_open && self.connected_client_id.as_deref() == Some(cid.as_str()) {
            return Ok(());
        }
        self.disconnect();

        #[cfg(target_os = "windows")]
        {
            use std::fs::OpenOptions;
            let mut opened = None;
            for i in 0..10 {
                let path = format!(r"\\.\pipe\discord-ipc-{}", i);
                if let Ok(f) = OpenOptions::new().read(true).write(true).open(&path) {
                    opened = Some(f);
                    break;
                }
            }
            self.pipe = opened;
            if self.pipe.is_none() {
                return Err("Discord IPC pipe not found".into());
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            use std::os::unix::net::UnixStream;
            let base_dirs = [
                std::env::var("XDG_RUNTIME_DIR").ok(),
                std::env::var("TMPDIR").ok(),
                Some("/tmp".to_string()),
            ];
            let mut opened = None;
            'outer: for dir in base_dirs.into_iter().flatten() {
                let d = dir.trim_end_matches('/');
                for i in 0..10 {
                    let path = format!("{}/discord-ipc-{}", d, i);
                    if let Ok(s) = UnixStream::connect(&path) {
                        let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(600)));
                        let _ = s.set_write_timeout(Some(std::time::Duration::from_millis(600)));
                        opened = Some(s);
                        break 'outer;
                    }
                }
            }
            self.stream = opened;
            if self.stream.is_none() {
                return Err("Discord IPC socket not found".into());
            }
        }

        // Send Opcode 0 Handshake
        let handshake = serde_json::json!({ "v": 1, "client_id": cid });
        if let Err(e) = self.write_frame(0, &handshake.to_string()) {
            self.disconnect();
            return Err(e);
        }
        let _ = self.read_frame_discard();
        self.connected_client_id = Some(cid);
        Ok(())
    }

    fn send_activity(
        &mut self,
        details: &str,
        state: &str,
        started_epoch: Option<i64>,
    ) -> Result<(), String> {
        self.ensure_connected()?;
        self.nonce += 1;
        let start_ts = started_epoch.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        });
        let payload = serde_json::json!({
            "cmd": "SET_ACTIVITY",
            "args": {
                "pid": std::process::id(),
                "activity": {
                    "details": details,
                    "state": state,
                    "timestamps": { "start": start_ts },
                    "assets": {
                        "large_image": "primestation_logo",
                        "large_text": "PrimeStation 4K Console UI"
                    }
                }
            },
            "nonce": format!("ps-{}", self.nonce)
        });

        if let Err(e) = self.write_frame(1, &payload.to_string()) {
            self.disconnect();
            return Err(e);
        }
        let _ = self.read_frame_discard();
        Ok(())
    }

    fn write_frame(&mut self, opcode: u32, json: &str) -> Result<(), String> {
        let bytes = json.as_bytes();
        let mut buf = Vec::with_capacity(8 + bytes.len());
        buf.extend_from_slice(&opcode.to_le_bytes());
        buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        buf.extend_from_slice(bytes);

        #[cfg(target_os = "windows")]
        {
            let f = self.pipe.as_mut().ok_or("pipe closed")?;
            f.write_all(&buf).map_err(|e| e.to_string())?;
            f.flush().map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let s = self.stream.as_mut().ok_or("socket closed")?;
            s.write_all(&buf).map_err(|e| e.to_string())?;
            s.flush().map_err(|e| e.to_string())
        }
    }

    fn read_frame_discard(&mut self) -> Result<(), String> {
        let mut hdr = [0u8; 8];
        #[cfg(target_os = "windows")]
        {
            let f = self.pipe.as_mut().ok_or("pipe closed")?;
            f.read_exact(&mut hdr).map_err(|e| e.to_string())?;
            let len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
            if len > 0 && len < 65_536 {
                let mut body = vec![0u8; len];
                let _ = f.read_exact(&mut body);
            }
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let s = self.stream.as_mut().ok_or("socket closed")?;
            s.read_exact(&mut hdr).map_err(|e| e.to_string())?;
            let len = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
            if len > 0 && len < 65_536 {
                let mut body = vec![0u8; len];
                let _ = s.read_exact(&mut body);
            }
            Ok(())
        }
    }
}
