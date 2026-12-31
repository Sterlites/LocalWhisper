/// Deterministic, zero-LLM Devanagari-to-casual-Latin (Romanized Hinglish) transliterator.
/// Non-Devanagari characters (English words, code identifiers, digits, URLs) pass through unchanged.
pub struct HiScriptTransliterator;

const VIRAMA: char = '्';
const NUKTA: char = '़';
const ANUSVARA: char = 'ं';
const CHANDRABINDU: char = 'ँ';
const VISARGA: char = 'ः';
const DANDA: char = '।';
const DOUBLE_DANDA: char = '॥';

impl HiScriptTransliterator {
    pub fn contains_devanagari(text: &str) -> bool {
        text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
    }

    pub fn to_latin(input: &str) -> String {
        if input.is_empty() {
            return String::new();
        }
        let chars: Vec<char> = input.chars().collect();
        let mut out = String::with_capacity(input.len());
        let mut i = 0;

        while i < chars.len() {
            let c = chars[i];

            if c == DANDA || c == DOUBLE_DANDA {
                out.push('.');
                i += 1;
                continue;
            }
            if let Some(d) = map_digit(c) {
                out.push_str(d);
                i += 1;
                continue;
            }
            if let Some(v) = map_independent_vowel(c) {
                out.push_str(v);
                i += 1;
                continue;
            }
            if c == ANUSVARA || c == CHANDRABINDU {
                let next = chars.get(i + 1).copied().unwrap_or('\0');
                if matches!(next, 'प' | 'फ' | 'ब' | 'भ' | 'म') {
                    out.push('m');
                } else {
                    out.push('n');
                }
                i += 1;
                continue;
            }
            if c == VISARGA {
                out.push('h');
                i += 1;
                continue;
            }

            if let Some(mut cons) = map_consonant(c) {
                if i + 1 < chars.len() && chars[i + 1] == NUKTA {
                    cons = match c {
                        'क' => "q",
                        'ख' => "kh",
                        'ग' => "gh",
                        'ज' => "z",
                        'ड' => "r",
                        'ढ' => "rh",
                        'फ' => "f",
                        _ => cons,
                    };
                    i += 1;
                }

                out.push_str(cons);

                if i + 1 < chars.len() {
                    let next = chars[i + 1];
                    if next == VIRAMA {
                        i += 1;
                    } else if let Some(matra) = map_matra(next) {
                        out.push_str(matra);
                        i += 1;
                    } else if is_word_end(&chars, i + 1) {
                        // Word-final schwa deletion
                    } else {
                        out.push('a');
                    }
                }
                i += 1;
                continue;
            }

            if c == VIRAMA || c == NUKTA {
                i += 1;
                continue;
            }
            if let Some(matra) = map_matra(c) {
                out.push_str(matra);
                i += 1;
                continue;
            }

            out.push(c);
            i += 1;
        }

        out
    }
}

fn is_word_end(chars: &[char], next_index: usize) -> bool {
    if next_index >= chars.len() {
        return true;
    }
    let ch = chars[next_index];
    !('\u{0900}'..='\u{097F}').contains(&ch) || ch == DANDA || ch == DOUBLE_DANDA
}

fn map_independent_vowel(c: char) -> Option<&'static str> {
    Some(match c {
        'अ' => "a",
        'आ' => "aa",
        'इ' => "i",
        'ई' => "ee",
        'उ' => "u",
        'ऊ' => "oo",
        'ऋ' => "ri",
        'ए' | 'ऍ' => "e",
        'ऐ' => "ai",
        'ओ' | 'ऑ' => "o",
        'औ' => "au",
        _ => return None,
    })
}

fn map_consonant(c: char) -> Option<&'static str> {
    Some(match c {
        'क' => "k",
        'ख' | '\u{0959}' => "kh",
        'ग' => "g",
        'घ' | '\u{095A}' => "gh",
        'ङ' => "ng",
        'च' => "ch",
        'छ' => "chh",
        'ज' => "j",
        'झ' => "jh",
        'ञ' => "ny",
        'ट' | 'त' => "t",
        'ठ' | 'थ' => "th",
        'ड' | 'द' => "d",
        'ढ' | 'ध' => "dh",
        'ण' | 'न' => "n",
        'प' => "p",
        'फ' => "ph",
        'ब' => "b",
        'भ' => "bh",
        'म' => "m",
        'य' | '\u{095F}' => "y",
        'र' | '\u{095C}' => "r",
        'ल' | 'ळ' => "l",
        'व' => "v",
        'श' | 'ष' => "sh",
        'स' => "s",
        'ह' => "h",
        '\u{0958}' => "q",
        '\u{095B}' => "z",
        '\u{095D}' => "rh",
        '\u{095E}' => "f",
        _ => return None,
    })
}

fn map_matra(c: char) -> Option<&'static str> {
    Some(match c {
        'ा' => "a",
        'ि' | 'ी' => "i",
        'ु' | 'ू' => "u",
        'ृ' => "ri",
        'े' | 'ॅ' => "e",
        'ै' => "ai",
        'ो' | 'ॉ' => "o",
        'ौ' => "au",
        _ => return None,
    })
}

fn map_digit(c: char) -> Option<&'static str> {
    Some(match c {
        '०' => "0",
        '१' => "1",
        '२' => "2",
        '३' => "3",
        '४' => "4",
        '५' => "5",
        '६' => "6",
        '७' => "7",
        '८' => "8",
        '९' => "9",
        _ => return None,
    })
}
