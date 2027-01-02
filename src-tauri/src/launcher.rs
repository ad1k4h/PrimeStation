#[cfg(target_os = "windows")]
use crate::models::GameErrorDialogPayload;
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

/// User-configurable window & Always-on-Top runtime policy (live-updated from Settings!).
static ALWAYS_ON_TOP_ENABLED: AtomicBool = AtomicBool::new(true);
static FORCE_GAME_ON_TOP_ENABLED: AtomicBool = AtomicBool::new(true);
static CONSOLE_GUARD_ENABLED: AtomicBool = AtomicBool::new(true);
/// Max seconds to wait for a launched game's window/process before timing out (default: 120s; 0 = unlimited).
static LAUNCH_WAIT_TIMEOUT_SECS: AtomicU64 = AtomicU64::new(120);

pub fn set_window_policy(always_on_top: bool, force_game_on_top: bool, console_guard: bool) {
    ALWAYS_ON_TOP_ENABLED.store(always_on_top, Ordering::SeqCst);
    FORCE_GAME_ON_TOP_ENABLED.store(force_game_on_top, Ordering::SeqCst);
    CONSOLE_GUARD_ENABLED.store(console_guard, Ordering::SeqCst);
}

pub fn set_launch_wait_timeout(secs: u64) {
    LAUNCH_WAIT_TIMEOUT_SECS.store(secs, Ordering::SeqCst);
}

pub fn get_launch_wait_timeout_secs() -> u64 {
    LAUNCH_WAIT_TIMEOUT_SECS.load(Ordering::SeqCst)
}

