use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::{
    waveInAddBuffer, waveInClose, waveInGetDevCapsW, waveInGetNumDevs, waveInOpen,
    waveInPrepareHeader, waveInReset, waveInStart, waveInStop, waveInUnprepareHeader,
    CALLBACK_EVENT, CALLBACK_NULL, HWAVEIN, WAVEFORMATEX, WAVEHDR, WAVEINCAPSW, WAVE_FORMAT_PCM,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

const SAMPLE_RATE: usize = 16000;
const BUF_BYTES: usize = 640; // 20 ms at 16 kHz, 16-bit mono (matches WaveRecorder.cs)
const BUF_COUNT: usize = 8;
const WHDR_DONE: u32 = 0x0000_0001;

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
        nSamplesPerSec: SAMPLE_RATE as u32,
        nAvgBytesPerSec: (SAMPLE_RATE * 2) as u32,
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

pub struct CaptureResult {
    pub pcm: Vec<f32>,
    pub audio_sec: f64,
    pub raw_peak_db: f64,
    pub applied_gain: f32,
    pub preroll_ms: usize,
}

struct SharedCapture {
    recording: bool,
    keep_warm: bool,
    preroll: Vec<u8>,
    preroll_pos: usize,
    preroll_len: usize,
    last_preroll_ms: usize,
    recorded_bytes: Vec<u8>,
    audio_level: f32,
    live_tx: Option<Sender<Vec<f32>>>,
}

struct CaptureThreadState {
    hwave: HWAVEIN,
    wait_event: HANDLE,
    capturing: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

unsafe impl Send for CaptureThreadState {}

pub struct WaveRecorder {
    shared: Arc<Mutex<SharedCapture>>,
    active: Option<CaptureThreadState>,
    keep_warm: bool,
    device_name: String,
}

unsafe impl Send for WaveRecorder {}

impl WaveRecorder {
    pub fn new(preroll_ms: usize) -> Self {
        let clamped = preroll_ms.clamp(100, 1000);
        let preroll_bytes = clamped * 32; // 32 bytes/ms @ 16 kHz 16-bit mono
        Self {
            shared: Arc::new(Mutex::new(SharedCapture {
                recording: false,
                keep_warm: false,
                preroll: vec![0u8; preroll_bytes],
                preroll_pos: 0,
                preroll_len: 0,
                last_preroll_ms: 0,
                recorded_bytes: Vec::with_capacity(65536),
                audio_level: 0.0,
                live_tx: None,
            })),
            active: None,
            keep_warm: false,
            device_name: String::new(),
        }
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn audio_level(&self) -> f32 {
        self.shared.lock().map(|s| s.audio_level).unwrap_or(0.0)
    }

    pub fn set_keep_warm(&mut self, enabled: bool) -> Result<(), String> {
        self.keep_warm = enabled;
        if let Ok(mut s) = self.shared.lock() {
            s.keep_warm = enabled;
        }
        if enabled && self.active.is_none() {
            self.open_device()?;
        } else if !enabled {
            let is_rec = self.shared.lock().map(|s| s.recording).unwrap_or(false);
            if !is_rec && self.active.is_some() {
                self.close_device();
            }
        }
        Ok(())
    }

    pub fn start_recording(&mut self, live_tx: Option<Sender<Vec<f32>>>) -> Result<(), String> {
        if self.active.is_none() {
            self.open_device()?;
        }
        if let Ok(mut s) = self.shared.lock() {
            s.recorded_bytes.clear();
            if s.keep_warm && s.preroll_len > 0 {
                let cap = s.preroll.len();
                let start = (s.preroll_pos + cap - s.preroll_len) % cap;
                let first = s.preroll_len.min(cap - start);
                let mut pre = Vec::with_capacity(s.preroll_len);
                pre.extend_from_slice(&s.preroll[start..start + first]);
                if first < s.preroll_len {
                    pre.extend_from_slice(&s.preroll[..s.preroll_len - first]);
                }
                s.recorded_bytes.extend_from_slice(&pre);
                s.last_preroll_ms = s.preroll_len / 32;
            } else {
                s.last_preroll_ms = 0;
            }
            s.live_tx = live_tx;
            s.recording = true;
        }
        Ok(())
    }

    pub fn stop_recording(&mut self, save_last_wav: bool, data_dir: &Path) -> CaptureResult {
        // Flush trailing 20ms buffers (matches WaveRecorder.cs Thread.Sleep(65))
        thread::sleep(Duration::from_millis(65));
        if !self.keep_warm {
            self.close_device();
        }
        let (raw_bytes, preroll_ms) = if let Ok(mut s) = self.shared.lock() {
            s.recording = false;
            s.live_tx = None;
            s.preroll_len = 0;
            s.preroll_pos = 0;
            s.audio_level = 0.0;
            let pr = s.last_preroll_ms;
            (std::mem::take(&mut s.recorded_bytes), pr)
        } else {
            (Vec::new(), 0)
        };

        if raw_bytes.len() < 640 {
            return CaptureResult {
                pcm: Vec::new(),
                audio_sec: 0.0,
                raw_peak_db: -96.0,
                applied_gain: 1.0,
                preroll_ms,
            };
        }

        let (pcm, raw_peak_db, applied_gain) = condition_audio(&raw_bytes);
        let audio_sec = pcm.len() as f64 / SAMPLE_RATE as f64;
        if save_last_wav && !pcm.is_empty() {
            let _ = write_wav_16k_mono(&data_dir.join("last_capture.wav"), &pcm);
        }
        CaptureResult {
            pcm,
            audio_sec,
            raw_peak_db,
            applied_gain,
            preroll_ms,
        }
    }

    pub fn cancel_recording(&mut self) {
        if let Ok(mut s) = self.shared.lock() {
            s.recording = false;
            s.live_tx = None;
            s.recorded_bytes.clear();
            s.preroll_len = 0;
            s.preroll_pos = 0;
            s.audio_level = 0.0;
        }
        if !self.keep_warm && self.active.is_some() {
            self.close_device();
        }
    }

    pub fn stop_all(&mut self) {
        self.keep_warm = false;
        if let Ok(mut s) = self.shared.lock() {
            s.keep_warm = false;
        }
        self.cancel_recording();
        self.close_device();
    }

    fn open_device(&mut self) -> Result<(), String> {
        let (dev_id, name) =
            select_best_hardware_mic().ok_or_else(|| "No hardware microphone found".to_string())?;
        self.device_name = name;
        let fmt = format_16k_mono();
        let wait_event = unsafe { CreateEventW(None, false, false, None) }
            .map_err(|e| format!("CreateEventW failed: {e}"))?;

        let mut h = HWAVEIN::default();
        let rc = unsafe {
            waveInOpen(
                Some(&mut h),
                dev_id,
                &fmt,
                wait_event.0 as usize,
                0,
                CALLBACK_EVENT,
            )
        };
        if rc != 0 || h.is_invalid() {
            unsafe {
                let _ = CloseHandle(wait_event);
            }
            return Err(format!("Mic open failed (waveInOpen rc={rc})"));
        }

        let capturing = Arc::new(AtomicBool::new(true));
        let cap_flag = capturing.clone();
        let shared = self.shared.clone();
        let h_raw = h.0 as usize;
        let ev_raw = wait_event.0 as usize;

        let worker = thread::Builder::new()
            .name("lw-wavein".into())
            .spawn(move || {
                capture_loop(
                    HWAVEIN(h_raw as *mut core::ffi::c_void),
                    HANDLE(ev_raw as *mut core::ffi::c_void),
                    cap_flag,
                    shared,
                );
            })
            .map_err(|e| format!("Failed to spawn capture thread: {e}"))?;

        self.active = Some(CaptureThreadState {
            hwave: h,
            wait_event,
            capturing,
            worker: Some(worker),
        });
        Ok(())
    }

    fn close_device(&mut self) {
        let Some(mut act) = self.active.take() else {
            return;
        };
        act.capturing.store(false, Ordering::SeqCst);
        unsafe {
            let _ = waveInStop(act.hwave);
            let _ = waveInReset(act.hwave);
            let _ = SetEvent(act.wait_event);
        }
        if let Some(worker) = act.worker.take() {
            let _ = worker.join();
        }
        unsafe {
            let _ = waveInClose(act.hwave);
            let _ = CloseHandle(act.wait_event);
        }
    }
}

fn capture_loop(
    hwave: HWAVEIN,
    wait_event: HANDLE,
    capturing: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedCapture>>,
) {
    let hdr_size = std::mem::size_of::<WAVEHDR>() as u32;
    let mut buffers: Vec<Box<[u8; BUF_BYTES]>> = Vec::with_capacity(BUF_COUNT);
    let mut headers: Vec<Box<WAVEHDR>> = Vec::with_capacity(BUF_COUNT);

    for _ in 0..BUF_COUNT {
        let mut buf = Box::new([0u8; BUF_BYTES]);
        let mut hdr = Box::new(WAVEHDR {
            lpData: windows::core::PSTR(buf.as_mut_ptr()),
            dwBufferLength: BUF_BYTES as u32,
            ..Default::default()
        });
        unsafe {
            let _ = waveInPrepareHeader(hwave, hdr.as_mut(), hdr_size);
            let _ = waveInAddBuffer(hwave, hdr.as_mut(), hdr_size);
        }
        buffers.push(buf);
        headers.push(hdr);
    }

    if unsafe { waveInStart(hwave) } != 0 {
        for hdr in &mut headers {
            unsafe {
                let _ = waveInUnprepareHeader(hwave, hdr.as_mut(), hdr_size);
            }
        }
        return;
    }

    while capturing.load(Ordering::Relaxed) {
        unsafe {
            let _ = WaitForSingleObject(wait_event, 25);
        }
        let requeue = capturing.load(Ordering::Relaxed);
        drain_buffers(hwave, &mut buffers, &mut headers, hdr_size, requeue, &shared);
    }

    // Final drain and unprepare before waveInClose
    drain_buffers(hwave, &mut buffers, &mut headers, hdr_size, false, &shared);
    for hdr in &mut headers {
        unsafe {
            let _ = waveInUnprepareHeader(hwave, hdr.as_mut(), hdr_size);
        }
    }
}

fn drain_buffers(
    hwave: HWAVEIN,
    buffers: &mut [Box<[u8; BUF_BYTES]>],
    headers: &mut [Box<WAVEHDR>],
    hdr_size: u32,
    requeue: bool,
    shared: &Arc<Mutex<SharedCapture>>,
) {
    for i in 0..headers.len() {
        if (headers[i].dwFlags & WHDR_DONE) == 0 {
            continue;
        }
        let recorded = (headers[i].dwBytesRecorded as usize).min(BUF_BYTES);
        if recorded > 0 {
            process_chunk(&buffers[i][..recorded], shared);
        }
        if requeue {
            unsafe {
                let _ = waveInUnprepareHeader(hwave, headers[i].as_mut(), hdr_size);
            }
            headers[i].dwFlags = 0;
            headers[i].dwBytesRecorded = 0;
            unsafe {
                let _ = waveInPrepareHeader(hwave, headers[i].as_mut(), hdr_size);
                let _ = waveInAddBuffer(hwave, headers[i].as_mut(), hdr_size);
            }
        }
    }
}

fn process_chunk(data: &[u8], shared: &Arc<Mutex<SharedCapture>>) {
    let sample_count = data.len() / 2;
    if sample_count == 0 {
        return;
    }
    let mut sum_sq = 0.0f64;
    for i in 0..sample_count {
        let s = i16::from_le_bytes([data[i * 2], data[i * 2 + 1]]) as f64;
        sum_sq += s * s;
    }
    let level = ((sum_sq / sample_count as f64).sqrt() / 32768.0 * 7.0).clamp(0.0, 1.0) as f32;

    let live_tx_clone = if let Ok(mut s) = shared.lock() {
        s.audio_level = level;
        if s.recording {
            s.recorded_bytes.extend_from_slice(data);
            s.live_tx.clone()
        } else if s.keep_warm && !s.preroll.is_empty() {
            let cap = s.preroll.len();
            let mut offset = 0;
            while offset < data.len() {
                let chunk = (data.len() - offset).min(cap - s.preroll_pos);
                let pos = s.preroll_pos;
                s.preroll[pos..pos + chunk].copy_from_slice(&data[offset..offset + chunk]);
                s.preroll_pos = (pos + chunk) % cap;
                s.preroll_len = cap.min(s.preroll_len + chunk);
                offset += chunk;
            }
            None
        } else {
            None
        }
    } else {
        None
    };

    if let Some(tx) = live_tx_clone {
        let mut pcm_f = Vec::with_capacity(sample_count);
        for i in 0..sample_count {
            let sv = i16::from_le_bytes([data[i * 2], data[i * 2 + 1]]);
            pcm_f.push(sv as f32 / 32768.0);
        }
        let _ = tx.send(pcm_f);
    }
}

/// Exact parity with C# WaveRecorder.ConditionAudio:
/// 1st-order ~80Hz HPF (alpha = 0.969), peak-based gain normalization (only when 0.008 < peak < 0.85,
/// capped at 6x), soft-limiter ONLY above |0.92|, and 80-sample fade-in/fade-out.
fn condition_audio(pcm_bytes: &[u8]) -> (Vec<f32>, f64, f32) {
    let n = pcm_bytes.len() / 2;
    let mut samples = vec![0.0f32; n];
    const HP_ALPHA: f32 = 0.969;
    let mut prev_in = 0.0f32;
    let mut prev_out = 0.0f32;
    let mut peak = 0.0f32;

    for i in 0..n {
        let x = i16::from_le_bytes([pcm_bytes[i * 2], pcm_bytes[i * 2 + 1]]) as f32 / 32768.0;
        let y = HP_ALPHA * (prev_out + x - prev_in);
        prev_in = x;
        prev_out = y;
        samples[i] = y;
        let a = y.abs();
        if a > peak {
            peak = a;
        }
    }

    let raw_peak_db = if peak > 1e-6 { 20.0 * (peak as f64).log10() } else { -96.0 };
    let gain = if peak > 0.008 && peak < 0.85 {
        (0.85 / peak).min(6.0)
    } else {
        1.0
    };
    let fade = 80.min(n / 4);

    for i in 0..n {
        let mut v = samples[i] * gain;
        if v > 0.92 {
            v = 0.92 + 0.08 * ((v - 0.92) / 0.08).tanh();
        } else if v < -0.92 {
            v = -0.92 + 0.08 * ((v + 0.92) / 0.08).tanh();
        }
        if fade > 0 {
            if i < fade {
                v *= i as f32 / fade as f32;
            } else if i >= n - fade {
                v *= (n - 1 - i) as f32 / fade as f32;
            }
        }
        samples[i] = v;
    }
    (samples, raw_peak_db, gain)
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
    out.extend_from_slice(&(SAMPLE_RATE as u32).to_le_bytes());
    out.extend_from_slice(&((SAMPLE_RATE * 2) as u32).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in pcm {
        let clamped = (s * 32767.0).round().clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&clamped.to_le_bytes());
    }
    fs::write(path, out)
}
