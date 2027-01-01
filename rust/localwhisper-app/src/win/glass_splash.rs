use crate::embedded;
use crate::win::glass_canvas::{enable_win11_glass, make_ui_font, wide_z, GlassCanvas, Rgba};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, DeleteObject, EndPaint, InvalidateRect, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD,
    PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetMessageW, GetSystemMetrics, KillTimer, LoadCursorW, PostMessageW, PostQuitMessage,
    RegisterClassW, IDC_ARROW,
    SetTimer, ShowWindow, TranslateMessage, MA_NOACTIVATE, MSG, SM_CXSCREEN,
    SM_CYSCREEN, SW_SHOWNOACTIVATE, WM_APP, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const SPLASH_W: i32 = 468;
const SPLASH_H: i32 = 204;
const TIMER_ANIM: usize = 1;
const WM_SPLASH_CLOSE: u32 = WM_APP + 11;

#[derive(Clone)]
struct SplashState {
    header_title: String,
    badge_text: String,
    badge_emerald: bool,
    step_index: usize, // 1..=4, 5 = ready, 0 = info-only
    target_progress: f32,
    display_progress: f32,
    shimmer_phase: f32,
    headline: String,
    detail: String,
    ready: bool,
    is_error: bool,
    hotkey_normal: String,
    hotkey_prompt: String,
    close_at: Option<Instant>,
}

static ACTIVE_SPLASH: Mutex<Option<Arc<Mutex<SplashState>>>> = Mutex::new(None);
static ACTIVE_SPLASH_HWND: Mutex<isize> = Mutex::new(0);

pub struct SplashController {
    state: Arc<Mutex<SplashState>>,
    closed: Arc<AtomicBool>,
}

impl SplashController {
    pub fn spawn(first_run: bool, just_updated: bool) -> Self {
        let (header_title, badge_text, badge_emerald) = if just_updated {
            (
                format!("Updated to LocalWhisper v{}", embedded::APP_VERSION),
                "✓ SHA-256 Verified".to_string(),
                true,
            )
        } else if first_run {
            (
                "Welcome to LocalWhisper".to_string(),
                "● 100% Offline · 0 B External".to_string(),
                true,
            )
        } else {
            (
                format!("LocalWhisper v{}", embedded::APP_VERSION),
                "● 100% Offline".to_string(),
                true,
            )
        };

        let state = Arc::new(Mutex::new(SplashState {
            header_title,
            badge_text,
            badge_emerald,
            step_index: 1,
            target_progress: 0.10,
            display_progress: 0.04,
            shimmer_phase: 0.0,
            headline: if first_run {
                "Setting up your offline AI engine…".into()
            } else {
                "Starting LocalWhisper…".into()
            },
            detail: "Preparing embedded models and verifying integrity".into(),
            ready: false,
            is_error: false,
            hotkey_normal: "Win+D".into(),
            hotkey_prompt: "Win+Shift+D".into(),
            close_at: None,
        }));

        let closed = Arc::new(AtomicBool::new(false));
        let st_clone = state.clone();
        let closed_clone = closed.clone();

        std::thread::spawn(move || {
            run_splash_window(st_clone, closed_clone);
        });

        Self { state, closed }
    }

    pub fn set_stage(&self, step_index: usize, progress: f32, headline: &str, detail: &str) {
        if let Ok(mut st) = self.state.lock() {
            st.step_index = step_index;
            st.target_progress = progress.clamp(0.0, 1.0);
            st.headline = headline.to_string();
            st.detail = detail.to_string();
        }
        invalidate_splash();
    }

    pub fn mark_ready(
        &self,
        startup_error: Option<&str>,
        hotkey_normal: &str,
        hotkey_prompt: &str,
        load_ms: u128,
        hold_duration: Duration,
    ) {
        if let Ok(mut st) = self.state.lock() {
            st.hotkey_normal = hotkey_normal.to_string();
            st.hotkey_prompt = hotkey_prompt.to_string();
            st.target_progress = 1.0;
            st.ready = true;
            if let Some(err) = startup_error {
                st.is_error = true;
                st.step_index = 4;
                st.headline = "Started with a warning".into();
                st.detail = err.to_string();
                st.close_at = Some(Instant::now() + Duration::from_millis(4500));
            } else {
                st.is_error = false;
                st.step_index = 5;
                st.headline = "Ready to Dictate".into();
                st.detail = format!(
                    "Offline AI warmed in {:.1}s · Zero internet required · Click to dismiss",
                    (load_ms as f64 / 1000.0).max(0.1)
                );
                st.close_at = Some(Instant::now() + hold_duration);
            }
        }
        invalidate_splash();
    }

