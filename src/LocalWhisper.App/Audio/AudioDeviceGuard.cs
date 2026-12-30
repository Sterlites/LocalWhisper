using System;
using System.Runtime.InteropServices;

namespace LocalWhisper.App.Audio;

/// <summary>
/// Selects a real hardware 16 kHz mono microphone, blocking virtual/loopback mics
/// and deprioritizing Bluetooth hands-free headset profiles.
/// </summary>
public static class AudioDeviceGuard {
    public static Action<string>? Logger;
    private static string _lastLogged = "";

    private static readonly string[] VirtualBlocklist = {
        "voicemod", "virtual", "vb-audio", "cable ", "stereo mix",
        "wave link", "krisp", "rtx voice", "broadcast", "sonar", "scream"
    };

    private static readonly string[] BluetoothHeadsetHints = {
        "hands-free", "headset (", "headset ", "airpods", "buds", "bluetooth"
    };

    private static readonly string[] HardwarePreferred = {
        "microphone array", "intel", "realtek", "usb", "yeti",
        "shure", "rode", "fifine", "hyperx", "samson", "elgato", "microphone"
    };

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode, Pack = 1)]
    private struct WAVEINCAPS {
        public ushort wMid, wPid;
        public uint vDriverVersion;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)]
        public string szPname;
        public uint dwFormats;
        public ushort wChannels, wReserved1;
    }

    [StructLayout(LayoutKind.Sequential, Pack = 1)]
    private struct WAVEFORMATEX {
        public ushort wFormatTag, nChannels;
        public uint nSamplesPerSec, nAvgBytesPerSec;
        public ushort nBlockAlign, wBitsPerSample, cbSize;
    }

    [DllImport("winmm.dll", CharSet = CharSet.Unicode)] private static extern uint waveInGetNumDevs();
    [DllImport("winmm.dll", CharSet = CharSet.Unicode)] private static extern uint waveInGetDevCaps(uint uDeviceID, out WAVEINCAPS pwic, uint cbwic);
    [DllImport("winmm.dll")] private static extern uint waveInOpen(out IntPtr hWaveIn, uint uDeviceID, ref WAVEFORMATEX lpFormat, IntPtr dwCallback, IntPtr dwInstance, uint fdwOpen);
    [DllImport("winmm.dll")] private static extern uint waveInClose(IntPtr hWaveIn);

    private static bool IsVirtualOrBlocked(string name) {
        if (string.IsNullOrWhiteSpace(name)) return true;
        string lower = name.ToLowerInvariant();
        foreach (string b in VirtualBlocklist) if (lower.Contains(b, StringComparison.Ordinal)) return true;
        return false;
    }

    private static bool IsBluetoothHeadset(string name) {
        string lower = (name ?? "").ToLowerInvariant();
        foreach (string h in BluetoothHeadsetHints) if (lower.Contains(h, StringComparison.Ordinal)) return true;
        return false;
    }

    private static int ScoreDeviceName(string name) {
        if (IsBluetoothHeadset(name)) return 50;
        string lower = name.ToLowerInvariant();
        int score = 300;
        if (lower.Contains("microphone array", StringComparison.Ordinal)) score += 40;
        foreach (string p in HardwarePreferred) if (lower.Contains(p, StringComparison.Ordinal)) score += 20;
        return score;
    }

    private static bool ProbeOpen16kMono(uint id) {
        try {
            var fmt = new WAVEFORMATEX {
                wFormatTag = 1, nChannels = 1, nSamplesPerSec = 16000,
                wBitsPerSample = 16, nBlockAlign = 2, nAvgBytesPerSec = 32000, cbSize = 0
            };
            uint rc = waveInOpen(out IntPtr h, id, ref fmt, IntPtr.Zero, IntPtr.Zero, 0);
            if (rc == 0 && h != IntPtr.Zero) { waveInClose(h); return true; }
            return false;
        } catch { return false; }
    }

    private static void LogOnce(string msg) {
        if (msg == _lastLogged) return;
        _lastLogged = msg;
        try { Logger?.Invoke(msg); } catch { }
    }

    public static string DescribeSelectedMic() {
        uint id = ResolveHardwareMicIdUint();
        if (id == uint.MaxValue) return "WAVE_MAPPER";
        if (waveInGetDevCaps(id, out var caps, (uint)Marshal.SizeOf<WAVEINCAPS>()) == 0) {
            return $"[{id}] {(caps.szPname ?? "").Trim()}";
        }
        return $"[{id}]";
    }

    public static uint ResolveHardwareMicIdUint() {
        try {
            uint count = waveInGetNumDevs();
            uint capSz = (uint)Marshal.SizeOf<WAVEINCAPS>();
            int bestScore = -1;
            uint bestId = uint.MaxValue;
            string bestName = "";

            for (uint i = 0; i < count; i++) {
                if (waveInGetDevCaps(i, out var caps, capSz) != 0) continue;
                string name = (caps.szPname ?? "").Trim();
                if (IsVirtualOrBlocked(name)) continue;

                int score = ScoreDeviceName(name);
                if (ProbeOpen16kMono(i)) score += 500;
                if (score > bestScore) { bestScore = score; bestId = i; bestName = name; }
            }

            if (bestId != uint.MaxValue) {
                LogOnce($"MIC_SELECTED id={bestId} name={bestName} probed={bestScore >= 500}");
                return bestId;
            }
            LogOnce("MIC_FALLBACK id=WAVE_MAPPER");
        } catch (Exception ex) {
            LogOnce("MIC_ERR " + ex.Message);
        }
        return uint.MaxValue;
    }
}
