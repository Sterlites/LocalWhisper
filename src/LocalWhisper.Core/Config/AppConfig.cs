using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.Json;

namespace LocalWhisper.Core.Config;

public sealed class AsrConfig {
    public string PackEn { get; set; } = "models/en-ru-uk.tzf.gz";
    public string PackHi { get; set; } = "models/hi-mr-ur.tzf.gz";
    public string TinylidModel { get; set; } = "models/tinylid.bin.gz";
    public string TinyparModel { get; set; } = "models/tinypar.tpar.gz";
    public string VadModel { get; set; } = "models/silero_vad.onnx.gz";
    public bool KeepBothPacksWarm { get; set; } = true;
    public int NumThreads { get; set; } = 4;
    public int BeamSize { get; set; } = 4;
    public int PadMs { get; set; } = 250;
    public float ContextBiasScore { get; set; } = 2.0f;
    public int VadClausePauseMs { get; set; } = 350;
    public int VadMinClauseMs { get; set; } = 400;
    public float LidHiThreshold { get; set; } = 0.50f;
    public float LidSwitchHysteresis { get; set; } = 0.08f;
    public bool LivePreviewEnabled { get; set; } = false;
    public string LiveMode { get; set; } = "off";           // off | preview | commit_type
    public string LiveLanguage { get; set; } = "auto";      // auto | en | hi
    public bool SilenceHallucinationFilter { get; set; } = true;
}

public sealed class PromptTemplateConfig {
    public bool Enabled { get; set; } = true;
    public bool SaveRawToWinV { get; set; } = true;
}

public sealed class AudioConfig {
    public bool AlwaysWarmMic { get; set; } = true;
    public int PreRollMs { get; set; } = 350;
    public bool SaveLastWav { get; set; } = false;
}

public sealed class DeliveryConfig {
    public bool UseGhostPaste { get; set; } = true;
}

public sealed class CoexistenceConfig {
    public bool DetectGroqWhisper { get; set; } = true;
    public int PollIntervalMs { get; set; } = 2500;
    public bool AutoPauseOnConflict { get; set; } = true;
    public bool AutoResumeWhenOtherExits { get; set; } = false;
    public string OnStartupConflict { get; set; } = "ask"; // ask | take_over | standby | exit
}

public sealed class PrivacyConfig {
    public bool LogTranscriptsToDisk { get; set; } = false;
    public int TransientLogIdleClearMin { get; set; } = 30;
}

public sealed class AppConfig {
    public int SchemaVersion { get; set; } = 1;
    public string HotkeyNormal { get; set; } = "Win+D";
    public string HotkeyPrompt { get; set; } = "Win+Shift+D";
    public string LanguageMode { get; set; } = "hinglish_auto"; // hinglish_auto | en | hi | auto_utterance
    public string HindiScript { get; set; } = "devanagari";     // devanagari | latin
    public AsrConfig Asr { get; set; } = new();
    public PromptTemplateConfig PromptTemplate { get; set; } = new();
    public AudioConfig Audio { get; set; } = new();
    public DeliveryConfig Delivery { get; set; } = new();
    public CoexistenceConfig Coexistence { get; set; } = new();
    public PrivacyConfig Privacy { get; set; } = new();

    public static string NormalizeLanguageMode(string? s) {
        if (string.IsNullOrWhiteSpace(s)) return "hinglish_auto";
        return s.Trim().ToLowerInvariant() switch {
            "en" or "english" => "en",
            "hi" or "hindi" => "hi",
            "auto" or "auto_utterance" => "auto_utterance",
            "hinglish" or "hinglish_auto" => "hinglish_auto",
            _ => "hinglish_auto"
        };
    }

    public static string NormalizeHindiScript(string? s) {
        if (string.IsNullOrWhiteSpace(s)) return "devanagari";
        return s.Trim().ToLowerInvariant() switch {
            "latin" or "roman" or "hinglish" => "latin",
            _ => "devanagari"
        };
    }

    public static string NormalizeStartupConflict(string? s) {
        if (string.IsNullOrWhiteSpace(s)) return "ask";
        return s.Trim().ToLowerInvariant() switch {
            "take_over" or "takeover" => "take_over",
            "standby" => "standby",
            "exit" => "exit",
            _ => "ask"
        };
    }