    #[allow(dead_code)]
    pub fn dismiss_now(&self) {
        self.closed.store(true, Ordering::Relaxed);
        let h = ACTIVE_SPLASH_HWND.lock().map(|g| *g).unwrap_or(0);
        if h != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(h as *mut core::ffi::c_void),
                    WM_SPLASH_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

/// Shows a sleek 2.4-second glassmorphism notification when the user double-clicks
/// LocalWhisper.exe while another instance is already running in the system tray.
pub fn show_already_running_toast() {
    let state = Arc::new(Mutex::new(SplashState {
        header_title: format!("LocalWhisper v{}", embedded::APP_VERSION),
        badge_text: "● Active in Tray".to_string(),
        badge_emerald: true,
        step_index: 5,
        target_progress: 1.0,
        display_progress: 1.0,
        shimmer_phase: 0.0,
        headline: "LocalWhisper is Already Running".into(),
        detail: "Press Win+D anywhere to dictate, or right-click the tray icon for Control Center"
            .into(),
        ready: true,
        is_error: false,
        hotkey_normal: "Win+D".into(),
        hotkey_prompt: "Win+Shift+D".into(),
        close_at: Some(Instant::now() + Duration::from_millis(2600)),
    }));
    let closed = Arc::new(AtomicBool::new(false));
    run_splash_window(state, closed);
}

fn invalidate_splash() {
    let h = ACTIVE_SPLASH_HWND.lock().map(|g| *g).unwrap_or(0);
    if h != 0 {
        unsafe {
            let _ = InvalidateRect(HWND(h as *mut core::ffi::c_void), None, false);
        }
    }
}

fn run_splash_window(state: Arc<Mutex<SplashState>>, closed: Arc<AtomicBool>) {
    if let Ok(mut g) = ACTIVE_SPLASH.lock() {
        *g = Some(state.clone());
    }

    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let cls = wide_z("LocalWhisperGlassSplash");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(splash_wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }

    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800);
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600);
    let x = (sw - SPLASH_W) / 2;
    let y = (sh / 3 - SPLASH_H / 2).max(48);

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            PCWSTR(cls.as_ptr()),
            PCWSTR(wide_z("LocalWhisper").as_ptr()),
            WS_POPUP,
            x,
            y,
            SPLASH_W,
            SPLASH_H,
            HWND::default(),
            None,
            hinst,
            None,
        )
    }
    .unwrap_or_default();

    if hwnd.0.is_null() {
        return;
    }

    if let Ok(mut g) = ACTIVE_SPLASH_HWND.lock() {
        *g = hwnd.0 as isize;
    }

    enable_win11_glass(hwnd, 246);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, TIMER_ANIM, 33, None);
    }

    let mut msg = MSG::default();
    while !closed.load(Ordering::Relaxed) {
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
        let _ = KillTimer(hwnd, TIMER_ANIM);
        let _ = DestroyWindow(hwnd);
    }
    if let Ok(mut g) = ACTIVE_SPLASH_HWND.lock() {
        if *g == hwnd.0 as isize {
            *g = 0;
        }
    }
}

