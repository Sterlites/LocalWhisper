using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace LocalWhisper.App.UI;

public sealed class DarkMenuColorTable : ProfessionalColorTable {
    private static readonly Color Bg = Color.FromArgb(24, 26, 32);
    private static readonly Color Border = Color.FromArgb(46, 54, 70);
    private static readonly Color Hover = Color.FromArgb(40, 49, 66);

    public override Color ToolStripDropDownBackground => Bg;
    public override Color MenuBorder => Border;
    public override Color MenuItemBorder => Color.Transparent;
    public override Color MenuItemSelected => Hover;
    public override Color MenuItemSelectedGradientBegin => Hover;
    public override Color MenuItemSelectedGradientEnd => Hover;
    public override Color ImageMarginGradientBegin => Bg;
    public override Color ImageMarginGradientMiddle => Bg;
    public override Color ImageMarginGradientEnd => Bg;
    public override Color SeparatorDark => Color.FromArgb(40, 46, 60);
    public override Color SeparatorLight => Color.Transparent;
    public override Color CheckBackground => Color.Transparent;
    public override Color CheckPressedBackground => Color.Transparent;
    public override Color CheckSelectedBackground => Color.Transparent;
}

public sealed class DarkMenuRenderer : ToolStripProfessionalRenderer {
    public DarkMenuRenderer() : base(new DarkMenuColorTable()) { RoundedEdges = true; }

    protected override void OnRenderToolStripBorder(ToolStripRenderEventArgs e) {
        var r = new Rectangle(0, 0, e.ToolStrip.Width - 1, e.ToolStrip.Height - 1);
        using var pen = new Pen(Color.FromArgb(48, 56, 74), 1f);
        e.Graphics.DrawRectangle(pen, r);
    }

    protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs e) {
        if (!e.Item.Selected || !e.Item.Enabled) return;
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        var r = new Rectangle(5, 1, e.Item.Width - 10, e.Item.Height - 2);
        using var br = new SolidBrush(Color.FromArgb(40, 50, 68));
        using var gp = RoundedRect(r, 8);
        e.Graphics.FillPath(br, gp);
    }

    protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e) {
        e.TextColor = !e.Item.Enabled
            ? Color.FromArgb(120, 134, 156)
            : (e.Item.Selected ? Color.FromArgb(248, 250, 252) : Color.FromArgb(226, 232, 240));
        base.OnRenderItemText(e);
    }

    protected override void OnRenderItemCheck(ToolStripItemImageRenderEventArgs e) {
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        var r = e.ImageRectangle;
        int cx = r.Left + r.Width / 2;
        int cy = r.Top + r.Height / 2;
        using var pen = new Pen(Color.FromArgb(52, 211, 153), 2f) {
            StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round
        };
        e.Graphics.DrawLines(pen, new[] {
            new Point(cx - 4, cy),
            new Point(cx - 1, cy + 3),
            new Point(cx + 5, cy - 4)
        });
    }

    protected override void OnRenderArrow(ToolStripArrowRenderEventArgs e) {
        e.ArrowColor = (e.Item?.Selected ?? false) ? Color.FromArgb(248, 250, 252) : Color.FromArgb(148, 163, 184);
        base.OnRenderArrow(e);
    }

    protected override void OnRenderSeparator(ToolStripSeparatorRenderEventArgs e) {
        int y = e.Item.Height / 2;
        using var pen = new Pen(Color.FromArgb(42, 49, 64), 1f);
        e.Graphics.DrawLine(pen, 10, y, e.Item.Width - 10, y);
    }

    public static GraphicsPath RoundedRect(Rectangle rect, int radius) {
        int r = System.Math.Max(1, System.Math.Min(radius, System.Math.Min(rect.Width / 2, rect.Height / 2)));
        int d = r * 2;
        var p = new GraphicsPath();
        p.AddArc(rect.X, rect.Y, d, d, 180, 90);
        p.AddArc(rect.Right - d, rect.Y, d, d, 270, 90);
        p.AddArc(rect.Right - d, rect.Bottom - d, d, d, 0, 90);
        p.AddArc(rect.X, rect.Bottom - d, d, d, 90, 90);
        p.CloseFigure();
        return p;
    }
}
