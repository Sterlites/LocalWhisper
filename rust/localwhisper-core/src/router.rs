use crate::glossary::GlossaryEngine;
use crate::hallucination::HallucinationFilter;
use crate::transliterator::HiScriptTransliterator;
use std::collections::HashSet;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct LidResult {
    pub language: String,
    pub probability: f32,
    pub has_speech: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioClause {
    pub start_sample: usize,
    pub end_sample: usize,
}

impl AudioClause {
    pub fn len_samples(&self) -> usize {
        self.end_sample.saturating_sub(self.start_sample)
    }
}

pub trait AsrPackBackend {
    fn pack_id(&self) -> &str;
    fn transcribe(
        &self,
        pcm16k_mono: &[f32],
        language: &str,
        beam_size: u32,
        context_phrases: &str,
        context_score: f32,
    ) -> String;
}

pub trait LanguageDetectorBackend {
    fn detect(&self, pcm16k_mono: &[f32], candidates_csv: &str) -> LidResult;
}

#[derive(Debug, Clone)]
pub struct TranscriptionOutcome {
    pub text: String,
    pub language_summary: String,
    pub clause_count: usize,
    pub inference_ms: u64,
    pub audio_sec: f64,
    pub filtered_hallucination: bool,
}

impl TranscriptionOutcome {
    pub fn real_time_factor(&self) -> f64 {
        if self.audio_sec > 0.0 {
            (self.inference_ms as f64 / 1000.0) / self.audio_sec
        } else {
            0.0
        }
    }
}

pub struct ClauseSplitter;

impl ClauseSplitter {
    pub fn split_by_pauses(
        pcm16k: &[f32],
        min_pause_ms: usize,
        min_clause_ms: usize,
    ) -> Vec<AudioClause> {
        Self::split_by_pauses_with(pcm16k, min_pause_ms, min_clause_ms, 180, 0.006, 16000)
    }

    pub fn split_by_pauses_with(
        pcm16k: &[f32],
        min_pause_ms: usize,
        min_clause_ms: usize,
        pad_ms: usize,
        speech_rms_threshold: f64,
        sample_rate: usize,
    ) -> Vec<AudioClause> {
        const FRAME_MS: usize = 20;
        let frame_len = sample_rate * FRAME_MS / 1000;
        let total_frames = pcm16k.len() / frame_len;
        if total_frames == 0 {
            return Vec::new();
        }

        let min_pause_frames = (min_pause_ms / FRAME_MS).max(1);
        let min_clause_samples = sample_rate * min_clause_ms / 1000;
        let pad_samples = sample_rate * pad_ms / 1000;

        let mut is_speech = vec![false; total_frames];
        for f in 0..total_frames {
            let slice = &pcm16k[f * frame_len..(f + 1) * frame_len];
            let sum: f64 = slice.iter().map(|&s| (s as f64) * (s as f64)).sum();
            is_speech[f] = (sum / frame_len as f64).sqrt() >= speech_rms_threshold;
        }

        let mut raw: Vec<AudioClause> = Vec::new();
        let mut in_start: Option<usize> = None;
        let mut silent_run = 0usize;

        for (f, &speech) in is_speech.iter().enumerate() {
            if speech {
                if in_start.is_none() {
                    in_start = Some(f);
                }
                silent_run = 0;
            } else if let Some(start_f) = in_start {
                silent_run += 1;
                if silent_run >= min_pause_frames {
                    let end_frame = f + 1 - silent_run;
                    let s = (start_f * frame_len).saturating_sub(pad_samples);
                    let e = (end_frame * frame_len + pad_samples).min(pcm16k.len());
                    if e.saturating_sub(s) >= min_clause_samples {
                        raw.push(AudioClause {
                            start_sample: s,
                            end_sample: e,
                        });
                    } else if let Some(prev) = raw.last_mut() {
                        prev.end_sample = e;
                    } else {
                        raw.push(AudioClause {
                            start_sample: s,
                            end_sample: e,
                        });
                    }
                    in_start = None;
                    silent_run = 0;
                }
            }
        }

        if let Some(start_f) = in_start {
            let s = (start_f * frame_len).saturating_sub(pad_samples);
            let e = pcm16k.len();
            if e.saturating_sub(s) >= min_clause_samples || raw.is_empty() {
                raw.push(AudioClause {
                    start_sample: s,
                    end_sample: e,
                });
            } else if let Some(prev) = raw.last_mut() {
                prev.end_sample = e;
            }
        }

        if raw.is_empty() {
            raw.push(AudioClause {
                start_sample: 0,
                end_sample: pcm16k.len(),
            });
        }

        raw
    }
}

#[derive(Debug, Clone)]
pub struct LanguageRouterOptions {
    pub language_mode: String,
    pub hindi_script: String,
    pub beam_size: u32,
    pub pad_ms: usize,
    pub context_bias_score: f32,
    pub vad_clause_pause_ms: usize,
    pub vad_min_clause_ms: usize,
    pub lid_hi_threshold: f32,
    pub lid_switch_hysteresis: f32,
    pub silence_hallucination_filter: bool,
}

impl Default for LanguageRouterOptions {
    fn default() -> Self {
        Self {
            language_mode: "hinglish_auto".into(),
            hindi_script: "devanagari".into(),
            beam_size: 4,
            pad_ms: 250,
            context_bias_score: 2.0,
            vad_clause_pause_ms: 350,
            vad_min_clause_ms: 400,
            lid_hi_threshold: 0.50,
            lid_switch_hysteresis: 0.08,
            silence_hallucination_filter: true,
        }
    }
}

pub struct LanguageRouter<'a, E, H, L>
where
    E: AsrPackBackend + ?Sized,
    H: AsrPackBackend + ?Sized,
    L: LanguageDetectorBackend + ?Sized,
{
    en_pack: &'a E,
    hi_pack: &'a H,
    lid: Option<&'a L>,
    glossary: &'a GlossaryEngine,
}

impl<'a, E, H, L> LanguageRouter<'a, E, H, L>
where
    E: AsrPackBackend + ?Sized,
    H: AsrPackBackend + ?Sized,
    L: LanguageDetectorBackend + ?Sized,
{
    pub fn new(
        en_pack: &'a E,
        hi_pack: &'a H,
        lid: Option<&'a L>,
        glossary: &'a GlossaryEngine,
    ) -> Self {
        Self {
            en_pack,
            hi_pack,
            lid,
            glossary,
        }
    }

    pub fn transcribe(&self, pcm16k_mono: &[f32], opt: &LanguageRouterOptions) -> TranscriptionOutcome {
        let start = Instant::now();
        let audio_sec = pcm16k_mono.len() as f64 / 16000.0;

        if opt.silence_hallucination_filter
            && !HallucinationFilter::has_meaningful_speech_energy(pcm16k_mono)
        {
            return TranscriptionOutcome {
                text: String::new(),
                language_summary: "nospeech".into(),
                clause_count: 0,
                inference_ms: start.elapsed().as_millis() as u64,
                audio_sec,
                filtered_hallucination: false,
            };
        }

        let context_block = self.glossary.build_context_phrases_block();
        let trailing_silence_sec = HallucinationFilter::measure_trailing_silence_sec(pcm16k_mono);
        let mode = opt.language_mode.trim().to_ascii_lowercase();

        if mode == "en" {
            let padded = pad_with_silence(pcm16k_mono, opt.pad_ms, 16000);
            let raw = self.en_pack.transcribe(
                &padded,
                "en",
                opt.beam_size,
                &context_block,
                opt.context_bias_score,
            );
            return self.finalize_output(&raw, "en", 1, audio_sec, trailing_silence_sec, opt, start);
        }

        if mode == "hi" {
            let padded = pad_with_silence(pcm16k_mono, opt.pad_ms, 16000);
            let raw = self.hi_pack.transcribe(
                &padded,
                "hi",
                opt.beam_size,
                &context_block,
                opt.context_bias_score,
            );
            return self.finalize_output(&raw, "hi", 1, audio_sec, trailing_silence_sec, opt, start);
        }

        if mode == "auto_utterance" || self.lid.is_none() {
            let lang = self.pick_language(pcm16k_mono, None, opt);
            let padded = pad_with_silence(pcm16k_mono, opt.pad_ms, 16000);
            let raw = if lang == "hi" {
                self.hi_pack
                    .transcribe(&padded, "hi", opt.beam_size, &context_block, opt.context_bias_score)
            } else {
                self.en_pack
                    .transcribe(&padded, "en", opt.beam_size, &context_block, opt.context_bias_score)
            };
            return self.finalize_output(&raw, lang, 1, audio_sec, trailing_silence_sec, opt, start);
        }

        let clauses =
            ClauseSplitter::split_by_pauses(pcm16k_mono, opt.vad_clause_pause_ms, opt.vad_min_clause_ms);
        let mut parts = Vec::with_capacity(clauses.len());
        let mut used_langs = HashSet::new();
        let mut prev_lang: Option<&'static str> = None;

        for clause in &clauses {
            let slice = &pcm16k_mono[clause.start_sample..clause.end_sample];
            let lang = self.pick_language(slice, prev_lang, opt);
            prev_lang = Some(lang);

            let padded = pad_with_silence(slice, opt.pad_ms, 16000);
            let text = if lang == "hi" {
                self.hi_pack
                    .transcribe(&padded, "hi", opt.beam_size, &context_block, opt.context_bias_score)
            } else {
                self.en_pack
                    .transcribe(&padded, "en", opt.beam_size, &context_block, opt.context_bias_score)
            };
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            used_langs.insert(lang);
            parts.push(trimmed.to_string());
        }

        let combined = stitch_clauses(&parts);
        let summary = match used_langs.len() {
            0 => "nospeech",
            1 => {
                if used_langs.contains("hi") {
                    "hi"
                } else {
                    "en"
                }
            }
            _ => "hinglish",
        };

        self.finalize_output(
            &combined,
            summary,
            clauses.len(),
            audio_sec,
            trailing_silence_sec,
            opt,
            start,
        )
    }

    fn pick_language(
        &self,
        slice: &[f32],
        prev_lang: Option<&'static str>,
        opt: &LanguageRouterOptions,
    ) -> &'static str {
        let Some(lid) = self.lid else {
            return "en";
        };
        let res = lid.detect(slice, "en,hi");
        if !res.has_speech {
            return prev_lang.unwrap_or("en");
        }
        let is_hi = res.language.eq_ignore_ascii_case("hi");
        let p_hi = if is_hi {
            res.probability
        } else {
            1.0 - res.probability
        };

        match prev_lang {
            None => {
                if p_hi >= opt.lid_hi_threshold {
                    "hi"
                } else {
                    "en"
                }
            }
            Some("en") => {
                if p_hi >= (opt.lid_hi_threshold + opt.lid_switch_hysteresis) {
                    "hi"
                } else {
                    "en"
                }
            }
            Some(_) => {
                if p_hi <= (opt.lid_hi_threshold - opt.lid_switch_hysteresis) {
                    "en"
                } else {
                    "hi"
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn finalize_output(
        &self,
        raw: &str,
        lang_summary: &str,
        clause_count: usize,
        audio_sec: f64,
        trailing_silence_sec: f64,
        opt: &LanguageRouterOptions,
        start: Instant,
    ) -> TranscriptionOutcome {
        let check = HallucinationFilter::clean(
            raw,
            audio_sec,
            trailing_silence_sec,
            opt.silence_hallucination_filter,
        );
        let mut text = self.glossary.apply_post_corrections(&check.cleaned_text);

        if opt.hindi_script.eq_ignore_ascii_case("latin")
            && HiScriptTransliterator::contains_devanagari(&text)
        {
            text = HiScriptTransliterator::to_latin(&text);
        }

        TranscriptionOutcome {
            text: text.trim().to_string(),
            language_summary: lang_summary.to_string(),
            clause_count,
            inference_ms: start.elapsed().as_millis() as u64,
            audio_sec,
            filtered_hallucination: check.filtered,
        }
    }
}

pub fn pad_with_silence(pcm: &[f32], pad_ms: usize, sample_rate: usize) -> Vec<f32> {
    let pad_samples = sample_rate * pad_ms / 1000;
    let mut out = vec![0.0f32; pad_samples + pcm.len() + pad_samples];
    out[pad_samples..pad_samples + pcm.len()].copy_from_slice(pcm);
    out
}

pub fn stitch_clauses(clauses: &[String]) -> String {
    let mut out = String::new();
    for raw in clauses {
        let c = raw.trim();
        if c.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(c);
    }
    out
}
