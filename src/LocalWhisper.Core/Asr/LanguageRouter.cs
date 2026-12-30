using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Text;

namespace LocalWhisper.Core.Asr;

public sealed record LidResult(string Language, float Probability, bool HasSpeech);

public sealed record AudioClause(int StartSample, int EndSample) {
    public int LengthSamples => EndSample - StartSample;
}

public interface IAsrPackBackend : IDisposable {
    string PackId { get; }
    string Transcribe(ReadOnlySpan<float> pcm16kMono, string language, int beamSize, string contextPhrases, float contextScore);
}

public interface ILanguageDetectorBackend : IDisposable {
    LidResult Detect(ReadOnlySpan<float> pcm16kMono, string candidatesCsv);
}

public sealed class TranscriptionOutcome {
    public string Text { get; init; } = "";
    public string LanguageSummary { get; init; } = "";
    public int ClauseCount { get; init; }
    public long InferenceMs { get; init; }
    public double AudioSec { get; init; }
    public bool FilteredHallucination { get; init; }
    public double RealTimeFactor => AudioSec > 0 ? (InferenceMs / 1000.0) / AudioSec : 0.0;
}

/// <summary>
/// Energy-based clause splitter used alongside TinyASR's built-in Silero VAD for
/// per-clause Hinglish language routing (inter-sentence EN/HI switching).
/// </summary>
public static class ClauseSplitter {
    public static List<AudioClause> SplitByPauses(
        ReadOnlySpan<float> pcm16k,
        int minPauseMs = 350,
        int minClauseMs = 400,
        int padMs = 180,
        float speechRmsThreshold = 0.006f,
        int sampleRate = 16000) {
        const int frameMs = 20;
        int frameLen = sampleRate * frameMs / 1000;
        int totalFrames = pcm16k.Length / frameLen;
        if (totalFrames == 0) return new List<AudioClause>();

        int minPauseFrames = Math.Max(1, minPauseMs / frameMs);
        int minClauseSamples = sampleRate * minClauseMs / 1000;
        int padSamples = sampleRate * padMs / 1000;

        bool[] isSpeech = new bool[totalFrames];
        for (int f = 0; f < totalFrames; f++) {
            double sum = 0.0;
            int start = f * frameLen;
            for (int i = 0; i < frameLen; i++) {
                float s = pcm16k[start + i];
                sum += s * s;
            }
            isSpeech[f] = Math.Sqrt(sum / frameLen) >= speechRmsThreshold;
        }

        var raw = new List<AudioClause>();
        int inStart = -1;
        int silentRun = 0;

        for (int f = 0; f < totalFrames; f++) {
            if (isSpeech[f]) {
                if (inStart < 0) inStart = f;
                silentRun = 0;
            } else if (inStart >= 0) {
                silentRun++;
                if (silentRun >= minPauseFrames) {
                    int endFrame = f - silentRun + 1;
                    int s = Math.Max(0, inStart * frameLen - padSamples);
                    int e = Math.Min(pcm16k.Length, endFrame * frameLen + padSamples);
                    if (e - s >= minClauseSamples) {
                        raw.Add(new AudioClause(s, e));
                    } else if (raw.Count > 0) {
                        // Merge tiny blips into previous clause.
                        var prev = raw[^1];
                        raw[^1] = new AudioClause(prev.StartSample, e);
                    } else {
                        raw.Add(new AudioClause(s, e));
                    }
                    inStart = -1;
                    silentRun = 0;
                }
            }
        }

        if (inStart >= 0) {
            int s = Math.Max(0, inStart * frameLen - padSamples);
            int e = pcm16k.Length;
            if (e - s >= minClauseSamples || raw.Count == 0) {
                raw.Add(new AudioClause(s, e));
            } else {
                var prev = raw[^1];
                raw[^1] = new AudioClause(prev.StartSample, e);
            }
        }

        if (raw.Count == 0) {
            raw.Add(new AudioClause(0, pcm16k.Length));
        }

        return raw;
    }
}

