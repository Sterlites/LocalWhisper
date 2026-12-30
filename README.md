# LocalWhisper

**Fast, private, zero-dependency voice dictation for Windows — engineered to run 100% offline on CPU.**

[![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-10b981.svg)](LICENSE)
[![Platform: Windows x64](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0f172a.svg)](#quick-start)
[![Runtime: 100% Offline](https://img.shields.io/badge/egress-0%20bytes-10b981.svg)](#privacy--security-guarantees)
[![Engine: TinyASR INT4](https://img.shields.io/badge/engine-TinyASR%20(API%20v10)-334155.svg)](THIRD_PARTY_NOTICES.md)

Open-sourced by **[Sterlites.com](https://sterlites.com)** as a quiet gift to the open-source community — built for anyone who wants instant, desktop-class speech-to-text without accounts, API keys, GPUs, or a single byte leaving their machine.

---

## Why LocalWhisper

- **Private by construction.** No `HttpClient`, no telemetry, no API keys, no cloud fallback, and no spoken text written to `daemon.log`. Privacy is enforced architecturally, not by policy.
- **Tiny CPU-only footprint.** Runs entirely on CPU via INT4-quantized Zipformer/Zapformer models (~69 MiB total on disk) and a ~1.3 MB Rust native runtime (`tinyasr.dll`, static CRT `/MT`) with AVX2 / AVX-512 SIMD dispatch.
- **English, Hindi, and Hinglish first-class.** Ships both `en-ru-uk` (31.9 MiB) and `hi-mr-ur` (30.4 MiB) packs alongside `tinylid` spoken-language identification, `tinypar` paragraph formatting, and Silero VAD — plus an optional deterministic Romanized Latin output mode for Hindi.
- **Desktop workflow polish.** Always-warm hardware mic capture (`350 ms` pre-roll + `250 ms` silence pad), dark floating HUD pill, instant Ghost Paste (`Ctrl+V`) with Terminal/Focus guards and clipboard restore, and zero-LLM template prompt formatting.
- **Peaceful coexistence.** Keeps familiar `Win+D`, `Win+Shift+D`, and `Esc` bindings and automatically detects sibling dictation daemons (such as `GroqWhisper`) via read-only mutex checks so two hooks never collide.

---

## Architecture

Everything executes inside one standalone Windows process with zero external network calls:

```mermaid
flowchart LR
    HK["Global Hotkey\nWin+D / Win+Shift+D"] --> MIC["AudioCapture\n16 kHz Mono · 350ms Pre-Roll\nHPF · Gain · 250ms Pad"]
    MIC --> ROUTER["LanguageRouter\nEN · HI · Hinglish (per-clause)\nSilero VAD + TinyLID"]
    ROUTER --> DLL["tinyasr.dll (Rust C API v10)\nINT4 CPU SIMD · Offline"]
    DLL --> GLOSS["GlossaryEngine\nAlias & Exact-Case Rescue\n(+ Optional Latin Script)"]
    GLOSS --> TMPL["OfflinePromptFormatter\n(Win+Shift+D Templates)"]
    TMPL --> PASTE["Ghost Paste (Ctrl+V)\nTerminal/Focus Guards\nCloud Clipboard Blocked"]
```

---

## At a Glance

| Metric | Value |
| --- | --- |
| **External network traffic** | `0 B` (no `HttpClient` or socket APIs in runtime code) |
| **Total bundled model size** | `~69 MiB` gzipped across 5 SHA-256 verified files |
| **Measured RAM (all warm)** | `~381 MB` working set (`en-ru-uk` + `hi-mr-ur` + `tinylid` + `tinypar` + Silero VAD) |
| **GPU / Python / Rust required** | None at runtime on Windows 10/11 x64 |
| **Build dependencies** | Zero third-party NuGet packages (pure .NET 8 BCL + WinForms) |
| **License** | Apache License 2.0 |

---

## Honest Engineering Note on Hinglish

TinyASR's C API v10 accepts **exactly one language code per recognition session** (`en` or `hi`). Rather than hiding that constraint, LocalWhisper handles it transparently:

- **Inter-sentence Hinglish** *(switching between English and Hindi clauses across pauses)* works automatically in the default `hinglish_auto` mode: audio is segmented at pauses, classified by `tinylid` (restricted to `{en, hi}` with hysteresis to prevent flip-flopping), and decoded by the matching pack.
- **Intra-sentence code-switching** *(English words spoken mid-clause inside Hindi)* is partially rescued through explicit alias rules in [`glossary.txt`](glossary.txt) (e.g., `एंटीग्रेविटी -> Antigravity`, `पीआर -> PR`, `गिटहब -> GitHub`), with a toggleable deterministic Devanagari → Romanized Latin transliteration pass for casual Hinglish output.
- **Dedicated modes** remain one click away in the tray menu: `English Only`, `Hindi Only`, `Auto (Whole Utterance EN/HI)`, and `Hinglish (Auto per-clause)`.

---

## Quick Start

### 1. Clone & Verify Integrity
```powershell
git clone https://github.com/Sterlites/LocalWhisper.git
cd LocalWhisper
./scripts/verify-bundle.ps1
```

All 5 quantized models live in `models/` with pinned SHA-256 checksums in [`models/manifest.json`](models/manifest.json). The Windows x64 runtime (`native/win-x64/tinyasr.dll`) is compiled reproducibly by [`.github/workflows/build-native-win.yml`](.github/workflows/build-native-win.yml) with static CRT (`/MT`) so no VC++ Redistributable is needed.

### 2. Build & Run (Windows 10/11 x64, .NET 8 SDK)
```powershell
dotnet build LocalWhisper.sln -c Release
dotnet run --project src/LocalWhisper.Tests/LocalWhisper.Tests.csproj -c Release
dotnet run --project src/LocalWhisper.App/LocalWhisper.App.csproj -c Release -r win-x64
```

### 3. Verify Zero Network Egress (Optional)
While `LocalWhisper.exe` is running, run the included socket monitor:
```powershell
./scripts/verify-airgap.ps1
```

---

## Hotkeys & Controls

| Binding / Control | Action |
| --- | --- |
| **`Win+D`** | Start / stop offline dictation |
| **`Win+Shift+D`** | Start / stop **Offline Template Prompt Mode** (deterministic formatting via [`prompts/offline_templates.md`](prompts/offline_templates.md), zero LLM) |
| **`Esc`** | Cancel the active recording |
| **Tray → Language Mode** | Switch between `Hinglish (Auto per-clause)`, `English Only`, `Hindi Only`, and `Auto (Whole Utterance)` |
| **Tray → Hindi Output** | Toggle Devanagari vs. Romanized Latin output |
| **Tray → Daemon Coexistence** | Check for or switch cleanly with a running `GroqWhisper` daemon |
| **Tray → Offline Stats & Privacy** | View live loaded packs, process RAM, latency/RTF, daily clip/word count, and `0 B sent` |

---

## Privacy & Security Guarantees

- **Zero network stack:** No HTTP clients, telemetry SDKs, crash reporters, or auto-updaters are included in the codebase.
- **No secrets at rest:** No API keys, OAuth tokens, or accounts are required.
- **Transcript-free diagnostics:** `daemon.log` records only timings, active pack IDs, conflict events, and error codes — never spoken text.
- **Auto-purged transient files:** `perf.log`, `debug.log`, `last_capture.wav`, and `prompt_mode.log` are deleted on startup, exit, session end, and after 30 minutes idle.
- **Cloud-clipboard blocked:** Every clipboard write sets `CanUploadToCloudClipboard = 0`.
- **Reproducible native runtime:** `tinyasr.dll` is built from an exact pinned upstream commit of `dkaraush/tinyasr` (`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`) and verified by SHA-256 in [`models/manifest.json`](models/manifest.json).

For reporting vulnerabilities, see [`SECURITY.md`](SECURITY.md).

---

## Coexistence With Sibling Daemons

If `GroqWhisper` is running at the same time (in either launch order), LocalWhisper detects its named session mutex read-only (zero shared code or runtime dependency), automatically pauses its own hotkey hook to prevent double-capture, and opens a 3-option chooser dialog:

1. **Use LocalWhisper (Stop GroqWhisper)**
2. **Run LocalWhisper in Standby (Hotkeys Paused)**
3. **Keep GroqWhisper Running (Exit LocalWhisper)**

---

## Building `tinyasr.dll` Locally (Optional)

If you prefer to compile the native Rust library yourself instead of using the CI-built binary:

```powershell
# Requires Rust stable (x86_64-pc-windows-msvc)
./scripts/build-tinyasr-win.ps1
```

---

## Contributing & Roadmap

Contributions, bug reports, and benchmark notes on real-world Hindi/English/Hinglish recordings are welcome. Planned areas for community exploration:

- Optional fine-tuned bilingual `en+hi` Zapformer checkpoint for stronger intra-sentence Hinglish
- Windows ARM64 native runtime artifact (`aarch64-pc-windows-msvc`)
- Optional signed single-folder portable release archive

---

## License & Attribution

Released under the **[Apache License 2.0](LICENSE)**.

Built on the shoulders of excellent open-source work:
- **[`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr)** & **[`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR)** — Apache License 2.0
- **YODAS v3** (ESPnet, CC BY 3.0) — primary training corpus credited by TinyASR
- **Silero VAD** — MIT License

See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) for full attribution details.

---

<p align="center">
  <sub>An open-source gift from <a href="https://sterlites.com"><strong>Sterlites.com</strong></a> — built for privacy, speed, and ownership.</sub>
</p>
