use localwhisper_core::coexistence::{
    ConflictAction, ConflictEvaluationInput, ConflictStateMachine,
};
use localwhisper_core::config::AppConfig;
use localwhisper_core::diagnostics::LocalTelemetryEngine;
use localwhisper_core::glossary::GlossaryEngine;
use localwhisper_core::hallucination::HallucinationFilter;
use localwhisper_core::hotkey::HotkeySpec;
use localwhisper_core::manifest::ModelManifest;
use localwhisper_core::prompt::OfflinePromptFormatter;
use localwhisper_core::root_resolver::AppRootResolver;
use localwhisper_core::router::{
    AsrPackBackend, ClauseSplitter, LanguageDetectorBackend, LanguageRouter,
    LanguageRouterOptions, LidResult,
};
use localwhisper_core::streaming::StreamingEventAccumulator;
use localwhisper_core::transliterator::HiScriptTransliterator;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

fn repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    AppRootResolver::resolve(Some(&manifest_dir), None)
}

struct FakePack {
    id: &'static str,
    text: &'static str,
}

impl AsrPackBackend for FakePack {
    fn pack_id(&self) -> &str {
        self.id
    }
    fn transcribe(&self, _pcm: &[f32], _lang: &str, _beam: u32, _ctx: &str, _score: f32) -> String {
        self.text.to_string()
    }
}

struct FakeLid {
    calls: AtomicUsize,
}

impl LanguageDetectorBackend for FakeLid {
    fn detect(&self, _pcm: &[f32], _candidates_csv: &str) -> LidResult {
        let n = self.calls.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            LidResult {
                language: "en".into(),
                probability: 0.90,
                has_speech: true,
            }
        } else {
            LidResult {
                language: "hi".into(),
                probability: 0.88,
                has_speech: true,
            }
        }
    }
}

#[test]
fn test_01_hotkey_spec_parses_win_d_and_win_shift_d() {
    let normal = HotkeySpec::parse("Win+D");
    let prompt = HotkeySpec::parse("Win+Shift+D");
    assert!(normal.valid && normal.need_win && !normal.need_shift && normal.vk_code == 'D' as u32);
    assert!(prompt.valid && prompt.need_win && prompt.need_shift && prompt.vk_code == 'D' as u32);
    assert!(!normal.same_binding_as(&prompt));
    assert!(normal.modifiers_match(true, false, false, false));
}

#[test]
fn test_02_app_config_loads_defaults_and_validates_pack_hi() {
    let root = repo_root();
    let cfg = AppConfig::load_effective(&root);
    assert_eq!("hinglish_auto", cfg.language_mode);
    assert_eq!("models/hi-mr-ur.tzf.gz", cfg.asr.pack_hi);
    assert_eq!("models/en-ru-uk.tzf.gz", cfg.asr.pack_en);
    assert_eq!(250, cfg.asr.pad_ms);
    assert!(cfg.coexistence.detect_groq_whisper);
}

#[test]
fn test_03_model_manifest_verifies_all_bundled_models_against_sha256() {
    let root = repo_root();
    let manifest = ModelManifest::load(&root.join("models").join("manifest.json"))
        .expect("manifest missing");
    let res = manifest.verify(&root);
    assert!(res.mismatched_files.is_empty(), "checksum mismatch: {:?}", res.mismatched_files);
    assert!(res.missing_files.is_empty(), "missing required bundle file: {:?}", res.missing_files);
    assert!(res.all_valid && res.checked_count == 6, "summary: {}", res.summary());

    // Also verify embedded-bytes mode (the 5 model packs, skipping legacy tinyasr.dll).
    let en = fs::read(root.join("models/en-ru-uk.tzf.gz")).unwrap();
    let hi = fs::read(root.join("models/hi-mr-ur.tzf.gz")).unwrap();
    let lid = fs::read(root.join("models/tinylid.bin.gz")).unwrap();
    let par = fs::read(root.join("models/tinypar.tpar.gz")).unwrap();
    let vad = fs::read(root.join("models/silero_vad.onnx.gz")).unwrap();
    let mut map: HashMap<&str, &[u8]> = HashMap::new();
    map.insert("models/en-ru-uk.tzf.gz", &en);
    map.insert("models/hi-mr-ur.tzf.gz", &hi);
    map.insert("models/tinylid.bin.gz", &lid);
    map.insert("models/tinypar.tpar.gz", &par);
    map.insert("models/silero_vad.onnx.gz", &vad);
    let emb = manifest.verify_embedded(&map);
    assert!(emb.all_valid && emb.checked_count == 5, "embedded verify failed: {}", emb.summary());
}

