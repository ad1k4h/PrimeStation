use crate::models::{Game, RunningGameInfo};
use chrono::Utc;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub struct LauncherState {
    pub running: Arc<Mutex<Option<RunningGameInfo>>>,
}

impl LauncherState {
    pub fn new() -> Self {
        Self {
            running: Arc::new(Mutex::new(None)),
        }
    }

    pub fn get_running(&self) -> Option<RunningGameInfo> {
        self.running.lock().ok().and_then(|r| r.clone())
    }
}

pub fn launch_game(
    app: &AppHandle,
    game: &Game,
    running_arc: Arc<Mutex<Option<RunningGameInfo>>>,
    minimize_window: bool,
    on_exit_update: Box<dyn FnOnce(String, u64) + Send>,
) -> Result<RunningGameInfo, String> {
    let started_at = Utc::now().to_rfc3339();
    let start_instant = Instant::now();

    // Strategy 1: Direct executable path when available and exists (preferred for Standalone / GOG / cracked / retro games like Pragmata.exe)
    if let Some(exe) = &game.executable_path {
        let exe_path = Path::new(exe);
        if exe_path.exists() {
            let work_dir = game
                .install_dir
                .as_deref()
                .map(Path::new)
                .filter(|p| p.exists())
                .or_else(|| exe_path.parent());

            let child = spawn_executable(exe_path, work_dir, &game.launch_args, game.run_as_admin)?;
            let pid = child.id();

            let info = RunningGameInfo {
                game_id: game.id.clone(),
                title: game.title.clone(),
                pid: Some(pid),
                started_at: started_at.clone(),
            };

            if let Ok(mut lock) = running_arc.lock() {
                *lock = Some(info.clone());
            }

            let _ = app.emit("game-started", info.clone());

            // Drop Always-on-Top and optionally minimize PrimeStation while the game runs so the game stays strictly on top with zero GPU compositing overhead!
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_always_on_top(false);
                if minimize_window {
                    let _ = win.minimize();
                }
            }

            let app_clone = app.clone();
            let game_id = game.id.clone();
            let running_clone = Arc::clone(&running_arc);

            thread::spawn(move || {
                let mut child_proc = child;
                let _ = child_proc.wait();

                let elapsed_mins = (start_instant.elapsed().as_secs() / 60).max(1);
                if let Ok(mut lock) = running_clone.lock() {
                    *lock = None;
                }

                on_exit_update(game_id.clone(), elapsed_mins);
                let _ = app_clone.emit("game-exited", game_id);

                // Restore PrimeStation seamlessly to console fullscreen & Always-on-Top foreground
                if let Some(win) = app_clone.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let is_fs = win.is_fullscreen().unwrap_or(false);
                    if is_fs {
                        let _ = win.set_always_on_top(true);
                    }
                    let _ = win.set_focus();
                }
            });

            return Ok(info);
        }
    }

    // Strategy 2: Platform Launch URI (Steam / Epic / Ubisoft)
    if let Some(uri) = &game.launch_uri {
        open_uri(uri)?;
        let info = RunningGameInfo {
            game_id: game.id.clone(),
            title: game.title.clone(),
            pid: None,
            started_at,
        };
        if let Ok(mut lock) = running_arc.lock() {
            *lock = Some(info.clone());
        }
        let _ = app.emit("game-started", info.clone());

        // Drop Always-on-Top and optionally minimize so the launched Steam/Epic/GOG game stays strictly on top
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.set_always_on_top(false);
            if minimize_window {
                let _ = win.minimize();
            }
        }

        // For URI launches, track briefly and let user switch back via long-press PS overlay
        let app_clone = app.clone();
        let game_id = game.id.clone();
        let running_clone = Arc::clone(&running_arc);
        thread::spawn(move || {
            // Wait 8 seconds for external launcher to hand off, then clear running lock if no PID tracked
            thread::sleep(Duration::from_secs(8));
            if let Ok(mut lock) = running_clone.lock() {
                if lock.as_ref().map(|r| r.pid.is_none()).unwrap_or(false) {
                    *lock = None;
                }
            }
            on_exit_update(game_id.clone(), 1);
            let _ = app_clone.emit("game-exited", game_id);
        });

        return Ok(info);
    }

    Err(format!(
        "Executable not found on disk: {}",
        game.executable_path
            .as_deref()
            .unwrap_or("No executable configured")
    ))
}

pub fn stop_running_game(app: &AppHandle, running_arc: Arc<Mutex<Option<RunningGameInfo>>>) -> Result<(), String> {
    let pid_opt = running_arc
        .lock()
        .ok()
        .and_then(|r| r.as_ref().and_then(|info| info.pid));

    if let Some(pid) = pid_opt {
        #[cfg(target_os = "windows")]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .output();
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = Command::new("kill")
                .args(["-9", &pid.to_string()])
                .output();
        }
    }

    if let Ok(mut lock) = running_arc.lock() {
        if let Some(info) = lock.take() {
            let _ = app.emit("game-exited", info.game_id);
        }
    }

    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        if win.is_fullscreen().unwrap_or(false) {
            let _ = win.set_always_on_top(true);
        }
        let _ = win.set_focus();
    }

    Ok(())
}

fn spawn_executable(
    exe_path: &Path,
    work_dir: Option<&Path>,
    launch_args: &str,
    run_as_admin: bool,
) -> Result<std::process::Child, String> {
    let args: Vec<&str> = launch_args.split_whitespace().collect();

    #[cfg(target_os = "windows")]
    {
        if run_as_admin {
            let arg_list = if args.is_empty() {
                String::new()
            } else {
                format!(" -ArgumentList '{}'", args.join("','"))
            };
            let wd = work_dir
                .map(|p| format!(" -WorkingDirectory '{}'", p.to_string_lossy().replace('\'', "''")))
                .unwrap_or_default();
            let ps_cmd = format!(
                "Start-Process -FilePath '{}'{} {} -Verb RunAs -Wait",
                exe_path.to_string_lossy().replace('\'', "''"),
                arg_list,
                wd
            );
            return Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
                .spawn()
                .map_err(|e| e.to_string());
        }
    }

    let _ = run_as_admin;
    let mut cmd = Command::new(exe_path);
    if let Some(dir) = work_dir {
        cmd.current_dir(dir);
    }
    if !args.is_empty() {
        cmd.args(&args);
    }
    cmd.spawn().map_err(|e| e.to_string())
}

fn open_uri(uri: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", uri])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(uri)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(uri)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
