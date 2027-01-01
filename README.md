# LocalWhisper

**Fast, private, zero-install voice dictation for Windows — one standalone `LocalWhisper.exe` with all models statically embedded, running 100% offline on CPU.**

[![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-10b981.svg)](LICENSE)
[![Platform: Windows 10/11 x64](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0f172a.svg)](#system-requirements)
[![Runtime: 100% Offline](https://img.shields.io/badge/egress-0%20bytes-10b981.svg)](#privacy--security-guarantees)
[![Engine: TinyASR INT4](https://img.shields.io/badge/engine-TinyASR%20(API%20v10)-334155.svg)](THIRD_PARTY_NOTICES.md)
[![CI](https://github.com/Sterlites/LocalWhisper/actions/workflows/ci.yml/badge.svg)](https://github.com/Sterlites/LocalWhisper/actions/workflows/ci.yml)

Open-sourced by **[Sterlites.com](https://sterlites.com)** — instant desktop-class speech-to-text with zero accounts, zero API keys, zero GPUs, zero runtime installers, and zero bytes leaving your machine.

---

## One-Click Download — Just Download & Run (Windows x64)

> **Single Portable Executable — Zero Setup Required:** Download [`LocalWhisper.exe`](https://github.com/Sterlites/LocalWhisper/releases/latest/download/LocalWhisper.exe) and double-click it directly on Windows 10/11 x64. **No installation, no setup wizard, no internet connection, no API keys, no external LLM, no GPU, no `.NET` runtime, no VC++ Redistributable, and no external DLLs** are required — all speech recognition models are embedded inside the single `.exe`.

- **Direct Download (Latest Release):** [`LocalWhisper.exe`](https://github.com/Sterlites/LocalWhisper/releases/latest/download/LocalWhisper.exe)
- **SHA-256 Checksum:** [`LocalWhisper.exe.sha256`](https://github.com/Sterlites/LocalWhisper/releases/latest/download/LocalWhisper.exe.sha256)
- **All Releases:** [GitHub Releases](https://github.com/Sterlites/LocalWhisper/releases)
- **WinGet (Windows Package Manager):** `winget install Sterlites.LocalWhisper` *(pending review in [microsoft/winget-pkgs#524323](https://github.com/microsoft/winget-pkgs/pull/524323); future releases auto-publish via GitHub Actions)*

### Recommended Quick Install (PowerShell — No Browser Mark-of-the-Web)

Until WinGet PR #524323 merges and SignPath Authenticode signing is active, installing via PowerShell avoids browser Mark-of-the-Web flags:

```powershell
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\LocalWhisper" | Out-Null
Invoke-WebRequest -Uri "https://github.com/Sterlites/LocalWhisper/releases/latest/download/LocalWhisper.exe" -OutFile "$env:LOCALAPPDATA\LocalWhisper\LocalWhisper.exe"
Start-Process "$env:LOCALAPPDATA\LocalWhisper\LocalWhisper.exe"
```

Verify SHA-256 integrity (works on all Windows PowerShell / PowerShell 7 installations):

```powershell
$sha = [System.Security.Cryptography.SHA256]::Create()
$fs = [System.IO.File]::OpenRead("$env:LOCALAPPDATA\LocalWhisper\LocalWhisper.exe")
try { ([BitConverter]::ToString($sha.ComputeHash($fs)) -replace '-', '').ToLowerInvariant() } finally { $fs.Dispose(); $sha.Dispose() }
```

> **Windows SmartScreen & Code Signing Status:** Because `LocalWhisper.exe` is currently unsigned, direct browser downloads may trigger Windows SmartScreen (*"Windows protected your PC"* → click **More info → Run anyway**) or strict Windows Defender ASR / Smart App Control / AppLocker blocks. Two permanent fixes are underway:
> 1. **WinGet (`winget install Sterlites.LocalWhisper`):** Submitted in [microsoft/winget-pkgs#524323](https://github.com/microsoft/winget-pkgs/pull/524323) (under Microsoft validation & moderator review — typically 1–2 business days for a first-time package).
> 2. **Authenticode Code Signing (SignPath Foundation):** CI signing pipeline is pre-configured in [`.github/workflows/release.yml`](.github/workflows/release.yml) and ready to activate once the open-source signing application is approved.
>
> **Built-In Self-Updater:** Once installed, click **Check & Update to Latest Release** in the tray panel for a live 5-step glassmorphism update with automatic SHA-256 verification and rollback protection.

---

## Portable Usage & Optional User Overrides

Double-click **`LocalWhisper.exe`** anywhere on your PC to launch directly into the system tray with no console window. All 5 quantized models (`en-ru-uk`, `hi-mr-ur`, `tinylid`, `tinypar`, `silero_vad`) are statically embedded inside the binary, SHA-256 verified at startup, and decompressed strictly in memory (zero extraction to `%TEMP%`).

Optional user customization files are read automatically from the folder next to `LocalWhisper.exe` (falling back to `%LOCALAPPDATA%\LocalWhisper` if the executable directory is read-only):

- `config.local.json` — personal settings written by the tray UI
- `glossary.txt` — custom exact-case terms and Devanagari/Hinglish alias rescue rules (`variant -> Canonical`)
- `prompts/offline_templates.md` — deterministic zero-LLM templates for `Win+Shift+D`

---

## Hotkeys & Tray Controls

| Binding / Control | Action |
| --- | --- |
| **`Win+D`** | Start / stop offline dictation (suppresses Windows Show Desktop & Start menu while active) |
| **`Win+Shift+D`** | Start / stop **Offline Template Prompt Mode** (deterministic formatting, zero LLM) |
| **`Esc`** | Cancel the active recording |
| **Tray → Language Mode** | `Hinglish (Auto per-clause)`, `English Only`, `Hindi Only`, `Auto (Whole Utterance)` |
| **Tray → Hindi Output** | Toggle Devanagari (`नमस्ते`) vs. Romanized Latin (`namaste`) |
| **Tray → Live Streaming** | `Off (Final Pass Only)`, `HUD Caption Preview`, `Live Commit-to-App Typing` |
| **Tray → Audio & Output** | Toggle Always-Warm Mic (350 ms pre-roll), Instant Ghost Paste (`Ctrl+V`), or diagnostic `last_capture.wav` |
| **Tray → Offline Stats & Privacy** | Inspect version, loaded packs, RAM usage, latency/RTF, daily clip/word count, and `0 B sent` |
| **Tray → Daemon Coexistence** | Detect or cleanly switch with a running `GroqWhisper` daemon |
| **Tray → Pause Hotkeys / Exit** | Temporarily restore native Windows `Win+D` or cleanly exit & purge transient logs |

---

## System Requirements

| Requirement | Minimum |
| --- | --- |
| **OS** | Windows 10 (21H2+) or Windows 11, x64 |
| **CPU** | Any x64 CPU with AVX2 (auto-dispatches AVX-512 VNNI / AVX-VNNI when available) |
| **GPU** | None required (CPU-only) |
| **RAM** | ~400 MB free with EN + HI + TinyLID + TinyPar + Silero VAD warm |
| **External Dependencies** | None (statically linked MSVC CRT `/MT` + statically linked TinyASR) |

---

## Privacy & Security Guarantees

- **Zero network stack:** No networking crates (`reqwest`, `ureq`, `hyper`, `std::net`, `winhttp`, `wininet`) or HTTP clients anywhere in the Rust or legacy `.NET` codebases (enforced by CI static air-gap audit).
- **Zero temp extraction:** Embedded models decompress strictly in memory.
- **Transcript-free diagnostics:** `daemon.log` and `perf.log` record timings, pack IDs, and operational events only — never spoken text.
- **Cloud-clipboard blocked:** Every clipboard write sets `CanUploadToCloudClipboard = 0`.
- **Reproducible upstream runtime:** Statically links `dkaraush/tinyasr` pinned to commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` (API v10).

---

## Automated Versioned Releases (GitHub Actions)

Every qualifying push to `main` touching `rust/**`, `models/**`, `config.json`, `glossary.txt`, `prompts/**`, or `.github/workflows/release.yml` automatically:

1. Computes the next SemVer tag (`vX.Y.Z`) from Conventional Commits (`feat!:` / `BREAKING CHANGE:` → major, `feat:` → minor, other fixes/updates → patch; starts at `v0.1.0`).
2. Builds `LocalWhisper.exe` on `windows-latest` with `-C target-feature=+crt-static` and injects the version into PE `VERSIONINFO` and runtime display without pushing a bump commit back to `main`.
3. Verifies zero non-OS DLL dependencies via `dumpbin /dependents`, generates `LocalWhisper.exe.sha256`, tags `vX.Y.Z`, and publishes the GitHub Release.

---

## Building From Source (Rust)

Requires Rust >= 1.85 (edition 2024):

```powershell
cd rust
cargo test --workspace
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --target x86_64-pc-windows-msvc --bin LocalWhisper
```

---

## Legacy .NET 8 Launcher (Reference)

The original C# / `.NET 8` WinForms implementation remains intact under `src/` alongside the `Install-LocalWhisper.cmd` / `Start-LocalWhisper.cmd` / `Stop-LocalWhisper.cmd` / `Uninstall-LocalWhisper.cmd` launchers as a read-only fallback until the Rust single-binary release completes full Windows smoke testing.

---

## License & Attribution

Released under the **[Apache License 2.0](LICENSE)**. Built on [`dkaraush/tinyasr`](https://github.com/dkaraush/tinyasr) (pinned commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`), [`TelegramMessenger/TinyASR`](https://huggingface.co/TelegramMessenger/TinyASR), YODAS v3, and Silero VAD. See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

---

## Code Signing Policy

Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/) *(CI signing pipeline pre-configured in [`.github/workflows/release.yml`](.github/workflows/release.yml); see [`CODE_SIGNING_POLICY.md`](CODE_SIGNING_POLICY.md) and [`docs/SIGNPATH_AND_WINGET_SETUP.md`](docs/SIGNPATH_AND_WINGET_SETUP.md))*.
