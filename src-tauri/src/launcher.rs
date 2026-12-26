use crate::models::{Game, RunningGameInfo};
use chrono::Utc;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager};

pub struct LauncherState {
    pub running: Arc<Mutex<Option<RunningGameInfo>>>,
    pub active_install_dir: Arc<Mutex<Option<String>>>,
    pub active_root_dirs: Arc<Mutex<Vec<String>>>,
    pub tracked_extra_pids: Arc<Mutex<HashSet<u32>>>,
    pub active_game_hwnd: Arc<AtomicUsize>,
    pub overlay_active: Arc<AtomicBool>,
    pub user_minimized: Arc<AtomicBool>,
    pub external_handoff: Arc<AtomicBool>,
    pub cancelled: Arc<AtomicBool>,
    pub generation: Arc<AtomicU64>,
}

impl LauncherState {
    pub fn new() -> Self {
        Self {
            running: Arc::new(Mutex::new(None)),
            active_install_dir: Arc::new(Mutex::new(None)),
            active_root_dirs: Arc::new(Mutex::new(Vec::new())),
            tracked_extra_pids: Arc::new(Mutex::new(HashSet::new())),
            active_game_hwnd: Arc::new(AtomicUsize::new(0)),
            overlay_active: Arc::new(AtomicBool::new(false)),
            user_minimized: Arc::new(AtomicBool::new(false)),
            external_handoff: Arc::new(AtomicBool::new(false)),
            cancelled: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn get_running(&self) -> Option<RunningGameInfo> {
        self.running.lock().ok().and_then(|r| r.clone())
    }

    pub fn set_overlay_active(&self, active: bool) {
        self.overlay_active.store(active, Ordering::SeqCst);
    }

    pub fn is_overlay_active(&self) -> bool {
        self.overlay_active.load(Ordering::SeqCst)
    }

    pub fn set_active_game_hwnd(&self, hwnd: usize) {
        self.active_game_hwnd.store(hwnd, Ordering::SeqCst);
    }

    pub fn get_active_game_hwnd(&self) -> usize {
        self.active_game_hwnd.load(Ordering::SeqCst)
    }

    pub fn set_user_minimized(&self, minimized: bool) {
        self.user_minimized.store(minimized, Ordering::SeqCst);
    }

    pub fn is_user_minimized(&self) -> bool {
        self.user_minimized.load(Ordering::SeqCst)
    }

    pub fn set_external_handoff(&self, active: bool) {
        self.external_handoff.store(active, Ordering::SeqCst);
    }

    pub fn is_external_handoff(&self) -> bool {
        self.external_handoff.load(Ordering::SeqCst)
    }
}

// =========================================================================
// WINDOWS WIN32 FOREGROUND & WINDOW Z-ORDER HANDOFF (ZERO EXTERNAL CRATES!)
// Guarantees:
// 1. PrimeStation synchronously strips WS_EX_TOPMOST (HWND_NOTOPMOST) the instant
//    a game launches — NEVER relying on tao's async SWP_ASYNCWINDOWPOS alone, and
//    NEVER allowing PrimeStation to block the game or Alt+Tab!
// 2. When the game window appears (including after a splash screen closes or via
//    Steam/Epic/launcher handoff), PrimeStation drops to HWND_BOTTOM and transfers
//    foreground focus to the game from PrimeStation's own foreground UI thread!
// =========================================================================
#[cfg(target_os = "windows")]
pub mod win32_focus {
    use std::collections::HashSet;
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type BOOL = i32;
    type LPARAM = isize;
    type UINT = u32;

    const ASFW_ANY: u32 = 0xFFFF_FFFF;
    const SW_SHOW: i32 = 5;
    const SW_MINIMIZE: i32 = 6;
    const SW_RESTORE: i32 = 9;
    const SW_FORCEMINIMIZE: i32 = 11;
    const HWND_BOTTOM: HWND = 1 as HWND;
    const HWND_TOPMOST: HWND = -1isize as HWND;
    const HWND_NOTOPMOST: HWND = -2isize as HWND;
    const SWP_NOSIZE: UINT = 0x0001;
    const SWP_NOMOVE: UINT = 0x0002;
    const SWP_NOZORDER: UINT = 0x0004;
    const SWP_NOACTIVATE: UINT = 0x0010;
    const SWP_FRAMECHANGED: UINT = 0x0020;
    const SWP_SHOWWINDOW: UINT = 0x0040;
    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;
    const WS_MINIMIZEBOX: isize = 0x0002_0000;
    const WS_SYSMENU: isize = 0x0008_0000;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const WM_SYSCOMMAND: UINT = 0x0112;
    const SC_MINIMIZE: usize = 0xF020;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MONITORINFO {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    const _: () = assert!(std::mem::size_of::<MONITORINFO>() == 40);

    #[link(name = "user32")]
    extern "system" {
        fn AllowSetForegroundWindow(dwProcessId: u32) -> BOOL;
        fn AttachThreadInput(idAttach: u32, idAttachTo: u32, fAttach: BOOL) -> BOOL;
        fn EnumWindows(
            lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL,
            lParam: LPARAM,
        ) -> BOOL;
        fn GetForegroundWindow() -> HWND;
        fn MonitorFromWindow(hWnd: HWND, dwFlags: u32) -> *mut c_void;
        fn GetMonitorInfoW(hMonitor: *mut c_void, lpmi: *mut MONITORINFO) -> BOOL;
        fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
        fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
        fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut u32) -> u32;
        fn IsWindow(hWnd: HWND) -> BOOL;
        fn IsWindowVisible(hWnd: HWND) -> BOOL;
        fn IsIconic(hWnd: HWND) -> BOOL;
        fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
        fn BringWindowToTop(hWnd: HWND) -> BOOL;
        fn SetForegroundWindow(hWnd: HWND) -> BOOL;
        fn SetActiveWindow(hWnd: HWND) -> HWND;
        fn SetFocus(hWnd: HWND) -> HWND;
        fn PostMessageW(hWnd: HWND, msg: UINT, wParam: usize, lParam: LPARAM) -> BOOL;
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

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: BOOL, dwProcessId: u32) -> *mut c_void;
        fn GetExitCodeProcess(hProcess: *mut c_void, lpExitCode: *mut u32) -> BOOL;
        fn CloseHandle(hObject: *mut c_void) -> BOOL;
    }

    /// Ultra-lightweight (<0.01ms) Windows liveness check for a single PID, avoiding full 300-process
    /// `sysinfo::refresh_processes` scans while a game is actively running!
    pub fn is_pid_alive(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return false;
            }
            let mut code: u32 = 0;
            let ok = GetExitCodeProcess(h, &mut code);
            let _ = CloseHandle(h);
            ok != 0 && code == STILL_ACTIVE
        }
    }

    pub fn is_window_alive_and_visible(hwnd_raw: usize) -> bool {
        if hwnd_raw == 0 {
            return false;
        }
        unsafe {
            let hwnd = hwnd_raw as HWND;
            IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0
        }
    }

    pub fn is_window_minimized(hwnd_raw: isize) -> bool {
        if hwnd_raw == 0 {
            return false;
        }
        unsafe {
            let hwnd = hwnd_raw as HWND;
            IsWindow(hwnd) != 0 && IsIconic(hwnd) != 0
        }
    }

    pub fn is_foreground_own_process() -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return false;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut pid);
            pid == std::process::id()
        }
    }

    struct SearchCtx {
        target_pids: HashSet<u32>,
        self_pid: u32,
        min_w: i64,
        min_h: i64,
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
            if w >= ctx.min_w && h >= ctx.min_h {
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

    pub fn is_window_topmost(hwnd_raw: isize) -> bool {
        if hwnd_raw == 0 {
            return false;
        }
        unsafe { (GetWindowLongPtrW(hwnd_raw as HWND, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0 }
    }

    pub fn is_window_foreground(hwnd_raw: usize) -> bool {
        if hwnd_raw == 0 {
            return false;
        }
        unsafe { GetForegroundWindow() == (hwnd_raw as HWND) }
    }

    /// Synchronously enforces or strips `WS_EX_TOPMOST` on Windows (never using SWP_ASYNCWINDOWPOS!).
    /// When `on_top == false`, explicitly calls `HWND_NOTOPMOST` + verifies `WS_EX_TOPMOST == 0`,
    /// and optionally pushes the window to `HWND_BOTTOM` so games & Alt+Tab are 100% unobstructed.
    pub fn set_window_topmost_sync(hwnd_raw: isize, on_top: bool, send_to_bottom_if_off: bool) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = hwnd_raw as HWND;
            if IsWindow(hwnd) == 0 {
                return;
            }
            if on_top {
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                return;
            }

            let _ = AllowSetForegroundWindow(ASFW_ANY);
            // Step 1: Synchronous HWND_NOTOPMOST strips WS_EX_TOPMOST from the window band.
            let _ = SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            // Step 2: Double-verify GWL_EXSTYLE; if WS_EX_TOPMOST somehow clung, force-clear + re-apply.
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (ex & WS_EX_TOPMOST) != 0 {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !WS_EX_TOPMOST);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_NOTOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            // Step 3: Push behind normal windows ONLY AFTER WS_EX_TOPMOST is guaranteed cleared!
            if send_to_bottom_if_off {
                let _ = SetWindowPos(
                    hwnd,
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

    /// Forces a running game window into **Always-on-Top (`HWND_TOPMOST`)** + active foreground,
    /// while keeping PrimeStation strictly non-topmost at `HWND_BOTTOM` directly behind it (NEVER
    /// auto-minimized to the Windows taskbar!).
    pub fn force_window_topmost_and_foreground(target_hwnd: usize) -> bool {
        if target_hwnd == 0 {
            return false;
        }
        unsafe {
            let hwnd = target_hwnd as HWND;
            if IsWindow(hwnd) == 0 {
                return false;
            }
            let _ = AllowSetForegroundWindow(ASFW_ANY);

            let cur_tid = GetCurrentThreadId();
            let fg_hwnd = GetForegroundWindow();
            let fg_tid = if !fg_hwnd.is_null() {
                GetWindowThreadProcessId(fg_hwnd, std::ptr::null_mut())
            } else {
                0
            };
            let target_tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());

            let attached_fg = fg_tid != 0
                && fg_tid != cur_tid
                && AttachThreadInput(cur_tid, fg_tid, 1) != 0;
            let attached_target = target_tid != 0
                && target_tid != cur_tid
                && target_tid != fg_tid
                && AttachThreadInput(cur_tid, target_tid, 1) != 0;

            if IsIconic(hwnd) != 0 {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }

            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetActiveWindow(hwnd);

            if attached_target {
                let _ = AttachThreadInput(cur_tid, target_tid, 0);
            }
            if attached_fg {
                let _ = AttachThreadInput(cur_tid, fg_tid, 0);
            }

            GetForegroundWindow() == hwnd
        }
    }

    pub fn release_game_topmost(game_hwnd: usize) {
        if game_hwnd == 0 {
            return;
        }
        set_window_topmost_sync(game_hwnd as isize, false, false);
    }

    pub fn find_visible_window_for_pids(
        pids: &HashSet<u32>,
        min_w: i64,
        min_h: i64,
    ) -> Option<(usize, u32)> {
        if pids.is_empty() {
            return None;
        }
        let mut ctx = SearchCtx {
            target_pids: pids.clone(),
            self_pid: std::process::id(),
            min_w,
            min_h,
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

    pub fn bring_game_above_primestation(game_hwnd: usize, prime_hwnd_opt: Option<isize>) -> bool {
        if let Some(prime_raw) = prime_hwnd_opt {
            if prime_raw != 0 {
                set_window_topmost_sync(prime_raw, false, true);
            }
        }
        let ok = force_window_topmost_and_foreground(game_hwnd);
        if let Some(prime_raw) = prime_hwnd_opt {
            if prime_raw != 0 {
                // Ensure PrimeStation stayed strictly non-topmost & directly behind the game at HWND_BOTTOM
                set_window_topmost_sync(prime_raw, false, true);
            }
        }
        ok
    }

    /// Lifts PrimeStation Overlay / UI cleanly ABOVE a forced-topmost running game:
    /// 1. Strips `WS_EX_TOPMOST` from the running game so the game cannot cover the Overlay.
    /// 2. Forces PrimeStation `HWND_TOPMOST` + foreground so no background popup can intrude!
    pub fn lift_primestation_overlay_above_game(
        prime_hwnd_raw: isize,
        game_hwnd: usize,
        is_fullscreen: bool,
    ) {
        if game_hwnd != 0 {
            release_game_topmost(game_hwnd);
        }
        if prime_hwnd_raw == 0 {
            return;
        }
        if is_fullscreen {
            enforce_fullscreen_above_taskbar_and_start_menu(prime_hwnd_raw);
        } else {
            let _ = force_window_topmost_and_foreground(prime_hwnd_raw as usize);
        }
    }

    /// Lightweight idle console guardian tick: if PrimeStation is not minimized and an external
    /// stray popup stole foreground or PrimeStation lost `WS_EX_TOPMOST`, re-assert fullscreen
    /// Always-on-Top immediately without interfering with our own child windows (e.g. PrimeBrowser).
    pub fn enforce_primestation_topmost_guardian_tick(prime_hwnd_raw: isize) {
        if prime_hwnd_raw == 0 {
            return;
        }
        if is_window_minimized(prime_hwnd_raw) {
            return;
        }
        if is_foreground_own_process() {
            if is_window_foreground(prime_hwnd_raw as usize) && !is_window_topmost(prime_hwnd_raw) {
                set_window_topmost_sync(prime_hwnd_raw, true, false);
            }
            return;
        }
        // An external stray window popped in front of PrimeStation in console fullscreen mode!
        enforce_fullscreen_above_taskbar_and_start_menu(prime_hwnd_raw);
    }

    /// Forces PrimeStation cleanly into true edge-to-edge console fullscreen ON TOP of the Windows
    /// Taskbar (`Shell_TrayWnd`) AND explicitly claims foreground focus via `AttachThreadInput` so
    /// an open Windows Start Menu / Search overlay (`StartMenuExperienceHost`) immediately closes!
    pub fn enforce_fullscreen_above_taskbar_and_start_menu(prime_hwnd_raw: isize) {
        if prime_hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = prime_hwnd_raw as HWND;
            if IsWindow(hwnd) == 0 {
                return;
            }
            let _ = AllowSetForegroundWindow(ASFW_ANY);

            let cur_tid = GetCurrentThreadId();
            let fg_hwnd = GetForegroundWindow();
            let fg_tid = if !fg_hwnd.is_null() {
                GetWindowThreadProcessId(fg_hwnd, std::ptr::null_mut())
            } else {
                0
            };
            let attached =
                fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;

            if IsIconic(hwnd) != 0 {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }

            // Cover exact full monitor bounds (including taskbar area) synchronously with HWND_TOPMOST
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cb_size: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !hmon.is_null() && GetMonitorInfoW(hmon, &mut mi) != 0 {
                let w = (mi.rc_monitor.right - mi.rc_monitor.left).max(640);
                let h = (mi.rc_monitor.bottom - mi.rc_monitor.top).max(480);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    mi.rc_monitor.left,
                    mi.rc_monitor.top,
                    w,
                    h,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
            } else {
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
            }

            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetActiveWindow(hwnd);
            let _ = SetFocus(hwnd);

            if attached {
                let _ = AttachThreadInput(cur_tid, fg_tid, 0);
            }
        }
    }

    /// Reliably minimizes a borderless/undecorated PrimeStation window straight to the Windows
    /// Taskbar, bypassing tao's Windows `apply_diff` bug (which calls `ShowWindow(SW_SHOW)` right
    /// after `SW_MINIMIZE` and `SetWindowPlacement(SW_SHOWNORMAL)` on `set_fullscreen(false)`!).
    pub fn minimize_window_force_sync(prime_hwnd_raw: isize) {
        if prime_hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = prime_hwnd_raw as HWND;
            if IsWindow(hwnd) == 0 {
                return;
            }
            set_window_topmost_sync(prime_hwnd_raw, false, true);
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let needed = WS_MINIMIZEBOX | WS_SYSMENU;
            if (style & needed) != needed {
                let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, style | needed);
                let _ = SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
            if IsIconic(hwnd) == 0 {
                let _ = ShowWindow(hwnd, SW_FORCEMINIMIZE);
            }
            if IsIconic(hwnd) == 0 {
                let _ = PostMessageW(hwnd, WM_SYSCOMMAND, SC_MINIMIZE, 0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn get_main_hwnd(app: &AppHandle) -> Option<isize> {
    app.get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
}

/// Unified, race-free helper for toggling PrimeStation's Always-on-Top state.
/// 1. Synchronizes `tao`'s internal `WindowFlags::ALWAYS_ON_TOP` via `win.set_always_on_top(on_top)`.
/// 2. On Windows, queues a FIFO main-thread synchronous `SetWindowPos(HWND_NOTOPMOST / HWND_TOPMOST)`
///    AFTER `tao`'s own `execute_in_thread`, eliminating `tao`'s `SWP_ASYNCWINDOWPOS` + fullscreen
///    re-activation race that previously left `WS_EX_TOPMOST` stuck over games and Alt+Tab!
pub fn set_primestation_topmost(app: &AppHandle, on_top: bool, send_to_bottom_if_off: bool) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(on_top);
        #[cfg(target_os = "windows")]
        {
            if let Ok(hwnd) = win.hwnd() {
                let raw = hwnd.0 as isize;
                let _ = app.run_on_main_thread(move || {
                    win32_focus::set_window_topmost_sync(raw, on_top, send_to_bottom_if_off);
                });
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = send_to_bottom_if_off;
    }
}

/// Enforces true console fullscreen ON TOP of the Windows Taskbar & dismisses any open Start Menu
/// (must ONLY be called when no game is running and the user wants fullscreen!).
pub fn enforce_console_fullscreen_foreground(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_fullscreen(true);
        let _ = win.set_always_on_top(true);
        let _ = win.set_focus();
        #[cfg(target_os = "windows")]
        {
            if let Ok(hwnd) = win.hwnd() {
                let raw = hwnd.0 as isize;
                let _ = app.run_on_main_thread(move || {
                    win32_focus::enforce_fullscreen_above_taskbar_and_start_menu(raw);
                });
            }
        }
    }
}

/// Reliably minimizes PrimeStation to the Windows Taskbar in BOTH Controller Mode and Mouse Mode!
/// Executes synchronous Win32 `HWND_NOTOPMOST` + `WS_MINIMIZEBOX` + `ShowWindow(SW_MINIMIZE)` on the
/// UI thread AFTER `tao`'s `set_fullscreen(false)`, plus a 120ms follow-up check so `tao`'s
/// `SetWindowPlacement(SW_SHOWNORMAL)` can never bounce the window back up!
pub fn minimize_primestation_to_taskbar(app: &AppHandle) -> Result<(), String> {
    let Some(win) = app.get_webview_window("main") else {
        return Ok(());
    };
    let was_fs = win.is_fullscreen().unwrap_or(false);
    let _ = win.set_always_on_top(false);
    if was_fs {
        let _ = win.set_fullscreen(false);
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = win.hwnd() {
            let raw = hwnd.0 as isize;
            let _ = app.run_on_main_thread(move || {
                win32_focus::minimize_window_force_sync(raw);
            });
            // Follow-up pass after tao finishes any queued SetWindowPlacement from set_fullscreen(false)
            let app_follow = app.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(120));
                let _ = app_follow.run_on_main_thread(move || {
                    win32_focus::minimize_window_force_sync(raw);
                });
            });
            return Ok(());
        }
    }

    win.minimize().map_err(|e| e.to_string())
}

/// Lifts PrimeStation Overlay / UI cleanly ABOVE a running game (dropping the game's Always-on-Top
/// first, then bringing PrimeStation to `HWND_TOPMOST` foreground so the overlay & UI stay crisp
/// on top of the game and no stray popup can appear in front!).
pub fn bring_primestation_over_game_overlay(app: &AppHandle, launcher: &LauncherState) {
    launcher.set_user_minimized(false);
    launcher.set_external_handoff(false);
    if let Some(win) = app.get_webview_window("main") {
        let is_fs = win.is_fullscreen().unwrap_or(false);
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_always_on_top(true);
        #[cfg(target_os = "windows")]
        {
            let game_hwnd = launcher.get_active_game_hwnd();
            if let Ok(hwnd) = win.hwnd() {
                let raw = hwnd.0 as isize;
                let _ = app.run_on_main_thread(move || {
                    win32_focus::lift_primestation_overlay_above_game(raw, game_hwnd, is_fs);
                });
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = is_fs;
            let _ = win.set_focus();
        }
    }
}

/// Lightweight idle Console Z-Order Guardian (Windows only).
/// Checks every ~900ms (<0.02ms per check, zero process scans): when NO game is running, user
/// hasn't explicitly minimized PrimeStation, isn't in Windowed / Mouse / External Tool mode,
/// ensures PrimeStation stays `HWND_TOPMOST` so stray OS/app popups NEVER appear in front of it!
pub fn start_console_zorder_guardian(app: AppHandle) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }

    #[cfg(target_os = "windows")]
    {
        thread::Builder::new()
            .name("primestation-zorder-guard".into())
            .spawn(move || {
                // Let boot sequence settle before active guarding starts
                thread::sleep(Duration::from_millis(1600));
                loop {
                    thread::sleep(Duration::from_millis(900));

                    if crate::dualsense::is_desktop_mouse_active() {
                        continue;
                    }
                    let Some(st) = app.try_state::<crate::AppState>() else {
                        continue;
                    };
                    if st.launcher.get_running().is_some()
                        || st.launcher.is_user_minimized()
                        || st.launcher.is_external_handoff()
                    {
                        continue;
                    }
                    let want_fs = st
                        .settings
                        .lock()
                        .map(|s| s.start_fullscreen)
                        .unwrap_or(true);
                    if !want_fs {
                        continue;
                    }
                    let Some(win) = app.get_webview_window("main") else {
                        continue;
                    };
                    if !win.is_fullscreen().unwrap_or(false) {
                        continue;
                    }
                    let Ok(hwnd) = win.hwnd() else {
                        continue;
                    };
                    let raw = hwnd.0 as isize;
                    if win32_focus::is_window_minimized(raw) {
                        continue;
                    }
                    let need_fix = !win32_focus::is_window_topmost(raw)
                        || (!win32_focus::is_foreground_own_process()
                            && !win32_focus::is_window_foreground(raw as usize));
                    if need_fix {
                        let _ = app.run_on_main_thread(move || {
                            win32_focus::enforce_primestation_topmost_guardian_tick(raw);
                        });
                    }
                }
            })
            .ok();
    }
}

/// Runs the PrimeStation -> Game foreground & Always-on-Top handoff on PrimeStation's main UI
/// thread (which owns Win32 foreground rights!), forcing the game `HWND_TOPMOST` and parking
/// PrimeStation behind it at `HWND_BOTTOM` (NEVER auto-minimizing PrimeStation!).
#[cfg(target_os = "windows")]
fn dispatch_game_handoff_on_ui_thread(app: &AppHandle, game_hwnd: usize, game_pid: u32) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(false);
    }
    let prime_hwnd = get_main_hwnd(app);
    let _ = app.run_on_main_thread(move || {
        let fg_ok = win32_focus::bring_game_above_primestation(game_hwnd, prime_hwnd);
        let game_top = win32_focus::is_window_topmost(game_hwnd as isize);
        let still_topmost = prime_hwnd
            .map(win32_focus::is_window_topmost)
            .unwrap_or(false);
        crate::logger::info(
            "launcher",
            &format!(
                "Win32 forced game Always-on-Top HWND=0x{:x} PID={} fg_ok={} game_topmost={} prime_topmost={}",
                game_hwnd, game_pid, fg_ok, game_top, still_topmost
            ),
        );
    });
}

fn is_generic_container_dir(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "" | "games"
            | "game"
            | "common"
            | "steamapps"
            | "steam"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "users"
            | "desktop"
            | "downloads"
            | "epic games"
            | "gog games"
            | "ubisoft game launcher"
            | "ea games"
            | "origin games"
            | "xboxgames"
            | "applications"
    )
}

fn is_nested_bin_segment(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "bin"
            | "bins"
            | "binaries"
            | "win64"
            | "win32"
            | "x64"
            | "x86"
            | "x86_64"
            | "amd64"
            | "shipping"
            | "retail"
            | "launcher"
            | "engine"
            | "work"
            | "ph_ft"
            | "release"
            | "build"
    )
}

