pub mod audio;
pub mod coexistence;
pub mod delivery;
pub mod hotkey;
pub mod glass_canvas;
pub mod glass_menu;
pub mod glass_splash;
pub mod ui;
pub mod updater;

use crate::embedded;
use crate::tinyasr_ffi::{StaticTinyAsrPack, StaticTinyLid};
use localwhisper_core::coexistence::{
    ConflictAction, ConflictChoice, ConflictEvaluationInput, ConflictStateMachine,
};
use localwhisper_core::config::AppConfig;
use localwhisper_core::diagnostics::{LocalTelemetryEngine, PrivacyLogManager};
use localwhisper_core::glossary::GlossaryEngine;
use localwhisper_core::hotkey::HotkeySpec;
use localwhisper_core::prompt::OfflinePromptFormatter;
use localwhisper_core::root_resolver::AppRootResolver;
use localwhisper_core::router::{LanguageRouter, LanguageRouterOptions};
use localwhisper_core::transliterator::HiScriptTransliterator;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess};

pub const SINGLE_INSTANCE_MUTEX: &str = r"Local\LocalWhisperWinD_SingleInstance";

pub struct RuntimeEngine {
    pub en_pack: StaticTinyAsrPack,
    pub hi_pack: Option<StaticTinyAsrPack>,
    pub lid: StaticTinyLid,
}

impl RuntimeEngine {
    pub fn active_packs_label(&self) -> String {
        if self.hi_pack.is_some() {
            "EN+HI+LID+PAR+VAD".into()
        } else {
            "EN+LID+PAR+VAD".into()
        }
    }
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub config: AppConfig,
    pub glossary: GlossaryEngine,
    pub formatter: OfflinePromptFormatter,
    pub logs: PrivacyLogManager,
    pub telemetry: LocalTelemetryEngine,
    pub recorder: Arc<Mutex<audio::WaveRecorder>>,
    pub engine: Option<Arc<RuntimeEngine>>,
    pub paused: bool,
    pub recording: bool,
    pub prompt_mode: bool,
    pub rec_start: Option<Instant>,
    pub target_hwnd: HWND,
    pub last_error: Option<String>,
    pub was_other_daemon_running: bool,
    pub live_worker: Option<std::thread::JoinHandle<()>>,
    pub live_committed_chars: usize,
    pub live_focus_lost: bool,
    pub last_output: String,
    pub last_raw: String,
}

unsafe impl Send for AppState {}

pub fn current_process_ram_mb() -> f64 {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        if GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .is_ok()
        {
            return pmc.WorkingSetSize as f64 / (1024.0 * 1024.0);
        }
    }
    0.0
}

pub fn resolve_data_dir() -> PathBuf {
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let lad = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    AppRootResolver::resolve_writable_data_dir(&exe_dir, lad.as_deref())
}

pub fn load_config(data_dir: &Path) -> AppConfig {
    AppConfig::load_with_embedded_defaults(embedded::DEFAULT_CONFIG_JSON, Some(data_dir))
}

pub fn load_glossary(data_dir: &Path) -> GlossaryEngine {
    let custom = data_dir.join("glossary.txt");
    if custom.is_file() {
        GlossaryEngine::load_from_file(&custom)
    } else {
        GlossaryEngine::parse(embedded::DEFAULT_GLOSSARY_TXT)
    }
}

pub fn load_formatter(data_dir: &Path) -> OfflinePromptFormatter {
    let custom = data_dir.join("prompts").join("offline_templates.md");
    if custom.is_file() {
        OfflinePromptFormatter::load_from_file(&custom)
    } else {
        OfflinePromptFormatter::from_markdown(embedded::DEFAULT_OFFLINE_TEMPLATES_MD)
    }
}

