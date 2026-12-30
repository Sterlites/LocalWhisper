using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

namespace LocalWhisper.App.Audio;

public sealed class CaptureResult {
    public float[] Pcm16kMono { get; init; } = Array.Empty<float>();
    public byte[] WavBytes { get; init; } = Array.Empty<byte>();
    public double AudioSec { get; init; }
    public double RawPeakDb { get; init; }
    public double AppliedGain { get; init; }
    public long OpenMs { get; init; }
    public int PreRollMs { get; init; }
}

/// <summary>
/// Always-warm 16 kHz mono WAV recorder with configurable pre-roll ring buffer,
/// high-pass filter, soft-limiter gain normalization, and float32 PCM export for TinyASR.
/// </summary>
public sealed class WaveRecorder : IDisposable {
    private const uint CALLBACK_EVENT = 0x00050000u;
    private const uint WHDR_DONE = 0x00000001u;
    private const int SAMPLE_RATE = 16000;
    private const int BUF_BYTES = 640; // 20 ms at 16 kHz, 16-bit mono
    private const int BUF_COUNT = 8;

    [StructLayout(LayoutKind.Sequential, Pack = 1)]
    private struct WAVEFORMATEX {
        public ushort wFormatTag, nChannels;
        public uint nSamplesPerSec, nAvgBytesPerSec;
        public ushort nBlockAlign, wBitsPerSample, cbSize;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct WAVEHDR {
        public IntPtr lpData;
        public uint dwBufferLength, dwBytesRecorded;
        public IntPtr dwUser;
        public uint dwFlags, dwLoops;
        public IntPtr lpNext, reserved;
    }

    [DllImport("winmm.dll")] private static extern uint waveInOpen(out IntPtr hwi, uint uDeviceID, ref WAVEFORMATEX pwfx, IntPtr dwCallback, IntPtr dwInstance, uint fdwOpen);
    [DllImport("winmm.dll")] private static extern uint waveInPrepareHeader(IntPtr hwi, IntPtr pwh, uint cbwh);
    [DllImport("winmm.dll")] private static extern uint waveInUnprepareHeader(IntPtr hwi, IntPtr pwh, uint cbwh);
    [DllImport("winmm.dll")] private static extern uint waveInAddBuffer(IntPtr hwi, IntPtr pwh, uint cbwh);
    [DllImport("winmm.dll")] private static extern uint waveInStart(IntPtr hwi);
    [DllImport("winmm.dll")] private static extern uint waveInStop(IntPtr hwi);
    [DllImport("winmm.dll")] private static extern uint waveInReset(IntPtr hwi);
    [DllImport("winmm.dll")] private static extern uint waveInClose(IntPtr hwi);

    private readonly object _lock = new();
    private readonly byte[] _preRoll;
    private int _preRollPos, _preRollLen, _lastPreRollMs;
    private IntPtr _hWaveIn = IntPtr.Zero;
    private IntPtr[]? _bufPtrs, _hdrPtrs;
    private AutoResetEvent? _waitEvent;
    private Thread? _worker;
    private MemoryStream? _pcmStream;
    private volatile bool _capturing, _recording, _keepWarm;
    private float _level;
    private long _lastOpenMs;

    public float AudioLevel => _level;
    public bool KeepWarm => _keepWarm;
    public event Action<float[]>? LiveAudioChunkAvailable;

    public WaveRecorder(int preRollMs = 350) {
        int clamped = Math.Clamp(preRollMs, 100, 1000);
        _preRoll = new byte[clamped * 32]; // 32 bytes/ms at 16kHz 16-bit mono
    }

    public void SetKeepWarm(bool enabled) {
        _keepWarm = enabled;
        if (enabled && !_capturing) OpenDevice();
        else if (!enabled && !_recording && _capturing) CloseDevice();
    }

    public void StartRecording() {
        long openMs = 0;
        if (!_capturing) {
            var sw = Stopwatch.StartNew();
            OpenDevice();
            sw.Stop();
            openMs = sw.ElapsedMilliseconds;
        }
        lock (_lock) {
            _lastOpenMs = openMs;
            _pcmStream = new MemoryStream(65536);
            int copied = 0;
            if (_keepWarm && _preRollLen > 0) {
                int start = (_preRollPos - _preRollLen + _preRoll.Length) % _preRoll.Length;
                int first = Math.Min(_preRollLen, _preRoll.Length - start);
                _pcmStream.Write(_preRoll, start, first);
                if (first < _preRollLen) _pcmStream.Write(_preRoll, 0, _preRollLen - first);
                copied = _preRollLen;
            }
            _lastPreRollMs = (int)Math.Round(copied / 32.0);
            _recording = true;
        }
    }

