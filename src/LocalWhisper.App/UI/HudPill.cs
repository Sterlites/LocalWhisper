using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.Windows.Forms;
using LocalWhisper.Core.Diagnostics;

namespace LocalWhisper.App.UI;

public sealed class PrivacyStatsPopup : Form {
    private const int WM_MOUSEACTIVATE = 0x0021;
    private const int MA_NOACTIVATE = 0x0003;
    private LocalTelemetrySnapshot? _snap;

    public PrivacyStatsPopup() {
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        StartPosition = FormStartPosition.Manual;
        DoubleBuffered = true;
        BackColor = Color.FromArgb(15, 18, 25);
        Size = new Size(340, 200);
        Opacity = 0.97;
    }

    protected override bool ShowWithoutActivation => true;

    protected override CreateParams CreateParams {
        get {
            var cp = base.CreateParams;
            cp.ExStyle |= 0x08000000 | 0x00000080 | 0x00000008;
            return cp;
        }
    }

    protected override void WndProc(ref Message m) {
        if (m.Msg == WM_MOUSEACTIVATE) { m.Result = (IntPtr)MA_NOACTIVATE; return; }
        base.WndProc(ref m);
    }

    public void ShowNear(Rectangle anchorScreenRect, LocalTelemetrySnapshot snap) {
        if (IsDisposed) return;
        _snap = snap;
        int x = anchorScreenRect.Left + anchorScreenRect.Width / 2 - Width / 2;
        int y = anchorScreenRect.Bottom + 6;
        var area = Screen.FromPoint(new Point(Math.Max(0, x + Width / 2), Math.Max(0, y))).WorkingArea;
        Location = new Point(
            Math.Max(area.Left + 8, Math.Min(x, area.Right - Width - 8)),
            Math.Max(area.Top + 8, Math.Min(y, area.Bottom - Height - 8)));
        var old = Region;
        using (var path = DarkMenuRenderer.RoundedRect(new Rectangle(0, 0, Width, Height), 14)) {
            Region = new Region(path);
        }
        old?.Dispose();
        if (!Visible) Show();
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e) {
        if (_snap is null) return;
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        e.Graphics.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

        using var bg = new SolidBrush(Color.FromArgb(15, 18, 25));
        using var border = new Pen(Color.FromArgb(52, 211, 153), 1.1f);
        using var path = DarkMenuRenderer.RoundedRect(new Rectangle(1, 1, Width - 3, Height - 3), 13);
        e.Graphics.FillPath(bg, path);
        e.Graphics.DrawPath(border, path);

        using var titleFont = new Font("Segoe UI Semibold", 9.4f);
        using var monoFont = new Font("Consolas", 8.6f, FontStyle.Bold);
        using var smallFont = new Font("Segoe UI", 8.4f);
        using var emerald = new SolidBrush(Color.FromArgb(52, 211, 153));
        using var white = new SolidBrush(Color.FromArgb(241, 245, 249));
        using var muted = new SolidBrush(Color.FromArgb(148, 163, 184));

        e.Graphics.DrawString("LOCALWHISPER · 100% OFFLINE", titleFont, emerald, 14, 12);
        e.Graphics.DrawString("0 B sent", monoFont, emerald, Width - 74, 14);

        DrawRow(e.Graphics, smallFont, monoFont, muted, white, 42, "Language Mode", _snap.LanguageMode);
        DrawRow(e.Graphics, smallFont, monoFont, muted, white, 66, "Loaded Packs", _snap.ActivePacks);
        DrawRow(e.Graphics, smallFont, monoFont, muted, white, 90, "Process RAM", $"{_snap.ProcessRamMb:0} MB");
        DrawRow(e.Graphics, smallFont, monoFont, muted, white, 114, "Last / Avg Latency", $"{_snap.LastInferenceMs} ms / {_snap.AvgInferenceMs:0} ms");
        DrawRow(e.Graphics, smallFont, monoFont, muted, white, 138, "Today Clips / Words", $"{_snap.DailyClips} / {_snap.DailyWords}");
        DrawRow(e.Graphics, smallFont, monoFont, muted, white, 162, "Avg RTF (lower=faster)", _snap.DailyClips > 0 ? $"{_snap.AvgRtf:0.00}x" : "—");
    }

