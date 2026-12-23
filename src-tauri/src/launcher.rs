use crate::models::{Game, RunningGameInfo};
use chrono::Utc;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager};

pub struct LauncherState {
    pub running: Arc<Mutex<Option<RunningGameInfo>>>,
    pub active_install_dir: Arc<Mutex<Option<String>>>,
    pub cancelled: Arc<AtomicBool>,
    pub generation: Arc<AtomicU64>,
}

impl LauncherState {
    pub fn new() -> Self {
        Self {
            running: Arc::new(Mutex::new(None)),
            active_install_dir: Arc::new(Mutex::new(None)),
            cancelled: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn get_running(&self) -> Option<RunningGameInfo> {
        self.running.lock().ok().and_then(|r| r.clone())
    }
}

// =========================================================================
// WINDOWS WIN32 FOREGROUND & WINDOW Z-ORDER HANDOFF (ZERO EXTERNAL CRATES!)
// Keeps PrimeStation fullscreen (NOT minimized to taskbar!) while guaranteeing
// the launched game window cleanly appears ON TOP and receives foreground focus.
// =========================================================================
#[cfg(target_os = "windows")]
mod win32_focus {
    use std::collections::HashSet;
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type BOOL = i32;
    type LPARAM = isize;
    type UINT = u32;

    const ASFW_ANY: u32 = 0xFFFF_FFFF;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const HWND_BOTTOM: HWND = 1 as HWND;
    const SWP_NOSIZE: UINT = 0x0001;
    const SWP_NOMOVE: UINT = 0x0002;
    const SWP_NOACTIVATE: UINT = 0x0010;

    #[repr(C)]
    #[derive(Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn AllowSetForegroundWindow(dwProcessId: u32) -> BOOL;
        fn EnumWindows(
            lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL,
            lParam: LPARAM,
        ) -> BOOL;
        fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut u32) -> u32;
        fn IsWindowVisible(hWnd: HWND) -> BOOL;
        fn IsIconic(hWnd: HWND) -> BOOL;
        fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
        fn BringWindowToTop(hWnd: HWND) -> BOOL;
        fn SetForegroundWindow(hWnd: HWND) -> BOOL;
        fn SetWindowPos(
            hWnd: HWND,
            hWndInsertAfter: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            uFlags: UINT,
        ) -> BOOL;
    }

    struct SearchCtx {
        target_pids: HashSet<u32>,
        self_pid: u32,
        found_hwnd: HWND,
        found_pid: u32,
        best_area: i64,
    }

    extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam as *mut SearchCtx);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == ctx.self_pid || !ctx.target_pids.contains(&pid) {
                return 1;
            }
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            let w = (rect.right - rect.left) as i64;
            let h = (rect.bottom - rect.top) as i64;
            // Ignore tiny 0x0 / splash helper message windows; look for real game window (>= 240x160)
            if w >= 240 && h >= 160 {
                let area = w * h;
                if area > ctx.best_area {
                    ctx.best_area = area;
                    ctx.found_hwnd = hwnd;
                    ctx.found_pid = pid;
                }
            }
            1
        }
    }

    pub fn allow_any_foreground() {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
    }

    pub fn find_visible_window_for_pids(pids: &HashSet<u32>) -> Option<(usize, u32)> {
        if pids.is_empty() {
            return None;
        }
        let mut ctx = SearchCtx {
            target_pids: pids.clone(),
            self_pid: std::process::id(),
            found_hwnd: std::ptr::null_mut(),
            found_pid: 0,
            best_area: 0,
        };
        unsafe {
            EnumWindows(enum_cb, (&mut ctx as *mut SearchCtx) as LPARAM);
        }
        if !ctx.found_hwnd.is_null() {
            Some((ctx.found_hwnd as usize, ctx.found_pid))
        } else {
            None
        }
    }

    pub fn bring_game_above_primestation(game_hwnd: usize, prime_hwnd_opt: Option<isize>) {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if let Some(prime_raw) = prime_hwnd_opt {
                if prime_raw != 0 {
                    let _ = SetWindowPos(
                        prime_raw as HWND,
                        HWND_BOTTOM,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
            let hwnd = game_hwnd as HWND;
            if !hwnd.is_null() {
                if IsIconic(hwnd) != 0 {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                } else {
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
                let _ = BringWindowToTop(hwnd);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn send_primestation_to_bottom(prime_hwnd: isize) {
        if prime_hwnd == 0 {
            return;
        }
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetWindowPos(
                prime_hwnd as HWND,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(target_os = "windows")]
fn get_main_hwnd(app: &AppHandle) -> Option<isize> {
    app.get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
}

/// Collects the root PID, all descendant child PIDs, and any newly running process
/// whose executable resides inside `install_dir` (handles UE5/launcher bootstrappers & Steam URIs!).
fn collect_game_pids(
    sys: &mut System,
    root_pid: Option<u32>,
    install_dir_lower: Option<&str>,
    preexisting_pids: &HashSet<u32>,
) -> HashSet<u32> {
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let self_pid = std::process::id();
    let mut matched: HashSet<u32> = HashSet::new();

    if let Some(rp) = root_pid {
        if sys.process(sysinfo::Pid::from_u32(rp)).is_some() {
            matched.insert(rp);
        }
    }

    // Match any newly launched process inside the game's install directory
    if let Some(dir_l) = install_dir_lower {
        if dir_l.len() >= 4 {
            for (pid, proc_info) in sys.processes() {
                let raw_pid = pid.as_u32();
                if raw_pid == self_pid || preexisting_pids.contains(&raw_pid) {
                    continue;
                }
                if let Some(exe) = proc_info.exe() {
                    let exe_l = exe.to_string_lossy().to_lowercase();
                    if exe_l.starts_with(dir_l) {
                        matched.insert(raw_pid);
                    }
                }
            }
        }
    }

    // Expand recursively to include all child/grandchild processes spawned by any matched PID
    let mut changed = true;
    while changed {
        changed = false;
        for (pid, proc_info) in sys.processes() {
            let raw_pid = pid.as_u32();
            if raw_pid == self_pid || matched.contains(&raw_pid) {
                continue;
            }
            if let Some(parent) = proc_info.parent() {
                if matched.contains(&parent.as_u32()) {
                    matched.insert(raw_pid);
                    changed = true;
                }
            }
        }
    }

    matched
}

fn kill_pid_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
    }
}

pub fn focus_running_game_window(app: &AppHandle, launcher: &LauncherState) {
    let pid = launcher
        .running
        .lock()
        .ok()
        .and_then(|r| r.as_ref().and_then(|i| i.pid));
    let install_dir_lower = launcher
        .active_install_dir
        .lock()
        .ok()
        .and_then(|d| d.as_ref().map(|s| s.to_lowercase()));

    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(false);
    }

    #[cfg(target_os = "windows")]
    {
        let prime_hwnd = get_main_hwnd(app);
        let mut sys = System::new();
        let pids = collect_game_pids(
            &mut sys,
            pid,
            install_dir_lower.as_deref(),
            &HashSet::new(),
        );
        if let Some((game_hwnd, _)) = win32_focus::find_visible_window_for_pids(&pids) {
            win32_focus::bring_game_above_primestation(game_hwnd, prime_hwnd);
        } else if let Some(ph) = prime_hwnd {
            win32_focus::send_primestation_to_bottom(ph);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (pid, install_dir_lower);
    }
}

pub fn launch_game(
    app: &AppHandle,
    game: &Game,
    launcher: &LauncherState,
    on_game_ready: Box<dyn FnOnce() + Send>,
    on_exit_update: Box<dyn FnOnce(String, u64) + Send>,
) -> Result<RunningGameInfo, String> {
    let started_at = Utc::now().to_rfc3339();
    let start_instant = Instant::now();
    let my_gen = launcher.generation.fetch_add(1, Ordering::SeqCst) + 1;
    launcher.cancelled.store(false, Ordering::SeqCst);

    // Snapshot pre-existing PIDs so we can accurately detect newly spawned game/bootstrapper processes
    let mut init_sys = System::new();
    init_sys.refresh_processes(ProcessesToUpdate::All, true);
    let preexisting_pids: HashSet<u32> = init_sys.processes().keys().map(|p| p.as_u32()).collect();

    let install_dir_str = game
        .install_dir
        .clone()
        .or_else(|| {
            game.executable_path
                .as_deref()
                .and_then(|p| Path::new(p).parent())
                .map(|p| p.to_string_lossy().to_string())
        });
    if let Ok(mut dlock) = launcher.active_install_dir.lock() {
        *dlock = install_dir_str.clone();
    }

    // CRITICAL: Drop Always-on-Top WITHOUT minimizing to taskbar so:
    // 1. PrimeStation stays cleanly visible showing "Launching Game..." (with Cancel!) instead of dumping to desktop.
    // 2. As soon as the game window appears, it naturally renders ON TOP of PrimeStation!
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(false);
    }
    #[cfg(target_os = "windows")]
    win32_focus::allow_any_foreground();

    // Strategy 1: Direct executable path when available and exists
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
                phase: "launching".to_string(),
            };

            if let Ok(mut lock) = launcher.running.lock() {
                *lock = Some(info.clone());
            }

            let _ = app.emit("game-started", info.clone());

            let app_clone = app.clone();
            let game_id = game.id.clone();
            let running_clone = Arc::clone(&launcher.running);
            let dir_clone = Arc::clone(&launcher.active_install_dir);
            let cancelled_clone = Arc::clone(&launcher.cancelled);
            let gen_clone = Arc::clone(&launcher.generation);
            let install_dir_lower = install_dir_str.map(|s| s.to_lowercase());

            thread::spawn(move || {
                let mut child_proc = child;
                let mut sys = System::new();
                let mut ready_cb = Some(on_game_ready);
                let mut window_ready = false;
                let mut primary_exited = false;
                let mut grace_after_primary_exit: Option<Instant> = None;

                loop {
                    // Check if user cancelled launch or stopped the game
                    if cancelled_clone.load(Ordering::SeqCst)
                        || gen_clone.load(Ordering::SeqCst) != my_gen
                    {
                        let _ = child_proc.kill();
                        return;
                    }

                    if !primary_exited {
                        if let Ok(Some(_)) = child_proc.try_wait() {
                            primary_exited = true;
                            grace_after_primary_exit = Some(Instant::now());
                        }
                    }

                    let active_pids = collect_game_pids(
                        &mut sys,
                        if primary_exited { None } else { Some(pid) },
                        install_dir_lower.as_deref(),
                        &preexisting_pids,
                    );

                    // Detect when the game's actual visible window appears and bring it cleanly ON TOP of PrimeStation!
                    if !window_ready {
                        let mut became_ready = false;
                        #[cfg(target_os = "windows")]
                        {
                            if let Some((game_hwnd, win_pid)) =
                                win32_focus::find_visible_window_for_pids(&active_pids)
                            {
                                let prime_hwnd = get_main_hwnd(&app_clone);
                                win32_focus::bring_game_above_primestation(game_hwnd, prime_hwnd);
                                if let Ok(mut lock) = running_clone.lock() {
                                    if let Some(ref mut r) = *lock {
                                        r.pid = Some(win_pid);
                                        r.phase = "running".to_string();
                                    }
                                }
                                became_ready = true;
                            } else if start_instant.elapsed() >= Duration::from_secs(18)
                                && !active_pids.is_empty()
                            {
                                // Fallback if anti-cheat / fullscreen exclusive hid HWND from EnumWindows
                                if let Some(ph) = get_main_hwnd(&app_clone) {
                                    win32_focus::send_primestation_to_bottom(ph);
                                }
                                if let Ok(mut lock) = running_clone.lock() {
                                    if let Some(ref mut r) = *lock {
                                        r.phase = "running".to_string();
                                    }
                                }
                                became_ready = true;
                            }
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            if start_instant.elapsed() >= Duration::from_secs(3) {
                                if let Ok(mut lock) = running_clone.lock() {
                                    if let Some(ref mut r) = *lock {
                                        r.phase = "running".to_string();
                                    }
                                }
                                became_ready = true;
                            }
                        }

                        if became_ready {
                            window_ready = true;
                            if let Some(cb) = ready_cb.take() {
                                cb();
                            }
                            if let Ok(lock) = running_clone.lock() {
                                if let Some(ref updated) = *lock {
                                    let _ = app_clone.emit("game-window-ready", updated.clone());
                                }
                            }
                        }
                    }

                    // Exit detection:
                    // If the initial launcher/bootstrapper exited, allow a 6s grace window for it to spawn
                    // the real game binary (e.g., UE5 *-Win64-Shipping.exe or DRM launcher). Once ALL tracked
                    // processes in the tree/install_dir exit, the game has genuinely ended!
                    if primary_exited && active_pids.is_empty() {
                        let waited_enough = window_ready
                            || grace_after_primary_exit
                                .map(|t| t.elapsed() >= Duration::from_secs(6))
                                .unwrap_or(true);
                        if waited_enough {
                            break;
                        }
                    }

                    thread::sleep(Duration::from_millis(if window_ready { 900 } else { 250 }));
                }

                if cancelled_clone.load(Ordering::SeqCst)
                    || gen_clone.load(Ordering::SeqCst) != my_gen
                {
                    return;
                }

                let elapsed_mins = (start_instant.elapsed().as_secs() / 60).max(1);
                crate::logger::info(
                    "launcher",
                    &format!("Game '{}' exited after {} min — restoring PrimeStation", game_id, elapsed_mins),
                );
                if let Ok(mut lock) = running_clone.lock() {
                    *lock = None;
                }
                if let Ok(mut dlock) = dir_clone.lock() {
                    *dlock = None;
                }

                on_exit_update(game_id.clone(), elapsed_mins);
                let _ = app_clone.emit("game-exited", game_id);

                // Restore PrimeStation seamlessly to console fullscreen & Always-on-Top foreground
                if let Some(win) = app_clone.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    if win.is_fullscreen().unwrap_or(false) {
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
            phase: "launching".to_string(),
        };
        if let Ok(mut lock) = launcher.running.lock() {
            *lock = Some(info.clone());
        }
        let _ = app.emit("game-started", info.clone());

        let app_clone = app.clone();
        let game_id = game.id.clone();
        let running_clone = Arc::clone(&launcher.running);
        let dir_clone = Arc::clone(&launcher.active_install_dir);
        let cancelled_clone = Arc::clone(&launcher.cancelled);
        let gen_clone = Arc::clone(&launcher.generation);
        let install_dir_lower = install_dir_str.map(|s| s.to_lowercase());

        thread::spawn(move || {
            let mut sys = System::new();
            let mut ready_cb = Some(on_game_ready);
            let mut window_ready = false;
            let mut saw_game_process = false;

            loop {
                if cancelled_clone.load(Ordering::SeqCst)
                    || gen_clone.load(Ordering::SeqCst) != my_gen
                {
                    return;
                }

                let active_pids = collect_game_pids(
                    &mut sys,
                    None,
                    install_dir_lower.as_deref(),
                    &preexisting_pids,
                );
                if !active_pids.is_empty() {
                    saw_game_process = true;
                }

                if !window_ready {
                    let mut became_ready = false;
                    #[cfg(target_os = "windows")]
                    {
                        if let Some((game_hwnd, win_pid)) =
                            win32_focus::find_visible_window_for_pids(&active_pids)
                        {
                            let prime_hwnd = get_main_hwnd(&app_clone);
                            win32_focus::bring_game_above_primestation(game_hwnd, prime_hwnd);
                            if let Ok(mut lock) = running_clone.lock() {
                                if let Some(ref mut r) = *lock {
                                    r.pid = Some(win_pid);
                                    r.phase = "running".to_string();
                                }
                            }
                            became_ready = true;
                        } else if start_instant.elapsed() >= Duration::from_secs(12) {
                            if let Some(ph) = get_main_hwnd(&app_clone) {
                                win32_focus::send_primestation_to_bottom(ph);
                            }
                            if let Ok(mut lock) = running_clone.lock() {
                                if let Some(ref mut r) = *lock {
                                    r.phase = "running".to_string();
                                }
                            }
                            became_ready = true;
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        if start_instant.elapsed() >= Duration::from_secs(5) {
                            if let Ok(mut lock) = running_clone.lock() {
                                if let Some(ref mut r) = *lock {
                                    r.phase = "running".to_string();
                                }
                            }
                            became_ready = true;
                        }
                    }

                    if became_ready {
                        window_ready = true;
                        if let Some(cb) = ready_cb.take() {
                            cb();
                        }
                        if let Ok(lock) = running_clone.lock() {
                            if let Some(ref updated) = *lock {
                                let _ = app_clone.emit("game-window-ready", updated.clone());
                            }
                        }
                    }
                }

                // If we observed the real game process in install_dir, stay running until it exits;
                // otherwise release the URI handoff cleanly after 20s if no install_dir process appeared.
                if saw_game_process && active_pids.is_empty() {
                    break;
                }
                if !saw_game_process && start_instant.elapsed() >= Duration::from_secs(20) {
                    break;
                }

                thread::sleep(Duration::from_millis(if window_ready { 1000 } else { 300 }));
            }

            if cancelled_clone.load(Ordering::SeqCst)
                || gen_clone.load(Ordering::SeqCst) != my_gen
            {
                return;
            }

            let elapsed_mins = (start_instant.elapsed().as_secs() / 60).max(1);
            if let Ok(mut lock) = running_clone.lock() {
                *lock = None;
            }
            if let Ok(mut dlock) = dir_clone.lock() {
                *dlock = None;
            }
            on_exit_update(game_id.clone(), elapsed_mins);
            let _ = app_clone.emit("game-exited", game_id);

            if let Some(win) = app_clone.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                if win.is_fullscreen().unwrap_or(false) {
                    let _ = win.set_always_on_top(true);
                }
                let _ = win.set_focus();
            }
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

pub fn stop_running_game(app: &AppHandle, launcher: &LauncherState) -> Result<(), String> {
    launcher.cancelled.store(true, Ordering::SeqCst);
    launcher.generation.fetch_add(1, Ordering::SeqCst);

    let pid_opt = launcher
        .running
        .lock()
        .ok()
        .and_then(|r| r.as_ref().and_then(|info| info.pid));
    let install_dir_lower = launcher
        .active_install_dir
        .lock()
        .ok()
        .and_then(|d| d.as_ref().map(|s| s.to_lowercase()));

    let mut pids_to_kill: HashSet<u32> = HashSet::new();
    if let Some(pid) = pid_opt {
        pids_to_kill.insert(pid);
    }
    if install_dir_lower.is_some() || pid_opt.is_some() {
        let mut sys = System::new();
        let found = collect_game_pids(
            &mut sys,
            pid_opt,
            install_dir_lower.as_deref(),
            &HashSet::new(),
        );
        pids_to_kill.extend(found);
    }

    for pid in pids_to_kill {
        kill_pid_tree(pid);
    }

    if let Ok(mut lock) = launcher.running.lock() {
        if let Some(info) = lock.take() {
            let _ = app.emit("game-exited", info.game_id);
        }
    }
    if let Ok(mut dlock) = launcher.active_install_dir.lock() {
        *dlock = None;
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
                .map(|p| {
                    format!(
                        " -WorkingDirectory '{}'",
                        p.to_string_lossy().replace('\'', "''")
                    )
                })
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