    public CaptureResult? StopRecording() {
        Thread.Sleep(65);
        if (!_keepWarm) CloseDevice();
        byte[] pcm;
        long openMs;
        int preRollMs;
        lock (_lock) {
            _recording = false;
            pcm = _pcmStream?.ToArray() ?? Array.Empty<byte>();
            _pcmStream = null;
            _preRollLen = 0;
            _preRollPos = 0;
            openMs = _lastOpenMs;
            preRollMs = _lastPreRollMs;
        }
        _level = 0f;
        if (pcm.Length < 640) return null;
        return ConditionAudio(pcm, openMs, preRollMs);
    }

    public void CancelRecording() {
        lock (_lock) {
            _recording = false;
            _pcmStream = null;
            _preRollLen = 0;
            _preRollPos = 0;
        }
        _level = 0f;
        if (!_keepWarm && _capturing) CloseDevice();
    }

    private void OpenDevice() {
        var fmt = new WAVEFORMATEX {
            wFormatTag = 1, nChannels = 1, nSamplesPerSec = SAMPLE_RATE,
            nAvgBytesPerSec = SAMPLE_RATE * 2, nBlockAlign = 2, wBitsPerSample = 16, cbSize = 0
        };
        _waitEvent = new AutoResetEvent(false);
        uint rc = waveInOpen(out _hWaveIn, AudioDeviceGuard.ResolveHardwareMicIdUint(), ref fmt,
            _waitEvent.SafeWaitHandle.DangerousGetHandle(), IntPtr.Zero, CALLBACK_EVENT);
        if (rc != 0) {
            _waitEvent.Dispose();
            _waitEvent = null;
            throw new InvalidOperationException($"Mic open failed (waveIn {rc}).");
        }

        int hdrSize = Marshal.SizeOf<WAVEHDR>();
        _bufPtrs = new IntPtr[BUF_COUNT];
        _hdrPtrs = new IntPtr[BUF_COUNT];
        for (int i = 0; i < BUF_COUNT; i++) {
            _bufPtrs[i] = Marshal.AllocHGlobal(BUF_BYTES);
            _hdrPtrs[i] = Marshal.AllocHGlobal(hdrSize);
            Marshal.StructureToPtr(new WAVEHDR { lpData = _bufPtrs[i], dwBufferLength = BUF_BYTES }, _hdrPtrs[i], false);
            waveInPrepareHeader(_hWaveIn, _hdrPtrs[i], (uint)hdrSize);
            waveInAddBuffer(_hWaveIn, _hdrPtrs[i], (uint)hdrSize);
        }

        _capturing = true;
        _worker = new Thread(CaptureLoop) { IsBackground = true, Priority = ThreadPriority.AboveNormal };
        _worker.Start();
        rc = waveInStart(_hWaveIn);
        if (rc != 0) {
            CloseDevice();
            throw new InvalidOperationException($"Mic start failed (waveIn {rc}).");
        }
    }

    private void CaptureLoop() {
        byte[] tmp = new byte[BUF_BYTES];
        int hdrSize = Marshal.SizeOf<WAVEHDR>();
        while (_capturing) {
            _waitEvent?.WaitOne(25);
            DrainBuffers(tmp, hdrSize, _capturing);
        }
    }

    private void DrainBuffers(byte[] tmp, int hdrSize, bool requeue) {
        if (_hdrPtrs is null || _bufPtrs is null || _hWaveIn == IntPtr.Zero) return;
        for (int i = 0; i < BUF_COUNT; i++) {
            var h = Marshal.PtrToStructure<WAVEHDR>(_hdrPtrs[i]);
            if ((h.dwFlags & WHDR_DONE) == 0) continue;
            int recorded = (int)Math.Min(h.dwBytesRecorded, (uint)BUF_BYTES);
            if (recorded > 0) {
                Marshal.Copy(_bufPtrs[i], tmp, 0, recorded);
                ProcessChunk(tmp, recorded);
            }
            if (requeue) {
                waveInUnprepareHeader(_hWaveIn, _hdrPtrs[i], (uint)hdrSize);
                h.dwFlags = 0;
                h.dwBytesRecorded = 0;
                Marshal.StructureToPtr(h, _hdrPtrs[i], false);
                waveInPrepareHeader(_hWaveIn, _hdrPtrs[i], (uint)hdrSize);
                waveInAddBuffer(_hWaveIn, _hdrPtrs[i], (uint)hdrSize);
            }
        }
    }

    private void ProcessChunk(byte[] data, int count) {
        double sum = 0;
        for (int i = 0; i + 1 < count; i += 2) {
            short s = (short)(data[i] | (data[i + 1] << 8));
            sum += (double)s * s;
        }
        _level = Math.Min(1f, (float)(Math.Sqrt(sum / Math.Max(1, count / 2)) / 32768.0) * 7f);

        bool emitLive = false;
        lock (_lock) {
            if (_recording && _pcmStream is not null) {
                _pcmStream.Write(data, 0, count);
                emitLive = LiveAudioChunkAvailable is not null;
            } else if (_keepWarm) {
                int offset = 0;
                while (offset < count) {
                    int chunk = Math.Min(count - offset, _preRoll.Length - _preRollPos);
                    Buffer.BlockCopy(data, offset, _preRoll, _preRollPos, chunk);
                    _preRollPos = (_preRollPos + chunk) % _preRoll.Length;
                    _preRollLen = Math.Min(_preRoll.Length, _preRollLen + chunk);
                    offset += chunk;
                }
            }
        }

        if (emitLive) {
            int sampleCount = count / 2;
            if (sampleCount > 0) {
                float[] pcmF = new float[sampleCount];
                for (int i = 0; i < sampleCount; i++) {
                    pcmF[i] = ((short)(data[i * 2] | (data[i * 2 + 1] << 8))) / 32768f;
                }
                LiveAudioChunkAvailable?.Invoke(pcmF);
            }
        }
    }

