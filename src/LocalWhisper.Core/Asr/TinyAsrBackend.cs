using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Text;
using System.Text.Json;

namespace LocalWhisper.Core.Asr;

public static class ModelFileLoader {
    /// <summary>
    /// Reads a model file into memory, automatically decompressing `.gz` files.
    /// TinyASR C API expects uncompressed .tzf / .onnx / .tpar / tinylid.bin bytes.
    /// </summary>
    public static byte[] ReadPossiblyGzipped(string path) {
        if (!File.Exists(path)) throw new FileNotFoundException($"Model file not found: {path}", path);
        using var fs = File.OpenRead(path);
        if (path.EndsWith(".gz", StringComparison.OrdinalIgnoreCase)) {
            using var gz = new GZipStream(fs, CompressionMode.Decompress);
            using var ms = new MemoryStream();
            gz.CopyTo(ms);
            return ms.ToArray();
        }
        using var raw = new MemoryStream((int)fs.Length);
        fs.CopyTo(raw);
        return raw.ToArray();
    }
}

public sealed class TinyAsrPack : IAsrPackBackend {
    private IntPtr _handle;
    private readonly object _lock = new();
    private bool _disposed;

    public string PackId { get; }
    public IReadOnlyList<string> SupportedLanguages { get; }

    public TinyAsrPack(string packId, string modelPath, byte[] vadBytes, byte[]? tinyparBytes, int threads) {
        PackId = packId;
        byte[] modelBytes = ModelFileLoader.ReadPossiblyGzipped(modelPath);
        byte[] err = new byte[512];

        uint ver = TinyAsrNative.tinyasr_version();
        if (ver != TinyAsrNative.ExpectedApiVersion) {
            throw new InvalidOperationException($"Unsupported tinyasr.dll API version {ver} (expected {TinyAsrNative.ExpectedApiVersion}).");
        }

        _handle = TinyAsrNative.tinyasr_load(modelBytes, (nuint)modelBytes.Length, vadBytes, (nuint)vadBytes.Length, err, (nuint)err.Length);
        if (_handle == IntPtr.Zero) {
            throw new InvalidOperationException($"Failed to load TinyASR pack '{packId}': {TinyAsrNative.ErrBufferToString(err)}");
        }

        if (tinyparBytes is { Length: > 0 }) {
            TinyAsrNative.tinyasr_set_para(_handle, tinyparBytes, (nuint)tinyparBytes.Length, err, (nuint)err.Length);
        }

        if (threads > 1) {
            TinyAsrNative.tinyasr_set_threads(_handle, (uint)threads);
        }

        var langs = new List<string>();
        uint count = TinyAsrNative.tinyasr_lang_count(_handle);
        for (uint i = 0; i < count; i++) {
            string l = TinyAsrNative.PtrToUtf8(TinyAsrNative.tinyasr_lang(_handle, i));
            if (l.Length > 0) langs.Add(l);
        }
        SupportedLanguages = langs;
    }

    public string Transcribe(ReadOnlySpan<float> pcm16kMono, string language, int beamSize, string contextPhrases, float contextScore) {
        if (pcm16kMono.IsEmpty) return "";
        lock (_lock) {
            ObjectDisposedException.ThrowIf(_disposed, this);
            byte[] err = new byte[512];
            uint beam = (uint)Math.Clamp(beamSize, 1, 8);
            IntPtr f = TinyAsrNative.tinyasr_file_new(_handle, language, beam, err, (nuint)err.Length);
            if (f == IntPtr.Zero) {
                throw new InvalidOperationException($"tinyasr_file_new('{language}') failed: {TinyAsrNative.ErrBufferToString(err)}");
            }

            try {
                if (!string.IsNullOrWhiteSpace(contextPhrases)) {
                    float score = contextScore > 0f ? contextScore : 1.5f;
                    TinyAsrNative.tinyasr_file_set_context(f, contextPhrases, null, null, score);
                }

                float[] audio = pcm16kMono.ToArray();
                var sb = new StringBuilder();
                TinyAsrNative.tinyasr_file_push(f, audio, (nuint)audio.Length);
                DrainPieces(f, sb);

                TinyAsrNative.tinyasr_file_finish(f);
                DrainPieces(f, sb);

                return sb.ToString().Trim();
            } finally {
                TinyAsrNative.tinyasr_file_free(f);
            }
        }
    }