    public static AppConfig LoadEffective(string appDir) {
        var cfg = new AppConfig();
        if (string.IsNullOrWhiteSpace(appDir)) return cfg;
        MergeFromFile(cfg, Path.Combine(appDir, "config.json"));
        MergeFromFile(cfg, Path.Combine(appDir, "config.local.json"));
        cfg.Normalize();
        return cfg;
    }

    public static string NormalizeLiveMode(string? s) {
        if (string.IsNullOrWhiteSpace(s)) return "off";
        return s.Trim().ToLowerInvariant() switch {
            "preview" or "hud" or "caption" => "preview",
            "commit_type" or "commit" or "type" or "live_type" => "commit_type",
            _ => "off"
        };
    }

    public static string NormalizeLiveLanguage(string? s) {
        if (string.IsNullOrWhiteSpace(s)) return "auto";
        return s.Trim().ToLowerInvariant() switch {
            "en" or "english" => "en",
            "hi" or "hindi" => "hi",
            _ => "auto"
        };
    }

    public void Normalize() {
        LanguageMode = NormalizeLanguageMode(LanguageMode);
        HindiScript = NormalizeHindiScript(HindiScript);
        HotkeyNormal = string.IsNullOrWhiteSpace(HotkeyNormal) ? "Win+D" : HotkeyNormal.Trim();
        HotkeyPrompt = string.IsNullOrWhiteSpace(HotkeyPrompt) ? "Win+Shift+D" : HotkeyPrompt.Trim();

        Asr.NumThreads = Math.Clamp(Asr.NumThreads, 1, Math.Max(1, Math.Min(8, Environment.ProcessorCount)));
        Asr.BeamSize = Math.Clamp(Asr.BeamSize, 1, 8);
        Asr.PadMs = Math.Clamp(Asr.PadMs, 100, 600);
        Asr.ContextBiasScore = Math.Clamp(Asr.ContextBiasScore, 0.0f, 5.0f);
        Asr.VadClausePauseMs = Math.Clamp(Asr.VadClausePauseMs, 150, 1500);
        Asr.VadMinClauseMs = Math.Clamp(Asr.VadMinClauseMs, 150, 2000);
        Asr.LidHiThreshold = Math.Clamp(Asr.LidHiThreshold, 0.1f, 0.9f);
        Asr.LidSwitchHysteresis = Math.Clamp(Asr.LidSwitchHysteresis, 0.0f, 0.4f);
        Asr.LiveMode = NormalizeLiveMode(Asr.LiveMode);
        if (Asr.LiveMode == "off" && Asr.LivePreviewEnabled) Asr.LiveMode = "preview";
        Asr.LivePreviewEnabled = Asr.LiveMode != "off";
        Asr.LiveLanguage = NormalizeLiveLanguage(Asr.LiveLanguage);

        Audio.PreRollMs = Math.Clamp(Audio.PreRollMs, 100, 1000);
        Coexistence.PollIntervalMs = Math.Clamp(Coexistence.PollIntervalMs, 1000, 30000);
        Coexistence.OnStartupConflict = NormalizeStartupConflict(Coexistence.OnStartupConflict);
        Privacy.TransientLogIdleClearMin = Math.Clamp(Privacy.TransientLogIdleClearMin, 5, 240);
    }

