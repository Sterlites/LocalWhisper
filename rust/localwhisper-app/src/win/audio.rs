use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use windows::Win32::Media::Audio::{
    waveInAddBuffer, waveInClose, waveInGetDevCapsW, waveInGetNumDevs, waveInOpen,
    waveInPrepareHeader, waveInReset, waveInStart, waveInStop, waveInUnprepareHeader,
    CALLBACK_FUNCTION, CALLBACK_NULL, HWAVEIN, WAVEFORMATEX, WAVEHDR, WAVEINCAPSW,
    WAVE_FORMAT_PCM,
};

const WIM_DATA: u32 = 0x03C0;

const VIRTUAL_BLOCKLIST: &[&str] = &[
    "voicemod", "virtual", "vb-audio", "cable ", "stereo mix",
    "wave link", "krisp", "rtx voice", "broadcast", "sonar", "scream",
];

const BLUETOOTH_HINTS: &[&str] = &[
    "hands-free", "headset (", "headset ", "airpods", "buds", "bluetooth",
];

const HARDWARE_PREFERRED: &[&str] = &[
    "microphone array", "intel", "realtek", "usb", "yeti",
    "shure", "rode", "fifine", "hyperx", "samson", "elgato", "microphone",
];

pub fn select_best_hardware_mic() -> Option<(u32, String)> {
    let count = unsafe { waveInGetNumDevs() };
    let mut best: Option<(i32, u32, String)> = None;

    for id in 0..count {
        let mut caps = WAVEINCAPSW::default();
        let rc = unsafe {
            waveInGetDevCapsW(
                id as usize,
                &mut caps,
                std::mem::size_of::<WAVEINCAPSW>() as u32,
            )
        };
        if rc != 0 {
            continue;
        }
        let pname = caps.szPname;
        let end = pname.iter().position(|&c| c == 0).unwrap_or(pname.len());
        let name = String::from_utf16_lossy(&pname[..end]).trim().to_string();
        let lower = name.to_ascii_lowercase();
        if lower.is_empty() || VIRTUAL_BLOCKLIST.iter().any(|b| lower.contains(b)) {
            continue;
        }
        let mut score = if BLUETOOTH_HINTS.iter().any(|h| lower.contains(h)) {
            50
        } else {
            let mut s = 300;
            if lower.contains("microphone array") {
                s += 40;
            }
            for p in HARDWARE_PREFERRED {
                if lower.contains(p) {
                    s += 20;
                }
            }
            s
        };
        if id == 0 {
            score += 5;
        }
        if probe_open_16k_mono(id) && best.as_ref().map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, id, name));
        }
    }

    best.map(|(_, id, name)| (id, name))
}

fn format_16k_mono() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: 16000,
        nAvgBytesPerSec: 32000,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}

fn probe_open_16k_mono(dev_id: u32) -> bool {
    let fmt = format_16k_mono();
    let mut h = HWAVEIN::default();
    let rc = unsafe { waveInOpen(Some(&mut h), dev_id, &fmt, 0, 0, CALLBACK_NULL) };
    if rc == 0 && !h.is_invalid() {
        unsafe {
            let _ = waveInClose(h);
        }
        true
    } else {
        false
    }
}

struct SharedCapture {
    recording: bool,
    preroll_cap: usize,
    preroll: VecDeque<f32>,
    recorded: Vec<f32>,
    audio_level: f32,
    hpf_prev_x: f32,
    hpf_prev_y: f32,
}

pub struct WaveRecorder {
    shared: Arc<Mutex<SharedCapture>>,
    hwave: HWAVEIN,
    buffers: Vec<Box<[i16; 1600]>>,
    headers: Vec<Box<WAVEHDR>>,
    keep_warm: bool,
}

unsafe impl Send for WaveRecorder {}

impl WaveRecorder {
    pub fn new(preroll_ms: usize) -> Self {
        let preroll_cap = (16000 * preroll_ms.clamp(100, 1000)) / 1000;
        Self {
            shared: Arc::new(Mutex::new(SharedCapture {
                recording: false,
                preroll_cap,
                preroll: VecDeque::with_capacity(preroll_cap + 1600),
                recorded: Vec::new(),
                audio_level: 0.0,
                hpf_prev_x: 0.0,
                hpf_prev_y: 0.0,
            })),
            hwave: HWAVEIN::default(),
            buffers: Vec::new(),
            headers: Vec::new(),
            keep_warm: false,
        }
    }

    pub fn audio_level(&self) -> f32 {
        self.shared.lock().map(|s| s.audio_level).unwrap_or(0.0)
    }

    pub fn set_keep_warm(&mut self, warm: bool) -> Result<(), String> {
        self.keep_warm = warm;
        if warm && self.hwave.is_invalid() {
            self.open_device()?;
        } else if !warm && !self.hwave.is_invalid() {
            let rec = self.shared.lock().map(|s| s.recording).unwrap_or(false);
            if !rec {
                self.close_device();
            }
        }
        Ok(())
    }

    pub fn start_recording(&mut self) -> Result<(), String> {
        if self.hwave.is_invalid() {
            self.open_device()?;
        }
        if let Ok(mut s) = self.shared.lock() {
            s.recorded.clear();
            let pre: Vec<f32> = s.preroll.iter().copied().collect();
            s.recorded.extend(pre);
            s.recording = true;
        }
        Ok(())
    }

