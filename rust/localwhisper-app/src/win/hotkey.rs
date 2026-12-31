use localwhisper_core::hotkey::HotkeySpec;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    WH_KEYBOARD_LL, WM_APP, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

pub const WM_LW_HOTKEY_NORMAL: u32 = WM_APP + 10;
pub const WM_LW_HOTKEY_PROMPT: u32 = WM_APP + 11;
pub const WM_LW_HOTKEY_CANCEL: u32 = WM_APP + 12;

static HOOK_PAUSED: AtomicBool = AtomicBool::new(false);
static HOOK_RECORDING: AtomicBool = AtomicBool::new(false);
static SUPPRESS_WIN_RELEASE: AtomicBool = AtomicBool::new(false);
static TARGET_HWND_RAW: AtomicUsize = AtomicUsize::new(0);

static SPECS: Mutex<Option<(HotkeySpec, HotkeySpec)>> = Mutex::new(None);

pub struct GlobalHotkeyHook {
    handle: HHOOK,
}

impl GlobalHotkeyHook {
    pub fn install(target_hwnd: HWND, normal: HotkeySpec, prompt: HotkeySpec) -> Option<Self> {
        TARGET_HWND_RAW.store(target_hwnd.0 as usize, Ordering::SeqCst);
        if let Ok(mut guard) = SPECS.lock() {
            *guard = Some((normal, prompt));
        }
        let handle = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), None, 0) }
            .ok()?;
        Some(Self { handle })
    }

    pub fn set_paused(paused: bool) {
        HOOK_PAUSED.store(paused, Ordering::SeqCst);
    }

    pub fn set_recording(recording: bool) {
        HOOK_RECORDING.store(recording, Ordering::SeqCst);
    }

    pub fn update_specs(normal: HotkeySpec, prompt: HotkeySpec) {
        if let Ok(mut guard) = SPECS.lock() {
            *guard = Some((normal, prompt));
        }
    }
}

impl Drop for GlobalHotkeyHook {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = UnhookWindowsHookEx(self.handle);
            }
            self.handle = HHOOK::default();
        }
    }
}

fn key_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

fn send_dummy_mask_key() {
    // Sends a harmless non-printing mask keyup so releasing Win does not pop the Start menu.
    let inputs = [INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0xFF),
                wScan: 0,
                dwFlags: KEYEVENTF_KEYUP,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && !HOOK_PAUSED.load(Ordering::Relaxed) {
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let msg = wparam.0 as u32;
        let vk = kb.vkCode;
        let hwnd = HWND(TARGET_HWND_RAW.load(Ordering::Relaxed) as *mut _);

        if msg == WM_KEYUP || msg == WM_SYSKEYUP {
            if (vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32)
                && SUPPRESS_WIN_RELEASE.swap(false, Ordering::SeqCst)
            {
                send_dummy_mask_key();
            }
        } else if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            if vk == VK_ESCAPE.0 as u32 && HOOK_RECORDING.load(Ordering::Relaxed) {
                unsafe {
                    let _ = PostMessageW(hwnd, WM_LW_HOTKEY_CANCEL, WPARAM(0), LPARAM(0));
                }
                return LRESULT(1);
            }

            let win = key_down(VK_LWIN) || key_down(VK_RWIN);
            let ctrl = key_down(VK_CONTROL);
            let alt = key_down(VK_MENU);
            let shift = key_down(VK_SHIFT);

            if let Ok(guard) = SPECS.lock() {
                if let Some((ref normal, ref prompt)) = *guard {
                    if prompt.valid
                        && vk == prompt.vk_code
                        && prompt.modifiers_match(win, ctrl, alt, shift)
                    {
                        if win {
                            SUPPRESS_WIN_RELEASE.store(true, Ordering::SeqCst);
                        }
                        unsafe {
                            let _ = PostMessageW(hwnd, WM_LW_HOTKEY_PROMPT, WPARAM(0), LPARAM(0));
                        }
                        return LRESULT(1);
                    }
                    if normal.valid
                        && vk == normal.vk_code
                        && normal.modifiers_match(win, ctrl, alt, shift)
                    {
                        if win {
                            SUPPRESS_WIN_RELEASE.store(true, Ordering::SeqCst);
                        }
                        unsafe {
                            let _ = PostMessageW(hwnd, WM_LW_HOTKEY_NORMAL, WPARAM(0), LPARAM(0));
                        }
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) }
}
