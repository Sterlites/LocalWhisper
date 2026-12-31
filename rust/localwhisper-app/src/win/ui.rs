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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateBitmap, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse,
    EndPaint, InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor, DT_CENTER, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW,
    GetSystemMetrics, KillTimer, LoadIconW, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, SetTimer, ShowWindow, TrackPopupMenu, TranslateMessage,
    CW_USEDEFAULT, HICON, ICONINFO, IDI_APPLICATION, IDNO, IDYES, MA_NOACTIVATE,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNOCANCEL, MF_CHECKED, MF_GRAYED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MSG, SM_CXSCREEN, SW_HIDE, SW_SHOWNORMAL, SW_SHOWNOACTIVATE,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_NULL, WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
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
const CMD_DICTATE_NORMAL: usize = 1000;
const CMD_DICTATE_PROMPT: usize = 999;
const CMD_LANG_HINGLISH: usize = 1001;
const CMD_LANG_EN: usize = 1002;
const CMD_LANG_HI: usize = 1003;
const CMD_LANG_AUTO: usize = 1004;
const CMD_SCRIPT_DEV: usize = 1010;
const CMD_SCRIPT_LATIN: usize = 1011;
const CMD_LIVE_OFF: usize = 1020;
const CMD_LIVE_PREVIEW: usize = 1021;
const CMD_LIVE_COMMIT: usize = 1022;
const CMD_LIVE_LANG_AUTO: usize = 1025;
const CMD_LIVE_LANG_EN: usize = 1026;
const CMD_LIVE_LANG_HI: usize = 1027;
const CMD_COPY_LAST_OUT: usize = 1028;
const CMD_COPY_LAST_RAW: usize = 1029;
const CMD_TOGGLE_WARM_MIC: usize = 1030;
const CMD_TOGGLE_GHOST_PASTE: usize = 1031;
const CMD_TOGGLE_SAVE_WAV: usize = 1032;
const CMD_TOGGLE_HALLUC: usize = 1033;
const CMD_TOGGLE_PROMPT_TMPL: usize = 1034;
const CMD_TOGGLE_SAVE_WINV: usize = 1035;
const CMD_TOGGLE_WARM_BOTH: usize = 1036;
const CMD_BEAM_BASE: usize = 1100;   // 1101..=1104
const CMD_THREAD_BASE: usize = 1110; // 1111..=1118
const CMD_PAD_100: usize = 1121;
const CMD_PAD_200: usize = 1122;
const CMD_PAD_250: usize = 1123;
const CMD_PAD_400: usize = 1124;
const CMD_PAD_600: usize = 1125;
const CMD_STATS: usize = 1040;
const CMD_COEXIST_CHECK: usize = 1041;
const CMD_COEXIST_TAKEOVER: usize = 1042;
const CMD_COEXIST_DETECT: usize = 1043;
const CMD_COEXIST_AUTOPAUSE: usize = 1044;
const CMD_COEXIST_AUTORESUME: usize = 1045;
const CMD_CONFLICT_ASK: usize = 1046;
const CMD_CONFLICT_TAKEOVER: usize = 1047;
const CMD_CONFLICT_STANDBY: usize = 1048;
const CMD_CONFLICT_EXIT: usize = 1049;
const CMD_PAUSE: usize = 1050;
const CMD_PIN_HUD: usize = 1051;
const CMD_OPEN_CONFIG: usize = 1060;
const CMD_OPEN_GLOSSARY: usize = 1061;
const CMD_OPEN_TEMPLATES: usize = 1062;
const CMD_RELOAD_CONFIG: usize = 1063;
const CMD_DIAG_LAST_ERR: usize = 1070;
const CMD_DIAG_VERIFY: usize = 1071;
const CMD_DIAG_OPEN_LOG: usize = 1072;
const CMD_DIAG_OPEN_DIR: usize = 1073;
const CMD_DIAG_CLEAR_LOGS: usize = 1074;
const CMD_EXIT: usize = 1099;

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct HudVisualState {
    text: String,
    accent_bgr: u32,
    meter: f32,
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

fn lang_badge_label(mode: &str) -> &'static str {
    match mode {
        "en" => "EN",
        "hi" => "HI",
        "auto_utterance" => "AUTO",
        _ => "HINGLISH",
    }
}

