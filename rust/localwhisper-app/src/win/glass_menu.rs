use crate::embedded;
use crate::win::glass_canvas::{enable_win11_glass, make_ui_font, wide_z, GlassCanvas, Rgba};
use crate::win::ui::{
    is_hud_pinned, COLOR_AMBER, COLOR_EMERALD, COLOR_PURPLE, COLOR_RED, COLOR_SKY,
    CMD_CHECK_UPDATE, CMD_COEXIST_CHECK, CMD_COPY_LAST_OUT, CMD_DIAG_OPEN_DIR, CMD_DIAG_OPEN_LOG,
    CMD_DICTATE_NORMAL, CMD_DICTATE_PROMPT, CMD_EXIT, CMD_LANG_AUTO, CMD_LANG_EN, CMD_LANG_HI,
    CMD_LANG_HINGLISH, CMD_LIVE_COMMIT, CMD_LIVE_OFF, CMD_LIVE_PREVIEW, CMD_OPEN_CONFIG, CMD_PAUSE,
    CMD_PIN_HUD, CMD_RELOAD_CONFIG, CMD_SCRIPT_DEV, CMD_SCRIPT_LATIN, CMD_STATS,
    CMD_TOGGLE_GHOST_PASTE, CMD_TOGGLE_WARM_MIC,
};
use crate::win::AppState;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, DeleteObject, EndPaint, InvalidateRect, DT_CENTER, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetCursorPos, LoadCursorW, PostMessageW,
    RegisterClassW, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow,
    SystemParametersInfoW, HWND_TOPMOST, IDC_ARROW, IDC_HAND, SPI_GETWORKAREA, SWP_NOACTIVATE,
    SW_HIDE, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_COMMAND, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const MENU_W: i32 = 376;
const MENU_H: i32 = 596;

static MENU_HWND: Mutex<isize> = Mutex::new(0);
static MENU_TRAY_HWND: Mutex<isize> = Mutex::new(0);
static MENU_STATE: Mutex<Option<Arc<Mutex<AppState>>>> = Mutex::new(None);
static MENU_HOVER_IDX: AtomicI32 = AtomicI32::new(-1);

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
        hotkey_normal: st.config.hotkey_normal.clone(),
        hotkey_prompt: st.config.hotkey_prompt.clone(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    HeroAction,
    Segment,
    ToggleRow,
    UtilityTile,
    DangerTile,
    UpdateBar,
}

struct MenuItemDef {
    rect: RECT,
    label: String,
    sublabel: String,
    cmd: usize,
    active: bool,
    accent: Rgba,
    kind: ItemKind,
    close_on_click: bool,
}

