use regex::RegexBuilder;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HallucinationCheckResult {
    pub cleaned_text: String,
    pub filtered: bool,
}

const ISOLATED_SILENCE_ARTIFACTS: &[&str] = &[
    "hvala",
    "terima kasih",
    "thank you",
    "thanks",
    "thanks for watching",
    "धन्यवाद",
    "शुक्रिया",
    "subtitles by",
    "amara.org",
];

pub struct HallucinationFilter;

impl HallucinationFilter {
    pub fn has_meaningful_speech_energy(pcm16k: &[f32]) -> bool {
        Self::has_meaningful_speech_energy_with(pcm16k, 0.0045, 0.03)
    }

    pub fn has_meaningful_speech_energy_with(
        pcm16k: &[f32],
        min_rms: f32,
        min_active_frame_ratio: f32,
    ) -> bool {
        const FRAME_LEN: usize = 320;
        if pcm16k.len() < FRAME_LEN {
            return false;
        }
        let total_frames = pcm16k.len() / FRAME_LEN;
        if total_frames == 0 {
            return false;
        }

        let mut active = 0usize;
        for f in 0..total_frames {
            let slice = &pcm16k[f * FRAME_LEN..(f + 1) * FRAME_LEN];
            let sum: f64 = slice.iter().map(|&s| (s as f64) * (s as f64)).sum();
            let rms = (sum / FRAME_LEN as f64).sqrt() as f32;
            if rms >= min_rms {
                active += 1;
            }
        }
        (active as f32 / total_frames as f32) >= min_active_frame_ratio
    }

    pub fn measure_trailing_silence_sec(pcm16k: &[f32]) -> f64 {
        const FRAME_LEN: usize = 320;
        const SAMPLE_RATE: f64 = 16000.0;
        const SILENCE_RMS: f64 = 0.004;

        let frames = pcm16k.len() / FRAME_LEN;
        let mut silent_frames = 0usize;
        for f in (0..frames).rev() {
            let slice = &pcm16k[f * FRAME_LEN..(f + 1) * FRAME_LEN];
            let sum: f64 = slice.iter().map(|&s| (s as f64) * (s as f64)).sum();
            if (sum / FRAME_LEN as f64).sqrt() <= SILENCE_RMS {
                silent_frames += 1;
            } else {
                break;
            }
        }
        (silent_frames * FRAME_LEN) as f64 / SAMPLE_RATE
    }

    pub fn clean(
        raw_text: &str,
        audio_sec: f64,
        trailing_silence_sec: f64,
        enabled: bool,
    ) -> HallucinationCheckResult {
        let text = raw_text.trim();
        if !enabled || text.is_empty() {
            return HallucinationCheckResult {
                cleaned_text: text.to_string(),
                filtered: false,
            };
        }

        let normalized = normalize_bare(text).to_lowercase();
        if ISOLATED_SILENCE_ARTIFACTS
            .iter()
            .any(|a| *a == normalized)
            && (audio_sec < 1.8 || trailing_silence_sec >= 1.2)
        {
            return HallucinationCheckResult {
                cleaned_text: String::new(),
                filtered: true,
            };
        }

        if trailing_silence_sec >= 1.5 {
            for artifact in ISOLATED_SILENCE_ARTIFACTS {
                let pat = format!(
                    r"(?:^|[\.\?!।]\s+)({}[\.\?!।]?)\s*$",
                    regex::escape(artifact)
                );
                if let Ok(re) = RegexBuilder::new(&pat).case_insensitive(true).build() {
                    if let Some(m) = re.find(text) {
                        if m.start() > 0 {
                            let first_char = text[m.start()..].chars().next();
                            let keep_len = match first_char {
                                Some(c @ ('.' | '?' | '!' | '।')) => m.start() + c.len_utf8(),
                                _ => m.start(),
                            };
                            let stripped = text[..keep_len].trim();
                            if !stripped.is_empty() {
                                return HallucinationCheckResult {
                                    cleaned_text: stripped.to_string(),
                                    filtered: true,
                                };
                            }
                        }
                    }
                }
            }
        }

        HallucinationCheckResult {
            cleaned_text: text.to_string(),
            filtered: false,
        }
    }
}

fn normalize_bare(s: &str) -> &str {
    s.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '.' | ',' | '!' | '।' | '॥' | '?' | '"' | '\'')
    })
}
