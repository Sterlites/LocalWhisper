namespace LocalWhisper.Core.Coexistence;

public enum ConflictChoice {
    TakeOverStopOther,
    KeepOtherExitSelf,
    RunStandbyPaused
}

public enum ConflictAction {
    None,
    ShowStartupDialog,
    AutoPauseAndNotify,
    TakeOverImmediately,
    StartInStandby,
    ExitImmediately,
    OfferResume
}

public sealed record ConflictEvaluationInput(
    bool OtherDaemonRunning,
    bool WasOtherDaemonRunning,
    bool IsStartup,
    bool SelfPaused,
    bool DetectEnabled,
    bool AutoPauseOnConflict,
    bool AutoResumeWhenOtherExits,
    string OnStartupConflictPolicy);

/// <summary>
/// Pure decision logic for dual-daemon coexistence between LocalWhisper and GroqWhisper.
/// </summary>
public static class ConflictStateMachine {
    public static ConflictAction Evaluate(ConflictEvaluationInput input) {
        if (!input.DetectEnabled) return ConflictAction.None;

        if (input.IsStartup) {
            if (!input.OtherDaemonRunning) return ConflictAction.None;
            return (input.OnStartupConflictPolicy ?? "ask").Trim().ToLowerInvariant() switch {
                "take_over" => ConflictAction.TakeOverImmediately,
                "standby" => ConflictAction.StartInStandby,
                "exit" => ConflictAction.ExitImmediately,
                _ => ConflictAction.ShowStartupDialog
            };
        }

        // Transition: other daemon just started while LocalWhisper is running.
        if (input.OtherDaemonRunning && !input.WasOtherDaemonRunning) {
            return input.AutoPauseOnConflict ? ConflictAction.AutoPauseAndNotify : ConflictAction.None;
        }

        // Transition: other daemon just exited while LocalWhisper was paused in standby.
        if (!input.OtherDaemonRunning && input.WasOtherDaemonRunning && input.SelfPaused) {
            return input.AutoResumeWhenOtherExits ? ConflictAction.OfferResume : ConflictAction.None;
        }

        return ConflictAction.None;
    }

    public static bool IsGroqWhisperCommandLine(string? commandLine) {
        if (string.IsNullOrWhiteSpace(commandLine)) return false;
        return commandLine.Contains("GroqWhisper.ps1", System.StringComparison.OrdinalIgnoreCase);
    }
}
