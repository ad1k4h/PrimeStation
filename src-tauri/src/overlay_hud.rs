//! Native Win32 Click-Through Always-On-Top Console Mouse Pointer Overlay.
//!
//! Renders a crisp 36x36 premultiplied-ARGB click-through pointer
//! (`WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED`)
//! tracking `GetCursorPos()` in realtime whenever PrimeStation Controller-Mouse Mode is active,
//! ensuring a visible pointer even on living-room PCs with NO physical mouse plugged in!
//!
//! All user notifications are rendered exclusively by PrimeStation's animated frosted-glass
//! slide-in Toast system (never legacy Win32 GDI boxes).

#[cfg(target_os = "windows")]
mod win32_hud {
    use once_cell::sync::OnceCell;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
    use std::thread;

    type HWND = isize;
    type HDC = isize;
    type HBITMAP = isize;
    type HGDIOBJ = isize;
    type HBRUSH = isize;
    type HINSTANCE = isize;
    type LRESULT = isize;
    type WPARAM = usize;
    type LPARAM = isize;
    type BOOL = i32;

    const WM_DESTROY: u32 = 0x0002;
    const WM_TIMER: u32 = 0x0113;
    const WM_APP_UPDATE_CURSOR: u32 = 0x8002;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

    const SW_HIDE: i32 = 0;
    const HWND_TOPMOST: HWND = -1;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;

    const ULW_ALPHA: u32 = 0x0000_0002;
    const AC_SRC_OVER: u8 = 0x00;
    const AC_SRC_ALPHA: u8 = 0x01;
    const DIB_RGB_COLORS: u32 = 0;
    const BI_RGB: u32 = 0;

    const CURSOR_SIZE: i32 = 36;
    const CURSOR_HOTSPOT_X: i32 = 3;
    const CURSOR_HOTSPOT_Y: i32 = 3;
    const TIMER_TRACK_CURSOR: usize = 2;

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct SIZE {
        cx: i32,
        cy: i32,
    }

    #[repr(C)]
    struct WNDCLASSEXW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINSTANCE,
        h_icon: isize,
        h_cursor: isize,
        h_br_background: HBRUSH,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: isize,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MSG {
        hwnd: HWND,
        message: u32,
        w_param: WPARAM,
        l_param: LPARAM,
        time: u32,
        pt: POINT,
    }

    #[repr(C)]
    struct BLENDFUNCTION {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }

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

    #[repr(C)]
    struct BITMAPINFO {
        bmi_header: BITMAPINFOHEADER,
        bmi_colors: [u32; 1],
    }

