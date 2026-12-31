use chrono::{Local, NaiveDate};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct LocalErrorInfo {
    pub timestamp: String,
    pub kind: String,
    pub hud_text: String,
    pub title: String,
    pub summary: String,
    pub suggestion: String,
    pub details: String,
}

impl LocalErrorInfo {
    pub fn new(kind: &str, title: &str, summary: &str, suggestion: &str, details: &str) -> Self {
        Self {
            timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            kind: kind.to_string(),
            hud_text: format!("{title} (click for details)"),
            title: title.to_string(),
            summary: summary.to_string(),
            suggestion: suggestion.to_string(),
            details: details.to_string(),
        }
    }

    pub fn to_diagnostics_text(&self) -> String {
        let mut lines = vec![
            "LocalWhisper Error Diagnostics (100% Offline)".to_string(),
            format!("Time: {}", self.timestamp),
            format!("Kind: {}", self.kind),
            format!("Title: {}", self.title),
        ];
        if !self.summary.is_empty() {
            lines.push(format!("Summary: {}", self.summary));
        }
        if !self.suggestion.is_empty() {
            lines.push(format!("Action: {}", self.suggestion));
        }
        if !self.details.is_empty() {
            lines.push(format!("Details: {}", self.details));
        }
        lines.join("\n")
    }
}

#[derive(Debug, Clone)]
pub struct LocalTelemetrySnapshot {
    pub language_mode: String,
    pub active_packs: String,
    pub daily_clips: usize,
    pub daily_words: usize,
    pub daily_audio_sec: f64,
    pub last_inference_ms: u64,
    pub avg_inference_ms: f64,
    pub avg_rtf: f64,
    pub process_ram_mb: f64,
    /// Architectural guarantee: zero network crates, zero external egress.
    pub bytes_sent_external: u64,
}

struct TelemetryState {
    day: NaiveDate,
    clips: usize,
    words: usize,
    audio_sec: f64,
    last_ms: u64,
    total_ms: f64,
    total_rtf: f64,
}

pub struct LocalTelemetryEngine {
    state: Mutex<TelemetryState>,
}

impl Default for LocalTelemetryEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalTelemetryEngine {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(TelemetryState {
                day: Local::now().date_naive(),
                clips: 0,
                words: 0,
                audio_sec: 0.0,
                last_ms: 0,
                total_ms: 0.0,
                total_rtf: 0.0,
            }),
        }
    }

    pub fn record(&self, inference_ms: u64, audio_sec: f64, transcript: &str) {
        let mut st = self.state.lock().unwrap();
        let today = Local::now().date_naive();
        if today != st.day {
            st.day = today;
            st.clips = 0;
            st.words = 0;
            st.audio_sec = 0.0;
            st.total_ms = 0.0;
            st.total_rtf = 0.0;
        }
        st.clips += 1;
        st.words += transcript.split_whitespace().count();
        st.audio_sec += audio_sec.max(0.1);
        st.last_ms = inference_ms;
        st.total_ms += inference_ms as f64;
        if audio_sec > 0.0 {
            st.total_rtf += (inference_ms as f64 / 1000.0) / audio_sec;
        }
    }

    pub fn get_snapshot(
        &self,
        language_mode: &str,
        active_packs: &str,
        process_ram_mb: f64,
    ) -> LocalTelemetrySnapshot {
        let st = self.state.lock().unwrap();
        LocalTelemetrySnapshot {
            language_mode: language_mode.to_string(),
            active_packs: active_packs.to_string(),
            daily_clips: st.clips,
            daily_words: st.words,
            daily_audio_sec: st.audio_sec,
            last_inference_ms: st.last_ms,
            avg_inference_ms: if st.clips > 0 {
                st.total_ms / st.clips as f64
            } else {
                0.0
            },
            avg_rtf: if st.clips > 0 {
                st.total_rtf / st.clips as f64
            } else {
                0.0
            },
            process_ram_mb,
            bytes_sent_external: 0,
        }
    }

    pub fn reset(&self) {
        let mut st = self.state.lock().unwrap();
        st.clips = 0;
        st.words = 0;
        st.audio_sec = 0.0;
        st.last_ms = 0;
        st.total_ms = 0.0;
        st.total_rtf = 0.0;
    }
}

pub struct PrivacyLogManager {
    app_dir: PathBuf,
    lock: Mutex<()>,
}

const TRANSIENT_FILES: &[&str] = &["perf.log", "debug.log", "last_capture.wav", "prompt_mode.log"];
const MAX_PERF_LINES: usize = 25;

impl PrivacyLogManager {
    pub fn new(app_dir: &Path) -> Self {
        Self {
            app_dir: app_dir.to_path_buf(),
            lock: Mutex::new(()),
        }
    }

    /// Logs operational events only — never spoken transcripts.
    pub fn log_daemon(&self, event_line: &str) {
        let _guard = self.lock.lock().unwrap();
        let _ = fs::create_dir_all(&self.app_dir);
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
        let path = self.app_dir.join("daemon.log");
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{ts} | {event_line}");
        }
    }

    pub fn log_perf(&self, line: &str) {
        let _guard = self.lock.lock().unwrap();
        let _ = fs::create_dir_all(&self.app_dir);
        let ts = Local::now().format("%H:%M:%S");
        let path = self.app_dir.join("perf.log");
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(f, "{ts} | {line}");
        }
        if let Ok(content) = fs::read_to_string(&path) {
            let lines: Vec<&str> = content.lines().collect();
            if lines.len() > MAX_PERF_LINES {
                let trimmed = lines[lines.len() - MAX_PERF_LINES..].join("\n") + "\n";
                let _ = fs::write(&path, trimmed.as_bytes());
            }
        }
    }

    pub fn purge_transient_logs(&self) {
        let _guard = self.lock.lock().unwrap();
        for file in TRANSIENT_FILES {
            let full = self.app_dir.join(file);
            if full.exists() {
                let _ = fs::remove_file(full);
            }
        }
    }
}
