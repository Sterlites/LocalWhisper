using System;
using System.Collections.Generic;
using System.Text;
using System.Text.Json;

namespace LocalWhisper.Core.Asr;

public sealed class StreamingUpdate {
    public string NewlyCommittedText { get; init; } = "";
    public bool NewlyCommittedStartsJoined { get; init; }
    public string FullCommittedText { get; init; } = "";
    public string PartialText { get; init; } = "";
    public bool HasReplace { get; init; }
    public bool EndOfUtterance { get; init; }
    public float EouProbability { get; init; }
    public bool IsEmpty => NewlyCommittedText.Length == 0 && PartialText.Length == 0 && !HasReplace && !EndOfUtterance;
}

/// <summary>
/// Pure, testable parser and accumulator for TinyASR C API v10 live session JSON events:
/// `commit`, `partial`, `replace`, and `eou`.
/// </summary>
public sealed class StreamingEventAccumulator {
    private readonly StringBuilder _committed = new();
    private string _partial = "";

    public string CommittedText => _committed.ToString();
    public string PartialText => _partial;

    public string DisplayText {
        get {
            if (_committed.Length == 0) return _partial;
            if (_partial.Length == 0) return _committed.ToString();
            bool needsSpace = !char.IsWhiteSpace(_committed[^1]) && !_partial.StartsWith('\n') && !_partial.StartsWith(' ');
            return needsSpace ? $"{_committed} {_partial}" : $"{_committed}{_partial}";
        }
    }

    public void Reset() {
        _committed.Clear();
        _partial = "";
    }

    public StreamingUpdate ApplyEventsJson(string? json) {
        if (string.IsNullOrWhiteSpace(json)) {
            return new StreamingUpdate {
                FullCommittedText = _committed.ToString(),
                PartialText = _partial
            };
        }

        var newlyCommitted = new StringBuilder();
        bool newlyStartsJoined = false;
        bool hasReplace = false;
        bool hasEou = false;
        float eouP = 0f;

        using var doc = JsonDocument.Parse(json);
        if (doc.RootElement.ValueKind != JsonValueKind.Array) {
            return new StreamingUpdate {
                FullCommittedText = _committed.ToString(),
                PartialText = _partial
            };
        }

        foreach (var ev in doc.RootElement.EnumerateArray()) {
            if (!ev.TryGetProperty("type", out var typeEl) || typeEl.ValueKind != JsonValueKind.String) continue;
            string type = typeEl.GetString() ?? "";

            switch (type) {
                case "commit":
                    if (ev.TryGetProperty("words", out var cw) && cw.ValueKind == JsonValueKind.Array) {
                        bool wasEmpty = _committed.Length == 0;
                        string chunk = AppendWords(_committed, cw, out bool firstWordJoined);
                        if (chunk.Length > 0) {
                            if (newlyCommitted.Length == 0) {
                                newlyStartsJoined = !wasEmpty && firstWordJoined;
                            } else if (!firstWordJoined && !char.IsWhiteSpace(newlyCommitted[^1]) && !chunk.StartsWith('\n') && !chunk.StartsWith(' ')) {
                                newlyCommitted.Append(' ');
                            }
                            newlyCommitted.Append(chunk);
                        }
                    }
                    break;

                case "replace":
                    if (ev.TryGetProperty("words", out var rw) && rw.ValueKind == JsonValueKind.Array) {
                        _committed.Clear();
                        AppendWords(_committed, rw, out _);
                        _partial = "";
                        hasReplace = true;
                    }
                    break;

                case "partial": {
                    var pb = new StringBuilder();
                    if (ev.TryGetProperty("open", out var ow) && ow.ValueKind == JsonValueKind.Array) {
                        AppendWords(pb, ow, out _);
                    }
                    if (ev.TryGetProperty("tail", out var tw) && tw.ValueKind == JsonValueKind.Array) {
                        AppendWords(pb, tw, out _);
                    }
                    _partial = pb.ToString().Trim();
                    break;
                }

                case "eou":
                    hasEou = true;
                    if (ev.TryGetProperty("p", out var pEl) && pEl.ValueKind == JsonValueKind.Number && pEl.TryGetDouble(out double pd)) {
                        eouP = (float)pd;
                    }
                    break;
            }
        }

        return new StreamingUpdate {
            NewlyCommittedText = newlyCommitted.ToString().Trim(' '),
            NewlyCommittedStartsJoined = newlyStartsJoined,
            FullCommittedText = _committed.ToString().Trim(' '),
            PartialText = _partial,
            HasReplace = hasReplace,
            EndOfUtterance = hasEou && eouP > 0.5f,
            EouProbability = eouP
        };
    }