fn build_menu_layout(snap: &MenuSnapshot) -> Vec<MenuItemDef> {
    let mut items = Vec::with_capacity(24);
    let pad = 16;
    let inner_w = MENU_W - pad * 2; // 344
    let half_w = (inner_w - 10) / 2;

    // 1. Primary Hero Action Cards (y = 64..114)
    items.push(MenuItemDef {
        rect: RECT { left: pad, top: 64, right: pad + half_w, bottom: 114 },
        label: if snap.recording { "Stop Dictation".into() } else { "Start Dictation".into() },
        sublabel: snap.hotkey_normal.clone(),
        cmd: CMD_DICTATE_NORMAL,
        active: snap.recording,
        accent: Rgba::from_bgr_u32(if snap.recording { COLOR_RED } else { COLOR_EMERALD }, 255),
        kind: ItemKind::HeroAction,
        close_on_click: true,
    });
    items.push(MenuItemDef {
        rect: RECT { left: pad + half_w + 10, top: 64, right: MENU_W - pad, bottom: 114 },
        label: "Template Prompt".into(),
        sublabel: snap.hotkey_prompt.clone(),
        cmd: CMD_DICTATE_PROMPT,
        active: false,
        accent: Rgba::from_bgr_u32(COLOR_PURPLE, 255),
        kind: ItemKind::HeroAction,
        close_on_click: true,
    });

    // 2. Language Mode — recessed Apple segmented control (track y = 142..176)
    let seg_pad = 3;
    let seg4_w = (inner_w - seg_pad * 2) / 4;
    for (i, (lbl, mode, cmd)) in [
        ("Hinglish", "hinglish_auto", CMD_LANG_HINGLISH),
        ("English", "en", CMD_LANG_EN),
        ("Hindi", "hi", CMD_LANG_HI),
        ("Auto", "auto_utterance", CMD_LANG_AUTO),
    ]
    .iter()
    .enumerate()
    {
        let x0 = pad + seg_pad + (i as i32) * seg4_w;
        let x1 = if i == 3 { MENU_W - pad - seg_pad } else { x0 + seg4_w };
        items.push(MenuItemDef {
            rect: RECT { left: x0, top: 145, right: x1, bottom: 173 },
            label: (*lbl).into(),
            sublabel: String::new(),
            cmd: *cmd,
            active: snap.lang_mode == *mode,
            accent: Rgba::from_bgr_u32(COLOR_SKY, 255),
            kind: ItemKind::Segment,
            close_on_click: false,
        });
    }

    // 3. Hindi Output Script — recessed Apple segmented control (track y = 204..238)
    let seg2_w = (inner_w - seg_pad * 2) / 2;
    for (i, (lbl, script, cmd)) in [
        ("Romanized (Latin)", "latin", CMD_SCRIPT_LATIN),
        ("Devanagari (हिन्दी)", "devanagari", CMD_SCRIPT_DEV),
    ]
    .iter()
    .enumerate()
    {
        let x0 = pad + seg_pad + (i as i32) * seg2_w;
        let x1 = if i == 1 { MENU_W - pad - seg_pad } else { x0 + seg2_w };
        items.push(MenuItemDef {
            rect: RECT { left: x0, top: 207, right: x1, bottom: 235 },
            label: (*lbl).into(),
            sublabel: String::new(),
            cmd: *cmd,
            active: snap.hindi_script == *script,
            accent: Rgba::from_bgr_u32(COLOR_EMERALD, 255),
            kind: ItemKind::Segment,
            close_on_click: false,
        });
    }

    // 4. Live Streaming — recessed Apple segmented control (track y = 266..300)
    let seg3_w = (inner_w - seg_pad * 2) / 3;
    for (i, (lbl, mode, cmd)) in [
        ("Off", "off", CMD_LIVE_OFF),
        ("HUD Preview", "preview", CMD_LIVE_PREVIEW),
        ("Live Type", "commit_type", CMD_LIVE_COMMIT),
    ]
    .iter()
    .enumerate()
    {
        let x0 = pad + seg_pad + (i as i32) * seg3_w;
        let x1 = if i == 2 { MENU_W - pad - seg_pad } else { x0 + seg3_w };
        items.push(MenuItemDef {
            rect: RECT { left: x0, top: 269, right: x1, bottom: 297 },
            label: (*lbl).into(),
            sublabel: String::new(),
            cmd: *cmd,
            active: snap.live_mode == *mode,
            accent: Rgba::from_bgr_u32(COLOR_PURPLE, 255),
            kind: ItemKind::Segment,
            close_on_click: false,
        });
    }

    // 5. Unified macOS Preferences Card (card y = 328..444, 4 rows of 29px)
    let toggles = [
        ("Pin Floating HUD", CMD_PIN_HUD, snap.pinned, COLOR_EMERALD),
        ("Always-Warm Mic (350ms)", CMD_TOGGLE_WARM_MIC, snap.warm_mic, COLOR_EMERALD),
        ("Instant Ghost Paste (Ctrl+V)", CMD_TOGGLE_GHOST_PASTE, snap.ghost_paste, COLOR_SKY),
        ("Pause Global Hotkeys", CMD_PAUSE, snap.paused, COLOR_AMBER),
    ];
    for (i, (lbl, cmd, active, accent)) in toggles.iter().enumerate() {
        let y0 = 328 + (i as i32) * 29;
        items.push(MenuItemDef {
            rect: RECT { left: pad, top: y0, right: MENU_W - pad, bottom: y0 + 29 },
            label: (*lbl).into(),
            sublabel: String::new(),
            cmd: *cmd,
            active: *active,
            accent: Rgba::from_bgr_u32(*accent, 255),
            kind: ItemKind::ToggleRow,
            close_on_click: false,
        });
    }

    // 6. Clean 2-column Utilities Grid (y = 456..546, 4 rows of 22px + 4px gap)
    let grid: [(&str, usize, ItemKind); 8] = [
        ("Copy Last Output", CMD_COPY_LAST_OUT, ItemKind::UtilityTile),
        ("Offline Stats & Privacy", CMD_STATS, ItemKind::UtilityTile),
        ("Open daemon.log", CMD_DIAG_OPEN_LOG, ItemKind::UtilityTile),
        ("Open Data Folder", CMD_DIAG_OPEN_DIR, ItemKind::UtilityTile),
        ("Edit config.local.json", CMD_OPEN_CONFIG, ItemKind::UtilityTile),
        ("Reload Config", CMD_RELOAD_CONFIG, ItemKind::UtilityTile),
        ("Check GroqWhisper", CMD_COEXIST_CHECK, ItemKind::UtilityTile),
        ("Exit LocalWhisper", CMD_EXIT, ItemKind::DangerTile),
    ];
    for (idx, (lbl, cmd, kind)) in grid.iter().enumerate() {
        let row = (idx / 2) as i32;
        let col = (idx % 2) as i32;
        let x0 = pad + col * (half_w + 10);
        let x1 = if col == 1 { MENU_W - pad } else { x0 + half_w };
        let y0 = 456 + row * 24;
        items.push(MenuItemDef {
            rect: RECT { left: x0, top: y0, right: x1, bottom: y0 + 21 },
            label: (*lbl).into(),
            sublabel: String::new(),
            cmd: *cmd,
            active: false,
            accent: Rgba::from_bgr_u32(
                if *kind == ItemKind::DangerTile { COLOR_RED } else { COLOR_SKY },
                255,
            ),
            kind: *kind,
            close_on_click: true,
        });
    }

    // 7. Bottom Verified Updater Capsule (y = 556..584)
    items.push(MenuItemDef {
        rect: RECT { left: pad, top: 556, right: MENU_W - pad, bottom: 584 },
        label: "Check & Update to Latest Release".into(),
        sublabel: "SHA-256".into(),
        cmd: CMD_CHECK_UPDATE,
        active: false,
        accent: Rgba::from_bgr_u32(COLOR_EMERALD, 255),
        kind: ItemKind::UpdateBar,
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
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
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
            PCWSTR(wide_z("LocalWhisper Control Center").as_ptr()),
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

    // Native Windows 11 rounded corners + elevation shadow + Acrylic glass blur
    enable_win11_glass(hwnd, 244);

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

    let mut x = pt.x - MENU_W / 2;
    let mut y = if pt.y + MENU_H + 14 <= wa.bottom {
        pt.y + 12
    } else {
        pt.y - MENU_H - 12
    };
    x = x.clamp(wa.left + 10, (wa.right - MENU_W - 10).max(wa.left + 10));
    y = y.clamp(wa.top + 10, (wa.bottom - MENU_H - 10).max(wa.top + 10));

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
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == 1 {
                let cur_id = if MENU_HOVER_IDX.load(Ordering::Relaxed) >= 0 {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                unsafe {
                    if let Ok(hcur) = LoadCursorW(None, cur_id) {
                        SetCursor(hcur);
                    }
                }
                return LRESULT(1);
            }
        }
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
                    let cur_id = if found >= 0 { IDC_HAND } else { IDC_ARROW };
                    if let Ok(hcur) = LoadCursorW(None, cur_id) {
                        SetCursor(hcur);
                    }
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
                        let menu_raw = hwnd.0 as usize;
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(30));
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

            if let Some(mut cv) = GlassCanvas::new(hdc, w, h) {
                // 1. Deep Apple-grade frosted obsidian vertical gradient + subtle ambient glows
                cv.fill_vertical_gradient(Rgba::rgb(20, 25, 36), Rgba::rgb(11, 14, 21));
                cv.fill_radial_glow(64.0, 24.0, 150.0, Rgba::new(56, 189, 248, 22));
                cv.fill_radial_glow(w as f32 - 58.0, 24.0, 120.0, Rgba::new(16, 185, 129, 20));

                // Subtle 1px inner glass specular border
                cv.stroke_rounded_rect(
                    0.5,
                    0.5,
                    w as f32 - 1.0,
                    h as f32 - 1.0,
                    10.0,
                    1.0,
                    Rgba::new(255, 255, 255, 26),
                );
                cv.draw_hline(12, w - 12, 1, Rgba::new(255, 255, 255, 38));

                // Fonts
                let f_title = make_ui_font(16, FW_SEMIBOLD.0 as i32);
                let f_sub = make_ui_font(11, FW_NORMAL.0 as i32);
                let f_sec = make_ui_font(10, FW_SEMIBOLD.0 as i32);
                let f_hero = make_ui_font(13, FW_SEMIBOLD.0 as i32);
                let f_seg = make_ui_font(12, FW_MEDIUM.0 as i32);
                let f_seg_active = make_ui_font(12, FW_SEMIBOLD.0 as i32);
                let f_row = make_ui_font(12, FW_NORMAL.0 as i32);

                // 2. Header: Title + Version/Build + Emerald "0 B External" capsule
                cv.draw_text(
                    "LocalWhisper",
                    RECT { left: 16, top: 10, right: 230, bottom: 32 },
                    f_title,
                    Rgba::rgb(248, 250, 252),
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                cv.draw_text(
                    &embedded::version_build_label(),
                    RECT { left: 16, top: 32, right: 242, bottom: 48 },
                    f_sub,
                    Rgba::rgb(138, 150, 170),
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );

                // Right-aligned emerald frosted capsule
                let bx = (w - 118) as f32;
                cv.fill_rounded_rect(bx, 16.0, 102.0, 24.0, 12.0, Rgba::new(16, 185, 129, 34));
                cv.stroke_rounded_rect(bx, 16.0, 102.0, 24.0, 12.0, 1.0, Rgba::new(52, 211, 153, 90));
                cv.fill_circle(bx + 12.0, 28.0, 3.2, Rgba::rgb(52, 211, 153));
                cv.draw_text(
                    "0 B External",
                    RECT { left: w - 102, top: 16, right: w - 20, bottom: 40 },
                    f_sub,
                    Rgba::rgb(110, 231, 183),
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );

                // Subtle header divider
                cv.draw_hline(16, w - 16, 54, Rgba::new(255, 255, 255, 16));

                // 3. Section Labels + Recessed Apple Segmented Control Tracks
                for (y, title) in [
                    (124, "LANGUAGE MODE"),
                    (186, "HINDI OUTPUT SCRIPT"),
                    (248, "LIVE STREAMING"),
                    (310, "PREFERENCES"),
                ] {
                    cv.draw_text(
                        title,
                        RECT { left: 18, top: y, right: w - 16, bottom: y + 14 },
                        f_sec,
                        Rgba::rgb(122, 134, 154),
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                }

                // Recessed dark tracks for the 3 segmented controls
                for track_y in [142.0f32, 204.0, 266.0] {
                    cv.fill_rounded_rect(16.0, track_y, (w - 32) as f32, 34.0, 10.0, Rgba::new(6, 8, 13, 185));
                    cv.stroke_rounded_rect(16.0, track_y, (w - 32) as f32, 34.0, 10.0, 1.0, Rgba::new(255, 255, 255, 16));
                }

                // Unified frosted macOS Preferences Card (y = 328..444)
                cv.fill_rounded_rect(16.0, 328.0, (w - 32) as f32, 116.0, 12.0, Rgba::new(255, 255, 255, 11));
                cv.stroke_rounded_rect(16.0, 328.0, (w - 32) as f32, 116.0, 12.0, 1.0, Rgba::new(255, 255, 255, 20));
                for div_y in [357, 386, 415] {
                    cv.draw_hline(28, w - 28, div_y, Rgba::new(255, 255, 255, 14));
                }

                // 4. Render all interactive items with analytic anti-aliasing
                for (idx, it) in items.iter().enumerate() {
                    let hovered = idx as i32 == hover_idx;
                    let r = it.rect;
                    let rx = r.left as f32;
                    let ry = r.top as f32;
                    let rw = (r.right - r.left) as f32;
                    let rh = (r.bottom - r.top) as f32;

                    match it.kind {
                        ItemKind::HeroAction => {
                            let top_a = if it.active { 78 } else if hovered { 54 } else { 32 };
                            let bot_a = if it.active { 42 } else if hovered { 28 } else { 14 };
                            cv.fill_rounded_rect_grad(
                                rx,
                                ry,
                                rw,
                                rh,
                                12.0,
                                it.accent.with_alpha(top_a),
                                it.accent.with_alpha(bot_a),
                            );
                            cv.stroke_rounded_rect(
                                rx,
                                ry,
                                rw,
                                rh,
                                12.0,
                                1.0,
                                it.accent.with_alpha(if it.active || hovered { 165 } else { 78 }),
                            );
                            // Glowing accent dot on the left of the hero tile
                            cv.fill_circle(rx + 16.0, ry + 18.0, 4.0, it.accent);
                            cv.draw_text(
                                &it.label,
                                RECT { left: r.left + 26, top: r.top + 8, right: r.right - 8, bottom: r.top + 28 },
                                f_hero,
                                Rgba::rgb(248, 250, 252),
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            );
                            cv.draw_text(
                                &it.sublabel,
                                RECT { left: r.left + 26, top: r.top + 27, right: r.right - 8, bottom: r.bottom - 6 },
                                f_sub,
                                Rgba::rgb(164, 176, 196),
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            );
                        }
                        ItemKind::Segment => {
                            if it.active {
                                // Elevated frosted-glass Apple thumb
                                cv.fill_rounded_rect_grad(
                                    rx,
                                    ry,
                                    rw,
                                    rh,
                                    8.0,
                                    Rgba::new(255, 255, 255, 36),
                                    Rgba::new(255, 255, 255, 20),
                                );
                                cv.stroke_rounded_rect(
                                    rx,
                                    ry,
                                    rw,
                                    rh,
                                    8.0,
                                    1.0,
                                    it.accent.with_alpha(150),
                                );
                            } else if hovered {
                                cv.fill_rounded_rect(rx, ry, rw, rh, 8.0, Rgba::new(255, 255, 255, 16));
                            }
                            cv.draw_text(
                                &it.label,
                                r,
                                if it.active { f_seg_active } else { f_seg },
                                if it.active {
                                    Rgba::rgb(255, 255, 255)
                                } else if hovered {
                                    Rgba::rgb(226, 232, 240)
                                } else {
                                    Rgba::rgb(148, 163, 184)
                                },
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            );
                        }
                        ItemKind::ToggleRow => {
                            if hovered {
                                cv.fill_rounded_rect(rx + 2.0, ry + 1.0, rw - 4.0, rh - 2.0, 8.0, Rgba::new(255, 255, 255, 14));
                            }
                            cv.draw_text(
                                &it.label,
                                RECT { left: r.left + 12, top: r.top, right: r.right - 54, bottom: r.bottom },
                                f_row,
                                if hovered { Rgba::rgb(255, 255, 255) } else { Rgba::rgb(220, 228, 240) },
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            );

                            // Smooth anti-aliased iOS / macOS capsule toggle switch
                            let sw_w = 34.0f32;
                            let sw_h = 18.0f32;
                            let sw_x = r.right as f32 - sw_w - 12.0;
                            let sw_y = ry + (rh - sw_h) * 0.5;
                            let track_col = if it.active {
                                it.accent.with_alpha(235)
                            } else {
                                Rgba::new(255, 255, 255, 34)
                            };
                            cv.fill_rounded_rect(sw_x, sw_y, sw_w, sw_h, sw_h * 0.5, track_col);
                            if !it.active {
                                cv.stroke_rounded_rect(sw_x, sw_y, sw_w, sw_h, sw_h * 0.5, 1.0, Rgba::new(255, 255, 255, 32));
                            }
                            let knob_r = 7.0f32;
                            let knob_cx = if it.active {
                                sw_x + sw_w - knob_r - 2.0
                            } else {
                                sw_x + knob_r + 2.0
                            };
                            let knob_cy = sw_y + sw_h * 0.5;
                            // Soft knob elevation shadow + crisp white knob
                            cv.fill_circle(knob_cx, knob_cy + 1.0, knob_r + 0.5, Rgba::new(0, 0, 0, 90));
                            cv.fill_circle(knob_cx, knob_cy, knob_r, Rgba::rgb(255, 255, 255));
                        }
                        ItemKind::UtilityTile => {
                            let fill = if hovered {
                                Rgba::new(255, 255, 255, 26)
                            } else {
                                Rgba::new(255, 255, 255, 10)
                            };
                            cv.fill_rounded_rect(rx, ry, rw, rh, 7.0, fill);
                            if hovered {
                                cv.stroke_rounded_rect(rx, ry, rw, rh, 7.0, 1.0, Rgba::new(255, 255, 255, 38));
                            }
                            cv.draw_text(
                                &it.label,
                                r,
                                f_sub,
                                if hovered { Rgba::rgb(255, 255, 255) } else { Rgba::rgb(196, 206, 222) },
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            );
                        }
                        ItemKind::DangerTile => {
                            let fill = if hovered {
                                Rgba::new(239, 68, 68, 64)
                            } else {
                                Rgba::new(239, 68, 68, 28)
                            };
                            cv.fill_rounded_rect(rx, ry, rw, rh, 7.0, fill);
                            cv.stroke_rounded_rect(
                                rx,
                                ry,
                                rw,
                                rh,
                                7.0,
                                1.0,
                                Rgba::new(248, 113, 113, if hovered { 150 } else { 64 }),
                            );
                            cv.draw_text(
                                &it.label,
                                r,
                                f_sub,
                                if hovered { Rgba::rgb(255, 255, 255) } else { Rgba::rgb(252, 165, 165) },
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            );
                        }
                        ItemKind::UpdateBar => {
                            cv.fill_rounded_rect_grad(
                                rx,
                                ry,
                                rw,
                                rh,
                                10.0,
                                Rgba::new(16, 185, 129, if hovered { 72 } else { 40 }),
                                Rgba::new(16, 185, 129, if hovered { 42 } else { 20 }),
                            );
                            cv.stroke_rounded_rect(
                                rx,
                                ry,
                                rw,
                                rh,
                                10.0,
                                1.0,
                                Rgba::new(52, 211, 153, if hovered { 180 } else { 96 }),
                            );
                            cv.draw_text(
                                &it.label,
                                r,
                                f_seg_active,
                                Rgba::rgb(167, 243, 208),
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                            );
                        }
                    }
                }

                cv.blit_to(hdc);

                unsafe {
                    let _ = DeleteObject(f_title);
                    let _ = DeleteObject(f_sub);
                    let _ = DeleteObject(f_sec);
                    let _ = DeleteObject(f_hero);
                    let _ = DeleteObject(f_seg);
                    let _ = DeleteObject(f_seg_active);
                    let _ = DeleteObject(f_row);
                }
            }
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
