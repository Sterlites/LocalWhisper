using System;
using System.Collections.Generic;
using System.IO;
using LocalWhisper.Core.Asr;
using LocalWhisper.Core.Coexistence;
using LocalWhisper.Core.Config;
using LocalWhisper.Core.Diagnostics;
using LocalWhisper.Core.Prompt;

int passed = 0;
int failed = 0;

void Test(string name, Action body) {
    try {
        body();
        Console.WriteLine($"[PASS] {name}");
        passed++;
    } catch (Exception ex) {
        Console.WriteLine($"[FAIL] {name}: {ex.Message}");
        failed++;
    }
}

void AssertEq<T>(T expected, T actual, string msg = "") {
    if (!EqualityComparer<T>.Default.Equals(expected, actual)) {
        throw new Exception($"{msg} Expected=<{expected}> Actual=<{actual}>".Trim());
    }
}

void AssertTrue(bool cond, string msg) {
    if (!cond) throw new Exception(msg);
}

Test("HotkeySpec parses Win+D and Win+Shift+D", () => {
    var normal = HotkeySpec.Parse("Win+D");
    var prompt = HotkeySpec.Parse("Win+Shift+D");
    AssertTrue(normal.Valid && normal.NeedWin && !normal.NeedShift && normal.VkCode == 'D', "normal invalid");
    AssertTrue(prompt.Valid && prompt.NeedWin && prompt.NeedShift && prompt.VkCode == 'D', "prompt invalid");
    AssertTrue(!normal.SameBindingAs(prompt), "should not collide");
    AssertTrue(normal.ModifiersMatch(true, false, false, false), "mods mismatch");
});

Test("AppConfig loads defaults and validates pack_hi", () => {
    string repoRoot = AppRootResolver.Resolve(AppContext.BaseDirectory, Environment.CurrentDirectory);
    var cfg = AppConfig.LoadEffective(repoRoot);
    AssertEq("hinglish_auto", cfg.LanguageMode);
    AssertEq("models/hi-mr-ur.tzf.gz", cfg.Asr.PackHi);
    AssertEq("models/en-ru-uk.tzf.gz", cfg.Asr.PackEn);
    AssertEq(250, cfg.Asr.PadMs);
    AssertTrue(cfg.Coexistence.DetectGroqWhisper, "coexistence should default ON");
});

Test("ModelManifest verifies all bundled models against SHA-256", () => {
    string repoRoot = AppRootResolver.Resolve(AppContext.BaseDirectory, Environment.CurrentDirectory);
    var manifest = ModelManifest.Load(Path.Combine(repoRoot, "models", "manifest.json"));
    AssertTrue(manifest is not null, "manifest missing");
    var res = manifest!.Verify(repoRoot, skipCache: true);
    AssertEq(0, res.MismatchedFiles.Count, "checksum mismatch: " + string.Join(", ", res.MismatchedFiles));
    AssertEq(0, res.MissingFiles.Count, "missing required bundle file: " + string.Join(", ", res.MissingFiles));
    AssertTrue(res.AllValid && res.CheckedCount == 6, $"expected all 6 bundle files valid, got {res.CheckedCount} ({res.Summary})");
});

Test("AppRootResolver locates repo root from nested bin directory", () => {
    string repoRoot = AppRootResolver.Resolve(AppContext.BaseDirectory, Environment.CurrentDirectory);
    AssertTrue(File.Exists(Path.Combine(repoRoot, "models", "en-ru-uk.tzf.gz")), "en pack missing at resolved root");
    AssertTrue(File.Exists(Path.Combine(repoRoot, "models", "hi-mr-ur.tzf.gz")), "hi pack missing at resolved root");
});