public sealed class LanguageRouterOptions {
    public string LanguageMode { get; init; } = "hinglish_auto"; // en | hi | auto_utterance | hinglish_auto
    public string HindiScript { get; init; } = "devanagari";     // devanagari | latin
    public int BeamSize { get; init; } = 4;
    public int PadMs { get; init; } = 250;
    public float ContextBiasScore { get; init; } = 2.0f;
    public int VadClausePauseMs { get; init; } = 350;
    public int VadMinClauseMs { get; init; } = 400;
    public float LidHiThreshold { get; init; } = 0.50f;
    public float LidSwitchHysteresis { get; init; } = 0.08f;
    public bool SilenceHallucinationFilter { get; init; } = true;
}

public sealed class LanguageRouter {
    private readonly Func<IAsrPackBackend> _enPackFactory;
    private readonly Func<IAsrPackBackend> _hiPackFactory;
    private readonly ILanguageDetectorBackend? _lid;
    private readonly GlossaryEngine _glossary;

    public LanguageRouter(
        Func<IAsrPackBackend> enPackFactory,
        Func<IAsrPackBackend> hiPackFactory,
        ILanguageDetectorBackend? lid,
        GlossaryEngine glossary) {
        _enPackFactory = enPackFactory;
        _hiPackFactory = hiPackFactory;
        _lid = lid;
        _glossary = glossary;
    }

    public TranscriptionOutcome Transcribe(ReadOnlySpan<float> pcm16kMono, LanguageRouterOptions opt) {
        var sw = Stopwatch.StartNew();
        double audioSec = pcm16kMono.Length / 16000.0;

        if (opt.SilenceHallucinationFilter && !HallucinationFilter.HasMeaningfulSpeechEnergy(pcm16kMono)) {
            sw.Stop();
            return new TranscriptionOutcome {
                Text = "",
                LanguageSummary = "nospeech",
                ClauseCount = 0,
                InferenceMs = sw.ElapsedMilliseconds,
                AudioSec = audioSec
            };
        }

        string contextBlock = _glossary.BuildContextPhrasesBlock();
        double trailingSilenceSec = HallucinationFilter.MeasureTrailingSilenceSec(pcm16kMono);

        string mode = (opt.LanguageMode ?? "hinglish_auto").Trim().ToLowerInvariant();
        if (mode == "en") {
            float[] padded = PadWithSilence(pcm16kMono, opt.PadMs);
            string raw = _enPackFactory().Transcribe(padded, "en", opt.BeamSize, contextBlock, opt.ContextBiasScore);
            return FinalizeOutput(raw, "en", 1, audioSec, trailingSilenceSec, opt, sw);
        }

        if (mode == "hi") {
            float[] padded = PadWithSilence(pcm16kMono, opt.PadMs);
            string raw = _hiPackFactory().Transcribe(padded, "hi", opt.BeamSize, contextBlock, opt.ContextBiasScore);
            return FinalizeOutput(raw, "hi", 1, audioSec, trailingSilenceSec, opt, sw);
        }

        if (mode == "auto_utterance" || _lid is null) {
            string lang = PickLanguage(pcm16kMono, prevLang: null, opt);
            float[] padded = PadWithSilence(pcm16kMono, opt.PadMs);
            string raw = (lang == "hi" ? _hiPackFactory() : _enPackFactory())
                .Transcribe(padded, lang, opt.BeamSize, contextBlock, opt.ContextBiasScore);
            return FinalizeOutput(raw, lang, 1, audioSec, trailingSilenceSec, opt, sw);
        }

        // hinglish_auto: split on pauses and route each clause to EN or HI with hysteresis.
        var clauses = ClauseSplitter.SplitByPauses(pcm16kMono, opt.VadClausePauseMs, opt.VadMinClauseMs);
        var parts = new List<string>(clauses.Count);
        var usedLangs = new HashSet<string>(StringComparer.Ordinal);
        string? prevLang = null;

        foreach (var clause in clauses) {
            var slice = pcm16kMono.Slice(clause.StartSample, clause.LengthSamples);
            string lang = PickLanguage(slice, prevLang, opt);
            prevLang = lang;

            float[] padded = PadWithSilence(slice, opt.PadMs);
            string text = (lang == "hi" ? _hiPackFactory() : _enPackFactory())
                .Transcribe(padded, lang, opt.BeamSize, contextBlock, opt.ContextBiasScore)
                .Trim();

            if (text.Length == 0) continue;
            usedLangs.Add(lang);
            parts.Add(text);
        }

        string combined = StitchClauses(parts);
        string summary = usedLangs.Count switch {
            0 => "nospeech",
            1 => usedLangs.Contains("hi") ? "hi" : "en",
            _ => "hinglish"
        };

        return FinalizeOutput(combined, summary, clauses.Count, audioSec, trailingSilenceSec, opt, sw);
    }

