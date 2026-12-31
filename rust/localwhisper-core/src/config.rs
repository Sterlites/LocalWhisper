use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AsrConfig {
    pub pack_en: String,
    pub pack_hi: String,
    pub tinylid_model: String,
    pub tinypar_model: String,
    pub vad_model: String,
    pub keep_both_packs_warm: bool,
    pub num_threads: usize,
    pub beam_size: u32,
    pub pad_ms: i32,
    pub context_bias_score: f32,
    pub vad_clause_pause_ms: i32,
    pub vad_min_clause_ms: i32,
    pub lid_hi_threshold: f32,
    pub lid_switch_hysteresis: f32,
    pub live_preview_enabled: bool,
    pub live_mode: String,
    pub live_language: String,
    pub silence_hallucination_filter: bool,
}

impl Default for AsrConfig {
    fn default() -> Self {
        Self {
            pack_en: "models/en-ru-uk.tzf.gz".into(),
            pack_hi: "models/hi-mr-ur.tzf.gz".into(),
            tinylid_model: "models/tinylid.bin.gz".into(),
            tinypar_model: "models/tinypar.tpar.gz".into(),
            vad_model: "models/silero_vad.onnx.gz".into(),
            keep_both_packs_warm: true,
            num_threads: 4,
            beam_size: 4,
            pad_ms: 250,
            context_bias_score: 2.0,
            vad_clause_pause_ms: 350,
            vad_min_clause_ms: 400,
            lid_hi_threshold: 0.50,
            lid_switch_hysteresis: 0.08,
            live_preview_enabled: false,
            live_mode: "off".into(),
            live_language: "auto".into(),
            silence_hallucination_filter: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptTemplateConfig {
    pub enabled: bool,
    pub save_raw_to_winv: bool,
}

impl Default for PromptTemplateConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            save_raw_to_winv: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioConfig {
    pub always_warm_mic: bool,
    pub preroll_ms: i32,
    pub save_last_wav: bool,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            always_warm_mic: true,
            preroll_ms: 350,
            save_last_wav: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliveryConfig {
    pub use_ghost_paste: bool,
}

impl Default for DeliveryConfig {
    fn default() -> Self {
        Self {
            use_ghost_paste: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoexistenceConfig {
    pub detect_groq_whisper: bool,
    pub poll_interval_ms: i32,
    pub auto_pause_on_conflict: bool,
    pub auto_resume_when_other_exits: bool,
    pub on_startup_conflict: String,
}

impl Default for CoexistenceConfig {
    fn default() -> Self {
        Self {
            detect_groq_whisper: true,
            poll_interval_ms: 2500,
            auto_pause_on_conflict: true,
            auto_resume_when_other_exits: false,
            on_startup_conflict: "ask".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyConfig {
    pub log_transcripts_to_disk: bool,
    pub transient_log_idle_clear_min: i32,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            log_transcripts_to_disk: false,
            transient_log_idle_clear_min: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub schema_version: i32,
    pub hotkey_normal: String,
    pub hotkey_prompt: String,
    pub language_mode: String,
    pub hindi_script: String,
    pub asr: AsrConfig,
    pub prompt_template: PromptTemplateConfig,
    pub audio: AudioConfig,
    pub delivery: DeliveryConfig,
    pub coexistence: CoexistenceConfig,
    pub privacy: PrivacyConfig,
    #[serde(default)]
    pub hud_x: Option<i32>,
    #[serde(default)]
    pub hud_y: Option<i32>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            hotkey_normal: "Win+D".into(),
            hotkey_prompt: "Win+Shift+D".into(),
            language_mode: "hinglish_auto".into(),
            hindi_script: "devanagari".into(),
            asr: AsrConfig::default(),
            prompt_template: PromptTemplateConfig::default(),
            audio: AudioConfig::default(),
            delivery: DeliveryConfig::default(),
            coexistence: CoexistenceConfig::default(),
            privacy: PrivacyConfig::default(),
            hud_x: None,
            hud_y: None,
        }
    }
}

impl AppConfig {
    pub fn normalize_language_mode(s: &str) -> String {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => "en".into(),
            "hi" | "hindi" => "hi".into(),
            "auto" | "auto_utterance" => "auto_utterance".into(),
            _ => "hinglish_auto".into(),
        }
    }

    pub fn normalize_hindi_script(s: &str) -> String {
        match s.trim().to_ascii_lowercase().as_str() {
            "latin" | "roman" | "hinglish" => "latin".into(),
            _ => "devanagari".into(),
        }
    }

    pub fn normalize_startup_conflict(s: &str) -> String {
        match s.trim().to_ascii_lowercase().as_str() {
            "take_over" | "takeover" => "take_over".into(),
            "standby" => "standby".into(),
            "exit" => "exit".into(),
            _ => "ask".into(),
        }
    }

    pub fn normalize_live_mode(s: &str) -> String {
        match s.trim().to_ascii_lowercase().as_str() {
            "preview" | "hud" | "caption" => "preview".into(),
            "commit_type" | "commit" | "type" | "live_type" => "commit_type".into(),
            _ => "off".into(),
        }
    }

    pub fn normalize_live_language(s: &str) -> String {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => "en".into(),
            "hi" | "hindi" => "hi".into(),
            _ => "auto".into(),
        }
    }

    pub fn load_effective(app_dir: &Path) -> Self {
        let mut cfg = Self::default();
        cfg.merge_from_file(&app_dir.join("config.json"));
        cfg.merge_from_file(&app_dir.join("config.local.json"));
        cfg.normalize();
        cfg
    }

    pub fn load_with_embedded_defaults(embedded_json: &str, override_dir: Option<&Path>) -> Self {
        let mut cfg = Self::default();
        cfg.merge_from_str(embedded_json);
        if let Some(dir) = override_dir {
            cfg.merge_from_file(&dir.join("config.local.json"));
        }
        cfg.normalize();
        cfg
    }

    pub fn normalize(&mut self) {
        self.language_mode = Self::normalize_language_mode(&self.language_mode);
        self.hindi_script = Self::normalize_hindi_script(&self.hindi_script);
        if self.hotkey_normal.trim().is_empty() {
            self.hotkey_normal = "Win+D".into();
        } else {
            self.hotkey_normal = self.hotkey_normal.trim().into();
        }
        if self.hotkey_prompt.trim().is_empty() {
            self.hotkey_prompt = "Win+Shift+D".into();
        } else {
            self.hotkey_prompt = self.hotkey_prompt.trim().into();
        }

        let max_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(1, 8);
        self.asr.num_threads = self.asr.num_threads.clamp(1, max_threads);
        self.asr.beam_size = self.asr.beam_size.clamp(1, 8);
        self.asr.pad_ms = self.asr.pad_ms.clamp(100, 600);
        self.asr.context_bias_score = self.asr.context_bias_score.clamp(0.0, 5.0);
        self.asr.vad_clause_pause_ms = self.asr.vad_clause_pause_ms.clamp(150, 1500);
        self.asr.vad_min_clause_ms = self.asr.vad_min_clause_ms.clamp(150, 2000);
        self.asr.lid_hi_threshold = self.asr.lid_hi_threshold.clamp(0.1, 0.9);
        self.asr.lid_switch_hysteresis = self.asr.lid_switch_hysteresis.clamp(0.0, 0.4);
        self.asr.live_mode = Self::normalize_live_mode(&self.asr.live_mode);
        if self.asr.live_mode == "off" && self.asr.live_preview_enabled {
            self.asr.live_mode = "preview".into();
        }
        self.asr.live_preview_enabled = self.asr.live_mode != "off";
        self.asr.live_language = Self::normalize_live_language(&self.asr.live_language);

        self.audio.preroll_ms = self.audio.preroll_ms.clamp(100, 1000);
        self.coexistence.poll_interval_ms = self.coexistence.poll_interval_ms.clamp(1000, 30000);
        self.coexistence.on_startup_conflict =
            Self::normalize_startup_conflict(&self.coexistence.on_startup_conflict);
        self.privacy.transient_log_idle_clear_min =
            self.privacy.transient_log_idle_clear_min.clamp(5, 240);
    }

    pub fn merge_from_file(&mut self, path: &Path) {
        if let Ok(text) = fs::read_to_string(path) {
            self.merge_from_str(&text);
        }
    }

    pub fn merge_from_str(&mut self, text: &str) {
        let Ok(Value::Object(root)) = serde_json::from_str::<Value>(text) else {
            return;
        };

        if let Some(v) = get_i64(&root, "schema_version") {
            self.schema_version = v as i32;
        }
        if let Some(v) = get_str(&root, "hotkey_normal") {
            self.hotkey_normal = v;
        }
        if let Some(v) = get_str(&root, "hotkey_prompt") {
            self.hotkey_prompt = v;
        }
        if let Some(v) = get_str(&root, "language_mode") {
            self.language_mode = v;
        }
        if let Some(v) = get_str(&root, "hindi_script") {
            self.hindi_script = v;
        }

        if let Some(Value::Object(asr)) = root.get("asr") {
            if let Some(v) = get_str(asr, "pack_en") { self.asr.pack_en = v; }
            if let Some(v) = get_str(asr, "pack_hi") { self.asr.pack_hi = v; }
            if let Some(v) = get_str(asr, "tinylid_model") { self.asr.tinylid_model = v; }
            if let Some(v) = get_str(asr, "tinypar_model") { self.asr.tinypar_model = v; }
            if let Some(v) = get_str(asr, "vad_model") { self.asr.vad_model = v; }
            if let Some(v) = get_bool(asr, "keep_both_packs_warm") { self.asr.keep_both_packs_warm = v; }
            if let Some(v) = get_i64(asr, "num_threads") { self.asr.num_threads = v.max(1) as usize; }
            if let Some(v) = get_i64(asr, "beam_size") { self.asr.beam_size = v.max(1) as u32; }
            if let Some(v) = get_i64(asr, "pad_ms") { self.asr.pad_ms = v as i32; }
            if let Some(v) = get_f64(asr, "context_bias_score") { self.asr.context_bias_score = v as f32; }
            if let Some(v) = get_i64(asr, "vad_clause_pause_ms") { self.asr.vad_clause_pause_ms = v as i32; }
            if let Some(v) = get_i64(asr, "vad_min_clause_ms") { self.asr.vad_min_clause_ms = v as i32; }
            if let Some(v) = get_f64(asr, "lid_hi_threshold") { self.asr.lid_hi_threshold = v as f32; }
            if let Some(v) = get_f64(asr, "lid_switch_hysteresis") { self.asr.lid_switch_hysteresis = v as f32; }
            if let Some(v) = get_bool(asr, "live_preview_enabled") { self.asr.live_preview_enabled = v; }
            if let Some(v) = get_str(asr, "live_mode") { self.asr.live_mode = v; }
            if let Some(v) = get_str(asr, "live_language") { self.asr.live_language = v; }
            if let Some(v) = get_bool(asr, "silence_hallucination_filter") { self.asr.silence_hallucination_filter = v; }
        }

        if let Some(Value::Object(pt)) = root.get("prompt_template") {
            if let Some(v) = get_bool(pt, "enabled") { self.prompt_template.enabled = v; }
            if let Some(v) = get_bool(pt, "save_raw_to_winv") { self.prompt_template.save_raw_to_winv = v; }
        }

        if let Some(Value::Object(au)) = root.get("audio") {
            if let Some(v) = get_bool(au, "always_warm_mic") { self.audio.always_warm_mic = v; }
            if let Some(v) = get_i64(au, "preroll_ms") { self.audio.preroll_ms = v as i32; }
            if let Some(v) = get_bool(au, "save_last_wav") { self.audio.save_last_wav = v; }
        }

        if let Some(Value::Object(dl)) = root.get("delivery") {
            if let Some(v) = get_bool(dl, "use_ghost_paste") { self.delivery.use_ghost_paste = v; }
        }

        if let Some(Value::Object(cx)) = root.get("coexistence") {
            if let Some(v) = get_bool(cx, "detect_groq_whisper") { self.coexistence.detect_groq_whisper = v; }
            if let Some(v) = get_i64(cx, "poll_interval_ms") { self.coexistence.poll_interval_ms = v as i32; }
            if let Some(v) = get_bool(cx, "auto_pause_on_conflict") { self.coexistence.auto_pause_on_conflict = v; }
            if let Some(v) = get_bool(cx, "auto_resume_when_other_exits") { self.coexistence.auto_resume_when_other_exits = v; }
            if let Some(v) = get_str(cx, "on_startup_conflict") { self.coexistence.on_startup_conflict = v; }
        }

        if let Some(Value::Object(pv)) = root.get("privacy") {
            if let Some(v) = get_bool(pv, "log_transcripts_to_disk") { self.privacy.log_transcripts_to_disk = v; }
            if let Some(v) = get_i64(pv, "transient_log_idle_clear_min") { self.privacy.transient_log_idle_clear_min = v as i32; }
        }
    }

    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        self.normalize();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        json = json.replace("\r\n", "\n");
        json.push('\n');

        let tmp_name = format!(
            "{}.tmp",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config.local.json")
        );
        let tmp_path = path.with_file_name(tmp_name);
        fs::write(&tmp_path, json.as_bytes())?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }
}

fn get_str(map: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    let s = map.get(key)?.as_str()?.trim();
    if s.is_empty() { None } else { Some(s.to_string()) }
}

fn get_bool(map: &serde_json::Map<String, Value>, key: &str) -> Option<bool> {
    map.get(key)?.as_bool()
}

fn get_i64(map: &serde_json::Map<String, Value>, key: &str) -> Option<i64> {
    map.get(key)?.as_i64()
}

fn get_f64(map: &serde_json::Map<String, Value>, key: &str) -> Option<f64> {
    map.get(key)?.as_f64()
}