    const _: () = assert!(std::mem::size_of::<BITMAPINFOHEADER>() == 40);
    const _: () = assert!(std::mem::size_of::<BLENDFUNCTION>() == 4);

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
        fn CreateWindowExW(
            dwExStyle: u32,
            lpClassName: *const u16,
            lpWindowName: *const u16,
            dwStyle: u32,
            x: i32,
            y: i32,
            nWidth: i32,
            nHeight: i32,
            hWndParent: HWND,
            hMenu: isize,
            hInstance: HINSTANCE,
            lpParam: *mut c_void,
        ) -> HWND;
        fn DefWindowProcW(hWnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
        fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> BOOL;
        fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
        fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
        fn PostMessageW(hWnd: HWND, msg: u32, wParam: WPARAM, lParam: LPARAM) -> BOOL;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
        fn SetWindowPos(
            hWnd: HWND,
            hWndInsertAfter: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            uFlags: u32,
        ) -> BOOL;
        fn UpdateLayeredWindow(
            hWnd: HWND,
            hdcDst: HDC,
            pptDst: *const POINT,
            psize: *const SIZE,
            hdcSrc: HDC,
            pptSrc: *const POINT,
            crKey: u32,
            pblend: *const BLENDFUNCTION,
            dwFlags: u32,
        ) -> BOOL;
        fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: u32, lpTimerFunc: isize) -> usize;
        fn KillTimer(hWnd: HWND, uIDEvent: usize) -> BOOL;
        fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: HDC) -> HDC;
        fn DeleteDC(hdc: HDC) -> BOOL;
        fn CreateDIBSection(
            hdc: HDC,
            pbmi: *const BITMAPINFO,
            usage: u32,
            ppvBits: *mut *mut c_void,
            hSection: isize,
            offset: u32,
        ) -> HBITMAP;
        fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
        fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    }

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    static HUD_INIT: OnceCell<()> = OnceCell::new();
    static CURSOR_HWND: AtomicIsize = AtomicIsize::new(0);
    static CURSOR_VISIBLE: AtomicBool = AtomicBool::new(false);
    static LAST_CUR_X: AtomicI32 = AtomicI32::new(i32::MIN);
    static LAST_CUR_Y: AtomicI32 = AtomicI32::new(i32::MIN);

    fn ensure_hud_thread() {
        HUD_INIT.get_or_init(|| {
            let _ = thread::Builder::new()
                .name("primestation-cursor-overlay".into())
                .spawn(run_hud_thread);
        });
    }

    /// Paints a crisp 36x36 glowing white console mouse arrow with dark outline + subtle cyan halo
    /// into a premultiplied BGRA DIB section and commits it via `UpdateLayeredWindow`.
    unsafe fn upload_cursor_bitmap(hwnd: HWND) {
        let mem_dc = CreateCompatibleDC(0);
        if mem_dc == 0 {
            return;
        }
        let bmi = BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: CURSOR_SIZE,
                bi_height: -CURSOR_SIZE,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
        if hbmp == 0 || bits.is_null() {
            DeleteDC(mem_dc);
            return;
        }

        let pixels = std::slice::from_raw_parts_mut(
            bits as *mut u32,
            (CURSOR_SIZE * CURSOR_SIZE) as usize,
        );
        pixels.fill(0);

        let poly: [(f32, f32); 7] = [
            (3.0, 3.0),
            (3.0, 26.0),
            (9.5, 20.5),
            (14.0, 29.5),
            (17.5, 27.8),
            (13.0, 19.0),
            (21.5, 19.0),
        ];

        let point_in_poly = |px: f32, py: f32| -> bool {
            let mut inside = false;
            let n = poly.len();
            let mut j = n - 1;
            for i in 0..n {
                let (xi, yi) = poly[i];
                let (xj, yj) = poly[j];
                let intersect = ((yi > py) != (yj > py))
                    && (px < (xj - xi) * (py - yi) / ((yj - yi) + 1e-6) + xi);
                if intersect {
                    inside = !inside;
                }
                j = i;
            }
            inside
        };

        let dist_to_seg = |px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32| -> f32 {
            let dx = x2 - x1;
            let dy = y2 - y1;
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                (((px - x1) * dx + (py - y1) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = x1 + t * dx;
            let cy = y1 + t * dy;
            ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
        };

        let dist_to_edge = |px: f32, py: f32| -> f32 {
            let mut best = f32::MAX;
            for i in 0..poly.len() {
                let (x1, y1) = poly[i];
                let (x2, y2) = poly[(i + 1) % poly.len()];
                best = best.min(dist_to_seg(px, py, x1, y1, x2, y2));
            }
            best
        };

        let premul = |r: u8, g: u8, b: u8, a: u8| -> u32 {
            let af = a as u32;
            let pr = (r as u32 * af + 127) / 255;
            let pg = (g as u32 * af + 127) / 255;
            let pb = (b as u32 * af + 127) / 255;
            (af << 24) | (pr << 16) | (pg << 8) | pb
        };

        for y in 0..CURSOR_SIZE {
            for x in 0..CURSOR_SIZE {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let inside = point_in_poly(px, py);
                let d = dist_to_edge(px, py);

                let color = if inside {
                    if d < 1.35 {
                        premul(10, 16, 28, 255)
                    } else {
                        premul(255, 255, 255, 255)
                    }
                } else if d < 1.4 {
                    premul(10, 16, 28, 230)
                } else if d < 3.4 {
                    let alpha = ((1.0 - (d - 1.4) / 2.0).clamp(0.0, 1.0) * 165.0) as u8;
                    premul(0, 229, 255, alpha)
                } else {
                    0
                };
                pixels[(y * CURSOR_SIZE + x) as usize] = color;
            }
        }

        let old = SelectObject(mem_dc, hbmp);
        let mut pt_cur = POINT::default();
        GetCursorPos(&mut pt_cur);
        let pt_dst = POINT {
            x: pt_cur.x - CURSOR_HOTSPOT_X,
            y: pt_cur.y - CURSOR_HOTSPOT_Y,
        };
        let sz = SIZE {
            cx: CURSOR_SIZE,
            cy: CURSOR_SIZE,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            blend_op: AC_SRC_OVER,
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: AC_SRC_ALPHA,
        };
        UpdateLayeredWindow(hwnd, 0, &pt_dst, &sz, mem_dc, &pt_src, 0, &blend, ULW_ALPHA);
        SelectObject(mem_dc, old);
        DeleteObject(hbmp);
        DeleteDC(mem_dc);
    }

    unsafe extern "system" fn cursor_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_APP_UPDATE_CURSOR => {
                if CURSOR_VISIBLE.load(Ordering::SeqCst) {
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    let nx = pt.x - CURSOR_HOTSPOT_X;
                    let ny = pt.y - CURSOR_HOTSPOT_Y;
                    LAST_CUR_X.store(nx, Ordering::Relaxed);
                    LAST_CUR_Y.store(ny, Ordering::Relaxed);
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        nx,
                        ny,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    SetTimer(hwnd, TIMER_TRACK_CURSOR, 12, 0);
                } else {
                    KillTimer(hwnd, TIMER_TRACK_CURSOR);
                    ShowWindow(hwnd, SW_HIDE);
                }
                0
            }
            WM_TIMER if wparam == TIMER_TRACK_CURSOR => {
                if !CURSOR_VISIBLE.load(Ordering::SeqCst) {
                    KillTimer(hwnd, TIMER_TRACK_CURSOR);
                    ShowWindow(hwnd, SW_HIDE);
                    return 0;
                }
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt) != 0 {
                    let nx = pt.x - CURSOR_HOTSPOT_X;
                    let ny = pt.y - CURSOR_HOTSPOT_Y;
                    let prev_x = LAST_CUR_X.swap(nx, Ordering::Relaxed);
                    let prev_y = LAST_CUR_Y.swap(ny, Ordering::Relaxed);
                    if nx != prev_x || ny != prev_y {
                        SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            nx,
                            ny,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                }
                0
            }
            WM_DESTROY => 0,
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn run_hud_thread() {
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());

            let cur_cls = wide_z("PrimeStationCursorOverlay");
            let wc_cur = WNDCLASSEXW {
                cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfn_wnd_proc: cursor_wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: 0,
                h_cursor: 0,
                h_br_background: 0,
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: cur_cls.as_ptr(),
                h_icon_sm: 0,
            };
            RegisterClassExW(&wc_cur);

            let empty = wide_z("");
            let ex_common = WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TRANSPARENT
                | WS_EX_LAYERED;

            let cur_hwnd = CreateWindowExW(
                ex_common,
                cur_cls.as_ptr(),
                empty.as_ptr(),
                WS_POPUP,
                0,
                0,
                CURSOR_SIZE,
                CURSOR_SIZE,
                0,
                0,
                hinst,
                std::ptr::null_mut(),
            );
            if cur_hwnd != 0 {
                upload_cursor_bitmap(cur_hwnd);
                CURSOR_HWND.store(cur_hwnd, Ordering::SeqCst);
            }

            if cur_hwnd != 0 && CURSOR_VISIBLE.load(Ordering::SeqCst) {
                PostMessageW(cur_hwnd, WM_APP_UPDATE_CURSOR, 0, 0);
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub fn init() {
        ensure_hud_thread();
    }

    pub fn set_cursor_overlay(visible: bool) {
        ensure_hud_thread();
        CURSOR_VISIBLE.store(visible, Ordering::SeqCst);
        let hwnd = CURSOR_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_APP_UPDATE_CURSOR, 0, 0);
            }
        }
    }

    pub fn sync_cursor_now() {
        if !CURSOR_VISIBLE.load(Ordering::Relaxed) {
            return;
        }
        let hwnd = CURSOR_HWND.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt) != 0 {
                    let nx = pt.x - CURSOR_HOTSPOT_X;
                    let ny = pt.y - CURSOR_HOTSPOT_Y;
                    let prev_x = LAST_CUR_X.swap(nx, Ordering::Relaxed);
                    let prev_y = LAST_CUR_Y.swap(ny, Ordering::Relaxed);
                    if nx != prev_x || ny != prev_y {
                        SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            nx,
                            ny,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                }
            }
        }
    }

    // =========================================================================
    // NATIVE WIN32 TOPMOST IN-GAME TOAST OSD (Visible OVER fullscreen games!)
    // Non-activating click-through pill in the top-right corner for Screenshots,
    // Instant Replay saves, and Trophy unlocks during active gameplay.
    // =========================================================================
    const SM_CXSCREEN: i32 = 0;
    const WM_PAINT: u32 = 0x000F;
    const TRANSPARENT: i32 = 1;
    const DT_LEFT: u32 = 0x0000;
    const DT_SINGLELINE: u32 = 0x0020;
    const DT_END_ELLIPSIS: u32 = 0x8000;
    const LWA_ALPHA: u32 = 0x0000_0002;
    const FW_BOLD: i32 = 700;
    const FW_MEDIUM: i32 = 500;
    const DEFAULT_CHARSET: u32 = 1;
    const CLEARTYPE_QUALITY: u32 = 5;

    #[repr(C)]
    #[derive(Default)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct PAINTSTRUCT {
        hdc: HDC,
        f_erase: BOOL,
        rc_paint: RECT,
        f_restore: BOOL,
        f_inc_update: BOOL,
        rgb_reserved: [u8; 32],
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(nIndex: i32) -> i32;
        fn SetLayeredWindowAttributes(hwnd: HWND, crKey: u32, bAlpha: u8, dwFlags: u32) -> BOOL;
        fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
        fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> BOOL;
        fn FillRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
        fn DrawTextW(
            hdc: HDC,
            lpchText: *const u16,
            cchText: i32,
            lprc: *mut RECT,
            format: u32,
        ) -> i32;
        fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: BOOL) -> BOOL;
        fn DestroyWindow(hWnd: HWND) -> BOOL;
        fn PostQuitMessage(nExitCode: i32);
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateSolidBrush(color: u32) -> HBRUSH;
        fn SetBkMode(hdc: HDC, mode: i32) -> i32;
        fn SetTextColor(hdc: HDC, color: u32) -> u32;
        fn CreateFontW(
            cHeight: i32,
            cWidth: i32,
            cEscapement: i32,
            cOrientation: i32,
            cWeight: i32,
            bItalic: u32,
            bUnderline: u32,
            bStrikeOut: u32,
            iCharSet: u32,
            iOutPrecision: u32,
            iClipPrecision: u32,
            iQuality: u32,
            iPitchAndFamily: u32,
            pszFaceName: *const u16,
        ) -> HGDIOBJ;
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> HGDIOBJ;
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowRgn(hWnd: HWND, hRgn: HGDIOBJ, bRedraw: BOOL) -> i32;
    }

    static TOAST_LOCK: once_cell::sync::Lazy<std::sync::Mutex<(String, String, u32)>> =
        once_cell::sync::Lazy::new(|| std::sync::Mutex::new((String::new(), String::new(), 0x00F8BD38)));

    unsafe extern "system" fn toast_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                let (title, sub, accent_bgr) = TOAST_LOCK
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();

                let bg_brush = CreateSolidBrush(0x001E1008); // deep obsidian-navy BGR
                let full_rc = RECT { left: 0, top: 0, right: 420, bottom: 82 };
                FillRect(hdc, &full_rc, bg_brush);
                DeleteObject(bg_brush);

                let bar_brush = CreateSolidBrush(accent_bgr);
                let bar_rc = RECT { left: 0, top: 0, right: 6, bottom: 82 };
                FillRect(hdc, &bar_rc, bar_brush);
                DeleteObject(bar_brush);

                SetBkMode(hdc, TRANSPARENT);
                let face = wide_z("Segoe UI");
                let f_title = CreateFontW(
                    -20, 0, 0, 0, FW_BOLD, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0,
                    face.as_ptr(),
                );
                let f_sub = CreateFontW(
                    -15, 0, 0, 0, FW_MEDIUM, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0,
                    face.as_ptr(),
                );

                let old_f = SelectObject(hdc, f_title);
                SetTextColor(hdc, 0x00FFFFFF);
                let mut t_rc = RECT { left: 22, top: 16, right: 404, bottom: 44 };
                let tw = wide_z(&title);
                DrawTextW(hdc, tw.as_ptr(), -1, &mut t_rc, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);

                SelectObject(hdc, f_sub);
                SetTextColor(hdc, 0x00E0C8B0);
                let mut s_rc = RECT { left: 22, top: 46, right: 404, bottom: 72 };
                let sw = wide_z(&sub);
                DrawTextW(hdc, sw.as_ptr(), -1, &mut s_rc, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);

                SelectObject(hdc, old_f);
                DeleteObject(f_title);
                DeleteObject(f_sub);
                EndPaint(hwnd, &ps);
                0
            }
            WM_TIMER => {
                KillTimer(hwnd, 99);
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn show_in_game_toast(title: &str, subtitle: &str, accent_bgr: u32, duration_ms: u32) {
        let t = title.to_string();
        let s = subtitle.to_string();
        let dur = duration_ms.clamp(1500, 8000);
        let _ = thread::Builder::new()
            .name("primestation-ingame-toast".into())
            .spawn(move || unsafe {
                if let Ok(mut g) = TOAST_LOCK.lock() {
                    *g = (t, s, accent_bgr);
                }
                let hinst = GetModuleHandleW(std::ptr::null());
                let cls = wide_z("PrimeStationInGameToastOSD");
                let wc = WNDCLASSEXW {
                    cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfn_wnd_proc: toast_wnd_proc,
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance: hinst,
                    h_icon: 0,
                    h_cursor: 0,
                    h_br_background: 0,
                    lpsz_menu_name: std::ptr::null(),
                    lpsz_class_name: cls.as_ptr(),
                    h_icon_sm: 0,
                };
                let _ = RegisterClassExW(&wc);

                let screen_w = GetSystemMetrics(SM_CXSCREEN).max(800);
                let w = 420;
                let h = 82;
                let x = screen_w - w - 28;
                let y = 28;

                let hwnd = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
                    cls.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP,
                    x,
                    y,
                    w,
                    h,
                    0,
                    0,
                    hinst,
                    std::ptr::null_mut(),
                );
                if hwnd == 0 {
                    return;
                }
                let rgn = CreateRoundRectRgn(0, 0, w, h, 20, 20);
                if rgn != 0 {
                    SetWindowRgn(hwnd, rgn, 1);
                }
                SetLayeredWindowAttributes(hwnd, 0, 238, LWA_ALPHA);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                InvalidateRect(hwnd, std::ptr::null(), 1);
                SetTimer(hwnd, 99, dur, 0);

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
    }
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
mod win32_hud {
    pub fn init() {}
    pub fn set_cursor_overlay(_visible: bool) {}
    pub fn sync_cursor_now() {}
    pub fn show_in_game_toast(_title: &str, _subtitle: &str, _accent_bgr: u32, _duration_ms: u32) {}
}

pub fn init() {
    win32_hud::init();
}

pub fn set_cursor_overlay(visible: bool) {
    win32_hud::set_cursor_overlay(visible);
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn sync_cursor_now() {
    win32_hud::sync_cursor_now();
}

/// Shows a crisp topmost Win32 toast pill directly OVER fullscreen games without stealing focus.
pub fn show_in_game_toast(title: &str, subtitle: &str, accent_bgr: u32, duration_ms: u32) {
    win32_hud::show_in_game_toast(title, subtitle, accent_bgr, duration_ms);
}
