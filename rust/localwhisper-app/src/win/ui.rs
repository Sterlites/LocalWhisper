use crate::embedded;
use crate::win::hotkey::{
    GlobalHotkeyHook, WM_LW_HOTKEY_CANCEL, WM_LW_HOTKEY_NORMAL, WM_LW_HOTKEY_PROMPT,
};
use crate::win::{
    coexistence, current_process_ram_mb, handle_stop_and_transcribe, save_config_local, AppState,
};
use localwhisper_core::coexistence::{
    ConflictAction, ConflictChoice, ConflictEvaluationInput, ConflictStateMachine,
};
use localwhisper_core::hotkey::HotkeySpec;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse, EndPaint,
    InvalidateRect, RoundRect, SelectObject, SetBkMode, SetTextColor, DT_LEFT, DT_SINGLELINE,
    DT_VCENTER, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics,
    KillTimer, LoadIconW, MessageBoxW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    SetTimer, ShowWindow, TrackPopupMenu, TranslateMessage, CW_USEDEFAULT, IDI_APPLICATION,
    IDNO, IDYES, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNOCANCEL, MF_CHECKED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, SM_CXSCREEN, SW_HIDE, SW_SHOWNOACTIVATE,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_COMMAND, WM_DESTROY, WM_PAINT, WM_RBUTTONUP,
    WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const COLOR_EMERALD: u32 = 0x0081B910; // RGB(16, 185, 129) in BGR
pub const COLOR_RED: u32 = 0x004444EF;     // RGB(239, 68, 68)
pub const COLOR_SKY: u32 = 0x00F8BD38;     // RGB(56, 189, 248)
pub const COLOR_PURPLE: u32 = 0x00F755A8;  // RGB(168, 85, 247)
pub const COLOR_AMBER: u32 = 0x000B9EF5;   // RGB(245, 158, 11)

const WM_TRAY_ICON: u32 = WM_APP + 1;
const TIMER_REC_HUD: usize = 1;
const TIMER_COEXIST: usize = 2;
const TIMER_HIDE_HUD: usize = 3;

// Tray menu command IDs
const CMD_LANG_HINGLISH: usize = 1001;
const CMD_LANG_EN: usize = 1002;
const CMD_LANG_HI: usize = 1003;
const CMD_LANG_AUTO: usize = 1004;
const CMD_SCRIPT_DEV: usize = 1010;
const CMD_SCRIPT_LATIN: usize = 1011;
const CMD_LIVE_OFF: usize = 1020;
const CMD_LIVE_PREVIEW: usize = 1021;
const CMD_LIVE_COMMIT: usize = 1022;
const CMD_TOGGLE_WARM_MIC: usize = 1030;
const CMD_TOGGLE_GHOST_PASTE: usize = 1031;
const CMD_TOGGLE_SAVE_WAV: usize = 1032;
const CMD_STATS: usize = 1040;
const CMD_COEXIST_CHECK: usize = 1041;
const CMD_PAUSE: usize = 1050;
const CMD_EXIT: usize = 1099;

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct HudVisualState {
    text: String,
    accent_bgr: u32,
    meter: f32,
    caption: String,
}

static HUD_VISUAL: Mutex<Option<HudVisualState>> = Mutex::new(None);
static TRAY_STATE: Mutex<Option<Arc<Mutex<AppState>>>> = Mutex::new(None);
static HUD_HWND_GLOBAL: Mutex<isize> = Mutex::new(0);
static CAP_HWND_GLOBAL: Mutex<isize> = Mutex::new(0);

#[derive(Clone, Copy)]
pub struct HudController {
    hud_hwnd: HWND,
    cap_hwnd: HWND,
}

unsafe impl Send for HudController {}
unsafe impl Sync for HudController {}

