using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

namespace LocalWhisper.Core.Asr;

public sealed record GlossaryAliasRule(string Variant, string Canonical, bool IsAsciiWord);

public sealed class GlossaryEngine {
    public IReadOnlyList<string> ContextTerms { get; }
    public IReadOnlyList<GlossaryAliasRule> AliasRules { get; }
    public IReadOnlyList<string> CanonicalTerms { get; }

    private readonly List<(Regex Pattern, string Replacement)> _compiledRules = new();

    public GlossaryEngine(IEnumerable<string>? canonicalTerms = null, IEnumerable<GlossaryAliasRule>? aliasRules = null) {
        var canon = (canonicalTerms ?? Array.Empty<string>())
            .Select(s => s.Trim())
            .Where(s => s.Length > 0)
            .Distinct(StringComparer.Ordinal)
            .ToList();

        // Sort longer terms first so "Claude Code" matches before "Claude".
        var aliases = (aliasRules ?? Array.Empty<GlossaryAliasRule>())
            .Where(r => !string.IsNullOrWhiteSpace(r.Variant) && !string.IsNullOrWhiteSpace(r.Canonical))
            .OrderByDescending(r => r.Variant.Length)
            .ToList();

        CanonicalTerms = canon;
        AliasRules = aliases;
        ContextTerms = canon;

        foreach (var rule in aliases) {
            string escaped = Regex.Escape(rule.Variant);
            string pattern = rule.IsAsciiWord
                ? $@"(?<![A-Za-z0-9_]){escaped}(?![A-Za-z0-9_])"
                : escaped;
            _compiledRules.Add((new Regex(pattern, RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled), rule.Canonical));
        }

        // Enforce exact casing for canonical ASCII terms as well.
        foreach (var term in canon.OrderByDescending(t => t.Length)) {
            if (!IsMostlyAsciiWord(term)) continue;
            string escaped = Regex.Escape(term);
            string pattern = $@"(?<![A-Za-z0-9_]){escaped}(?![A-Za-z0-9_])";
            _compiledRules.Add((new Regex(pattern, RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled), term));
        }
    }

    public static GlossaryEngine LoadFromFile(string path) {
        if (!File.Exists(path)) return new GlossaryEngine();
        return Parse(File.ReadAllText(path, Encoding.UTF8));
    }

    public static GlossaryEngine Parse(string content) {
        var canon = new List<string>();
        var aliases = new List<GlossaryAliasRule>();

        foreach (string raw in (content ?? "").Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries)) {
            string line = raw.Trim();
            if (line.Length == 0 || line.StartsWith('#')) continue;

            int arrow = line.IndexOf("->", StringComparison.Ordinal);
            if (arrow > 0) {
                string variant = line.Substring(0, arrow).Trim();
                string target = line.Substring(arrow + 2).Trim();
                if (variant.Length > 0 && target.Length > 0) {
                    aliases.Add(new GlossaryAliasRule(variant, target, IsMostlyAsciiWord(variant)));
                    if (!canon.Contains(target, StringComparer.Ordinal)) canon.Add(target);
                }
            } else {
                if (!canon.Contains(line, StringComparer.Ordinal)) canon.Add(line);
            }
        }

        return new GlossaryEngine(canon, aliases);
    }

    /// <summary>
    /// Formats context phrases for TinyASR `set_context_phrases` (newline-separated).
    /// Note: upstream TinyASR filters single-BPE-token entries; exact-case post-pass rescues them.
    /// </summary>
    public string BuildContextPhrasesBlock() => string.Join("\n", ContextTerms);

    public string ApplyPostCorrections(string text) {
        if (string.IsNullOrWhiteSpace(text)) return text ?? "";
        string output = text;
        foreach (var (pattern, replacement) in _compiledRules) {
            output = pattern.Replace(output, replacement);
        }
        return output;
    }

    private static bool IsMostlyAsciiWord(string s) {
        if (string.IsNullOrEmpty(s)) return false;
        foreach (char c in s) {
            if (c > 127) return false;
        }
        return true;
    }
}