    private static void DrawRow(Graphics g, Font lblFont, Font valFont, Brush lblBrush, Brush valBrush, int y, string label, string val) {
        g.DrawString(label, lblFont, lblBrush, 14, y);
        var sz = g.MeasureString(val, valFont);
        g.DrawString(val, valFont, valBrush, 326 - sz.Width, y);
    }
}

public sealed class LiveCaptionBar : Form {
    private const int WM_MOUSEACTIVATE = 0x0021;
    private const int MA_NOACTIVATE = 0x0003;

    private string _committed = "";
    private string _partial = "";
    private string _badge = "LIVE";

    public LiveCaptionBar() {
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        StartPosition = FormStartPosition.Manual;
        DoubleBuffered = true;
        BackColor = Color.FromArgb(16, 18, 24);
        Size = new Size(560, 56);
        Opacity = 0.96;
    }

    protected override bool ShowWithoutActivation => true;

    protected override CreateParams CreateParams {
        get {
            var cp = base.CreateParams;
            cp.ExStyle |= 0x08000000 | 0x00000080 | 0x00000008;
            return cp;
        }
    }

    protected override void WndProc(ref Message m) {
        if (m.Msg == WM_MOUSEACTIVATE) { m.Result = (IntPtr)MA_NOACTIVATE; return; }
        base.WndProc(ref m);
    }

    public void UpdateCaption(Rectangle hudBounds, string committed, string partial, string badge) {
        if (IsDisposed) return;
        _committed = committed ?? "";
        _partial = partial ?? "";
        _badge = string.IsNullOrWhiteSpace(badge) ? "LIVE" : badge;

        int targetW = Math.Max(480, Math.Min(680, hudBounds.Width + 70));
        int targetH = 56;
        if (Width != targetW || Height != targetH) {
            Size = new Size(targetW, targetH);
            var old = Region;
            using var path = DarkMenuRenderer.RoundedRect(new Rectangle(0, 0, Width, Height), 14);
            Region = new Region(path);
            old?.Dispose();
        }

        var area = Screen.FromRectangle(hudBounds).WorkingArea;
        int x = Math.Max(area.Left + 8, Math.Min(hudBounds.Left + (hudBounds.Width - Width) / 2, area.Right - Width - 8));
        int y = Math.Min(area.Bottom - Height - 8, hudBounds.Bottom + 6);
        Location = new Point(x, y);
        if (!Visible) Show();
        Invalidate();
    }

    public void UpdateBadge(string badge) {
        if (IsDisposed || string.IsNullOrWhiteSpace(badge)) return;
        _badge = badge;
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e) {
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        e.Graphics.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

        using (var bg = new SolidBrush(Color.FromArgb(16, 18, 24)))
        using (var border = new Pen(Color.FromArgb(140, 52, 211, 153), 1.2f))
        using (var path = DarkMenuRenderer.RoundedRect(new Rectangle(1, 1, Width - 3, Height - 3), 13)) {
            e.Graphics.FillPath(bg, path);
            e.Graphics.DrawPath(border, path);
        }

        using var badgeFont = new Font("Consolas", 7.6f, FontStyle.Bold);
        using var badgeBrush = new SolidBrush(Color.FromArgb(52, 211, 153));
        e.Graphics.DrawString(_badge, badgeFont, badgeBrush, 14, 7);

        string flatCommitted = _committed.Replace("\r\n", " ").Replace('\n', ' ').Replace('\r', ' ');
        string flatPartial = _partial.Replace("\r\n", " ").Replace('\n', ' ').Replace('\r', ' ');
        string combined = (flatCommitted.Length > 0 && flatPartial.Length > 0) ? $"{flatCommitted} {flatPartial}" : (flatCommitted.Length > 0 ? flatCommitted : flatPartial);
        if (combined.Length == 0) {
            using var waitFont = new Font("Segoe UI", 9.0f, FontStyle.Italic);
            using var waitBrush = new SolidBrush(Color.FromArgb(148, 163, 184));
            e.Graphics.DrawString("Listening...", waitFont, waitBrush, 14, 24);
            return;
        }

        // Keep the most recent ~110 characters visible so the active words never scroll off.
        const int maxChars = 110;
        string displayCommitted = flatCommitted;
        string displayPartial = flatPartial;
        if (combined.Length > maxChars) {
            if (displayPartial.Length >= maxChars) {
                displayCommitted = "";
                displayPartial = "…" + displayPartial.Substring(displayPartial.Length - (maxChars - 1)).TrimStart();
            } else {
                int keep = Math.Max(0, maxChars - displayPartial.Length);
                displayCommitted = keep > 3 && flatCommitted.Length > keep
                    ? "…" + flatCommitted.Substring(flatCommitted.Length - (keep - 1)).TrimStart()
                    : (keep <= 3 ? "" : flatCommitted);
            }
        }

        using var textFont = new Font("Segoe UI", 9.4f);
        using var partialFont = new Font("Segoe UI", 9.4f, FontStyle.Italic);
        using var committedBrush = new SolidBrush(Color.FromArgb(241, 245, 249));
        using var partialBrush = new SolidBrush(Color.FromArgb(110, 231, 183));

        float x = 14f;
        float y = 24f;
        float maxW = Width - 28f;
        if (displayCommitted.Length > 0) {
            e.Graphics.DrawString(displayCommitted, textFont, committedBrush, new RectangleF(x, y, maxW, 24f));
            var csz = e.Graphics.MeasureString(displayCommitted + " ", textFont, new PointF(x, y), StringFormat.GenericTypographic);
            x += Math.Min(maxW - 40f, csz.Width);
        }
        if (displayPartial.Length > 0 && x < Width - 24f) {
            e.Graphics.DrawString(displayPartial, partialFont, partialBrush, new RectangleF(x, y, Width - x - 14f, 24f));
        }
    }
}

