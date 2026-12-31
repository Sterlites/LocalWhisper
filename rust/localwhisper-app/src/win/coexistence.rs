use localwhisper_core::diagnostics::PrivacyLogManager;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED};
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_ACCESS_RIGHTS};

const SYNCHRONIZE: SYNCHRONIZATION_ACCESS_RIGHTS = SYNCHRONIZATION_ACCESS_RIGHTS(0x0010_0000);

pub const GROQ_WHISPER_MUTEX: &str = r"Local\GroqWhisperWinD_SingleInstance";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Strictly read-only detection of a running GroqWhisper daemon via its named mutex.
pub fn is_groq_whisper_mutex_present() -> bool {
    let wide: Vec<u16> = GROQ_WHISPER_MUTEX
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    match unsafe { OpenMutexW(SYNCHRONIZE, false, PCWSTR(wide.as_ptr())) } {
        Ok(h) => {
            unsafe {
                let _ = CloseHandle(h);
            }
            true
        }
        Err(_) => unsafe { GetLastError() == ERROR_ACCESS_DENIED },
    }
}

pub fn stop_groq_whisper_and_wait(logs: &PrivacyLogManager, wait_ms: u64) -> bool {
    logs.log_daemon("COEXISTENCE_STOP_REQUESTED target=GroqWhisper");
    let script = "Get-CimInstance Win32_Process -Filter \"Name='pwsh.exe' OR Name='powershell.exe'\" \
                  | Where-Object { $_.CommandLine -like '*GroqWhisper.ps1*' } \
                  | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";
    let _ = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let deadline = Instant::now() + Duration::from_millis(wait_ms);
    while Instant::now() < deadline {
        if !is_groq_whisper_mutex_present() {
            return true;
        }
        thread::sleep(Duration::from_millis(120));
    }
    !is_groq_whisper_mutex_present()
}
