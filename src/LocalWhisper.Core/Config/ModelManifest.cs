using System;
using System.Collections.Generic;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace LocalWhisper.Core.Config;

public sealed class ManifestEntry {
    public string Path { get; set; } = "";
    public string Sha256 { get; set; } = "";
    public long SizeBytes { get; set; }
    public bool Required { get; set; } = true;
    public string Role { get; set; } = "";
}

public sealed class ManifestVerificationResult {
    public bool AllValid { get; set; }
    public List<string> MissingFiles { get; } = new();
    public List<string> MismatchedFiles { get; } = new();
    public int CheckedCount { get; set; }
    public string Summary {
        get {
            if (AllValid) return $"Verified {CheckedCount} bundle file(s).";
            var parts = new List<string>();
            if (MissingFiles.Count > 0) parts.Add($"missing: {string.Join(", ", MissingFiles)}");
            if (MismatchedFiles.Count > 0) parts.Add($"checksum mismatch: {string.Join(", ", MismatchedFiles)}");
            return string.Join(" | ", parts);
        }
    }
}

public sealed class ModelManifest {
    public int SchemaVersion { get; set; } = 1;
    public string UpstreamRepo { get; set; } = "https://github.com/dkaraush/tinyasr";
    public string UpstreamCommit { get; set; } = "";
    public List<ManifestEntry> Files { get; set; } = new();

    public static ModelManifest? Load(string manifestPath) {
        if (!File.Exists(manifestPath)) return null;
        string json = File.ReadAllText(manifestPath, Encoding.UTF8);
        return JsonSerializer.Deserialize<ModelManifest>(json, new JsonSerializerOptions {
            PropertyNameCaseInsensitive = true
        });
    }

    public void Save(string manifestPath) {
        string json = JsonSerializer.Serialize(this, new JsonSerializerOptions {
            WriteIndented = true,
            PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower
        }).Replace("\r\n", "\n") + "\n";
        Directory.CreateDirectory(System.IO.Path.GetDirectoryName(manifestPath) ?? ".");
        File.WriteAllText(manifestPath, json, new UTF8Encoding(false));
    }

    public ManifestVerificationResult Verify(string appDir, string? cachePath = null, bool skipCache = false) {
        var result = new ManifestVerificationResult { AllValid = true };
        var cache = (!skipCache && !string.IsNullOrWhiteSpace(cachePath)) ? LoadCache(cachePath) : new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        bool cacheDirty = false;

        foreach (var entry in Files) {
            if (string.IsNullOrWhiteSpace(entry.Path)) continue;
            string fullPath = System.IO.Path.Combine(appDir, entry.Path.Replace('/', System.IO.Path.DirectorySeparatorChar));
            if (!File.Exists(fullPath)) {
                if (entry.Required) {
                    result.MissingFiles.Add(entry.Path);
                    result.AllValid = false;
                }
                continue;
            }

            result.CheckedCount++;
            if (string.IsNullOrWhiteSpace(entry.Sha256)) continue;

            var fi = new FileInfo(fullPath);
            string cacheKey = $"{entry.Path}|{fi.Length}|{fi.LastWriteTimeUtc.Ticks}";
            string expected = entry.Sha256.Trim().ToLowerInvariant();
            string actual;

            if (!skipCache && cache.TryGetValue(cacheKey, out var cachedHash) && string.Equals(cachedHash, expected, StringComparison.Ordinal)) {
                actual = cachedHash;
            } else {
                actual = ComputeSha256Hex(fullPath);
                cache[cacheKey] = actual;
                cacheDirty = true;
            }

            if (entry.SizeBytes > 0 && fi.Length != entry.SizeBytes) {
                result.MismatchedFiles.Add(entry.Path);
                result.AllValid = false;
            } else if (!string.Equals(actual, expected, StringComparison.OrdinalIgnoreCase)) {
                result.MismatchedFiles.Add(entry.Path);
                result.AllValid = false;
            }
        }

        if (cacheDirty && !string.IsNullOrWhiteSpace(cachePath)) {
            SaveCache(cachePath, cache);
        }

        return result;
    }

    public static string ComputeSha256Hex(string filePath) {
        using var fs = File.OpenRead(filePath);
        byte[] hash = SHA256.HashData(fs);
        return Convert.ToHexString(hash).ToLowerInvariant();
    }

    private static Dictionary<string, string> LoadCache(string path) {
        try {
            if (!File.Exists(path)) return new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            return JsonSerializer.Deserialize<Dictionary<string, string>>(File.ReadAllText(path, Encoding.UTF8))
                   ?? new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        } catch {
            return new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        }
    }

    private static void SaveCache(string path, Dictionary<string, string> cache) {
        try {
            File.WriteAllText(path, JsonSerializer.Serialize(cache), new UTF8Encoding(false));
        } catch { }
    }
}