fn script_badge_label(script: &str) -> &'static str {
    if script.eq_ignore_ascii_case("devanagari") {
        "DEVA"
    } else {
        "LAT"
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
    let tip = format!("LocalWhisper v{} — {}", embedded::APP_VERSION, tip_suffix);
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
                    text: "LocalWhisper Ready  (Win+D)".into(),
                    accent_bgr: COLOR_EMERALD,
                    meter: -1.0,
                    caption: String::new(),
                    lang_badge,
                    script_badge,
                    last_infer_ms,
                });
            }
        }
        unsafe {
            let _ = InvalidateRect(self.hud_hwnd, None, true);
        }
    }

    pub fn show_status(&self, text: &str, accent_bgr: u32, meter: f32) {
        if let Ok(mut guard) = HUD_VISUAL.lock() {
            let (cap, lang_badge, script_badge, last_infer_ms) = guard
                .as_ref()
                .map(|g| (g.caption.clone(), g.lang_badge, g.script_badge, g.last_infer_ms))
                .unwrap_or_else(|| (String::new(), "HINGLISH", "LAT", 0));
            *guard = Some(HudVisualState {
                text: text.to_string(),
                accent_bgr,
                meter,
                caption: cap,
                lang_badge,
                script_badge,
                last_infer_ms,
            });
        }
        unsafe {
            let _ = ShowWindow(self.hud_hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(self.hud_hwnd, None, true);
        }
    }

    pub fn update_caption(&self, text: &str) {
        if let Ok(mut guard) = HUD_VISUAL.lock() {
            if let Some(ref mut g) = *guard {
                g.caption = text.to_string();
            }
        }
        unsafe {
            let _ = ShowWindow(self.cap_hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(self.cap_hwnd, None, true);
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
    let pill_w = 660;
    let pill_h = 44;
    let hud_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(hud_cls.as_ptr()),
            PCWSTR(wide_z("LocalWhisper HUD").as_ptr()),
            WS_POPUP,
            (screen_w - pill_w) / 2,
            18,
            pill_w,
            pill_h,
            HWND::default(),
            None,
            hinst,
            None,
        )
    }
    .unwrap_or_default();

    let cap_w = 660;
    let cap_h = 56;
    let cap_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(hud_cls.as_ptr()),
            PCWSTR(wide_z("LocalWhisper Caption").as_ptr()),
            WS_POPUP,
            (screen_w - cap_w) / 2,
            18 + pill_h + 6,
            cap_w,
            cap_h,
            HWND::default(),
            None,
            hinst,
            None,
        )
    }
    .unwrap_or_default();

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
        "LocalWhisper v{} — {}",
        embedded::APP_VERSION,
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

    let flag = |checked: bool| {
        if checked {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        }
    };

    // Build menu while briefly holding state lock, then DROP the lock BEFORE TrackPopupMenu
    // so WM_TIMER / WM_COMMAND dispatched inside TrackPopupMenu's modal loop never deadlock.
    let menu = {
        let Ok(st) = state.lock() else { return };
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };

        // Header
        let hdr = format!("LocalWhisper v{} (Offline Tier 0)", embedded::APP_VERSION);
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(wide_z(&hdr).as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(wide_z("Privacy: 0 bytes sent externally").as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        // Direct dictation triggers
        let start_lbl = if st.recording {
            format!("Stop Dictation ({})", st.config.hotkey_normal)
        } else {
            format!("Start Dictation ({})", st.config.hotkey_normal)
        };
        let prompt_lbl = format!("Dictate as Template Prompt ({})", st.config.hotkey_prompt);
        let _ = AppendMenuW(menu, MF_STRING, CMD_DICTATE_NORMAL, PCWSTR(wide_z(&start_lbl).as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, CMD_DICTATE_PROMPT, PCWSTR(wide_z(&prompt_lbl).as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        // Language Mode submenu
        if let Ok(lang_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(lang_sub, flag(st.config.language_mode == "hinglish_auto"), CMD_LANG_HINGLISH, PCWSTR(wide_z("Hinglish (Auto per-clause)").as_ptr()));
            let _ = AppendMenuW(lang_sub, flag(st.config.language_mode == "en"), CMD_LANG_EN, PCWSTR(wide_z("English Only").as_ptr()));
            let _ = AppendMenuW(lang_sub, flag(st.config.language_mode == "hi"), CMD_LANG_HI, PCWSTR(wide_z("Hindi Only").as_ptr()));
            let _ = AppendMenuW(lang_sub, flag(st.config.language_mode == "auto_utterance"), CMD_LANG_AUTO, PCWSTR(wide_z("Auto (Whole Utterance)").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, lang_sub.0 as usize, PCWSTR(wide_z("Language Mode").as_ptr()));
        }

        // Hindi Script submenu
        if let Ok(script_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(script_sub, flag(st.config.hindi_script == "latin"), CMD_SCRIPT_LATIN, PCWSTR(wide_z("Romanized (Latin)").as_ptr()));
            let _ = AppendMenuW(script_sub, flag(st.config.hindi_script == "devanagari"), CMD_SCRIPT_DEV, PCWSTR(wide_z("Devanagari").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, script_sub.0 as usize, PCWSTR(wide_z("Hindi Output").as_ptr()));
        }

        // Live Streaming submenu (+ Streaming Language)
        if let Ok(live_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(live_sub, flag(st.config.asr.live_mode == "off"), CMD_LIVE_OFF, PCWSTR(wide_z("Off (Final Pass Only)").as_ptr()));
            let _ = AppendMenuW(live_sub, flag(st.config.asr.live_mode == "preview"), CMD_LIVE_PREVIEW, PCWSTR(wide_z("HUD Caption Preview").as_ptr()));
            let _ = AppendMenuW(live_sub, flag(st.config.asr.live_mode == "commit_type"), CMD_LIVE_COMMIT, PCWSTR(wide_z("Live Commit-to-App Typing").as_ptr()));
            let _ = AppendMenuW(live_sub, MF_SEPARATOR, 0, PCWSTR::null());
            if let Ok(ll_sub) = CreatePopupMenu() {
                let _ = AppendMenuW(ll_sub, flag(st.config.asr.live_language == "auto"), CMD_LIVE_LANG_AUTO, PCWSTR(wide_z("Auto (Match Language Mode)").as_ptr()));
                let _ = AppendMenuW(ll_sub, flag(st.config.asr.live_language == "en"), CMD_LIVE_LANG_EN, PCWSTR(wide_z("English (EN)").as_ptr()));
                let _ = AppendMenuW(ll_sub, flag(st.config.asr.live_language == "hi"), CMD_LIVE_LANG_HI, PCWSTR(wide_z("Hindi (HI)").as_ptr()));
                let _ = AppendMenuW(live_sub, MF_POPUP, ll_sub.0 as usize, PCWSTR(wide_z("Streaming Language").as_ptr()));
            }
            let _ = AppendMenuW(menu, MF_POPUP, live_sub.0 as usize, PCWSTR(wide_z("Live Streaming").as_ptr()));
        }

        // Copy Last submenu
        if let Ok(copy_sub) = CreatePopupMenu() {
            let out_flag = if st.last_output.is_empty() { MF_STRING | MF_GRAYED } else { MF_STRING };
            let raw_flag = if st.last_raw.is_empty() { MF_STRING | MF_GRAYED } else { MF_STRING };
            let _ = AppendMenuW(copy_sub, out_flag, CMD_COPY_LAST_OUT, PCWSTR(wide_z("Last Output").as_ptr()));
            let _ = AppendMenuW(copy_sub, raw_flag, CMD_COPY_LAST_RAW, PCWSTR(wide_z("Verbatim Speech (Raw)").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, copy_sub.0 as usize, PCWSTR(wide_z("Copy Last").as_ptr()));
        }

        // Audio & Output submenu
        if let Ok(audio_sub) = CreatePopupMenu() {
            let warm_lbl = format!("Always-Warm Mic ({} ms pre-roll)", st.config.audio.preroll_ms);
            let _ = AppendMenuW(audio_sub, flag(st.config.audio.always_warm_mic), CMD_TOGGLE_WARM_MIC, PCWSTR(wide_z(&warm_lbl).as_ptr()));
            let _ = AppendMenuW(audio_sub, flag(st.config.delivery.use_ghost_paste), CMD_TOGGLE_GHOST_PASTE, PCWSTR(wide_z("Instant Ghost Paste (Ctrl+V)").as_ptr()));
            let _ = AppendMenuW(audio_sub, flag(st.config.audio.save_last_wav), CMD_TOGGLE_SAVE_WAV, PCWSTR(wide_z("Save last_capture.wav").as_ptr()));
            let _ = AppendMenuW(audio_sub, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(audio_sub, flag(st.config.prompt_template.enabled), CMD_TOGGLE_PROMPT_TMPL, PCWSTR(wide_z("Offline Prompt Templates").as_ptr()));
            let _ = AppendMenuW(audio_sub, flag(st.config.prompt_template.save_raw_to_winv), CMD_TOGGLE_SAVE_WINV, PCWSTR(wide_z("Save Verbatim to Win+V History").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, audio_sub.0 as usize, PCWSTR(wide_z("Audio && Output").as_ptr()));
        }

        // Settings & Tuning submenu
        if let Ok(set_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(set_sub, flag(st.config.asr.keep_both_packs_warm), CMD_TOGGLE_WARM_BOTH, PCWSTR(wide_z("Keep Both EN && HI Packs Warm").as_ptr()));
            let _ = AppendMenuW(set_sub, flag(st.config.asr.silence_hallucination_filter), CMD_TOGGLE_HALLUC, PCWSTR(wide_z("Filter Silence && Hallucinations").as_ptr()));
            if let Ok(beam_sub) = CreatePopupMenu() {
                for b in 1..=4usize {
                    let lbl = format!("Beam {b}{}", if b == 2 { " (Default)" } else { "" });
                    let _ = AppendMenuW(beam_sub, flag(st.config.asr.beam_size as usize == b), CMD_BEAM_BASE + b, PCWSTR(wide_z(&lbl).as_ptr()));
                }
                let _ = AppendMenuW(set_sub, MF_POPUP, beam_sub.0 as usize, PCWSTR(wide_z("Beam Size").as_ptr()));
            }
            if let Ok(thr_sub) = CreatePopupMenu() {
                for t_cnt in 1..=8usize {
                    let lbl = format!("{t_cnt} threads");
                    let _ = AppendMenuW(thr_sub, flag(st.config.asr.num_threads == t_cnt), CMD_THREAD_BASE + t_cnt, PCWSTR(wide_z(&lbl).as_ptr()));
                }
                let _ = AppendMenuW(set_sub, MF_POPUP, thr_sub.0 as usize, PCWSTR(wide_z("CPU Threads (Restart to Apply)").as_ptr()));
            }
            if let Ok(pad_sub) = CreatePopupMenu() {
                for (ms, cmd_id) in [(100, CMD_PAD_100), (200, CMD_PAD_200), (250, CMD_PAD_250), (400, CMD_PAD_400), (600, CMD_PAD_600)] {
                    let lbl = format!("{ms} ms");
                    let _ = AppendMenuW(pad_sub, flag(st.config.asr.pad_ms == ms), cmd_id, PCWSTR(wide_z(&lbl).as_ptr()));
                }
                let _ = AppendMenuW(set_sub, MF_POPUP, pad_sub.0 as usize, PCWSTR(wide_z("Silence Pad").as_ptr()));
            }
            let _ = AppendMenuW(set_sub, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(set_sub, MF_STRING, CMD_OPEN_CONFIG, PCWSTR(wide_z("Edit config.local.json...").as_ptr()));
            let _ = AppendMenuW(set_sub, MF_STRING, CMD_OPEN_GLOSSARY, PCWSTR(wide_z("Edit glossary.txt...").as_ptr()));
            let _ = AppendMenuW(set_sub, MF_STRING, CMD_OPEN_TEMPLATES, PCWSTR(wide_z("Edit offline_templates.md...").as_ptr()));
            let _ = AppendMenuW(set_sub, MF_STRING, CMD_RELOAD_CONFIG, PCWSTR(wide_z("Reload Config && Glossary").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, set_sub.0 as usize, PCWSTR(wide_z("Settings").as_ptr()));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

        // Daemon Coexistence submenu
        if let Ok(co_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(co_sub, MF_STRING, CMD_COEXIST_TAKEOVER, PCWSTR(wide_z("Take Over Win+D (Stop GroqWhisper)").as_ptr()));
            let _ = AppendMenuW(co_sub, MF_STRING, CMD_COEXIST_CHECK, PCWSTR(wide_z("Check for GroqWhisper Now").as_ptr()));
            let _ = AppendMenuW(co_sub, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(co_sub, flag(st.config.coexistence.detect_groq_whisper), CMD_COEXIST_DETECT, PCWSTR(wide_z("Detect GroqWhisper (Read-Only Mutex)").as_ptr()));
            let _ = AppendMenuW(co_sub, flag(st.config.coexistence.auto_pause_on_conflict), CMD_COEXIST_AUTOPAUSE, PCWSTR(wide_z("Auto-Pause Win+D on Conflict").as_ptr()));
            let _ = AppendMenuW(co_sub, flag(st.config.coexistence.auto_resume_when_other_exits), CMD_COEXIST_AUTORESUME, PCWSTR(wide_z("Offer Resume When GroqWhisper Exits").as_ptr()));
            if let Ok(pol_sub) = CreatePopupMenu() {
                let pol = st.config.coexistence.on_startup_conflict.as_str();
                let _ = AppendMenuW(pol_sub, flag(pol == "ask"), CMD_CONFLICT_ASK, PCWSTR(wide_z("Ask on Startup").as_ptr()));
                let _ = AppendMenuW(pol_sub, flag(pol == "take_over"), CMD_CONFLICT_TAKEOVER, PCWSTR(wide_z("Take Over Automatically").as_ptr()));
                let _ = AppendMenuW(pol_sub, flag(pol == "standby"), CMD_CONFLICT_STANDBY, PCWSTR(wide_z("Start in Standby").as_ptr()));
                let _ = AppendMenuW(pol_sub, flag(pol == "exit"), CMD_CONFLICT_EXIT, PCWSTR(wide_z("Exit").as_ptr()));
                let _ = AppendMenuW(co_sub, MF_POPUP, pol_sub.0 as usize, PCWSTR(wide_z("Startup Conflict Policy").as_ptr()));
            }
            let _ = AppendMenuW(menu, MF_POPUP, co_sub.0 as usize, PCWSTR(wide_z("Daemon Coexistence").as_ptr()));
        }

        // Offline Stats & Privacy
        let _ = AppendMenuW(menu, MF_STRING, CMD_STATS, PCWSTR(wide_z("Offline Stats && Privacy...").as_ptr()));

        // Diagnostics submenu
        if let Ok(diag_sub) = CreatePopupMenu() {
            let err_flag = if st.last_error.is_some() { MF_STRING } else { MF_STRING | MF_GRAYED };
            let _ = AppendMenuW(diag_sub, err_flag, CMD_DIAG_LAST_ERR, PCWSTR(wide_z("View Last Error Details...").as_ptr()));
            let _ = AppendMenuW(diag_sub, MF_STRING, CMD_DIAG_VERIFY, PCWSTR(wide_z("Verify Embedded Checksums...").as_ptr()));
            let _ = AppendMenuW(diag_sub, MF_STRING, CMD_DIAG_OPEN_LOG, PCWSTR(wide_z("Open daemon.log").as_ptr()));
            let _ = AppendMenuW(diag_sub, MF_STRING, CMD_DIAG_OPEN_DIR, PCWSTR(wide_z("Open Data Folder").as_ptr()));
            let _ = AppendMenuW(diag_sub, MF_STRING, CMD_DIAG_CLEAR_LOGS, PCWSTR(wide_z("Clear Transient Logs").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, diag_sub.0 as usize, PCWSTR(wide_z("Diagnostics").as_ptr()));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let pinned = HUD_PINNED.load(Ordering::Relaxed);
        let _ = AppendMenuW(menu, flag(pinned), CMD_PIN_HUD, PCWSTR(wide_z("Pin Top HUD Bar (Always Visible)").as_ptr()));
        let pause_lbl = if st.paused { "Resume Hotkeys" } else { "Pause Hotkeys" };
        let _ = AppendMenuW(menu, flag(st.paused), CMD_PAUSE, PCWSTR(wide_z(pause_lbl).as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, PCWSTR(wide_z("Exit").as_ptr()));
            menu
        }
    }; // <--- MutexGuard dropped here before modal TrackPopupMenu!

    if let Ok(st) = state.lock() {
        st.logs.log_daemon("TRAY_MENU_OPEN");
    }
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
    if let Ok(st) = state.lock() {
        st.logs.log_daemon("TRAY_MENU_CLOSE");
    }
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
            unsafe { SetTimer(hwnd, TIMER_REC_HUD, 60, None); }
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
                                "LocalWhisper v{} (100% Offline)

                                 External Network Egress: {} B sent
                                 Language Mode: {}
                                 Loaded Packs: {}
                                 Process RAM: {:.0} MB
                                 Last / Avg Latency: {} ms / {:.0} ms
                                 Today Clips / Words: {} / {}
                                 Avg RTF: {:.2}x
                                 Data Dir: {}",
                                embedded::APP_VERSION,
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
                    CMD_EXIT => unsafe { PostQuitMessage(0) },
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
    let top = rc.top + 8;
    let bottom = rc.bottom - 8;
    let menu_btn = RECT { left: rc.right - 56, top, right: rc.right - 10, bottom };
    let script_btn = RECT { left: rc.right - 108, top, right: rc.right - 62, bottom };
    let lang_btn = RECT { left: rc.right - 188, top, right: rc.right - 114, bottom };
    let stats_btn = RECT { left: rc.right - 274, top, right: rc.right - 194, bottom };
    (stats_btn, lang_btn, script_btn, menu_btn)
}

fn pt_in_rect(x: i32, y: i32, r: RECT) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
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
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_RBUTTONUP if !is_caption_win => {
            let tray_raw = TRAY_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
            if tray_raw != 0 {
                show_tray_context_menu(HWND(tray_raw as *mut core::ffi::c_void));
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP if !is_caption_win => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            unsafe { let _ = GetClientRect(hwnd, &mut rc); }
            let (stats_btn, lang_btn, script_btn, menu_btn) = hud_button_rects(rc);

            if pt_in_rect(x, y, menu_btn) {
                let tray_raw = TRAY_HWND_GLOBAL.lock().map(|g| *g).unwrap_or(0);
                if tray_raw != 0 {
                    show_tray_context_menu(HWND(tray_raw as *mut core::ffi::c_void));
                }
            } else if pt_in_rect(x, y, stats_btn) {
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
            } else if pt_in_rect(x, y, lang_btn) {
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
            } else if pt_in_rect(x, y, script_btn) {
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
            return LRESULT(0);
        }
        WM_PAINT => {
            // WM_PAINT strictly reads HUD_VISUAL cache and NEVER acquires AppState lock
            // so synchronous repaints can never deadlock with tray or audio threads.
            let mut ps = PAINTSTRUCT::default();
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut rc = RECT::default();
            unsafe { let _ = GetClientRect(hwnd, &mut rc); }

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
                        "LocalWhisper Ready".into(),
                        COLOR_EMERALD,
                        -1.0,
                        String::new(),
                        "HINGLISH",
                        "LAT",
                        0,
                    )
                });

            unsafe {
                let bg_brush = CreateSolidBrush(COLORREF(0x001C1614)); // RGB(20, 22, 28)
                let border_pen = CreatePen(PS_SOLID, 2, COLORREF(accent));
                let old_b = SelectObject(hdc, bg_brush);
                let old_p = SelectObject(hdc, border_pen);
                let _ = RoundRect(hdc, rc.left + 1, rc.top + 1, rc.right - 1, rc.bottom - 1, 20, 20);

                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, COLORREF(0x00FAF5F2));

                if is_caption_win {
                    let mut trc = RECT {
                        left: 16,
                        top: rc.top + 4,
                        right: rc.right - 16,
                        bottom: rc.bottom - 4,
                    };
                    let mut wide = wide_z(&caption);
                    DrawTextW(hdc, &mut wide, &mut trc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                } else {
                    let dot_brush = CreateSolidBrush(COLORREF(accent));
                    let _ = SelectObject(hdc, dot_brush);
                    let cy = (rc.top + rc.bottom) / 2;
                    let _ = Ellipse(hdc, 14, cy - 5, 24, cy + 5);

                    // 5-bar waveform meter placed left of the quick-control pills
                    if meter >= 0.0 {
                        let weights = [0.45f32, 0.85, 1.0, 0.75, 0.40];
                        let mx = rc.right - 314;
                        for (i, w) in weights.iter().enumerate() {
                            let h = ((4.0 + meter * w * 14.0).round() as i32).max(4);
                            let x = mx + (i as i32) * 6;
                            let _ = RoundRect(hdc, x, cy - h / 2, x + 3, cy + h / 2, 2, 2);
                        }
                    }

                    // Status text
                    let mut trc = RECT {
                        left: 30,
                        top: rc.top,
                        right: rc.right - 322,
                        bottom: rc.bottom,
                    };
                    let mut wide = wide_z(&text);
                    DrawTextW(hdc, &mut wide, &mut trc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

                    // 4 clickable non-activating quick-control pill buttons on the right of the HUD:
                    // [OFFLINE / OFF·ms] [HINGLISH/EN/HI/AUTO] [LAT/DEVA] [Menu]
                    let (mut stats_rc, mut lang_rc, mut script_rc, mut menu_rc) =
                        hud_button_rects(rc);

                    // Emerald-tinted Offline Stats pill (restores original C# HudPill stats badge)
                    let stats_brush = CreateSolidBrush(COLORREF(0x00263616));
                    let stats_pen = CreatePen(PS_SOLID, 1, COLORREF(COLOR_EMERALD));
                    let _ = SelectObject(hdc, stats_brush);
                    let _ = SelectObject(hdc, stats_pen);
                    let _ = RoundRect(
                        hdc,
                        stats_rc.left,
                        stats_rc.top,
                        stats_rc.right,
                        stats_rc.bottom,
                        10,
                        10,
                    );
                    let stats_lbl = if last_ms > 0 {
                        format!("OFF · {last_ms}ms")
                    } else {
                        "OFFLINE".to_string()
                    };
                    let mut sw = wide_z(&stats_lbl);
                    SetTextColor(hdc, COLORREF(0x0099D334)); // RGB(52, 211, 153) emerald text
                    DrawTextW(hdc, &mut sw, &mut stats_rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

                    // Language, Script, and Menu pills
                    SetTextColor(hdc, COLORREF(0x00FAF5F2));
                    let btn_brush = CreateSolidBrush(COLORREF(0x002E2622));
                    let btn_pen = CreatePen(PS_SOLID, 1, COLORREF(0x00584C46));
                    let _ = SelectObject(hdc, btn_brush);
                    let _ = SelectObject(hdc, btn_pen);

                    for (r, lbl) in [
                        (&mut lang_rc, lang_lbl),
                        (&mut script_rc, script_lbl),
                        (&mut menu_rc, "Menu"),
                    ] {
                        let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, 10, 10);
                        let mut bw = wide_z(lbl);
                        DrawTextW(hdc, &mut bw, r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    }

                    let _ = DeleteObject(stats_pen);
                    let _ = DeleteObject(stats_brush);
                    let _ = DeleteObject(btn_pen);
                    let _ = DeleteObject(btn_brush);
                    let _ = DeleteObject(dot_brush);
                }

                SelectObject(hdc, old_b);
                SelectObject(hdc, old_p);
                let _ = DeleteObject(border_pen);
                let _ = DeleteObject(bg_brush);
                let _ = EndPaint(hwnd, &ps);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