public sealed class HudPill : Form {
    private const int WM_ENDSESSION = 0x0016;
    private const int WM_MOUSEACTIVATE = 0x0021;
    private const int MA_NOACTIVATE = 0x0003;

    private string _text = "";
    private Color _accent = Color.FromArgb(16, 185, 129);
    private float _meter = -1f;
    private string _modeBadge = "HINGLISH";
    private bool _hoverStats, _hoverMode, _hoverError, _clickable, _pinned;
    private Rectangle _textRect, _statsRect, _modeRect;
    private LocalTelemetrySnapshot? _snap;
    private readonly PrivacyStatsPopup _popup;
    private readonly LiveCaptionBar _caption;
    private readonly System.Windows.Forms.Timer _hoverWatch;

    public event EventHandler? ErrorOrActionClicked;
    public event EventHandler? CycleModeClicked;
    public event EventHandler? SessionEnding;

    public HudPill() {
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        StartPosition = FormStartPosition.Manual;
        DoubleBuffered = true;
        BackColor = Color.FromArgb(20, 22, 28);
        Size = new Size(490, 42);
        Opacity = 0.96;

        _popup = new PrivacyStatsPopup();
        _ = _popup.Handle;
        _caption = new LiveCaptionBar();
        _ = _caption.Handle;
        _hoverWatch = new System.Windows.Forms.Timer { Interval = 180 };
        _hoverWatch.Tick += (s, e) => {
            if (!_popup.Visible) { _hoverWatch.Stop(); return; }
            if (!_pinned && !IsPointerEngaged) { _hoverStats = false; _popup.Hide(); _hoverWatch.Stop(); Invalidate(); }
        };
    }

    protected override bool ShowWithoutActivation => true;

    protected override CreateParams CreateParams {
        get {
            var cp = base.CreateParams;
            cp.ExStyle |= 0x08000000 | 0x00000080 | 0x00000008;
            return cp;
        }
    }

    public bool IsPointerEngaged {
        get {
            if (IsDisposed || !Visible) return false;
            Point pt = Cursor.Position;
            if (Bounds.Contains(pt)) return true;
            if (_popup.Visible) {
                var bridge = Rectangle.Union(Bounds, _popup.Bounds);
                bridge.Inflate(6, 6);
                if (bridge.Contains(pt)) return true;
            }
            return false;
        }
    }

    protected override void WndProc(ref Message m) {
        if (m.Msg == WM_MOUSEACTIVATE) { m.Result = (IntPtr)MA_NOACTIVATE; return; }
        if (m.Msg == WM_ENDSESSION && m.WParam != IntPtr.Zero) SessionEnding?.Invoke(this, EventArgs.Empty);
        base.WndProc(ref m);
    }