    public TinyAsrStreamingSession CreateStreamingSession(string language, int beamSize, bool lowCpu, string contextPhrases, float contextScore) {
        lock (_lock) {
            ObjectDisposedException.ThrowIf(_disposed, this);
            return new TinyAsrStreamingSession(_handle, language, beamSize, lowCpu, contextPhrases, contextScore);
        }
    }

    private static void DrainPieces(IntPtr fileHandle, StringBuilder sb) {
        while (true) {
            IntPtr jsonPtr = TinyAsrNative.tinyasr_file_next(fileHandle);
            if (jsonPtr == IntPtr.Zero) break;
            string json = TinyAsrNative.PtrToUtf8(jsonPtr);
            if (string.IsNullOrWhiteSpace(json)) continue;

            using var doc = JsonDocument.Parse(json);
            if (doc.RootElement.ValueKind != JsonValueKind.Array) continue;
            foreach (var item in doc.RootElement.EnumerateArray()) {
                if (item.TryGetProperty("text", out var textEl) && textEl.ValueKind == JsonValueKind.String) {
                    string piece = textEl.GetString() ?? "";
                    if (piece.Length == 0) continue;
                    if (piece == "\n" || piece == "\n\n") {
                        sb.Append(piece);
                    } else {
                        if (sb.Length > 0 && sb[^1] != '\n' && sb[^1] != ' ' && !piece.StartsWith(' ')) {
                            sb.Append(' ');
                        }
                        sb.Append(piece);
                    }
                }
            }
        }
    }

    public void Dispose() {
        lock (_lock) {
            if (_disposed) return;
            _disposed = true;
            if (_handle != IntPtr.Zero) {
                TinyAsrNative.tinyasr_free(_handle);
                _handle = IntPtr.Zero;
            }
        }
    }
}

public sealed class TinyLidDetector : ILanguageDetectorBackend {
    private IntPtr _handle;
    private readonly object _lock = new();
    private bool _disposed;

    public TinyLidDetector(string modelPath, byte[]? vadBytes, int threads = 2) {
        byte[] bytes = ModelFileLoader.ReadPossiblyGzipped(modelPath);
        _handle = TinyAsrNative.tinylid_load(bytes, (nuint)bytes.Length);
        if (_handle == IntPtr.Zero) {
            throw new InvalidOperationException($"Failed to load tinylid model from {modelPath}.");
        }
        if (vadBytes is { Length: > 0 }) {
            TinyAsrNative.tinylid_set_vad(_handle, vadBytes, (nuint)vadBytes.Length);
        }
        if (threads > 1) {
            TinyAsrNative.tinylid_set_threads(_handle, (uint)threads);
        }
    }

    public LidResult Detect(ReadOnlySpan<float> pcm16kMono, string candidatesCsv) {
        if (pcm16kMono.IsEmpty) return new LidResult("", 0f, false);
        lock (_lock) {
            ObjectDisposedException.ThrowIf(_disposed, this);
            float[] audio = pcm16kMono.ToArray();
            byte[] langOut = new byte[64];
            int rc = TinyAsrNative.tinylid_detect(_handle, audio, (nuint)audio.Length, candidatesCsv, langOut, (nuint)langOut.Length, out float prob);
            if (rc != 1) return new LidResult("", 0f, false);
            string lang = TinyAsrNative.ErrBufferToString(langOut);
            return new LidResult(lang, prob, lang.Length > 0);
        }
    }

    public void Dispose() {
        lock (_lock) {
            if (_disposed) return;
            _disposed = true;
            if (_handle != IntPtr.Zero) {
                TinyAsrNative.tinylid_free(_handle);
                _handle = IntPtr.Zero;
            }
        }
    }
}
