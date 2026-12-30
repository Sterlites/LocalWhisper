using System;
using System.Runtime.InteropServices;

namespace LocalWhisper.Core.Asr;

/// <summary>
/// Exact P/Invoke bindings for dkaraush/tinyasr C API v10.
/// Verified verbatim against native/win-x64/include/tinyasr.h and tinylid.h
/// at commit c2e03f26442ab2e4b9e14c3919a85eede2f86d84.
/// </summary>
public static class TinyAsrNative {
    public const string LibraryName = "tinyasr";
    public const uint ExpectedApiVersion = 10;

    // ----- tinyasr.h -----

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern uint tinyasr_version();

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinyasr_load(
        byte[] asr,
        nuint asr_len,
        byte[] vad,
        nuint vad_len,
        byte[] err,
        nuint err_len);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinyasr_load_file(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string asr_path,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string vad_path,
        byte[] err,
        nuint err_len);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern int tinyasr_set_para(
        IntPtr m,
        byte[]? para,
        nuint para_len,
        byte[]? err,
        nuint err_len);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinyasr_free(IntPtr m);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern uint tinyasr_chunk_ms(IntPtr m);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern uint tinyasr_lang_count(IntPtr m);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinyasr_lang(IntPtr m, uint i);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinyasr_set_threads(IntPtr m, uint threads);

    // File (full-context second-pass) API
    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinyasr_file_new(
        IntPtr m,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string lang,
        uint beam,
        byte[]? err,
        nuint err_len);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinyasr_file_set_context(
        IntPtr f,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? title,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? description,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? caption,
        float score);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinyasr_file_push(IntPtr f, float[] pcm, nuint n);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinyasr_file_finish(IntPtr f);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinyasr_file_next(IntPtr f);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinyasr_file_free(IntPtr f);

    // Streaming session API (optional HUD live preview)
    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinyasr_session_new(
        IntPtr m,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string lang,
        IntPtr clock,
        uint beam,
        int low_cpu,
        byte[]? err,
        nuint err_len);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinyasr_session_push(IntPtr s, float[] pcm, nuint n);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinyasr_session_finish(IntPtr s);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinyasr_session_set_context(
        IntPtr s,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? title,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? description,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? caption,
        float score);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinyasr_session_free(IntPtr s);

    // ----- tinylid.h -----

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinylid_load(byte[] model, nuint len);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinylid_free(IntPtr m);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern uint tinylid_num_languages(IntPtr m);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr tinylid_language(IntPtr m, uint i);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern void tinylid_set_threads(IntPtr m, uint threads);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern int tinylid_set_vad(IntPtr m, byte[] vad, nuint len);

    [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
    public static extern int tinylid_detect(
        IntPtr m,
        float[] audio,
        nuint n,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string? candidates,
        byte[] lang_out,
        nuint lang_len,
        out float p_out);

    public static string PtrToUtf8(IntPtr ptr) =>
        ptr == IntPtr.Zero ? "" : (Marshal.PtrToStringUTF8(ptr) ?? "");

    public static string ErrBufferToString(byte[] err) {
        int end = Array.IndexOf(err, (byte)0);
        if (end < 0) end = err.Length;
        return System.Text.Encoding.UTF8.GetString(err, 0, end).Trim();
    }
}
