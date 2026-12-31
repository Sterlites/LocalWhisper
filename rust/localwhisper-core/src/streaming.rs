use serde_json::Value;

#[derive(Debug, Clone, Default)]
pub struct StreamingUpdate {
    pub newly_committed_text: String,
    pub newly_committed_starts_joined: bool,
    pub full_committed_text: String,
    pub partial_text: String,
    pub has_replace: bool,
    pub end_of_utterance: bool,
    pub eou_probability: f32,
}

impl StreamingUpdate {
    pub fn is_empty(&self) -> bool {
        self.newly_committed_text.is_empty()
            && self.partial_text.is_empty()
            && !self.has_replace
            && !self.end_of_utterance
    }
}

/// Pure, testable parser and accumulator for TinyASR C API v10 live session JSON events:
/// `commit`, `partial`, `replace`, and `eou`.
#[derive(Debug, Default)]
pub struct StreamingEventAccumulator {
    committed: String,
    partial: String,
}

impl StreamingEventAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn committed_text(&self) -> &str {
        &self.committed
    }

    pub fn partial_text(&self) -> &str {
        &self.partial
    }

    pub fn display_text(&self) -> String {
        if self.committed.is_empty() {
            return self.partial.clone();
        }
        if self.partial.is_empty() {
            return self.committed.clone();
        }
        let last_ws = self
            .committed
            .chars()
            .last()
            .map(|c| c.is_whitespace())
            .unwrap_or(false);
        let needs_space =
            !last_ws && !self.partial.starts_with('\n') && !self.partial.starts_with(' ');
        if needs_space {
            format!("{} {}", self.committed, self.partial)
        } else {
            format!("{}{}", self.committed, self.partial)
        }
    }

    pub fn reset(&mut self) {
        self.committed.clear();
        self.partial.clear();
    }

    pub fn apply_events_json(&mut self, json: Option<&str>) -> StreamingUpdate {
        let Some(raw) = json.filter(|s| !s.trim().is_empty()) else {
            return StreamingUpdate {
                full_committed_text: self.committed.clone(),
                partial_text: self.partial.clone(),
                ..Default::default()
            };
        };

        let Ok(Value::Array(events)) = serde_json::from_str::<Value>(raw) else {
            return StreamingUpdate {
                full_committed_text: self.committed.clone(),
                partial_text: self.partial.clone(),
                ..Default::default()
            };
        };

        let mut newly_committed = String::new();
        let mut newly_starts_joined = false;
        let mut has_replace = false;
        let mut has_eou = false;
        let mut eou_p: f32 = 0.0;

        for ev in events {
            let Some(ev_type) = ev.get("type").and_then(|v| v.as_str()) else {
                continue;
            };
            match ev_type {
                "commit" => {
                    if let Some(Value::Array(words)) = ev.get("words") {
                        let was_empty = self.committed.is_empty();
                        let (chunk, first_joined) = append_words(&mut self.committed, words);
                        if !chunk.is_empty() {
                            if newly_committed.is_empty() {
                                newly_starts_joined = !was_empty && first_joined;
                            } else {
                                let last_ws = newly_committed
                                    .chars()
                                    .last()
                                    .map(|c| c.is_whitespace())
                                    .unwrap_or(false);
                                if !first_joined
                                    && !last_ws
                                    && !chunk.starts_with('\n')
                                    && !chunk.starts_with(' ')
                                {
                                    newly_committed.push(' ');
                                }
                            }
                            newly_committed.push_str(&chunk);
                        }
                    }
                }
                "replace" => {
                    if let Some(Value::Array(words)) = ev.get("words") {
                        self.committed.clear();
                        append_words(&mut self.committed, words);
                        self.partial.clear();
                        has_replace = true;
                    }
                }
                "partial" => {
                    let mut pb = String::new();
                    if let Some(Value::Array(ow)) = ev.get("open") {
                        append_words(&mut pb, ow);
                    }
                    if let Some(Value::Array(tw)) = ev.get("tail") {
                        append_words(&mut pb, tw);
                    }
                    self.partial = pb.trim().to_string();
                }
                "eou" => {
                    has_eou = true;
                    if let Some(p) = ev.get("p").and_then(|v| v.as_f64()) {
                        eou_p = p as f32;
                    }
                }
                _ => {}
            }
        }

        StreamingUpdate {
            newly_committed_text: newly_committed.trim_matches(' ').to_string(),
            newly_committed_starts_joined: newly_starts_joined,
            full_committed_text: self.committed.trim_matches(' ').to_string(),
            partial_text: self.partial.clone(),
            has_replace,
            end_of_utterance: has_eou && eou_p > 0.5,
            eou_probability: eou_p,
        }
    }
}

fn append_words(target: &mut String, words: &[Value]) -> (String, bool) {
    let mut first_word_joined = false;
    let mut saw_first = false;
    let mut added = String::new();

    for w in words {
        let text = w.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let join = w.get("join").and_then(|v| v.as_bool()).unwrap_or(false);
        if text.is_empty() {
            continue;
        }
        if !saw_first {
            saw_first = true;
            first_word_joined = join;
        }
        if text == "\n" || text == "\n\n" {
            target.push_str(text);
            added.push_str(text);
            continue;
        }
        let target_last_ws = target
            .chars()
            .last()
            .map(|c| c.is_whitespace())
            .unwrap_or(true);
        let text_first_ws = text
            .chars()
            .next()
            .map(|c| c.is_whitespace())
            .unwrap_or(false);
        if !join && !target.is_empty() && !target_last_ws && !text_first_ws {
            target.push(' ');
            if !added.is_empty() && !added.chars().last().map(|c| c.is_whitespace()).unwrap_or(true) {
                added.push(' ');
            }
        }
        target.push_str(text);
        added.push_str(text);
    }

    (added, first_word_joined)
}