    public void SetModeBadge(string badge) { _modeBadge = badge; if (!IsDisposed) Invalidate(); }
    public void SetClickable(bool clickable) { _clickable = clickable; if (!clickable) _hoverError = false; if (!IsDisposed) Invalidate(); }

    public void UpdateStats(LocalTelemetrySnapshot snap) {
        _snap = snap;
        if (_popup.Visible) _popup.ShowNear(RectangleToScreen(_statsRect), snap);
        if (!IsDisposed) Invalidate();
    }

    public void ShowStatus(string text, Color accent, float meter = -1f) {
        if (IsDisposed) return;
        _text = text;
        _accent = accent;
        _meter = meter;
        _clickable = false;
        _hoverError = false;

        const int modeW = 86, statsW = 88, meterW = 28, padRight = 8;
        using (var g = CreateGraphics())
        using (var f = new Font("Segoe UI Semibold", 9.5f)) {
            int textW = Math.Max(260, (int)Math.Ceiling(g.MeasureString(_text, f).Width) + 8);
            int w = 30 + textW + 6 + meterW + 8 + statsW + 8 + modeW + padRight;
            int h = 42;
            if (Width != w || Height != h) { Size = new Size(w, h); UpdateRegion(); }
            _textRect = new Rectangle(8, 4, 22 + textW, h - 8);
            _modeRect = new Rectangle(w - padRight - modeW, 8, modeW, h - 16);
            _statsRect = new Rectangle(_modeRect.Left - 8 - statsW, 7, statsW, h - 14);
        }

        var area = Screen.FromPoint(Cursor.Position).WorkingArea;
        Location = new Point(area.Left + (area.Width - Width) / 2, area.Top + 18);
        if (!Visible) { UpdateRegion(); Show(); }
        Invalidate();
    }

    public void UpdateLiveCaption(string committed, string partial, string badge = "LIVE") {
        if (IsDisposed || !Visible) return;
        _caption.UpdateCaption(Bounds, committed, partial, badge);
    }

    public void UpdateLiveCaptionBadge(string badge) {
        if (IsDisposed || !Visible || !_caption.Visible) return;
        _caption.UpdateBadge(badge);
    }

    public void HideLiveCaption() {
        if (!_caption.IsDisposed && _caption.Visible) _caption.Hide();
    }

    public new void Hide() {
        _pinned = false; _hoverStats = false; _hoverMode = false; _hoverError = false; _clickable = false;
        _hoverWatch.Stop();
        if (_popup.Visible) _popup.Hide();
        if (_caption.Visible) _caption.Hide();
        if (!IsDisposed) base.Hide();
    }

    public void ShowStatsCardNow(LocalTelemetrySnapshot snap) {
        _snap = snap;
        _pinned = true;
        _popup.ShowNear(RectangleToScreen(_statsRect), snap);
        _hoverWatch.Start();
    }

    protected override void OnMouseMove(MouseEventArgs e) {
        base.OnMouseMove(e);
        bool overStats = _statsRect.Contains(e.Location);
        bool overMode = _modeRect.Contains(e.Location);
        bool overErr = _clickable && _textRect.Contains(e.Location);
        if (overStats != _hoverStats || overMode != _hoverMode || overErr != _hoverError) {
            _hoverStats = overStats; _hoverMode = overMode; _hoverError = overErr;
            Cursor = (overStats || overMode || overErr) ? Cursors.Hand : Cursors.Default;
            if (overStats && _snap is not null) { _popup.ShowNear(RectangleToScreen(_statsRect), _snap); _hoverWatch.Start(); }
            else if (!overStats && !_pinned && _popup.Visible) { _hoverWatch.Start(); }
            Invalidate();
        }
    }

    protected override void OnMouseDown(MouseEventArgs e) {
        base.OnMouseDown(e);
        if (e.Button != MouseButtons.Left) return;
        if (_modeRect.Contains(e.Location)) CycleModeClicked?.Invoke(this, EventArgs.Empty);
        else if (_statsRect.Contains(e.Location) && _snap is not null) {
            if (_popup.Visible && _pinned) { _pinned = false; _popup.Hide(); }
            else { _pinned = true; _popup.ShowNear(RectangleToScreen(_statsRect), _snap); _hoverWatch.Start(); }
        } else if (_clickable && _textRect.Contains(e.Location)) {
            ErrorOrActionClicked?.Invoke(this, EventArgs.Empty);
        }
    }

