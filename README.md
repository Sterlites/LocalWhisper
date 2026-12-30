# LocalWhisper

**Fast, private, zero-dependency voice dictation for Windows — engineered to run 100% offline on CPU.**

[![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-10b981.svg)](LICENSE)
[![Platform: Windows 10/11 x64](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0f172a.svg)](#system-requirements)
[![Runtime: 100% Offline](https://img.shields.io/badge/egress-0%20bytes-10b981.svg)](#privacy--security-guarantees)
[![Engine: TinyASR INT4](https://img.shields.io/badge/engine-TinyASR%20(API%20v10)-334155.svg)](THIRD_PARTY_NOTICES.md)
[![CI](https://github.com/Sterlites/LocalWhisper/actions/workflows/ci.yml/badge.svg)](https://github.com/Sterlites/LocalWhisper/actions/workflows/ci.yml)

Open-sourced by **[Sterlites.com](https://sterlites.com)** as a gift to the community — built for anyone who wants instant, desktop-class speech-to-text without accounts, API keys, GPUs, or a single byte leaving their machine.

[Install & Lifecycle](#install-start-stop--uninstall) · [Features](#why-localwhisper) · [Architecture](#architecture) · [Configuration](#configuration--customization) · [Privacy & Security](#privacy--security-guarantees) · [Troubleshooting](#troubleshooting)

---

## Why LocalWhisper

- **Private by construction.** No `HttpClient`, no telemetry, no API keys, no cloud fallback, and no spoken text written to `daemon.log`. Privacy is enforced architecturally, not by policy.
- **Tiny CPU-only footprint.** Runs entirely on CPU via INT4-quantized Zipformer/Zapformer models (~69 MiB total on disk) and a ~1.3 MB Rust native runtime (`tinyasr.dll`, static CRT `/MT`) with AVX2 / AVX-512 SIMD dispatch.
- **English, Hindi, and Hinglish first-class.** Bundles both `en-ru-uk` (31.9 MiB) and `hi-mr-ur` (30.4 MiB) packs alongside `tinylid` spoken-language identification, `tinypar` paragraph formatting, and Silero VAD — plus an optional deterministic Romanized Latin output mode for Hindi.
- **Desktop workflow polish.** Always-warm hardware mic capture (`350 ms` pre-roll + `250 ms` silence pad), dark floating HUD pill, instant Ghost Paste (`Ctrl+V`) with Terminal/Focus guards and clipboard restore, and zero-LLM template prompt formatting.
- **One-click lifecycle.** Clean double-click launchers for **Install**, **Start**, **Stop**, and **Uninstall** — plus automatic safe rebuilds after `git pull`.
- **Peaceful coexistence.** Cleanly suppresses the Windows Start menu and Show Desktop shortcuts while active, restores them when paused or exited, and automatically detects sibling dictation daemons (such as `GroqWhisper`) so two hooks never collide.

---

## System Requirements

| Requirement | Minimum |
| --- | --- |
| **OS** | Windows 10 (21H2+) or Windows 11, x64 |
| **CPU** | Any x64 CPU with AVX2 (runtime dispatches to AVX-512 VNNI / AVX-VNNI when available) |
| **GPU** | None required (CPU-only) |
| **RAM** | ~400 MB free (`~381 MB` measured with EN + HI + TinyLID + TinyPar + Silero VAD all warm) |
| **Disk** | ~100 MB (repo, ~69 MiB bundled models, ~1.3 MB native runtime, build output) |
| **Runtime / SDK** | .NET 8 SDK *(auto-installed via `winget` by `Install-LocalWhisper.cmd` if missing)* |
| **Audio** | Any standard microphone (virtual/loopback mics are filtered out automatically) |

No Python, Rust toolchain, MSVC Build Tools, VC++ Redistributable, or third-party NuGet packages are required to install or run.

---

## Install, Start, Stop & Uninstall

Clone the repository (or download and extract the ZIP):

```powershell
git clone https://github.com/Sterlites/LocalWhisper.git
cd LocalWhisper
```

Then manage LocalWhisper with a single click from Explorer (or from PowerShell):

| Action | One-Click Launcher | PowerShell Equivalent | What It Does |
| --- | --- | --- | --- |
| **Install** *(first time)* | Double-click **`Install-LocalWhisper.cmd`** | `./scripts/install-and-start.ps1 -Install` | Unblocks files, verifies SHA-256 checksums, installs `.NET 8` via `winget` if missing, builds `Release`, creates Desktop & Start Menu shortcuts (+ optional Start with Windows), and launches into your system tray. |
| **Start** | Double-click **`Start-LocalWhisper.cmd`** *(or Desktop shortcut)* | `./scripts/install-and-start.ps1 -StartOnly` | Starts silently into the system tray with no console window. Automatically stops & rebuilds only if source files changed. |
| **Stop** | Double-click **`Stop-LocalWhisper.cmd`** *(or Tray → **Exit**)* | `./scripts/install-and-start.ps1 -Stop` | Gracefully stops the running LocalWhisper instance and waits for the session mutex and file locks to release. |
| **Restart** | Run PowerShell command | `./scripts/install-and-start.ps1 -Restart` | Cleanly stops any running instance, rebuilds if needed, and starts fresh. |
| **Status** | Run PowerShell command | `./scripts/install-and-start.ps1 -Status` | Reports whether LocalWhisper is running and prints its PID (exit code `0` running / `1` stopped). |
| **Update** | `git pull`, then double-click **`Start-LocalWhisper.cmd`** | `git pull; ./scripts/install-and-start.ps1 -Restart` | Automatically stops the old instance before rebuilding so locked DLLs never interrupt updates. |
| **Uninstall** | Double-click **`Uninstall-LocalWhisper.cmd`** | `./scripts/install-and-start.ps1 -Uninstall` | Stops LocalWhisper if running and removes Desktop, Start Menu, and Startup shortcuts. Leaves the repo and your `config.local.json` intact. |

> **Why does the launcher run `dotnet LocalWhisper.dll`?** On Windows machines with Smart App Control, AppLocker, WDAC, or strict endpoint antivirus, freshly compiled *unsigned* `.NET` apphost `.exe` files can be blocked with `Win32Exception (5): Access is denied`. Launching via the Microsoft-signed `dotnet.exe` host (windowless) avoids that block automatically.

---

## Hotkeys & Tray Controls

| Binding / Control | Action |
| --- | --- |
| **`Win+D`** | Start / stop offline dictation (suppresses Windows Show Desktop & Start menu while active) |
| **`Win+Shift+D`** | Start / stop **Offline Template Prompt Mode** (deterministic formatting via [`prompts/offline_templates.md`](prompts/offline_templates.md), zero LLM) |
| **`Esc`** | Cancel the active recording |
| **Tray → Language Mode** | Switch between `Hinglish (Auto per-clause)`, `English Only`, `Hindi Only`, and `Auto (Whole Utterance)` |
| **Tray → Hindi Output** | Toggle Devanagari (`नमस्ते`) vs. Romanized Latin (`namaste`) output |
| **Tray → Live Streaming** | Switch between `Off (Final Pass Only)`, `HUD Caption Preview`, and `Live Commit-to-App Typing` (+ `Streaming Language`: `Auto`, `en`, `hi`) |
| **Tray → Audio & Output** | Toggle Always-Warm Mic (350 ms pre-roll), Instant Ghost Paste (`Ctrl+V`), or `last_capture.wav` diagnostic save |
| **Tray → Offline Stats & Privacy** | Inspect loaded packs, RAM usage, latency/RTF, daily clip/word count, and `0 B sent` |
| **Tray → Daemon Coexistence** | Check for or switch cleanly with a running `GroqWhisper` daemon |
| **Tray → Pause Hotkeys** | Temporarily restore native Windows `Win+D` / `Win+Shift+D` shortcuts |
| **Tray → Exit** | Stop LocalWhisper and purge transient logs |

### Live Streaming Modes

Live streaming is available directly from **Tray → Live Streaming** (or **Settings...**) and persisted to `config.local.json`:

- **`Off (Final Pass Only)`** *(default)* — records silently, then runs the full-accuracy `LanguageRouter` pass on stop (best for Hinglish).
- **`HUD Caption Preview`** (`live_mode: "preview"`) — shows real-time committed text and italic partial hypotheses in a non-activating bar beneath the HUD while you speak, then runs the full-accuracy `LanguageRouter` batch pass on stop before pasting.
- **`Live Commit-to-App Typing`** (`live_mode: "commit_type"`) — displays the live caption bar *and* types each finalized `commit` chunk directly into the originally focused app via Unicode `SendInput` (no clipboard modification). On stop, flushes any remaining tail words without duplicating text. If window focus changes mid-dictation, typing pauses automatically and falls back to caption-only. During **`Win+Shift+D`** Template Prompt Mode, `commit_type` temporarily downgrades to `preview` so the template wraps the full utterance cleanly.

> **Note:** Because TinyASR's streaming session takes a single language (`en` or `hi`), **Streaming Language** defaults to `auto` (`hi` when Language Mode is Hindi Only, otherwise `en`). For mixed English/Hindi Hinglish dictation, `HUD Caption Preview` gives live visual feedback while preserving full per-clause EN/HI switching on stop.

---

## Architecture

Everything runs inside one standalone Windows process with zero external network stack:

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
| **Native runtime size** | `1.3 MB` (`native/win-x64/tinyasr.dll`, static CRT `/MT`) |
| **Measured RAM (all warm)** | `~381 MB` working set (`en-ru-uk` + `hi-mr-ur` + `tinylid` + `tinypar` + Silero VAD) |
| **Build dependencies** | Zero third-party NuGet packages (pure .NET 8 BCL + WinForms) |
| **License** | Apache License 2.0 |

---

## Honest Engineering Note on Hinglish

TinyASR's C API v10 accepts **exactly one language code per recognition session** (`en` or `hi`). Rather than hiding that constraint, LocalWhisper handles it transparently:

- **Inter-sentence Hinglish** *(switching between English and Hindi clauses across pauses)* works automatically in the default `hinglish_auto` mode: audio is segmented at pauses, classified by `tinylid` (restricted to `{en, hi}` with hysteresis to prevent flip-flopping), and decoded by the matching pack.
- **Intra-sentence code-switching** *(English words spoken mid-clause inside Hindi)* is partially rescued through explicit alias rules in [`glossary.txt`](glossary.txt) (e.g., `एंटीग्रेविटी -> Antigravity`, `पीआर -> PR`, `गिटहब -> GitHub`), with a toggleable deterministic Devanagari → Romanized Latin transliteration pass for casual Hinglish output.
- **Dedicated modes** remain one click away in the tray menu: `English Only`, `Hindi Only`, `Auto (Whole Utterance EN/HI)`, and `Hinglish (Auto per-clause)`.

---

## Configuration & Customization

- **`config.json`** — tracked default settings (hotkeys, language mode, VAD clause pause thresholds, coexistence, privacy).
- **`config.local.json`** — personal overrides written by the tray UI and **Settings...** dialog (gitignored, so `git pull` never overwrites your preferences).
- **`glossary.txt`** — add plain terms (for exact casing and TinyASR context biasing) or explicit rescue aliases (`variant -> Canonical`).
- **`prompts/offline_templates.md`** — customize the deterministic zero-LLM templates used by `Win+Shift+D`.

---

## Privacy & Security Guarantees

- **Zero network stack:** No HTTP clients, telemetry SDKs, crash reporters, or auto-updaters anywhere in the codebase (enforced by CI static audit).
- **No secrets at rest:** No API keys, OAuth tokens, or accounts are required.
- **Transcript-free diagnostics:** `daemon.log` records only timestamps, timings, active pack IDs, conflict events, and error codes — never spoken text.
- **Auto-purged transient files:** `perf.log`, `debug.log`, `last_capture.wav`, and `prompt_mode.log` are deleted on startup, exit, session end, and after 30 minutes idle.
- **Cloud-clipboard blocked:** Every clipboard write sets `CanUploadToCloudClipboard = 0`.
- **Reproducible native runtime:** `tinyasr.dll` is compiled by GitHub Actions from an exact pinned commit of `dkaraush/tinyasr` (`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`) and verified by SHA-256 in [`models/manifest.json`](models/manifest.json).

To verify integrity and zero network egress locally:

```powershell
./scripts/verify-bundle.ps1
./scripts/verify-airgap.ps1   # Run while LocalWhisper is active
```

For reporting vulnerabilities, see [`SECURITY.md`](SECURITY.md).

---

## Coexistence With Sibling Daemons

If `GroqWhisper` is running at the same time (in either launch order), LocalWhisper detects its named session mutex read-only (zero shared code or runtime dependency), automatically pauses its own hotkey hook to prevent double-capture, and opens a 3-option chooser dialog:

1. **Use LocalWhisper (Stop GroqWhisper)**
2. **Run LocalWhisper in Standby (Hotkeys Paused)**
3. **Keep GroqWhisper Running (Exit LocalWhisper)**

---

## Troubleshooting

| Symptom | Cause & Fix |
| --- | --- |
| **`Win32Exception (5): Access is denied`** on `dotnet run` | Unsigned apphost `.exe` blocked by Smart App Control, AppLocker, or AV. Use **`Install-LocalWhisper.cmd`** / **`Start-LocalWhisper.cmd`**, or run the compiled DLL directly: `dotnet src/LocalWhisper.App/bin/Release/net8.0-windows/win-x64/LocalWhisper.dll`. If still blocked on a secondary drive, allow the folder in **Windows Security → Protection history**. |
| **Build fails: file locked by `.NET Host`** | An older instance is still running. Run **`Start-LocalWhisper.cmd`** (now auto-stops the old instance before rebuilding) or run **`Stop-LocalWhisper.cmd`** first. |
| **Start menu opens after `Win+D`** | Make sure you are on the latest commit (`git pull`) and restart via **`Start-LocalWhisper.cmd`**. |
| **Microphone not picking up speech** | Virtual/loopback mics are filtered out automatically. Check **Windows Privacy → Microphone** permissions and confirm a physical hardware mic is connected. |
| **Bundle checksum warning** | Run `./scripts/verify-bundle.ps1` to identify any missing or altered file in `models/` or `native/win-x64/`. |

---

## For Developers

### Manual Build & Tests
```powershell
dotnet build LocalWhisper.sln -c Release
dotnet src/LocalWhisper.Tests/bin/Release/net8.0/LocalWhisper.Tests.dll
```

### Rebuilding `tinyasr.dll` From Source (Optional)
```powershell
# Requires Rust stable (x86_64-pc-windows-msvc)
./scripts/build-tinyasr-win.ps1
```

### Roadmap
Contributions, bug reports, and real-world Hindi/English/Hinglish benchmarks are welcome:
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
