using System;
using System.Collections.Generic;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;

namespace LocalWhisper.Core.Prompt;

public sealed class OfflinePromptOutcome {
    public string RawTranscript { get; init; } = "";
    public string CleanedBody { get; init; } = "";
    public string DetectedTarget { get; init; } = "generic";
    public string TemplateGroup { get; init; } = "generic";
    public string FinalPrompt { get; init; } = "";
}

/// <summary>
/// Deterministic, zero-LLM prompt template formatter for Win+Shift+D on Tier 0.
/// Never invents facts or requirements; strips explicit routing phrases and wraps verbatim speech.
/// </summary>
public sealed class OfflinePromptFormatter {
    private static readonly (Regex Pattern, string Target, string Group)[] RoutingPatterns = {
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:anti[\s\-]?gravity|एंटीग्रेविटी)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Antigravity", "coding_agent"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:claude\s+code|क्लॉड\s+कोड)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Claude Code", "coding_agent"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:cursor|कर्सर)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Cursor", "coding_agent"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:windsurf|विंडसर्फ)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Windsurf", "coding_agent"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:github\s+copilot|copilot|कोपायलट)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Copilot", "coding_agent"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:codex)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Codex", "coding_agent"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:claude|क्लॉड)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Claude", "claude"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:chat\s?gpt|चैटजीपीटी)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "ChatGPT", "chatgpt"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:gemini|जेमिनी)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Gemini", "gemini"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:grok|ग्रोक)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Grok", "grok"),
        (new Regex(@"^\s*(?:this\s+is\s+for|prompt\s+for|ask|tell|in|for|use)\s+(?:perplexity|परप्लेक्सिटी)\s*[,:\.\-—]?\s*", RegexOptions.IgnoreCase | RegexOptions.Compiled), "Perplexity", "perplexity")
    };

    private static readonly Regex MultiSpace = new(@"[ \t]{2,}", RegexOptions.Compiled);
    private readonly Dictionary<string, string> _templates;

    public OfflinePromptFormatter(Dictionary<string, string>? templates = null) {
        _templates = templates ?? DefaultTemplates();
    }

    public static OfflinePromptFormatter LoadFromFile(string path) {
        if (!File.Exists(path)) return new OfflinePromptFormatter();
        return new OfflinePromptFormatter(ParseTemplates(File.ReadAllText(path, Encoding.UTF8)));
    }

    public static Dictionary<string, string> ParseTemplates(string markdown) {
        var map = DefaultTemplates();
        if (string.IsNullOrWhiteSpace(markdown)) return map;

        string? currentKey = null;
        var buf = new List<string>();

        void Flush() {
            if (currentKey is not null) {
                string body = string.Join("\n", buf).Trim();
                if (body.Contains("{BODY}", StringComparison.Ordinal)) {
                    map[currentKey] = body;
                }
            }
            buf.Clear();
        }

        foreach (string rawLine in markdown.Replace("\r\n", "\n").Replace('\r', '\n').Split('\n')) {
            var header = Regex.Match(rawLine, @"^##\s*\[([a-z0-9_]+)\]\s*$", RegexOptions.IgnoreCase);
            if (header.Success) {
                Flush();
                currentKey = header.Groups[1].Value.Trim().ToLowerInvariant();
                continue;
            }
            if (currentKey is null) continue;
            if (rawLine.TrimStart().StartsWith('#') && !rawLine.TrimStart().StartsWith("###")) continue;
            buf.Add(rawLine);
        }
        Flush();
        return map;
    }

    public OfflinePromptOutcome Format(string rawTranscript) {
        string text = (rawTranscript ?? "").Trim();
        if (text.Length == 0) {
            return new OfflinePromptOutcome { RawTranscript = "" };
        }

        string detectedTarget = "generic";
        string group = "generic";
        string body = text;

        foreach (var (pattern, target, targetGroup) in RoutingPatterns) {
            var m = pattern.Match(body);
            if (m.Success) {
                detectedTarget = target;
                group = targetGroup;
                body = body.Substring(m.Length).Trim();
                break;
            }
        }

        body = MultiSpace.Replace(body, " ").Trim();
        if (body.Length > 0 && char.IsLower(body[0])) {
            body = char.ToUpperInvariant(body[0]) + body.Substring(1);
        }
        if (body.Length == 0) body = text;

        string template = _templates.TryGetValue(group, out var t) ? t : _templates["generic"];
        string rendered = template.Replace("{BODY}", body, StringComparison.Ordinal).Trim();

        return new OfflinePromptOutcome {
            RawTranscript = text,
            CleanedBody = body,
            DetectedTarget = detectedTarget,
            TemplateGroup = group,
            FinalPrompt = rendered
        };
    }

    private static Dictionary<string, string> DefaultTemplates() => new(StringComparer.OrdinalIgnoreCase) {
        ["coding_agent"] = "### Goal\n{BODY}\n\n### Working Style\n- Inspect the relevant files first before making changes.\n- For multi-step or multi-file work, outline a short plan before editing.\n- Keep changes minimal and reviewable; summarize what changed and how it was verified.\n- State assumptions or ask clarifying questions instead of guessing.",
        ["claude"] = "<task>\n{BODY}\n</task>\n\n<guidelines>\n- Clearly separate context, instructions, and any constraints.\n- If anything is uncertain or missing, say so explicitly rather than guessing.\n</guidelines>",
        ["chatgpt"] = "### Task\n{BODY}\n\n### Notes\n- Present the response clearly with concise headings or bullets.\n- Ask clarifying questions if any requirement is underspecified.",
        ["gemini"] = "### Context & Task\n{BODY}\n\n### Expected Response\n- Provide a clear, structured response covering only what is requested above.",
        ["grok"] = "{BODY}\n\n(Be direct and specific; note if up-to-date or real-time verification is needed.)",
        ["perplexity"] = "{BODY}\n\n(Include authoritative sources and publication dates.)",
        ["generic"] = "### Request\n{BODY}\n\n### Notes\n- State any assumptions or ask clarifying questions if anything above is ambiguous."
    };
}
