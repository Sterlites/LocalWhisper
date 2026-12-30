using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading;
using LocalWhisper.Core.Coexistence;

namespace LocalWhisper.App.Coexistence;

public sealed class OtherDaemonSnapshot {
    public bool IsRunning { get; init; }
    public List<int> ProcessIds { get; } = new();
    public string DisplayName { get; init; } = "GroqWhisper (Cloud)";
}

/// <summary>
/// Detects a running GroqWhisper daemon strictly read-only (zero dependency or IPC coupling)
/// via its named mutex and optional PowerShell command-line scan for clean user-approved stop.
/// </summary>
public static class DaemonConflictMonitor {
    public const string GroqWhisperMutexName = @"Local\GroqWhisperWinD_SingleInstance";

    public static bool IsGroqWhisperMutexPresent() {
        try {
            if (Mutex.TryOpenExisting(GroqWhisperMutexName, out var existing)) {
                existing.Dispose();
                return true;
            }
        } catch (UnauthorizedAccessException) {
            // Exists in the session with stricter ACL.
            return true;
        } catch {
            // Absent or unsupported environment.
        }
        return false;
    }

    public static OtherDaemonSnapshot Probe() {
        bool mutexPresent = IsGroqWhisperMutexPresent();
        var snap = new OtherDaemonSnapshot { IsRunning = mutexPresent };
        if (!mutexPresent) return snap;

        foreach (int pid in FindGroqWhisperProcessIds()) {
            snap.ProcessIds.Add(pid);
        }
        return snap;
    }

    public static List<int> FindGroqWhisperProcessIds() {
        var pids = new List<int>();
        try {
            var psi = new ProcessStartInfo {
                FileName = "powershell.exe",
                Arguments = "-NoProfile -NonInteractive -Command \"Get-CimInstance Win32_Process -Filter \\\"Name='pwsh.exe' OR Name='powershell.exe'\\\" | Where-Object { $_.CommandLine -like '*GroqWhisper.ps1*' } | Select-Object -ExpandProperty ProcessId\"",
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true
            };
            using var proc = Process.Start(psi);
            if (proc is null) return pids;
            string output = proc.StandardOutput.ReadToEnd();
            proc.WaitForExit(3500);
            foreach (string line in output.Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries)) {
                if (int.TryParse(line.Trim(), out int pid) && pid > 0 && pid != Environment.ProcessId) {
                    pids.Add(pid);
                }
            }
        } catch { }
        return pids;
    }

    public static bool StopGroqWhisperAndWait(Action<string>? log = null, int waitMs = 4000) {
        var pids = FindGroqWhisperProcessIds();
        foreach (int pid in pids) {
            try {
                using var p = Process.GetProcessById(pid);
                log?.Invoke($"COEXISTENCE_STOP_REQUESTED target=GroqWhisper pid={pid}");
                p.CloseMainWindow();
                if (!p.WaitForExit(1500)) {
                    p.Kill(entireProcessTree: true);
                    p.WaitForExit(1500);
                }
            } catch (Exception ex) {
                log?.Invoke($"COEXISTENCE_STOP_ERR pid={pid} err={ex.Message}");
            }
        }

        var sw = Stopwatch.StartNew();
        while (sw.ElapsedMilliseconds < waitMs) {
            if (!IsGroqWhisperMutexPresent()) {
                log?.Invoke("COEXISTENCE_OTHER_RELEASED");
                return true;
            }
            Thread.Sleep(150);
        }
        return !IsGroqWhisperMutexPresent();
    }
}
