# LocalWhisper (Tier 0 — 100% Private Offline Dictation)

**LocalWhisper** is a completely standalone Windows x64 voice-dictation tray daemon powered by **TinyASR** (Apache 2.0, quantized INT4 Zipformer/Zapformer CPU-only models).

- **Zero cloud / zero API keys / zero `HttpClient`:** Audio and transcripts never leave your PC (`0 B sent`).
- **Zero dependency on GroqWhisper:** Completely independent sibling repository.
- **English + Hindi + Hinglish:** Bundles `en-ru-uk.tzf.gz` (`31.9 MiB`), `hi-mr-ur.tzf.gz` (`30.4 MiB`), `tinylid.bin.gz` (`3.7 MiB`), `tinypar.tpar.gz` (`0.7 MiB`), and `silero_vad.onnx.gz` (`1.9 MiB`) — all SHA-256 verified in `models/manifest.json`.
- **Same hotkeys + safe coexistence:** Keeps `Win+D`, `Win+Shift+D` (offline deterministic template prompt formatter), and `Esc`. Detects running `GroqWhisper` read-only via mutex in **both launch orders**, auto-pauses to avoid hook collisions, and opens a 3-option chooser dialog (**Use LocalWhisper**, **Run in Standby**, or **Keep GroqWhisper**).

## Honest Hinglish Note (Tier 0)
Each TinyASR session accepts **one language code** at a time (`en` or `hi`).
- **Inter-sentence Hinglish** (switching between English and Hindi clauses across pauses) works automatically via `hinglish_auto` (pause splitting + `tinylid` gated to `{en, hi}` with hysteresis).
- **Intra-sentence code-switching** (English words embedded mid-sentence inside a Hindi clause) is partially rescued via `glossary.txt` Devanagari alias rules (e.g., `एंटीग्रेविटी -> Antigravity`, `पीआर -> PR`), plus an optional deterministic **Hindi Romanized (`latin`)** script toggle.

## Quick Start (Windows 10/11 x64)
1. Build `native/win-x64/tinyasr.dll` once via GitHub Actions (`.github/workflows/build-native-win.yml`) **or** run `./scripts/build-tinyasr-win.ps1` on a PC with Rust MSVC installed.
2. Verify bundle integrity:
   ```powershell
   ./scripts/verify-bundle.ps1
   ```
3. Build & run LocalWhisper (`.NET 8 SDK`):
   ```powershell
   dotnet build src/LocalWhisper.App/LocalWhisper.App.csproj -c Release -r win-x64
   ```
4. Optional air-gap audit while running:
   ```powershell
   ./scripts/verify-airgap.ps1
   ```

## Hotkeys & Tray Controls
- **`Win+D`**: Start/stop offline dictation (`hinglish_auto` default).
- **`Win+Shift+D`**: Start/stop **Offline Template Prompt Mode** (`prompts/offline_templates.md`, zero LLM).
- **`Esc`**: Cancel recording.
- **Tray → Language Mode**: `Hinglish (Auto per-clause EN/HI)`, `English Only`, `Hindi Only`, `Auto (Whole Utterance EN/HI)`.
- **Tray → Hindi Output: Romanized (Latin)**: Toggles Devanagari vs. Romanized Latin output.
- **Tray → Daemon Coexistence**: Check/switch between `LocalWhisper` and `GroqWhisper`.

## License & Attribution
- `tinyasr` runtime & models: **Apache License 2.0** (pinned commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`).
- See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for YODAS v3 (CC BY 3.0) and Silero VAD (MIT) attributions.
