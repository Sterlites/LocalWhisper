using System;
using System.Collections.Generic;
using System.Text.RegularExpressions;

namespace LocalWhisper.Core.Asr;

public sealed record HallucinationCheckResult(string CleanedText, bool Filtered);

public static class HallucinationFilter {
    private static readonly HashSet<string> IsolatedSilenceArtifacts = new(StringComparer.OrdinalIgnoreCase) {
        "hvala", "terima kasih", "thank you", "thanks", "thanks for watching",
        "धन्यवाद", "शुक्रिया", "subtitles by", "amara.org"
    };

    private static readonly Regex TrailingPunct = new(@"[\s\.,!।॥\?""']+$", RegexOptions.Compiled);
    private static readonly Regex LeadingPunct = new(@"^[\s\.,!।॥\?""']+", RegexOptions.Compiled);

    public static bool HasMeaningfulSpeechEnergy(ReadOnlySpan<float> pcm16k, float minRms = 0.0045f, float minActiveFrameRatio = 0.03f) {
        if (pcm16k.Length < 320) return false;
        const int frameLen = 320; // 20ms at 16kHz
        int totalFrames = pcm16k.Length / frameLen;
        if (totalFrames == 0) return false;

        int active = 0;
        for (int f = 0; f < totalFrames; f++) {
            double sum = 0.0;
            int start = f * frameLen;
            for (int i = 0; i < frameLen; i++) {
                float s = pcm16k[start + i];
                sum += s * s;
            }
            float rms = (float)Math.Sqrt(sum / frameLen);
            if (rms >= minRms) active++;
        }

        return (active / (float)totalFrames) >= minActiveFrameRatio;
    }

    public static double MeasureTrailingSilenceSec(ReadOnlySpan<float> pcm16k, int sampleRate = 16000, float silenceRms = 0.004f) {
        const int frameLen = 320;
        int frames = pcm16k.Length / frameLen;
        int silentFrames = 0;
        for (int f = frames - 1; f >= 0; f--) {
            double sum = 0.0;
            int start = f * frameLen;
            for (int i = 0; i < frameLen; i++) {
                float s = pcm16k[start + i];
                sum += s * s;
            }
            if (Math.Sqrt(sum / frameLen) <= silenceRms) silentFrames++;
            else break;
        }
        return (silentFrames * frameLen) / (double)sampleRate;
    }

    public static HallucinationCheckResult Clean(string? rawText, double audioSec, double trailingSilenceSec, bool enabled) {
        string text = (rawText ?? "").Trim();
        if (!enabled || text.Length == 0) return new HallucinationCheckResult(text, false);

        string normalized = NormalizeBare(text);
        if (IsolatedSilenceArtifacts.Contains(normalized) && (audioSec < 1.8 || trailingSilenceSec >= 1.2)) {
            return new HallucinationCheckResult("", true);
        }

        // Remove known trailing hallucinated thank-you sentence when preceded by >= 1.5s trailing silence.
        if (trailingSilenceSec >= 1.5) {
            foreach (var artifact in IsolatedSilenceArtifacts) {
                var m = Regex.Match(text, $@"(?:^|[\.\?!।]\s+)({Regex.Escape(artifact)}[\.\?!।]?)\s*$", RegexOptions.IgnoreCase);
                if (m.Success && m.Index > 0) {
                    string stripped = text.Substring(0, m.Index + (text[m.Index] is '.' or '?' or '!' or '।' ? 1 : 0)).Trim();
                    if (stripped.Length > 0) return new HallucinationCheckResult(stripped, true);
                }
            }
        }

        return new HallucinationCheckResult(text, false);
    }

    private static string NormalizeBare(string s) {
        s = LeadingPunct.Replace(s, "");
        s = TrailingPunct.Replace(s, "");
        return s.Trim();
    }
}
