use crate::embedded;
use crate::win::ui::{
    is_hud_pinned, COLOR_AMBER, COLOR_EMERALD, COLOR_PURPLE, COLOR_RED, COLOR_SKY,
    CMD_CHECK_UPDATE, CMD_COEXIST_CHECK, CMD_COPY_LAST_OUT, CMD_DIAG_OPEN_DIR, CMD_DIAG_OPEN_LOG,
    CMD_DICTATE_NORMAL, CMD_DICTATE_PROMPT, CMD_EXIT, CMD_LANG_AUTO, CMD_LANG_EN,
    CMD_LANG_HI, CMD_LANG_HINGLISH, CMD_LIVE_COMMIT, CMD_LIVE_OFF, CMD_LIVE_PREVIEW,
    CMD_OPEN_CONFIG, CMD_PAUSE, CMD_PIN_HUD, CMD_RELOAD_CONFIG, CMD_SCRIPT_DEV,
    CMD_SCRIPT_LATIN, CMD_STATS, CMD_TOGGLE_GHOST_PASTE, CMD_TOGGLE_WARM_MIC,
};
use crate::win::AppState;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint,
    FillRect, InvalidateRect, LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetTextColor,
    SetWindowRgn, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_NORMAL, FW_SEMIBOLD, HFONT,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetCursorPos, PostMessageW, RegisterClassW,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    SystemParametersInfoW, HWND_TOPMOST, LWA_ALPHA, SPI_GETWORKAREA, SWP_NOACTIVATE, SW_HIDE,
    SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_COMMAND, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const MENU_W: i32 = 376;
const MENU_H: i32 = 564;