    pub fn stop_recording(&mut self, save_last_wav: bool, data_dir: &Path) -> Vec<f32> {
        let mut pcm = if let Ok(mut s) = self.shared.lock() {
            s.recording = false;
            std::mem::take(&mut s.recorded)
        } else {
            Vec::new()
        };

        if !self.keep_warm {
            self.close_device();
        }

        // Soft-limiter gain normalization + 250 ms trailing silence pad
        normalize_soft_limit(&mut pcm);
        pcm.extend(std::iter::repeat_n(0.0f32, 4000)); // 250ms @ 16kHz

        if save_last_wav && !pcm.is_empty() {
            let _ = write_wav_16k_mono(&data_dir.join("last_capture.wav"), &pcm);
        }
        pcm
    }

    pub fn cancel_recording(&mut self) {
        if let Ok(mut s) = self.shared.lock() {
            s.recording = false;
            s.recorded.clear();
        }
        if !self.keep_warm {
            self.close_device();
        }
    }

    pub fn stop_all(&mut self) {
        self.keep_warm = false;
        self.cancel_recording();
        self.close_device();
    }

    fn open_device(&mut self) -> Result<(), String> {
        let (dev_id, _name) =
            select_best_hardware_mic().ok_or_else(|| "No hardware microphone found".to_string())?;
        let fmt = format_16k_mono();
        let mut h = HWAVEIN::default();
        let ctx_ptr = Arc::as_ptr(&self.shared) as usize;
        let rc = unsafe {
            waveInOpen(
                Some(&mut h),
                dev_id,
                &fmt,
                wave_in_proc as usize,
                ctx_ptr,
                CALLBACK_FUNCTION,
            )
        };
        if rc != 0 {
            return Err(format!("waveInOpen failed (rc={rc})"));
        }
        self.hwave = h;
        self.buffers.clear();
        self.headers.clear();

        for _ in 0..4 {
            let mut buf = Box::new([0i16; 1600]); // 100ms chunks
            let mut hdr = Box::new(WAVEHDR {
                lpData: windows::core::PSTR(buf.as_mut_ptr() as *mut u8),
                dwBufferLength: (1600 * 2) as u32,
                ..Default::default()
            });
            unsafe {
                let _ = waveInPrepareHeader(
                    self.hwave,
                    hdr.as_mut(),
                    std::mem::size_of::<WAVEHDR>() as u32,
                );
                let _ = waveInAddBuffer(
                    self.hwave,
                    hdr.as_mut(),
                    std::mem::size_of::<WAVEHDR>() as u32,
                );
            }
            self.buffers.push(buf);
            self.headers.push(hdr);
        }
        unsafe {
            let _ = waveInStart(self.hwave);
        }
        Ok(())
    }

    fn close_device(&mut self) {
        if self.hwave.is_invalid() {
            return;
        }
        unsafe {
            let _ = waveInStop(self.hwave);
            let _ = waveInReset(self.hwave);
            for hdr in &mut self.headers {
                let _ = waveInUnprepareHeader(
                    self.hwave,
                    hdr.as_mut(),
                    std::mem::size_of::<WAVEHDR>() as u32,
                );
            }
            let _ = waveInClose(self.hwave);
        }
        self.hwave = HWAVEIN::default();
        self.headers.clear();
        self.buffers.clear();
    }
}

unsafe extern "system" fn wave_in_proc(
    hwi: HWAVEIN,
    u_msg: u32,
    dw_instance: usize,
    dw_param1: usize,
    _dw_param2: usize,
) {
    if u_msg != WIM_DATA || dw_instance == 0 || dw_param1 == 0 {
        return;
    }
    let hdr = unsafe { &mut *(dw_param1 as *mut WAVEHDR) };
    let shared = unsafe { &*(dw_instance as *const Mutex<SharedCapture>) };

    let sample_count = (hdr.dwBytesRecorded as usize) / 2;
    if sample_count > 0 && !hdr.lpData.0.is_null() {
        let pcm_i16 = unsafe { std::slice::from_raw_parts(hdr.lpData.0 as *const i16, sample_count) };
        if let Ok(mut s) = shared.lock() {
            let mut sum_sq = 0.0f64;
            for &raw in pcm_i16 {
                let x = raw as f32 / 32768.0;
                // 1st-order ~80Hz high-pass filter
                let y = 0.969 * (s.hpf_prev_y + x - s.hpf_prev_x);
                s.hpf_prev_x = x;
                s.hpf_prev_y = y;
                sum_sq += (y as f64) * (y as f64);

                s.preroll.push_back(y);
                while s.preroll.len() > s.preroll_cap {
                    s.preroll.pop_front();
                }
                if s.recording {
                    s.recorded.push(y);
                }
            }
            let rms = (sum_sq / sample_count as f64).sqrt() as f32;
            s.audio_level = (rms * 7.5).clamp(0.0, 1.0);
        }
    }

    unsafe {
        let _ = waveInAddBuffer(hwi, hdr, std::mem::size_of::<WAVEHDR>() as u32);
    }
}

fn normalize_soft_limit(pcm: &mut [f32]) {
    let peak = pcm.iter().fold(0.0f32, |acc, &x| acc.max(x.abs()));
    if peak < 1e-4 {
        return;
    }
    let gain = (0.85 / peak).clamp(1.0, 4.0);
    for s in pcm.iter_mut() {
        *s = (*s * gain).tanh();
    }
}

fn write_wav_16k_mono(path: &Path, pcm: &[f32]) -> std::io::Result<()> {
    let data_bytes = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&16000u32.to_le_bytes());
    out.extend_from_slice(&32000u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in pcm {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    fs::write(path, out)
}
