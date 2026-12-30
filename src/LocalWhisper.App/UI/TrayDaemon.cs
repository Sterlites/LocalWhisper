using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Forms;
using LocalWhisper.App.Audio;
using LocalWhisper.App.Coexistence;
using LocalWhisper.App.Delivery;
using LocalWhisper.Core.Asr;
using LocalWhisper.Core.Coexistence;
using LocalWhisper.Core.Config;
using LocalWhisper.Core.Diagnostics;
using LocalWhisper.Core.Prompt;

namespace LocalWhisper.App.UI;

public sealed class TrayDaemon : ApplicationContext {
    private const int WH_KEYBOARD_LL = 13;
    private const int WM_KEYDOWN = 0x0100, WM_KEYUP = 0x0101, WM_SYSKEYDOWN = 0x0104, WM_SYSKEYUP = 0x0105;
    private const uint LLKHF_INJECTED = 0x10;
    private const uint KEYEVENTF_KEYUP = 0x0002;
    private const byte VK_SHIFT = 0x10, VK_CONTROL = 0x11, VK_MENU = 0x12, VK_ESCAPE = 0x1B, VK_LWIN = 0x5B, VK_RWIN = 0x5C, VK_MASK = 0xE8;

    private delegate IntPtr HookProc(int nCode, IntPtr wParam, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)] private struct KBDLLHOOKSTRUCT { public uint vkCode, scanCode, flags, time; public UIntPtr dwExtraInfo; }

    [DllImport("user32.dll", SetLastError = true)] private static extern IntPtr SetWindowsHookEx(int idHook, HookProc lpfn, IntPtr hMod, uint dwThreadId);
    [DllImport("user32.dll", SetLastError = true)] private static extern bool UnhookWindowsHookEx(IntPtr hhk);
    [DllImport("user32.dll")] private static extern IntPtr CallNextHookEx(IntPtr hhk, int nCode, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] private static extern short GetAsyncKeyState(int vKey);
    [DllImport("user32.dll")] private static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] private static extern bool DestroyIcon(IntPtr hIcon);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern IntPtr GetModuleHandle(string? lpModuleName);

    private readonly string _appDir, _configLocalPath;
    private readonly AppConfig _config;
    private readonly HotkeySpec _normalHotkey, _promptHotkey;
    private readonly bool _promptHotkeyActive;
    private readonly PrivacyLogManager _logs;
    private readonly LocalTelemetryEngine _telemetry = new();
    private readonly TextDeliveryService _delivery = new();
    private readonly WaveRecorder _recorder;
    private readonly GlossaryEngine _glossary;
    private readonly OfflinePromptFormatter _formatter;
    private readonly HudPill _hud;
    private readonly NotifyIcon _tray;
    private readonly ToolStripMenuItem _pauseItem, _langMenu, _scriptItem, _lastErrorItem, _takeOverItem, _ghostPasteItem, _preRollItem, _saveWavItem;
    private readonly System.Windows.Forms.Timer _recTimer, _hideTimer, _logCleanupTimer, _conflictTimer;
    private readonly Stopwatch _recWatch = new();
    private readonly HookProc _hookDelegate;

    private readonly object _asrLock = new();
    private byte[]? _vadBytes, _tinyparBytes;
    private TinyAsrPack? _enPack, _hiPack;
    private TinyLidDetector? _lid;
    private LanguageRouter? _router;

    private IntPtr _hookId = IntPtr.Zero, _currentIconHandle = IntPtr.Zero;
    private bool _isRecording, _recordingPromptMode, _isBusy, _paused;
    private bool _normalKeyDown, _suppressNormalKeyUp, _promptKeyDown, _suppressPromptKeyUp;
    private bool _otherDaemonRunning;
    private bool _conflictDialogOpen;
    private string _lastOutput = "", _lastRaw = "";
    private LocalErrorInfo? _lastError;

    public TrayDaemon(string appDir, bool startPausedInStandby) {
        _appDir = appDir;
        _configLocalPath = Path.Combine(_appDir, "config.local.json");
        _config = AppConfig.LoadEffective(_appDir);
        _paused = startPausedInStandby;

        _logs = new PrivacyLogManager(_appDir);
        _logs.PurgeTransientLogs();
        AudioDeviceGuard.Logger = _logs.LogDaemon;

        _normalHotkey = HotkeySpec.Parse(_config.HotkeyNormal);
        if (!_normalHotkey.Valid) _normalHotkey = HotkeySpec.Parse("Win+D");
        _promptHotkey = HotkeySpec.Parse(_config.HotkeyPrompt);
        _promptHotkeyActive = _promptHotkey.Valid && !_promptHotkey.SameBindingAs(_normalHotkey);

        _glossary = GlossaryEngine.LoadFromFile(Path.Combine(_appDir, "glossary.txt"));
        _formatter = OfflinePromptFormatter.LoadFromFile(Path.Combine(_appDir, "prompts", "offline_templates.md"));
        _recorder = new WaveRecorder(_config.Audio.PreRollMs);

        _hud = new HudPill();
        _ = _hud.Handle;
        _hud.SetModeBadge(ModeBadgeLabel);
        _hud.UpdateStats(GetStatsSnapshot());
        _hud.CycleModeClicked += (s, e) => CycleLanguageMode();
        _hud.ErrorOrActionClicked += (s, e) => OnHudActionClicked();
        _hud.SessionEnding += (s, e) => _logs.PurgeTransientLogs();

        bool warmOk = false;
        if (_config.Audio.AlwaysWarmMic && !_paused) {
            try { _recorder.SetKeepWarm(true); warmOk = true; } catch (Exception ex) { _logs.LogDaemon("MIC_WARM_ERR " + ex.Message); }
        }

        _recTimer = new System.Windows.Forms.Timer { Interval = 60 };
        _recTimer.Tick += (s, e) => {
            if (!_isRecording) return;
            var ts = _recWatch.Elapsed;
            string prefix = _recordingPromptMode ? "TEMPLATE REC" : "REC";
            Color c = _recordingPromptMode ? Color.FromArgb(168, 85, 247) : Color.FromArgb(239, 68, 68);
            _hud.ShowStatus($"{prefix}  {ts.Minutes:00}:{ts.Seconds:00}   ({_normalHotkey.Raw} stop | Esc cancel)", c, _recorder.AudioLevel);
        };

        _hideTimer = new System.Windows.Forms.Timer { Interval = 1800 };
        _hideTimer.Tick += (s, e) => {
            if (_isRecording || _isBusy) { _hideTimer.Stop(); return; }
            if (_hud.IsPointerEngaged) { _hideTimer.Interval = 500; return; }
            _hideTimer.Stop();
            _hud.Hide();
        };

        _logCleanupTimer = new System.Windows.Forms.Timer { Interval = _config.Privacy.TransientLogIdleClearMin * 60 * 1000 };
        _logCleanupTimer.Tick += (s, e) => { _logCleanupTimer.Stop(); _logs.PurgeTransientLogs(); };

        _conflictTimer = new System.Windows.Forms.Timer { Interval = _config.Coexistence.PollIntervalMs };
        _conflictTimer.Tick += (s, e) => PollOtherDaemon();

        // Build Dark Tray Menu
        var dark = new DarkMenuRenderer();
        var menu = new ContextMenuStrip {
            Renderer = dark, BackColor = Color.FromArgb(24, 26, 32), ForeColor = Color.FromArgb(226, 232, 240),
            Font = new Font("Segoe UI", 9.3f), ShowImageMargin = false, ShowCheckMargin = true, Padding = new Padding(2, 6, 2, 6)
        };
        void StyleSub(ToolStripMenuItem sub) {
            if (sub.DropDown is ToolStripDropDownMenu dd) {
                dd.Renderer = dark; dd.BackColor = Color.FromArgb(24, 26, 32); dd.ForeColor = Color.FromArgb(226, 232, 240);
                dd.Font = new Font("Segoe UI", 9.3f); dd.ShowImageMargin = false; dd.ShowCheckMargin = true; dd.Padding = new Padding(2, 6, 2, 6);
            }
        }

        menu.Items.Add(new ToolStripMenuItem("LocalWhisper v1.0 (Offline Tier 0)") { Enabled = false, Font = new Font("Segoe UI Semibold", 9.2f) });
        menu.Items.Add(new ToolStripMenuItem("Privacy: 0 bytes sent externally") { Enabled = false });
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(new ToolStripMenuItem("Start Dictation", null, (s, e) => ToggleRecording(false)) { ShortcutKeyDisplayString = _normalHotkey.Raw });
        menu.Items.Add(new ToolStripMenuItem("Dictate as Template Prompt", null, (s, e) => ToggleRecording(true)) { ShortcutKeyDisplayString = _promptHotkey.Raw });
        menu.Items.Add(new ToolStripSeparator());

        _langMenu = new ToolStripMenuItem("Language Mode");
        AddLangItem("Hinglish (Auto per-clause EN/HI)", "hinglish_auto");
        AddLangItem("English Only", "en");
        AddLangItem("Hindi Only", "hi");
        AddLangItem("Auto (Whole Utterance EN/HI)", "auto_utterance");
        StyleSub(_langMenu);

        _scriptItem = new ToolStripMenuItem("Hindi Output: Romanized (Latin)", null, (s, e) => ToggleHindiScript()) {
            Checked = _config.HindiScript == "latin"
        };

        var copyMenu = new ToolStripMenuItem("Copy Last");
        copyMenu.DropDownItems.Add(new ToolStripMenuItem("Last Output", null, (s, e) => CopyText(_lastOutput, "Copied last output")));
        copyMenu.DropDownItems.Add(new ToolStripMenuItem("Verbatim Speech (Raw)", null, (s, e) => CopyText(_lastRaw, "Copied verbatim speech")));
        StyleSub(copyMenu);

        var audioMenu = new ToolStripMenuItem("Audio && Output");
        _preRollItem = new ToolStripMenuItem("Always-Warm Mic (350ms)", null, (s, e) => TogglePreRoll()) { Checked = warmOk };
        _ghostPasteItem = new ToolStripMenuItem("Instant Ghost Paste (Ctrl+V)", null, (s, e) => ToggleGhostPaste()) { Checked = _config.Delivery.UseGhostPaste };
        _saveWavItem = new ToolStripMenuItem("Save last_capture.wav", null, (s, e) => ToggleSaveWav()) { Checked = _config.Audio.SaveLastWav };
        audioMenu.DropDownItems.AddRange(new ToolStripItem[] { _preRollItem, _ghostPasteItem, _saveWavItem });
        StyleSub(audioMenu);

        var daemonMenu = new ToolStripMenuItem("Daemon Coexistence");
        _takeOverItem = new ToolStripMenuItem("Take Over Win+D (Stop GroqWhisper)", null, (s, e) => TakeOverFromGroqWhisper());
        var checkConflictItem = new ToolStripMenuItem("Check for GroqWhisper Now", null, (s, e) => { _otherDaemonRunning = false; PollOtherDaemon(forceDialog: true); });
        daemonMenu.DropDownItems.AddRange(new ToolStripItem[] { _takeOverItem, checkConflictItem });
        StyleSub(daemonMenu);

        var statsItem = new ToolStripMenuItem("Offline Stats && Privacy", null, (s, e) => {
            var snap = GetStatsSnapshot();
            _hud.UpdateStats(snap);
            FlashHud("LocalWhisper Offline Stats", Color.FromArgb(52, 211, 153), 4500);
            _hud.ShowStatsCardNow(snap);
        });
        var settingsItem = new ToolStripMenuItem("Settings...", null, (s, e) => OpenSettings());

        var diagMenu = new ToolStripMenuItem("Diagnostics");
        _lastErrorItem = new ToolStripMenuItem("View Last Error Details", null, (s, e) => ShowLastErrorDialog()) { Enabled = false };
        diagMenu.DropDownItems.AddRange(new ToolStripItem[] {
            _lastErrorItem,
            new ToolStripMenuItem("Verify Bundle Checksums", null, (s, e) => VerifyBundleInteractive()),
            new ToolStripMenuItem("Open daemon.log", null, (s, e) => OpenFileWithShell(Path.Combine(_appDir, "daemon.log"))),
            new ToolStripMenuItem("Clear Transient Logs", null, (s, e) => { _logs.PurgeTransientLogs(); FlashHud("Transient logs cleared", Color.FromArgb(52, 211, 153), 1400); })
        });
        StyleSub(diagMenu);

        _pauseItem = new ToolStripMenuItem(_paused ? "Resume Hotkeys" : "Pause Hotkeys", null, (s, e) => TogglePause());

        menu.Items.AddRange(new ToolStripItem[] {
            _langMenu, _scriptItem, copyMenu, audioMenu, new ToolStripSeparator(),
            daemonMenu, statsItem, settingsItem, diagMenu, new ToolStripSeparator(),
            _pauseItem, new ToolStripMenuItem("Exit", null, (s, e) => ExitCleanly())
        });

        _tray = new NotifyIcon { Text = IdleTooltip, ContextMenuStrip = menu, Visible = true };
        _tray.DoubleClick += (s, e) => ToggleRecording(false);
        SetTrayIcon(IdleTrayColor);

        _hookDelegate = HookCallback;
        IntPtr hMod = IntPtr.Zero;
        using (var p = Process.GetCurrentProcess()) { if (p.MainModule is not null) hMod = GetModuleHandle(p.MainModule.ModuleName); }
        _hookId = SetWindowsHookEx(WH_KEYBOARD_LL, _hookDelegate, hMod, 0);
        if (_hookId == IntPtr.Zero) throw new InvalidOperationException($"Failed to install WH_KEYBOARD_LL hook (error {Marshal.GetLastWin32Error()}).");

        _otherDaemonRunning = startPausedInStandby;
        _conflictTimer.Start();

        _ = Task.Run(WarmAsrInBackground);

        if (_paused && startPausedInStandby) {
            FlashHud("Standby — GroqWhisper owns Win+D [click]", Color.FromArgb(251, 191, 36), 5000);
            _hud.SetClickable(true);
            _lastError = NewConflictError("LocalWhisper started in Standby because GroqWhisper is running.");
            _lastErrorItem.Enabled = true;
        } else {
            FlashHud($"LocalWhisper Ready (Offline · {_normalHotkey.Raw})", IdleTrayColor, 2400);
        }
        _logs.LogDaemon($"DAEMON_STARTED mode={_config.LanguageMode} script={_config.HindiScript} paused={_paused}");
    }

    private string ModeBadgeLabel => _config.LanguageMode switch {
        "en" => "EN",
        "hi" => _config.HindiScript == "latin" ? "HI·LAT" : "HI·देव",
        "auto_utterance" => "AUTO",
        _ => "HINGLISH"
    };

    private string IdleTooltip => _paused
        ? (_otherDaemonRunning ? "LocalWhisper - Standby (GroqWhisper active)" : "LocalWhisper - Paused")
        : $"LocalWhisper (Offline) | {_normalHotkey.Raw}";

    private Color IdleTrayColor => _paused
        ? (_otherDaemonRunning ? Color.FromArgb(251, 191, 36) : Color.FromArgb(148, 163, 184))
        : Color.FromArgb(16, 185, 129);

    private void AddLangItem(string title, string mode) {
        var item = new ToolStripMenuItem(title, null, (s, e) => SetLanguageMode(mode)) {
            Tag = mode,
            Checked = string.Equals(_config.LanguageMode, mode, StringComparison.OrdinalIgnoreCase)
        };
        _langMenu.DropDownItems.Add(item);
    }

    private void SetLanguageMode(string mode) {
        _config.LanguageMode = AppConfig.NormalizeLanguageMode(mode);
        _config.Save(_configLocalPath);
        foreach (ToolStripItem i in _langMenu.DropDownItems) {
            if (i is ToolStripMenuItem mi) mi.Checked = string.Equals(mi.Tag?.ToString(), _config.LanguageMode, StringComparison.OrdinalIgnoreCase);
        }
        _hud.SetModeBadge(ModeBadgeLabel);
        FlashHud($"Language Mode: {_config.LanguageMode}", Color.FromArgb(52, 211, 153), 1600);
    }

    private void CycleLanguageMode() {
        string next = _config.LanguageMode switch {
            "hinglish_auto" => "en",
            "en" => "hi",
            "hi" => "auto_utterance",
            _ => "hinglish_auto"
        };
        SetLanguageMode(next);
    }

    private void ToggleHindiScript() {
        _config.HindiScript = _config.HindiScript == "latin" ? "devanagari" : "latin";
        _config.Save(_configLocalPath);
        _scriptItem.Checked = _config.HindiScript == "latin";
        _hud.SetModeBadge(ModeBadgeLabel);
        FlashHud($"Hindi Script: {_config.HindiScript}", Color.FromArgb(52, 211, 153), 1600);
    }

    private void TogglePreRoll() {
        try {
            bool next = !_recorder.KeepWarm;
            _recorder.SetKeepWarm(next);
            _config.Audio.AlwaysWarmMic = next;
            _config.Save(_configLocalPath);
            _preRollItem.Checked = next;
            FlashHud(next ? "Always-Warm Mic: ON" : "Always-Warm Mic: OFF", Color.FromArgb(52, 211, 153), 1600);
        } catch (Exception ex) {
            ShowError("mic_error", "Microphone Error", ex.Message, "Check Windows microphone permissions and connected audio hardware.");
        }
    }

    private void ToggleGhostPaste() {
        _config.Delivery.UseGhostPaste = !_config.Delivery.UseGhostPaste;
        _config.Save(_configLocalPath);
        _ghostPasteItem.Checked = _config.Delivery.UseGhostPaste;
    }

    private void ToggleSaveWav() {
        _config.Audio.SaveLastWav = !_config.Audio.SaveLastWav;
        _config.Save(_configLocalPath);
        _saveWavItem.Checked = _config.Audio.SaveLastWav;
    }

    private void TogglePause() {
        _paused = !_paused;
        _pauseItem.Text = _paused ? "Resume Hotkeys" : "Pause Hotkeys";
        _tray.Text = IdleTooltip;
        SetTrayIcon(IdleTrayColor);
        FlashHud(_paused ? "Hotkeys Paused" : "Hotkeys Active (Offline)", IdleTrayColor, 1800);
    }

    private void WarmAsrInBackground() {
        try {
            EnsureAsrInitialized();
            _logs.LogDaemon($"ASR_READY packs={ActivePacksLabel}");
        } catch (Exception ex) {
            _logs.LogDaemon("ASR_INIT_ERR " + ex.Message);
            SafeUi(() => ShowError(ClassifyInitError(ex), "TinyASR Initialization Failed", ex.Message,
                "Run scripts\\verify-bundle.ps1 or ensure native\\win-x64\\tinyasr.dll and models\\* are present."));
        }
    }

    private string ClassifyInitError(Exception ex) {
        string m = ex.Message ?? "";
        if (ex is DllNotFoundException) return "dll_missing";
        if (ex is FileNotFoundException || m.Contains("not found", StringComparison.OrdinalIgnoreCase)) return "model_missing";
        return "tinyasr_init_error";
    }

    private string ActivePacksLabel {
        get {
            lock (_asrLock) {
                var s = "";
                if (_enPack is not null) s += "EN";
                if (_hiPack is not null) s += (s.Length > 0 ? "+" : "") + "HI";
                if (_lid is not null) s += (s.Length > 0 ? "+" : "") + "LID";
                return s.Length > 0 ? s : "unloaded";
            }
        }
    }

    private void EnsureAsrInitialized() {
        lock (_asrLock) {
            if (_router is not null) return;

            string vadPath = ResolvePath(_config.Asr.VadModel);
            string paraPath = ResolvePath(_config.Asr.TinyparModel);
            string lidPath = ResolvePath(_config.Asr.TinylidModel);

            _vadBytes ??= ModelFileLoader.ReadPossiblyGzipped(vadPath);
            if (_tinyparBytes is null && File.Exists(paraPath)) {
                _tinyparBytes = ModelFileLoader.ReadPossiblyGzipped(paraPath);
            }

            if (_lid is null && File.Exists(lidPath)) {
                _lid = new TinyLidDetector(lidPath, _vadBytes, Math.Min(2, _config.Asr.NumThreads));
            }

            if (_config.Asr.KeepBothPacksWarm) {
                _enPack ??= new TinyAsrPack("en-ru-uk", ResolvePath(_config.Asr.PackEn), _vadBytes, _tinyparBytes, _config.Asr.NumThreads);
                _hiPack ??= new TinyAsrPack("hi-mr-ur", ResolvePath(_config.Asr.PackHi), _vadBytes, _tinyparBytes, _config.Asr.NumThreads);
            }

            _router = new LanguageRouter(GetEnPack, GetHiPack, _lid, _glossary);
        }
    }

    private IAsrPackBackend GetEnPack() {
        lock (_asrLock) {
            if (!_config.Asr.KeepBothPacksWarm && _hiPack is not null) { _hiPack.Dispose(); _hiPack = null; }
            _enPack ??= new TinyAsrPack("en-ru-uk", ResolvePath(_config.Asr.PackEn), _vadBytes!, _tinyparBytes, _config.Asr.NumThreads);
            return _enPack;
        }
    }

    private IAsrPackBackend GetHiPack() {
        lock (_asrLock) {
            if (!_config.Asr.KeepBothPacksWarm && _enPack is not null) { _enPack.Dispose(); _enPack = null; }
            _hiPack ??= new TinyAsrPack("hi-mr-ur", ResolvePath(_config.Asr.PackHi), _vadBytes!, _tinyparBytes, _config.Asr.NumThreads);
            return _hiPack;
        }
    }

    private string ResolvePath(string relOrAbs) =>
        Path.IsPathRooted(relOrAbs) ? relOrAbs : Path.Combine(_appDir, relOrAbs.Replace('/', Path.DirectorySeparatorChar));

    private void PollOtherDaemon(bool forceDialog = false) {
        if (_conflictDialogOpen || !_config.Coexistence.DetectGroqWhisper) return;
        bool running = DaemonConflictMonitor.IsGroqWhisperMutexPresent();
        var action = ConflictStateMachine.Evaluate(new ConflictEvaluationInput(
            OtherDaemonRunning: running,
            WasOtherDaemonRunning: _otherDaemonRunning,
            IsStartup: false,
            SelfPaused: _paused,
            DetectEnabled: _config.Coexistence.DetectGroqWhisper,
            AutoPauseOnConflict: _config.Coexistence.AutoPauseOnConflict,
            AutoResumeWhenOtherExits: _config.Coexistence.AutoResumeWhenOtherExits,
            OnStartupConflictPolicy: _config.Coexistence.OnStartupConflict));
        _otherDaemonRunning = running;

        if (forceDialog && running) action = ConflictAction.AutoPauseAndNotify;
        if (forceDialog && !running) { FlashHud("No conflict — only LocalWhisper running", Color.FromArgb(52, 211, 153), 2200); return; }

        if (action == ConflictAction.AutoPauseAndNotify) {
            _paused = true;
            _pauseItem.Text = "Resume Hotkeys";
            _tray.Text = IdleTooltip;
            SetTrayIcon(IdleTrayColor);
            _logs.LogDaemon("CONFLICT_DETECTED other=GroqWhisper action=auto_pause");
            PromptConflictDialog("GroqWhisper was started while LocalWhisper was running. LocalWhisper paused its hotkeys to prevent conflicts.");
        } else if (action == ConflictAction.OfferResume) {
            _tray.Text = IdleTooltip;
            FlashHud("GroqWhisper exited — click Resume Hotkeys", Color.FromArgb(52, 211, 153), 3800);
        }
    }

    private void PromptConflictDialog(string message) {
        if (_conflictDialogOpen) return;
        _conflictDialogOpen = true;
        try {
            using var dlg = new ConflictDialog(message, $"{_normalHotkey.Raw} / {_promptHotkey.Raw}");
            if (dlg.ShowDialog() == DialogResult.OK) {
                ApplyConflictChoice(dlg.Choice);
            }
        } finally {
            _conflictDialogOpen = false;
        }
    }

    private void ApplyConflictChoice(ConflictChoice choice) {
        switch (choice) {
            case ConflictChoice.TakeOverStopOther:
                TakeOverFromGroqWhisper();
                break;
            case ConflictChoice.KeepOtherExitSelf:
                ExitCleanly();
                break;
            case ConflictChoice.RunStandbyPaused:
                _paused = true;
                _pauseItem.Text = "Resume Hotkeys";
                _tray.Text = IdleTooltip;
                SetTrayIcon(IdleTrayColor);
                FlashHud("Standby — GroqWhisper owns Win+D", Color.FromArgb(251, 191, 36), 2800);
                break;
        }
    }

    private void TakeOverFromGroqWhisper() {
        bool released = DaemonConflictMonitor.StopGroqWhisperAndWait(_logs.LogDaemon);
        _otherDaemonRunning = !released;
        if (released) {
            _paused = false;
            _pauseItem.Text = "Pause Hotkeys";
            _tray.Text = IdleTooltip;
            SetTrayIcon(IdleTrayColor);
            FlashHud("LocalWhisper now owns Win+D (Offline)", Color.FromArgb(16, 185, 129), 2600);
        } else {
            ShowError("daemon_conflict", "Could Not Stop GroqWhisper", "GroqWhisper mutex is still held.", "Exit GroqWhisper manually from its tray icon, then click Resume Hotkeys.");
        }
    }

    private IntPtr HookCallback(int nCode, IntPtr wParam, IntPtr lParam) {
        if (nCode >= 0 && !_paused) {
            int msg = wParam.ToInt32();
            var kb = Marshal.PtrToStructure<KBDLLHOOKSTRUCT>(lParam);
            if ((kb.flags & LLKHF_INJECTED) == 0) {
                bool isDown = msg is WM_KEYDOWN or WM_SYSKEYDOWN;
                bool isUp = msg is WM_KEYUP or WM_SYSKEYUP;
                bool win = (GetAsyncKeyState(VK_LWIN) & 0x8000) != 0 || (GetAsyncKeyState(VK_RWIN) & 0x8000) != 0;
                bool ctrl = (GetAsyncKeyState(VK_CONTROL) & 0x8000) != 0;
                bool alt = (GetAsyncKeyState(VK_MENU) & 0x8000) != 0;
                bool shift = (GetAsyncKeyState(VK_SHIFT) & 0x8000) != 0;

                if (isDown) {
                    if (_promptHotkeyActive && kb.vkCode == _promptHotkey.VkCode && _promptHotkey.ModifiersMatch(win, ctrl, alt, shift)) {
                        if (!_promptKeyDown && !_normalKeyDown) {
                            _promptKeyDown = true; _suppressPromptKeyUp = true;
                            if (_promptHotkey.NeedWin) { keybd_event(VK_MASK, 0, 0, UIntPtr.Zero); keybd_event(VK_MASK, 0, KEYEVENTF_KEYUP, UIntPtr.Zero); }
                            SafeUi(() => ToggleRecording(true));
                        }
                        return (IntPtr)1;
                    }
                    if (kb.vkCode == _normalHotkey.VkCode && _normalHotkey.ModifiersMatch(win, ctrl, alt, shift)) {
                        if (!_normalKeyDown && !_promptKeyDown) {
                            _normalKeyDown = true; _suppressNormalKeyUp = true;
                            if (_normalHotkey.NeedWin) { keybd_event(VK_MASK, 0, 0, UIntPtr.Zero); keybd_event(VK_MASK, 0, KEYEVENTF_KEYUP, UIntPtr.Zero); }
                            SafeUi(() => ToggleRecording(false));
                        }
                        return (IntPtr)1;
                    }
                    if (kb.vkCode == VK_ESCAPE && _isRecording) {
                        SafeUi(CancelRecording);
                        return (IntPtr)1;
                    }
                } else if (isUp) {
                    if (_suppressPromptKeyUp && _promptHotkeyActive && kb.vkCode == _promptHotkey.VkCode) { _suppressPromptKeyUp = false; _promptKeyDown = false; return (IntPtr)1; }
                    if (_suppressNormalKeyUp && kb.vkCode == _normalHotkey.VkCode) { _suppressNormalKeyUp = false; _normalKeyDown = false; return (IntPtr)1; }
                }
            }
        }
        return CallNextHookEx(_hookId, nCode, wParam, lParam);
    }

    private void ToggleRecording(bool promptMode) {
        if (_isBusy) return;
        if (!_isRecording) StartRecording(promptMode);
        else StopAndTranscribeAsync();
    }

    private void StartRecording(bool promptMode) {
        try {
            _hideTimer.Stop();
            _recorder.StartRecording();
            _isRecording = true; _recordingPromptMode = promptMode;
            _recWatch.Restart(); _recTimer.Start();
            Color c = promptMode ? Color.FromArgb(168, 85, 247) : Color.FromArgb(239, 68, 68);
            SetTrayIcon(c);
            _hud.ShowStatus(promptMode ? "TEMPLATE REC  00:00" : "REC  00:00", c, 0.1f);
        } catch (Exception ex) {
            _isRecording = false;
            ShowError("mic_error", "Microphone Error", ex.Message, "Verify your hardware microphone is connected and allowed in Windows Privacy settings.");
        }
    }

    private void CancelRecording() {
        if (!_isRecording) return;
        _isRecording = false; _recordingPromptMode = false;
        _recTimer.Stop(); _recWatch.Stop(); _recorder.CancelRecording();
        SetTrayIcon(IdleTrayColor); _tray.Text = IdleTooltip;
        FlashHud("Recording cancelled", Color.FromArgb(148, 163, 184), 1200);
    }

    private async void StopAndTranscribeAsync() {
        bool promptMode = _recordingPromptMode;
        IntPtr targetHwnd = TextDeliveryService.GetForegroundWindow();
        _isRecording = false; _isBusy = true; _recTimer.Stop();
        long elapsedMs = _recWatch.ElapsedMilliseconds; _recWatch.Stop();

        try {
            var cap = await Task.Run(_recorder.StopRecording).ConfigureAwait(true);
            if (elapsedMs < 250 || cap is null || cap.Pcm16kMono.Length < 4000) {
                FlashHud("Too short — ignored", Color.FromArgb(148, 163, 184), 1100);
                return;
            }
            if (_config.Audio.SaveLastWav) {
                try { File.WriteAllBytes(Path.Combine(_appDir, "last_capture.wav"), cap.WavBytes); } catch { }
            }

            SetTrayIcon(Color.FromArgb(245, 158, 11));
            _hud.ShowStatus("Transcribing locally (TinyASR)...", Color.FromArgb(56, 189, 248));

            var outcome = await Task.Run(() => {
                EnsureAsrInitialized();
                var opt = new LanguageRouterOptions {
                    LanguageMode = _config.LanguageMode,
                    HindiScript = _config.HindiScript,
                    BeamSize = _config.Asr.BeamSize,
                    PadMs = _config.Asr.PadMs,
                    ContextBiasScore = _config.Asr.ContextBiasScore,
                    VadClausePauseMs = _config.Asr.VadClausePauseMs,
                    VadMinClauseMs = _config.Asr.VadMinClauseMs,
                    LidHiThreshold = _config.Asr.LidHiThreshold,
                    LidSwitchHysteresis = _config.Asr.LidSwitchHysteresis,
                    SilenceHallucinationFilter = _config.Asr.SilenceHallucinationFilter
                };
                return _router!.Transcribe(cap.Pcm16kMono, opt);
            }).ConfigureAwait(true);

            if (string.IsNullOrWhiteSpace(outcome.Text)) {
                FlashHud("No speech detected", Color.FromArgb(245, 158, 11), 1600);
                return;
            }

            _lastRaw = outcome.Text;
            string finalText = outcome.Text;
            string hudLabel = $"Offline [{outcome.LanguageSummary}]";
            Color hudColor = Color.FromArgb(34, 197, 94);

            if (promptMode && _config.PromptTemplate.Enabled) {
                var formatted = _formatter.Format(outcome.Text);
                finalText = formatted.FinalPrompt;
                hudLabel = $"Template [{formatted.DetectedTarget}]";
                hudColor = Color.FromArgb(168, 85, 247);
            }

            _lastOutput = finalText;
            string? guardNotice = await _delivery.DeliverAsync(
                finalText,
                _config.Delivery.UseGhostPaste,
                promptMode,
                (promptMode && _config.PromptTemplate.SaveRawToWinV) ? outcome.Text : null,
                targetHwnd,
                _normalHotkey.VkCode,
                _promptHotkeyActive ? _promptHotkey.VkCode : 0).ConfigureAwait(true);

            _telemetry.Record(outcome.InferenceMs, outcome.AudioSec, finalText);
            _hud.UpdateStats(GetStatsSnapshot());
            // Privacy invariant: NEVER log spoken text to daemon.log or perf.log.
            _logs.LogPerf($"open={cap.OpenMs}ms preRoll={cap.PreRollMs}ms audio={cap.AudioSec:0.00}s infer={outcome.InferenceMs}ms rtf={outcome.RealTimeFactor:0.00}x lang={outcome.LanguageSummary} clauses={outcome.ClauseCount} chars={finalText.Length}");
            SafeUi(() => { _logCleanupTimer.Stop(); _logCleanupTimer.Start(); });

            if (!string.IsNullOrEmpty(guardNotice)) { hudLabel = guardNotice; hudColor = Color.FromArgb(245, 158, 11); }
            FlashHud($"{hudLabel} ({outcome.InferenceMs} ms)", hudColor, 2400);
        } catch (Exception ex) {
            ShowError(ClassifyInitError(ex), "Local Transcription Failed", ex.Message, "Check bundle integrity via Tray -> Diagnostics -> Verify Bundle Checksums.");
        } finally {
            _isBusy = false; _recordingPromptMode = false;
            SetTrayIcon(IdleTrayColor); _tray.Text = IdleTooltip;
        }
    }

    private LocalTelemetrySnapshot GetStatsSnapshot() {
        double ramMb = 0;
        try { using var p = Process.GetCurrentProcess(); ramMb = p.WorkingSet64 / (1024.0 * 1024.0); } catch { }
        return _telemetry.GetSnapshot(_config.LanguageMode, ActivePacksLabel, ramMb);
    }

    private void VerifyBundleInteractive() {
        var manifest = ModelManifest.Load(Path.Combine(_appDir, "models", "manifest.json"));
        if (manifest is null) {
            ShowError("model_missing", "Manifest Missing", "models/manifest.json was not found.", "Re-sync the repository or run scripts\\verify-bundle.ps1.");
            return;
        }
        var res = manifest.Verify(_appDir, skipCache: true);
        if (res.AllValid) FlashHud(res.Summary, Color.FromArgb(52, 211, 153), 2600);
        else ShowError(res.MissingFiles.Count > 0 ? "model_missing" : "checksum_mismatch", "Bundle Verification Failed", res.Summary, "Re-sync missing/corrupted files or rebuild native\\win-x64\\tinyasr.dll.");
    }

    private void OpenSettings() {
        using var dlg = new SettingsDialog(_config, _configLocalPath);
        if (dlg.ShowDialog() == DialogResult.OK && dlg.SettingsSaved) {
            _hud.SetModeBadge(ModeBadgeLabel);
            _scriptItem.Checked = _config.HindiScript == "latin";
            _conflictTimer.Interval = _config.Coexistence.PollIntervalMs;
            FlashHud("Settings saved (offline)", Color.FromArgb(52, 211, 153), 1800);
        }
    }

    private void OnHudActionClicked() {
        if (_lastError?.Kind == "daemon_conflict") PromptConflictDialog("GroqWhisper and LocalWhisper are both running.");
        else ShowLastErrorDialog();
    }

    private void ShowLastErrorDialog() {
        if (_lastError is null) return;
        using var dlg = new ErrorDetailsDialog(_lastError, _appDir);
        dlg.ShowDialog();
        if (dlg.DeferredAction == "conflict") PromptConflictDialog("Choose which dictation daemon should own Win+D.");
    }

    private void ShowError(string kind, string title, string summary, string suggestion) {
        _lastError = new LocalErrorInfo { Kind = kind, Title = title, HudText = title, Summary = summary, Suggestion = suggestion };
        _lastErrorItem.Enabled = true;
        _logs.LogDaemon($"ERROR kind={kind} msg={summary}");
        FlashHud($"{title} [click]", Color.FromArgb(239, 68, 68), 6000);
        _hud.SetClickable(true);
    }

    private static LocalErrorInfo NewConflictError(string summary) => new() {
        Kind = "daemon_conflict", Title = "Daemon Conflict Detected", HudText = "GroqWhisper also running",
        Summary = summary, Suggestion = "Click Choose Daemon... to switch to LocalWhisper or keep GroqWhisper."
    };

    private static void CopyText(string text, string okMsg) {
        if (!string.IsNullOrEmpty(text)) TextDeliveryService.TrySetLocalClipboardText(text, true);
    }

    private static void OpenFileWithShell(string path) {
        try { if (File.Exists(path)) Process.Start(new ProcessStartInfo("notepad.exe", $"\"{path}\"") { UseShellExecute = true }); } catch { }
    }

    private void FlashHud(string text, Color accent, int ms) {
        _hideTimer.Stop();
        _hud.UpdateStats(GetStatsSnapshot());
        _hud.ShowStatus(text, accent);
        _hideTimer.Interval = ms;
        _hideTimer.Start();
    }

    private void SafeUi(Action action) {
        try { if (!_hud.IsDisposed && _hud.IsHandleCreated) { if (_hud.InvokeRequired) _hud.BeginInvoke(action); else action(); } } catch { }
    }

    private void SetTrayIcon(Color color) {
        using var bmp = new Bitmap(32, 32);
        using var g = Graphics.FromImage(bmp);
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.Clear(Color.Transparent);
        using (var bg = new SolidBrush(Color.FromArgb(24, 26, 32))) g.FillEllipse(bg, 1, 1, 30, 30);
        using (var ring = new Pen(color, 3f)) g.DrawEllipse(ring, 3, 3, 26, 26);
        using (var core = new SolidBrush(color)) g.FillEllipse(core, 10, 10, 12, 12);
        IntPtr newHandle = bmp.GetHicon();
        IntPtr old = _currentIconHandle;
        _currentIconHandle = newHandle;
        _tray.Icon = Icon.FromHandle(newHandle);
        if (old != IntPtr.Zero) DestroyIcon(old);
    }

    private void ExitCleanly() {
        _conflictTimer.Stop(); _conflictTimer.Dispose();
        _logCleanupTimer.Stop(); _logCleanupTimer.Dispose();
        _recTimer.Stop(); _recTimer.Dispose();
        _hideTimer.Stop(); _hideTimer.Dispose();
        _logs.PurgeTransientLogs();
        _recorder.Dispose();
        lock (_asrLock) { _enPack?.Dispose(); _hiPack?.Dispose(); _lid?.Dispose(); }
        if (_hookId != IntPtr.Zero) { UnhookWindowsHookEx(_hookId); _hookId = IntPtr.Zero; }
        _tray.Visible = false; _tray.Dispose();
        _hud.Close(); _hud.Dispose();
        if (_currentIconHandle != IntPtr.Zero) { DestroyIcon(_currentIconHandle); _currentIconHandle = IntPtr.Zero; }
        ExitThread();
    }
}