static MENU_HWND: Mutex<isize> = Mutex::new(0);
static MENU_TRAY_HWND: Mutex<isize> = Mutex::new(0);
static MENU_STATE: Mutex<Option<Arc<Mutex<AppState>>>> = Mutex::new(None);
static MENU_HOVER_IDX: AtomicI32 = AtomicI32::new(-1);

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn make_font(height: i32, weight: i32) -> HFONT {
    let face = wide_z("Segoe UI");
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

#[derive(Clone)]
struct MenuSnapshot {
    recording: bool,
    paused: bool,
    pinned: bool,
    lang_mode: String,
    hindi_script: String,
    live_mode: String,
    warm_mic: bool,
    ghost_paste: bool,
    has_last_output: bool,
    hotkey_normal: String,
    hotkey_prompt: String,
}

impl Default for MenuSnapshot {
    fn default() -> Self {
        Self {
            recording: false,
            paused: false,
            pinned: false,
            lang_mode: "hinglish_auto".into(),
            hindi_script: "devanagari".into(),
            live_mode: "off".into(),
            warm_mic: true,
            ghost_paste: true,
            has_last_output: false,
            hotkey_normal: "Win+D".into(),
            hotkey_prompt: "Win+Shift+D".into(),
        }
    }
}

fn snapshot_state() -> MenuSnapshot {
    let pinned = is_hud_pinned();
    let Some(state) = MENU_STATE.lock().ok().and_then(|g| g.clone()) else {
        return MenuSnapshot {
            pinned,
            ..Default::default()
        };
    };
    let Ok(st) = state.try_lock() else {
        return MenuSnapshot {
            pinned,
            ..Default::default()
        };
    };
    MenuSnapshot {
        recording: st.recording,
        paused: st.paused,
        pinned,
        lang_mode: st.config.language_mode.clone(),
        hindi_script: st.config.hindi_script.clone(),
        live_mode: st.config.asr.live_mode.clone(),
        warm_mic: st.config.audio.always_warm_mic,
        ghost_paste: st.config.delivery.use_ghost_paste,
        has_last_output: !st.last_output.is_empty(),
        hotkey_normal: st.config.hotkey_normal.clone(),
        hotkey_prompt: st.config.hotkey_prompt.clone(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    PrimaryAction,
    Segment,
    ToggleRow,
    UtilityBtn,
    DangerBtn,
}

struct MenuItemDef {
    rect: RECT,
    label: String,
    cmd: usize,
    active: bool,
    accent_bgr: u32,
    kind: ItemKind,
    close_on_click: bool,
}

fn build_menu_layout(snap: &MenuSnapshot) -> Vec<MenuItemDef> {
    let mut items = Vec::with_capacity(24);
    let pad = 14;
    let inner_w = MENU_W - pad * 2; // 328

    // 1. Primary Dictation Action Cards (y = 54..94)
    let half_w = (inner_w - 8) / 2;
    items.push(MenuItemDef {
        rect: RECT { left: pad, top: 54, right: pad + half_w, bottom: 92 },
        label: if snap.recording {
            format!("■ Stop ({})", snap.hotkey_normal)
        } else {
            format!("● Dictate ({})", snap.hotkey_normal)
        },
        cmd: CMD_DICTATE_NORMAL,
        active: snap.recording,
        accent_bgr: if snap.recording { COLOR_RED } else { COLOR_EMERALD },
        kind: ItemKind::PrimaryAction,
        close_on_click: true,
    });
    items.push(MenuItemDef {
        rect: RECT { left: pad + half_w + 8, top: 54, right: MENU_W - pad, bottom: 92 },
        label: format!("✦ Prompt ({})", snap.hotkey_prompt),
        cmd: CMD_DICTATE_PROMPT,
        active: false,
        accent_bgr: COLOR_PURPLE,
        kind: ItemKind::PrimaryAction,
        close_on_click: true,
    });

    // 2. Language Mode 4-way segmented control (y = 120..150)
    let seg4_w = (inner_w - 18) / 4;
    for (i, (lbl, mode, cmd)) in [
        ("Hinglish", "hinglish_auto", CMD_LANG_HINGLISH),
        ("English", "en", CMD_LANG_EN),
        ("Hindi", "hi", CMD_LANG_HI),
        ("Auto", "auto_utterance", CMD_LANG_AUTO),
    ]
    .iter()
    .enumerate()
    {
        let x0 = pad + (i as i32) * (seg4_w + 6);
        let x1 = if i == 3 { MENU_W - pad } else { x0 + seg4_w };
        items.push(MenuItemDef {
            rect: RECT { left: x0, top: 120, right: x1, bottom: 150 },
            label: (*lbl).into(),
            cmd: *cmd,
            active: snap.lang_mode == *mode,
            accent_bgr: COLOR_SKY,
            kind: ItemKind::Segment,
            close_on_click: false,
        });
    }

    // 3. Hindi Output Script 2-way segmented control (y = 178..208)
    let seg2_w = (inner_w - 8) / 2;
    for (i, (lbl, script, cmd)) in [
        ("Romanized (Latin)", "latin", CMD_SCRIPT_LATIN),
        ("Devanagari (हिन्दी)", "devanagari", CMD_SCRIPT_DEV),
    ]
    .iter()
    .enumerate()
    {
        let x0 = pad + (i as i32) * (seg2_w + 8);
        let x1 = if i == 1 { MENU_W - pad } else { x0 + seg2_w };
        items.push(MenuItemDef {
            rect: RECT { left: x0, top: 178, right: x1, bottom: 208 },
            label: (*lbl).into(),
            cmd: *cmd,
            active: snap.hindi_script == *script,
            accent_bgr: COLOR_EMERALD,
            kind: ItemKind::Segment,
            close_on_click: false,
        });
    }

    // 4. Live Streaming 3-way segmented control (y = 236..266)
    let seg3_w = (inner_w - 12) / 3;
    for (i, (lbl, mode, cmd)) in [
        ("Off (Final)", "off", CMD_LIVE_OFF),
        ("HUD Preview", "preview", CMD_LIVE_PREVIEW),
        ("Live Type", "commit_type", CMD_LIVE_COMMIT),
    ]
    .iter()
    .enumerate()
    {
        let x0 = pad + (i as i32) * (seg3_w + 6);
        let x1 = if i == 2 { MENU_W - pad } else { x0 + seg3_w };
        items.push(MenuItemDef {
            rect: RECT { left: x0, top: 236, right: x1, bottom: 266 },
            label: (*lbl).into(),
            cmd: *cmd,
            active: snap.live_mode == *mode,
            accent_bgr: COLOR_PURPLE,
            kind: ItemKind::Segment,
            close_on_click: false,
        });
    }

    // 5. Quick Toggle Rows (y = 294..402, 4 rows of 26px + 2px gap)
    let toggles = [
        ("Pin Floating HUD (Always Visible)", CMD_PIN_HUD, snap.pinned, COLOR_EMERALD),
        ("Always-Warm Mic (350ms Pre-roll)", CMD_TOGGLE_WARM_MIC, snap.warm_mic, COLOR_EMERALD),
        ("Instant Ghost Paste (Ctrl+V)", CMD_TOGGLE_GHOST_PASTE, snap.ghost_paste, COLOR_SKY),
        ("Pause Global Hotkeys", CMD_PAUSE, snap.paused, COLOR_AMBER),
    ];
    for (i, (lbl, cmd, active, accent)) in toggles.iter().enumerate() {
        let y0 = 294 + (i as i32) * 28;
        items.push(MenuItemDef {
            rect: RECT { left: pad, top: y0, right: MENU_W - pad, bottom: y0 + 25 },
            label: (*lbl).into(),
            cmd: *cmd,
            active: *active,
            accent_bgr: *accent,
            kind: ItemKind::ToggleRow,
            close_on_click: false,
        });
    }

    // 6. Utilities & Diagnostics 2-column grid (y = 414..516)
    let grid: [(&str, usize, ItemKind); 8] = [
        ("Copy Last Output", CMD_COPY_LAST_OUT, ItemKind::UtilityBtn),
        ("Offline Stats & Privacy", CMD_STATS, ItemKind::UtilityBtn),
        ("Open daemon.log", CMD_DIAG_OPEN_LOG, ItemKind::UtilityBtn),
        ("Open Data Folder", CMD_DIAG_OPEN_DIR, ItemKind::UtilityBtn),
        ("Edit config.local.json", CMD_OPEN_CONFIG, ItemKind::UtilityBtn),
        ("Reload Config", CMD_RELOAD_CONFIG, ItemKind::UtilityBtn),
        ("Check GroqWhisper", CMD_COEXIST_CHECK, ItemKind::UtilityBtn),
        ("Exit LocalWhisper", CMD_EXIT, ItemKind::DangerBtn),
    ];
    for (idx, (lbl, cmd, kind)) in grid.iter().enumerate() {
        let row = (idx / 2) as i32;
        let col = (idx % 2) as i32;
        let x0 = pad + col * (half_w + 8);
        let x1 = if col == 1 { MENU_W - pad } else { x0 + half_w };
        let y0 = 414 + row * 26;
        items.push(MenuItemDef {
            rect: RECT { left: x0, top: y0, right: x1, bottom: y0 + 23 },
            label: (*lbl).into(),
            cmd: *cmd,
            active: false,
            accent_bgr: if *kind == ItemKind::DangerBtn { COLOR_RED } else { COLOR_SKY },
            kind: *kind,
            close_on_click: true,
        });
    }

    // 7. SoTA One-Click Verified Self-Updater bar (y = 522..552)
    items.push(MenuItemDef {
        rect: RECT { left: pad, top: 522, right: MENU_W - pad, bottom: 552 },
        label: "↻ Check & Update to Latest (SHA-256 Verified)".into(),
        cmd: CMD_CHECK_UPDATE,
        active: false,
        accent_bgr: COLOR_EMERALD,
        kind: ItemKind::PrimaryAction,
        close_on_click: true,
    });

    items
}

fn ensure_menu_window() -> HWND {
    if let Ok(g) = MENU_HWND.lock() {
        if *g != 0 {
            return HWND(*g as *mut _);
        }
    }

    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let cls = wide_z("LocalWhisperGlassMenu");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(glass_menu_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            PCWSTR(cls.as_ptr()),
            PCWSTR(wide_z("LocalWhisper Menu").as_ptr()),
            WS_POPUP,
            0,
            0,
            MENU_W,
            MENU_H,
            HWND::default(),
            None,
            hinst,
            None,
        )
    }
    .unwrap_or_default();

    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 242, LWA_ALPHA);
        let rgn = CreateRoundRectRgn(0, 0, MENU_W + 1, MENU_H + 1, 20, 20);
        let _ = SetWindowRgn(hwnd, rgn, true);
    }

    if let Ok(mut g) = MENU_HWND.lock() {
        *g = hwnd.0 as isize;
    }
    hwnd
}

