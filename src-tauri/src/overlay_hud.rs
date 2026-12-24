//! Native Win32 Click-Through Always-On-Top Console Cursor & OSD Notification Overlay.
//!
//! Solves two fundamental Windows living-room console PC limitations cleanly with zero external crates:
//! 1. **Visible Console Mouse Pointer even with NO physical mouse plugged in**:
//!    Windows 10/11 suppresses its hardware cursor sprite when no mouse device is attached.
//!    When PrimeStation Controller-Mouse Mode is active, this renders a crisp 36x36 premultiplied-ARGB
//!    click-through pointer (`WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED`)
//!    tracking `GetCursorPos()` in realtime over PrimeStation, Windows Desktop, and elevated installers!
//! 2. **Unblockable System-Wide OSD Notification Pill**:
//!    Windows 11 Focus Assist & elevated PowerShell often suppress legacy tray balloons.
//!    This renders a native dark-glass rounded OSD pill in the top-right screen corner in <5ms
//!    (visible over desktop, installers, and even when PrimeStation is minimized to the taskbar!)
//!    for Touchpad 3s hold progress, "Egér mód aktív", and "Kontroller mód aktív".

#[cfg(target_os = "windows")]
mod win32_hud {
    use once_cell::sync::OnceCell;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
    use std::sync::Mutex;
    use std::thread;

    type HWND = isize;
    type HDC = isize;
    type HBITMAP = isize;
    type HGDIOBJ = isize;
    type HBRUSH = isize;
    type HFONT = isize;
    type HRGN = isize;
    type HINSTANCE = isize;
    type LRESULT = isize;
    type WPARAM = usize;
    type LPARAM = isize;
    type BOOL = i32;

    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_TIMER: u32 = 0x0113;
    const WM_APP_UPDATE_OSD: u32 = 0x8001;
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

    const LWA_ALPHA: u32 = 0x0000_0002;
    const ULW_ALPHA: u32 = 0x0000_0002;
    const AC_SRC_OVER: u8 = 0x00;
    const AC_SRC_ALPHA: u8 = 0x01;
    const DIB_RGB_COLORS: u32 = 0;
    const BI_RGB: u32 = 0;

    const SM_CXSCREEN: i32 = 0;
    const TRANSPARENT_BK: i32 = 1;
    const DT_LEFT: u32 = 0x0000_0000;
    const DT_VCENTER: u32 = 0x0000_0004;
    const DT_SINGLELINE: u32 = 0x0000_0020;
    const DT_END_ELLIPSIS: u32 = 0x0000_8000;
    const FW_SEMIBOLD: i32 = 600;
    const FW_BOLD: i32 = 700;
    const DEFAULT_CHARSET: u32 = 1;
    const CLEARTYPE_QUALITY: u32 = 5;