pub fn is_always_on_top_enabled() -> bool {
    ALWAYS_ON_TOP_ENABLED.load(Ordering::SeqCst)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn is_force_game_on_top_enabled() -> bool {
    FORCE_GAME_ON_TOP_ENABLED.load(Ordering::SeqCst)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn is_console_guard_enabled() -> bool {
    CONSOLE_GUARD_ENABLED.load(Ordering::SeqCst)
}

/// Immediately drops `WS_EX_TOPMOST` from any currently running game window if the user disables
/// `forceGameOnTop` live in Settings!
pub fn release_active_game_topmost(launcher: &LauncherState) {
    #[cfg(target_os = "windows")]
    {
        let hwnd = launcher.get_active_game_hwnd();
        if hwnd != 0 {
            win32_focus::release_game_topmost(hwnd);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = launcher;
    }
}

pub struct LauncherState {
    pub running: Arc<Mutex<Option<RunningGameInfo>>>,
    pub active_install_dir: Arc<Mutex<Option<String>>>,
    pub active_root_dirs: Arc<Mutex<Vec<String>>>,
    pub active_exe_stem: Arc<Mutex<String>>,
    pub active_game_title: Arc<Mutex<String>>,
    pub active_exe_path: Arc<Mutex<Option<String>>>,
    pub tracked_extra_pids: Arc<Mutex<HashSet<u32>>>,
    pub intercepted_error_hwnds: Arc<Mutex<HashSet<usize>>>,
    pub active_job_handle: Arc<AtomicUsize>,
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
            active_exe_stem: Arc::new(Mutex::new(String::new())),
            active_game_title: Arc::new(Mutex::new(String::new())),
            active_exe_path: Arc::new(Mutex::new(None)),
            tracked_extra_pids: Arc::new(Mutex::new(HashSet::new())),
            intercepted_error_hwnds: Arc::new(Mutex::new(HashSet::new())),
            active_job_handle: Arc::new(AtomicUsize::new(0)),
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
    const HWND_TOP: HWND = 0 as HWND;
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
        fn GetWindow(hWnd: HWND, uCmd: u32) -> HWND;
        fn MonitorFromWindow(hWnd: HWND, dwFlags: u32) -> *mut c_void;
        fn GetMonitorInfoW(hMonitor: *mut c_void, lpmi: *mut MONITORINFO) -> BOOL;
        fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
        fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
        fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut u32) -> u32;
        fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32;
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
            // Never mistake a Windows #32770 crash / missing-DLL error dialog for the real game window!
            let mut cls_buf = [0u16; 64];
            let cls_len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
            if cls_len > 0 {
                let cls_str = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
                if cls_str == "#32770" || cls_str == "NUIDialog" {
                    return 1;
                }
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

    /// Brings a running game window into active foreground, optionally forcing Always-on-Top
    /// (`HWND_TOPMOST`) when `force_topmost == true`, or normal non-topmost foreground (`HWND_TOP`)
    /// when `force_topmost == false`!
    pub fn force_window_topmost_and_foreground_mode(
        target_hwnd: usize,
        force_topmost: bool,
    ) -> bool {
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

            let z_band = if force_topmost { HWND_TOPMOST } else { HWND_TOP };
            let _ = SetWindowPos(
                hwnd,
                z_band,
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

    pub fn force_window_topmost_and_foreground(target_hwnd: usize) -> bool {
        force_window_topmost_and_foreground_mode(target_hwnd, true)
    }

    pub fn release_game_topmost(game_hwnd: usize) {
        if game_hwnd == 0 {
            return;
        }
        set_window_topmost_sync(game_hwnd as isize, false, false);
    }

    /// Returns true if an executable name belongs to a third-party game storefront, pre-launcher,
    /// overlay helper, or bridge launcher (GOG Galaxy, Steam, Epic, REDlauncher, EA, Ubisoft,
    /// Rockstar, Battle.net, Riot, Larian, 2K, Paradox, Xbox).
    pub fn is_storefront_launcher_exe(name_lower: &str) -> bool {
        matches!(
            name_lower,
            "galaxyclient.exe"
                | "galaxyclient helper.exe"
                | "steam.exe"
                | "steamwebhelper.exe"
                | "steamservice.exe"
                | "epicgameslauncher.exe"
                | "epicwebhelper.exe"
                | "redlauncher.exe"
                | "redprelauncher.exe"
                | "eadesktop.exe"
                | "ealauncher.exe"
                | "eabackgroundservice.exe"
                | "link2ea.exe"
                | "upc.exe"
                | "ubisoftconnect.exe"
                | "uplaywebcore.exe"
                | "launcher.exe"
                | "launcherpatcher.exe"
                | "socialclubhelper.exe"
                | "rockstarservice.exe"
                | "battle.net.exe"
                | "battlenet.exe"
                | "riotclientux.exe"
                | "riotclientservices.exe"
                | "larilauncher.exe"
                | "dowser.exe"
                | "2klauncher.exe"
                | "xboxpcapp.exe"
                | "gamingservicesui.exe"
                | "bethesdanetlauncher.exe"
        ) || name_lower.contains("galaxyclient")
            || name_lower.contains("redlauncher")
            || name_lower.contains("redprelauncher")
            || name_lower.contains("epicgameslauncher")
            || name_lower.contains("epicwebhelper")
            || name_lower.contains("ubisoftconnect")
            || name_lower.contains("uplay")
            || name_lower.contains("eadesktop")
            || name_lower.contains("ealauncher")
            || name_lower.contains("rockstar")
            || name_lower.contains("socialclub")
            || name_lower.contains("battle.net")
            || name_lower.contains("riotclient")
            || name_lower.contains("larilauncher")
            || name_lower.contains("2klauncher")
            || name_lower.contains("paradox")
    }

    /// Returns true if the current Windows foreground window belongs to the game/launcher itself,
    /// an owned popup/sub-dialog of `game_hwnd`, ANY subprocess in `active_pids`, an external
    /// storefront launcher/helper, or a UAC/installer/browser login helper window.
    /// Prevents PrimeStation from EVER fighting focus while the user interacts with a launcher,
    /// login prompt, cloud-sync popup, update dialog, or child subprocess!
    pub fn is_foreground_related_or_launcher(
        sys: &sysinfo::System,
        active_pids: &HashSet<u32>,
        game_hwnd: usize,
    ) -> bool {
        const GW_OWNER: u32 = 4;
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return false;
            }
            let fg_raw = fg as usize;
            if game_hwnd != 0 && fg_raw == game_hwnd {
                return true;
            }
            if game_hwnd != 0 {
                let owner = GetWindow(fg, GW_OWNER) as usize;
                if owner == game_hwnd {
                    return true;
                }
            }
            let mut fg_pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut fg_pid);
            if fg_pid == 0 || fg_pid == std::process::id() {
                return false;
            }
            if active_pids.contains(&fg_pid) {
                return true;
            }
            if let Some(p) = sys.process(sysinfo::Pid::from_u32(fg_pid)) {
                let n = p.name().to_string_lossy().to_lowercase();
                if is_storefront_launcher_exe(&n)
                    || matches!(
                        n.as_str(),
                        "consent.exe"
                            | "msiexec.exe"
                            | "msedge.exe"
                            | "chrome.exe"
                            | "firefox.exe"
                            | "brave.exe"
                            | "opera.exe"
                            | "easyanticheat_eos.exe"
                            | "easyanticheat.exe"
                            | "beservice.exe"
                            | "setup.exe"
                            | "vc_redist.x64.exe"
                            | "dxsetup.exe"
                    )
                    || n.contains("webhelper")
                    || n.contains("anticheat")
                    || n.contains("updater")
                    || n.contains("bootstrapper")
                    || n.contains("prelauncher")
                {
                    return true;
                }
                // Also allow direct children of any active storefront launcher PID
                if let Some(ppid) = p.parent() {
                    if active_pids.contains(&ppid.as_u32()) {
                        return true;
                    }
                    if let Some(parent_p) = sys.process(ppid) {
                        let pn = parent_p.name().to_string_lossy().to_lowercase();
                        if is_storefront_launcher_exe(&pn) {
                            return true;
                        }
                    }
                }
            }
            false
        }
    }

    struct MinimizeStoreCtx {
        target_pids: HashSet<u32>,
        self_pid: u32,
        minimized_count: u32,
    }

    extern "system" fn minimize_store_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam as *mut MinimizeStoreCtx);
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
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
            if (rect.right - rect.left) < 200 || (rect.bottom - rect.top) < 120 {
                return 1;
            }
            set_window_topmost_sync(hwnd as isize, false, true);
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
            if IsIconic(hwnd) == 0 {
                let _ = ShowWindow(hwnd, SW_FORCEMINIMIZE);
            }
            ctx.minimized_count += 1;
            1
        }
    }

    /// Minimizes all visible storefront / launcher bridge windows (GOG Galaxy, Steam, Epic,
    /// REDlauncher, EA, Ubisoft, Rockstar, Battle.net) to the taskbar once the real game window
    /// launches — leaving ONLY PrimeStation behind and the real game cleanly on top!
    pub fn minimize_storefront_launchers(sys: &sysinfo::System, active_game_pid: u32) -> u32 {
        let self_pid = std::process::id();
        let mut store_pids = HashSet::new();
        for (pid, proc_info) in sys.processes() {
            let raw = pid.as_u32();
            if raw == self_pid || raw == active_game_pid {
                continue;
            }
            let name_l = proc_info.name().to_string_lossy().to_lowercase();
            if is_storefront_launcher_exe(&name_l) {
                store_pids.insert(raw);
            }
        }
        if store_pids.is_empty() {
            return 0;
        }
        let mut ctx = MinimizeStoreCtx {
            target_pids: store_pids,
            self_pid,
            minimized_count: 0,
        };
        unsafe {
            EnumWindows(minimize_store_cb, (&mut ctx as *mut MinimizeStoreCtx) as LPARAM);
        }
        ctx.minimized_count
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

    pub fn bring_game_above_primestation(
        game_hwnd: usize,
        prime_hwnd_opt: Option<isize>,
        force_topmost: bool,
    ) -> bool {
        if let Some(prime_raw) = prime_hwnd_opt {
            if prime_raw != 0 {
                set_window_topmost_sync(prime_raw, false, true);
            }
        }
        let ok = force_window_topmost_and_foreground_mode(game_hwnd, force_topmost);
        if let Some(prime_raw) = prime_hwnd_opt {
            if prime_raw != 0 {
                // Ensure PrimeStation stayed strictly non-topmost & directly behind the game at HWND_BOTTOM
                set_window_topmost_sync(prime_raw, false, true);
            }
        }
        ok
    }

    /// Lifts PrimeStation Overlay / UI cleanly ABOVE a running game:
    /// 1. Strips `WS_EX_TOPMOST` from the running game so the game cannot cover the Overlay.
    /// 2. Brings PrimeStation cleanly to foreground (using `HWND_TOPMOST` when `topmost == true`).
    pub fn lift_primestation_overlay_above_game(
        prime_hwnd_raw: isize,
        game_hwnd: usize,
        is_fullscreen: bool,
        topmost: bool,
    ) {
        if game_hwnd != 0 {
            release_game_topmost(game_hwnd);
        }
        // CRITICAL for launcher-chained games (GOG Galaxy -> Cyberpunk 2077, REDlauncher, Rockstar, EA):
        // Also strip WS_EX_TOPMOST from whatever window is CURRENTLY in the foreground!
        unsafe {
            let fg = GetForegroundWindow() as usize;
            if fg != 0 && fg != prime_hwnd_raw as usize && fg != game_hwnd {
                release_game_topmost(fg);
            }
        }
        if prime_hwnd_raw == 0 {
            return;
        }
        // Always lift overlay topmost cleanly above the paused game!
        let lift_top = topmost || true;
        if is_fullscreen {
            enforce_fullscreen_above_taskbar_and_start_menu_mode(prime_hwnd_raw, lift_top);
        } else {
            let _ = force_window_topmost_and_foreground_mode(prime_hwnd_raw as usize, lift_top);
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

    /// Enforces edge-to-edge console fullscreen & foreground focus (with `HWND_TOPMOST` when
    /// `topmost == true`, or normal `HWND_NOTOPMOST` fullscreen when the user disabled Always-on-Top).
    pub fn enforce_fullscreen_above_taskbar_and_start_menu_mode(
        prime_hwnd_raw: isize,
        topmost: bool,
    ) {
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

            let z_band = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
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
                    z_band,
                    mi.rc_monitor.left,
                    mi.rc_monitor.top,
                    w,
                    h,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
            } else {
                let _ = SetWindowPos(
                    hwnd,
                    z_band,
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

    pub fn enforce_fullscreen_above_taskbar_and_start_menu(prime_hwnd_raw: isize) {
        enforce_fullscreen_above_taskbar_and_start_menu_mode(prime_hwnd_raw, true);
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

/// Windows Job Object + Win32 Error Dialog Interception & Embedding Engine.
///
/// 1. Assigns every launched game process to a Windows Job Object with `KILL_ON_JOB_CLOSE` so
///    closing a game atomically kills the game AND every child/grandchild/crash-reporter subprocess!
/// 2. Intercepts ugly Windows `#32770` / `csrss.exe` System Error / missing-DLL / Crash dialogs,
///    hides them off-screen immediately, reads their title/body/buttons, and forwards user button
///    clicks (e.g. `OK`) or clean dismissal straight back to the hidden Win32 dialog!
#[cfg(target_os = "windows")]
pub mod win32_dialogs {
    use crate::models::GameErrorButton;
    use std::collections::HashSet;
    use std::ffi::c_void;

    type HWND = *mut c_void;
    type HANDLE = *mut c_void;
    type BOOL = i32;
    type LPARAM = isize;
    type UINT = u32;

    const SW_HIDE: i32 = 0;
    const HWND_BOTTOM: HWND = 1 as HWND;
    const SWP_NOSIZE: UINT = 0x0001;
    const SWP_NOACTIVATE: UINT = 0x0010;
    const WM_CLOSE: UINT = 0x0010;
    const WM_COMMAND: UINT = 0x0111;
    const BM_CLICK: UINT = 0x00F5;
    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    const PROCESS_SET_QUOTA: u32 = 0x0100;
    const PROCESS_TERMINATE: u32 = 0x0001;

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
    struct JOBOBJECT_BASIC_LIMIT_INFORMATION {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IO_COUNTERS {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        basic_limit_information: JOBOBJECT_BASIC_LIMIT_INFORMATION,
        io_info: IO_COUNTERS,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const _: () = assert!(std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() == 144);

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(lpJobAttributes: *mut c_void, lpName: *const u16) -> HANDLE;
        fn SetInformationJobObject(
            hJob: HANDLE,
            JobObjectInformationClass: u32,
            lpJobObjectInformation: *const c_void,
            cbJobObjectInformationLength: u32,
        ) -> BOOL;
        fn AssignProcessToJobObject(hJob: HANDLE, hProcess: HANDLE) -> BOOL;
        fn TerminateJobObject(hJob: HANDLE, uExitCode: UINT) -> BOOL;
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: BOOL, dwProcessId: u32) -> HANDLE;
        fn CloseHandle(hObject: HANDLE) -> BOOL;
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL, lParam: LPARAM) -> BOOL;
        fn EnumChildWindows(
            hWndParent: HWND,
            lpEnumFunc: extern "system" fn(HWND, LPARAM) -> BOOL,
            lParam: LPARAM,
        ) -> BOOL;
        fn IsWindow(hWnd: HWND) -> BOOL;
        fn IsWindowVisible(hWnd: HWND) -> BOOL;
        fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
        fn GetWindowThreadProcessId(hWnd: HWND, lpdwProcessId: *mut u32) -> u32;
        fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32;
        fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
        fn GetDlgCtrlID(hWnd: HWND) -> i32;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
        fn SetWindowPos(
            hWnd: HWND,
            hWndInsertAfter: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            uFlags: UINT,
        ) -> BOOL;
        fn PostMessageW(hWnd: HWND, msg: UINT, wParam: usize, lParam: LPARAM) -> BOOL;
    }

    pub fn create_and_assign_game_job(pid: u32) -> usize {
        if pid == 0 {
            return 0;
        }
        unsafe {
            let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job.is_null() {
                return 0;
            }
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION) as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            let hproc = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
            if !hproc.is_null() {
                let assigned = AssignProcessToJobObject(job, hproc);
                let _ = CloseHandle(hproc);
                if assigned != 0 {
                    return job as usize;
                }
            }
            let _ = CloseHandle(job);
            0
        }
    }

    pub fn terminate_and_close_job(job_raw: usize) {
        if job_raw == 0 {
            return;
        }
        unsafe {
            let job = job_raw as HANDLE;
            let _ = TerminateJobObject(job, 1);
            let _ = CloseHandle(job);
        }
    }

    #[derive(Debug, Clone)]
    pub struct CapturedErrorDialog {
        pub hwnd: usize,
        pub owner_pid: u32,
        pub title: String,
        pub message: String,
        pub buttons: Vec<GameErrorButton>,
    }

    unsafe fn read_window_text(hwnd: HWND) -> String {
        let mut buf = [0u16; 2048];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize]).trim().to_string()
    }

    unsafe fn read_window_class(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize]).trim().to_string()
    }

    fn clean_accelerator(label: &str) -> String {
        label.replace('&', "").trim().to_string()
    }

    fn is_error_title(t: &str) -> bool {
        let l = t.to_lowercase();
        l.contains("system error")
            || l.contains("application error")
            || l.contains("bad image")
            || l.contains("rendszerhiba")
            || l.contains("alkalmazáshiba")
            || l.contains("fatal")
            || l.contains("crash")
            || l.contains("error")
            || l.contains("hiba")
            || l.contains("exception")
            || l.contains("runtime library")
            || l.contains("directx")
            || l.contains("unreal engine")
            || l.contains("entry point not found")
            || l.contains("belépési pont")
    }

    fn looks_like_error_body(msg: &str) -> bool {
        let l = msg.to_lowercase();
        l.contains(".dll")
            || l.contains("not found")
            || l.contains("was not found")
            || l.contains("nem található")
            || l.contains("0xc000")
            || l.contains("0x887a")
            || l.contains("reinstalling")
            || l.contains("újratelepít")
            || l.contains("unable to start")
            || l.contains("cannot proceed")
            || l.contains("nem folytatható")
            || l.contains("fatal")
            || l.contains("exception")
            || l.contains("directx")
            || l.contains("vulkan")
            || l.contains("crash")
            || l.contains("failed to initialize")
            || l.contains("runtime")
            || l.contains("memory")
    }

    struct ChildCollectCtx {
        texts: Vec<String>,
        buttons: Vec<GameErrorButton>,
    }

    extern "system" fn collect_child_cb(child: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam as *mut ChildCollectCtx);
            let cls = read_window_class(child);
            let txt = read_window_text(child);
            if txt.is_empty() {
                return 1;
            }
            if cls.eq_ignore_ascii_case("Button") {
                let clean = clean_accelerator(&txt);
                if !clean.is_empty() && clean.len() <= 36 {
                    let ctrl_id = GetDlgCtrlID(child);
                    if !ctx.buttons.iter().any(|b| b.ctrl_id == ctrl_id && b.label == clean) {
                        ctx.buttons.push(GameErrorButton {
                            ctrl_id,
                            label: clean,
                        });
                    }
                }
            } else if cls.eq_ignore_ascii_case("Static")
                || cls.eq_ignore_ascii_case("Edit")
                || cls.to_lowercase().contains("richedit")
                || cls.eq_ignore_ascii_case("SysLink")
            {
                if !ctx.texts.iter().any(|t| t == &txt) {
                    ctx.texts.push(txt);
                }
            }
            1
        }
    }

    struct ScanCtx {
        active_pids: HashSet<u32>,
        exe_stem_lower: String,
        game_title_lower: String,
        already_captured: HashSet<usize>,
        self_pid: u32,
        found: Vec<CapturedErrorDialog>,
    }

    extern "system" fn scan_dialogs_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam as *mut ScanCtx);
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let hwnd_u = hwnd as usize;
            if ctx.already_captured.contains(&hwnd_u) {
                return 1;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == ctx.self_pid {
                return 1;
            }
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            // Skip invisible micro-windows AND full-screen real game windows!
            if w < 140 || h < 70 || (w > 1100 && h > 800) {
                return 1;
            }

            let cls = read_window_class(hwnd);
            let title = read_window_text(hwnd);
            let title_l = title.to_lowercase();

            let is_dialog_cls = cls == "#32770"
                || cls == "NUIDialog"
                || cls.to_lowercase().contains("dialog")
                || cls.to_lowercase().contains("crash");
            let pid_matches = ctx.active_pids.contains(&pid);
            let title_matches = (!ctx.exe_stem_lower.is_empty()
                && title_l.contains(&ctx.exe_stem_lower))
                || (ctx.game_title_lower.len() >= 4 && title_l.contains(&ctx.game_title_lower));
            let err_title = is_error_title(&title);

            // Must be linked to the launched game (either by PID tree or by `<exe> - System Error` title!)
            let candidate = (is_dialog_cls && (pid_matches || title_matches))
                || ((pid_matches || title_matches) && err_title && w <= 1050 && h <= 780);
            if !candidate {
                return 1;
            }

            let mut child_ctx = ChildCollectCtx {
                texts: Vec::new(),
                buttons: Vec::new(),
            };
            EnumChildWindows(
                hwnd,
                collect_child_cb,
                (&mut child_ctx as *mut ChildCollectCtx) as LPARAM,
            );
            let message = child_ctx.texts.join("\n");

            if !err_title && !looks_like_error_body(&message) {
                return 1;
            }

            // Immediately hide & move off-screen so the ugly white Windows popup vanishes from the 4K TV!
            let _ = ShowWindow(hwnd, SW_HIDE);
            let _ = SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                -32000,
                -32000,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );

            let buttons = if child_ctx.buttons.is_empty() {
                vec![GameErrorButton {
                    ctrl_id: 1,
                    label: "OK".to_string(),
                }]
            } else {
                child_ctx.buttons
            };

            ctx.found.push(CapturedErrorDialog {
                hwnd: hwnd_u,
                owner_pid: pid,
                title: if title.is_empty() {
                    "System Error".to_string()
                } else {
                    title
                },
                message: if message.is_empty() {
                    "The application reported a system error.".to_string()
                } else {
                    message
                },
                buttons,
            });
            1
        }
    }

    pub fn scan_and_intercept_error_dialogs(
        active_pids: &HashSet<u32>,
        exe_stem_lower: &str,
        game_title_lower: &str,
        already_captured: &HashSet<usize>,
    ) -> Vec<CapturedErrorDialog> {
        let mut ctx = ScanCtx {
            active_pids: active_pids.clone(),
            exe_stem_lower: exe_stem_lower.to_string(),
            game_title_lower: game_title_lower.to_string(),
            already_captured: already_captured.clone(),
            self_pid: std::process::id(),
            found: Vec::new(),
        };
        unsafe {
            EnumWindows(scan_dialogs_cb, (&mut ctx as *mut ScanCtx) as LPARAM);
        }
        ctx.found
    }

    struct ClickBtnCtx {
        target_id: i32,
        clicked: bool,
    }

    extern "system" fn click_child_btn_cb(child: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam as *mut ClickBtnCtx);
            let cls = read_window_class(child);
            if cls.eq_ignore_ascii_case("Button") {
                let cid = GetDlgCtrlID(child);
                if cid == ctx.target_id || (ctx.target_id <= 0 && (cid == 1 || cid == 2)) {
                    let _ = PostMessageW(child, BM_CLICK, 0, 0);
                    ctx.clicked = true;
                    return 0;
                }
            }
            1
        }
    }

    /// Clicks the requested native Win32 dialog button (or cleanly closes the hidden dialog).
    pub fn respond_to_dialog(hwnd_raw: usize, ctrl_id: i32) {
        if hwnd_raw == 0 {
            return;
        }
        unsafe {
            let hwnd = hwnd_raw as HWND;
            if IsWindow(hwnd) == 0 {
                return;
            }
            let mut cctx = ClickBtnCtx {
                target_id: ctrl_id,
                clicked: false,
            };
            EnumChildWindows(
                hwnd,
                click_child_btn_cb,
                (&mut cctx as *mut ClickBtnCtx) as LPARAM,
            );
            if ctrl_id > 0 {
                let _ = PostMessageW(hwnd, WM_COMMAND, (ctrl_id as usize) & 0xFFFF, 0);
            }
            if !cctx.clicked || ctrl_id <= 0 {
                let _ = PostMessageW(hwnd, WM_COMMAND, 1, 0); // IDOK
                let _ = PostMessageW(hwnd, WM_COMMAND, 2, 0); // IDCANCEL
                let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }

    /// Dismisses ALL previously intercepted error dialogs AND sweeps any still-visible matching
    /// `#32770` / `csrss.exe` System Error dialogs so ZERO error boxes linger after closing a game!
    pub fn dismiss_all_game_error_dialogs(
        captured_hwnds: &[usize],
        active_pids: &HashSet<u32>,
        exe_stem_lower: &str,
        game_title_lower: &str,
    ) {
        for &h in captured_hwnds {
            respond_to_dialog(h, 2); // IDCANCEL / close
            respond_to_dialog(h, 1); // IDOK
            unsafe {
                if h != 0 && IsWindow(h as HWND) != 0 {
                    let _ = PostMessageW(h as HWND, WM_CLOSE, 0, 0);
                }
            }
        }
        let extra = scan_and_intercept_error_dialogs(
            active_pids,
            exe_stem_lower,
            game_title_lower,
            &HashSet::new(),
        );
        for dlg in extra {
            respond_to_dialog(dlg.hwnd, 2);
            respond_to_dialog(dlg.hwnd, 1);
            unsafe {
                let _ = PostMessageW(dlg.hwnd as HWND, WM_CLOSE, 0, 0);
            }
        }
    }
}

/// Forwards a user's button click (e.g. `OK`) from PrimeStation's embedded Game Error Modal
/// directly to the hidden native Windows dialog and removes it from tracking.
pub fn respond_to_game_error_dialog(
    app: &AppHandle,
    launcher: &LauncherState,
    hwnd: usize,
    ctrl_id: i32,
    keep_modal: bool,
) {
    #[cfg(target_os = "windows")]
    win32_dialogs::respond_to_dialog(hwnd, ctrl_id);
    #[cfg(not(target_os = "windows"))]
    let _ = (hwnd, ctrl_id);

    if let Ok(mut set) = launcher.intercepted_error_hwnds.lock() {
        set.remove(&hwnd);
    }
    if !keep_modal {
        let _ = app.emit("game-error-dismissed", hwnd);
    }
}

/// Called on PrimeStation app exit / OS CloseRequested so no hidden Windows error dialogs
/// remain stranded off-screen!
pub fn cleanup_on_app_exit(launcher: &LauncherState) {
    let captured_hwnds: Vec<usize> = launcher
        .intercepted_error_hwnds
        .lock()
        .ok()
        .map(|mut s| s.drain().collect())
        .unwrap_or_default();
    let exe_stem_l = launcher
        .active_exe_stem
        .lock()
        .ok()
        .map(|s| s.clone())
        .unwrap_or_default();
    let game_title_l = launcher
        .active_game_title
        .lock()
        .ok()
        .map(|s| s.clone())
        .unwrap_or_default();
    #[cfg(target_os = "windows")]
    {
        if !captured_hwnds.is_empty() || !exe_stem_l.is_empty() {
            win32_dialogs::dismiss_all_game_error_dialogs(
                &captured_hwnds,
                &HashSet::new(),
                &exe_stem_l,
                &game_title_l,
            );
        }
        let job = launcher.active_job_handle.swap(0, Ordering::SeqCst);
        if job != 0 {
            win32_dialogs::terminate_and_close_job(job);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (captured_hwnds, exe_stem_l, game_title_l);
}

#[cfg(target_os = "windows")]
fn poll_and_emit_error_dialogs(
    app: &AppHandle,
    active_pids: &HashSet<u32>,
    exe_stem_lower: &str,
    game_title_lower: &str,
    game_id: &str,
    game_title: &str,
    exe_path: Option<&str>,
    install_dir: Option<&str>,
    intercepted_arc: &Arc<Mutex<HashSet<usize>>>,
) -> bool {
    let already = intercepted_arc
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let dialogs = win32_dialogs::scan_and_intercept_error_dialogs(
        active_pids,
        exe_stem_lower,
        game_title_lower,
        &already,
    );
    if dialogs.is_empty() {
        return false;
    }

    let library_games = app
        .try_state::<crate::AppState>()
        .and_then(|st| st.games.lock().ok().map(|g| g.clone()))
        .unwrap_or_default();

    for dlg in dialogs {
        if let Ok(mut set) = intercepted_arc.lock() {
            set.insert(dlg.hwnd);
        }
        crate::logger::warn(
            "launcher",
            &format!(
                "Intercepted & embedded Windows error dialog for '{}': [{}] {}",
                game_title, dlg.title, dlg.message
            ),
        );
        let diagnosis = crate::repair::diagnose_game_error(
            &dlg.title,
            &dlg.message,
            exe_path,
            install_dir,
            &library_games,
        );
        let payload = GameErrorDialogPayload {
            id: format!("err-{}-{}", dlg.hwnd, Utc::now().timestamp_millis()),
            hwnd: dlg.hwnd,
            owner_pid: dlg.owner_pid,
            game_id: game_id.to_string(),
            game_title: game_title.to_string(),
            exe_path: exe_path.map(|s| s.to_string()),
            install_dir: install_dir.map(|s| s.to_string()),
            dialog_title: dlg.title,
            message: dlg.message,
            buttons: dlg.buttons,
            diagnosis,
            captured_at: Utc::now().to_rfc3339(),
        };

        // Lift PrimeStation cleanly to foreground so the user immediately sees & controls the embedded error modal!
        if let Some(st) = app.try_state::<crate::AppState>() {
            st.launcher.set_overlay_active(true);
            bring_primestation_over_game_overlay(app, &st.launcher);
            st.dualsense
                .send(crate::dualsense::DualSenseCommand::SetGameLocked(false));
        }
        let _ = app.emit("game-error-dialog", payload);
    }
    true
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
    let effective_on_top = on_top && is_always_on_top_enabled();
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(effective_on_top);
        #[cfg(target_os = "windows")]
        {
            if let Ok(hwnd) = win.hwnd() {
                let raw = hwnd.0 as isize;
                let _ = app.run_on_main_thread(move || {
                    win32_focus::set_window_topmost_sync(raw, effective_on_top, send_to_bottom_if_off);
                });
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = send_to_bottom_if_off;
    }
}

/// Enforces true console fullscreen (respecting the user's Always-on-Top setting in Settings!).
pub fn enforce_console_fullscreen_foreground(app: &AppHandle) {
    let want_topmost = is_always_on_top_enabled();
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_fullscreen(true);
        let _ = win.set_always_on_top(want_topmost);
        let _ = win.set_focus();
        #[cfg(target_os = "windows")]
        {
            if let Ok(hwnd) = win.hwnd() {
                let raw = hwnd.0 as isize;
                let _ = app.run_on_main_thread(move || {
                    win32_focus::enforce_fullscreen_above_taskbar_and_start_menu_mode(
                        raw,
                        want_topmost,
                    );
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

/// Encodes a captured top-down BGRA screen buffer into a compact blurred-ready JPEG data URL
/// (max 960px wide). Returns `None` if the frame is completely black (e.g., DRM/protected exclusive
/// fullscreen), letting the frontend fall back gracefully to the game's blurred Hero artwork!
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn encode_bgra_backdrop_to_jpeg_data_url(bgra: &[u8], src_w: u32, src_h: u32) -> Option<String> {
    if src_w < 64 || src_h < 64 || bgra.len() < (src_w as usize) * (src_h as usize) * 4 {
        return None;
    }
    let out_w = src_w.min(960);
    let out_h = (((src_h as f64) * (out_w as f64) / (src_w as f64)).round() as u32).max(1);
    let mut rgb = Vec::with_capacity((out_w as usize) * (out_h as usize) * 3);
    let mut luma_sum: u64 = 0;

    for oy in 0..out_h {
        let sy = ((oy as u64) * (src_h as u64) / (out_h as u64)) as usize;
        let row_off = sy * (src_w as usize) * 4;
        for ox in 0..out_w {
            let sx = ((ox as u64) * (src_w as u64) / (out_w as u64)) as usize;
            let idx = row_off + sx * 4;
            let b = bgra[idx];
            let g = bgra[idx + 1];
            let r = bgra[idx + 2];
            luma_sum += ((r as u64) * 77 + (g as u64) * 150 + (b as u64) * 29) >> 8;
            rgb.push(r);
            rgb.push(g);
            rgb.push(b);
        }
    }

    let avg_luma = luma_sum / ((out_w as u64) * (out_h as u64)).max(1);
    if avg_luma < 4 {
        return None;
    }

    let mut jpeg = Vec::with_capacity(48 * 1024);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 78);
    enc.encode(&rgb, out_w, out_h, image::ExtendedColorType::Rgb8)
        .ok()?;
    let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &jpeg);
    Some(format!("data:image/jpeg;base64,{}", b64))
}

/// Captures a fast (<10ms) live screenshot of the currently visible foreground game frame right
/// BEFORE lifting PrimeStation's In-Game Overlay on top — enabling a true frosted blurred view of
/// the paused game behind the Control Center on BOTH Borderless and Fullscreen games!
#[cfg(target_os = "windows")]
pub fn capture_foreground_game_backdrop_data_url() -> Option<String> {
    use std::ffi::c_void;

    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const SRCCOPY: u32 = 0x00CC_0020;
    const DIB_RGB_COLORS: u32 = 0;
    const BI_RGB: u32 = 0;

    #[repr(C)]
    struct BITMAPINFOHEADER {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(nIndex: i32) -> i32;
        fn GetDC(hWnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hWnd: *mut c_void, hDC: *mut c_void) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(hdc: *mut c_void, cx: i32, cy: i32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        fn BitBlt(
            hdc: *mut c_void,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            hdcSrc: *mut c_void,
            x1: i32,
            y1: i32,
            rop: u32,
        ) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            cLines: u32,
            lpvBits: *mut c_void,
            lpbmi: *mut c_void,
            usage: u32,
        ) -> i32;
        fn DeleteObject(ho: *mut c_void) -> i32;
        fn DeleteDC(hdc: *mut c_void) -> i32;
    }

    unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        if w < 64 || h < 64 || w > 7680 || h > 4320 {
            return None;
        }
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            return None;
        }
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        if bmp.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            return None;
        }
        let old_obj = SelectObject(mem_dc, bmp);
        let blt_ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, 0, 0, SRCCOPY) != 0;

        let mut bgra = if blt_ok {
            vec![0u8; (w as usize) * (h as usize) * 4]
        } else {
            Vec::new()
        };

        let mut ok = false;
        if blt_ok {
            let mut bmi = BITMAPINFOHEADER {
                bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: w,
                bi_height: -h, // top-down DIB
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            };
            ok = GetDIBits(
                mem_dc,
                bmp,
                0,
                h as u32,
                bgra.as_mut_ptr() as *mut c_void,
                &mut bmi as *mut BITMAPINFOHEADER as *mut c_void,
                DIB_RGB_COLORS,
            ) != 0;
        }

        SelectObject(mem_dc, old_obj);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);

        if !ok {
            return None;
        }
        encode_bgra_backdrop_to_jpeg_data_url(&bgra, w as u32, h as u32)
    }
}

#[cfg(not(target_os = "windows"))]
pub fn capture_foreground_game_backdrop_data_url() -> Option<String> {
    None
}

/// Lifts PrimeStation Overlay / UI cleanly ABOVE a running game (dropping the game's Always-on-Top
/// first, then bringing PrimeStation to `HWND_TOPMOST` foreground so the overlay & UI stay crisp
/// on top of the game and no stray popup can appear in front!).
pub fn is_primestation_foreground() -> bool {
    #[cfg(target_os = "windows")]
    {
        win32_focus::is_foreground_own_process()
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

pub fn bring_primestation_over_game_overlay(app: &AppHandle, launcher: &LauncherState) {
    launcher.set_user_minimized(false);
    launcher.set_external_handoff(false);
    let want_topmost = is_always_on_top_enabled();
    if let Some(win) = app.get_webview_window("main") {
        let is_fs = win.is_fullscreen().unwrap_or(false);
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_always_on_top(want_topmost);
        #[cfg(target_os = "windows")]
        {
            let game_hwnd = launcher.get_active_game_hwnd();
            if let Ok(hwnd) = win.hwnd() {
                let raw = hwnd.0 as isize;
                let _ = app.run_on_main_thread(move || {
                    win32_focus::lift_primestation_overlay_above_game(
                        raw,
                        game_hwnd,
                        is_fs,
                        want_topmost,
                    );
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
                    if !is_always_on_top_enabled() || !is_console_guard_enabled() {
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
fn dispatch_game_handoff_on_ui_thread_with_mode(
    app: &AppHandle,
    game_hwnd: usize,
    game_pid: u32,
    force_topmost: bool,
) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_always_on_top(false);
    }
    let prime_hwnd = get_main_hwnd(app);
    let _ = app.run_on_main_thread(move || {
        let fg_ok =
            win32_focus::bring_game_above_primestation(game_hwnd, prime_hwnd, force_topmost);
        let game_top = win32_focus::is_window_topmost(game_hwnd as isize);
        let still_topmost = prime_hwnd
            .map(win32_focus::is_window_topmost)
            .unwrap_or(false);
        crate::logger::info(
            "launcher",
            &format!(
                "Win32 game handoff HWND=0x{:x} PID={} force_topmost={} fg_ok={} game_topmost={} prime_topmost={}",
                game_hwnd, game_pid, force_topmost, fg_ok, game_top, still_topmost
            ),
        );
    });
}

#[cfg(target_os = "windows")]
fn dispatch_game_handoff_on_ui_thread(app: &AppHandle, game_hwnd: usize, game_pid: u32) {
    dispatch_game_handoff_on_ui_thread_with_mode(
        app,
        game_hwnd,
        game_pid,
        is_force_game_on_top_enabled(),
    );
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
    if let Ok(mut ilock) = launcher.intercepted_error_hwnds.lock() {
        ilock.clear();
    }
    #[cfg(target_os = "windows")]
    {
        let prev_job = launcher.active_job_handle.swap(0, Ordering::SeqCst);
        if prev_job != 0 {
            win32_dialogs::terminate_and_close_job(prev_job);
        }
    }

    let exe_stem_lower = game
        .executable_path
        .as_deref()
        .and_then(|p| Path::new(p).file_stem())
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let game_title_lower = game.title.trim().to_lowercase();
    if let Ok(mut slock) = launcher.active_exe_stem.lock() {
        *slock = exe_stem_lower.clone();
    }
    if let Ok(mut tlock) = launcher.active_game_title.lock() {
        *tlock = game_title_lower.clone();
    }
    if let Ok(mut plock) = launcher.active_exe_path.lock() {
        *plock = game.executable_path.clone();
    }
    let _ = app.emit("game-error-cleared", ());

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
            // CRITICAL: Always match Windows Explorer's native working directory (`exe_path.parent()`).
            // Engines with deep binary layouts (e.g. `Dying Light The Beast\ph_ft\work\bin\x64\*.exe`,
            // `Binaries\Win64\*.exe`, `bin\x64\*.exe`) load relative DLLs & data from the `.exe`'s own
            // directory and crash/exit immediately if launched with `install_dir` as CWD!
            let work_dir = exe_path
                .parent()
                .filter(|p| p.exists())
                .or_else(|| game.install_dir.as_deref().map(Path::new).filter(|p| p.exists()));

            crate::logger::info(
                "launcher",
                &format!(
                    "Launching '{}' exe='{}' cwd='{}'",
                    game.title,
                    exe_path.display(),
                    work_dir.map(|d| d.display().to_string()).unwrap_or_default()
                ),
            );

            let child = spawn_executable(exe_path, work_dir, &game.launch_args, game.run_as_admin)?;
            let pid = child.id();

            // Assign game process to a Windows Job Object with KILL_ON_JOB_CLOSE so closing the game
            // atomically kills the game AND every child/grandchild/crash-reporter subprocess!
            #[cfg(target_os = "windows")]
            {
                let job = win32_dialogs::create_and_assign_game_job(pid);
                launcher.active_job_handle.store(job, Ordering::SeqCst);
            }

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
            let game_title_clone = game.title.clone();
            let exe_path_clone = game.executable_path.clone();
            let install_dir_clone = install_dir_str.clone();
            let exe_stem_clone = exe_stem_lower.clone();
            let game_title_lower_clone = game_title_lower.clone();
            let running_clone = Arc::clone(&launcher.running);
            let dir_clone = Arc::clone(&launcher.active_install_dir);
            let roots_clone = Arc::clone(&launcher.active_root_dirs);
            let extra_pids_clone = Arc::clone(&launcher.tracked_extra_pids);
            let intercepted_clone = Arc::clone(&launcher.intercepted_error_hwnds);
            let job_clone = Arc::clone(&launcher.active_job_handle);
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
                let mut closing_announced = false;
                let mut window_lost_since: Option<Instant> = None;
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

                    let wait_timeout_secs = get_launch_wait_timeout_secs();
                    #[cfg(target_os = "windows")]
                    let full_scan_window_secs = if wait_timeout_secs == 0 {
                        180
                    } else {
                        wait_timeout_secs.max(60)
                    };

                    // If the active HWND belongs to an intermediate launcher bridge (GOG Galaxy, REDlauncher,
                    // Rockstar, EA, Ubisoft, Steam, Epic, etc.), keep scanning so when the user finishes
                    // interacting with the launcher & its subprocesses we adopt the REAL game window seamlessly!
                    #[cfg(target_os = "windows")]
                    let is_launcher_bridge_pid = {
                        if last_focused_pid != 0 {
                            sys.process(sysinfo::Pid::from_u32(last_focused_pid))
                                .map(|p| {
                                    win32_focus::is_storefront_launcher_exe(
                                        &p.name().to_string_lossy().to_lowercase(),
                                    )
                                })
                                .unwrap_or(false)
                        } else {
                            false
                        }
                    };

                    #[cfg(target_os = "windows")]
                    let need_full_scan = !fast_hwnd_alive
                        || (is_launcher_bridge_pid
                            && last_full_scan.elapsed() >= Duration::from_millis(1400))
                        || (start_instant.elapsed() <= Duration::from_secs(full_scan_window_secs)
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

                    // Intercept & embed any Windows System Error / missing-DLL / Crash dialogs BEFORE window detection!
                    #[cfg(target_os = "windows")]
                    {
                        let _ = poll_and_emit_error_dialogs(
                            &app_clone,
                            &active_pids,
                            &exe_stem_clone,
                            &game_title_lower_clone,
                            &game_id,
                            &game_title_clone,
                            exe_path_clone.as_deref(),
                            install_dir_clone.as_deref(),
                            &intercepted_clone,
                        );
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        let _ = (
                            &game_title_clone,
                            &exe_path_clone,
                            &install_dir_clone,
                            &exe_stem_clone,
                            &game_title_lower_clone,
                            &intercepted_clone,
                        );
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
                            window_lost_since = None;
                            closing_announced = false;
                            let prev_hwnd = last_focused_hwnd;
                            if last_focused_hwnd != 0 && last_focused_hwnd != game_hwnd {
                                win32_focus::release_game_topmost(last_focused_hwnd);
                            }
                            last_focused_hwnd = game_hwnd;
                            last_focused_pid = win_pid;
                            active_hwnd_clone.store(game_hwnd, Ordering::SeqCst);

                            // Minimize storefront / launcher bridge windows (GOG Galaxy, Steam, Epic, REDlauncher, etc.)
                            // the moment a real game window takes over!
                            let win_is_storefront = sys
                                .process(sysinfo::Pid::from_u32(win_pid))
                                .map(|p| {
                                    win32_focus::is_storefront_launcher_exe(
                                        &p.name().to_string_lossy().to_lowercase(),
                                    )
                                })
                                .unwrap_or(false);
                            if !win_is_storefront && (!window_ready || prev_hwnd != game_hwnd) {
                                let minimized =
                                    win32_focus::minimize_storefront_launchers(&sys, win_pid);
                                if minimized > 0 {
                                    crate::logger::info(
                                        "launcher",
                                        &format!(
                                            "Minimized {} storefront window(s) beneath game PID={}",
                                            minimized, win_pid
                                        ),
                                    );
                                }
                            }

                            let enforce_game_top = is_force_game_on_top_enabled();
                            if win_is_storefront {
                                // External launcher / pre-launcher bridge: NEVER pin TOPMOST or hijack focus
                                // away from its login/update/settings/browser subprocess windows!
                                // Park PrimeStation strictly behind and keep the cursor visible so interaction is effortless.
                                win32_focus::release_game_topmost(game_hwnd);
                                if !window_ready || prev_hwnd != game_hwnd {
                                    dispatch_game_handoff_on_ui_thread_with_mode(
                                        &app_clone,
                                        game_hwnd,
                                        win_pid,
                                        false,
                                    );
                                    crate::set_main_cursor_visible(&app_clone, true);
                                    last_enforce_at = Instant::now();
                                }
                            } else {
                                let fg_is_related = win32_focus::is_foreground_related_or_launcher(
                                    &sys,
                                    &active_pids,
                                    game_hwnd,
                                );
                                let needs_enforce = !window_ready
                                    || prev_hwnd != game_hwnd
                                    || (enforce_game_top
                                        && !overlay_open
                                        && !fg_is_related
                                        && !crate::dualsense::is_desktop_mouse_active()
                                        && last_enforce_at.elapsed() >= Duration::from_millis(900)
                                        && (!win32_focus::is_window_topmost(game_hwnd as isize)
                                            || !win32_focus::is_window_foreground(game_hwnd)));

                                if needs_enforce {
                                    dispatch_game_handoff_on_ui_thread(&app_clone, game_hwnd, win_pid);
                                    last_enforce_at = Instant::now();
                                }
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
                            && wait_timeout_secs > 0
                            && start_instant.elapsed() >= Duration::from_secs(wait_timeout_secs)
                            && !active_pids.is_empty()
                            && intercepted_clone.lock().map(|s| s.is_empty()).unwrap_or(true)
                        {
                            // Fallback if anti-cheat / fullscreen exclusive hid HWND from EnumWindows
                            // after the full user-configured launch wait timeout!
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

                    // Instant "Closing Game..." preloader transition the moment a REAL game window closes!
                    // Never flash "Closing..." while handing off from an external launcher bridge to the real game!
                    #[cfg(target_os = "windows")]
                    let closing_blocked_by_launcher = is_launcher_bridge_pid;
                    #[cfg(not(target_os = "windows"))]
                    let closing_blocked_by_launcher = false;
                    if window_ready && !fast_hwnd_alive && !overlay_open && !closing_blocked_by_launcher {
                        let lost_at = window_lost_since.get_or_insert_with(Instant::now);
                        if !closing_announced && lost_at.elapsed() >= Duration::from_millis(600) {
                            closing_announced = true;
                            if let Ok(mut lock) = running_clone.lock() {
                                if let Some(ref mut r) = *lock {
                                    r.phase = "closing".to_string();
                                    let _ = app_clone.emit("game-closing", r.clone());
                                }
                            }
                            set_primestation_topmost(&app_clone, is_always_on_top_enabled(), false);
                        }
                    }

                    // Exit detection:
                    // While still waiting for the game window (`!window_ready`), respect the full
                    // user-configured launch wait timeout (default 120s, or 0 = unlimited!) so slow
                    // wrappers, anti-cheat bootstrappers, and launchers never get aborted early.
                    if !fast_hwnd_alive && primary_exited && active_pids.is_empty() {
                        if window_ready {
                            let waited_enough = grace_after_primary_exit
                                .map(|t| t.elapsed() >= Duration::from_millis(1400))
                                .unwrap_or(true);
                            if waited_enough {
                                break;
                            }
                        } else if wait_timeout_secs > 0
                            && start_instant.elapsed() >= Duration::from_secs(wait_timeout_secs)
                        {
                            break;
                        }
                    } else if primary_exited && (!active_pids.is_empty() || fast_hwnd_alive) {
                        grace_after_primary_exit = Some(Instant::now());
                    }

                    let sleep_ms = if closing_announced {
                        300
                    } else if window_ready {
                        1000
                    } else {
                        220
                    };
                    thread::sleep(Duration::from_millis(sleep_ms));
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
                #[cfg(target_os = "windows")]
                {
                    let j = job_clone.swap(0, Ordering::SeqCst);
                    if j != 0 {
                        win32_dialogs::terminate_and_close_job(j);
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = &job_clone;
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
        let game_title_clone = game.title.clone();
        let exe_path_clone = game.executable_path.clone();
        let install_dir_clone = install_dir_str.clone();
        let exe_stem_clone = exe_stem_lower.clone();
        let game_title_lower_clone = game_title_lower.clone();
        let running_clone = Arc::clone(&launcher.running);
        let dir_clone = Arc::clone(&launcher.active_install_dir);
        let roots_clone = Arc::clone(&launcher.active_root_dirs);
        let extra_pids_clone = Arc::clone(&launcher.tracked_extra_pids);
        let intercepted_clone = Arc::clone(&launcher.intercepted_error_hwnds);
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

                let wait_timeout_secs = get_launch_wait_timeout_secs();
                #[cfg(target_os = "windows")]
                let full_scan_window_secs = if wait_timeout_secs == 0 {
                    180
                } else {
                    wait_timeout_secs.max(60)
                };

                #[cfg(target_os = "windows")]
                let is_uri_launcher_bridge = if last_focused_pid != 0 {
                    sys.process(sysinfo::Pid::from_u32(last_focused_pid))
                        .map(|p| {
                            win32_focus::is_storefront_launcher_exe(
                                &p.name().to_string_lossy().to_lowercase(),
                            )
                        })
                        .unwrap_or(false)
                } else {
                    false
                };

                #[cfg(target_os = "windows")]
                let need_full_scan = !fast_hwnd_alive
                    || (is_uri_launcher_bridge
                        && last_full_scan.elapsed() >= Duration::from_millis(1200))
                    || (start_instant.elapsed() <= Duration::from_secs(full_scan_window_secs)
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
                    let _ = poll_and_emit_error_dialogs(
                        &app_clone,
                        &active_pids,
                        &exe_stem_clone,
                        &game_title_lower_clone,
                        &game_id,
                        &game_title_clone,
                        exe_path_clone.as_deref(),
                        install_dir_clone.as_deref(),
                        &intercepted_clone,
                    );
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = (
                        &game_title_clone,
                        &exe_path_clone,
                        &install_dir_clone,
                        &exe_stem_clone,
                        &game_title_lower_clone,
                        &intercepted_clone,
                    );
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
                        let prev_hwnd = last_focused_hwnd;
                        if last_focused_hwnd != 0 && last_focused_hwnd != game_hwnd {
                            win32_focus::release_game_topmost(last_focused_hwnd);
                        }
                        last_focused_hwnd = game_hwnd;
                        last_focused_pid = win_pid;
                        active_hwnd_clone.store(game_hwnd, Ordering::SeqCst);

                        let win_is_storefront = sys
                            .process(sysinfo::Pid::from_u32(win_pid))
                            .map(|p| {
                                win32_focus::is_storefront_launcher_exe(
                                    &p.name().to_string_lossy().to_lowercase(),
                                )
                            })
                            .unwrap_or(false);
                        if !win_is_storefront && (!window_ready || prev_hwnd != game_hwnd) {
                            let minimized =
                                win32_focus::minimize_storefront_launchers(&sys, win_pid);
                            if minimized > 0 {
                                crate::logger::info(
                                    "launcher",
                                    &format!(
                                        "Minimized {} storefront window(s) beneath URI game PID={}",
                                        minimized, win_pid
                                    ),
                                );
                            }
                        }

                        let enforce_game_top = is_force_game_on_top_enabled();
                        if win_is_storefront {
                            // External URI storefront launcher (Steam, Epic, GOG, Ubisoft, EA):
                            // Never force TOPMOST or steal focus from launcher popups/updates/subprocesses!
                            win32_focus::release_game_topmost(game_hwnd);
                            if !window_ready || prev_hwnd != game_hwnd {
                                dispatch_game_handoff_on_ui_thread_with_mode(
                                    &app_clone,
                                    game_hwnd,
                                    win_pid,
                                    false,
                                );
                                crate::set_main_cursor_visible(&app_clone, true);
                                last_enforce_at = Instant::now();
                            }
                        } else {
                            let fg_is_related = win32_focus::is_foreground_related_or_launcher(
                                &sys,
                                &active_pids,
                                game_hwnd,
                            );
                            let needs_enforce = !window_ready
                                || prev_hwnd != game_hwnd
                                || (enforce_game_top
                                    && !overlay_open
                                    && !fg_is_related
                                    && !crate::dualsense::is_desktop_mouse_active()
                                    && last_enforce_at.elapsed() >= Duration::from_millis(900)
                                    && (!win32_focus::is_window_topmost(game_hwnd as isize)
                                        || !win32_focus::is_window_foreground(game_hwnd)));

                            if needs_enforce {
                                dispatch_game_handoff_on_ui_thread(&app_clone, game_hwnd, win_pid);
                                last_enforce_at = Instant::now();
                            }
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
                        && saw_game_process
                        && wait_timeout_secs > 0
                        && start_instant.elapsed() >= Duration::from_secs(wait_timeout_secs)
                        && intercepted_clone.lock().map(|s| s.is_empty()).unwrap_or(true)
                    {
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
                if !saw_game_process
                    && wait_timeout_secs > 0
                    && start_instant.elapsed() >= Duration::from_secs(wait_timeout_secs)
                {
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
    let captured_hwnds: Vec<usize> = launcher
        .intercepted_error_hwnds
        .lock()
        .ok()
        .map(|mut s| s.drain().collect())
        .unwrap_or_default();
    let exe_stem_l = launcher
        .active_exe_stem
        .lock()
        .ok()
        .map(|s| s.clone())
        .unwrap_or_default();
    let game_title_l = launcher
        .active_game_title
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

        // Also catch out-of-tree Windows Error Reporting (`WerFault.exe`) or crash-handler
        // processes referencing any of our game's PIDs or executable stem!
        let snapshot_pids: Vec<String> = pids_to_kill.iter().map(|p| p.to_string()).collect();
        for (proc_pid, proc_info) in sys.processes() {
            let pname = proc_info.name().to_string_lossy().to_lowercase();
            if pname == "werfault.exe"
                || pname == "werfaultsecure.exe"
                || pname.contains("crashreport")
                || pname.contains("bugsplat")
            {
                let cmd_joined = proc_info
                    .cmd()
                    .iter()
                    .map(|c| c.to_string_lossy().to_lowercase())
                    .collect::<Vec<_>>()
                    .join(" ");
                let matches_pid = snapshot_pids.iter().any(|p| cmd_joined.contains(p));
                let matches_stem = !exe_stem_l.is_empty() && cmd_joined.contains(&exe_stem_l);
                if matches_pid || matches_stem {
                    pids_to_kill.insert(proc_pid.as_u32());
                }
            }
        }
    }

    // 1. Dismiss ALL intercepted & visible Windows error dialogs (including csrss.exe System Error boxes!)
    #[cfg(target_os = "windows")]
    win32_dialogs::dismiss_all_game_error_dialogs(
        &captured_hwnds,
        &pids_to_kill,
        &exe_stem_l,
        &game_title_l,
    );
    #[cfg(not(target_os = "windows"))]
    let _ = (&captured_hwnds, &exe_stem_l, &game_title_l);

    // 2. Atomically terminate the Windows Job Object (kills game + ALL child/grandchild/crash-reporter processes!)
    #[cfg(target_os = "windows")]
    {
        let job = launcher.active_job_handle.swap(0, Ordering::SeqCst);
        if job != 0 {
            win32_dialogs::terminate_and_close_job(job);
        }
    }

    // 3. Sweep full process trees + install-dir processes + WerFault crash handlers!
    for pid in &pids_to_kill {
        kill_pid_tree(*pid);
    }

    // 4. Late sweep (250ms) in case a dying child spawned a late CrashReporter / System Error popup!
    #[cfg(target_os = "windows")]
    {
        let late_pids = pids_to_kill.clone();
        let late_stem = exe_stem_l.clone();
        let late_title = game_title_l.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(250));
            win32_dialogs::dismiss_all_game_error_dialogs(&[], &late_pids, &late_stem, &late_title);
        });
    }

    let _ = app.emit("game-error-cleared", ());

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
    if let Ok(mut ilock) = launcher.intercepted_error_hwnds.lock() {
        ilock.clear();
    }
    if let Ok(mut slock) = launcher.active_exe_stem.lock() {
        slock.clear();
    }
    if let Ok(mut tlock) = launcher.active_game_title.lock() {
        tlock.clear();
    }
    if let Ok(mut plock) = launcher.active_exe_path.lock() {
        *plock = None;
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