pub fn show_glass_menu(tray_hwnd: HWND, state: Arc<Mutex<AppState>>) {
    if let Ok(mut g) = MENU_TRAY_HWND.lock() {
        *g = tray_hwnd.0 as isize;
    }
    if let Ok(mut g) = MENU_STATE.lock() {
        *g = Some(state.clone());
    }
    if let Ok(st) = state.try_lock() {
        st.logs.log_daemon("TRAY_MENU_OPEN");
    }

    let hwnd = ensure_menu_window();
    MENU_HOVER_IDX.store(-1, Ordering::Relaxed);

    let mut pt = POINT::default();
    let mut wa = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut wa as *mut RECT as *mut core::ffi::c_void),
            Default::default(),
        );
    }

    // Smart placement near cursor (opens upward from taskbar or downward from top HUD)
    let mut x = pt.x - MENU_W / 2;
    let mut y = if pt.y + MENU_H + 12 <= wa.bottom {
        pt.y + 10
    } else {
        pt.y - MENU_H - 10
    };
    x = x.clamp(wa.left + 8, (wa.right - MENU_W - 8).max(wa.left + 8));
    y = y.clamp(wa.top + 8, (wa.bottom - MENU_H - 8).max(wa.top + 8));

    unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, MENU_W, MENU_H, SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);
    }
}

