# LocalWhisper

**Fast, private voice dictation for Windows — press `Win + D`, speak in English, Hindi, or Hinglish, and watch your words appear in any app. 100% offline, with zero accounts, zero API keys, and zero setup.**

[![Latest Release](https://img.shields.io/github/v/release/Sterlites/LocalWhisper?color=38bdf8&label=release)](https://github.com/Sterlites/LocalWhisper/releases/latest)
[![Total Downloads](https://img.shields.io/github/downloads/Sterlites/LocalWhisper/total?color=10b981&label=downloads)](https://github.com/Sterlites/LocalWhisper/releases)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-10b981.svg)](LICENSE)
[![Platform: Windows 10/11 x64](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0f172a.svg)](#system-requirements)
[![Runtime: 100% Offline](https://img.shields.io/badge/egress-0%20bytes-10b981.svg)](#privacy--security-guarantees)
[![CI](https://github.com/Sterlites/LocalWhisper/actions/workflows/ci.yml/badge.svg)](https://github.com/Sterlites/LocalWhisper/actions/workflows/ci.yml)

Open-sourced by **[Sterlites.com](https://sterlites.com)**. Everything — including all speech recognition models — lives inside one standalone `LocalWhisper.exe` that runs on your CPU in ~200 ms.

<p align="center">
  <img src="docs/assets/localwhisper-demo.gif" alt="LocalWhisper Windows glassmorphism offline voice dictation demo" width="100%" />
</p>

| Latency | Speed (RTF) | Memory | Binary Size | Network Egress |
| :---: | :---: | :---: | :---: | :---: |
| **~150–300 ms** | **0.06×–0.12×** | **~210 MB RAM** | **75 MB single EXE** | **0 bytes** |

---

## Get Started in 10 Seconds

### Option 1: One-Line Install *(Recommended)*

Open **PowerShell** (press `Win`, type `PowerShell`, press Enter) and paste:

```powershell
irm https://raw.githubusercontent.com/Sterlites/LocalWhisper/main/install.ps1 | iex
```

This downloads the latest `LocalWhisper.exe`, verifies its SHA-256 checksum, adds **LocalWhisper** to your Start Menu, and launches it automatically.

### Option 2: Direct Download

Download **[`LocalWhisper.exe`](https://github.com/Sterlites/LocalWhisper/releases/latest/download/LocalWhisper.exe)** from [GitHub Releases](https://github.com/Sterlites/LocalWhisper/releases) and double-click it — no installer wizard, no Python, no GPU, and no model downloads needed.

> **First-time Windows prompt:** Because direct downloads aren't code-signed yet, Windows may show *"Windows protected your PC"* — click **More info → Run anyway** (or use Option 1 above). Official **WinGet** ([PR #524323](https://github.com/microsoft/winget-pkgs/pull/524323)), **Microsoft Store** (MSIX), and **SignPath Foundation** code signing are in progress to remove this prompt completely.

---

## How to Use LocalWhisper

1. **Press `Win + D`** anywhere on Windows — a floating glass waveform pill appears at the top of your screen.
2. **Speak naturally** in English, Hindi, or Hinglish.
3. **Press `Win + D` again** — your transcript is pasted straight into whatever app you're typing in (press `Esc` anytime to cancel).
4. **Click the system tray icon** to switch language mode, toggle Hindi script (`नमस्ते` vs. `namaste`), view offline stats, or click **Check & Update to Latest Release** for one-click updates.

---

## Controls & Shortcuts

| Shortcut / Menu | What It Does |
| --- | --- |
| **`Win + D`** | Start or stop dictation |
| **`Win + Shift + D`** | Start or stop **Offline Prompt Mode** (formats speech with your local templates) |
| **`Esc`** | Cancel the current recording |
| **Tray → Language Mode** | Switch between `Hinglish (Auto)`, `English Only`, `Hindi Only`, or `Auto (Whole Utterance)` |
| **Tray → Hindi Output** | Switch between Devanagari (`नमस्ते`) and Romanized Latin (`namaste`) |
| **Tray → Check & Update** | Live 5-step glassmorphism updater with SHA-256 verification and automatic rollback |
| **Tray → Pause / Exit** | Temporarily restore default `Win + D` or exit cleanly |

---

## Why People Use LocalWhisper

- **100% private & offline:** Zero audio, transcripts, or telemetry ever leave your PC. Nothing is extracted to `%TEMP%`, and clipboard writes block Windows Cloud Clipboard sync.
- **Instant & lightweight:** Runs on any modern x64 CPU (~210 MB RAM, no GPU required) with ~150–300 ms typical transcription latency.
- **Zero-install portable:** Keep `LocalWhisper.exe` anywhere; optional `config.local.json`, `glossary.txt`, and `prompts/offline_templates.md` live right next to it (or in `%LOCALAPPDATA%\LocalWhisper`).

---

## System Requirements

- **OS:** Windows 10 (21H2+) or Windows 11 (64-bit)
- **CPU:** Any x64 CPU with AVX2 (no GPU required)
- **RAM:** ~400 MB free

---

<details>
<summary><strong>Technical Details, SHA-256 Verification & Building From Source</strong></summary>

### Verify SHA-256 Checksum

Download [`LocalWhisper.exe.sha256`](https://github.com/Sterlites/LocalWhisper/releases/latest/download/LocalWhisper.exe.sha256) and compare against your local file in PowerShell:

```powershell
$sha = [System.Security.Cryptography.SHA256]::Create()
$fs = [System.IO.File]::OpenRead("$env:LOCALAPPDATA\LocalWhisper\LocalWhisper.exe")
try { ([BitConverter]::ToString($sha.ComputeHash($fs)) -replace '-', '').ToLowerInvariant() } finally { $fs.Dispose(); $sha.Dispose() }
```

### Privacy & Security Guarantees

- **Zero network stack in the binary:** No networking crates (`reqwest`, `ureq`, `hyper`, `std::net`, `winhttp`, `wininet`) exist anywhere in `LocalWhisper.exe` (enforced by CI air-gap audit).
- **In-memory models:** All 5 quantized models (`en-ru-uk`, `hi-mr-ur`, `tinylid`, `tinypar`, `silero_vad`) are statically embedded and decompressed strictly in memory.
- **Transcript-free logs:** `daemon.log` and `perf.log` record timings and operational events only — never spoken text.
- **Reproducible runtime:** Statically links [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr) pinned to commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` (API v10).

### Building From Source (Rust >= 1.85)

```powershell
cd rust
cargo test --workspace
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --target x86_64-pc-windows-msvc --bin LocalWhisper
```

### Automated Releases & Packaging

Every qualifying push to `main` automatically computes SemVer from Conventional Commits, builds the statically linked `LocalWhisper.exe` + Store-ready `LocalWhisper.msix`, verifies zero non-OS DLL imports via `dumpbin /dependents`, publishes checksums to GitHub Releases, and updates WinGet. See [`docs/MICROSOFT_STORE_SETUP.md`](docs/MICROSOFT_STORE_SETUP.md) and [`docs/SIGNPATH_AND_WINGET_SETUP.md`](docs/SIGNPATH_AND_WINGET_SETUP.md).

The legacy C# / `.NET 8` launcher remains available under `src/` for reference.

</details>

---

## License & Code Signing

- **License:** [Apache License 2.0](LICENSE) · Built on [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr), [`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR), YODAS v3, and Silero VAD ([`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)).
- **Code Signing Policy:** Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/) *(pipeline pre-configured in [`.github/workflows/release.yml`](.github/workflows/release.yml); see [`CODE_SIGNING_POLICY.md`](CODE_SIGNING_POLICY.md))*.

> **Release Updates & Code Signing:** Star this repository to receive release notifications in your GitHub feed and help LocalWhisper meet [SignPath Foundation](https://signpath.org/)'s open-source adoption threshold for free Windows Authenticode code signing. Follow **[@Sterlites](https://github.com/Sterlites)** for upcoming local-first tools.