    private static void MergeFromFile(AppConfig cfg, string path) {
        try {
            if (!File.Exists(path)) return;
            using var doc = JsonDocument.Parse(File.ReadAllText(path, Encoding.UTF8));
            var r = doc.RootElement;
            if (r.ValueKind != JsonValueKind.Object) return;

            if (TryGetInt(r, "schema_version", out int sv)) cfg.SchemaVersion = sv;
            if (TryGetString(r, "hotkey_normal", out string hn)) cfg.HotkeyNormal = hn;
            if (TryGetString(r, "hotkey_prompt", out string hp)) cfg.HotkeyPrompt = hp;
            if (TryGetString(r, "language_mode", out string lm)) cfg.LanguageMode = lm;
            if (TryGetString(r, "hindi_script", out string hs)) cfg.HindiScript = hs;

            if (r.TryGetProperty("asr", out var asr) && asr.ValueKind == JsonValueKind.Object) {
                if (TryGetString(asr, "pack_en", out var pe)) cfg.Asr.PackEn = pe;
                if (TryGetString(asr, "pack_hi", out var ph)) cfg.Asr.PackHi = ph;
                if (TryGetString(asr, "tinylid_model", out var tl)) cfg.Asr.TinylidModel = tl;
                if (TryGetString(asr, "tinypar_model", out var tp)) cfg.Asr.TinyparModel = tp;
                if (TryGetString(asr, "vad_model", out var vm)) cfg.Asr.VadModel = vm;
                if (TryGetBool(asr, "keep_both_packs_warm", out var bw)) cfg.Asr.KeepBothPacksWarm = bw;
                if (TryGetInt(asr, "num_threads", out var nt)) cfg.Asr.NumThreads = nt;
                if (TryGetInt(asr, "beam_size", out var bs)) cfg.Asr.BeamSize = bs;
                if (TryGetInt(asr, "pad_ms", out var pm)) cfg.Asr.PadMs = pm;
                if (TryGetFloat(asr, "context_bias_score", out var cb)) cfg.Asr.ContextBiasScore = cb;
                if (TryGetInt(asr, "vad_clause_pause_ms", out var cp)) cfg.Asr.VadClausePauseMs = cp;
                if (TryGetInt(asr, "vad_min_clause_ms", out var mc)) cfg.Asr.VadMinClauseMs = mc;
                if (TryGetFloat(asr, "lid_hi_threshold", out var lt)) cfg.Asr.LidHiThreshold = lt;
                if (TryGetFloat(asr, "lid_switch_hysteresis", out var lh)) cfg.Asr.LidSwitchHysteresis = lh;
                if (TryGetBool(asr, "live_preview_enabled", out var lp)) cfg.Asr.LivePreviewEnabled = lp;
                if (TryGetString(asr, "live_mode", out var lmd)) cfg.Asr.LiveMode = lmd;
                if (TryGetString(asr, "live_language", out var llg)) cfg.Asr.LiveLanguage = llg;
                if (TryGetBool(asr, "silence_hallucination_filter", out var sf)) cfg.Asr.SilenceHallucinationFilter = sf;
            }

            if (r.TryGetProperty("prompt_template", out var pt) && pt.ValueKind == JsonValueKind.Object) {
                if (TryGetBool(pt, "enabled", out var en)) cfg.PromptTemplate.Enabled = en;
                if (TryGetBool(pt, "save_raw_to_winv", out var rw)) cfg.PromptTemplate.SaveRawToWinV = rw;
            }

            if (r.TryGetProperty("audio", out var au) && au.ValueKind == JsonValueKind.Object) {
                if (TryGetBool(au, "always_warm_mic", out var aw)) cfg.Audio.AlwaysWarmMic = aw;
                if (TryGetInt(au, "preroll_ms", out var pr)) cfg.Audio.PreRollMs = pr;
                if (TryGetBool(au, "save_last_wav", out var sw)) cfg.Audio.SaveLastWav = sw;
            }

            if (r.TryGetProperty("delivery", out var dl) && dl.ValueKind == JsonValueKind.Object) {
                if (TryGetBool(dl, "use_ghost_paste", out var gp)) cfg.Delivery.UseGhostPaste = gp;
            }

            if (r.TryGetProperty("coexistence", out var cx) && cx.ValueKind == JsonValueKind.Object) {
                if (TryGetBool(cx, "detect_groq_whisper", out var dg)) cfg.Coexistence.DetectGroqWhisper = dg;
                if (TryGetInt(cx, "poll_interval_ms", out var pi)) cfg.Coexistence.PollIntervalMs = pi;
                if (TryGetBool(cx, "auto_pause_on_conflict", out var ap)) cfg.Coexistence.AutoPauseOnConflict = ap;
                if (TryGetBool(cx, "auto_resume_when_other_exits", out var ar)) cfg.Coexistence.AutoResumeWhenOtherExits = ar;
                if (TryGetString(cx, "on_startup_conflict", out var os)) cfg.Coexistence.OnStartupConflict = os;
            }

            if (r.TryGetProperty("privacy", out var pv) && pv.ValueKind == JsonValueKind.Object) {
                if (TryGetBool(pv, "log_transcripts_to_disk", out var lt)) cfg.Privacy.LogTranscriptsToDisk = lt;
                if (TryGetInt(pv, "transient_log_idle_clear_min", out var ic)) cfg.Privacy.TransientLogIdleClearMin = ic;
            }
        } catch {
            // Leave defaults/earlier layers intact if user override file is malformed.
        }
    }