/// Infers normalized lowercase install root directories for a game, safely walking up out of
/// nested `Engine/Binaries/Win64` or `work/bin/x64` folders without ever climbing into generic
/// container roots like `C:\Games` or `steamapps\common`.
pub(crate) fn infer_game_root_dirs(
    install_dir: Option<&str>,
    executable_path: Option<&str>,
) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    let mut push_norm = |raw: &str| {
        let norm = raw.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase();
        if norm.len() >= 4 && !dirs.contains(&norm) {
            dirs.push(norm);
        }
    };

    if let Some(id) = install_dir {
        push_norm(id);
    }

    if let Some(exe) = executable_path {
        let exe_norm = exe.replace('\\', "/");
        let mut cur_opt = Path::new(&exe_norm).parent();
        if let Some(immediate) = cur_opt {
            push_norm(&immediate.to_string_lossy());
        }
        // Walk up through nested binary segments (e.g., Engine/Binaries/Win64 -> GameRoot)
        let mut climbed = 0u8;
        while let Some(cur) = cur_opt {
            let seg = cur
                .file_name()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !is_nested_bin_segment(&seg) || climbed >= 5 {
                break;
            }
            if let Some(parent) = cur.parent() {
                let p_seg = parent
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                let depth = parent.components().count();
                if depth >= 2 && !is_generic_container_dir(&p_seg) {
                    push_norm(&parent.to_string_lossy());
                    cur_opt = Some(parent);
                    climbed += 1;
                    continue;
                }
            }
            break;
        }
    }

    dirs
}