#[test]
fn test_04_app_root_resolver_locates_repo_root_from_nested_dir() {
    let root = repo_root();
    assert!(root.join("models").join("en-ru-uk.tzf.gz").exists());
    assert!(root.join("models").join("hi-mr-ur.tzf.gz").exists());
}

#[test]
fn test_05_glossary_engine_applies_exact_casing_and_devanagari_alias_rescue() {
    let g = GlossaryEngine::parse(
        "# comment\n\
         Antigravity\n\
         Claude Code\n\
         PR\n\
         anti-gravity -> Antigravity\n\
         एंटीग्रेविटी -> Antigravity\n\
         पीआर -> PR\n\
         गिटहब -> GitHub\n",
    );
    let out1 = g.apply_post_corrections("ask anti-gravity and claude code to open a pr");
    assert_eq!("ask Antigravity and Claude Code to open a PR", out1);

    let out2 = g.apply_post_corrections("एंटीग्रेविटी पर गिटहब पीआर खोलो");
    assert_eq!("Antigravity पर GitHub PR खोलो", out2);
}

#[test]
fn test_06_hi_script_transliterator_converts_devanagari_keeping_english_intact() {
    let hi = HiScriptTransliterator::to_latin("नमस्ते Antigravity, कल meeting बंद है।");
    assert!(hi.contains("Antigravity"), "lost English: {hi}");
    assert!(hi.contains("meeting"), "lost English: {hi}");
    assert!(!HiScriptTransliterator::contains_devanagari(&hi), "Devanagari left over: {hi}");
    assert!(hi.ends_with('.'), "danda should become period: {hi}");
}

#[test]
fn test_07_hallucination_filter_blocks_silence_and_trailing_artifacts() {
    let silence = vec![0.0f32; 16000];
    assert!(!HallucinationFilter::has_meaningful_speech_energy(&silence));

    let res1 = HallucinationFilter::clean("Hvala.", 0.9, 1.5, true);
    assert!(res1.filtered && res1.cleaned_text.is_empty());

    let res2 = HallucinationFilter::clean("Let us deploy now. Thank you.", 5.0, 2.0, true);
    assert!(res2.filtered && res2.cleaned_text == "Let us deploy now.", "got: {}", res2.cleaned_text);
}

#[test]
fn test_08_clause_splitter_segments_two_speech_clauses_separated_by_pause() {
    let mut pcm = vec![0.0f32; 16000 * 3];
    for (i, sample) in pcm.iter_mut().enumerate().take(14400).skip(1600) {
        *sample = 0.2 * (i as f32 * 0.1).sin();
    }
    for (i, sample) in pcm.iter_mut().enumerate().take(40000).skip(24000) {
        *sample = 0.2 * (i as f32 * 0.1).sin();
    }
    let clauses = ClauseSplitter::split_by_pauses(&pcm, 350, 400);
    assert_eq!(2, clauses.len());
}