pub fn run() {
    let mutex_name: Vec<u16> = SINGLE_INSTANCE_MUTEX
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mutex_handle: HANDLE =
        match unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())) } {
            Ok(h) => h,
            Err(_) => return,
        };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(mutex_handle);
        }
        glass_splash::show_already_running_toast();
        return;
    }

    let data_dir = resolve_data_dir();
    let cfg = AppConfig::load_with_embedded_defaults(
        embedded::DEFAULT_CONFIG_JSON,
        Some(&data_dir),
    );
    let logs = PrivacyLogManager::new(&data_dir);
    logs.purge_transient_logs();
    logs.log_daemon(&format!(
        "STARTUP version={} build={} sha={} tinyasr_api=v{} data_dir={} lang_mode={} hindi_script={} live_mode={} live_lang={} beam={} threads={}",
        embedded::APP_VERSION,
        embedded::BUILD_NUMBER,
        embedded::BUILD_SHA,
        crate::tinyasr_ffi::api_version(),
        data_dir.display(),
        cfg.language_mode,
        cfg.hindi_script,
        cfg.asr.live_mode,
        cfg.asr.live_language,
        cfg.asr.beam_size,
        cfg.asr.num_threads,
    ));
    let model_t0 = Instant::now();

    // Startup coexistence check with GroqWhisper
    let mut start_standby = false;
    let other_running = cfg.coexistence.detect_groq_whisper
        && coexistence::is_groq_whisper_mutex_present();
    if other_running {
        let action = ConflictStateMachine::evaluate(&ConflictEvaluationInput {
            other_daemon_running: true,
            was_other_daemon_running: false,
            is_startup: true,
            self_paused: false,
            detect_enabled: cfg.coexistence.detect_groq_whisper,
            auto_pause_on_conflict: cfg.coexistence.auto_pause_on_conflict,
            auto_resume_when_other_exits: cfg.coexistence.auto_resume_when_other_exits,
            on_startup_conflict_policy: cfg.coexistence.on_startup_conflict.clone(),
        });
        match action {
            ConflictAction::ExitImmediately => {
                unsafe { let _ = CloseHandle(mutex_handle); }
                return;
            }
            ConflictAction::StartInStandby => start_standby = true,
            ConflictAction::TakeOverImmediately => {
                coexistence::stop_groq_whisper_and_wait(&logs, 4000);
            }
            ConflictAction::ShowStartupDialog => {
                match ui::show_conflict_dialog(&cfg.hotkey_normal, &cfg.hotkey_prompt) {
                    ConflictChoice::TakeOverStopOther => {
                        coexistence::stop_groq_whisper_and_wait(&logs, 4000);
                    }
                    ConflictChoice::KeepOtherExitSelf => {
                        unsafe { let _ = CloseHandle(mutex_handle); }
                        return;
                    }
                    ConflictChoice::RunStandbyPaused => start_standby = true,
                }
            }
            _ => {}
        }
    }

    let first_run_marker = data_dir.join(".first_run_done");
    let first_run = !first_run_marker.exists();
    let just_updated = env::args().any(|a| a == "--just-updated");
    let splash = glass_splash::SplashController::spawn(first_run, just_updated);
    splash.set_stage(
        1,
        0.16,
        "Verifying Model Integrity",
        "Checking SHA-256 checksums for 5 embedded offline AI models…",
    );

    // Verify embedded SHA-256 manifest before decompressing models in memory.
    let mut startup_error: Option<String> = None;
    let engine = match embedded::verify_embedded_bundle() {
        Ok(res) if res.all_valid => {
            splash.set_stage(
                2,
                0.38,
                "Unpacking Offline Neural Models",
                "Decompressing English, Hindi & Hinglish packs directly in RAM…",
            );
            match embedded::decompress_all_in_memory() {
            Ok(models) => {
                splash.set_stage(
                    3,
                    0.66,
                    "Loading Local AI Engine",
                    "Initializing TinyASR English + Hindi + Language ID + Silero VAD…",
                );
                let threads = cfg.asr.num_threads;
                let en = StaticTinyAsrPack::load_from_memory(
                    "en-ru-uk",
                    &models.en_tzf,
                    &models.silero_vad_onnx,
                    Some(&models.tinypar_tpar),
                    threads,
                );
                let hi = if cfg.asr.keep_both_packs_warm {
                    StaticTinyAsrPack::load_from_memory(
                        "hi-mr-ur",
                        &models.hi_tzf,
                        &models.silero_vad_onnx,
                        Some(&models.tinypar_tpar),
                        threads,
                    )
                    .ok()
                } else {
                    None
                };
                let lid = StaticTinyLid::load_from_memory(
                    &models.tinylid_bin,
                    &models.silero_vad_onnx,
                    threads,
                );
                match (en, lid) {
                    (Ok(en_pack), Ok(lid)) => {
                        logs.log_daemon(&format!(
                            "MODELS_WARM ok=true source=embedded_memory en=true hi={} lid=true load_ms={} ram_mb={:.0}",
                            hi.is_some(),
                            model_t0.elapsed().as_millis(),
                            current_process_ram_mb(),
                        ));
                        Some(Arc::new(RuntimeEngine {
                            en_pack,
                            hi_pack: hi,
                            lid,
                        }))
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        startup_error = Some(e.clone());
                        logs.log_daemon(&format!("MODEL_LOAD_ERR {e}"));
                        None
                    }
                }
            }
            Err(e) => {
                let msg = format!("Embedded gunzip failed: {e}");
                startup_error = Some(msg.clone());
                logs.log_daemon(&msg);
                None
            }
        }
        },
        Ok(res) => {
            let msg = format!("Embedded bundle checksum mismatch: {}", res.summary());
            startup_error = Some(msg.clone());
            logs.log_daemon(&msg);
            None
        }
        Err(e) => {
            startup_error = Some(e.clone());
            logs.log_daemon(&e);
            None
        }
    };

    splash.set_stage(
        4,
        0.88,
        "Warming Microphone & Hotkeys",
        "Preparing low-latency audio buffer and global Win+D shortcut…",
    );
    let glossary = load_glossary(&data_dir);
    let formatter = load_formatter(&data_dir);
    let mut recorder = audio::WaveRecorder::new(cfg.audio.preroll_ms as usize);
    if cfg.audio.always_warm_mic && !start_standby {
        match recorder.set_keep_warm(true) {
            Ok(()) => logs.log_daemon(&format!(
                "MIC_WARM ok=true device=\"{}\" preroll_ms={}",
                recorder.device_name(),
                cfg.audio.preroll_ms
            )),
            Err(e) => logs.log_daemon(&format!("MIC_WARM ok=false err={e}")),
        }
    }
    let recorder = Arc::new(Mutex::new(recorder));

    let state = Arc::new(Mutex::new(AppState {
        data_dir,
        config: cfg,
        glossary,
        formatter,
        logs,
        telemetry: LocalTelemetryEngine::new(),
        recorder,
        engine,
        paused: start_standby,
        recording: false,
        prompt_mode: false,
        rec_start: None,
        target_hwnd: HWND::default(),
        last_error: startup_error,
        was_other_daemon_running: other_running,
        live_worker: None,
        live_committed_chars: 0,
        live_focus_lost: false,
        last_output: String::new(),
        last_raw: String::new(),
    }));

    let load_ms = model_t0.elapsed().as_millis();
    if first_run {
        let _ = fs::write(&first_run_marker, embedded::APP_VERSION);
    }
    let hold_ms = if first_run || just_updated { 3600 } else { 1800 };
    if let Ok(st) = state.lock() {
        splash.mark_ready(
            st.last_error.as_deref(),
            &st.config.hotkey_normal,
            &st.config.hotkey_prompt,
            load_ms,
            Duration::from_millis(hold_ms),
        );
    }

    let running = Arc::new(AtomicBool::new(true));
    ui::run_tray_loop(state.clone(), running.clone());

    // Clean shutdown
    if let Ok(st) = state.lock() {
        let rec = st.recorder.clone();
        if let Ok(mut r) = rec.lock() {
            r.stop_all();
        }
        st.logs.log_daemon("SHUTDOWN clean");
        st.logs.purge_transient_logs();
    }
    unsafe {
        let _ = CloseHandle(mutex_handle);
    }
}