    private static string AppendWords(StringBuilder target, JsonElement wordsArray, out bool firstWordJoined) {
        firstWordJoined = false;
        bool sawFirstWord = false;
        var added = new StringBuilder();
        foreach (var w in wordsArray.EnumerateArray()) {
            string text = "";
            bool join = false;
            if (w.TryGetProperty("text", out var tEl) && tEl.ValueKind == JsonValueKind.String) {
                text = tEl.GetString() ?? "";
            }
            if (w.TryGetProperty("join", out var jEl) && (jEl.ValueKind == JsonValueKind.True || jEl.ValueKind == JsonValueKind.False)) {
                join = jEl.GetBoolean();
            }
            if (text.Length == 0) continue;

            if (!sawFirstWord) {
                sawFirstWord = true;
                firstWordJoined = join;
            }

            if (text is "\n" or "\n\n") {
                target.Append(text);
                added.Append(text);
                continue;
            }

            bool needSpace = !join && target.Length > 0 && !char.IsWhiteSpace(target[^1]) && !char.IsWhiteSpace(text[0]);
            if (needSpace) {
                target.Append(' ');
                if (added.Length > 0 && !char.IsWhiteSpace(added[^1])) added.Append(' ');
            }
            target.Append(text);
            added.Append(text);
        }
        return added.ToString();
    }
}

public interface IStreamingSession : IDisposable {
    string Language { get; }
    StreamingUpdate Push(ReadOnlySpan<float> pcm16kMono);
    StreamingUpdate Finish();
    string CommittedText { get; }
    string DisplayText { get; }
}

/// <summary>
/// Wraps a native `tinyasr_session*` handle for real-time streaming partials + full-context commits.
/// Caller must serialize Push/Finish/Dispose calls (TinyASR sessions are single-threaded per handle).
/// </summary>
public sealed class TinyAsrStreamingSession : IStreamingSession {
    private IntPtr _sessionHandle;
    private readonly StreamingEventAccumulator _accumulator = new();
    private bool _disposed;

    public string Language { get; }
    public string CommittedText => _accumulator.CommittedText;
    public string DisplayText => _accumulator.DisplayText;

    internal TinyAsrStreamingSession(IntPtr modelHandle, string language, int beamSize, bool lowCpu, string contextPhrases, float contextScore) {
        if (modelHandle == IntPtr.Zero) throw new ArgumentException("Model handle is null.", nameof(modelHandle));
        Language = language;

        byte[] err = new byte[512];
        uint beam = (uint)Math.Clamp(beamSize, 1, 8);
        _sessionHandle = TinyAsrNative.tinyasr_session_new(modelHandle, language, IntPtr.Zero, beam, lowCpu ? 1 : 0, err, (nuint)err.Length);
        if (_sessionHandle == IntPtr.Zero) {
            throw new InvalidOperationException($"tinyasr_session_new('{language}') failed: {TinyAsrNative.ErrBufferToString(err)}");
        }

        if (!string.IsNullOrWhiteSpace(contextPhrases)) {
            float score = contextScore > 0f ? contextScore : 1.5f;
            TinyAsrNative.tinyasr_session_set_context(_sessionHandle, contextPhrases, null, null, score);
        }
    }

    public StreamingUpdate Push(ReadOnlySpan<float> pcm16kMono) {
        ObjectDisposedException.ThrowIf(_disposed, this);
        if (pcm16kMono.IsEmpty || _sessionHandle == IntPtr.Zero) {
            return _accumulator.ApplyEventsJson(null);
        }
        float[] buf = pcm16kMono.ToArray();
        IntPtr ptr = TinyAsrNative.tinyasr_session_push(_sessionHandle, buf, (nuint)buf.Length);
        return _accumulator.ApplyEventsJson(TinyAsrNative.PtrToUtf8(ptr));
    }

    public StreamingUpdate Finish() {
        ObjectDisposedException.ThrowIf(_disposed, this);
        if (_sessionHandle == IntPtr.Zero) return _accumulator.ApplyEventsJson(null);
        IntPtr ptr = TinyAsrNative.tinyasr_session_finish(_sessionHandle);
        return _accumulator.ApplyEventsJson(TinyAsrNative.PtrToUtf8(ptr));
    }

    public void Dispose() {
        if (_disposed) return;
        _disposed = true;
        if (_sessionHandle != IntPtr.Zero) {
            TinyAsrNative.tinyasr_session_free(_sessionHandle);
            _sessionHandle = IntPtr.Zero;
        }
    }
}
