using System.Drawing;
using System.Windows.Forms;
using LocalWhisper.Core.Coexistence;

namespace LocalWhisper.App.UI;

public sealed class ConflictDialog : Form {
    public ConflictChoice Choice { get; private set; } = ConflictChoice.RunStandbyPaused;

    public ConflictDialog(string contextMessage, string hotkeysText) {
        Text = "LocalWhisper — Dictation Daemon Conflict";
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        TopMost = true;
        ShowInTaskbar = true;
        ClientSize = new Size(500, 260);
        BackColor = Color.FromArgb(24, 26, 32);
        ForeColor = Color.FromArgb(241, 245, 249);
        Font = new Font("Segoe UI", 9.2f);

        var title = new Label {
            Text = "Both Dictation Daemons Are Running",
            Left = 20, Top = 16, Width = 460, Height = 26,
            ForeColor = Color.FromArgb(251, 191, 36),
            Font = new Font("Segoe UI Semibold", 11.5f)
        };

        var body = new Label {
            Text = $"{contextMessage}\r\n\r\nBoth GroqWhisper (Cloud) and LocalWhisper (Offline Tier 0) use {hotkeysText}. Choose which daemon should own your hotkeys:",
            Left = 20, Top = 48, Width = 460, Height = 68,
            ForeColor = Color.FromArgb(226, 232, 240)
        };

        var btnTakeOver = MakeButton("Use LocalWhisper (Stop GroqWhisper)", 20, 126, 460, 34, Color.FromArgb(16, 185, 129), Color.FromArgb(15, 23, 42));
        btnTakeOver.Font = new Font("Segoe UI Semibold", 9.3f);
        btnTakeOver.Click += (s, e) => { Choice = ConflictChoice.TakeOverStopOther; DialogResult = DialogResult.OK; Close(); };

        var btnStandby = MakeButton("Run LocalWhisper in Standby (Hotkeys Paused)", 20, 168, 460, 32, Color.FromArgb(51, 65, 85), Color.White);
        btnStandby.Click += (s, e) => { Choice = ConflictChoice.RunStandbyPaused; DialogResult = DialogResult.OK; Close(); };

        var btnKeepOther = MakeButton("Keep GroqWhisper Running (Exit LocalWhisper)", 20, 208, 460, 32, Color.FromArgb(30, 41, 59), Color.FromArgb(226, 232, 240));
        btnKeepOther.Click += (s, e) => { Choice = ConflictChoice.KeepOtherExitSelf; DialogResult = DialogResult.OK; Close(); };

        Controls.AddRange(new Control[] { title, body, btnTakeOver, btnStandby, btnKeepOther });
        AcceptButton = btnTakeOver;
        CancelButton = btnStandby;
    }

    private static Button MakeButton(string text, int x, int y, int w, int h, Color bg, Color fg) {
        var b = new Button {
            Text = text, Left = x, Top = y, Width = w, Height = h,
            FlatStyle = FlatStyle.Flat, BackColor = bg, ForeColor = fg
        };
        b.FlatAppearance.BorderSize = 0;
        return b;
    }
}
