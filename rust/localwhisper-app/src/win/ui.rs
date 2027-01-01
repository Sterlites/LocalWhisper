use crate::embedded;
use crate::win::hotkey::{
    GlobalHotkeyHook, WM_LW_HOTKEY_CANCEL, WM_LW_HOTKEY_NORMAL, WM_LW_HOTKEY_PROMPT,
};
use crate::win::{
    coexistence, current_process_ram_mb, delivery, handle_stop_and_transcribe, load_formatter,
    load_glossary, save_config_local, start_recording_session, AppState,
};
use localwhisper_core::coexistence::{
    ConflictAction, ConflictChoice, ConflictEvaluationInput, ConflictStateMachine,
};
use localwhisper_core::hotkey::HotkeySpec;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use crate::win::glass_canvas::{enable_win11_glass, make_ui_font, GlassCanvas, Rgba};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateBitmap, DeleteObject, EndPaint, InvalidateRect, DT_CENTER, DT_END_ELLIPSIS,
    DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
    DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowRect,
    IsWindowVisible, KillTimer, LoadIconW, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassW, SetTimer, SetWindowPos, ShowWindow,
    TranslateMessage, CS_DBLCLKS, CW_USEDEFAULT, HICON, HWND_TOPMOST, ICONINFO, IDI_APPLICATION,
    IDNO, IDYES, MA_NOACTIVATE, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK,
    MB_YESNOCANCEL, MSG, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNORMAL,
    SW_SHOWNOACTIVATE, WM_APP, WM_COMMAND, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

pub const COLOR_EMERALD: u32 = 0x0081B910; // RGB(16, 185, 129) in BGR
pub const COLOR_RED: u32 = 0x004444EF;     // RGB(239, 68, 68)
pub const COLOR_SKY: u32 = 0x00F8BD38;     // RGB(56, 189, 248)
pub const COLOR_PURPLE: u32 = 0x00F755A8;  // RGB(168, 85, 247)
pub const COLOR_AMBER: u32 = 0x000B9EF5;   // RGB(245, 158, 11)

const WM_TRAY_ICON: u32 = WM_APP + 1;
const WM_LW_HIDE_HUD_LATER: u32 = WM_APP + 2;
const TIMER_REC_HUD: usize = 1;
const TIMER_COEXIST: usize = 2;
const TIMER_HIDE_HUD: usize = 3;

// Tray menu command IDs
pub(crate) const CMD_DICTATE_NORMAL: usize = 1000;
pub(crate) const CMD_DICTATE_PROMPT: usize = 999;
pub(crate) const CMD_LANG_HINGLISH: usize = 1001;
pub(crate) const CMD_LANG_EN: usize = 1002;
pub(crate) const CMD_LANG_HI: usize = 1003;
pub(crate) const CMD_LANG_AUTO: usize = 1004;
pub(crate) const CMD_SCRIPT_DEV: usize = 1010;
pub(crate) const CMD_SCRIPT_LATIN: usize = 1011;
pub(crate) const CMD_LIVE_OFF: usize = 1020;
pub(crate) const CMD_LIVE_PREVIEW: usize = 1021;
pub(crate) const CMD_LIVE_COMMIT: usize = 1022;
pub(crate) const CMD_LIVE_LANG_AUTO: usize = 1025;
pub(crate) const CMD_LIVE_LANG_EN: usize = 1026;
pub(crate) const CMD_LIVE_LANG_HI: usize = 1027;
pub(crate) const CMD_COPY_LAST_OUT: usize = 1028;
pub(crate) const CMD_COPY_LAST_RAW: usize = 1029;
pub(crate) const CMD_TOGGLE_WARM_MIC: usize = 1030;
pub(crate) const CMD_TOGGLE_GHOST_PASTE: usize = 1031;
pub(crate) const CMD_TOGGLE_SAVE_WAV: usize = 1032;
pub(crate) const CMD_TOGGLE_HALLUC: usize = 1033;
pub(crate) const CMD_TOGGLE_PROMPT_TMPL: usize = 1034;
pub(crate) const CMD_TOGGLE_SAVE_WINV: usize = 1035;
pub(crate) const CMD_TOGGLE_WARM_BOTH: usize = 1036;
pub(crate) const CMD_BEAM_BASE: usize = 1100;   // 1101..=1104
pub(crate) const CMD_THREAD_BASE: usize = 1110; // 1111..=1118
pub(crate) const CMD_PAD_100: usize = 1121;
pub(crate) const CMD_PAD_200: usize = 1122;
pub(crate) const CMD_PAD_250: usize = 1123;
pub(crate) const CMD_PAD_400: usize = 1124;
pub(crate) const CMD_PAD_600: usize = 1125;
pub(crate) const CMD_STATS: usize = 1040;
pub(crate) const CMD_COEXIST_CHECK: usize = 1041;
pub(crate) const CMD_COEXIST_TAKEOVER: usize = 1042;
pub(crate) const CMD_COEXIST_DETECT: usize = 1043;
pub(crate) const CMD_COEXIST_AUTOPAUSE: usize = 1044;
pub(crate) const CMD_COEXIST_AUTORESUME: usize = 1045;
pub(crate) const CMD_CONFLICT_ASK: usize = 1046;
pub(crate) const CMD_CONFLICT_TAKEOVER: usize = 1047;
pub(crate) const CMD_CONFLICT_STANDBY: usize = 1048;
pub(crate) const CMD_CONFLICT_EXIT: usize = 1049;
pub(crate) const CMD_PAUSE: usize = 1050;
pub(crate) const CMD_PIN_HUD: usize = 1051;
pub(crate) const CMD_OPEN_CONFIG: usize = 1060;
pub(crate) const CMD_OPEN_GLOSSARY: usize = 1061;
pub(crate) const CMD_OPEN_TEMPLATES: usize = 1062;
pub(crate) const CMD_RELOAD_CONFIG: usize = 1063;
pub(crate) const CMD_DIAG_LAST_ERR: usize = 1070;
pub(crate) const CMD_DIAG_VERIFY: usize = 1071;
pub(crate) const CMD_DIAG_OPEN_LOG: usize = 1072;
pub(crate) const CMD_DIAG_OPEN_DIR: usize = 1073;
pub(crate) const CMD_DIAG_CLEAR_LOGS: usize = 1074;
pub(crate) const CMD_CHECK_UPDATE: usize = 1090;
pub(crate) const CMD_EXIT: usize = 1099;

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct HudVisualState {
    text: String,
    accent_bgr: u32,
    meter: f32,
    smooth_bars: [f32; 7],
    pulse_phase: f32,
    caption: String,
    lang_badge: &'static str,
    script_badge: &'static str,
    last_infer_ms: u64,
}

static HUD_VISUAL: Mutex<Option<HudVisualState>> = Mutex::new(None);
static TRAY_STATE: Mutex<Option<Arc<Mutex<AppState>>>> = Mutex::new(None);
static TRAY_HWND_GLOBAL: Mutex<isize> = Mutex::new(0);
static HUD_HWND_GLOBAL: Mutex<isize> = Mutex::new(0);
static CAP_HWND_GLOBAL: Mutex<isize> = Mutex::new(0);
static TRAY_ICON_GLOBAL: Mutex<isize> = Mutex::new(0);
static HUD_PINNED: AtomicBool = AtomicBool::new(false);
static HUD_HOVER_BTN: AtomicI32 = AtomicI32::new(-1);

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const PILL_W: i32 = 688;
const PILL_H: i32 = 48;
const CAP_W: i32 = 688;
const CAP_H: i32 = 54;

struct HudDragState {
    dragging: bool,
    offset_x: i32,
    offset_y: i32,
}

static HUD_DRAG: Mutex<HudDragState> = Mutex::new(HudDragState {
    dragging: false,
    offset_x: 0,
    offset_y: 0,
});

pub(crate) fn is_hud_pinned() -> bool {
    HUD_PINNED.load(Ordering::Relaxed)
}

fn clamp_hud_pos(x: i32, y: i32) -> (i32, i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(GetSystemMetrics(SM_CXSCREEN)).max(800);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(600);
        let cx = x.clamp(vx + 6, (vx + vw - PILL_W - 6).max(vx + 6));
        let cy = y.clamp(vy + 6, (vy + vh - PILL_H - 6).max(vy + 6));
        (cx, cy)
    }
}

