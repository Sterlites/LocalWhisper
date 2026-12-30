using System;
using System.Globalization;
using System.Text;

namespace LocalWhisper.Core.Diagnostics;

public sealed class LocalErrorInfo {
    public DateTime Timestamp { get; set; } = DateTime.Now;
    public string Kind { get; set; } = "generic";
    public string HudText { get; set; } = "Error (click for details)";
    public string Title { get; set; } = "LocalWhisper Error";
    public string Summary { get; set; } = "";
    public string Suggestion { get; set; } = "";
    public string Details { get; set; } = "";

    public bool ShowConflictButtons => Kind == "daemon_conflict";
    public bool ShowBundleButtons => Kind is "dll_missing" or "model_missing" or "checksum_mismatch";
    public bool ShowMicButton => Kind == "mic_error";

    public string ToDiagnosticsText() {
        var sb = new StringBuilder();
        sb.AppendLine("LocalWhisper Error Diagnostics (100% Offline)");
        sb.AppendLine("Time: " + Timestamp.ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture));
        sb.AppendLine("Kind: " + Kind);
        sb.AppendLine("Title: " + Title);
        if (!string.IsNullOrEmpty(Summary)) sb.AppendLine("Summary: " + Summary);
        if (!string.IsNullOrEmpty(Suggestion)) sb.AppendLine("Action: " + Suggestion);
        if (!string.IsNullOrEmpty(Details)) sb.AppendLine("Details: " + Details);
        return sb.ToString().TrimEnd();
    }
}

public sealed class LocalTelemetrySnapshot {
    public string LanguageMode { get; init; } = "hinglish_auto";
    public string ActivePacks { get; init; } = "none";
    public int DailyClips { get; init; }
    public int DailyWords { get; init; }
    public double DailyAudioSec { get; init; }
    public long LastInferenceMs { get; init; }
    public double AvgInferenceMs { get; init; }
    public double AvgRtf { get; init; }
    public double ProcessRamMb { get; init; }
    public long BytesSentExternal { get; } = 0; // Architectural guarantee: zero HttpClient, zero network egress.
}

public sealed class LocalTelemetryEngine {
    private readonly object _sync = new();
    private DateOnly _day = DateOnly.FromDateTime(DateTime.Now);
    private int _clips;
    private int _words;
    private double _audioSec;
    private long _lastMs;
    private double _totalMs;
    private double _totalRtf;

    public void Record(long inferenceMs, double audioSec, string transcript) {
        lock (_sync) {
            var today = DateOnly.FromDateTime(DateTime.Now);
            if (today != _day) {
                _day = today;
                _clips = 0; _words = 0; _audioSec = 0; _totalMs = 0; _totalRtf = 0;
            }
            _clips++;
            _words += CountWords(transcript);
            _audioSec += Math.Max(0.1, audioSec);
            _lastMs = inferenceMs;
            _totalMs += inferenceMs;
            double rtf = audioSec > 0 ? (inferenceMs / 1000.0) / audioSec : 0.0;
            _totalRtf += rtf;
        }
    }

    public LocalTelemetrySnapshot GetSnapshot(string languageMode, string activePacks, double processRamMb) {
        lock (_sync) {
            return new LocalTelemetrySnapshot {
                LanguageMode = languageMode,
                ActivePacks = activePacks,
                DailyClips = _clips,
                DailyWords = _words,
                DailyAudioSec = _audioSec,
                LastInferenceMs = _lastMs,
                AvgInferenceMs = _clips > 0 ? _totalMs / _clips : 0.0,
                AvgRtf = _clips > 0 ? _totalRtf / _clips : 0.0,
                ProcessRamMb = processRamMb
            };
        }
    }

    public void Reset() {
        lock (_sync) {
            _clips = 0; _words = 0; _audioSec = 0; _lastMs = 0; _totalMs = 0; _totalRtf = 0;
        }
    }

    private static int CountWords(string? text) {
        if (string.IsNullOrWhiteSpace(text)) return 0;
        return text.Split(new[] { ' ', '\t', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries).Length;
    }
}

public sealed class PrivacyLogManager {
    private static readonly string[] TransientFiles = { "perf.log", "debug.log", "last_capture.wav", "prompt_mode.log" };
    private const int MaxPerfLines = 25;

    private readonly string _appDir;
    private readonly object _lock = new();

    public PrivacyLogManager(string appDir) {
        _appDir = appDir;
    }

    public void LogDaemon(string eventLine) {
        try {
            lock (_lock) {
                Directory.CreateDirectory(_appDir);
                string line = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture) + " | " + eventLine + Environment.NewLine;
                File.AppendAllText(Path.Combine(_appDir, "daemon.log"), line, new UTF8Encoding(false));
            }
        } catch { }
    }

    public void LogPerf(string line) {
        try {
            lock (_lock) {
                Directory.CreateDirectory(_appDir);
                string path = Path.Combine(_appDir, "perf.log");
                File.AppendAllText(path, DateTime.Now.ToString("HH:mm:ss", CultureInfo.InvariantCulture) + " | " + line + Environment.NewLine, new UTF8Encoding(false));
                string[] lines = File.ReadAllLines(path, Encoding.UTF8);
                if (lines.Length > MaxPerfLines) {
                    string[] trimmed = new string[MaxPerfLines];
                    Array.Copy(lines, lines.Length - MaxPerfLines, trimmed, 0, MaxPerfLines);
                    File.WriteAllLines(path, trimmed, new UTF8Encoding(false));
                }
            }
        } catch { }
    }

    public void PurgeTransientLogs() {
        lock (_lock) {
            foreach (string file in TransientFiles) {
                try {
                    string full = Path.Combine(_appDir, file);
                    if (File.Exists(full)) File.Delete(full);
                } catch { }
            }
        }
    }
}