#[test]
fn test_09_language_router_routes_hinglish_clauses_with_hysteresis_and_alias_rescue() {
    let en = FakePack { id: "en", text: "Hello world" };
    let hi = FakePack { id: "hi", text: "एंटीग्रेविटी पर पीआर खोलो" };
    let lid = FakeLid { calls: AtomicUsize::new(0) };
    let g = GlossaryEngine::parse("एंटीग्रेविटी -> Antigravity\nपीआर -> PR");
    let router = LanguageRouter::new(&en, &hi, Some(&lid), &g);

    let mut pcm = vec![0.0f32; 16000 * 3];
    for (i, sample) in pcm.iter_mut().enumerate().take(14400).skip(1600) {
        *sample = 0.2 * (i as f32 * 0.1).sin();
    }
    for (i, sample) in pcm.iter_mut().enumerate().take(40000).skip(24000) {
        *sample = 0.2 * (i as f32 * 0.1).sin();
    }

    let opt = LanguageRouterOptions {
        language_mode: "hinglish_auto".into(),
        hindi_script: "devanagari".into(),
        pad_ms: 250,
        ..Default::default()
    };
    let outcome = router.transcribe(&pcm, &opt);
    assert_eq!("hinglish", outcome.language_summary);
    assert_eq!(2, outcome.clause_count);
    assert_eq!("Hello world Antigravity पर PR खोलो", outcome.text);
}

#[test]
fn test_10_offline_prompt_formatter_detects_targets_and_strips_routing_phrases() {
    let fmt = OfflinePromptFormatter::default();
    let res = fmt.format("this is for Antigravity, fix the parser bug");
    assert_eq!("Antigravity", res.detected_target);
    assert_eq!("coding_agent", res.template_group);
    assert!(res.final_prompt.contains("Fix the parser bug"));
    assert!(!res.final_prompt.to_lowercase().contains("this is for antigravity"));
}

#[test]
fn test_11_conflict_state_machine_handles_both_launch_orders() {
    assert_eq!(
        ConflictAction::ShowStartupDialog,
        ConflictStateMachine::evaluate(&ConflictEvaluationInput {
            other_daemon_running: true,
            was_other_daemon_running: false,
            is_startup: true,
            self_paused: false,
            detect_enabled: true,
            auto_pause_on_conflict: true,
            auto_resume_when_other_exits: false,
            on_startup_conflict_policy: "ask".into(),
        })
    );

    assert_eq!(
        ConflictAction::AutoPauseAndNotify,
        ConflictStateMachine::evaluate(&ConflictEvaluationInput {
            other_daemon_running: true,
            was_other_daemon_running: false,
            is_startup: false,
            self_paused: false,
            detect_enabled: true,
            auto_pause_on_conflict: true,
            auto_resume_when_other_exits: false,
            on_startup_conflict_policy: "ask".into(),
        })
    );

    assert_eq!(
        ConflictAction::OfferResume,
        ConflictStateMachine::evaluate(&ConflictEvaluationInput {
            other_daemon_running: false,
            was_other_daemon_running: true,
            is_startup: false,
            self_paused: true,
            detect_enabled: true,
            auto_pause_on_conflict: true,
            auto_resume_when_other_exits: true,
            on_startup_conflict_policy: "ask".into(),
        })
    );

    assert!(ConflictStateMachine::is_groq_whisper_command_line(
        r"pwsh -File C:\Apps\GroqWhisper\GroqWhisper.ps1"
    ));
    assert!(!ConflictStateMachine::is_groq_whisper_command_line(
        "pwsh -File other.ps1"
    ));
}

#[test]
fn test_12_local_telemetry_engine_guarantees_0_bytes_external_egress() {
    let tel = LocalTelemetryEngine::new();
    tel.record(180, 4.0, "hello world offline");
    let snap = tel.get_snapshot("hinglish_auto", "EN+HI+LID", 240.0);
    assert_eq!(0, snap.bytes_sent_external);
    assert_eq!(1, snap.daily_clips);
    assert_eq!(3, snap.daily_words);
}