Test("GlossaryEngine applies exact casing and Devanagari alias rescue", () => {
    var g = GlossaryEngine.Parse("""
        # comment
        Antigravity
        Claude Code
        PR
        anti-gravity -> Antigravity
        एंटीग्रेविटी -> Antigravity
        पीआर -> PR
        गिटहब -> GitHub
        """);
    string out1 = g.ApplyPostCorrections("ask anti-gravity and claude code to open a pr");
    AssertEq("ask Antigravity and Claude Code to open a PR", out1);

    string out2 = g.ApplyPostCorrections("एंटीग्रेविटी पर गिटहब पीआर खोलो");
    AssertEq("Antigravity पर GitHub PR खोलो", out2);
});

Test("HiScriptTransliterator converts Devanagari while keeping English intact", () => {
    string hi = HiScriptTransliterator.ToLatin("नमस्ते Antigravity, कल meeting बंद है।");
    AssertTrue(hi.Contains("Antigravity", StringComparison.Ordinal), $"lost English: {hi}");
    AssertTrue(hi.Contains("meeting", StringComparison.Ordinal), $"lost English: {hi}");
    AssertTrue(!HiScriptTransliterator.ContainsDevanagari(hi), $"Devanagari left over: {hi}");
    AssertTrue(hi.EndsWith('.'), $"danda should become period: {hi}");
});

Test("HallucinationFilter blocks silence and trailing artifacts", () => {
    float[] silence = new float[16000];
    AssertTrue(!HallucinationFilter.HasMeaningfulSpeechEnergy(silence), "silence flagged as speech");

    var res1 = HallucinationFilter.Clean("Hvala.", 0.9, 1.5, true);
    AssertTrue(res1.Filtered && res1.CleanedText == "", "isolated artifact not dropped");

    var res2 = HallucinationFilter.Clean("Let us deploy now. Thank you.", 5.0, 2.0, true);
    AssertTrue(res2.Filtered && res2.CleanedText == "Let us deploy now.", $"unexpected clean: {res2.CleanedText}");
});

Test("ClauseSplitter segments two speech clauses separated by pause", () => {
    float[] pcm = new float[16000 * 3]; // 3s
    for (int i = 1600; i < 14400; i++) pcm[i] = 0.2f * MathF.Sin(i * 0.1f);      // 0.1s..0.9s
    for (int i = 24000; i < 40000; i++) pcm[i] = 0.2f * MathF.Sin(i * 0.1f);     // 1.5s..2.5s (0.6s pause)
    var clauses = ClauseSplitter.SplitByPauses(pcm, minPauseMs: 350, minClauseMs: 400);
    AssertEq(2, clauses.Count, "expected 2 clauses");
});

Test("LanguageRouter routes Hinglish clauses with hysteresis & alias rescue", () => {
    var en = new FakePack("en", "Hello world");
    var hi = new FakePack("hi", "एंटीग्रेविटी पर पीआर खोलो");
    int call = 0;
    var lid = new FakeLid(() => call++ == 0 ? new LidResult("en", 0.90f, true) : new LidResult("hi", 0.88f, true));
    var g = GlossaryEngine.Parse("एंटीग्रेविटी -> Antigravity\nपीआर -> PR");
    var router = new LanguageRouter(() => en, () => hi, lid, g);

    float[] pcm = new float[16000 * 3];
    for (int i = 1600; i < 14400; i++) pcm[i] = 0.2f * MathF.Sin(i * 0.1f);
    for (int i = 24000; i < 40000; i++) pcm[i] = 0.2f * MathF.Sin(i * 0.1f);

    var outcome = router.Transcribe(pcm, new LanguageRouterOptions {
        LanguageMode = "hinglish_auto",
        HindiScript = "devanagari",
        PadMs = 250
    });
    AssertEq("hinglish", outcome.LanguageSummary);
    AssertEq(2, outcome.ClauseCount);
    AssertEq("Hello world Antigravity पर PR खोलो", outcome.Text);
});