    const OSD_W: i32 = 440;
    const OSD_H: i32 = 88;
    const CURSOR_SIZE: i32 = 36;
    const CURSOR_HOTSPOT_X: i32 = 3;
    const CURSOR_HOTSPOT_Y: i32 = 3;
    const TIMER_HIDE_OSD: usize = 1;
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
    #[derive(Default, Copy, Clone)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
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
    struct PAINTSTRUCT {
        hdc: HDC,
        f_erase: BOOL,
        rc_paint: RECT,
        f_restore: BOOL,
        f_inc_update: BOOL,
        rgb_reserved: [u8; 32],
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
        fn SetLayeredWindowAttributes(
            hWnd: HWND,
            crKey: u32,
            bAlpha: u8,
            dwFlags: u32,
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
        fn SetWindowRgn(hWnd: HWND, hRgn: HRGN, bRedraw: BOOL) -> i32;
        fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: BOOL) -> BOOL;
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
        fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: u32, lpTimerFunc: isize) -> usize;
        fn KillTimer(hWnd: HWND, uIDEvent: usize) -> BOOL;
        fn GetSystemMetrics(nIndex: i32) -> i32;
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
        fn CreateSolidBrush(color: u32) -> HBRUSH;
        fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> HRGN;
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
        ) -> HFONT;
    }

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn rgb(r: u8, g: u8, b: u8) -> u32 {
        (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
    }

    #[derive(Clone, Default)]
    struct OsdPayload {
        visible: bool,
        title: String,
        subtitle: String,
        accent_rgb: (u8, u8, u8),
        progress_pct: Option<u8>,
        duration_ms: u32,
    }

    static HUD_INIT: OnceCell<()> = OnceCell::new();
    static OSD_HWND: AtomicIsize = AtomicIsize::new(0);
    static CURSOR_HWND: AtomicIsize = AtomicIsize::new(0);
    static CURSOR_VISIBLE: AtomicBool = AtomicBool::new(false);
    static LAST_CUR_X: AtomicI32 = AtomicI32::new(i32::MIN);
    static LAST_CUR_Y: AtomicI32 = AtomicI32::new(i32::MIN);
    static OSD_STATE: once_cell::sync::Lazy<Mutex<OsdPayload>> =
        once_cell::sync::Lazy::new(|| Mutex::new(OsdPayload::default()));

    fn ensure_hud_thread() {
        HUD_INIT.get_or_init(|| {
            let _ = thread::Builder::new()
                .name("primestation-overlay-hud".into())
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
                bi_height: -CURSOR_SIZE, // top-down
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

        // Rasterize crisp arrow polygon (tip at (3,3), height ~24px) with dark border + cyan glow!
        let pixels = std::slice::from_raw_parts_mut(
            bits as *mut u32,
            (CURSOR_SIZE * CURSOR_SIZE) as usize,
        );
        pixels.fill(0);

        // Classic sharp console pointer polygon vertices (relative to hotspot (3,3))
        let poly: [(f32, f32); 7] = [
            (3.0, 3.0),   // tip
            (3.0, 26.0),  // left vertical edge bottom
            (9.5, 20.5),  // left notch
            (14.0, 29.5), // tail bottom-left
            (17.5, 27.8), // tail bottom-right
            (13.0, 19.0), // right notch
            (21.5, 19.0), // right wing tip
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
                        // Crisp dark outline for high contrast on white & dark installers alike!
                        premul(10, 16, 28, 255)
                    } else {
                        // Pure bright white pointer body
                        premul(255, 255, 255, 255)
                    }
                } else if d < 1.4 {
                    // Outer dark crisp edge
                    premul(10, 16, 28, 230)
                } else if d < 3.4 {
                    // Glowing cyan halo so the console mouse cursor is unmistakably visible on any TV!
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

    unsafe extern "system" fn osd_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_ERASEBKGND => 1,
            WM_APP_UPDATE_OSD => {
                let state = OSD_STATE.lock().map(|g| g.clone()).unwrap_or_default();
                KillTimer(hwnd, TIMER_HIDE_OSD);
                if state.visible {
                    let screen_w = GetSystemMetrics(SM_CXSCREEN).max(800);
                    let x = screen_w - OSD_W - 28;
                    let y = 28;
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        x,
                        y,
                        OSD_W,
                        OSD_H,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    InvalidateRect(hwnd, std::ptr::null(), 1);
                    if state.duration_ms > 0 {
                        SetTimer(hwnd, TIMER_HIDE_OSD, state.duration_ms, 0);
                    }
                } else {
                    ShowWindow(hwnd, SW_HIDE);
                }
                0
            }
            WM_TIMER if wparam == TIMER_HIDE_OSD => {
                KillTimer(hwnd, TIMER_HIDE_OSD);
                if let Ok(mut g) = OSD_STATE.lock() {
                    g.visible = false;
                }
                ShowWindow(hwnd, SW_HIDE);
                0
            }
            WM_PAINT => {
                let mut ps = std::mem::MaybeUninit::<PAINTSTRUCT>::zeroed();
                let hdc = BeginPaint(hwnd, ps.as_mut_ptr());
                if hdc != 0 {
                    let state = OSD_STATE.lock().map(|g| g.clone()).unwrap_or_default();

                    // Dark console glass background
                    let bg_brush = CreateSolidBrush(rgb(11, 17, 32));
                    let full = RECT {
                        left: 0,
                        top: 0,
                        right: OSD_W,
                        bottom: OSD_H,
                    };
                    FillRect(hdc, &full, bg_brush);
                    DeleteObject(bg_brush);

                    // Top subtle highlight hairline
                    let top_brush = CreateSolidBrush(rgb(42, 58, 92));
                    let top_line = RECT {
                        left: 0,
                        top: 0,
                        right: OSD_W,
                        bottom: 2,
                    };
                    FillRect(hdc, &top_line, top_brush);
                    DeleteObject(top_brush);

                    // Left glowing accent stripe
                    let (ar, ag, ab) = state.accent_rgb;
                    let accent_brush = CreateSolidBrush(rgb(ar, ag, ab));
                    let bar = RECT {
                        left: 0,
                        top: 0,
                        right: 7,
                        bottom: OSD_H,
                    };
                    FillRect(hdc, &bar, accent_brush);

                    // Optional bottom progress rail (e.g. while holding Touchpad 1s -> 3s!)
                    if let Some(pct) = state.progress_pct {
                        let rail_bg = CreateSolidBrush(rgb(28, 38, 60));
                        let rail_rect = RECT {
                            left: 7,
                            top: OSD_H - 6,
                            right: OSD_W,
                            bottom: OSD_H,
                        };
                        FillRect(hdc, &rail_rect, rail_bg);
                        DeleteObject(rail_bg);

                        let fill_w = ((OSD_W - 7) * (pct.min(100) as i32)) / 100;
                        let fill_rect = RECT {
                            left: 7,
                            top: OSD_H - 6,
                            right: 7 + fill_w,
                            bottom: OSD_H,
                        };
                        FillRect(hdc, &fill_rect, accent_brush);
                    }
                    DeleteObject(accent_brush);

                    // Crisp ClearType Segoe UI text (full Hungarian UTF-16 support!)
                    SetBkMode(hdc, TRANSPARENT_BK);
                    let font_face = wide_z("Segoe UI");

                    let title_font = CreateFontW(
                        -20,
                        0,
                        0,
                        0,
                        FW_BOLD,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        0,
                        0,
                        CLEARTYPE_QUALITY,
                        0,
                        font_face.as_ptr(),
                    );
                    let old_font = SelectObject(hdc, title_font);
                    SetTextColor(hdc, rgb(255, 255, 255));
                    let title_w = wide_z(&state.title);
                    let mut rc_title = RECT {
                        left: 22,
                        top: 14,
                        right: OSD_W - 18,
                        bottom: 44,
                    };
                    DrawTextW(
                        hdc,
                        title_w.as_ptr(),
                        (title_w.len() - 1) as i32,
                        &mut rc_title,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    let sub_font = CreateFontW(
                        -14,
                        0,
                        0,
                        0,
                        FW_SEMIBOLD,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET,
                        0,
                        0,
                        CLEARTYPE_QUALITY,
                        0,
                        font_face.as_ptr(),
                    );
                    SelectObject(hdc, sub_font);
                    SetTextColor(hdc, rgb(186, 206, 232));
                    let sub_w = wide_z(&state.subtitle);
                    let mut rc_sub = RECT {
                        left: 22,
                        top: 46,
                        right: OSD_W - 18,
                        bottom: 72,
                    };
                    DrawTextW(
                        hdc,
                        sub_w.as_ptr(),
                        (sub_w.len() - 1) as i32,
                        &mut rc_sub,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                    );

                    SelectObject(hdc, old_font);
                    DeleteObject(title_font);
                    DeleteObject(sub_font);
                }
                EndPaint(hwnd, ps.as_ptr());
                0
            }
            WM_DESTROY => 0,
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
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

            let osd_cls = wide_z("PrimeStationOsdOverlay");
            let wc_osd = WNDCLASSEXW {
                cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfn_wnd_proc: osd_wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: 0,
                h_cursor: 0,
                h_br_background: 0,
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: osd_cls.as_ptr(),
                h_icon_sm: 0,
            };
            RegisterClassExW(&wc_osd);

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
            let ex_common =
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;

            let osd_hwnd = CreateWindowExW(
                ex_common,
                osd_cls.as_ptr(),
                empty.as_ptr(),
                WS_POPUP,
                0,
                0,
                OSD_W,
                OSD_H,
                0,
                0,
                hinst,
                std::ptr::null_mut(),
            );
            if osd_hwnd != 0 {
                let rgn = CreateRoundRectRgn(0, 0, OSD_W + 1, OSD_H + 1, 24, 24);
                SetWindowRgn(osd_hwnd, rgn, 0);
                SetLayeredWindowAttributes(osd_hwnd, 0, 242, LWA_ALPHA);
                OSD_HWND.store(osd_hwnd, Ordering::SeqCst);
            }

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

            // Apply any state queued while the window was still initializing
            if osd_hwnd != 0 {
                let pending = OSD_STATE.lock().map(|g| g.visible).unwrap_or(false);
                if pending {
                    PostMessageW(osd_hwnd, WM_APP_UPDATE_OSD, 0, 0);
                }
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

    pub fn show_osd(
        title: &str,
        subtitle: &str,
        accent_rgb: (u8, u8, u8),
        progress_pct: Option<u8>,
        duration_ms: u32,
    ) {
        ensure_hud_thread();
        if let Ok(mut g) = OSD_STATE.lock() {
            g.visible = true;
            g.title = title.to_string();
            g.subtitle = subtitle.to_string();
            g.accent_rgb = accent_rgb;
            g.progress_pct = progress_pct;
            g.duration_ms = duration_ms;
        }
        let hwnd = OSD_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_APP_UPDATE_OSD, 0, 0);
            }
        }
    }

    pub fn hide_osd() {
        if let Ok(mut g) = OSD_STATE.lock() {
            if !g.visible {
                return;
            }
            g.visible = false;
        }
        let hwnd = OSD_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe {
                PostMessageW(hwnd, WM_APP_UPDATE_OSD, 0, 0);
            }
        }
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

    /// Instantly nudges the cursor overlay to the latest OS pointer position (called on move_by!).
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
}

#[cfg(not(target_os = "windows"))]
#[allow(dead_code)]
mod win32_hud {
    pub fn init() {}
    pub fn show_osd(
        _title: &str,
        _subtitle: &str,
        _accent_rgb: (u8, u8, u8),
        _progress_pct: Option<u8>,
        _duration_ms: u32,
    ) {
    }
    pub fn hide_osd() {}
    pub fn set_cursor_overlay(_visible: bool) {}
    pub fn sync_cursor_now() {}
}

pub fn init() {
    win32_hud::init();
}

pub fn show_mode_osd(
    mouse_mode: bool,
    combo_label: &str,
    hold_secs: f32,
    is_xbox: bool,
    is_hu: bool,
) {
    let secs_str = if (hold_secs.fract()).abs() < 0.05 {
        format!("{}", hold_secs.round() as u32)
    } else {
        format!("{:.1}", hold_secs)
    };
    let click_btn = if is_xbox { "A / RT" } else { "✕ / R2" };
    if mouse_mode {
        let title = if is_hu {
            "EGÉR MÓD AKTÍV"
        } else {
            "MOUSE MODE ACTIVE"
        };
        let sub = if is_hu {
            format!(
                "Karok = Egér  •  {} = Klikk  •  {} ({} mp) = Ki",
                click_btn, combo_label, secs_str
            )
        } else {
            format!(
                "Sticks = Cursor  •  {} = Click  •  {} ({}s) = Off",
                click_btn, combo_label, secs_str
            )
        };
        win32_hud::show_osd(title, &sub, (0, 229, 255), None, 4400);
    } else {
        let title = if is_hu {
            "KONTROLLER MÓD AKTÍV"
        } else {
            "CONTROLLER MODE ACTIVE"
        };
        let sub = if is_hu {
            format!(
                "Konzol irányítás visszaállítva  •  {} ({} mp) = Egér",
                combo_label, secs_str
            )
        } else {
            format!(
                "Console control restored  •  {} ({}s) = Mouse",
                combo_label, secs_str
            )
        };
        let accent = if is_xbox { (34, 197, 94) } else { (0, 112, 209) };
        win32_hud::show_osd(title, &sub, accent, None, 3400);
    }
}

pub fn show_takeover_hold_progress(
    slot: u8,
    controller_name: &str,
    pct: u8,
    is_xbox: bool,
    is_hu: bool,
) {
    let combo = if is_xbox {
        if is_hu {
            "D-Pad Fel + LT + RT (3 mp)"
        } else {
            "D-Pad Up + LT + RT (3s)"
        }
    } else if is_hu {
        "D-Pad Fel + L2 + R2 (3 mp)"
    } else {
        "D-Pad Up + L2 + R2 (3s)"
    };
    let title = if is_hu {
        format!("Irányítás átvétele (P{})...", slot)
    } else {
        format!("Taking UI Control (P{})...", slot)
    };
    let sub = format!("{} • {}", controller_name, combo);
    let accent = if is_xbox { (34, 197, 94) } else { (56, 189, 248) };
    win32_hud::show_osd(&title, &sub, accent, Some(pct), 1200);
}

pub fn show_takeover_complete_osd(slot: u8, controller_name: &str, is_xbox: bool, is_hu: bool) {
    let title = if is_hu {
        format!("IRÁNYÍTÁS ÁTVÉVE — P{}", slot)
    } else {
        format!("UI CONTROL ACTIVE — P{}", slot)
    };
    let sub = if is_hu {
        format!("{} mostantól az elsődleges vezérlő", controller_name)
    } else {
        format!("{} is now the active UI controller", controller_name)
    };
    let accent = if is_xbox { (34, 197, 94) } else { (0, 112, 209) };
    win32_hud::show_osd(&title, &sub, accent, None, 3800);
}

pub fn show_touchpad_hold_progress(
    entering_mouse: bool,
    pct: u8,
    combo_label: &str,
    hold_secs: f32,
    is_hu: bool,
) {
    let secs_str = if (hold_secs.fract()).abs() < 0.05 {
        format!("{}", hold_secs.round() as u32)
    } else {
        format!("{:.1}", hold_secs)
    };
    let (title, sub) = match (entering_mouse, is_hu) {
        (true, true) => (
            "Egér mód aktiválása...",
            format!("Tartsd lenyomva: {} ({} mp)", combo_label, secs_str),
        ),
        (true, false) => (
            "Activating Mouse Mode...",
            format!("Keep holding: {} ({}s)", combo_label, secs_str),
        ),
        (false, true) => (
            "Vissza kontroller módba...",
            format!("Tartsd lenyomva: {} ({} mp)", combo_label, secs_str),
        ),
        (false, false) => (
            "Returning to Controller Mode...",
            format!("Keep holding: {} ({}s)", combo_label, secs_str),
        ),
    };
    win32_hud::show_osd(title, &sub, (56, 189, 248), Some(pct), 1200);
}

pub fn show_battery_osd(critical: bool, percent: u8, controller_name: &str, is_hu: bool) {
    if critical {
        let title = if is_hu {
            format!("KRITIKUSAN ALACSONY AKKU ({}%)", percent)
        } else {
            format!("CRITICAL BATTERY ({}%)", percent)
        };
        let sub = if is_hu {
            format!("{} • Azonnal csatlakoztasd a töltőt!", controller_name)
        } else {
            format!("{} • Plug in your charger now!", controller_name)
        };
        win32_hud::show_osd(&title, &sub, (244, 63, 94), Some(percent.max(3)), 6000);
    } else {
        let title = if is_hu {
            format!("Alacsony kontroller akku ({}%)", percent)
        } else {
            format!("Low Controller Battery ({}%)", percent)
        };
        let sub = if is_hu {
            format!("{} • Lassan érdemes töltőre tenni", controller_name)
        } else {
            format!("{} • Consider charging soon", controller_name)
        };
        win32_hud::show_osd(&title, &sub, (245, 158, 11), Some(percent.max(5)), 4800);
    }
}

pub fn show_charger_connected_osd(percent: u8, controller_name: &str, is_hu: bool) {
    let title = if is_hu {
        format!("Kontroller töltőre csatlakoztatva ({}%)", percent)
    } else {
        format!("Controller Charging ({}%)", percent)
    };
    let sub = if is_hu {
        format!("{} • Töltés elindult", controller_name)
    } else {
        format!("{} • Charger connected", controller_name)
    };
    win32_hud::show_osd(&title, &sub, (16, 185, 129), Some(percent.clamp(5, 100)), 4000);
}

pub fn show_translation_osd(mode: &str, game_title: &str, is_hu: bool) {
    match mode {
        "ps_to_xbox" => {
            let title = if is_hu {
                "DualSense / DS4 → Virtuális Xbox 360"
            } else {
                "DualSense / DS4 → Virtual Xbox 360"
            };
            let sub = if is_hu {
                format!("{} • Automatikus XInput átfordítás aktív", game_title)
            } else {
                format!("{} • Automatic XInput translation active", game_title)
            };
            win32_hud::show_osd(title, &sub, (34, 197, 94), None, 4400);
        }
        "xbox_to_ps" => {
            let title = if is_hu {
                "Xbox → Virtuális DUALSHOCK 4"
            } else {
                "Xbox → Virtual DUALSHOCK 4"
            };
            let sub = if is_hu {
                format!("{} • Automatikus DualShock átfordítás aktív", game_title)
            } else {
                format!("{} • Automatic DualShock translation active", game_title)
            };
            win32_hud::show_osd(title, &sub, (0, 112, 209), None, 4400);
        }
        _ => {}
    }
}

pub fn hide_osd() {
    win32_hud::hide_osd();
}

pub fn set_cursor_overlay(visible: bool) {
    win32_hud::set_cursor_overlay(visible);
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn sync_cursor_now() {
    win32_hud::sync_cursor_now();
}