pub fn hide_glass_menu() {
    if let Ok(g) = MENU_HWND.lock() {
        if *g != 0 {
            let hwnd = HWND(*g as *mut _);
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

fn pt_in_rect(x: i32, y: i32, r: RECT) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

unsafe extern "system" fn glass_menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                if let Some(state) = MENU_STATE.lock().ok().and_then(|g| g.clone()) {
                    if let Ok(st) = state.try_lock() {
                        st.logs.log_daemon("TRAY_MENU_CLOSE");
                    }
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let snap = snapshot_state();
            let items = build_menu_layout(&snap);
            let mut found = -1i32;
            for (idx, it) in items.iter().enumerate() {
                if pt_in_rect(x, y, it.rect) {
                    found = idx as i32;
                    break;
                }
            }
            if MENU_HOVER_IDX.swap(found, Ordering::Relaxed) != found {
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut tme);
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE_MSG => {
            if MENU_HOVER_IDX.swap(-1, Ordering::Relaxed) != -1 {
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let snap = snapshot_state();
            let items = build_menu_layout(&snap);
            for it in &items {
                if pt_in_rect(x, y, it.rect) {
                    if it.close_on_click {
                        unsafe {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    }
                    let tray_raw = MENU_TRAY_HWND.lock().map(|g| *g).unwrap_or(0);
                    if tray_raw != 0 {
                        unsafe {
                            let _ = PostMessageW(
                                HWND(tray_raw as *mut core::ffi::c_void),
                                WM_COMMAND,
                                WPARAM(it.cmd),
                                LPARAM(0),
                            );
                        }
                    }
                    if !it.close_on_click {
                        // Brief repaint on next message cycle after tray_wnd_proc handles WM_COMMAND
                        let menu_raw = hwnd.0 as usize;
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(35));
                            unsafe {
                                let _ = InvalidateRect(
                                    HWND(menu_raw as *mut core::ffi::c_void),
                                    None,
                                    false,
                                );
                            }
                        });
                    }
                    break;
                }
            }
            return LRESULT(0);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);

            let snap = snapshot_state();
            let items = build_menu_layout(&snap);
            let hover_idx = MENU_HOVER_IDX.load(Ordering::Relaxed);

            unsafe {
                // Off-screen double buffer for 0% flicker
                let mem_dc = CreateCompatibleDC(hdc);
                let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
                let old_bmp = SelectObject(mem_dc, mem_bmp);

                // Frosted obsidian glass base
                let bg_brush = CreateSolidBrush(COLORREF(0x001E1510)); // RGB(16, 21, 30)
                FillRect(mem_dc, &rc, bg_brush);

                // Subtle top glass sheen band
                let sheen_rc = RECT { left: 0, top: 0, right: w, bottom: 48 };
                let sheen_brush = CreateSolidBrush(COLORREF(0x00281D16)); // RGB(22, 29, 40)
                FillRect(mem_dc, &sheen_rc, sheen_brush);

                // Outer frosted glass border
                let border_pen = CreatePen(PS_SOLID, 1, COLORREF(0x005C4B3E)); // RGB(62, 75, 92)
                let old_pen = SelectObject(mem_dc, border_pen);
                let old_brush = SelectObject(mem_dc, bg_brush);
                let _ = RoundRect(mem_dc, 0, 0, w - 1, h - 1, 20, 20);
                // Re-fill header sheen inside border
                let inner_sheen = RECT { left: 2, top: 2, right: w - 2, bottom: 46 };
                FillRect(mem_dc, &inner_sheen, sheen_brush);

                // Subtle top specular highlight line
                let spec_pen = CreatePen(PS_SOLID, 1, COLORREF(0x007A6552));
                SelectObject(mem_dc, spec_pen);
                let _ = MoveToEx(mem_dc, 16, 1, None);
                let _ = LineTo(mem_dc, w - 16, 1);

                SetBkMode(mem_dc, TRANSPARENT);

                let f_title = make_font(15, FW_SEMIBOLD.0 as i32);
                let f_sec = make_font(11, FW_SEMIBOLD.0 as i32);
                let f_btn = make_font(13, FW_SEMIBOLD.0 as i32);
                let f_small = make_font(12, FW_NORMAL.0 as i32);
                let old_font = SelectObject(mem_dc, f_title);

                // Header title + version & build number subtitle
                SetTextColor(mem_dc, COLORREF(0x00FAF5F2));
                let mut h_rc = RECT { left: 16, top: 6, right: 224, bottom: 26 };
                let mut title_w = wide_z("LocalWhisper");
                DrawTextW(mem_dc, &mut title_w, &mut h_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);

                SelectObject(mem_dc, f_sec);
                SetTextColor(mem_dc, COLORREF(0x00B8A594));
                let mut sub_rc = RECT { left: 16, top: 26, right: 228, bottom: 42 };
                let mut sub_w = wide_z(&embedded::version_build_label());
                DrawTextW(mem_dc, &mut sub_w, &mut sub_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);

                // Right-aligned emerald "0 B External" glass pill
                let badge_brush = CreateSolidBrush(COLORREF(0x00243514));
                let badge_pen = CreatePen(PS_SOLID, 1, COLORREF(COLOR_EMERALD));
                SelectObject(mem_dc, badge_brush);
                SelectObject(mem_dc, badge_pen);
                let _ = RoundRect(mem_dc, w - 122, 13, w - 14, 35, 11, 11);
                SelectObject(mem_dc, f_sec);
                SetTextColor(mem_dc, COLORREF(0x0099D334));
                let mut b_rc = RECT { left: w - 122, top: 13, right: w - 14, bottom: 35 };
                let mut b_w = wide_z("● 0 B External");
                DrawTextW(mem_dc, &mut b_w, &mut b_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);

                // Section headings
                SelectObject(mem_dc, f_sec);
                SetTextColor(mem_dc, COLORREF(0x00A89382)); // Muted slate
                for (y, title) in [
                    (101, "LANGUAGE MODE"),
                    (159, "HINDI OUTPUT SCRIPT"),
                    (217, "LIVE STREAMING"),
                    (275, "QUICK CONTROLS"),
                ] {
                    let mut s_rc = RECT { left: 16, top: y, right: w - 16, bottom: y + 16 };
                    let mut sw = wide_z(title);
                    DrawTextW(mem_dc, &mut sw, &mut s_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                }

                // Render interactive items
                for (idx, it) in items.iter().enumerate() {
                    let hovered = idx as i32 == hover_idx;
                    let (fill_col, stroke_col, txt_col) = match it.kind {
                        ItemKind::PrimaryAction => {
                            if it.active {
                                (0x00241C3A, it.accent_bgr, 0x00FAF5F2)
                            } else if hovered {
                                (0x00382B22, it.accent_bgr, 0x00FFFFFF)
                            } else {
                                (0x002A2018, 0x0058483C, 0x00FAF5F2)
                            }
                        }
                        ItemKind::Segment => {
                            if it.active {
                                (0x003A2E1E, it.accent_bgr, 0x00FFFFFF)
                            } else if hovered {
                                (0x0030251C, 0x006A5A4D, 0x00FAF5F2)
                            } else {
                                (0x00241B14, 0x0044372E, 0x00C8B8AC)
                            }
                        }
                        ItemKind::ToggleRow => {
                            if hovered {
                                (0x0030251C, 0x005C4B3E, 0x00FFFFFF)
                            } else {
                                (0x00221912, 0x00342A22, 0x00E8DCD4)
                            }
                        }
                        ItemKind::UtilityBtn => {
                            if hovered {
                                (0x00342920, 0x006E5E50, 0x00FFFFFF)
                            } else {
                                (0x00251C15, 0x0042362D, 0x00D8CCC4)
                            }
                        }
                        ItemKind::DangerBtn => {
                            if hovered {
                                (0x00241E48, COLOR_RED, 0x00FFFFFF)
                            } else {
                                (0x00201834, 0x003C3268, 0x008A8AFF)
                            }
                        }
                    };

                    let br = CreateSolidBrush(COLORREF(fill_col));
                    let pn = CreatePen(PS_SOLID, 1, COLORREF(stroke_col));
                    SelectObject(mem_dc, br);
                    SelectObject(mem_dc, pn);
                    let r = it.rect;
                    let rad = if it.kind == ItemKind::PrimaryAction { 10 } else { 8 };
                    let _ = RoundRect(mem_dc, r.left, r.top, r.right, r.bottom, rad, rad);

                    SetTextColor(mem_dc, COLORREF(txt_col));
                    if it.kind == ItemKind::ToggleRow {
                        SelectObject(mem_dc, f_small);
                        let mut tr = RECT {
                            left: r.left + 10,
                            top: r.top,
                            right: r.right - 52,
                            bottom: r.bottom,
                        };
                        let mut lw = wide_z(&it.label);
                        DrawTextW(mem_dc, &mut lw, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);

                        // Modern ON/OFF pill switch
                        let sw_x0 = r.right - 40;
                        let sw_y0 = r.top + 4;
                        let sw_x1 = r.right - 8;
                        let sw_y1 = r.bottom - 4;
                        let sw_br = CreateSolidBrush(COLORREF(if it.active {
                            it.accent_bgr
                        } else {
                            0x00443830
                        }));
                        let sw_pn = CreatePen(PS_SOLID, 1, COLORREF(if it.active {
                            it.accent_bgr
                        } else {
                            0x00584B42
                        }));
                        SelectObject(mem_dc, sw_br);
                        SelectObject(mem_dc, sw_pn);
                        let _ = RoundRect(mem_dc, sw_x0, sw_y0, sw_x1, sw_y1, 14, 14);

                        let knob_br = CreateSolidBrush(COLORREF(0x00FFFFFF));
                        SelectObject(mem_dc, knob_br);
                        let kx = if it.active { sw_x1 - 14 } else { sw_x0 + 2 };
                        let _ = Ellipse(mem_dc, kx, sw_y0 + 2, kx + 12, sw_y1 - 2);
                        let _ = DeleteObject(knob_br);
                        let _ = DeleteObject(sw_pn);
                        let _ = DeleteObject(sw_br);
                    } else {
                        SelectObject(
                            mem_dc,
                            if it.kind == ItemKind::UtilityBtn || it.kind == ItemKind::DangerBtn {
                                f_small
                            } else {
                                f_btn
                            },
                        );
                        let mut tr = r;
                        let mut lw = wide_z(&it.label);
                        DrawTextW(mem_dc, &mut lw, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                    }

                    let _ = DeleteObject(pn);
                    let _ = DeleteObject(br);
                }

                // Blit atomically to screen
                let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);

                // Clean up GDI objects
                SelectObject(mem_dc, old_font);
                SelectObject(mem_dc, old_pen);
                SelectObject(mem_dc, old_brush);
                SelectObject(mem_dc, old_bmp);
                let _ = DeleteObject(f_title);
                let _ = DeleteObject(f_sec);
                let _ = DeleteObject(f_btn);
                let _ = DeleteObject(f_small);
                let _ = DeleteObject(badge_pen);
                let _ = DeleteObject(badge_brush);
                let _ = DeleteObject(spec_pen);
                let _ = DeleteObject(border_pen);
                let _ = DeleteObject(sheen_brush);
                let _ = DeleteObject(bg_brush);
                let _ = DeleteObject(mem_bmp);
                let _ = DeleteDC(mem_dc);
                let _ = EndPaint(hwnd, &ps);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