Test("OfflinePromptFormatter detects targets and strips routing phrases", () => {
    var fmt = new OfflinePromptFormatter();
    var res = fmt.Format("this is for Antigravity, fix the parser bug");
    AssertEq("Antigravity", res.DetectedTarget);
    AssertEq("coding_agent", res.TemplateGroup);
    AssertTrue(res.FinalPrompt.Contains("Fix the parser bug", StringComparison.Ordinal), "body missing");
    AssertTrue(!res.FinalPrompt.Contains("this is for Antigravity", StringComparison.OrdinalIgnoreCase), "routing phrase leaked");
});

Test("ConflictStateMachine handles both launch orders", () => {
    AssertEq(ConflictAction.ShowStartupDialog, ConflictStateMachine.Evaluate(new ConflictEvaluationInput(
        OtherDaemonRunning: true, WasOtherDaemonRunning: false, IsStartup: true,
        SelfPaused: false, DetectEnabled: true, AutoPauseOnConflict: true,
        AutoResumeWhenOtherExits: false, OnStartupConflictPolicy: "ask")));

    AssertEq(ConflictAction.AutoPauseAndNotify, ConflictStateMachine.Evaluate(new ConflictEvaluationInput(
        OtherDaemonRunning: true, WasOtherDaemonRunning: false, IsStartup: false,
        SelfPaused: false, DetectEnabled: true, AutoPauseOnConflict: true,
        AutoResumeWhenOtherExits: false, OnStartupConflictPolicy: "ask")));

    AssertEq(ConflictAction.OfferResume, ConflictStateMachine.Evaluate(new ConflictEvaluationInput(
        OtherDaemonRunning: false, WasOtherDaemonRunning: true, IsStartup: false,
        SelfPaused: true, DetectEnabled: true, AutoPauseOnConflict: true,
        AutoResumeWhenOtherExits: true, OnStartupConflictPolicy: "ask")));

    AssertTrue(ConflictStateMachine.IsGroqWhisperCommandLine("pwsh -File C:\\Apps\\GroqWhisper\\GroqWhisper.ps1"), "should detect GroqWhisper.ps1");
    AssertTrue(!ConflictStateMachine.IsGroqWhisperCommandLine("pwsh -File other.ps1"), "should not flag unrelated ps1");
});

Test("LocalTelemetryEngine guarantees 0 bytes external egress", () => {
    var tel = new LocalTelemetryEngine();
    tel.Record(180, 4.0, "hello world offline");
    var snap = tel.GetSnapshot("hinglish_auto", "EN+HI+LID", 240);
    AssertEq(0L, snap.BytesSentExternal);
    AssertEq(1, snap.DailyClips);
    AssertEq(3, snap.DailyWords);
});

Test("StreamingEventAccumulator handles partial, commit, join, replace, and eou", () => {
    var acc = new StreamingEventAccumulator();

    var u1 = acc.ApplyEventsJson("""[{"type":"partial","open":[{"text":"Hello"}],"tail":[{"text":"wor"},{"text":"ld","join":true}]}]""");
    AssertEq("", u1.NewlyCommittedText);
    AssertEq("Hello world", u1.PartialText);
    AssertEq("Hello world", acc.DisplayText);
    AssertTrue(!u1.EndOfUtterance, "no eou expected");

    var u2 = acc.ApplyEventsJson("""[{"type":"commit","words":[{"text":"Hello"},{"text":"world"}]},{"type":"partial","open":[],"tail":[{"text":"now"}]}]""");
    AssertEq("Hello world", u2.NewlyCommittedText);
    AssertTrue(!u2.NewlyCommittedStartsJoined, "first commit should not be joined");
    AssertEq("Hello world", u2.FullCommittedText);
    AssertEq("now", u2.PartialText);
    AssertEq("Hello world now", acc.DisplayText);

    // Punctuation joined to the previous commit chunk must flag NewlyCommittedStartsJoined=true.
    var u3 = acc.ApplyEventsJson("""[{"type":"commit","words":[{"text":",","join":true},{"text":"everyone"}]},{"type":"eou","at":2.4,"p":0.91}]""");
    AssertEq(", everyone", u3.NewlyCommittedText);
    AssertTrue(u3.NewlyCommittedStartsJoined, "expected join flag for leading punctuation commit");
    AssertEq("Hello world, everyone", u3.FullCommittedText);
    AssertTrue(u3.EndOfUtterance, "p=0.91 should signal EOU");

    // EOU <= 0.5 should not trigger EndOfUtterance.
    var u4 = acc.ApplyEventsJson("""[{"type":"eou","at":2.8,"p":0.42}]""");
    AssertTrue(!u4.EndOfUtterance, "p=0.42 should not signal EOU");

    // Replace updates FullCommittedText (e.g., paragraph break from tinypar) without duplicating NewlyCommittedText.
    var u5 = acc.ApplyEventsJson("""[{"type":"replace","words":[{"text":"Hello"},{"text":"world"},{"text":",","join":true},{"text":"\n\n"},{"text":"everyone."}]}]""");
    AssertTrue(u5.HasReplace, "expected HasReplace=true");
    AssertEq("", u5.NewlyCommittedText);
    AssertEq("Hello world,\n\neveryone.", u5.FullCommittedText);
    AssertEq("", u5.PartialText);

    acc.Reset();
    AssertEq("", acc.DisplayText);
});