    private string PickLanguage(ReadOnlySpan<float> slice, string? prevLang, LanguageRouterOptions opt) {
        if (_lid is null) return "en";
        var lid = _lid.Detect(slice, "en,hi");
        if (!lid.HasSpeech) return prevLang ?? "en";

        string candidate = string.Equals(lid.Language, "hi", StringComparison.OrdinalIgnoreCase) ? "hi" : "en";
        float pHi = candidate == "hi" ? lid.Probability : (1.0f - lid.Probability);

        if (prevLang is null) {
            return pHi >= opt.LidHiThreshold ? "hi" : "en";
        }

        // Hysteresis prevents flip-flopping on short neutral clauses.
        if (prevLang == "en") {
            return pHi >= (opt.LidHiThreshold + opt.LidSwitchHysteresis) ? "hi" : "en";
        } else {
            return pHi <= (opt.LidHiThreshold - opt.LidSwitchHysteresis) ? "en" : "hi";
        }
    }

    private TranscriptionOutcome FinalizeOutput(
        string raw,
        string langSummary,
        int clauses,
        double audioSec,
        double trailingSilenceSec,
        LanguageRouterOptions opt,
        Stopwatch sw) {
        var check = HallucinationFilter.Clean(raw, audioSec, trailingSilenceSec, opt.SilenceHallucinationFilter);
        string text = check.CleanedText;

        // Apply glossary alias rescue BEFORE optional transliteration so Devanagari aliases map cleanly to English!
        text = _glossary.ApplyPostCorrections(text);

        if (string.Equals(opt.HindiScript, "latin", StringComparison.OrdinalIgnoreCase) &&
            HiScriptTransliterator.ContainsDevanagari(text)) {
            text = HiScriptTransliterator.ToLatin(text);
        }

        sw.Stop();
        return new TranscriptionOutcome {
            Text = text.Trim(),
            LanguageSummary = langSummary,
            ClauseCount = clauses,
            InferenceMs = sw.ElapsedMilliseconds,
            AudioSec = audioSec,
            FilteredHallucination = check.Filtered
        };
    }

    public static float[] PadWithSilence(ReadOnlySpan<float> pcm, int padMs, int sampleRate = 16000) {
        int padSamples = Math.Max(0, sampleRate * padMs / 1000);
        float[] result = new float[padSamples + pcm.Length + padSamples];
        pcm.CopyTo(result.AsSpan(padSamples));
        return result;
    }

    public static string StitchClauses(IReadOnlyList<string> clauses) {
        if (clauses.Count == 0) return "";
        var sb = new StringBuilder();
        foreach (string raw in clauses) {
            string c = raw.Trim();
            if (c.Length == 0) continue;
            if (sb.Length > 0) sb.Append(' ');
            sb.Append(c);
        }
        return sb.ToString();
    }
}