fn move_hud_and_caption(x: i32, y: i32) {
    let (cx, cy) = clamp_hud_pos(x, y);
    let h_raw = HUD_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
    let c_raw = CAP_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
    unsafe {
        if h_raw != 0 {
            let _ = SetWindowPos(
                HWND(h_raw as *mut _),
                HWND_TOPMOST,
                cx,
                cy,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        if c_raw != 0 {
            let _ = SetWindowPos(
                HWND(c_raw as *mut _),
                HWND_TOPMOST,
                cx,
                cy + PILL_H + 8,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

fn lang_badge_label(mode: &str) -> &'static str {
    match mode {
        "en" => "English",
        "hi" => "Hindi",
        "auto_utterance" => "Auto",
        _ => "Hinglish",
    }
}

fn script_badge_label(script: &str) -> &'static str {
    if script.eq_ignore_ascii_case("devanagari") {
        "Deva"
    } else {
        "Latin"
    }
}

/// Programmatically builds a crisp 32x32 ARGB circular microphone/waveform badge HICON
/// so the Windows system tray never falls back to the generic IDI_APPLICATION white box.
fn create_tray_badge_icon(accent_bgr: u32) -> HICON {
    const W: i32 = 32;
    const H: i32 = 32;
    let ar = (accent_bgr & 0xFF) as u32;
    let ag = ((accent_bgr >> 8) & 0xFF) as u32;
    let ab = ((accent_bgr >> 16) & 0xFF) as u32;

    let mut pixels = vec![0u32; (W * H) as usize];
    let cx = 15.5f32;
    let cy = 15.5f32;

    for y in 0..H {
        for x in 0..W {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let px = if dist <= 14.8 {
                if dist >= 11.4 {
                    // Outer accent ring
                    (0xFFu32 << 24) | (ar << 16) | (ag << 8) | ab
                } else {
                    // Dark slate interior (#14161C)
                    (0xFFu32 << 24) | (0x14u32 << 16) | (0x16u32 << 8) | 0x1Cu32
                }
            } else {
                0x00000000
            };
            pixels[(y * W + x) as usize] = px;
        }
    }

    // Crisp 3-bar white waveform glyph centered in the badge
    let bars = [(9..=11, 13..=19), (14..=17, 9..=23), (20..=22, 13..=19)];
    let white = (0xFFu32 << 24) | (0xFAu32 << 16) | (0xF5u32 << 8) | 0xF2u32;
    for (xr, yr) in bars {
        for y in yr {
            for x in xr.clone() {
                pixels[(y * W + x) as usize] = white;
            }
        }
    }

    let mask = vec![0u8; (W * H / 8) as usize];
    unsafe {
        let hbm_color = CreateBitmap(W, H, 1, 32, Some(pixels.as_ptr() as *const _));
        let hbm_mask = CreateBitmap(W, H, 1, 1, Some(mask.as_ptr() as *const _));
        let info = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&info)
            .unwrap_or_else(|_| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
        icon
    }
}

fn update_tray_icon(tray_hwnd: HWND, accent_bgr: u32, tip_suffix: &str) {
    let new_icon = create_tray_badge_icon(accent_bgr);
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: tray_hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP,
        hIcon: new_icon,
        ..Default::default()
    };
    let tip = format!("LocalWhisper v{} (#{}) — {}", embedded::APP_VERSION, embedded::BUILD_NUMBER, tip_suffix);
    for (i, ch) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = ch;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
    if let Ok(mut g) = TRAY_ICON_GLOBAL.lock() {
        let old = *g;
        *g = new_icon.0 as isize;
        if old != 0 {
            unsafe {
                let _ = DestroyIcon(HICON(old as *mut _));
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct HudController {
    hud_hwnd: HWND,
    cap_hwnd: HWND,
}

unsafe impl Send for HudController {}
unsafe impl Sync for HudController {}

impl HudController {
    pub fn sync_badges(&self, language_mode: &str, hindi_script: &str, last_infer_ms: u64) {
        if let Ok(mut guard) = HUD_VISUAL.lock() {
            let lang_badge = lang_badge_label(language_mode);
            let script_badge = script_badge_label(hindi_script);
            if let Some(ref mut g) = *guard {
                g.lang_badge = lang_badge;
                g.script_badge = script_badge;
                if last_infer_ms > 0 {
                    g.last_infer_ms = last_infer_ms;
                }
            } else {
                *guard = Some(HudVisualState {
                    text: "LocalWhisper Ready  ·  Win+D".into(),
                    accent_bgr: COLOR_EMERALD,
                    meter: -1.0,
                    smooth_bars: [0.0; 7],
                    pulse_phase: 0.0,
                    caption: String::new(),
                    lang_badge,
                    script_badge,
                    last_infer_ms,
                });
            }
        }
        unsafe {
            let _ = InvalidateRect(self.hud_hwnd, None, false);
        }
    }

    pub fn show_status(&self, text: &str, accent_bgr: u32, meter: f32) {
        if let Ok(mut guard) = HUD_VISUAL.lock() {
            let (cap, lang_badge, script_badge, last_infer_ms, mut bars, mut phase) = guard
                .as_ref()
                .map(|g| {
                    (
                        g.caption.clone(),
                        g.lang_badge,
                        g.script_badge,
                        g.last_infer_ms,
                        g.smooth_bars,
                        g.pulse_phase,
                    )
                })
                .unwrap_or_else(|| (String::new(), "Hinglish", "Latin", 0, [0.0; 7], 0.0));

            phase = (phase + 0.24) % std::f32::consts::TAU;
            let weights = [0.36f32, 0.68, 0.92, 1.0, 0.88, 0.62, 0.34];
            for i in 0..7 {
                let target = if meter >= 0.0 {
                    let wave = 0.72 + 0.28 * (phase + i as f32 * 0.85).sin();
                    (meter * weights[i] * wave).clamp(0.06, 1.0)
                } else {
                    0.0
                };
                // Fast organic attack, silky exponential decay (Siri-style feel)
                let alpha = if target > bars[i] { 0.44 } else { 0.22 };
                bars[i] += (target - bars[i]) * alpha;
            }

            *guard = Some(HudVisualState {
                text: text.to_string(),
                accent_bgr,
                meter,
                smooth_bars: bars,
                pulse_phase: phase,
                caption: cap,
                lang_badge,
                script_badge,
                last_infer_ms,
            });
        }
        unsafe {
            if !IsWindowVisible(self.hud_hwnd).as_bool() {
                let _ = ShowWindow(self.hud_hwnd, SW_SHOWNOACTIVATE);
            }
            let _ = InvalidateRect(self.hud_hwnd, None, false);
        }
    }

    pub fn update_caption(&self, text: &str) {
        if let Ok(mut guard) = HUD_VISUAL.lock() {
            if let Some(ref mut g) = *guard {
                g.caption = text.to_string();
            }
        }
        unsafe {
            if !IsWindowVisible(self.cap_hwnd).as_bool() {
                let _ = ShowWindow(self.cap_hwnd, SW_SHOWNOACTIVATE);
            }
            let _ = InvalidateRect(self.cap_hwnd, None, false);
        }
    }

    pub fn hide_caption(&self) {
        unsafe {
            let _ = ShowWindow(self.cap_hwnd, SW_HIDE);
        }
    }

    pub fn hide_all(&self) {
        unsafe {
            let _ = ShowWindow(self.hud_hwnd, SW_HIDE);
            let _ = ShowWindow(self.cap_hwnd, SW_HIDE);
        }
    }
}

pub fn show_conflict_dialog(hotkey_normal: &str, hotkey_prompt: &str) -> ConflictChoice {
    let title = wide_z("LocalWhisper — Daemon Conflict Detected");
    let body = wide_z(&format!(
        "GroqWhisper is currently running and listening on {hotkey_normal} / {hotkey_prompt}.\n\n\
         YES: Use LocalWhisper (Stop GroqWhisper)\n\
         NO: Run LocalWhisper in Standby (Hotkeys Paused)\n\
         CANCEL: Keep GroqWhisper Running (Exit LocalWhisper)"
    ));
    let res = unsafe {
        MessageBoxW(
            HWND::default(),
            PCWSTR(body.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_YESNOCANCEL | MB_ICONWARNING,
        )
    };
    match res {
        IDYES => ConflictChoice::TakeOverStopOther,
        IDNO => ConflictChoice::RunStandbyPaused,
        _ => ConflictChoice::KeepOtherExitSelf,
    }
}

pub fn run_tray_loop(state: Arc<Mutex<AppState>>, running: Arc<AtomicBool>) {
    if let Ok(mut g) = TRAY_STATE.lock() {
        *g = Some(state.clone());
    }

    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let tray_cls = wide_z("LocalWhisperTrayHost");
    let hud_cls = wide_z("LocalWhisperHudPill");

    let wc_tray = WNDCLASSW {
        lpfnWndProc: Some(tray_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: PCWSTR(tray_cls.as_ptr()),
        ..Default::default()
    };
    let wc_hud = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(hud_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: PCWSTR(hud_cls.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc_tray);
        RegisterClassW(&wc_hud);
    }

    let tray_hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(tray_cls.as_ptr()),
            PCWSTR(wide_z("LocalWhisper").as_ptr()),
            WS_POPUP,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1,
            1,
            HWND::default(),
            None,
            hinst,
            None,
        )
    }
    .unwrap_or_default();

    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let (saved_x, saved_y) = state
        .lock()
        .ok()
        .map(|st| (st.config.hud_x, st.config.hud_y))
        .unwrap_or((None, None));
    let (init_x, init_y) = clamp_hud_pos(
        saved_x.unwrap_or((screen_w - PILL_W) / 2),
        saved_y.unwrap_or(18),
    );

    let hud_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            PCWSTR(hud_cls.as_ptr()),
            PCWSTR(wide_z("LocalWhisper HUD").as_ptr()),
            WS_POPUP,
            init_x,
            init_y,
            PILL_W,
            PILL_H,
            HWND::default(),
            None,
            hinst,
            None,
        )
    }
    .unwrap_or_default();

    let cap_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            PCWSTR(hud_cls.as_ptr()),
            PCWSTR(wide_z("LocalWhisper Caption").as_ptr()),
            WS_POPUP,
            init_x,
            init_y + PILL_H + 8,
            CAP_W,
            CAP_H,
            HWND::default(),
            None,
            hinst,
            None,
        )
    }
    .unwrap_or_default();

    // Native Windows 11 hardware rounded corners, elevation drop shadow, and Acrylic frosted glass
    enable_win11_glass(hud_hwnd, 244);
    enable_win11_glass(cap_hwnd, 240);

    if let Ok(mut g) = TRAY_HWND_GLOBAL.lock() {
        *g = tray_hwnd.0 as isize;
    }
    if let Ok(mut g) = HUD_HWND_GLOBAL.lock() {
        *g = hud_hwnd.0 as isize;
    }
    if let Ok(mut g) = CAP_HWND_GLOBAL.lock() {
        *g = cap_hwnd.0 as isize;
    }

    let (normal_spec, prompt_spec, poll_ms, start_paused, init_lang, init_script) = {
        let st = state.lock().unwrap();
        (
            HotkeySpec::parse(&st.config.hotkey_normal),
            HotkeySpec::parse(&st.config.hotkey_prompt),
            st.config.coexistence.poll_interval_ms as u32,
            st.paused,
            st.config.language_mode.clone(),
            st.config.hindi_script.clone(),
        )
    };
    HudController { hud_hwnd, cap_hwnd }.sync_badges(&init_lang, &init_script, 0);

    // Add system tray icon with custom 32x32 ARGB badge
    let init_color = if start_paused { COLOR_AMBER } else { COLOR_EMERALD };
    let init_icon = create_tray_badge_icon(init_color);
    if let Ok(mut g) = TRAY_ICON_GLOBAL.lock() {
        *g = init_icon.0 as isize;
    }
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: tray_hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: init_icon,
        ..Default::default()
    };
    let tip = format!(
        "LocalWhisper v{} (#{}) — {}",
        embedded::APP_VERSION,
        embedded::BUILD_NUMBER,
        if start_paused { "Paused" } else { "100% Offline Ready" }
    );
    for (i, ch) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = ch;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }

    GlobalHotkeyHook::set_paused(start_paused);
    let _hook = GlobalHotkeyHook::install(tray_hwnd, normal_spec, prompt_spec);
    if let Ok(st) = state.lock() {
        st.logs.log_daemon(&format!(
            "HOTKEY_HOOK ok={} paused={} normal={} prompt={}",
            _hook.is_some(),
            start_paused,
            st.config.hotkey_normal,
            st.config.hotkey_prompt
        ));
    }

    unsafe {
        SetTimer(tray_hwnd, TIMER_COEXIST, poll_ms.max(1000), None);
    }

    let mut msg = MSG::default();
    while running.load(Ordering::Relaxed) {
        let ok = unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) };
        if !ok.as_bool() {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        let _ = KillTimer(tray_hwnd, TIMER_REC_HUD);
        let _ = KillTimer(tray_hwnd, TIMER_COEXIST);
        let _ = KillTimer(tray_hwnd, TIMER_HIDE_HUD);
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        if let Ok(mut g) = TRAY_ICON_GLOBAL.lock() {
            if *g != 0 {
                let _ = DestroyIcon(HICON(*g as *mut _));
                *g = 0;
            }
        }
        let _ = DestroyWindow(cap_hwnd);
        let _ = DestroyWindow(hud_hwnd);
        let _ = DestroyWindow(tray_hwnd);
    }
}

