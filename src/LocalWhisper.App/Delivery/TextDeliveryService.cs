using System;
using System.Collections.Specialized;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace LocalWhisper.App.Delivery;

/// <summary>
/// Instant Ghost Paste (Ctrl+V) with Terminal Guard, Focus Guard, clipboard save/restore,
/// and strict cloud-clipboard blocking (CanUploadToCloudClipboard = 0).
/// </summary>
public sealed class TextDeliveryService {
    private const byte VK_CONTROL = 0x11, VK_SHIFT = 0x10, VK_V = 0x56, VK_RETURN = 0x0D, VK_LWIN = 0x5B, VK_RWIN = 0x5C;
    private const uint INPUT_KEYBOARD = 1, KEYEVENTF_KEYUP = 0x0002, KEYEVENTF_UNICODE = 0x0004;

    [StructLayout(LayoutKind.Sequential)] private struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public UIntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] private struct KEYBDINPUT { public ushort wVk, wScan; public uint dwFlags, time; public UIntPtr dwExtraInfo; }
    [StructLayout(LayoutKind.Sequential)] private struct HARDWAREINPUT { public uint uMsg; public ushort wParamL, wParamH; }
    [StructLayout(LayoutKind.Explicit)] private struct InputUnion { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; [FieldOffset(0)] public HARDWAREINPUT hi; }
    [StructLayout(LayoutKind.Sequential)] private struct INPUT { public uint type; public InputUnion u; }

    [DllImport("user32.dll")] private static extern short GetAsyncKeyState(int vKey);
    [DllImport("user32.dll", SetLastError = true)] private static extern uint SendInput(uint nInputs, INPUT[] pInputs, int cbSize);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    private long _pasteGeneration;

    public static bool TrySetLocalClipboardText(string text, bool includeInWinVHistory) {
        try {
            using var msHist = new MemoryStream(BitConverter.GetBytes(includeInWinVHistory ? 1 : 0));
            using var msCloud = new MemoryStream(BitConverter.GetBytes(0)); // NEVER upload to cloud clipboard.
            using var msMon = new MemoryStream(new byte[] { 1 });
            var data = new DataObject();
            data.SetText(text, TextDataFormat.UnicodeText);
            data.SetData("CanIncludeInClipboardHistory", msHist);
            data.SetData("CanUploadToCloudClipboard", msCloud);
            if (!includeInWinVHistory) data.SetData("ExcludeClipboardContentFromMonitorProcessing", msMon);
            Clipboard.SetDataObject(data, true);
            return true;
        } catch {
            return false;
        }
    }

    public async Task<string?> DeliverAsync(
        string text,
        bool useGhostPaste,
        bool forceClipboardPaste,
        string? verbatimForWinV,
        IntPtr targetHwnd,
        uint normalVk,
        uint promptVk) {
        for (int i = 0; i < 20; i++) {
            bool busy = ((GetAsyncKeyState(VK_LWIN) & 0x8000) != 0) ||
                        ((GetAsyncKeyState(VK_RWIN) & 0x8000) != 0) ||
                        ((GetAsyncKeyState(VK_SHIFT) & 0x8000) != 0) ||
                        ((GetAsyncKeyState((int)normalVk) & 0x8000) != 0) ||
                        (promptVk != 0 && (GetAsyncKeyState((int)promptVk) & 0x8000) != 0);
            if (!busy) break;
            await Task.Delay(15).ConfigureAwait(true);
        }

        IntPtr curHwnd = GetForegroundWindow();
        bool focusChanged = targetHwnd != IntPtr.Zero && curHwnd != IntPtr.Zero && curHwnd != targetHwnd;
        bool terminalHazard = (forceClipboardPaste || text.IndexOf('\n') >= 0) && IsTerminalWindow(curHwnd);

        if (focusChanged || terminalHazard) {
            if (!string.IsNullOrWhiteSpace(verbatimForWinV)) {
                for (int j = 0; j < 4; j++) {
                    if (TrySetLocalClipboardText(verbatimForWinV, true)) break;
                    await Task.Delay(25).ConfigureAwait(true);
                }
                await Task.Delay(140).ConfigureAwait(true);
            }
            for (int i = 0; i < 6; i++) {
                if (TrySetLocalClipboardText(text, true)) break;
                await Task.Delay(15).ConfigureAwait(true);
            }
            return focusChanged ? "Focus changed - copied (Ctrl+V)" : "Terminal guard - copied (Ctrl+V)";
        }

        if (useGhostPaste || forceClipboardPaste) {
            string? prevText = null;
            Bitmap? prevBitmap = null;
            StringCollection? prevFiles = null;
            try {
                if (Clipboard.ContainsText()) prevText = Clipboard.GetText();
                else if (Clipboard.ContainsImage()) {
                    using var img = Clipboard.GetImage();
                    if (img is not null) prevBitmap = new Bitmap(img);
                } else if (Clipboard.ContainsFileDropList()) {
                    prevFiles = Clipboard.GetFileDropList();
                }
            } catch { }

            bool copied = false;
            for (int i = 0; i < 6; i++) {
                if (TrySetLocalClipboardText(text, false)) { copied = true; break; }
                await Task.Delay(15).ConfigureAwait(true);
            }

            if (copied) {
                await Task.Delay(15).ConfigureAwait(true);
                SendKeyEvent(VK_CONTROL, false);
                await Task.Delay(10).ConfigureAwait(true);
                SendVirtualKeyTap(VK_V);
                await Task.Delay(10).ConfigureAwait(true);
                SendKeyEvent(VK_CONTROL, true);
                long gen = ++_pasteGeneration;
                if (prevText is not null || prevBitmap is not null || prevFiles is not null || !string.IsNullOrWhiteSpace(verbatimForWinV)) {
                    _ = RestoreClipboardDelayedAsync(gen, text, verbatimForWinV, prevText, prevBitmap, prevFiles);
                }
                return null;
            }
            prevBitmap?.Dispose();
            if (forceClipboardPaste) return "Clipboard busy";
        }

        string norm = text.Replace("\r\n", "\n").Replace('\r', '\n');
        for (int i = 0; i < norm.Length; i++) {
            char ch = norm[i];
            if (ch == '\n') SendVirtualKeyTap(VK_RETURN);
            else if (char.IsHighSurrogate(ch) && i + 1 < norm.Length && char.IsLowSurrogate(norm[i + 1])) {
                SendUnicodeUnit(ch);
                SendUnicodeUnit(norm[++i]);
            } else {
                SendUnicodeUnit(ch);
            }
            if ((i & 15) == 15) await Task.Delay(3).ConfigureAwait(true);
        }
        return null;
    }

    /// <summary>
    /// Types finalized live-streaming `commit` text directly into the original focused window
    /// without modifying the user's clipboard. Silently refuses if window focus changed.
    /// </summary>
    public async Task<bool> TypeCommittedChunkAsync(string text, IntPtr targetHwnd) {
        if (string.IsNullOrEmpty(text)) return false;
        IntPtr curHwnd = GetForegroundWindow();
        if (targetHwnd != IntPtr.Zero && curHwnd != IntPtr.Zero && curHwnd != targetHwnd) {
            return false; // Focus guard: never type into a different app mid-dictation.
        }

        string norm = text.Replace("\r\n", "\n").Replace('\r', '\n');
        for (int i = 0; i < norm.Length; i++) {
            char ch = norm[i];
            if (ch == '\n') SendVirtualKeyTap(VK_RETURN);
            else if (char.IsHighSurrogate(ch) && i + 1 < norm.Length && char.IsLowSurrogate(norm[i + 1])) {
                SendUnicodeUnit(ch);
                SendUnicodeUnit(norm[++i]);
            } else {
                SendUnicodeUnit(ch);
            }
            if ((i & 15) == 15) await Task.Delay(2).ConfigureAwait(true);
        }
        return true;
    }

    private async Task RestoreClipboardDelayedAsync(long gen, string pastedText, string? verbatimForWinV, string? prevText, Bitmap? prevBitmap, StringCollection? prevFiles) {
        try {
            await Task.Delay(280).ConfigureAwait(true);
            if (gen != _pasteGeneration) return;
            try {
                if (!Clipboard.ContainsText() || !string.Equals(Clipboard.GetText(), pastedText, StringComparison.Ordinal)) return;
            } catch { return; }

            if (!string.IsNullOrWhiteSpace(verbatimForWinV)) {
                for (int j = 0; j < 4; j++) {
                    if (TrySetLocalClipboardText(verbatimForWinV, true)) break;
                    await Task.Delay(25).ConfigureAwait(true);
                }
                await Task.Delay(140).ConfigureAwait(true);
                if (gen != _pasteGeneration) return;
            }

            if (prevText is not null || prevBitmap is not null || prevFiles is not null) {
                for (int i = 0; i < 5; i++) {
                    try {
                        using var msHist = new MemoryStream(BitConverter.GetBytes(0));
                        using var msCloud = new MemoryStream(BitConverter.GetBytes(0));
                        using var msMon = new MemoryStream(new byte[] { 1 });
                        var data = new DataObject();
                        if (prevText is not null) data.SetText(prevText, TextDataFormat.UnicodeText);
                        else if (prevBitmap is not null) data.SetImage(prevBitmap);
                        else if (prevFiles is { Count: > 0 }) data.SetFileDropList(prevFiles);
                        data.SetData("CanIncludeInClipboardHistory", msHist);
                        data.SetData("CanUploadToCloudClipboard", msCloud);
                        data.SetData("ExcludeClipboardContentFromMonitorProcessing", msMon);
                        Clipboard.SetDataObject(data, true);
                        break;
                    } catch {
                        await Task.Delay(30).ConfigureAwait(true);
                    }
                }
            }
        } finally {
            prevBitmap?.Dispose();
        }
    }

    private static bool IsTerminalWindow(IntPtr hwnd) {
        if (hwnd == IntPtr.Zero) return false;
        try {
            GetWindowThreadProcessId(hwnd, out uint pid);
            if (pid == 0) return false;
            using var proc = Process.GetProcessById((int)pid);
            string name = (proc.ProcessName ?? "").ToLowerInvariant();
            return name is "windowsterminal" or "wt" or "pwsh" or "powershell" or "cmd" or "conhost" or
                   "mintty" or "putty" or "alacritty" or "wezterm-gui" or "tabby" or "kitty" or "hyper";
        } catch { return false; }
    }

    private static void SendUnicodeUnit(char ch) {
        var inputs = new INPUT[2];
        inputs[0].type = INPUT_KEYBOARD;
        inputs[0].u.ki = new KEYBDINPUT { wVk = 0, wScan = ch, dwFlags = KEYEVENTF_UNICODE };
        inputs[1].type = INPUT_KEYBOARD;
        inputs[1].u.ki = new KEYBDINPUT { wVk = 0, wScan = ch, dwFlags = KEYEVENTF_UNICODE | KEYEVENTF_KEYUP };
        SendInput(2, inputs, Marshal.SizeOf<INPUT>());
    }

    private static void SendKeyEvent(ushort vk, bool keyUp) {
        var inputs = new INPUT[1];
        inputs[0].type = INPUT_KEYBOARD;
        inputs[0].u.ki = new KEYBDINPUT { wVk = vk, dwFlags = keyUp ? KEYEVENTF_KEYUP : 0 };
        SendInput(1, inputs, Marshal.SizeOf<INPUT>());
    }

    private static void SendVirtualKeyTap(ushort vk) {
        var inputs = new INPUT[2];
        inputs[0].type = INPUT_KEYBOARD;
        inputs[0].u.ki = new KEYBDINPUT { wVk = vk };
        inputs[1].type = INPUT_KEYBOARD;
        inputs[1].u.ki = new KEYBDINPUT { wVk = vk, dwFlags = KEYEVENTF_KEYUP };
        SendInput(2, inputs, Marshal.SizeOf<INPUT>());
    }
}