#[test]
fn test_13_streaming_event_accumulator_handles_partial_commit_join_replace_and_eou() {
    let mut acc = StreamingEventAccumulator::new();

    let u1 = acc.apply_events_json(Some(
        r#"[{"type":"partial","open":[{"text":"Hello"}],"tail":[{"text":"wor"},{"text":"ld","join":true}]}]"#,
    ));
    assert_eq!("", u1.newly_committed_text);
    assert_eq!("Hello world", u1.partial_text);
    assert_eq!("Hello world", acc.display_text());
    assert!(!u1.end_of_utterance);

    let u2 = acc.apply_events_json(Some(
        r#"[{"type":"commit","words":[{"text":"Hello"},{"text":"world"}]},{"type":"partial","open":[],"tail":[{"text":"now"}]}]"#,
    ));
    assert_eq!("Hello world", u2.newly_committed_text);
    assert!(!u2.newly_committed_starts_joined);
    assert_eq!("Hello world", u2.full_committed_text);
    assert_eq!("now", u2.partial_text);
    assert_eq!("Hello world now", acc.display_text());

    let u3 = acc.apply_events_json(Some(
        r#"[{"type":"commit","words":[{"text":",","join":true},{"text":"everyone"}]},{"type":"eou","at":2.4,"p":0.91}]"#,
    ));
    assert_eq!(", everyone", u3.newly_committed_text);
    assert!(u3.newly_committed_starts_joined);
    assert_eq!("Hello world, everyone", u3.full_committed_text);
    assert!(u3.end_of_utterance);

    let u4 = acc.apply_events_json(Some(r#"[{"type":"eou","at":2.8,"p":0.42}]"#));
    assert!(!u4.end_of_utterance);

    let u5 = acc.apply_events_json(Some(
        r#"[{"type":"replace","words":[{"text":"Hello"},{"text":"world"},{"text":",","join":true},{"text":"\n\n"},{"text":"everyone."}]}]"#,
    ));
    assert!(u5.has_replace);
    assert_eq!("", u5.newly_committed_text);
    assert_eq!("Hello world,\n\neveryone.", u5.full_committed_text);
    assert_eq!("", u5.partial_text);

    acc.reset();
    assert_eq!("", acc.display_text());
}

#[test]
fn test_14_app_config_normalizes_live_mode_live_language_and_legacy_flag() {
    let root = repo_root();
    let cfg = AppConfig::load_effective(&root);
    assert_eq!("off", cfg.asr.live_mode);
    assert_eq!("auto", cfg.asr.live_language);
    assert!(!cfg.asr.live_preview_enabled);

    assert_eq!("preview", AppConfig::normalize_live_mode("HUD"));
    assert_eq!("commit_type", AppConfig::normalize_live_mode("live_type"));
    assert_eq!("off", AppConfig::normalize_live_mode("unknown"));
    assert_eq!("en", AppConfig::normalize_live_language("English"));
    assert_eq!("hi", AppConfig::normalize_live_language("hi"));
    assert_eq!("auto", AppConfig::normalize_live_language("hinglish"));

    let tmp_dir = std::env::temp_dir().join(format!("lw_cfg_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).unwrap();

    fs::write(
        tmp_dir.join("config.json"),
        r#"{"asr":{"live_preview_enabled":true}}"#,
    )
    .unwrap();
    let mut legacy = AppConfig::load_effective(&tmp_dir);
    assert_eq!("preview", legacy.asr.live_mode);
    assert!(legacy.asr.live_preview_enabled);

    legacy.asr.live_mode = "commit_type".into();
    legacy.asr.live_language = "hi".into();
    legacy.save(&tmp_dir.join("config.local.json")).unwrap();

    let reloaded = AppConfig::load_effective(&tmp_dir);
    assert_eq!("commit_type", reloaded.asr.live_mode);
    assert_eq!("hi", reloaded.asr.live_language);
    assert!(reloaded.asr.live_preview_enabled);

    let _ = fs::remove_dir_all(&tmp_dir);
}