/// Returns true if a process executable filename belongs to Windows shell, PrimeStation itself,
/// or a store/browser helper rather than a launched game.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn is_ignored_system_or_store_process(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "primestation.exe"
            | "explorer.exe"
            | "svchost.exe"
            | "conhost.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "windowsterminal.exe"
            | "openconsole.exe"
            | "msedgewebview2.exe"
            | "msedge.exe"
            | "chrome.exe"
            | "firefox.exe"
            | "brave.exe"
            | "discord.exe"
            | "steam.exe"
            | "steamwebhelper.exe"
            | "steamservice.exe"
            | "gameoverlayui.exe"
            | "epicgameslauncher.exe"
            | "epicwebhelper.exe"
            | "eadesktop.exe"
            | "eabackgroundservice.exe"
            | "upc.exe"
            | "ubisoftconnect.exe"
            | "galaxyclient.exe"
            | "taskmgr.exe"
            | "taskhostw.exe"
            | "searchhost.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "textinputhost.exe"
            | "applicationframehost.exe"
            | "systemsettings.exe"
            | "dwm.exe"
            | "csrss.exe"
            | "runtimebroker.exe"
            | "werfault.exe"
    )
}

/// Collects the root PID, any adopted extra PIDs, all descendant child PIDs, and any newly running
/// process whose executable resides inside any inferred `root_dirs`.
fn collect_game_pids(
    sys: &mut System,
    root_pid: Option<u32>,
    extra_pids: &HashSet<u32>,
    root_dirs_lower: &[String],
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
    for &ep in extra_pids {
        if ep != self_pid && sys.process(sysinfo::Pid::from_u32(ep)).is_some() {
            matched.insert(ep);
        }
    }

    // Match any newly launched process inside any of the game's inferred root directories
    if !root_dirs_lower.is_empty() {
        for (pid, proc_info) in sys.processes() {
            let raw_pid = pid.as_u32();
            if raw_pid == self_pid || preexisting_pids.contains(&raw_pid) {
                continue;
            }
            if let Some(exe) = proc_info.exe() {
                let exe_l = exe.to_string_lossy().replace('/', "\\").to_lowercase();
                if root_dirs_lower.iter().any(|dir_l| exe_l.starts_with(dir_l)) {
                    matched.insert(raw_pid);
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

/// Fallback detection for Steam/Epic/DRM-reparented games whose real executable lives outside the
/// original folder or launched via a store daemon: collects all brand-new non-system PIDs spawned
/// after launch and checks whether any of them created a large visible game window (>= 640x400).
#[cfg(target_os = "windows")]
fn find_newly_spawned_game_window(
    sys: &System,
    preexisting_pids: &HashSet<u32>,
) -> Option<(usize, u32)> {
    let self_pid = std::process::id();
    let mut candidate_pids: HashSet<u32> = HashSet::new();
    for (pid, proc_info) in sys.processes() {
        let raw_pid = pid.as_u32();
        if raw_pid == self_pid || preexisting_pids.contains(&raw_pid) {
            continue;
        }
        let name_l = proc_info.name().to_string_lossy().to_lowercase();
        if is_ignored_system_or_store_process(&name_l) {
            continue;
        }
        candidate_pids.insert(raw_pid);
    }
    win32_focus::find_visible_window_for_pids(&candidate_pids, 640, 400)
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
    launcher.set_overlay_active(false);
    let pid = launcher
        .running
        .lock()
        .ok()
        .and_then(|r| r.as_ref().and_then(|i| i.pid));
    let root_dirs = launcher
        .active_root_dirs
        .lock()
        .ok()
        .map(|d| d.clone())
        .unwrap_or_default();
    let extra_pids = launcher
        .tracked_extra_pids
        .lock()
        .ok()
        .map(|s| s.clone())
        .unwrap_or_default();

    // Always strip WS_EX_TOPMOST from PrimeStation & park it directly behind the game (NEVER minimized!)
    set_primestation_topmost(app, false, true);

    #[cfg(target_os = "windows")]
    {
        let cached_hwnd = launcher.get_active_game_hwnd();
        if cached_hwnd != 0 && win32_focus::is_window_alive_and_visible(cached_hwnd) {
            dispatch_game_handoff_on_ui_thread(app, cached_hwnd, pid.unwrap_or(0));
            return;
        }
        let mut sys = System::new();
        let pids = collect_game_pids(&mut sys, pid, &extra_pids, &root_dirs, &HashSet::new());
        if let Some((game_hwnd, win_pid)) =
            win32_focus::find_visible_window_for_pids(&pids, 240, 160)
        {
            launcher.set_active_game_hwnd(game_hwnd);
            dispatch_game_handoff_on_ui_thread(app, game_hwnd, win_pid);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (pid, root_dirs, extra_pids);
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
    launcher.set_overlay_active(false);
    launcher.set_active_game_hwnd(0);
    launcher.set_user_minimized(false);
    launcher.set_external_handoff(false);
    if let Ok(mut elock) = launcher.tracked_extra_pids.lock() {
        elock.clear();
    }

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
    let root_dirs_lower = infer_game_root_dirs(
        install_dir_str.as_deref(),
        game.executable_path.as_deref(),
    );
    if let Ok(mut dlock) = launcher.active_install_dir.lock() {
        *dlock = install_dir_str.clone();
    }
    if let Ok(mut rlock) = launcher.active_root_dirs.lock() {
        *rlock = root_dirs_lower.clone();
    }

    // CRITICAL: Immediately release Always-on-Top (`WS_EX_TOPMOST`) synchronously on the Win32 UI
    // thread WITHOUT minimizing PrimeStation to taskbar:
    // 1. PrimeStation stays cleanly visible showing "Launching Game..." (with Cancel!) during startup.
    // 2. PrimeStation is NO LONGER Always-on-Top from t=0ms, so the game appears ON TOP and Alt+Tab
    //    works 100% natively!
    set_primestation_topmost(app, false, false);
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
            let roots_clone = Arc::clone(&launcher.active_root_dirs);
            let extra_pids_clone = Arc::clone(&launcher.tracked_extra_pids);
            let active_hwnd_clone = Arc::clone(&launcher.active_game_hwnd);
            let overlay_clone = Arc::clone(&launcher.overlay_active);
            let user_min_clone = Arc::clone(&launcher.user_minimized);
            let cancelled_clone = Arc::clone(&launcher.cancelled);
            let gen_clone = Arc::clone(&launcher.generation);

            thread::spawn(move || {
                let mut child_proc = child;
                let mut sys = System::new();
                let mut ready_cb = Some(on_game_ready);
                let mut window_ready = false;
                let mut primary_exited = false;
                let mut grace_after_primary_exit: Option<Instant> = None;
                #[allow(unused_mut)]
                let mut local_extra_pids: HashSet<u32> = HashSet::new();
                #[cfg(target_os = "windows")]
                let mut last_focused_hwnd: usize = 0;
                #[cfg(target_os = "windows")]
                let mut last_focused_pid: u32 = pid;
                #[cfg(target_os = "windows")]
                let mut last_full_scan = Instant::now() - Duration::from_secs(60);
                #[cfg(target_os = "windows")]
                let mut last_enforce_at = Instant::now() - Duration::from_secs(60);

                loop {
                    if cancelled_clone.load(Ordering::SeqCst)
                        || gen_clone.load(Ordering::SeqCst) != my_gen
                    {
                        let _ = child_proc.kill();
                        return;
                    }

                    let overlay_open = overlay_clone.load(Ordering::SeqCst);

                    // STRICT Z-ORDER INVARIANT WHILE IN-GAME (!overlay_open):
                    // PrimeStation MUST stay strictly non-topmost behind the game (NEVER minimized!).
                    #[cfg(target_os = "windows")]
                    {
                        if !overlay_open {
                            if let Some(ph) = get_main_hwnd(&app_clone) {
                                if win32_focus::is_window_topmost(ph) {
                                    set_primestation_topmost(&app_clone, false, window_ready);
                                }
                            }
                        }
                    }

                    if !primary_exited {
                        if let Ok(Some(_)) = child_proc.try_wait() {
                            primary_exited = true;
                            grace_after_primary_exit = Some(Instant::now());
                        }
                    }

                    // ZERO-OVERHEAD IN-GAME FAST PATH (Windows):
                    // Once the real game window is alive and visible, avoid scanning all 300+ OS
                    // processes every tick! Only check the single HWND + PID (<0.01ms) and enforce
                    // forced Always-on-Top on the game whenever `!overlay_open`.
                    #[cfg(target_os = "windows")]
                    let fast_hwnd_alive = window_ready
                        && last_focused_hwnd != 0
                        && win32_focus::is_window_alive_and_visible(last_focused_hwnd)
                        && (last_focused_pid == 0 || win32_focus::is_pid_alive(last_focused_pid));
                    #[cfg(not(target_os = "windows"))]
                    let fast_hwnd_alive = false;

                    #[cfg(target_os = "windows")]
                    let need_full_scan = !fast_hwnd_alive
                        || (start_instant.elapsed() <= Duration::from_secs(60)
                            && last_full_scan.elapsed() >= Duration::from_secs(3));
                    #[cfg(not(target_os = "windows"))]
                    let need_full_scan = true;

                    let mut active_pids: HashSet<u32> = HashSet::new();
                    if need_full_scan {
                        #[cfg(target_os = "windows")]
                        {
                            last_full_scan = Instant::now();
                        }
                        active_pids = collect_game_pids(
                            &mut sys,
                            if primary_exited { None } else { Some(pid) },
                            &local_extra_pids,
                            &root_dirs_lower,
                            &preexisting_pids,
                        );
                    } else {
                        #[cfg(target_os = "windows")]
                        if last_focused_pid != 0 {
                            active_pids.insert(last_focused_pid);
                        }
                    }

                    // Detect game window (and continuously enforce forced Always-on-Top on the game!)
                    #[cfg(target_os = "windows")]
                    {
                        let mut found = if need_full_scan {
                            win32_focus::find_visible_window_for_pids(&active_pids, 240, 160)
                        } else if fast_hwnd_alive {
                            Some((last_focused_hwnd, last_focused_pid))
                        } else {
                            None
                        };

                        if found.is_none()
                            && !window_ready
                            && start_instant.elapsed() >= Duration::from_secs(2)
                        {
                            if let Some((new_hwnd, new_pid)) =
                                find_newly_spawned_game_window(&sys, &preexisting_pids)
                            {
                                local_extra_pids.insert(new_pid);
                                active_pids.insert(new_pid);
                                if let Ok(mut elock) = extra_pids_clone.lock() {
                                    elock.insert(new_pid);
                                }
                                crate::logger::info(
                                    "launcher",
                                    &format!(
                                        "Adopted newly spawned game window HWND=0x{:x} PID={}",
                                        new_hwnd, new_pid
                                    ),
                                );
                                found = Some((new_hwnd, new_pid));
                            }
                        }

                        if let Some((game_hwnd, win_pid)) = found {
                            if last_focused_hwnd != 0 && last_focused_hwnd != game_hwnd {
                                win32_focus::release_game_topmost(last_focused_hwnd);
                            }
                            last_focused_hwnd = game_hwnd;
                            last_focused_pid = win_pid;
                            active_hwnd_clone.store(game_hwnd, Ordering::SeqCst);

                            let needs_enforce = !window_ready
                                || (!overlay_open
                                    && !crate::dualsense::is_desktop_mouse_active()
                                    && last_enforce_at.elapsed() >= Duration::from_millis(750)
                                    && (!win32_focus::is_window_topmost(game_hwnd as isize)
                                        || !win32_focus::is_window_foreground(game_hwnd)));

                            if needs_enforce {
                                dispatch_game_handoff_on_ui_thread(&app_clone, game_hwnd, win_pid);
                                last_enforce_at = Instant::now();
                            }

                            if !window_ready {
                                window_ready = true;
                                if let Ok(mut lock) = running_clone.lock() {
                                    if let Some(ref mut r) = *lock {
                                        r.pid = Some(win_pid);
                                        r.phase = "running".to_string();
                                    }
                                }
                                if let Some(cb) = ready_cb.take() {
                                    cb();
                                }
                                if let Ok(lock) = running_clone.lock() {
                                    if let Some(ref updated) = *lock {
                                        let _ = app_clone.emit("game-window-ready", updated.clone());
                                    }
                                }
                            }
                        } else if !window_ready
                            && start_instant.elapsed() >= Duration::from_secs(18)
                            && !active_pids.is_empty()
                        {
                            // Fallback if anti-cheat / fullscreen exclusive hid HWND from EnumWindows
                            set_primestation_topmost(&app_clone, false, true);
                            window_ready = true;
                            if let Ok(mut lock) = running_clone.lock() {
                                if let Some(ref mut r) = *lock {
                                    r.phase = "running".to_string();
                                }
                            }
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
                    #[cfg(not(target_os = "windows"))]
                    {
                        let _ = (&overlay_open, &extra_pids_clone, &active_hwnd_clone);
                        if !window_ready && start_instant.elapsed() >= Duration::from_secs(3) {
                            window_ready = true;
                            if let Ok(mut lock) = running_clone.lock() {
                                if let Some(ref mut r) = *lock {
                                    r.phase = "running".to_string();
                                }
                            }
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
                    if !fast_hwnd_alive && primary_exited && active_pids.is_empty() {
                        let grace_secs = if window_ready { 3 } else { 25 };
                        let waited_enough = grace_after_primary_exit
                            .map(|t| t.elapsed() >= Duration::from_secs(grace_secs))
                            .unwrap_or(true);
                        if waited_enough {
                            break;
                        }
                    } else if primary_exited && (!active_pids.is_empty() || fast_hwnd_alive) {
                        grace_after_primary_exit = Some(Instant::now());
                    }

                    thread::sleep(Duration::from_millis(if window_ready { 1000 } else { 220 }));
                }

                if cancelled_clone.load(Ordering::SeqCst)
                    || gen_clone.load(Ordering::SeqCst) != my_gen
                {
                    return;
                }

                let elapsed_mins = (start_instant.elapsed().as_secs() / 60).max(1);
                crate::logger::info(
                    "launcher",
                    &format!(
                        "Game '{}' exited after {} min — restoring PrimeStation",
                        game_id, elapsed_mins
                    ),
                );
                if let Ok(mut lock) = running_clone.lock() {
                    *lock = None;
                }
                if let Ok(mut dlock) = dir_clone.lock() {
                    *dlock = None;
                }
                if let Ok(mut rlock) = roots_clone.lock() {
                    rlock.clear();
                }
                if let Ok(mut elock) = extra_pids_clone.lock() {
                    elock.clear();
                }
                active_hwnd_clone.store(0, Ordering::SeqCst);
                overlay_clone.store(false, Ordering::SeqCst);

                on_exit_update(game_id.clone(), elapsed_mins);
                let _ = app_clone.emit("game-exited", game_id);

                // Restore PrimeStation seamlessly to console fullscreen & Always-on-Top foreground
                // UNLESS the user explicitly minimized PrimeStation to taskbar themselves!
                if !user_min_clone.load(Ordering::SeqCst) {
                    if let Some(win) = app_clone.get_webview_window("main") {
                        let is_fs = win.is_fullscreen().unwrap_or(false);
                        if is_fs {
                            enforce_console_fullscreen_foreground(&app_clone);
                        } else {
                            let _ = win.unminimize();
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    crate::hide_and_park_cursor_if_controller_mode(&app_clone);
                    let app_late = app_clone.clone();
                    thread::spawn(move || {
                        thread::sleep(Duration::from_millis(300));
                        crate::hide_and_park_cursor_if_controller_mode(&app_late);
                    });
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
        let roots_clone = Arc::clone(&launcher.active_root_dirs);
        let extra_pids_clone = Arc::clone(&launcher.tracked_extra_pids);
        let active_hwnd_clone = Arc::clone(&launcher.active_game_hwnd);
        let overlay_clone = Arc::clone(&launcher.overlay_active);
        let user_min_clone = Arc::clone(&launcher.user_minimized);
        let cancelled_clone = Arc::clone(&launcher.cancelled);
        let gen_clone = Arc::clone(&launcher.generation);

        thread::spawn(move || {
            let mut sys = System::new();
            let mut ready_cb = Some(on_game_ready);
            let mut window_ready = false;
            let mut saw_game_process = false;
            let mut empty_after_seen: Option<Instant> = None;
            #[allow(unused_mut)]
            let mut local_extra_pids: HashSet<u32> = HashSet::new();
            #[cfg(target_os = "windows")]
            let mut last_focused_hwnd: usize = 0;
            #[cfg(target_os = "windows")]
            let mut last_focused_pid: u32 = 0;
            #[cfg(target_os = "windows")]
            let mut last_full_scan = Instant::now() - Duration::from_secs(60);
            #[cfg(target_os = "windows")]
            let mut last_enforce_at = Instant::now() - Duration::from_secs(60);

            loop {
                if cancelled_clone.load(Ordering::SeqCst)
                    || gen_clone.load(Ordering::SeqCst) != my_gen
                {
                    return;
                }

                let overlay_open = overlay_clone.load(Ordering::SeqCst);

                #[cfg(target_os = "windows")]
                {
                    if !overlay_open {
                        if let Some(ph) = get_main_hwnd(&app_clone) {
                            if win32_focus::is_window_topmost(ph) {
                                set_primestation_topmost(&app_clone, false, window_ready);
                            }
                        }
                    }
                }

                #[cfg(target_os = "windows")]
                let fast_hwnd_alive = window_ready
                    && last_focused_hwnd != 0
                    && win32_focus::is_window_alive_and_visible(last_focused_hwnd)
                    && (last_focused_pid == 0 || win32_focus::is_pid_alive(last_focused_pid));
                #[cfg(not(target_os = "windows"))]
                let fast_hwnd_alive = false;

                #[cfg(target_os = "windows")]
                let need_full_scan = !fast_hwnd_alive
                    || (start_instant.elapsed() <= Duration::from_secs(60)
                        && last_full_scan.elapsed() >= Duration::from_secs(3));
                #[cfg(not(target_os = "windows"))]
                let need_full_scan = true;

                let mut active_pids: HashSet<u32> = HashSet::new();
                if need_full_scan {
                    #[cfg(target_os = "windows")]
                    {
                        last_full_scan = Instant::now();
                    }
                    active_pids = collect_game_pids(
                        &mut sys,
                        None,
                        &local_extra_pids,
                        &root_dirs_lower,
                        &preexisting_pids,
                    );
                } else {
                    #[cfg(target_os = "windows")]
                    if last_focused_pid != 0 {
                        active_pids.insert(last_focused_pid);
                    }
                }

                if !active_pids.is_empty() || fast_hwnd_alive {
                    saw_game_process = true;
                    empty_after_seen = None;
                }

                #[cfg(target_os = "windows")]
                {
                    let mut found = if need_full_scan {
                        win32_focus::find_visible_window_for_pids(&active_pids, 240, 160)
                    } else if fast_hwnd_alive {
                        Some((last_focused_hwnd, last_focused_pid))
                    } else {
                        None
                    };
                    if found.is_none()
                        && !window_ready
                        && start_instant.elapsed() >= Duration::from_secs(2)
                    {
                        if let Some((new_hwnd, new_pid)) =
                            find_newly_spawned_game_window(&sys, &preexisting_pids)
                        {
                            local_extra_pids.insert(new_pid);
                            active_pids.insert(new_pid);
                            saw_game_process = true;
                            empty_after_seen = None;
                            if let Ok(mut elock) = extra_pids_clone.lock() {
                                elock.insert(new_pid);
                            }
                            crate::logger::info(
                                "launcher",
                                &format!(
                                    "Adopted URI-launched game window HWND=0x{:x} PID={}",
                                    new_hwnd, new_pid
                                ),
                            );
                            found = Some((new_hwnd, new_pid));
                        }
                    }

                    if let Some((game_hwnd, win_pid)) = found {
                        if last_focused_hwnd != 0 && last_focused_hwnd != game_hwnd {
                            win32_focus::release_game_topmost(last_focused_hwnd);
                        }
                        last_focused_hwnd = game_hwnd;
                        last_focused_pid = win_pid;
                        active_hwnd_clone.store(game_hwnd, Ordering::SeqCst);

                        let needs_enforce = !window_ready
                            || (!overlay_open
                                && !crate::dualsense::is_desktop_mouse_active()
                                && last_enforce_at.elapsed() >= Duration::from_millis(750)
                                && (!win32_focus::is_window_topmost(game_hwnd as isize)
                                    || !win32_focus::is_window_foreground(game_hwnd)));

                        if needs_enforce {
                            dispatch_game_handoff_on_ui_thread(&app_clone, game_hwnd, win_pid);
                            last_enforce_at = Instant::now();
                        }

                        if !window_ready {
                            window_ready = true;
                            if let Ok(mut lock) = running_clone.lock() {
                                if let Some(ref mut r) = *lock {
                                    r.pid = Some(win_pid);
                                    r.phase = "running".to_string();
                                }
                            }
                            if let Some(cb) = ready_cb.take() {
                                cb();
                            }
                            if let Ok(lock) = running_clone.lock() {
                                if let Some(ref updated) = *lock {
                                    let _ = app_clone.emit("game-window-ready", updated.clone());
                                }
                            }
                        }
                    } else if !window_ready && start_instant.elapsed() >= Duration::from_secs(15) {
                        set_primestation_topmost(&app_clone, false, true);
                        window_ready = true;
                        if let Ok(mut lock) = running_clone.lock() {
                            if let Some(ref mut r) = *lock {
                                r.phase = "running".to_string();
                            }
                        }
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
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = (&overlay_open, &extra_pids_clone, &active_hwnd_clone);
                    if !window_ready && start_instant.elapsed() >= Duration::from_secs(5) {
                        window_ready = true;
                        if let Ok(mut lock) = running_clone.lock() {
                            if let Some(ref mut r) = *lock {
                                r.phase = "running".to_string();
                            }
                        }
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

                if !fast_hwnd_alive && saw_game_process && active_pids.is_empty() {
                    let since = empty_after_seen.get_or_insert_with(Instant::now);
                    if since.elapsed() >= Duration::from_secs(4) {
                        break;
                    }
                }
                if !saw_game_process && start_instant.elapsed() >= Duration::from_secs(45) {
                    break;
                }

                thread::sleep(Duration::from_millis(if window_ready { 1000 } else { 250 }));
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
            if let Ok(mut rlock) = roots_clone.lock() {
                rlock.clear();
            }
            if let Ok(mut elock) = extra_pids_clone.lock() {
                elock.clear();
            }
            active_hwnd_clone.store(0, Ordering::SeqCst);
            overlay_clone.store(false, Ordering::SeqCst);
            on_exit_update(game_id.clone(), elapsed_mins);
            let _ = app_clone.emit("game-exited", game_id);

            if !user_min_clone.load(Ordering::SeqCst) {
                if let Some(win) = app_clone.get_webview_window("main") {
                    let is_fs = win.is_fullscreen().unwrap_or(false);
                    if is_fs {
                        enforce_console_fullscreen_foreground(&app_clone);
                    } else {
                        let _ = win.unminimize();
                        let _ = win.show();
                        let _ = win.set_focus();
                    }
                }
                crate::hide_and_park_cursor_if_controller_mode(&app_clone);
                let app_late = app_clone.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(300));
                    crate::hide_and_park_cursor_if_controller_mode(&app_late);
                });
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
    launcher.set_overlay_active(false);
    launcher.set_active_game_hwnd(0);
    launcher.set_user_minimized(false);

    let pid_opt = launcher
        .running
        .lock()
        .ok()
        .and_then(|r| r.as_ref().and_then(|info| info.pid));
    let root_dirs = launcher
        .active_root_dirs
        .lock()
        .ok()
        .map(|d| d.clone())
        .unwrap_or_default();
    let extra_pids = launcher
        .tracked_extra_pids
        .lock()
        .ok()
        .map(|s| s.clone())
        .unwrap_or_default();

    let mut pids_to_kill: HashSet<u32> = HashSet::new();
    if let Some(pid) = pid_opt {
        pids_to_kill.insert(pid);
    }
    pids_to_kill.extend(&extra_pids);
    if !root_dirs.is_empty() || pid_opt.is_some() || !extra_pids.is_empty() {
        let mut sys = System::new();
        let found = collect_game_pids(
            &mut sys,
            pid_opt,
            &extra_pids,
            &root_dirs,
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
    if let Ok(mut rlock) = launcher.active_root_dirs.lock() {
        rlock.clear();
    }
    if let Ok(mut elock) = launcher.tracked_extra_pids.lock() {
        elock.clear();
    }

    if let Some(win) = app.get_webview_window("main") {
        let is_fs = win.is_fullscreen().unwrap_or(false);
        if is_fs {
            enforce_console_fullscreen_foreground(app);
        } else {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
    crate::hide_and_park_cursor_if_controller_mode(app);
    let app_late = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        crate::hide_and_park_cursor_if_controller_mode(&app_late);
    });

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
        // Only spawn an elevated PowerShell wrapper if PrimeStation itself isn't already Admin!
        // When PrimeStation is already running as Administrator (default manifest), direct `Command::new`
        // inherits full Administrator rights immediately AND returns the real game PID with zero delay!
        if run_as_admin && !crate::system::is_process_elevated() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_game_root_dirs_across_nested_ue5_and_bin_layouts() {
        let ue5 = infer_game_root_dirs(
            None,
            Some(r"D:\Games\Pragmata\Engine\Binaries\Win64\Pragmata-Win64-Shipping.exe"),
        );
        assert!(ue5.iter().any(|d| d == r"d:\games\pragmata\engine\binaries\win64"));
        assert!(ue5.iter().any(|d| d == r"d:\games\pragmata"));
        assert!(!ue5.iter().any(|d| d == r"d:\games"));

        let dl = infer_game_root_dirs(
            None,
            Some(r"E:\Games\Dying Light The Beast\ph_ft\work\bin\x64\DyingLightGame.exe"),
        );
        assert!(dl.iter().any(|d| d == r"e:\games\dying light the beast"));
        assert!(!dl.iter().any(|d| d == r"e:\games"));

        let flat = infer_game_root_dirs(None, Some(r"C:\Games\OldGame.exe"));
        assert!(flat.iter().any(|d| d == r"c:\games"));
    }

    #[test]
    fn filters_system_and_store_processes_from_new_window_fallback() {
        assert!(is_ignored_system_or_store_process("explorer.exe"));
        assert!(is_ignored_system_or_store_process("steam.exe"));
        assert!(is_ignored_system_or_store_process("steamwebhelper.exe"));
        assert!(is_ignored_system_or_store_process("msedgewebview2.exe"));
        assert!(is_ignored_system_or_store_process("primestation.exe"));
        assert!(!is_ignored_system_or_store_process("pragmata-win64-shipping.exe"));
        assert!(!is_ignored_system_or_store_process("dyinglightgame.exe"));
    }
}
