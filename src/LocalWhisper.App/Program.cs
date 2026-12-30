using System;
using System.IO;
using System.Threading;
using System.Windows.Forms;
using LocalWhisper.App.Coexistence;
using LocalWhisper.App.UI;
using LocalWhisper.Core.Coexistence;
using LocalWhisper.Core.Config;

namespace LocalWhisper.App;

internal static class Program {
    public const string SingleInstanceMutexName = @"Local\LocalWhisperWinD_SingleInstance";

    [STAThread]
    private static void Main() {
        using var mutex = new Mutex(true, SingleInstanceMutexName, out bool createdNew);
        if (!createdNew) return;

        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);

        string appDir = AppContext.BaseDirectory;
        var cfg = AppConfig.LoadEffective(appDir);
        bool startStandby = false;

        if (cfg.Coexistence.DetectGroqWhisper) {
            bool otherRunning = DaemonConflictMonitor.IsGroqWhisperMutexPresent();
            var action = ConflictStateMachine.Evaluate(new ConflictEvaluationInput(
                OtherDaemonRunning: otherRunning,
                WasOtherDaemonRunning: false,
                IsStartup: true,
                SelfPaused: false,
                DetectEnabled: cfg.Coexistence.DetectGroqWhisper,
                AutoPauseOnConflict: cfg.Coexistence.AutoPauseOnConflict,
                AutoResumeWhenOtherExits: cfg.Coexistence.AutoResumeWhenOtherExits,
                OnStartupConflictPolicy: cfg.Coexistence.OnStartupConflict));

            if (action == ConflictAction.ExitImmediately) return;
            if (action == ConflictAction.StartInStandby) startStandby = true;
            if (action == ConflictAction.TakeOverImmediately) DaemonConflictMonitor.StopGroqWhisperAndWait();
            if (action == ConflictAction.ShowStartupDialog) {
                using var dlg = new ConflictDialog(
                    "GroqWhisper is currently running on this PC.",
                    $"{cfg.HotkeyNormal} / {cfg.HotkeyPrompt}");
                if (dlg.ShowDialog() == DialogResult.OK) {
                    switch (dlg.Choice) {
                        case ConflictChoice.TakeOverStopOther:
                            DaemonConflictMonitor.StopGroqWhisperAndWait();
                            break;
                        case ConflictChoice.KeepOtherExitSelf:
                            return;
                        case ConflictChoice.RunStandbyPaused:
                            startStandby = true;
                            break;
                    }
                } else {
                    startStandby = true;
                }
            }
        }

        Application.Run(new TrayDaemon(appDir, startStandby));
    }
}