impl HudController {
    pub fn show_status(&self, text: &str, accent_bgr: u32, meter: f32) {
        if let Ok(mut guard) = HUD_VISUAL.lock() {
            let cap = guard.as_ref().map(|g| g.caption.clone()).unwrap_or_default();
            *guard = Some(HudVisualState {
                text: text.to_string(),
                accent_bgr,
                meter,
                caption: cap,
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
    let pill_w = 540;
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

    let cap_w = 600;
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

    if let Ok(mut g) = HUD_HWND_GLOBAL.lock() {
        *g = hud_hwnd.0 as isize;
    }
    if let Ok(mut g) = CAP_HWND_GLOBAL.lock() {
        *g = cap_hwnd.0 as isize;
    }

    // Add system tray icon
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: tray_hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY_ICON,
        hIcon: unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() },
        ..Default::default()
    };
    let tip = format!("LocalWhisper v{} (100% Offline)", embedded::APP_VERSION);
    for (i, ch) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = ch;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }

    let (normal_spec, prompt_spec, poll_ms, start_paused) = {
        let st = state.lock().unwrap();
        (
            HotkeySpec::parse(&st.config.hotkey_normal),
            HotkeySpec::parse(&st.config.hotkey_prompt),
            st.config.coexistence.poll_interval_ms as u32,
            st.paused,
        )
    };
    GlobalHotkeyHook::set_paused(start_paused);
    let _hook = GlobalHotkeyHook::install(tray_hwnd, normal_spec, prompt_spec);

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

fn show_tray_context_menu(hwnd: HWND) {
    let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) else {
        return;
    };
    let Ok(st) = state.lock() else { return };

    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let flag = |cond: bool| if cond { MF_STRING | MF_CHECKED } else { MF_STRING };

        // Language Mode submenu
        if let Ok(lang_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(lang_sub, flag(st.config.language_mode == "hinglish_auto"), CMD_LANG_HINGLISH, PCWSTR(wide_z("Hinglish (Auto per-clause)").as_ptr()));
            let _ = AppendMenuW(lang_sub, flag(st.config.language_mode == "en"), CMD_LANG_EN, PCWSTR(wide_z("English Only").as_ptr()));
            let _ = AppendMenuW(lang_sub, flag(st.config.language_mode == "hi"), CMD_LANG_HI, PCWSTR(wide_z("Hindi Only").as_ptr()));
            let _ = AppendMenuW(lang_sub, flag(st.config.language_mode == "auto_utterance"), CMD_LANG_AUTO, PCWSTR(wide_z("Auto (Whole Utterance)").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, lang_sub.0 as usize, PCWSTR(wide_z("Language Mode").as_ptr()));
        }

        // Hindi Output submenu
        if let Ok(script_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(script_sub, flag(st.config.hindi_script == "devanagari"), CMD_SCRIPT_DEV, PCWSTR(wide_z("Devanagari").as_ptr()));
            let _ = AppendMenuW(script_sub, flag(st.config.hindi_script == "latin"), CMD_SCRIPT_LATIN, PCWSTR(wide_z("Romanized Latin").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, script_sub.0 as usize, PCWSTR(wide_z("Hindi Output").as_ptr()));
        }

        // Live Streaming submenu
        if let Ok(live_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(live_sub, flag(st.config.asr.live_mode == "off"), CMD_LIVE_OFF, PCWSTR(wide_z("Off (Final Pass Only)").as_ptr()));
            let _ = AppendMenuW(live_sub, flag(st.config.asr.live_mode == "preview"), CMD_LIVE_PREVIEW, PCWSTR(wide_z("HUD Caption Preview").as_ptr()));
            let _ = AppendMenuW(live_sub, flag(st.config.asr.live_mode == "commit_type"), CMD_LIVE_COMMIT, PCWSTR(wide_z("Live Commit-to-App Typing").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, live_sub.0 as usize, PCWSTR(wide_z("Live Streaming").as_ptr()));
        }

        // Audio & Output submenu
        if let Ok(audio_sub) = CreatePopupMenu() {
            let _ = AppendMenuW(audio_sub, flag(st.config.audio.always_warm_mic), CMD_TOGGLE_WARM_MIC, PCWSTR(wide_z("Always-Warm Mic (350 ms pre-roll)").as_ptr()));
            let _ = AppendMenuW(audio_sub, flag(st.config.delivery.use_ghost_paste), CMD_TOGGLE_GHOST_PASTE, PCWSTR(wide_z("Instant Ghost Paste (Ctrl+V)").as_ptr()));
            let _ = AppendMenuW(audio_sub, flag(st.config.audio.save_last_wav), CMD_TOGGLE_SAVE_WAV, PCWSTR(wide_z("Save last_capture.wav (Diagnostic)").as_ptr()));
            let _ = AppendMenuW(menu, MF_POPUP, audio_sub.0 as usize, PCWSTR(wide_z("Audio & Output").as_ptr()));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, CMD_STATS, PCWSTR(wide_z("Offline Stats & Privacy...").as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, CMD_COEXIST_CHECK, PCWSTR(wide_z("Daemon Coexistence Check...").as_ptr()));
        let _ = AppendMenuW(menu, flag(st.paused), CMD_PAUSE, PCWSTR(wide_z("Pause Hotkeys").as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, PCWSTR(wide_z("Exit").as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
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
            if lparam.0 as u32 == WM_RBUTTONUP {
                show_tray_context_menu(hwnd);
            }
            return LRESULT(0);
        }
        WM_LW_HOTKEY_NORMAL | WM_LW_HOTKEY_PROMPT => {
            let prompt_mode = msg == WM_LW_HOTKEY_PROMPT;
            if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                let hud = current_hud();
                let is_rec = state.lock().map(|s| s.recording).unwrap_or(false);
                if !is_rec {
                    if let Ok(mut st) = state.lock() {
                        st.target_hwnd = unsafe { GetForegroundWindow() };
                        if st.recorder.start_recording().is_ok() {
                            st.recording = true;
                            st.prompt_mode = prompt_mode;
                            st.rec_start = Some(Instant::now());
                            GlobalHotkeyHook::set_recording(true);
                            let col = if prompt_mode { COLOR_PURPLE } else { COLOR_RED };
                            let lbl = if prompt_mode { "TEMPLATE REC  00:00" } else { "REC  00:00" };
                            hud.show_status(lbl, col, 0.1);
                            unsafe { SetTimer(hwnd, TIMER_REC_HUD, 60, None); }
                        }
                    }
                } else {
                    GlobalHotkeyHook::set_recording(false);
                    unsafe { let _ = KillTimer(hwnd, TIMER_REC_HUD); }
                    let st_clone = state.clone();
                    std::thread::spawn(move || {
                        handle_stop_and_transcribe(st_clone, &hud);
                    });
                    unsafe { SetTimer(hwnd, TIMER_HIDE_HUD, 2400, None); }
                }
            }
            return LRESULT(0);
        }
        WM_LW_HOTKEY_CANCEL => {
            if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                if let Ok(mut st) = state.lock() {
                    st.recording = false;
                    st.recorder.cancel_recording();
                }
                GlobalHotkeyHook::set_recording(false);
                unsafe { let _ = KillTimer(hwnd, TIMER_REC_HUD); }
                current_hud().hide_all();
            }
            return LRESULT(0);
        }
        WM_TIMER => {
            let tid = wparam.0;
            if tid == TIMER_REC_HUD {
                if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                    if let Ok(st) = state.lock() {
                        if st.recording {
                            let secs = st.rec_start.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                            let prefix = if st.prompt_mode { "TEMPLATE REC" } else { "REC" };
                            let col = if st.prompt_mode { COLOR_PURPLE } else { COLOR_RED };
                            let txt = format!(
                                "{prefix}  {:02}:{:02}   ({} stop | Esc cancel)",
                                secs / 60,
                                secs % 60,
                                st.config.hotkey_normal
                            );
                            current_hud().show_status(&txt, col, st.recorder.audio_level());
                        }
                    }
                }
            } else if tid == TIMER_HIDE_HUD {
                unsafe { let _ = KillTimer(hwnd, TIMER_HIDE_HUD); }
                current_hud().hide_all();
            } else if tid == TIMER_COEXIST {
                if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                    if let Ok(mut st) = state.lock() {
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
                        }
                    }
                }
            }
            return LRESULT(0);
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            if let Some(state) = TRAY_STATE.lock().ok().and_then(|g| g.clone()) {
                match cmd {
                    CMD_LANG_HINGLISH | CMD_LANG_EN | CMD_LANG_HI | CMD_LANG_AUTO => {
                        if let Ok(mut st) = state.lock() {
                            st.config.language_mode = match cmd {
                                CMD_LANG_EN => "en",
                                CMD_LANG_HI => "hi",
                                CMD_LANG_AUTO => "auto_utterance",
                                _ => "hinglish_auto",
                            }
                            .into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
                        }
                    }
                    CMD_SCRIPT_DEV | CMD_SCRIPT_LATIN => {
                        if let Ok(mut st) = state.lock() {
                            st.config.hindi_script =
                                if cmd == CMD_SCRIPT_LATIN { "latin" } else { "devanagari" }.into();
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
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
                    CMD_TOGGLE_WARM_MIC => {
                        if let Ok(mut st) = state.lock() {
                            st.config.audio.always_warm_mic = !st.config.audio.always_warm_mic;
                            let warm = st.config.audio.always_warm_mic && !st.paused;
                            let _ = st.recorder.set_keep_warm(warm);
                            let dir = st.data_dir.clone();
                            save_config_local(&mut st.config, &dir);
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
                                "LocalWhisper v{} (100% Offline)\n\n\
                                 External Network Egress: {} B sent\n\
                                 Language Mode: {}\n\
                                 Loaded Packs: {}\n\
                                 Process RAM: {:.0} MB\n\
                                 Last / Avg Latency: {} ms / {:.0} ms\n\
                                 Today Clips / Words: {} / {}\n\
                                 Avg RTF: {:.2}x\n\
                                 Config Dir: {}",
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
                    CMD_PAUSE => {
                        if let Ok(mut st) = state.lock() {
                            st.paused = !st.paused;
                            GlobalHotkeyHook::set_paused(st.paused);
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

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let rc = ps.rcPaint;

        let (text, accent, meter) = HUD_VISUAL
            .lock()
            .ok()
            .and_then(|g| {
                g.as_ref()
                    .map(|v| (v.text.clone(), v.accent_bgr, v.meter))
            })
            .unwrap_or_else(|| ("LocalWhisper Ready".into(), COLOR_EMERALD, -1.0));

        unsafe {
            let bg_brush = CreateSolidBrush(COLORREF(0x001C1614)); // RGB(20, 22, 28)
            let border_pen = CreatePen(PS_SOLID, 2, COLORREF(accent));
            let old_b = SelectObject(hdc, bg_brush);
            let old_p = SelectObject(hdc, border_pen);
            let _ = RoundRect(hdc, rc.left + 1, rc.top + 1, rc.right - 1, rc.bottom - 1, 20, 20);

            let dot_brush = CreateSolidBrush(COLORREF(accent));
            let _ = SelectObject(hdc, dot_brush);
            let cy = (rc.top + rc.bottom) / 2;
            let _ = Ellipse(hdc, 14, cy - 5, 24, cy + 5);

            // 5-bar waveform meter when active
            if meter >= 0.0 {
                let weights = [0.45f32, 0.85, 1.0, 0.75, 0.40];
                let mx = rc.right - 140;
                for (i, w) in weights.iter().enumerate() {
                    let h = ((4.0 + meter * w * 14.0).round() as i32).max(4);
                    let x = mx + (i as i32) * 6;
                    let _ = RoundRect(hdc, x, cy - h / 2, x + 3, cy + h / 2, 2, 2);
                }
            }

            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(0x00FAF5F2));
            let mut trc = RECT {
                left: 32,
                top: rc.top,
                right: rc.right - 16,
                bottom: rc.bottom,
            };
            let mut wide = wide_z(&text);
            DrawTextW(hdc, &mut wide, &mut trc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);

            SelectObject(hdc, old_b);
            SelectObject(hdc, old_p);
            let _ = DeleteObject(dot_brush);
            let _ = DeleteObject(border_pen);
            let _ = DeleteObject(bg_brush);
            let _ = EndPaint(hwnd, &ps);
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
