use regex::{Regex, RegexBuilder};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct OfflinePromptOutcome {
    pub raw_transcript: String,
    pub cleaned_body: String,
    pub detected_target: String,
    pub template_group: String,
    pub final_prompt: String,
}

struct RoutingRule {
    regex: Regex,
    target: &'static str,
    group: &'static str,
}

pub struct OfflinePromptFormatter {
    templates: HashMap<String, String>,
    rules: Vec<RoutingRule>,
    multi_space: Regex,
}

impl Default for OfflinePromptFormatter {
    fn default() -> Self {
        Self::new(Self::default_templates())
    }
}

impl OfflinePromptFormatter {
    pub fn new(templates: HashMap<String, String>) -> Self {
        let specs: &[(&str, &str, &str)] = &[
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:anti[\s\-]?gravity|एंटीग्रेविटी)\s*[,:\.\-—]?\s*", "Antigravity", "coding_agent"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:claude\s+code|क्लॉड\s+कोड)\s*[,:\.\-—]?\s*", "Claude Code", "coding_agent"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:cursor|कर्सर)\s*[,:\.\-—]?\s*", "Cursor", "coding_agent"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:windsurf|विंडसर्फ)\s*[,:\.\-—]?\s*", "Windsurf", "coding_agent"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:github\s+copilot|copilot|कोपायलट)\s*[,:\.\-—]?\s*", "Copilot", "coding_agent"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:codex)\s*[,:\.\-—]?\s*", "Codex", "coding_agent"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:claude|क्लॉड)\s*[,:\.\-—]?\s*", "Claude", "claude"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:chat\s?gpt|चैटजीपीटी)\s*[,:\.\-—]?\s*", "ChatGPT", "chatgpt"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:gemini|जेमिनी)\s*[,:\.\-—]?\s*", "Gemini", "gemini"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:grok|ग्रोक)\s*[,:\.\-—]?\s*", "Grok", "grok"),
            (r"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:perplexity|परप्लेक्सिटी)\s*[,:\.\-—]?\s*", "Perplexity", "perplexity"),
        ];

        let rules = specs
            .iter()
            .filter_map(|(pat, target, group)| {
                RegexBuilder::new(pat)
                    .case_insensitive(true)
                    .build()
                    .ok()
                    .map(|regex| RoutingRule {
                        regex,
                        target,
                        group,
                    })
            })
            .collect();

        Self {
            templates,
            rules,
            multi_space: Regex::new(r"[ \t]{2,}").unwrap(),
        }
    }

    pub fn load_from_file(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(md) => Self::new(Self::parse_templates(&md)),
            Err(_) => Self::default(),
        }
    }

    pub fn from_markdown(md: &str) -> Self {
        Self::new(Self::parse_templates(md))
    }

    pub fn parse_templates(markdown: &str) -> HashMap<String, String> {
        let mut map = Self::default_templates();
        if markdown.trim().is_empty() {
            return map;
        }
        let header_re = RegexBuilder::new(r"^##\s*\[([a-z0-9_]+)\]\s*$")
            .case_insensitive(true)
            .build()
            .unwrap();

        let mut current_key: Option<String> = None;
        let mut buf: Vec<&str> = Vec::new();

        let flush = |key: &mut Option<String>, buf: &mut Vec<&str>, map: &mut HashMap<String, String>| {
            if let Some(k) = key.take() {
                let body = buf.join("\n").trim().to_string();
                if body.contains("{BODY}") {
                    map.insert(k, body);
                }
            }
            buf.clear();
        };

        let normalized = markdown.replace("\r\n", "\n").replace('\r', "\n");
        for raw_line in normalized.split('\n') {
            if let Some(caps) = header_re.captures(raw_line) {
                flush(&mut current_key, &mut buf, &mut map);
                current_key = Some(caps[1].trim().to_ascii_lowercase());
                continue;
            }
            if current_key.is_none() {
                continue;
            }
            let trimmed_start = raw_line.trim_start();
            if trimmed_start.starts_with('#') && !trimmed_start.starts_with("###") {
                continue;
            }
            buf.push(raw_line);
        }
        flush(&mut current_key, &mut buf, &mut map);
        map
    }

    pub fn format(&self, raw_transcript: &str) -> OfflinePromptOutcome {
        let text = raw_transcript.trim();
        if text.is_empty() {
            return OfflinePromptOutcome {
                raw_transcript: String::new(),
                cleaned_body: String::new(),
                detected_target: "generic".into(),
                template_group: "generic".into(),
                final_prompt: String::new(),
            };
        }

        let mut detected_target = "generic";
        let mut group = "generic";
        let mut body = text.to_string();

        for rule in &self.rules {
            if let Some(m) = rule.regex.find(&body) {
                detected_target = rule.target;
                group = rule.group;
                body = body[m.end()..].trim().to_string();
                break;
            }
        }

        body = self.multi_space.replace_all(&body, " ").trim().to_string();
        if let Some(first) = body.chars().next() {
            if first.is_lowercase() {
                let mut upper = first.to_uppercase().to_string();
                upper.push_str(&body[first.len_utf8()..]);
                body = upper;
            }
        }
        if body.is_empty() {
            body = text.to_string();
        }

        let template = self
            .templates
            .get(group)
            .or_else(|| self.templates.get("generic"))
            .map(String::as_str)
            .unwrap_or("{BODY}");
        let rendered = template.replace("{BODY}", &body).trim().to_string();

        OfflinePromptOutcome {
            raw_transcript: text.to_string(),
            cleaned_body: body,
            detected_target: detected_target.to_string(),
            template_group: group.to_string(),
            final_prompt: rendered,
        }
    }

    fn default_templates() -> HashMap<String, String> {
        let mut m = HashMap::new();
        m.insert(
            "coding_agent".into(),
            "### Goal\n{BODY}\n\n### Working Style\n- Inspect the relevant files first before making changes.\n- For multi-step or multi-file work, outline a short plan before editing.\n- Keep changes minimal and reviewable; summarize what changed and how it was verified.\n- State assumptions or ask clarifying questions instead of guessing.".into(),
        );
        m.insert(
            "claude".into(),
            "<task>\n{BODY}\n</task>\n\n<guidelines>\n- Clearly separate context, instructions, and any constraints.\n- If anything is uncertain or missing, say so explicitly rather than guessing.\n</guidelines>".into(),
        );
        m.insert(
            "chatgpt".into(),
            "### Task\n{BODY}\n\n### Notes\n- Present the response clearly with concise headings or bullets.\n- Ask clarifying questions if any requirement is underspecified.".into(),
        );
        m.insert(
            "gemini".into(),
            "### Context & Task\n{BODY}\n\n### Expected Response\n- Provide a clear, structured response covering only what is requested above.".into(),
        );
        m.insert(
            "grok".into(),
            "{BODY}\n\n(Be direct and specific; note if up-to-date or real-time verification is needed.)".into(),
        );
        m.insert(
            "perplexity".into(),
            "{BODY}\n\n(Include authoritative sources and publication dates.)".into(),
        );
        m.insert(
            "generic".into(),
            "### Request\n{BODY}\n\n### Notes\n- State any assumptions or ask clarifying questions if anything above is ambiguous.".into(),
        );
        m
    }
}
