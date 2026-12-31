use regex::{Regex, RegexBuilder};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct GlossaryAliasRule {
    pub variant: String,
    pub canonical: String,
    pub is_ascii_word: bool,
}

#[derive(Debug, Clone)]
struct CompiledRule {
    regex: Regex,
    replacement: String,
    is_ascii_word: bool,
}

#[derive(Debug, Clone, Default)]
pub struct GlossaryEngine {
    pub canonical_terms: Vec<String>,
    pub alias_rules: Vec<GlossaryAliasRule>,
    compiled_rules: Vec<CompiledRule>,
}

impl GlossaryEngine {
    pub fn new(canonical_terms: Vec<String>, alias_rules: Vec<GlossaryAliasRule>) -> Self {
        let mut canon = Vec::new();
        for raw in canonical_terms {
            let t = raw.trim().to_string();
            if !t.is_empty() && !canon.contains(&t) {
                canon.push(t);
            }
        }

        let mut aliases: Vec<GlossaryAliasRule> = alias_rules
            .into_iter()
            .filter(|r| !r.variant.trim().is_empty() && !r.canonical.trim().is_empty())
            .collect();
        aliases.sort_by(|a, b| b.variant.chars().count().cmp(&a.variant.chars().count()));

        let mut compiled_rules = Vec::new();

        for rule in &aliases {
            let escaped = regex::escape(&rule.variant);
            let pattern = if rule.is_ascii_word {
                format!(r"(?i)(^|[^A-Za-z0-9_])({escaped})($|[^A-Za-z0-9_])")
            } else {
                format!(r"(?i){escaped}")
            };
            if let Ok(re) = RegexBuilder::new(&pattern).build() {
                compiled_rules.push(CompiledRule {
                    regex: re,
                    replacement: rule.canonical.clone(),
                    is_ascii_word: rule.is_ascii_word,
                });
            }
        }

        let mut sorted_canon = canon.clone();
        sorted_canon.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));
        for term in sorted_canon {
            if !is_mostly_ascii_word(&term) {
                continue;
            }
            let escaped = regex::escape(&term);
            let pattern = format!(r"(?i)(^|[^A-Za-z0-9_])({escaped})($|[^A-Za-z0-9_])");
            if let Ok(re) = RegexBuilder::new(&pattern).build() {
                compiled_rules.push(CompiledRule {
                    regex: re,
                    replacement: term,
                    is_ascii_word: true,
                });
            }
        }

        Self {
            canonical_terms: canon,
            alias_rules: aliases,
            compiled_rules,
        }
    }

    pub fn load_from_file(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(content) => Self::parse(&content),
            Err(_) => Self::default(),
        }
    }

    pub fn parse(content: &str) -> Self {
        let mut canon = Vec::new();
        let mut aliases = Vec::new();

        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(idx) = line.find("->") {
                let variant = line[..idx].trim();
                let target = line[idx + 2..].trim();
                if !variant.is_empty() && !target.is_empty() {
                    aliases.push(GlossaryAliasRule {
                        variant: variant.to_string(),
                        canonical: target.to_string(),
                        is_ascii_word: is_mostly_ascii_word(variant),
                    });
                    if !canon.iter().any(|c| c == target) {
                        canon.push(target.to_string());
                    }
                }
            } else if !canon.iter().any(|c| c == line) {
                canon.push(line.to_string());
            }
        }

        Self::new(canon, aliases)
    }

    pub fn build_context_phrases_block(&self) -> String {
        self.canonical_terms.join("\n")
    }

    pub fn apply_post_corrections(&self, text: &str) -> String {
        if text.trim().is_empty() {
            return text.to_string();
        }
        let mut output = text.to_string();
        for rule in &self.compiled_rules {
            if rule.is_ascii_word {
                // Loop until fixed point in case two matches share a single delimiter space.
                loop {
                    let next = rule
                        .regex
                        .replace_all(&output, |caps: &regex::Captures| {
                            format!("{}{}{}", &caps[1], rule.replacement, &caps[3])
                        })
                        .into_owned();
                    if next == output {
                        break;
                    }
                    output = next;
                }
            } else {
                output = rule
                    .regex
                    .replace_all(&output, rule.replacement.as_str())
                    .into_owned();
            }
        }
        output
    }
}

fn is_mostly_ascii_word(s: &str) -> bool {
    !s.is_empty() && s.is_ascii()
}
