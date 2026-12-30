using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Windows.Forms;
using LocalWhisper.App.Delivery;
using LocalWhisper.Core.Config;
using LocalWhisper.Core.Diagnostics;

namespace LocalWhisper.App.UI;

public sealed class ErrorDetailsDialog : Form {
    public string DeferredAction { get; private set; } = "";

    public ErrorDetailsDialog(LocalErrorInfo info, string appDir) {
        Text = "LocalWhisper — Error Details";
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        TopMost = true;
        ClientSize = new Size(510, 330);
        BackColor = Color.FromArgb(24, 26, 32);
        ForeColor = Color.FromArgb(241, 245, 249);
        Font = new Font("Segoe UI", 9.2f);

        Controls.Add(new Label { Text = info.Title, Left = 18, Top = 14, Width = 474, Height = 26, ForeColor = Color.FromArgb(248, 113, 113), Font = new Font("Segoe UI Semibold", 11.2f) });
        Controls.Add(new Label { Text = info.Summary, Left = 18, Top = 44, Width = 474, Height = 46, ForeColor = Color.FromArgb(226, 232, 240) });
        Controls.Add(new Label { Text = "WHAT TO DO", Left = 18, Top = 96, Width = 474, Height = 18, ForeColor = Color.FromArgb(52, 211, 153), Font = new Font("Segoe UI Semibold", 8.5f) });
        Controls.Add(new Label { Text = info.Suggestion, Left = 18, Top = 114, Width = 474, Height = 44, ForeColor = Color.FromArgb(203, 213, 225) });

        var txt = new TextBox {
            Left = 18, Top = 164, Width = 474, Height = 104,
            Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Vertical,
            BackColor = Color.FromArgb(15, 17, 23), ForeColor = Color.FromArgb(148, 163, 184),
            BorderStyle = BorderStyle.FixedSingle, Font = new Font("Consolas", 8.3f),
            Text = info.ToDiagnosticsText()
        };
        Controls.Add(txt);

        int bx = 18;
        if (info.ShowConflictButtons) {
            var b = Btn("Choose Daemon...", bx, 282, 130, Color.FromArgb(217, 119, 6), Color.White);
            b.Click += (s, e) => { DeferredAction = "conflict"; Close(); };
            Controls.Add(b);
            bx += 138;
        }
        if (info.ShowBundleButtons) {
            var b = Btn("Open App Folder", bx, 282, 126, Color.FromArgb(16, 185, 129), Color.FromArgb(15, 23, 42));
            b.Click += (s, e) => { try { Process.Start(new ProcessStartInfo("explorer.exe", $"\"{appDir}\"") { UseShellExecute = true }); } catch { } };
            Controls.Add(b);
            bx += 134;
        }

        var btnCopy = Btn("Copy Diagnostics", bx, 282, 124, Color.FromArgb(30, 41, 59), Color.FromArgb(226, 232, 240));
        btnCopy.Click += (s, e) => { if (TextDeliveryService.TrySetLocalClipboardText(info.ToDiagnosticsText(), true)) btnCopy.Text = "Copied!"; };
        Controls.Add(btnCopy);

        var btnClose = Btn("Close", 412, 282, 80, Color.FromArgb(51, 65, 85), Color.White);
        btnClose.DialogResult = DialogResult.Cancel;
        Controls.Add(btnClose);
        CancelButton = btnClose;
    }

    private static Button Btn(string text, int x, int y, int w, Color bg, Color fg) {
        var b = new Button { Text = text, Left = x, Top = y, Width = w, Height = 30, FlatStyle = FlatStyle.Flat, BackColor = bg, ForeColor = fg };
        b.FlatAppearance.BorderSize = 0;
        return b;
    }
}

public sealed class SettingsDialog : Form {
    public bool SettingsSaved { get; private set; }

