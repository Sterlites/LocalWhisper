using System.Collections.Generic;
using System.Text;

namespace LocalWhisper.Core.Asr;

/// <summary>
/// Deterministic, zero-LLM Devanagari-to-casual-Latin (Romanized Hinglish) transliterator.
/// Non-Devanagari characters (English words, code identifiers, digits, URLs) pass through unchanged.
/// </summary>
public static class HiScriptTransliterator {
    private static readonly Dictionary<char, string> IndependentVowels = new() {
        ['अ'] = "a", ['आ'] = "aa", ['इ'] = "i", ['ई'] = "ee",
        ['उ'] = "u", ['ऊ'] = "oo", ['ऋ'] = "ri", ['ए'] = "e",
        ['ऐ'] = "ai", ['ओ'] = "o", ['औ'] = "au", ['ऑ'] = "o", ['ऍ'] = "e"
    };

    private static readonly Dictionary<char, string> Consonants = new() {
        ['क'] = "k", ['ख'] = "kh", ['ग'] = "g", ['घ'] = "gh", ['ङ'] = "ng",
        ['च'] = "ch", ['छ'] = "chh", ['ज'] = "j", ['झ'] = "jh", ['ञ'] = "ny",
        ['ट'] = "t", ['ठ'] = "th", ['ड'] = "d", ['ढ'] = "dh", ['ण'] = "n",
        ['त'] = "t", ['थ'] = "th", ['द'] = "d", ['ध'] = "dh", ['न'] = "n",
        ['प'] = "p", ['फ'] = "ph", ['ब'] = "b", ['भ'] = "bh", ['म'] = "m",
        ['य'] = "y", ['र'] = "r", ['ल'] = "l", ['व'] = "v",
        ['श'] = "sh", ['ष'] = "sh", ['स'] = "s", ['ह'] = "h",
        ['ळ'] = "l",
        // Nukta precomposed single-codepoint forms (U+0958..U+095F)
        ['\u0958'] = "q", ['\u0959'] = "kh", ['\u095A'] = "gh", ['\u095B'] = "z",
        ['\u095C'] = "r", ['\u095D'] = "rh", ['\u095E'] = "f", ['\u095F'] = "y"
    };

    private static readonly Dictionary<char, string> Matras = new() {
        ['ा'] = "a", ['ि'] = "i", ['ी'] = "i", ['ु'] = "u", ['ू'] = "u",
        ['ृ'] = "ri", ['े'] = "e", ['ै'] = "ai", ['ो'] = "o", ['ौ'] = "au",
        ['ॉ'] = "o", ['ॅ'] = "e"
    };

    private static readonly Dictionary<char, string> Digits = new() {
        ['०'] = "0", ['१'] = "1", ['२'] = "2", ['३'] = "3", ['४'] = "4",
        ['५'] = "5", ['६'] = "6", ['७'] = "7", ['८'] = "8", ['९'] = "9"
    };

    private const char Virama = '्';
    private const char Nukta = '़';
    private const char Anusvara = 'ं';
    private const char Chandrabindu = 'ँ';
    private const char Visarga = 'ः';
    private const char Danda = '।';
    private const char DoubleDanda = '॥';

    public static bool ContainsDevanagari(string? text) {
        if (string.IsNullOrEmpty(text)) return false;
        foreach (char c in text) {
            if (c >= '\u0900' && c <= '\u097F') return true;
        }
        return false;
    }

    public static string ToLatin(string? input) {
        if (string.IsNullOrEmpty(input)) return input ?? "";
        var sb = new StringBuilder(input.Length);

        for (int i = 0; i < input.Length; i++) {
            char c = input[i];

            if (c == Danda || c == DoubleDanda) { sb.Append('.'); continue; }
            if (Digits.TryGetValue(c, out var digit)) { sb.Append(digit); continue; }
            if (IndependentVowels.TryGetValue(c, out var vowel)) { sb.Append(vowel); continue; }
            if (c == Anusvara || c == Chandrabindu) {
                char next = i + 1 < input.Length ? input[i + 1] : '\0';
                sb.Append(next is 'प' or 'फ' or 'ब' or 'भ' or 'म' ? 'm' : 'n');
                continue;
            }
            if (c == Visarga) { sb.Append('h'); continue; }

            if (Consonants.TryGetValue(c, out var cons)) {
                // Handle combining nukta following base consonant.
                if (i + 1 < input.Length && input[i + 1] == Nukta) {
                    cons = c switch {
                        'क' => "q",
                        'ख' => "kh",
                        'ग' => "gh",
                        'ज' => "z",
                        'ड' => "r",
                        'ढ' => "rh",
                        'फ' => "f",
                        _ => cons
                    };
                    i++;
                }

                sb.Append(cons);

                if (i + 1 < input.Length) {
                    char next = input[i + 1];
                    if (next == Virama) {
                        i++; // suppress inherent 'a'
                    } else if (Matras.TryGetValue(next, out var matra)) {
                        sb.Append(matra);
                        i++;
                    } else if (IsWordEnd(input, i + 1)) {
                        // Typical Hindi word-final schwa deletion (e.g. "नमस्ते" keeps matra, "बंद"/"कल" drop trailing 'a').
                    } else {
                        sb.Append('a');
                    }
                }
                continue;
            }

            if (c == Virama || c == Nukta) continue;
            if (Matras.TryGetValue(c, out var standaloneMatra)) { sb.Append(standaloneMatra); continue; }

            sb.Append(c);
        }

        return sb.ToString();
    }

    private static bool IsWordEnd(string s, int nextIndex) {
        if (nextIndex >= s.Length) return true;
        char ch = s[nextIndex];
        return ch < '\u0900' || ch > '\u097F' || ch == Danda || ch == DoubleDanda;
    }
}
