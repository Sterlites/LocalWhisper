using System;
using System.Globalization;

namespace LocalWhisper.Core.Config;

public sealed class HotkeySpec {
    public string Raw { get; set; } = "";
    public bool Valid { get; set; }
    public bool NeedWin { get; set; }
    public bool NeedCtrl { get; set; }
    public bool NeedAlt { get; set; }
    public bool NeedShift { get; set; }
    public uint VkCode { get; set; }
    public string Error { get; set; } = "";

    public static HotkeySpec Parse(string? text) {
        var spec = new HotkeySpec { Raw = text ?? "" };
        if (string.IsNullOrWhiteSpace(text)) {
            spec.Error = "Empty hotkey";
            return spec;
        }

        uint vk = 0;
        foreach (string rawPart in text.Split('+')) {
            string p = rawPart.Trim();
            if (p.Length == 0) continue;
            string u = p.ToUpperInvariant();
            if (u is "WIN" or "LWIN" or "RWIN" or "WINDOWS") spec.NeedWin = true;
            else if (u is "CTRL" or "CONTROL") spec.NeedCtrl = true;
            else if (u is "ALT" or "MENU") spec.NeedAlt = true;
            else if (u == "SHIFT") spec.NeedShift = true;
            else {
                if (vk != 0) { spec.Error = "Multiple keys"; return spec; }
                vk = ParseKeyVk(u);
                if (vk == 0) { spec.Error = $"Unknown key '{p}'"; return spec; }
            }
        }

        if (vk == 0 || (!spec.NeedWin && !spec.NeedCtrl && !spec.NeedAlt && !spec.NeedShift)) {
            spec.Error = "Hotkey requires a modifier and a key";
            return spec;
        }

        spec.VkCode = vk;
        spec.Valid = true;
        return spec;
    }

    private static uint ParseKeyVk(string u) {
        if (u.Length == 1 && ((u[0] >= 'A' && u[0] <= 'Z') || (u[0] >= '0' && u[0] <= '9'))) return u[0];
        if (u.Length >= 2 && u[0] == 'F' &&
            int.TryParse(u.Substring(1), NumberStyles.Integer, CultureInfo.InvariantCulture, out int n) &&
            n >= 1 && n <= 24) {
            return (uint)(0x6F + n);
        }
        return u switch {
            "SPACE" => 0x20,
            "TAB" => 0x09,
            "ENTER" or "RETURN" => 0x0D,
            _ => 0
        };
    }

    public bool SameBindingAs(HotkeySpec? o) =>
        o is not null && Valid && o.Valid && VkCode == o.VkCode &&
        NeedWin == o.NeedWin && NeedCtrl == o.NeedCtrl &&
        NeedAlt == o.NeedAlt && NeedShift == o.NeedShift;

    public bool ModifiersMatch(bool win, bool ctrl, bool alt, bool shift) =>
        win == NeedWin && ctrl == NeedCtrl && alt == NeedAlt && shift == NeedShift;
}