    public void Save(string path) {
        Normalize();
        var payload = new Dictionary<string, object> {
            ["schema_version"] = SchemaVersion,
            ["hotkey_normal"] = HotkeyNormal,
            ["hotkey_prompt"] = HotkeyPrompt,
            ["language_mode"] = LanguageMode,
            ["hindi_script"] = HindiScript,
            ["asr"] = new Dictionary<string, object> {
                ["pack_en"] = Asr.PackEn,
                ["pack_hi"] = Asr.PackHi,
                ["tinylid_model"] = Asr.TinylidModel,
                ["tinypar_model"] = Asr.TinyparModel,
                ["vad_model"] = Asr.VadModel,
                ["keep_both_packs_warm"] = Asr.KeepBothPacksWarm,
                ["num_threads"] = Asr.NumThreads,
                ["beam_size"] = Asr.BeamSize,
                ["pad_ms"] = Asr.PadMs,
                ["context_bias_score"] = Asr.ContextBiasScore,
                ["vad_clause_pause_ms"] = Asr.VadClausePauseMs,
                ["vad_min_clause_ms"] = Asr.VadMinClauseMs,
                ["lid_hi_threshold"] = Asr.LidHiThreshold,
                ["lid_switch_hysteresis"] = Asr.LidSwitchHysteresis,
                ["live_preview_enabled"] = Asr.LivePreviewEnabled,
                ["live_mode"] = Asr.LiveMode,
                ["live_language"] = Asr.LiveLanguage,
                ["silence_hallucination_filter"] = Asr.SilenceHallucinationFilter
            },
            ["prompt_template"] = new Dictionary<string, object> {
                ["enabled"] = PromptTemplate.Enabled,
                ["save_raw_to_winv"] = PromptTemplate.SaveRawToWinV
            },
            ["audio"] = new Dictionary<string, object> {
                ["always_warm_mic"] = Audio.AlwaysWarmMic,
                ["preroll_ms"] = Audio.PreRollMs,
                ["save_last_wav"] = Audio.SaveLastWav
            },
            ["delivery"] = new Dictionary<string, object> {
                ["use_ghost_paste"] = Delivery.UseGhostPaste
            },
            ["coexistence"] = new Dictionary<string, object> {
                ["detect_groq_whisper"] = Coexistence.DetectGroqWhisper,
                ["poll_interval_ms"] = Coexistence.PollIntervalMs,
                ["auto_pause_on_conflict"] = Coexistence.AutoPauseOnConflict,
                ["auto_resume_when_other_exits"] = Coexistence.AutoResumeWhenOtherExits,
                ["on_startup_conflict"] = Coexistence.OnStartupConflict
            },
            ["privacy"] = new Dictionary<string, object> {
                ["log_transcripts_to_disk"] = Privacy.LogTranscriptsToDisk,
                ["transient_log_idle_clear_min"] = Privacy.TransientLogIdleClearMin
            }
        };

        string json = JsonSerializer.Serialize(payload, new JsonSerializerOptions { WriteIndented = true })
            .Replace("\r\n", "\n") + "\n";
        string tmp = path + ".tmp";
        File.WriteAllText(tmp, json, new UTF8Encoding(false));
        File.Move(tmp, path, overwrite: true);
    }

    private static bool TryGetString(JsonElement obj, string name, out string value) {
        value = "";
        if (!obj.TryGetProperty(name, out var el) || el.ValueKind != JsonValueKind.String) return false;
        var s = el.GetString();
        if (string.IsNullOrWhiteSpace(s)) return false;
        value = s.Trim();
        return true;
    }

    private static bool TryGetBool(JsonElement obj, string name, out bool value) {
        value = false;
        if (!obj.TryGetProperty(name, out var el)) return false;
        if (el.ValueKind == JsonValueKind.True) { value = true; return true; }
        if (el.ValueKind == JsonValueKind.False) { value = false; return true; }
        return false;
    }

    private static bool TryGetInt(JsonElement obj, string name, out int value) {
        value = 0;
        return obj.TryGetProperty(name, out var el) && el.ValueKind == JsonValueKind.Number && el.TryGetInt32(out value);
    }

    private static bool TryGetFloat(JsonElement obj, string name, out float value) {
        value = 0f;
        if (!obj.TryGetProperty(name, out var el) || el.ValueKind != JsonValueKind.Number) return false;
        if (el.TryGetDouble(out double d)) {
            value = (float)d;
            return true;
        }
        return false;
    }
}