pub fn start_recording_session(
    state: &Arc<Mutex<AppState>>,
    hud: &ui::HudController,
    prompt_mode: bool,
) -> bool {
    let mut st = match state.lock() {
        Ok(g) => g,
        Err(_) => return false,
    };
    if st.recording {
        return false;
    }

    let target_hwnd = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    st.target_hwnd = target_hwnd;
    st.live_committed_chars = 0;
    st.live_focus_lost = false;

    // Optional live streaming worker (preview or commit_type, auto-downgrading commit_type to preview in prompt mode)
    let raw_live_mode = st.config.asr.live_mode.clone();
    let effective_live = if prompt_mode && raw_live_mode == "commit_type" {
        "preview".to_string()
    } else {
        raw_live_mode
    };

    let mut live_tx_opt = None;
    if effective_live != "off" {
        if let Some(eng) = st.engine.clone() {
            let live_lang = match st.config.asr.live_language.as_str() {
                "hi" => "hi",
                "en" => "en",
                _ => {
                    if st.config.language_mode == "hi" {
                        "hi"
                    } else {
                        "en"
                    }
                }
            };
            let pack = if live_lang == "hi" {
                eng.hi_pack.as_ref().unwrap_or(&eng.en_pack)
            } else {
                &eng.en_pack
            };
            let ctx_phrases = st.glossary.build_context_phrases_block();
            match pack.new_streaming_session(
                live_lang,
                st.config.asr.beam_size,
                true,
                &ctx_phrases,
                st.config.asr.context_bias_score,
            ) {
                Ok(mut sess) => {
                    let (tx, rx) = std::sync::mpsc::channel::<Vec<f32>>();
                    live_tx_opt = Some(tx);
                    let hud_copy = *hud;
                    let glossary_copy = st.glossary.clone();
                    let hindi_script = st.config.hindi_script.clone();
                    let is_commit_type = effective_live == "commit_type";
                    let state_clone = state.clone();
                    let target_raw = target_hwnd.0 as usize;

                    let handle = std::thread::Builder::new()
                        .name("lw-live-asr".into())
                        .spawn(move || {
                            let mut buf: Vec<f32> = Vec::with_capacity(3200);
                            let mut focus_lost = false;
                            let mut typed_chars: usize = 0;

                            while let Ok(chunk) = rx.recv() {
                                buf.extend_from_slice(&chunk);
                                // Drain any queued chunks to avoid lag buildup
                                while let Ok(more) = rx.try_recv() {
                                    buf.extend_from_slice(&more);
                                }
                                // Push in ~100ms (1600 sample) steps for low-latency streaming
                                if buf.len() < 1600 {
                                    continue;
                                }
                                let upd = sess.push(&buf);
                                buf.clear();

                                let raw_disp = if upd.partial_text.is_empty() {
                                    upd.full_committed_text.clone()
                                } else if upd.full_committed_text.is_empty() {
                                    upd.partial_text.clone()
                                } else {
                                    format!("{} {}", upd.full_committed_text, upd.partial_text)
                                };
                                let display = format_live_segment(
                                    &raw_disp,
                                    &glossary_copy,
                                    &hindi_script,
                                );
                                if !display.is_empty() {
                                    hud_copy.update_caption(&display);
                                }

                                if is_commit_type && !upd.newly_committed_text.is_empty() && !focus_lost {
                                    let fg = unsafe {
                                        windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow()
                                    };
                                    if fg.0 as usize != target_raw {
                                        focus_lost = true;
                                        if let Ok(mut s) = state_clone.lock() {
                                            s.live_focus_lost = true;
                                        }
                                    } else {
                                        let delta = format_live_segment(
                                            &upd.newly_committed_text,
                                            &glossary_copy,
                                            &hindi_script,
                                        );
                                        if !delta.is_empty() {
                                            let with_space = if typed_chars > 0 {
                                                format!(" {delta}")
                                            } else {
                                                delta
                                            };
                                            delivery::send_unicode_text(&with_space);
                                            typed_chars += with_space.len();
                                            if let Ok(mut s) = state_clone.lock() {
                                                s.live_committed_chars = typed_chars;
                                            }
                                        }
                                    }
                                }
                            }

                            if !buf.is_empty() {
                                let _ = sess.push(&buf);
                            }
                            let _ = sess.finish();
                        })
                        .ok();
                    st.live_worker = handle;
                }
                Err(e) => {
                    st.last_error = Some(e.clone());
                    st.logs.log_daemon(&format!("LIVE_SESSION_ERR {e}"));
                }
            }
        }
    }

    let rec_arc = st.recorder.clone();
    st.recording = true;
    st.prompt_mode = prompt_mode;
    st.rec_start = Some(Instant::now());
    st.logs.log_daemon(&format!(
        "REC_START prompt={} lang_mode={} script={} live_mode={}",
        prompt_mode, st.config.language_mode, st.config.hindi_script, effective_live
    ));
    drop(st);

    let rec_res = rec_arc
        .lock()
        .map_err(|_| "Recorder lock poisoned".to_string())
        .and_then(|mut r| r.start_recording(live_tx_opt));

    if let Err(e) = rec_res {
        if let Ok(mut st) = state.lock() {
            st.recording = false;
            st.last_error = Some(e.clone());
            st.logs.log_daemon(&format!("MIC_START_ERR {e}"));
        }
        hud.show_status("Mic open failed (see Diagnostics)", ui::COLOR_RED, -1.0);
        return false;
    }
    true
}

