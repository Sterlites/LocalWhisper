#![allow(dead_code)]

use localwhisper_core::router::{AsrPackBackend, LanguageDetectorBackend, LidResult};
use localwhisper_core::streaming::{StreamingEventAccumulator, StreamingUpdate};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::Mutex;

// Ensure the statically linked `tinyasr` crate (with `c-api` feature) is linked into this binary.
extern crate tinyasr;

#[repr(C)]
pub struct TinyAsrModels {
    _private: [u8; 0],
}
#[repr(C)]
pub struct TinyAsrSession {
    _private: [u8; 0],
}
#[repr(C)]
pub struct TinyAsrFile {
    _private: [u8; 0],
}
#[repr(C)]
pub struct TinylidModel {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn tinyasr_version() -> u32;
    fn tinyasr_load(
        asr: *const u8,
        asr_len: usize,
        vad: *const u8,
        vad_len: usize,
        err: *mut c_char,
        err_len: usize,
    ) -> *mut TinyAsrModels;
    fn tinyasr_set_para(
        m: *mut TinyAsrModels,
        para: *const u8,
        para_len: usize,
        err: *mut c_char,
        err_len: usize,
    ) -> c_int;
    fn tinyasr_set_threads(m: *mut TinyAsrModels, threads: u32);
    fn tinyasr_free(m: *mut TinyAsrModels);

    fn tinyasr_file_new(
        m: *const TinyAsrModels,
        lang: *const c_char,
        beam: u32,
        err: *mut c_char,
        err_len: usize,
    ) -> *mut TinyAsrFile;
    fn tinyasr_file_set_context(
        f: *mut TinyAsrFile,
        title: *const c_char,
        description: *const c_char,
        caption: *const c_char,
        score: f32,
    );
    fn tinyasr_file_push(f: *mut TinyAsrFile, pcm: *const f32, n: usize);
    fn tinyasr_file_finish(f: *mut TinyAsrFile);
    fn tinyasr_file_next(f: *mut TinyAsrFile) -> *const c_char;
    fn tinyasr_file_free(f: *mut TinyAsrFile);

    fn tinyasr_session_new(
        m: *const TinyAsrModels,
        lang: *const c_char,
        clock: *const c_void,
        beam: u32,
        low_cpu: c_int,
        err: *mut c_char,
        err_len: usize,
    ) -> *mut TinyAsrSession;
    fn tinyasr_session_set_context(
        s: *mut TinyAsrSession,
        title: *const c_char,
        description: *const c_char,
        caption: *const c_char,
        score: f32,
    );
    fn tinyasr_session_push(s: *mut TinyAsrSession, pcm: *const f32, n: usize) -> *const c_char;
    fn tinyasr_session_finish(s: *mut TinyAsrSession) -> *const c_char;
    fn tinyasr_session_free(s: *mut TinyAsrSession);

    fn tinylid_load(model: *const u8, len: usize) -> *mut TinylidModel;
    fn tinylid_set_vad(m: *mut TinylidModel, vad: *const u8, len: usize) -> i32;
    fn tinylid_set_threads(m: *mut TinylidModel, threads: u32);
    fn tinylid_detect(
        m: *const TinylidModel,
        audio: *const f32,
        n: usize,
        candidates: *const c_char,
        lang_out: *mut c_char,
        lang_len: usize,
        p_out: *mut f32,
    ) -> i32;
    fn tinylid_free(m: *mut TinylidModel);
}

pub fn api_version() -> u32 {
    unsafe { tinyasr_version() }
}

