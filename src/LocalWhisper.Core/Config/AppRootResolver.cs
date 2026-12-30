using System;
using System.IO;

namespace LocalWhisper.Core.Config;

public static class AppRootResolver {
    /// <summary>
    /// Resolves the effective LocalWhisper application root containing `models/manifest.json`
    /// and the primary model pack. Works identically for:
    /// - Published portable folder (models/ beside exe)
    /// - Repo build run directly from bin/Release/net8.0-windows/win-x64/
    /// - Running via signed `dotnet LocalWhisper.dll` from any working directory
    /// </summary>
    public static string Resolve(string? baseDir = null, string? currentDir = null) {
        string startBase = string.IsNullOrWhiteSpace(baseDir) ? AppContext.BaseDirectory : baseDir;
        string? found = WalkUpForBundle(startBase);
        if (found is not null) return found;

        if (!string.IsNullOrWhiteSpace(currentDir)) {
            found = WalkUpForBundle(currentDir);
            if (found is not null) return found;
        }

        return Path.GetFullPath(startBase);
    }

    private static string? WalkUpForBundle(string startDir) {
        try {
            var dir = new DirectoryInfo(Path.GetFullPath(startDir));
            for (int depth = 0; depth < 8 && dir is not null; depth++) {
                string manifest = Path.Combine(dir.FullName, "models", "manifest.json");
                string enPack = Path.Combine(dir.FullName, "models", "en-ru-uk.tzf.gz");
                if (File.Exists(manifest) && File.Exists(enPack)) {
                    return dir.FullName;
                }
                dir = dir.Parent;
            }
        } catch { }
        return null;
    }
}