pub fn handle_stop_and_transcribe(state: Arc<Mutex<AppState>>, hud: &ui::HudController) {
    let (
        rec_arc,
        prompt_mode,
        cfg,
        glossary,
        formatter,
        engine,
        target_hwnd,
        data_dir,
        normal_vk,
        prompt_vk,
        live_worker,
    ) = {
        let Ok(mut st) = state.lock() else { return };
        if !st.recording {
            return;
        }
        st.recording = false;
        let pm = st.prompt_mode;
        st.prompt_mode = false;
        let worker = st.live_worker.take();
        let n_vk = HotkeySpec::parse(&st.config.hotkey_normal).vk_code;
        let p_vk = HotkeySpec::parse(&st.config.hotkey_prompt).vk_code;
        (
            st.recorder.clone(),
            pm,
            st.config.clone(),
            st.glossary.clone(),
            st.formatter.clone_or_default(&st.data_dir),
            st.engine.clone(),
            st.target_hwnd,
            st.data_dir.clone(),
            n_vk,
            p_vk,
            worker,
        )
    };

    let capture = match rec_arc.lock() {
        Ok(mut r) => r.stop_recording(cfg.audio.save_last_wav, &data_dir),
        Err(_) => audio::CaptureResult {
            pcm: Vec::new(),
            audio_sec: 0.0,
            raw_peak_db: -96.0,
            applied_gain: 1.0,
            preroll_ms: 0,
        },
    };
    let pcm = capture.pcm;
    if let Ok(st) = state.lock() {
        st.logs.log_daemon(&format!(
            "REC_STOP audio={:.2}s peak={:.1}dB gain={:.2}x preroll={}ms samples={}",
            capture.audio_sec, capture.raw_peak_db, capture.applied_gain, capture.preroll_ms, pcm.len()
        ));
    }

    if let Some(handle) = live_worker {
        let _ = handle.join();
    }

    hud.hide_caption();
    hud.show_status("Transcribing locally (TinyASR)...", ui::COLOR_SKY, -1.0);

    let Some(eng) = engine else {
        hud.show_status("Engine not loaded (see Diagnostics)", ui::COLOR_RED, -1.0);
        return;
    };

    let hi_ref = eng.hi_pack.as_ref().unwrap_or(&eng.en_pack);
    let router = LanguageRouter::new(&eng.en_pack, hi_ref, Some(&eng.lid), &glossary);
    let opt = LanguageRouterOptions {
        language_mode: cfg.language_mode.clone(),
        hindi_script: cfg.hindi_script.clone(),
        beam_size: cfg.asr.beam_size,
        pad_ms: cfg.asr.pad_ms as usize,
        context_bias_score: cfg.asr.context_bias_score,
        vad_clause_pause_ms: cfg.asr.vad_clause_pause_ms as usize,
        vad_min_clause_ms: cfg.asr.vad_min_clause_ms as usize,
        lid_hi_threshold: cfg.asr.lid_hi_threshold,
        lid_switch_hysteresis: cfg.asr.lid_switch_hysteresis,
        silence_hallucination_filter: cfg.asr.silence_hallucination_filter,
    };

    let outcome = router.transcribe(&pcm, &opt);
    if outcome.text.is_empty() {
        hud.show_status("No speech detected", ui::COLOR_AMBER, -1.0);
        return;
    }

    let mut final_text = outcome.text.clone();
    let mut hud_label = "Pasted locally".to_string();
    let mut hud_color = ui::COLOR_EMERALD;

    if prompt_mode && cfg.prompt_template.enabled {
        let formatted = formatter.format(&outcome.text);
        final_text = formatted.final_prompt;
        hud_label = format!("Template [{}]", formatted.detected_target);
        hud_color = ui::COLOR_PURPLE;
    }

    let (already_live_typed, live_focus_lost) = state
        .lock()
        .map(|s| (s.live_committed_chars > 0, s.live_focus_lost))
        .unwrap_or((false, false));

    let skip_final_paste =
        cfg.asr.live_mode == "commit_type" && !prompt_mode && already_live_typed && !live_focus_lost;

    let guard_notice = if skip_final_paste {
        let _ = delivery::try_set_local_clipboard_text(&final_text, true);
        hud_label = "Typed live (copied)".to_string();
        None
    } else {
        let verbatim_winv = if prompt_mode && cfg.prompt_template.save_raw_to_winv {
            Some(outcome.text.as_str())
        } else {
            None
        };
        delivery::deliver_text(
            &final_text,
            cfg.delivery.use_ghost_paste,
            prompt_mode,
            verbatim_winv,
            target_hwnd,
            normal_vk,
            prompt_vk,
        )
    };

    if let Ok(mut st) = state.lock() {
        st.last_raw = outcome.text.clone();
        st.last_output = final_text.clone();
        st.telemetry
            .record(outcome.inference_ms, outcome.audio_sec, &final_text);
        let delivery_mode = if skip_final_paste {
            "live_commit"
        } else if cfg.delivery.use_ghost_paste {
            "ghost_paste"
        } else {
            "send_input"
        };
        let ram_mb = current_process_ram_mb();
        // Privacy invariant: NEVER log spoken text to daemon.log or perf.log.
        st.logs.log_perf(&format!(
            "audio={:.2}s peak={:.1}dB gain={:.2}x preroll={}ms infer={}ms rtf={:.2}x mode={} script={} lang={} clauses={} chars={} delivery={} ram={:.0}MB",
            outcome.audio_sec,
            capture.raw_peak_db,
            capture.applied_gain,
            capture.preroll_ms,
            outcome.inference_ms,
            outcome.real_time_factor(),
            cfg.language_mode,
            cfg.hindi_script,
            outcome.language_summary,
            outcome.clause_count,
            final_text.len(),
            delivery_mode,
            ram_mb,
        ));
        st.logs.log_daemon(&format!(
            "TRANSCRIBE_DONE infer_ms={} lang={} clauses={} chars={} delivery={}",
            outcome.inference_ms, outcome.language_summary, outcome.clause_count, final_text.len(), delivery_mode
        ));
    }

    if let Some(notice) = guard_notice {
        hud_label = notice;
        hud_color = ui::COLOR_AMBER;
    }
    hud.sync_badges(&cfg.language_mode, &cfg.hindi_script, outcome.inference_ms);
    hud.show_status(
        &format!("{hud_label} ({} ms)", outcome.inference_ms),
        hud_color,
        -1.0,
    );
    let _ = (data_dir, Duration::from_millis(1));
}

trait FormatterCloneHelper {
    fn clone_or_default(&self, data_dir: &Path) -> OfflinePromptFormatter;
}

impl FormatterCloneHelper for OfflinePromptFormatter {
    fn clone_or_default(&self, data_dir: &Path) -> OfflinePromptFormatter {
        load_formatter(data_dir)
    }
}

#[allow(dead_code)]
pub fn format_live_segment(text: &str, glossary: &GlossaryEngine, hindi_script: &str) -> String {
    let cleaned = glossary.apply_post_corrections(text);
    if hindi_script.eq_ignore_ascii_case("latin")
        && HiScriptTransliterator::contains_devanagari(&cleaned)
    {
        HiScriptTransliterator::to_latin(&cleaned).trim().to_string()
    } else {
        cleaned.trim().to_string()
    }
}

#[allow(dead_code)]
pub fn save_config_local(cfg: &mut AppConfig, data_dir: &Path) {
    let _ = fs::create_dir_all(data_dir);
    let _ = cfg.save(&data_dir.join("config.local.json"));
}