unsafe extern "system" fn splash_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP | WM_SPLASH_CLOSE => {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        WM_TIMER => {
            let mut should_close = false;
            if let Some(st_arc) = ACTIVE_SPLASH.lock().ok().and_then(|g| g.clone()) {
                if let Ok(mut st) = st_arc.lock() {
                    st.display_progress += (st.target_progress - st.display_progress) * 0.22;
                    if (st.target_progress - st.display_progress).abs() < 0.004 {
                        st.display_progress = st.target_progress;
                    }
                    st.shimmer_phase = (st.shimmer_phase + 0.055) % 1.0;
                    if let Some(t) = st.close_at {
                        if Instant::now() >= t {
                            should_close = true;
                        }
                    }
                }
            }
            if should_close {
                unsafe { PostQuitMessage(0) };
            } else {
                unsafe {
                    let _ = InvalidateRect(hwnd, None, false);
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

            let snap = ACTIVE_SPLASH
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .and_then(|a| a.lock().ok().map(|s| s.clone()));

            if let (Some(mut c), Some(st)) = (GlassCanvas::new(hdc, w, h), snap) {
                paint_splash_canvas(&mut c, &st);
                c.blit_to(hdc);
            }

            unsafe {
                let _ = EndPaint(hwnd, &ps);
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

fn paint_splash_canvas(c: &mut GlassCanvas, st: &SplashState) {
    let w = c.w;
    let h = c.h;

    let accent = if st.is_error {
        Rgba::rgb(245, 158, 11) // Amber
    } else if st.ready {
        Rgba::rgb(16, 185, 129) // Emerald
    } else {
        Rgba::rgb(56, 189, 248) // Sky blue
    };

    // Deep Apple obsidian glass vertical gradient
    c.fill_vertical_gradient(Rgba::rgb(22, 26, 36), Rgba::rgb(11, 13, 19));

    // Atmospheric radial ambient glows
    c.fill_radial_glow(44.0, 36.0, 120.0, accent.with_alpha(44));
    c.fill_radial_glow((w - 64) as f32, 24.0, 130.0, Rgba::new(16, 185, 129, 26));

    // Crisp top specular highlight + subtle 1px glass rim
    c.draw_hline(16, w - 16, 1, Rgba::new(255, 255, 255, 28));
    c.stroke_rounded_rect(
        0.5,
        0.5,
        (w - 1) as f32,
        (h - 1) as f32,
        8.0,
        1.0,
        accent.with_alpha(96),
    );

    let f_title = make_ui_font(15, FW_SEMIBOLD.0 as i32);
    let f_badge = make_ui_font(11, FW_SEMIBOLD.0 as i32);
    let f_head = make_ui_font(14, FW_SEMIBOLD.0 as i32);
    let f_sub = make_ui_font(12, FW_NORMAL.0 as i32);
    let f_step = make_ui_font(11, FW_MEDIUM.0 as i32);

    // Header row: glowing orb + title + privacy/verified pill
    c.fill_radial_glow(28.0, 31.0, 14.0, accent.with_alpha(92));
    c.fill_circle(28.0, 31.0, 5.2, accent);
    c.fill_circle(26.6, 29.6, 1.6, Rgba::new(255, 255, 255, 135));

    c.draw_text(
        &st.header_title,
        RECT { left: 44, top: 18, right: w - 186, bottom: 44 },
        f_title,
        Rgba::rgb(248, 250, 252),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    // Top-right badge pill
    let badge_w = if st.badge_text.len() > 22 { 174 } else { 132 };
    let badge_rc = RECT {
        left: w - badge_w - 18,
        top: 20,
        right: w - 18,
        bottom: 42,
    };
    let b_col = if st.badge_emerald {
        Rgba::rgb(16, 185, 129)
    } else {
        Rgba::rgb(56, 189, 248)
    };
    c.fill_rounded_rect(
        badge_rc.left as f32,
        badge_rc.top as f32,
        (badge_rc.right - badge_rc.left) as f32,
        (badge_rc.bottom - badge_rc.top) as f32,
        11.0,
        b_col.with_alpha(30),
    );
    c.stroke_rounded_rect(
        badge_rc.left as f32,
        badge_rc.top as f32,
        (badge_rc.right - badge_rc.left) as f32,
        (badge_rc.bottom - badge_rc.top) as f32,
        11.0,
        1.0,
        b_col.with_alpha(110),
    );
    c.draw_text(
        &st.badge_text,
        badge_rc,
        f_badge,
        Rgba::rgb(110, 231, 183),
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Subtle hairline separator
    c.draw_hline(18, w - 18, 56, Rgba::new(255, 255, 255, 18));

    // Current stage headline + percentage readout
    let pct_str = format!("{}%", (st.display_progress * 100.0).round() as i32);
    c.draw_text(
        &st.headline,
        RECT { left: 20, top: 68, right: w - 72, bottom: 92 },
        f_head,
        Rgba::rgb(245, 247, 252),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    c.draw_text(
        &pct_str,
        RECT { left: w - 68, top: 68, right: w - 20, bottom: 92 },
        f_badge,
        accent,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );

    // Detail subtitle
    c.draw_text(
        &st.detail,
        RECT { left: 20, top: 92, right: w - 20, bottom: 114 },
        f_sub,
        Rgba::rgb(156, 168, 188),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    // Sleek recessed glass progress track + glowing gradient fill
    let bar_x = 20.0f32;
    let bar_y = 124.0f32;
    let bar_w = (w - 40) as f32;
    let bar_h = 8.0f32;
    c.fill_rounded_rect(bar_x, bar_y, bar_w, bar_h, 4.0, Rgba::new(255, 255, 255, 18));
    let fill_w = (bar_w * st.display_progress.clamp(0.03, 1.0)).max(8.0);
    c.fill_rounded_rect_grad(
        bar_x,
        bar_y,
        fill_w,
        bar_h,
        4.0,
        if st.ready {
            Rgba::rgb(52, 211, 153)
        } else {
            Rgba::rgb(56, 189, 248)
        },
        if st.ready {
            Rgba::rgb(16, 185, 129)
        } else {
            Rgba::rgb(14, 165, 233)
        },
    );
    if !st.ready {
        // Subtle animated specular pulse travelling across the active bar
        let sx = bar_x + fill_w * st.shimmer_phase;
        c.fill_radial_glow(sx, bar_y + bar_h * 0.5, 22.0, Rgba::new(255, 255, 255, 64));
    }

    // Bottom strip: either 4-stage live progress pills (during boot) or 3 shortcut pills (when Ready)
    let pill_top = 148;
    let pill_bot = 180;
    if st.ready && !st.is_error {
        let items = [
            (format!("{}  Dictate", st.hotkey_normal), Rgba::rgb(52, 211, 153)),
            (format!("{}  Prompt", st.hotkey_prompt), Rgba::rgb(192, 132, 252)),
            ("Tray  Control Center".to_string(), Rgba::rgb(125, 211, 252)),
        ];
        let gap = 8;
        let total_w = w - 40 - gap * 2;
        let pw = total_w / 3;
        for (i, (label, col)) in items.iter().enumerate() {
            let lx = 20 + (i as i32) * (pw + gap);
            let r = RECT {
                left: lx,
                top: pill_top,
                right: lx + pw,
                bottom: pill_bot,
            };
            c.fill_rounded_rect(
                r.left as f32,
                r.top as f32,
                pw as f32,
                (pill_bot - pill_top) as f32,
                10.0,
                Rgba::new(255, 255, 255, 14),
            );
            c.stroke_rounded_rect(
                r.left as f32,
                r.top as f32,
                pw as f32,
                (pill_bot - pill_top) as f32,
                10.0,
                1.0,
                col.with_alpha(72),
            );
            c.draw_text(
                label,
                r,
                f_step,
                *col,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    } else {
        let steps = ["1. Verify", "2. Unpack", "3. AI Engine", "4. Ready"];
        let gap = 6;
        let pw = (w - 40 - gap * 3) / 4;
        for (i, label) in steps.iter().enumerate() {
            let step_num = i + 1;
            let done = st.step_index > step_num;
            let active = st.step_index == step_num;
            let lx = 20 + (i as i32) * (pw + gap);
            let r = RECT {
                left: lx,
                top: pill_top,
                right: lx + pw,
                bottom: pill_bot,
            };
            let (bg, rim, txt) = if done {
                (
                    Rgba::new(16, 185, 129, 28),
                    Rgba::new(52, 211, 153, 95),
                    Rgba::rgb(110, 231, 183),
                )
            } else if active {
                (
                    Rgba::new(56, 189, 248, 30),
                    Rgba::new(56, 189, 248, 130),
                    Rgba::rgb(240, 249, 255),
                )
            } else {
                (
                    Rgba::new(255, 255, 255, 10),
                    Rgba::new(255, 255, 255, 24),
                    Rgba::rgb(116, 128, 148),
                )
            };
            c.fill_rounded_rect(r.left as f32, r.top as f32, pw as f32, (pill_bot - pill_top) as f32, 9.0, bg);
            c.stroke_rounded_rect(r.left as f32, r.top as f32, pw as f32, (pill_bot - pill_top) as f32, 9.0, 1.0, rim);
            let text_display = if done {
                format!("✓ {}", &label[3..])
            } else {
                label.to_string()
            };
            c.draw_text(
                &text_display,
                r,
                f_step,
                txt,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }

    unsafe {
        let _ = DeleteObject(f_title);
        let _ = DeleteObject(f_badge);
        let _ = DeleteObject(f_head);
        let _ = DeleteObject(f_sub);
        let _ = DeleteObject(f_step);
    }
}