fn current_hud() -> HudController {
    let h = HUD_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
    let c = CAP_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
    HudController {
        hud_hwnd: HWND(h as *mut _),
        cap_hwnd: HWND(c as *mut _),
    }
}

fn shell_open(path: &std::path::Path) {
    let op = wide_z("open");
    let target = wide_z(&path.to_string_lossy());
    unsafe {
        ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn show_tray_context_menu(hwnd: HWND) {
    let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) else {
        return;
    };
    crate::win::glass_menu::show_glass_menu(hwnd, state);
}

fn trigger_dictation_toggle(hwnd: HWND, prompt_mode: bool) {
    let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) else {
        return;
    };
    let hud = current_hud();
    let is_rec = state.lock().map(|s| s.recording).unwrap_or(false);
    if !is_rec {
        unsafe { let _ = KillTimer(hwnd, TIMER_HIDE_HUD); }
        if start_recording_session(&state, &hud, prompt_mode) {
            GlobalHotkeyHook::set_recording(true);
            let col = if prompt_mode { COLOR_PURPLE } else { COLOR_RED };
            let lbl = if prompt_mode { "TEMPLATE REC  00:00" } else { "REC  00:00" };
            update_tray_icon(hwnd, col, if prompt_mode { "Recording Template..." } else { "Recording..." });
            hud.show_status(lbl, col, 0.1);
            unsafe { SetTimer(hwnd, TIMER_REC_HUD, 33, None); }
        } else {
            unsafe { SetTimer(hwnd, TIMER_HIDE_HUD, 2600, None); }
        }
    } else {
        GlobalHotkeyHook::set_recording(false);
        unsafe { let _ = KillTimer(hwnd, TIMER_REC_HUD); }
        let st_clone = state.clone();
        let tray_raw = hwnd.0 as usize;
        std::thread::spawn(move || {
            handle_stop_and_transcribe(st_clone, &hud);
            unsafe {
                let _ = PostMessageW(
                    HWND(tray_raw as *mut core::ffi::c_void),
                    WM_LW_HIDE_HUD_LATER,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_ICON => {
            let ev = lparam.0 as u32;
            if ev == WM_RBUTTONUP || ev == WM_LBUTTONUP {
                show_tray_context_menu(hwnd);
            }
            return LRESULT(0);
        }
        WM_LW_HIDE_HUD_LATER => {
            let paused = TRAY_STATE
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .and_then(|s| s.lock().ok().map(|st| st.paused))
                .unwrap_or(false);
            update_tray_icon(
                hwnd,
                if paused { COLOR_AMBER } else { COLOR_EMERALD },
                if paused { "Paused" } else { "100% Offline Ready" },
            );
            unsafe { SetTimer(hwnd, TIMER_HIDE_HUD, 2400, None); }
            return LRESULT(0);
        }
        WM_LW_HOTKEY_NORMAL | WM_LW_HOTKEY_PROMPT => {
            trigger_dictation_toggle(hwnd, msg == WM_LW_HOTKEY_PROMPT);
            return LRESULT(0);
        }
        WM_LW_HOTKEY_CANCEL => {
            if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                let (rec_opt, worker, paused) = if let Ok(mut st) = state.lock() {
                    st.recording = false;
                    st.logs.log_daemon("REC_CANCEL");
                    (Some(st.recorder.clone()), st.live_worker.take(), st.paused)
                } else {
                    (None, None, false)
                };
                if let Some(rec) = rec_opt {
                    if let Ok(mut r) = rec.lock() {
                        r.cancel_recording();
                    }
                }
                if let Some(h) = worker {
                    let _ = h.join();
                }
                GlobalHotkeyHook::set_recording(false);
                unsafe { let _ = KillTimer(hwnd, TIMER_REC_HUD); }
                update_tray_icon(
                    hwnd,
                    if paused { COLOR_AMBER } else { COLOR_EMERALD },
                    if paused { "Paused" } else { "100% Offline Ready" },
                );
                if HUD_PINNED.load(Ordering::Relaxed) {
                    current_hud().hide_caption();
                    current_hud().show_status("LocalWhisper Ready  (Win+D)", COLOR_EMERALD, -1.0);
                } else {
                    current_hud().hide_all();
                }
            }
            return LRESULT(0);
        }
        WM_TIMER => {
            let tid = wparam.0;
            if tid == TIMER_REC_HUD {
                if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                    let snap = state.try_lock().ok().and_then(|st| {
                        if st.recording {
                            let secs = st.rec_start.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                            let prefix = if st.prompt_mode { "TEMPLATE REC" } else { "REC" };
                            let col = if st.prompt_mode { COLOR_PURPLE } else { COLOR_RED };
                            let txt = format!(
                                "{prefix}  {:02}:{:02}  ({} stop | Esc cancel)",
                                secs / 60,
                                secs % 60,
                                st.config.hotkey_normal
                            );
                            Some((txt, col, st.recorder.clone()))
                        } else {
                            None
                        }
                    });
                    if let Some((txt, col, rec)) = snap {
                        let level = rec.try_lock().map(|r| r.audio_level()).unwrap_or(0.0);
                        current_hud().show_status(&txt, col, level);
                    }
                }
            } else if tid == TIMER_HIDE_HUD {
                unsafe { let _ = KillTimer(hwnd, TIMER_HIDE_HUD); }
                if HUD_PINNED.load(Ordering::Relaxed) {
                    current_hud().hide_caption();
                    current_hud().show_status("LocalWhisper Ready  (Win+D)", COLOR_EMERALD, -1.0);
                } else {
                    current_hud().hide_all();
                }
            } else if tid == TIMER_COEXIST {
                if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                    let auto_paused = if let Ok(mut st) = state.try_lock() {
                        let other = st.config.coexistence.detect_groq_whisper
                            && coexistence::is_groq_whisper_mutex_present();
                        let action = ConflictStateMachine::evaluate(&ConflictEvaluationInput {
                            other_daemon_running: other,
                            was_other_daemon_running: st.was_other_daemon_running,
                            is_startup: false,
                            self_paused: st.paused,
                            detect_enabled: st.config.coexistence.detect_groq_whisper,
                            auto_pause_on_conflict: st.config.coexistence.auto_pause_on_conflict,
                            auto_resume_when_other_exits: st.config.coexistence.auto_resume_when_other_exits,
                            on_startup_conflict_policy: st.config.coexistence.on_startup_conflict.clone(),
                        });
                        st.was_other_daemon_running = other;
                        if action == ConflictAction::AutoPauseAndNotify {
                            st.paused = true;
                            GlobalHotkeyHook::set_paused(true);
                            st.logs.log_daemon("COEXISTENCE_AUTO_PAUSED");
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if auto_paused {
                        update_tray_icon(hwnd, COLOR_AMBER, "Paused (GroqWhisper active)");
                    }
                }
            }
            return LRESULT(0);
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                match cmd {
                    CMD_DICTATE_NORMAL => trigger_dictation_toggle(hwnd, false),
                    CMD_DICTATE_PROMPT => trigger_dictation_toggle(hwnd, true),
                    CMD_LANG_HINGLISH | CMD_LANG_EN | CMD_LANG_HI | CMD_LANG_AUTO => {
                        let badges = if let Ok(mut st) = state.lock() {
                            st.config.language_mode = match cmd {
                                CMD_LANG_EN => "en",
                                CMD_LANG_HI => "hi",
                                CMD_LANG_AUTO => "auto_utterance",
                                _ => "hinglish_auto",
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                            st.logs.log_daemon(&format!("MODE_CHANGE source=tray lang_mode={}", st.config.language_mode));
                            Some((st.config.language_mode.clone(), st.config.hindi_script.clone()))
                        } else {
                            None
                        };
                        if let Some((lang, script)) = badges {
                            current_hud().sync_badges(&lang, &script, 0);
                        }
                    }
                    CMD_SCRIPT_DEV | CMD_SCRIPT_LATIN => {
                        let badges = if let Ok(mut st) = state.lock() {
                            st.config.hindi_script =
                                if cmd == CMD_SCRIPT_LATIN { "latin" } else { "devanagari" }.into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                            st.logs.log_daemon(&format!("SCRIPT_CHANGE source=tray hindi_script={}", st.config.hindi_script));
                            Some((st.config.language_mode.clone(), st.config.hindi_script.clone()))
                        } else {
                            None
                        };
                        if let Some((lang, script)) = badges {
                            current_hud().sync_badges(&lang, &script, 0);
                        }
                    }
                    CMD_LIVE_OFF | CMD_LIVE_PREVIEW | CMD_LIVE_COMMIT => {
                        if let Ok(mut st) = state.lock() {
                            st.config.asr.live_mode = match cmd {
                                CMD_LIVE_PREVIEW => "preview",
                                CMD_LIVE_COMMIT => "commit_type",
                                _ => "off",
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_LIVE_LANG_AUTO | CMD_LIVE_LANG_EN | CMD_LIVE_LANG_HI => {
                        if let Ok(mut st) = state.lock() {
                            st.config.asr.live_language = match cmd {
                                CMD_LIVE_LANG_EN => "en",
                                CMD_LIVE_LANG_HI => "hi",
                                _ => "auto",
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_COPY_LAST_OUT | CMD_COPY_LAST_RAW => {
                        if let Ok(st) = state.lock() {
                            let text = if cmd == CMD_COPY_LAST_RAW {
                                &st.last_raw
                            } else {
                                &st.last_output
                            };
                            if !text.is_empty() {
                                let _ = delivery::try_set_local_clipboard_text(text, true);
                                current_hud().show_status("Copied to clipboard", COLOR_EMERALD, -1.0);
                                unsafe { SetTimer(hwnd, TIMER_HIDE_HUD, 1400, None); }
                            }
                        }
                    }
                    CMD_TOGGLE_WARM_MIC => {
                        let rec_task = if let Ok(mut st) = state.lock() {
                            st.config.audio.always_warm_mic = !st.config.audio.always_warm_mic;
                            let warm = st.config.audio.always_warm_mic && !st.paused;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                            st.logs.log_daemon(&format!("MIC_WARM_TOGGLE enabled={warm}"));
                            Some((st.recorder.clone(), warm))
                        } else {
                            None
                        };
                        if let Some((rec, warm)) = rec_task {
                            if let Ok(mut r) = rec.lock() {
                                let _ = r.set_keep_warm(warm);
                            }
                        }
                    }
                    CMD_TOGGLE_GHOST_PASTE => {
                        if let Ok(mut st) = state.lock() {
                            st.config.delivery.use_ghost_paste = !st.config.delivery.use_ghost_paste;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_TOGGLE_SAVE_WAV => {
                        if let Ok(mut st) = state.lock() {
                            st.config.audio.save_last_wav = !st.config.audio.save_last_wav;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_TOGGLE_HALLUC => {
                        if let Ok(mut st) = state.lock() {
                            st.config.asr.silence_hallucination_filter = !st.config.asr.silence_hallucination_filter;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_TOGGLE_PROMPT_TMPL => {
                        if let Ok(mut st) = state.lock() {
                            st.config.prompt_template.enabled = !st.config.prompt_template.enabled;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_TOGGLE_SAVE_WINV => {
                        if let Ok(mut st) = state.lock() {
                            st.config.prompt_template.save_raw_to_winv = !st.config.prompt_template.save_raw_to_winv;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_TOGGLE_WARM_BOTH => {
                        if let Ok(mut st) = state.lock() {
                            st.config.asr.keep_both_packs_warm = !st.config.asr.keep_both_packs_warm;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    c if (CMD_BEAM_BASE + 1..=CMD_BEAM_BASE + 4).contains(&c) => {
                        if let Ok(mut st) = state.lock() {
                            st.config.asr.beam_size = (c - CMD_BEAM_BASE) as u32;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    c if (CMD_THREAD_BASE + 1..=CMD_THREAD_BASE + 8).contains(&c) => {
                        if let Ok(mut st) = state.lock() {
                            st.config.asr.num_threads = c - CMD_THREAD_BASE;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_PAD_100 | CMD_PAD_200 | CMD_PAD_250 | CMD_PAD_400 | CMD_PAD_600 => {
                        if let Ok(mut st) = state.lock() {
                            st.config.asr.pad_ms = match cmd {
                                CMD_PAD_100 => 100,
                                CMD_PAD_200 => 200,
                                CMD_PAD_400 => 400,
                                CMD_PAD_600 => 600,
                                _ => 250,
                            };
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_OPEN_CONFIG => {
                        let path_opt = state.lock().ok().map(|mut st| {
                            let dir = st.data_dir.clone();
                            let cfg_path = dir.join("config.local.json");
                            if !cfg_path.exists() {
                                save_config_local(&mut st.config, &dir);
                            }
                            cfg_path
                        });
                        if let Some(cfg_path) = path_opt {
                            shell_open(&cfg_path);
                        }
                    }
                    CMD_OPEN_GLOSSARY => {
                        let path_opt = state.lock().ok().map(|st| {
                            let gpath = st.data_dir.join("glossary.txt");
                            if !gpath.exists() {
                                let _ = std::fs::write(&gpath, embedded::DEFAULT_GLOSSARY_TXT);
                            }
                            gpath
                        });
                        if let Some(gpath) = path_opt {
                            shell_open(&gpath);
                        }
                    }
                    CMD_OPEN_TEMPLATES => {
                        let path_opt = state.lock().ok().map(|st| {
                            let pdir = st.data_dir.join("prompts");
                            let _ = std::fs::create_dir_all(&pdir);
                            let tpath = pdir.join("offline_templates.md");
                            if !tpath.exists() {
                                let _ = std::fs::write(&tpath, embedded::DEFAULT_OFFLINE_TEMPLATES_MD);
                            }
                            tpath
                        });
                        if let Some(tpath) = path_opt {
                            shell_open(&tpath);
                        }
                    }
                    CMD_RELOAD_CONFIG => {
                        let badges = if let Ok(mut st) = state.lock() {
                            let dir = st.data_dir.clone();
                            st.config = crate::win::load_config(&dir);
                            st.glossary = load_glossary(&dir);
                            st.formatter = load_formatter(&dir);
                            st.logs.log_daemon("CONFIG_RELOADED");
                            Some((st.config.language_mode.clone(), st.config.hindi_script.clone()))
                        } else {
                            None
                        };
                        if let Some((lang, script)) = badges {
                            current_hud().sync_badges(&lang, &script, 0);
                        }
                        current_hud().show_status("Config & glossary reloaded", COLOR_EMERALD, -1.0);
                        unsafe { SetTimer(hwnd, TIMER_HIDE_HUD, 1600, None); }
                    }
                    CMD_COEXIST_TAKEOVER => {
                        if let Ok(mut st) = state.lock() {
                            let stopped = coexistence::stop_groq_whisper_and_wait(&st.logs, 3500);
                            if stopped {
                                st.paused = false;
                                GlobalHotkeyHook::set_paused(false);
                                current_hud().show_status("Took over Win+D from GroqWhisper", COLOR_EMERALD, -1.0);
                            } else {
                                current_hud().show_status("GroqWhisper still active", COLOR_AMBER, -1.0);
                            }
                            unsafe { SetTimer(hwnd, TIMER_HIDE_HUD, 2000, None); }
                        }
                    }
                    CMD_COEXIST_CHECK => {
                        let present = coexistence::is_groq_whisper_mutex_present();
                        let msg = if present {
                            "GroqWhisper is currently running on this PC."
                        } else {
                            "No sibling GroqWhisper daemon detected."
                        };
                        unsafe {
                            MessageBoxW(
                                hwnd,
                                PCWSTR(wide_z(msg).as_ptr()),
                                PCWSTR(wide_z("Daemon Coexistence").as_ptr()),
                                MB_OK | MB_ICONINFORMATION,
                            );
                        }
                    }
                    CMD_COEXIST_DETECT => {
                        if let Ok(mut st) = state.lock() {
                            st.config.coexistence.detect_groq_whisper = !st.config.coexistence.detect_groq_whisper;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_COEXIST_AUTOPAUSE => {
                        if let Ok(mut st) = state.lock() {
                            st.config.coexistence.auto_pause_on_conflict = !st.config.coexistence.auto_pause_on_conflict;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_COEXIST_AUTORESUME => {
                        if let Ok(mut st) = state.lock() {
                            st.config.coexistence.auto_resume_when_other_exits = !st.config.coexistence.auto_resume_when_other_exits;
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_CONFLICT_ASK | CMD_CONFLICT_TAKEOVER | CMD_CONFLICT_STANDBY | CMD_CONFLICT_EXIT => {
                        if let Ok(mut st) = state.lock() {
                            st.config.coexistence.on_startup_conflict = match cmd {
                                CMD_CONFLICT_TAKEOVER => "take_over",
                                CMD_CONFLICT_STANDBY => "standby",
                                CMD_CONFLICT_EXIT => "exit",
                                _ => "ask",
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_STATS => {
                        if let Ok(st) = state.lock() {
                            let packs = st
                                .engine
                                .as_ref()
                                .map(|e| e.active_packs_label())
                                .unwrap_or_else(|| "none".into());
                            let snap = st.telemetry.get_snapshot(
                                &st.config.language_mode,
                                &packs,
                                current_process_ram_mb(),
                            );
                            let msg = format!(
                                "LocalWhisper {} (100% Offline)

                                 External Network Egress: {} B sent
                                 Language Mode: {}
                                 Loaded Packs: {}
                                 Process RAM: {:.0} MB
                                 Last / Avg Latency: {} ms / {:.0} ms
                                 Today Clips / Words: {} / {}
                                 Avg RTF: {:.2}x
                                 Data Dir: {}",
                                embedded::version_build_label(),
                                snap.bytes_sent_external,
                                snap.language_mode,
                                snap.active_packs,
                                snap.process_ram_mb,
                                snap.last_inference_ms,
                                snap.avg_inference_ms,
                                snap.daily_clips,
                                snap.daily_words,
                                snap.avg_rtf,
                                st.data_dir.display()
                            );
                            drop(st);
                            unsafe {
                                MessageBoxW(
                                    hwnd,
                                    PCWSTR(wide_z(&msg).as_ptr()),
                                    PCWSTR(wide_z("LocalWhisper · Offline Stats & Privacy").as_ptr()),
                                    MB_OK | MB_ICONINFORMATION,
                                );
                            }
                        }
                    }
                    CMD_DIAG_LAST_ERR => {
                        let msg = state
                            .lock()
                            .ok()
                            .and_then(|st| st.last_error.clone())
                            .unwrap_or_else(|| "No errors recorded.".into());
                        unsafe {
                            MessageBoxW(
                                hwnd,
                                PCWSTR(wide_z(&msg).as_ptr()),
                                PCWSTR(wide_z("LocalWhisper · Last Error Details").as_ptr()),
                                MB_OK | MB_ICONWARNING,
                            );
                        }
                    }
                    CMD_DIAG_VERIFY => {
                        let msg = match embedded::verify_embedded_bundle() {
                            Ok(res) => format!(
                                "Embedded Model Bundle Verification

All Valid: {}
{}",
                                res.all_valid,
                                res.summary()
                            ),
                            Err(e) => format!("Verification failed: {e}"),
                        };
                        unsafe {
                            MessageBoxW(
                                hwnd,
                                PCWSTR(wide_z(&msg).as_ptr()),
                                PCWSTR(wide_z("LocalWhisper · Bundle Checksums").as_ptr()),
                                MB_OK | MB_ICONINFORMATION,
                            );
                        }
                    }
                    CMD_DIAG_OPEN_LOG => {
                        let path_opt = state.lock().ok().map(|st| {
                            let lp = st.data_dir.join("daemon.log");
                            if !lp.exists() {
                                let _ = std::fs::write(&lp, "");
                            }
                            lp
                        });
                        if let Some(lp) = path_opt {
                            shell_open(&lp);
                        }
                    }
                    CMD_DIAG_OPEN_DIR => {
                        let path_opt = state.lock().ok().map(|st| st.data_dir.clone());
                        if let Some(dir) = path_opt {
                            shell_open(&dir);
                        }
                    }
                    CMD_DIAG_CLEAR_LOGS => {
                        if let Ok(st) = state.lock() {
                            st.logs.purge_transient_logs();
                            current_hud().show_status("Transient logs cleared", COLOR_EMERALD, -1.0);
                            unsafe { SetTimer(hwnd, TIMER_HIDE_HUD, 1400, None); }
                        }
                    }
                    CMD_PIN_HUD => {
                        let next = !HUD_PINNED.load(Ordering::Relaxed);
                        HUD_PINNED.store(next, Ordering::Relaxed);
                        if next {
                            current_hud().show_status("LocalWhisper Ready  (Win+D)", COLOR_EMERALD, -1.0);
                        } else {
                            let is_rec = state.lock().map(|s| s.recording).unwrap_or(false);
                            if !is_rec {
                                current_hud().hide_all();
                            }
                        }
                    }
                    CMD_PAUSE => {
                        let rec_task = if let Ok(mut st) = state.lock() {
                            st.paused = !st.paused;
                            GlobalHotkeyHook::set_paused(st.paused);
                            let warm = st.config.audio.always_warm_mic && !st.paused;
                            st.logs.log_daemon(&format!("PAUSE_TOGGLE paused={}", st.paused));
                            Some((st.recorder.clone(), warm, st.paused))
                        } else {
                            None
                        };
                        if let Some((rec, warm, paused)) = rec_task {
                            if let Ok(mut r) = rec.lock() {
                                let _ = r.set_keep_warm(warm);
                            }
                            update_tray_icon(
                                hwnd,
                                if paused { COLOR_AMBER } else { COLOR_EMERALD },
                                if paused { "Paused" } else { "100% Offline Ready" },
                            );
                        }
                    }
                    CMD_CHECK_UPDATE => { crate::win::updater::trigger_self_update(hwnd, &state); }
                    CMD_EXIT => { crate::win::glass_menu::hide_glass_menu(); unsafe { PostQuitMessage(0) }; },
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn hud_button_rects(rc: RECT) -> (RECT, RECT, RECT, RECT) {
    let top = rc.top + 10;
    let bottom = rc.bottom - 10;
    let menu_btn = RECT { left: rc.right - 74, top, right: rc.right - 12, bottom };
    let script_btn = RECT { left: rc.right - 134, top, right: rc.right - 80, bottom };
    let lang_btn = RECT { left: rc.right - 208, top, right: rc.right - 140, bottom };
    let stats_btn = RECT { left: rc.right - 302, top, right: rc.right - 214, bottom };
    (stats_btn, lang_btn, script_btn, menu_btn)
}

fn pt_in_rect(x: i32, y: i32, r: RECT) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn hit_hud_button(x: i32, y: i32, rc: RECT) -> i32 {
    let (stats_btn, lang_btn, script_btn, menu_btn) = hud_button_rects(rc);
    if pt_in_rect(x, y, stats_btn) {
        0
    } else if pt_in_rect(x, y, lang_btn) {
        1
    } else if pt_in_rect(x, y, script_btn) {
        2
    } else if pt_in_rect(x, y, menu_btn) {
        3
    } else {
        -1
    }
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let cap_raw = CAP_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
    let is_caption_win = hwnd.0 as isize == cap_raw && cap_raw != 0;

    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_RBUTTONUP if !is_caption_win => {
            let tray_raw = TRAY_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
            if tray_raw != 0 {
                show_tray_context_menu(HWND(tray_raw as *mut core::ffi::c_void));
            }
            return LRESULT(0);
        }
        WM_LBUTTONDBLCLK if !is_caption_win => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            // Double-clicking the drag area resets HUD cleanly to top-center
            if hit_hud_button(x, y, rc) < 0 {
                let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
                let rx = (screen_w - PILL_W) / 2;
                let ry = 18;
                move_hud_and_caption(rx, ry);
                if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                    if let Ok(mut st) = state.lock() {
                        st.config.hud_x = None;
                        st.config.hud_y = None;
                        let dir = st.data_dir.clone();
                        save_config_local(&mut st.config, &dir);
                        st.logs.log_daemon("HUD_POS_RESET");
                    }
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN if !is_caption_win => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            if hit_hud_button(x, y, rc) < 0 {
                let mut pt = POINT::default();
                let mut wrc = RECT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                    let _ = GetWindowRect(hwnd, &mut wrc);
                    SetCapture(hwnd);
                }
                if let Ok(mut d) = HUD_DRAG.lock() {
                    d.dragging = true;
                    d.offset_x = pt.x - wrc.left;
                    d.offset_y = pt.y - wrc.top;
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE if !is_caption_win => {
            let drag_info = HUD_DRAG
                .lock()
                .ok()
                .and_then(|d| if d.dragging { Some((d.offset_x, d.offset_y)) } else { None });
            if let Some((ox, oy)) = drag_info {
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                }
                move_hud_and_caption(pt.x - ox, pt.y - oy);
                return LRESULT(0);
            }

            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            let hit = hit_hud_button(x, y, rc);
            if HUD_HOVER_BTN.swap(hit, Ordering::Relaxed) != hit {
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
        WM_MOUSELEAVE_MSG if !is_caption_win => {
            if HUD_HOVER_BTN.swap(-1, Ordering::Relaxed) != -1 {
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP if !is_caption_win => {
            let was_dragging = HUD_DRAG
                .lock()
                .map(|mut d| {
                    let was = d.dragging;
                    d.dragging = false;
                    was
                })
                .unwrap_or(false);
            if was_dragging {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let mut wrc = RECT::default();
                unsafe {
                    let _ = GetWindowRect(hwnd, &mut wrc);
                }
                if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                    if let Ok(mut st) = state.lock() {
                        st.config.hud_x = Some(wrc.left);
                        st.config.hud_y = Some(wrc.top);
                        let dir = st.data_dir.clone();
                        save_config_local(&mut st.config, &dir);
                        st.logs.log_daemon(&format!("HUD_MOVED x={} y={}", wrc.left, wrc.top));
                    }
                }
                return LRESULT(0);
            }

            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            match hit_hud_button(x, y, rc) {
                3 => {
                    let tray_raw = TRAY_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
                    if tray_raw != 0 {
                        show_tray_context_menu(HWND(tray_raw as *mut core::ffi::c_void));
                    }
                }
                0 => {
                    let tray_raw = TRAY_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
                    if tray_raw != 0 {
                        unsafe {
                            let _ = PostMessageW(
                                HWND(tray_raw as *mut core::ffi::c_void),
                                WM_COMMAND,
                                WPARAM(CMD_STATS),
                                LPARAM(0),
                            );
                        }
                    }
                }
                1 => {
                    let badges = TRAY_STATE.lock().ok().and_then(|g| g.clone()).and_then(|state| {
                        state.lock().ok().map(|mut st| {
                            st.config.language_mode = match st.config.language_mode.as_str() {
                                "hinglish_auto" => "en",
                                "en" => "hi",
                                "hi" => "auto_utterance",
                                _ => "hinglish_auto",
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                            st.logs.log_daemon(&format!(
                                "HUD_CLICK target=lang_mode next={}",
                                st.config.language_mode
                            ));
                            (st.config.language_mode.clone(), st.config.hindi_script.clone())
                        })
                    });
                    if let Some((lang, script)) = badges {
                        current_hud().sync_badges(&lang, &script, 0);
                    }
                }
                2 => {
                    let badges = TRAY_STATE.lock().ok().and_then(|g| g.clone()).and_then(|state| {
                        state.lock().ok().map(|mut st| {
                            st.config.hindi_script = if st.config.hindi_script == "devanagari" {
                                "latin"
                            } else {
                                "devanagari"
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                            st.logs.log_daemon(&format!(
                                "HUD_CLICK target=hindi_script next={}",
                                st.config.hindi_script
                            ));
                            (st.config.language_mode.clone(), st.config.hindi_script.clone())
                        })
                    });
                    if let Some((lang, script)) = badges {
                        current_hud().sync_badges(&lang, &script, 0);
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_PAINT => {
            // Sub-pixel anti-aliased DIBSection glass renderer + zero AppState lock = 0% flicker, 0% deadlock
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);

            let (text, accent, meter, bars, pulse, caption, lang_lbl, script_lbl, last_ms) =
                HUD_VISUAL
                    .lock()
                    .ok()
                    .and_then(|g| {
                        g.as_ref().map(|v| {
                            (
                                v.text.clone(),
                                v.accent_bgr,
                                v.meter,
                                v.smooth_bars,
                                v.pulse_phase,
                                v.caption.clone(),
                                v.lang_badge,
                                v.script_badge,
                                v.last_infer_ms,
                            )
                        })
                    })
                    .unwrap_or_else(|| {
                        (
                            "LocalWhisper Ready  ·  Win+D".into(),
                            COLOR_EMERALD,
                            -1.0,
                            [0.0; 7],
                            0.0,
                            String::new(),
                            "Hinglish",
                            "Latin",
                            0,
                        )
                    });
            let hover_btn = HUD_HOVER_BTN.load(Ordering::Relaxed);
            let accent_rgb = Rgba::from_bgr_u32(accent, 255);

            if let Some(mut c) = GlassCanvas::new(hdc, w, h) {
                // Deep Apple obsidian glass vertical gradient (no harsh horizontal seam)
                c.fill_vertical_gradient(Rgba::rgb(22, 25, 34), Rgba::rgb(11, 13, 19));

                // Soft atmospheric ambient tint behind status orb
                let cy = h as f32 * 0.5;
                if is_caption_win {
                    c.fill_radial_glow(36.0, cy, 56.0, accent_rgb.with_alpha(32));
                } else {
                    c.fill_radial_glow(34.0, cy, 58.0, accent_rgb.with_alpha(46));
                    c.fill_radial_glow(w as f32 - 90.0, 4.0, 140.0, Rgba::new(148, 163, 184, 16));
                }

                // Delicate top specular glass reflection + whisper-thin 1px rim
                c.draw_hline(14, w - 14, 1, Rgba::new(255, 255, 255, 26));
                c.stroke_rounded_rect(
                    0.5,
                    0.5,
                    (w - 1) as f32,
                    (h - 1) as f32,
                    8.0,
                    1.0,
                    accent_rgb.with_alpha(108),
                );

                let f_status = make_ui_font(13, FW_SEMIBOLD.0 as i32);
                let f_pill = make_ui_font(11, FW_SEMIBOLD.0 as i32);
                let f_cap = make_ui_font(14, FW_NORMAL.0 as i32);

                if is_caption_win {
                    c.draw_text(
                        &caption,
                        RECT { left: 18, top: 4, right: w - 18, bottom: h - 4 },
                        f_cap,
                        Rgba::rgb(245, 247, 252),
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                } else {
                    // Subtle 6-dot translucent drag handle on the far left
                    let grip_col = Rgba::new(255, 255, 255, 58);
                    for gx in [12.5f32, 17.5f32] {
                        for gy in [cy - 5.0, cy, cy + 5.0] {
                            c.fill_circle(gx, gy, 1.15, grip_col);
                        }
                    }

                    // Breathing glowing status orb (anti-aliased SDF halo + core)
                    let breathe = if meter >= 0.0 {
                        0.75 + 0.25 * pulse.sin()
                    } else {
                        0.65
                    };
                    c.fill_radial_glow(
                        31.0,
                        cy,
                        12.0 + breathe * 4.0,
                        accent_rgb.with_alpha((90.0 * breathe) as u8),
                    );
                    c.fill_circle(31.0, cy, 4.6, accent_rgb);
                    c.fill_circle(29.8, cy - 1.2, 1.4, Rgba::new(255, 255, 255, 115));

                    // Crisp primary status text
                    c.draw_text(
                        &text,
                        RECT { left: 45, top: 0, right: w - 368, bottom: h },
                        f_status,
                        Rgba::rgb(245, 247, 252),
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );

                    // Fluid 7-bar Siri-style anti-aliased waveform
                    if meter >= 0.0 {
                        let mx = (w - 356) as f32;
                        for (i, level) in bars.iter().enumerate() {
                            let bh = (4.5 + level * 19.5).clamp(4.5, 24.0);
                            let bx = mx + (i as f32) * 6.0;
                            let bar_alpha = (165.0 + level * 90.0).clamp(165.0, 255.0) as u8;
                            c.fill_rounded_rect(
                                bx,
                                cy - bh * 0.5,
                                3.0,
                                bh,
                                1.5,
                                accent_rgb.with_alpha(bar_alpha),
                            );
                        }
                    }

                    // 4 refined Apple translucent capsule pills on the right
                    let (stats_rc, lang_rc, script_rc, menu_rc) = hud_button_rects(rc);

                    // 0: Offline / Latency emerald glass capsule
                    let stats_bg = if hover_btn == 0 {
                        Rgba::new(16, 185, 129, 54)
                    } else {
                        Rgba::new(16, 185, 129, 30)
                    };
                    let stats_rim = if hover_btn == 0 {
                        Rgba::new(52, 211, 153, 175)
                    } else {
                        Rgba::new(52, 211, 153, 95)
                    };
                    c.fill_rounded_rect(
                        stats_rc.left as f32,
                        stats_rc.top as f32,
                        (stats_rc.right - stats_rc.left) as f32,
                        (stats_rc.bottom - stats_rc.top) as f32,
                        14.0,
                        stats_bg,
                    );
                    c.stroke_rounded_rect(
                        stats_rc.left as f32,
                        stats_rc.top as f32,
                        (stats_rc.right - stats_rc.left) as f32,
                        (stats_rc.bottom - stats_rc.top) as f32,
                        14.0,
                        1.0,
                        stats_rim,
                    );
                    let stats_lbl = if last_ms > 0 {
                        format!("● {last_ms}ms")
                    } else {
                        "● Offline".to_string()
                    };
                    c.draw_text(
                        &stats_lbl,
                        stats_rc,
                        f_pill,
                        Rgba::rgb(110, 231, 183),
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );

                    // 1..3: Language, Script, Menu frosted glass capsules
                    for (idx, (r, lbl)) in [
                        (lang_rc, lang_lbl),
                        (script_rc, script_lbl),
                        (menu_rc, "Menu ▾"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let hovered = hover_btn == (idx as i32 + 1);
                        let bg = if hovered {
                            Rgba::new(255, 255, 255, 34)
                        } else {
                            Rgba::new(255, 255, 255, 16)
                        };
                        let rim = if hovered {
                            Rgba::new(255, 255, 255, 88)
                        } else {
                            Rgba::new(255, 255, 255, 34)
                        };
                        let rw = (r.right - r.left) as f32;
                        let rh = (r.bottom - r.top) as f32;
                        c.fill_rounded_rect(r.left as f32, r.top as f32, rw, rh, 14.0, bg);
                        c.stroke_rounded_rect(r.left as f32, r.top as f32, rw, rh, 14.0, 1.0, rim);
                        c.draw_text(
                            lbl,
                            r,
                            f_pill,
                            if hovered {
                                Rgba::rgb(255, 255, 255)
                            } else {
                                Rgba::rgb(226, 232, 240)
                            },
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                }

                c.blit_to(hdc);
                unsafe {
                    let _ = DeleteObject(f_status);
                    let _ = DeleteObject(f_pill);
                    let _ = DeleteObject(f_cap);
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

fn hud_button_rects(rc: RECT) -> (RECT, RECT, RECT, RECT) {
    let top = rc.top + 10;
    let bottom = rc.bottom - 10;
    let menu_btn = RECT { left: rc.right - 74, top, right: rc.right - 12, bottom };
    let script_btn = RECT { left: rc.right - 134, top, right: rc.right - 80, bottom };
    let lang_btn = RECT { left: rc.right - 208, top, right: rc.right - 140, bottom };
    let stats_btn = RECT { left: rc.right - 302, top, right: rc.right - 214, bottom };
    (stats_btn, lang_btn, script_btn, menu_btn)
}

fn pt_in_rect(x: i32, y: i32, r: RECT) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

fn hit_hud_button(x: i32, y: i32, rc: RECT) -> i32 {
    let (stats_btn, lang_btn, script_btn, menu_btn) = hud_button_rects(rc);
    if pt_in_rect(x, y, stats_btn) {
        0
    } else if pt_in_rect(x, y, lang_btn) {
        1
    } else if pt_in_rect(x, y, script_btn) {
        2
    } else if pt_in_rect(x, y, menu_btn) {
        3
    } else {
        -1
    }
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let cap_raw = CAP_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
    let is_caption_win = hwnd.0 as isize == cap_raw && cap_raw != 0;

    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_RBUTTONUP if !is_caption_win => {
            let tray_raw = TRAY_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
            if tray_raw != 0 {
                show_tray_context_menu(HWND(tray_raw as *mut core::ffi::c_void));
            }
            return LRESULT(0);
        }
        WM_LBUTTONDBLCLK if !is_caption_win => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            // Double-clicking the drag area resets HUD cleanly to top-center
            if hit_hud_button(x, y, rc) < 0 {
                let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
                let rx = (screen_w - PILL_W) / 2;
                let ry = 18;
                move_hud_and_caption(rx, ry);
                if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                    if let Ok(mut st) = state.lock() {
                        st.config.hud_x = None;
                        st.config.hud_y = None;
                        let dir = st.data_dir.clone();
                        save_config_local(&mut st.config, &dir);
                        st.logs.log_daemon("HUD_POS_RESET");
                    }
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN if !is_caption_win => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            if hit_hud_button(x, y, rc) < 0 {
                let mut pt = POINT::default();
                let mut wrc = RECT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                    let _ = GetWindowRect(hwnd, &mut wrc);
                    SetCapture(hwnd);
                }
                if let Ok(mut d) = HUD_DRAG.lock() {
                    d.dragging = true;
                    d.offset_x = pt.x - wrc.left;
                    d.offset_y = pt.y - wrc.top;
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE if !is_caption_win => {
            let drag_info = HUD_DRAG
                .lock()
                .ok()
                .and_then(|d| if d.dragging { Some((d.offset_x, d.offset_y)) } else { None });
            if let Some((ox, oy)) = drag_info {
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                }
                move_hud_and_caption(pt.x - ox, pt.y - oy);
                return LRESULT(0);
            }

            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            let hit = hit_hud_button(x, y, rc);
            if HUD_HOVER_BTN.swap(hit, Ordering::Relaxed) != hit {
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
        WM_MOUSELEAVE_MSG if !is_caption_win => {
            if HUD_HOVER_BTN.swap(-1, Ordering::Relaxed) != -1 {
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP if !is_caption_win => {
            let was_dragging = HUD_DRAG
                .lock()
                .map(|mut d| {
                    let was = d.dragging;
                    d.dragging = false;
                    was
                })
                .unwrap_or(false);
            if was_dragging {
                unsafe {
                    let _ = ReleaseCapture();
                }
                let mut wrc = RECT::default();
                unsafe {
                    let _ = GetWindowRect(hwnd, &mut wrc);
                }
                if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                    if let Ok(mut st) = state.lock() {
                        st.config.hud_x = Some(wrc.left);
                        st.config.hud_y = Some(wrc.top);
                        let dir = st.data_dir.clone();
                        save_config_local(&mut st.config, &dir);
                        st.logs.log_daemon(&format!("HUD_MOVED x={} y={}", wrc.left, wrc.top));
                    }
                }
                return LRESULT(0);
            }

            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            match hit_hud_button(x, y, rc) {
                3 => {
                    let tray_raw = TRAY_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
                    if tray_raw != 0 {
                        show_tray_context_menu(HWND(tray_raw as *mut core::ffi::c_void));
                    }
                }
                0 => {
                    let tray_raw = TRAY_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
                    if tray_raw != 0 {
                        unsafe {
                            let _ = PostMessageW(
                                HWND(tray_raw as *mut core::ffi::c_void),
                                WM_COMMAND,
                                WPARAM(CMD_STATS),
                                LPARAM(0),
                            );
                        }
                    }
                }
                1 => {
                    let badges = TRAY_STATE.lock().ok().and_then(|g| g.clone()).and_then(|state| {
                        state.lock().ok().map(|mut st| {
                            st.config.language_mode = match st.config.language_mode.as_str() {
                                "hinglish_auto" => "en",
                                "en" => "hi",
                                "hi" => "auto_utterance",
                                _ => "hinglish_auto",
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                            st.logs.log_daemon(&format!(
                                "HUD_CLICK target=lang_mode next={}",
                                st.config.language_mode
                            ));
                            (st.config.language_mode.clone(), st.config.hindi_script.clone())
                        })
                    });
                    if let Some((lang, script)) = badges {
                        current_hud().sync_badges(&lang, &script, 0);
                    }
                }
                2 => {
                    let badges = TRAY_STATE.lock().ok().and_then(|g| g.clone()).and_then(|state| {
                        state.lock().ok().map(|mut st| {
                            st.config.hindi_script = if st.config.hindi_script == "devanagari" {
                                "latin"
                            } else {
                                "devanagari"
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                            st.logs.log_daemon(&format!(
                                "HUD_CLICK target=hindi_script next={}",
                                st.config.hindi_script
                            ));
                            (st.config.language_mode.clone(), st.config.hindi_script.clone())
                        })
                    });
                    if let Some((lang, script)) = badges {
                        current_hud().sync_badges(&lang, &script, 0);
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_PAINT => {
            // Double-buffered off-screen rendering + zero AppState lock = 0% flicker and 0% deadlock
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
            }
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);

            let (text, accent, meter, caption, lang_lbl, script_lbl, last_ms) = HUD_VISUAL
                .lock()
                .ok()
                .and_then(|g| {
                    g.as_ref().map(|v| {
                        (
                            v.text.clone(),
                            v.accent_bgr,
                            v.meter,
                            v.caption.clone(),
                            v.lang_badge,
                            v.script_badge,
                            v.last_infer_ms,
                        )
                    })
                })
                .unwrap_or_else(|| {
                    (
                        "LocalWhisper Ready  (Win+D)".into(),
                        COLOR_EMERALD,
                        -1.0,
                        String::new(),
                        "HINGLISH",
                        "LAT",
                        0,
                    )
                });
            let hover_btn = HUD_HOVER_BTN.load(Ordering::Relaxed);

            unsafe {
                let mem_dc = CreateCompatibleDC(hdc);
                let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
                let old_bmp = SelectObject(mem_dc, mem_bmp);

                // Frosted dark glass base (#10151E)
                let bg_brush = CreateSolidBrush(COLORREF(0x001E1510));
                FillRect(mem_dc, &rc, bg_brush);

                // Subtle upper-half glass sheen (#161E2B)
                let sheen_rc = RECT { left: 0, top: 0, right: w, bottom: h / 2 };
                let sheen_brush = CreateSolidBrush(COLORREF(0x002B1E16));
                FillRect(mem_dc, &sheen_rc, sheen_brush);

                // Outer glowing accent border matching the window's rounded region
                let border_pen = CreatePen(PS_SOLID, 2, COLORREF(accent));
                let old_p = SelectObject(mem_dc, border_pen);
                let old_b = SelectObject(mem_dc, bg_brush);
                let radius = if is_caption_win { 18 } else { 24 };
                let _ = RoundRect(mem_dc, 1, 1, w - 1, h - 1, radius, radius);

                // Restore inner upper-half glass sheen cleanly inside the border
                let inner_sheen = RECT { left: 8, top: 2, right: w - 8, bottom: h / 2 };
                FillRect(mem_dc, &inner_sheen, sheen_brush);

                // Top specular glass highlight line
                let spec_pen = CreatePen(PS_SOLID, 1, COLORREF(0x006C5846));
                SelectObject(mem_dc, spec_pen);
                let _ = MoveToEx(mem_dc, 18, 2, None);
                let _ = LineTo(mem_dc, w - 18, 2);

                SetBkMode(mem_dc, TRANSPARENT);
                let f_status = make_hud_font(14, FW_SEMIBOLD.0 as i32);
                let f_pill = make_hud_font(12, FW_SEMIBOLD.0 as i32);
                let f_cap = make_hud_font(14, FW_NORMAL.0 as i32);
                let old_font = SelectObject(mem_dc, if is_caption_win { f_cap } else { f_status });

                if is_caption_win {
                    SetTextColor(mem_dc, COLORREF(0x00FAF5F2));
                    let mut trc = RECT {
                        left: 18,
                        top: 4,
                        right: w - 18,
                        bottom: h - 4,
                    };
                    let mut wide = wide_z(&caption);
                    DrawTextW(
                        mem_dc,
                        &mut wide,
                        &mut trc,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                } else {
                    let cy = h / 2;

                    // Subtle 6-dot drag grip on the left (visual affordance for dragging)
                    let grip_brush = CreateSolidBrush(COLORREF(0x0078685A));
                    let grip_pen = CreatePen(PS_SOLID, 1, COLORREF(0x0078685A));
                    SelectObject(mem_dc, grip_brush);
                    SelectObject(mem_dc, grip_pen);
                    for gx in [13, 18] {
                        for gy in [cy - 6, cy, cy + 6] {
                            let _ = Ellipse(mem_dc, gx - 1, gy - 1, gx + 2, gy + 2);
                        }
                    }
                    let _ = DeleteObject(grip_pen);
                    let _ = DeleteObject(grip_brush);

                    // Glowing status indicator dot
                    let dot_brush = CreateSolidBrush(COLORREF(accent));
                    let dot_pen = CreatePen(PS_SOLID, 1, COLORREF(accent));
                    SelectObject(mem_dc, dot_brush);
                    SelectObject(mem_dc, dot_pen);
                    let _ = Ellipse(mem_dc, 27, cy - 5, 37, cy + 5);

                    // Status text with generous room and ellipsis protection
                    SetTextColor(mem_dc, COLORREF(0x00FAF5F2));
                    let mut trc = RECT {
                        left: 45,
                        top: 0,
                        right: w - 392,
                        bottom: h,
                    };
                    let mut wide = wide_z(&text);
                    DrawTextW(
                        mem_dc,
                        &mut wide,
                        &mut trc,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );

                    // Smooth 5-bar waveform meter with clean breathing room before the pills
                    if meter >= 0.0 {
                        let weights = [0.45f32, 0.85, 1.0, 0.75, 0.40];
                        let mx = w - 380;
                        SelectObject(mem_dc, dot_brush);
                        SelectObject(mem_dc, dot_pen);
                        for (i, wt) in weights.iter().enumerate() {
                            let bh = ((5.0 + meter * wt * 18.0).round() as i32).max(5);
                            let bx = mx + (i as i32) * 6;
                            let _ = RoundRect(mem_dc, bx, cy - bh / 2, bx + 3, cy + bh / 2, 2, 2);
                        }
                    }

                    // 4 balanced, hover-reactive glass pills on the right
                    SelectObject(mem_dc, f_pill);
                    let (mut stats_rc, mut lang_rc, mut script_rc, mut menu_rc) =
                        hud_button_rects(rc);

                    // 0: Emerald-tinted Offline / Latency pill
                    let stats_fill = if hover_btn == 0 { 0x0030481B } else { 0x00223514 };
                    let stats_brush = CreateSolidBrush(COLORREF(stats_fill));
                    let stats_pen = CreatePen(PS_SOLID, 1, COLORREF(COLOR_EMERALD));
                    SelectObject(mem_dc, stats_brush);
                    SelectObject(mem_dc, stats_pen);
                    let _ = RoundRect(
                        mem_dc,
                        stats_rc.left,
                        stats_rc.top,
                        stats_rc.right,
                        stats_rc.bottom,
                        12,
                        12,
                    );
                    let stats_lbl = if last_ms > 0 {
                        format!("OFF · {last_ms}ms")
                    } else {
                        "OFFLINE".to_string()
                    };
                    let mut sw = wide_z(&stats_lbl);
                    SetTextColor(mem_dc, COLORREF(0x0099D334));
                    DrawTextW(mem_dc, &mut sw, &mut stats_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                    let _ = DeleteObject(stats_pen);
                    let _ = DeleteObject(stats_brush);

                    // 1..3: Language, Script, Menu glass pills with hover glow
                    for (idx, (r, lbl)) in [
                        (&mut lang_rc, lang_lbl),
                        (&mut script_rc, script_lbl),
                        (&mut menu_rc, "Menu ▾"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let hovered = hover_btn == (idx as i32 + 1);
                        let fill = if hovered { 0x003C2F24 } else { 0x002A2018 };
                        let stroke = if hovered { COLOR_SKY } else { 0x005C4B3E };
                        let br = CreateSolidBrush(COLORREF(fill));
                        let pn = CreatePen(PS_SOLID, 1, COLORREF(stroke));
                        SelectObject(mem_dc, br);
                        SelectObject(mem_dc, pn);
                        let _ = RoundRect(mem_dc, r.left, r.top, r.right, r.bottom, 12, 12);
                        SetTextColor(mem_dc, COLORREF(if hovered { 0x00FFFFFF } else { 0x00F2ECE6 }));
                        let mut bw = wide_z(lbl);
                        DrawTextW(mem_dc, &mut bw, r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                        let _ = DeleteObject(pn);
                        let _ = DeleteObject(br);
                    }

                    let _ = DeleteObject(dot_pen);
                    let _ = DeleteObject(dot_brush);
                }

                // Atomic single-pass blit to screen (0% flicker)
                let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);

                SelectObject(mem_dc, old_font);
                SelectObject(mem_dc, old_b);
                SelectObject(mem_dc, old_p);
                SelectObject(mem_dc, old_bmp);
                let _ = DeleteObject(f_status);
                let _ = DeleteObject(f_pill);
                let _ = DeleteObject(f_cap);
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