    protected override void OnPaint(PaintEventArgs e) {
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        e.Graphics.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

        using (var bg = new SolidBrush(Color.FromArgb(20, 22, 28)))
        using (var border = new Pen(Color.FromArgb(190, _accent), 1.6f))
        using (var path = DarkMenuRenderer.RoundedRect(new Rectangle(1, 1, Width - 3, Height - 3), 19)) {
            e.Graphics.FillPath(bg, path);
            e.Graphics.DrawPath(border, path);
        }
        using (var dot = new SolidBrush(_accent)) e.Graphics.FillEllipse(dot, 13, (Height - 10) / 2, 10, 10);
        using (var f = new Font("Segoe UI Semibold", 9.5f))
        using (var txt = new SolidBrush(Color.FromArgb(242, 245, 250))) {
            e.Graphics.DrawString(_text, f, txt, 30, (Height - f.Height) / 2f - 0.5f);
        }

        if (_meter >= 0f) {
            int meterX = _statsRect.Left - 34;
            float[] w = { 0.45f, 0.85f, 1.0f, 0.75f, 0.4f };
            using var br = new SolidBrush(_accent);
            for (int i = 0; i < 5; i++) {
                int h = Math.Max(4, (int)Math.Round(4 + _meter * w[i] * 14));
                e.Graphics.FillRectangle(br, meterX + i * 5, (Height - h) / 2, 3, h);
            }
        }

        // Offline badge pill
        Color sBg = (_hoverStats || _pinned) ? Color.FromArgb(16, 78, 60) : Color.FromArgb(17, 36, 32);
        using (var sp = DarkMenuRenderer.RoundedRect(_statsRect, _statsRect.Height / 2))
        using (var sb = new SolidBrush(sBg))
        using (var spen = new Pen(Color.FromArgb(52, 211, 153), 1.1f))
        using (var mf = new Font("Consolas", 8.1f, FontStyle.Bold))
        using (var mb = new SolidBrush(Color.FromArgb(167, 243, 208))) {
            e.Graphics.FillPath(sb, sp);
            e.Graphics.DrawPath(spen, sp);
            string label = _snap is { LastInferenceMs: > 0 } ? $"OFF · {_snap.LastInferenceMs}ms" : "OFFLINE";
            var sz = e.Graphics.MeasureString(label, mf);
            e.Graphics.DrawString(label, mf, mb, _statsRect.Left + (_statsRect.Width - sz.Width) / 2f, _statsRect.Top + (_statsRect.Height - sz.Height) / 2f);
        }

        // Language mode pill
        Color mBg = _hoverMode ? Color.FromArgb(51, 65, 85) : Color.FromArgb(30, 38, 52);
        using (var mp = DarkMenuRenderer.RoundedRect(_modeRect, _modeRect.Height / 2))
        using (var mb = new SolidBrush(mBg))
        using (var mpen = new Pen(Color.FromArgb(100, 116, 139), 1.1f))
        using (var bf = new Font("Segoe UI Semibold", 8.0f))
        using (var tb = new SolidBrush(Color.FromArgb(226, 232, 240))) {
            e.Graphics.FillPath(mb, mp);
            e.Graphics.DrawPath(mpen, mp);
            var sz = e.Graphics.MeasureString(_modeBadge, bf);
            e.Graphics.DrawString(_modeBadge, bf, tb, _modeRect.Left + (_modeRect.Width - sz.Width) / 2f, _modeRect.Top + (_modeRect.Height - sz.Height) / 2f - 0.5f);
        }
    }

    private void UpdateRegion() {
        var old = Region;
        using var path = DarkMenuRenderer.RoundedRect(new Rectangle(0, 0, Width, Height), 21);
        Region = new Region(path);
        old?.Dispose();
    }

    protected override void Dispose(bool disposing) {
        if (disposing) {
            _hoverWatch.Stop();
            _hoverWatch.Dispose();
            if (!_popup.IsDisposed) { _popup.Close(); _popup.Dispose(); }
            if (!_caption.IsDisposed) { _caption.Close(); _caption.Dispose(); }
        }
        base.Dispose(disposing);
    }
}
