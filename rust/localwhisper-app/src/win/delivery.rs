use std::ptr;
use std::thread;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};

const CF_UNICODETEXT: u32 = 13;

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn alloc_global(bytes: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
        let ptr = GlobalLock(h) as *mut u8;
        if ptr.is_null() {
            return None;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        let _ = GlobalUnlock(h);
        Some(h)
    }
}

fn read_clipboard_unicode_text() -> Option<String> {
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let result = (|| {
            let h = GetClipboardData(CF_UNICODETEXT).ok()?;
            let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Sets clipboard Unicode text while strictly blocking cloud clipboard upload
/// (`CanUploadToCloudClipboard = 0`) and respecting `CanIncludeInClipboardHistory`.
pub fn try_set_local_clipboard_text(text: &str, include_in_winv: bool) -> bool {
    let cf_hist = unsafe { RegisterClipboardFormatW(PCWSTR(wide_z("CanIncludeInClipboardHistory").as_ptr())) };
    let cf_cloud = unsafe { RegisterClipboardFormatW(PCWSTR(wide_z("CanUploadToCloudClipboard").as_ptr())) };
    let cf_mon = unsafe { RegisterClipboardFormatW(PCWSTR(wide_z("ExcludeClipboardContentFromMonitorProcessing").as_ptr())) };

    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();

        let utf16 = wide_z(text);
        let bytes = std::slice::from_raw_parts(utf16.as_ptr() as *const u8, utf16.len() * 2);
        let ok_text = alloc_global(bytes)
            .and_then(|h| SetClipboardData(CF_UNICODETEXT, HANDLE(h.0)).ok())
            .is_some();

        let hist_val: u32 = if include_in_winv { 1 } else { 0 };
        if let Some(h) = alloc_global(&hist_val.to_le_bytes()) {
            let _ = SetClipboardData(cf_hist, HANDLE(h.0));
        }

        // Architectural privacy guarantee: NEVER upload to Windows Cloud Clipboard.
        let cloud_val: u32 = 0;
        if let Some(h) = alloc_global(&cloud_val.to_le_bytes()) {
            let _ = SetClipboardData(cf_cloud, HANDLE(h.0));
        }

        if !include_in_winv {
            if let Some(h) = alloc_global(&[1u8]) {
                let _ = SetClipboardData(cf_mon, HANDLE(h.0));
            }
        }

        let _ = CloseClipboard();
        ok_text
    }
}

fn is_terminal_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    let cls = String::from_utf16_lossy(&buf[..len]).to_ascii_lowercase();
    cls.contains("consolewindowclass")
        || cls.contains("cascadia_hosting_window_class")
        || cls.contains("mintty")
}

fn send_ctrl_v() {
    let make = |vk: VIRTUAL_KEY, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [
        make(VK_CONTROL, Default::default()),
        make(VK_V, Default::default()),
        make(VK_V, KEYEVENTF_KEYUP),
        make(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Sends Unicode characters directly via `SendInput` (`KEYEVENTF_UNICODE`) for `commit_type`.
pub fn send_unicode_text(text: &str) {
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for code_unit in text.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: code_unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: code_unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if !inputs.is_empty() {
        unsafe {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

pub fn deliver_text(
    text: &str,
    use_ghost_paste: bool,
    force_clipboard_paste: bool,
    verbatim_for_winv: Option<&str>,
    target_hwnd: HWND,
    normal_vk: u32,
    prompt_vk: u32,
) -> Option<String> {
    // Wait briefly for user to release trigger keys before injecting input.
    for _ in 0..20 {
        let busy = unsafe {
            ((GetAsyncKeyState(VK_LWIN.0 as i32) as u16) & 0x8000) != 0
                || ((GetAsyncKeyState(VK_RWIN.0 as i32) as u16) & 0x8000) != 0
                || ((GetAsyncKeyState(VK_SHIFT.0 as i32) as u16) & 0x8000) != 0
                || ((GetAsyncKeyState(normal_vk as i32) as u16) & 0x8000) != 0
                || (prompt_vk != 0 && ((GetAsyncKeyState(prompt_vk as i32) as u16) & 0x8000) != 0)
        };
        if !busy {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }

    let cur_hwnd = unsafe { GetForegroundWindow() };
    let focus_changed = !target_hwnd.0.is_null() && !cur_hwnd.0.is_null() && cur_hwnd != target_hwnd;
    let terminal_hazard = (force_clipboard_paste || text.contains('\n')) && is_terminal_window(cur_hwnd);

    if focus_changed || terminal_hazard {
        if let Some(raw) = verbatim_for_winv {
            try_set_local_clipboard_text(raw, true);
            thread::sleep(Duration::from_millis(120));
        }
        try_set_local_clipboard_text(text, true);
        return Some(if terminal_hazard {
            "Copied (Terminal Guard)".into()
        } else {
            "Copied (Focus changed)".into()
        });
    }

    if !use_ghost_paste && !force_clipboard_paste {
        send_unicode_text(text);
        return None;
    }

    let prev_clipboard = read_clipboard_unicode_text();
    if let Some(raw) = verbatim_for_winv {
        try_set_local_clipboard_text(raw, true);
        thread::sleep(Duration::from_millis(120));
    }
    try_set_local_clipboard_text(text, force_clipboard_paste);
    thread::sleep(Duration::from_millis(20));
    send_ctrl_v();

    if let Some(prev) = prev_clipboard {
        if !force_clipboard_paste {
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(260));
                try_set_local_clipboard_text(&prev, false);
            });
        }
    }
    None
}