    public SettingsDialog(AppConfig cfg, string configLocalPath) {
        Text = "LocalWhisper — Offline Settings (Tier 0)";
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        TopMost = true;
        ClientSize = new Size(460, 445);
        BackColor = Color.FromArgb(24, 26, 32);
        ForeColor = Color.FromArgb(241, 245, 249);
        Font = new Font("Segoe UI", 9.2f);

        Controls.Add(new Label { Text = "LANGUAGE & HINGLISH", Left = 18, Top = 14, Width = 424, Height = 18, ForeColor = Color.FromArgb(52, 211, 153), Font = new Font("Segoe UI Semibold", 8.5f) });
        Controls.Add(new Label { Text = "Language mode:", Left = 18, Top = 38, Width = 140, Height = 20 });
        var cboLang = new ComboBox { Left = 165, Top = 35, Width = 277, DropDownStyle = ComboBoxStyle.DropDownList, BackColor = Color.FromArgb(15, 17, 23), ForeColor = Color.White };
        cboLang.Items.AddRange(new object[] { "hinglish_auto", "en", "hi", "auto_utterance" });
        cboLang.SelectedItem = cfg.LanguageMode;

        Controls.Add(new Label { Text = "Hindi output script:", Left = 18, Top = 70, Width = 140, Height = 20 });
        var cboScript = new ComboBox { Left = 165, Top = 67, Width = 277, DropDownStyle = ComboBoxStyle.DropDownList, BackColor = Color.FromArgb(15, 17, 23), ForeColor = Color.White };
        cboScript.Items.AddRange(new object[] { "devanagari", "latin" });
        cboScript.SelectedItem = cfg.HindiScript;

        Controls.Add(new Label { Text = "Live streaming mode:", Left = 18, Top = 102, Width = 140, Height = 20 });
        var cboLiveMode = new ComboBox { Left = 165, Top = 99, Width = 165, DropDownStyle = ComboBoxStyle.DropDownList, BackColor = Color.FromArgb(15, 17, 23), ForeColor = Color.White };
        cboLiveMode.Items.AddRange(new object[] { "off", "preview", "commit_type" });
        cboLiveMode.SelectedItem = cfg.Asr.LiveMode;

        var cboLiveLang = new ComboBox { Left = 338, Top = 99, Width = 104, DropDownStyle = ComboBoxStyle.DropDownList, BackColor = Color.FromArgb(15, 17, 23), ForeColor = Color.White };
        cboLiveLang.Items.AddRange(new object[] { "auto", "en", "hi" });
        cboLiveLang.SelectedItem = cfg.Asr.LiveLanguage;

        var chkWarmBoth = new CheckBox { Text = "Keep both EN & HI packs warm in RAM (0ms switch)", Left = 18, Top = 136, Width = 424, Checked = cfg.Asr.KeepBothPacksWarm };
        var chkHalluc = new CheckBox { Text = "Filter silence & trailing hallucination artifacts", Left = 18, Top = 162, Width = 424, Checked = cfg.Asr.SilenceHallucinationFilter };

        Controls.Add(new Label { Text = "CPU Threads (1-8):", Left = 18, Top = 194, Width = 140, Height = 20 });
        var nudThreads = new NumericUpDown { Left = 165, Top = 191, Width = 80, Minimum = 1, Maximum = 8, Value = Math.Clamp(cfg.Asr.NumThreads, 1, 8), BackColor = Color.FromArgb(15, 17, 23), ForeColor = Color.White };

        Controls.Add(new Label { Text = "Silence pad (ms):", Left = 260, Top = 194, Width = 105, Height = 20 });
        var nudPad = new NumericUpDown { Left = 365, Top = 191, Width = 77, Minimum = 100, Maximum = 600, Increment = 50, Value = Math.Clamp(cfg.Asr.PadMs, 100, 600), BackColor = Color.FromArgb(15, 17, 23), ForeColor = Color.White };

        Controls.Add(new Label { Text = "COEXISTENCE WITH GROQWHISPER", Left = 18, Top = 234, Width = 424, Height = 18, ForeColor = Color.FromArgb(251, 191, 36), Font = new Font("Segoe UI Semibold", 8.5f) });
        var chkDetect = new CheckBox { Text = "Detect running GroqWhisper daemon (read-only mutex check)", Left = 18, Top = 256, Width = 424, Checked = cfg.Coexistence.DetectGroqWhisper };
        var chkAutoPause = new CheckBox { Text = "Auto-pause Win+D when GroqWhisper starts while running", Left = 18, Top = 282, Width = 424, Checked = cfg.Coexistence.AutoPauseOnConflict };
        var chkAutoResume = new CheckBox { Text = "Offer to resume Win+D when GroqWhisper exits", Left = 18, Top = 308, Width = 424, Checked = cfg.Coexistence.AutoResumeWhenOtherExits };

        Controls.Add(new Label { Text = "On startup conflict:", Left = 18, Top = 340, Width = 140, Height = 20 });
        var cboConflict = new ComboBox { Left = 165, Top = 337, Width = 277, DropDownStyle = ComboBoxStyle.DropDownList, BackColor = Color.FromArgb(15, 17, 23), ForeColor = Color.White };
        cboConflict.Items.AddRange(new object[] { "ask", "take_over", "standby", "exit" });
        cboConflict.SelectedItem = cfg.Coexistence.OnStartupConflict;

        var btnSave = new Button { Text = "Save", Left = 266, Top = 394, Width = 90, Height = 30, FlatStyle = FlatStyle.Flat, BackColor = Color.FromArgb(16, 185, 129), ForeColor = Color.FromArgb(15, 23, 42), Font = new Font("Segoe UI Semibold", 9.0f) };
        btnSave.FlatAppearance.BorderSize = 0;
        var btnCancel = new Button { Text = "Cancel", Left = 362, Top = 394, Width = 80, Height = 30, FlatStyle = FlatStyle.Flat, BackColor = Color.FromArgb(51, 65, 85), ForeColor = Color.White, DialogResult = DialogResult.Cancel };
        btnCancel.FlatAppearance.BorderSize = 0;

        btnSave.Click += (s, e) => {
            cfg.LanguageMode = cboLang.SelectedItem?.ToString() ?? "hinglish_auto";
            cfg.HindiScript = cboScript.SelectedItem?.ToString() ?? "devanagari";
            cfg.Asr.LiveMode = cboLiveMode.SelectedItem?.ToString() ?? "off";
            cfg.Asr.LivePreviewEnabled = cfg.Asr.LiveMode != "off";
            cfg.Asr.LiveLanguage = cboLiveLang.SelectedItem?.ToString() ?? "auto";
            cfg.Asr.KeepBothPacksWarm = chkWarmBoth.Checked;
            cfg.Asr.SilenceHallucinationFilter = chkHalluc.Checked;
            cfg.Asr.NumThreads = (int)nudThreads.Value;
            cfg.Asr.PadMs = (int)nudPad.Value;
            cfg.Coexistence.DetectGroqWhisper = chkDetect.Checked;
            cfg.Coexistence.AutoPauseOnConflict = chkAutoPause.Checked;
            cfg.Coexistence.AutoResumeWhenOtherExits = chkAutoResume.Checked;
            cfg.Coexistence.OnStartupConflict = cboConflict.SelectedItem?.ToString() ?? "ask";
            cfg.Save(configLocalPath);
            SettingsSaved = true;
            DialogResult = DialogResult.OK;
            Close();
        };

        Controls.AddRange(new Control[] { cboLang, cboScript, cboLiveMode, cboLiveLang, chkWarmBoth, chkHalluc, nudThreads, nudPad, chkDetect, chkAutoPause, chkAutoResume, cboConflict, btnSave, btnCancel });
        AcceptButton = btnSave;
        CancelButton = btnCancel;
    }
}