    private void CloseDevice() {
        _capturing = false;
        if (_hWaveIn != IntPtr.Zero) {
            try { waveInStop(_hWaveIn); } catch { }
            try { waveInReset(_hWaveIn); } catch { }
        }
        try { _waitEvent?.Set(); } catch { }
        if (_worker is { IsAlive: true }) _worker.Join(800);
        _worker = null;

        int hdrSize = Marshal.SizeOf<WAVEHDR>();
        if (_hWaveIn != IntPtr.Zero && _hdrPtrs is not null && _bufPtrs is not null) {
            DrainBuffers(new byte[BUF_BYTES], hdrSize, false);
            for (int i = 0; i < BUF_COUNT; i++) {
                if (_hdrPtrs[i] != IntPtr.Zero) {
                    try { waveInUnprepareHeader(_hWaveIn, _hdrPtrs[i], (uint)hdrSize); } catch { }
                    Marshal.FreeHGlobal(_hdrPtrs[i]);
                }
                if (_bufPtrs[i] != IntPtr.Zero) Marshal.FreeHGlobal(_bufPtrs[i]);
            }
            try { waveInClose(_hWaveIn); } catch { }
        }
        _hWaveIn = IntPtr.Zero;
        _hdrPtrs = null;
        _bufPtrs = null;
        _waitEvent?.Dispose();
        _waitEvent = null;
    }

    private static CaptureResult ConditionAudio(byte[] pcm, long openMs, int preRollMs) {
        int n = pcm.Length / 2;
        float[] samples = new float[n];
        const float hpAlpha = 0.969f;
        float prevIn = 0f, prevOut = 0f, peak = 0f;

        for (int i = 0; i < n; i++) {
            float x = ((short)(pcm[i * 2] | (pcm[i * 2 + 1] << 8))) / 32768f;
            float y = hpAlpha * (prevOut + x - prevIn);
            prevIn = x;
            prevOut = y;
            samples[i] = y;
            float a = Math.Abs(y);
            if (a > peak) peak = a;
        }

        double rawPeakDb = peak > 1e-6f ? (20.0 * Math.Log10(peak)) : -96.0;
        float gain = (peak > 0.008f && peak < 0.85f) ? Math.Min(6.0f, 0.85f / peak) : 1.0f;
        int fade = Math.Min(80, n / 4);
        byte[] wavPcm = new byte[n * 2];

        for (int i = 0; i < n; i++) {
            float v = samples[i] * gain;
            if (v > 0.92f) v = 0.92f + 0.08f * MathF.Tanh((v - 0.92f) / 0.08f);
            else if (v < -0.92f) v = -0.92f + 0.08f * MathF.Tanh((v + 0.92f) / 0.08f);
            if (i < fade) v *= (i / (float)fade);
            else if (i >= n - fade) v *= ((n - 1 - i) / (float)fade);
            samples[i] = v;

            short sv = (short)Math.Clamp((int)Math.Round(v * 32767f), -32768, 32767);
            wavPcm[i * 2] = (byte)(sv & 0xFF);
            wavPcm[i * 2 + 1] = (byte)((sv >> 8) & 0xFF);
        }

        return new CaptureResult {
            Pcm16kMono = samples,
            WavBytes = BuildWav(wavPcm),
            AudioSec = n / (double)SAMPLE_RATE,
            RawPeakDb = rawPeakDb,
            AppliedGain = gain,
            OpenMs = openMs,
            PreRollMs = preRollMs
        };
    }

    private static byte[] BuildWav(byte[] pcm) {
        using var ms = new MemoryStream(44 + pcm.Length);
        using var bw = new BinaryWriter(ms, Encoding.ASCII);
        bw.Write(Encoding.ASCII.GetBytes("RIFF"));
        bw.Write(36 + pcm.Length);
        bw.Write(Encoding.ASCII.GetBytes("WAVEfmt "));
        bw.Write(16);
        bw.Write((short)1);
        bw.Write((short)1);
        bw.Write(SAMPLE_RATE);
        bw.Write(SAMPLE_RATE * 2);
        bw.Write((short)2);
        bw.Write((short)16);
        bw.Write(Encoding.ASCII.GetBytes("data"));
        bw.Write(pcm.Length);
        bw.Write(pcm);
        return ms.ToArray();
    }

    public void Dispose() => CloseDevice();
}