fn err_buf_to_string(buf: &[c_char]) -> String {
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

pub struct StaticTinyAsrPack {
    pack_id: String,
    handle: *mut TinyAsrModels,
    lock: Mutex<()>,
}

unsafe impl Send for StaticTinyAsrPack {}
unsafe impl Sync for StaticTinyAsrPack {}

impl StaticTinyAsrPack {
    pub fn load_from_memory(
        pack_id: &str,
        asr_bytes: &[u8],
        vad_bytes: &[u8],
        para_bytes: Option<&[u8]>,
        threads: usize,
    ) -> Result<Self, String> {
        let mut err = [0 as c_char; 512];
        let handle = unsafe {
            tinyasr_load(
                asr_bytes.as_ptr(),
                asr_bytes.len(),
                vad_bytes.as_ptr(),
                vad_bytes.len(),
                err.as_mut_ptr(),
                err.len(),
            )
        };
        if handle.is_null() {
            return Err(format!(
                "tinyasr_load({pack_id}) failed: {}",
                err_buf_to_string(&err)
            ));
        }

        if let Some(pb) = para_bytes {
            let mut perr = [0 as c_char; 512];
            let ok = unsafe {
                tinyasr_set_para(handle, pb.as_ptr(), pb.len(), perr.as_mut_ptr(), perr.len())
            };
            if ok != 1 {
                unsafe { tinyasr_free(handle) };
                return Err(format!(
                    "tinyasr_set_para({pack_id}) failed: {}",
                    err_buf_to_string(&perr)
                ));
            }
        }

        unsafe { tinyasr_set_threads(handle, threads.clamp(1, 8) as u32) };
        Ok(Self {
            pack_id: pack_id.to_string(),
            handle,
            lock: Mutex::new(()),
        })
    }

    pub fn new_streaming_session(
        &self,
        lang: &str,
        beam_size: u32,
        low_cpu: bool,
        context_phrases: &str,
        context_score: f32,
    ) -> Result<StaticStreamingSession, String> {
        let _guard = self.lock.lock().map_err(|_| "pack lock poisoned".to_string())?;
        let c_lang = CString::new(lang).map_err(|e| e.to_string())?;
        let mut err = [0 as c_char; 512];
        let sess = unsafe {
            tinyasr_session_new(
                self.handle,
                c_lang.as_ptr(),
                ptr::null(),
                beam_size.clamp(1, 8),
                if low_cpu { 1 } else { 0 },
                err.as_mut_ptr(),
                err.len(),
            )
        };
        if sess.is_null() {
            return Err(format!(
                "tinyasr_session_new({lang}) failed: {}",
                err_buf_to_string(&err)
            ));
        }
        if !context_phrases.trim().is_empty() {
            if let Ok(c_ctx) = CString::new(context_phrases) {
                let score = if context_score > 0.0 {
                    context_score
                } else {
                    1.5
                };
                unsafe {
                    tinyasr_session_set_context(
                        sess,
                        c_ctx.as_ptr(),
                        ptr::null(),
                        ptr::null(),
                        score,
                    );
                }
            }
        }
        Ok(StaticStreamingSession {
            handle: sess,
            accumulator: StreamingEventAccumulator::new(),
        })
    }
}

impl Drop for StaticTinyAsrPack {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { tinyasr_free(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}

impl AsrPackBackend for StaticTinyAsrPack {
    fn pack_id(&self) -> &str {
        &self.pack_id
    }

    fn transcribe(
        &self,
        pcm16k_mono: &[f32],
        language: &str,
        beam_size: u32,
        context_phrases: &str,
        context_score: f32,
    ) -> String {
        if pcm16k_mono.is_empty() || self.handle.is_null() {
            return String::new();
        }
        let Ok(_guard) = self.lock.lock() else {
            return String::new();
        };
        let Ok(c_lang) = CString::new(language) else {
            return String::new();
        };
        let mut err = [0 as c_char; 512];
        let file = unsafe {
            tinyasr_file_new(
                self.handle,
                c_lang.as_ptr(),
                beam_size.clamp(1, 8),
                err.as_mut_ptr(),
                err.len(),
            )
        };
        if file.is_null() {
            return String::new();
        }

        if !context_phrases.trim().is_empty() {
            if let Ok(c_ctx) = CString::new(context_phrases) {
                let score = if context_score > 0.0 {
                    context_score
                } else {
                    1.5
                };
                unsafe {
                    tinyasr_file_set_context(file, c_ctx.as_ptr(), ptr::null(), ptr::null(), score);
                }
            }
        }

        let mut out = String::new();
        unsafe {
            tinyasr_file_push(file, pcm16k_mono.as_ptr(), pcm16k_mono.len());
            drain_file_pieces(file, &mut out);
            tinyasr_file_finish(file);
            drain_file_pieces(file, &mut out);
            tinyasr_file_free(file);
        }
        out.trim().to_string()
    }
}

unsafe fn drain_file_pieces(file: *mut TinyAsrFile, out: &mut String) {
    loop {
        let ptr = unsafe { tinyasr_file_next(file) };
        if ptr.is_null() {
            break;
        }
        let json = unsafe { CStr::from_ptr(ptr) }.to_string_lossy();
        if let Ok(serde_json::Value::Array(words)) = serde_json::from_str::<serde_json::Value>(&json)
        {
            for w in words {
                let text = w.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let join = w.get("join").and_then(|v| v.as_bool()).unwrap_or(false);
                if text.is_empty() {
                    continue;
                }
                if text == "\n" || text == "\n\n" {
                    out.push_str(text);
                    continue;
                }
                let last_ws = out.chars().last().map(|c| c.is_whitespace()).unwrap_or(true);
                if !join && !out.is_empty() && !last_ws && !text.starts_with(' ') {
                    out.push(' ');
                }
                out.push_str(text);
            }
        }
    }
}

pub struct StaticStreamingSession {
    handle: *mut TinyAsrSession,
    accumulator: StreamingEventAccumulator,
}

unsafe impl Send for StaticStreamingSession {}

impl StaticStreamingSession {
    pub fn push(&mut self, pcm16k_mono: &[f32]) -> StreamingUpdate {
        if pcm16k_mono.is_empty() || self.handle.is_null() {
            return self.accumulator.apply_events_json(None);
        }
        let ptr = unsafe { tinyasr_session_push(self.handle, pcm16k_mono.as_ptr(), pcm16k_mono.len()) };
        let json = if ptr.is_null() {
            None
        } else {
            Some(unsafe { CStr::from_ptr(ptr) }.to_string_lossy())
        };
        self.accumulator.apply_events_json(json.as_deref())
    }

    pub fn finish(&mut self) -> StreamingUpdate {
        if self.handle.is_null() {
            return self.accumulator.apply_events_json(None);
        }
        let ptr = unsafe { tinyasr_session_finish(self.handle) };
        let json = if ptr.is_null() {
            None
        } else {
            Some(unsafe { CStr::from_ptr(ptr) }.to_string_lossy())
        };
        self.accumulator.apply_events_json(json.as_deref())
    }
}

impl Drop for StaticStreamingSession {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { tinyasr_session_free(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}

pub struct StaticTinyLid {
    handle: *mut TinylidModel,
    lock: Mutex<()>,
}

unsafe impl Send for StaticTinyLid {}
unsafe impl Sync for StaticTinyLid {}

impl StaticTinyLid {
    pub fn load_from_memory(
        lid_bytes: &[u8],
        vad_bytes: &[u8],
        threads: usize,
    ) -> Result<Self, String> {
        let handle = unsafe { tinylid_load(lid_bytes.as_ptr(), lid_bytes.len()) };
        if handle.is_null() {
            return Err("tinylid_load failed".into());
        }
        let rc = unsafe { tinylid_set_vad(handle, vad_bytes.as_ptr(), vad_bytes.len()) };
        if rc != 0 {
            unsafe { tinylid_free(handle) };
            return Err("tinylid_set_vad failed".into());
        }
        unsafe { tinylid_set_threads(handle, threads.clamp(1, 8) as u32) };
        Ok(Self { handle, lock: Mutex::new(()) })
    }
}

impl Drop for StaticTinyLid {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { tinylid_free(self.handle) };
            self.handle = ptr::null_mut();
        }
    }
}

impl LanguageDetectorBackend for StaticTinyLid {
    fn detect(&self, pcm16k_mono: &[f32], candidates_csv: &str) -> LidResult {
        if pcm16k_mono.is_empty() || self.handle.is_null() {
            return LidResult {
                language: "en".into(),
                probability: 0.0,
                has_speech: false,
            };
        }
        let Ok(_guard) = self.lock.lock() else {
            return LidResult { language: "en".into(), probability: 0.0, has_speech: false };
        };
        let Ok(c_cand) = CString::new(candidates_csv) else {
            return LidResult {
                language: "en".into(),
                probability: 0.0,
                has_speech: false,
            };
        };
        let mut lang_buf = [0 as c_char; 32];
        let mut p: f32 = 0.0;
        let rc = unsafe {
            tinylid_detect(
                self.handle,
                pcm16k_mono.as_ptr(),
                pcm16k_mono.len(),
                c_cand.as_ptr(),
                lang_buf.as_mut_ptr(),
                lang_buf.len(),
                &mut p,
            )
        };
        if rc != 1 {
            return LidResult {
                language: "en".into(),
                probability: 0.0,
                has_speech: false,
            };
        }
        let lang = unsafe { CStr::from_ptr(lang_buf.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        LidResult {
            language: lang,
            probability: p,
            has_speech: true,
        }
    }
}