Test("AppConfig normalizes live_mode, live_language, and legacy live_preview_enabled", () => {
    string repoRoot = AppRootResolver.Resolve(AppContext.BaseDirectory, Environment.CurrentDirectory);
    var cfg = AppConfig.LoadEffective(repoRoot);
    AssertEq("off", cfg.Asr.LiveMode);
    AssertEq("auto", cfg.Asr.LiveLanguage);
    AssertTrue(!cfg.Asr.LivePreviewEnabled, "live preview should default off");

    AssertEq("preview", AppConfig.NormalizeLiveMode("HUD"));
    AssertEq("commit_type", AppConfig.NormalizeLiveMode("live_type"));
    AssertEq("off", AppConfig.NormalizeLiveMode("unknown"));
    AssertEq("en", AppConfig.NormalizeLiveLanguage("English"));
    AssertEq("hi", AppConfig.NormalizeLiveLanguage("hi"));
    AssertEq("auto", AppConfig.NormalizeLiveLanguage("hinglish"));

    string tmpDir = Path.Combine(Path.GetTempPath(), "lw_cfg_test_" + Guid.NewGuid().ToString("N"));
    Directory.CreateDirectory(tmpDir);
    try {
        File.WriteAllText(Path.Combine(tmpDir, "config.json"), """{"asr":{"live_preview_enabled":true}}""");
        var legacy = AppConfig.LoadEffective(tmpDir);
        AssertEq("preview", legacy.Asr.LiveMode);
        AssertTrue(legacy.Asr.LivePreviewEnabled, "legacy flag should sync");

        legacy.Asr.LiveMode = "commit_type";
        legacy.Asr.LiveLanguage = "hi";
        legacy.Save(Path.Combine(tmpDir, "config.local.json"));

        var reloaded = AppConfig.LoadEffective(tmpDir);
        AssertEq("commit_type", reloaded.Asr.LiveMode);
        AssertEq("hi", reloaded.Asr.LiveLanguage);
        AssertTrue(reloaded.Asr.LivePreviewEnabled, "commit_type should keep LivePreviewEnabled=true");
    } finally {
        Directory.Delete(tmpDir, recursive: true);
    }
});

Console.WriteLine($"\nSummary: {passed} passed, {failed} failed.");
return failed == 0 ? 0 : 1;

sealed class FakePack(string id, string text) : IAsrPackBackend {
    public string PackId => id;
    public string Transcribe(ReadOnlySpan<float> pcm, string lang, int beam, string ctx, float score) => text;
    public void Dispose() { }
}

sealed class FakeLid(Func<LidResult> next) : ILanguageDetectorBackend {
    public LidResult Detect(ReadOnlySpan<float> pcm, string candidatesCsv) => next();
    public void Dispose() { }
}
