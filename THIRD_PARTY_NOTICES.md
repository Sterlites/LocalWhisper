# Third-Party Notices

LocalWhisper includes or relies on the following open-source software and models:

## 1. TinyASR (`dkaraush/tinyasr` & `TelegramMessenger/TinyASR`)
- **Pinned Commit:** `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`
- **License:** Apache License 2.0 (see `LICENSE`)
- **Included Components:**
  - `native/win-x64/include/tinyasr.h`, `native/win-x64/include/tinylid.h`
  - `native/win-x64/tinyasr.dll` (built from upstream source with `c-api` feature)
  - `models/en-ru-uk.tzf.gz`, `models/hi-mr-ur.tzf.gz`, `models/tinylid.bin.gz`, `models/tinypar.tpar.gz`
- **Dataset Attribution:** TinyASR models were trained primarily on YODAS v3 (ESPnet, CC BY 3.0), a corpus of Creative Commons-licensed YouTube audio.

## 2. Silero VAD (`silero_vad.onnx.gz`)
- **License:** MIT License
- **Source:** Bundled with `TelegramMessenger/TinyASR` / Silero Team.

## 3. Rust Single-Binary Build Crates (`rust/`)
- **TinyASR (Static Link):** `dkaraush/tinyasr` pinned at commit `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` (`Apache-2.0`), linked statically into `LocalWhisper.exe` (no external `tinyasr.dll`).
- **Core Rust Dependencies:** `windows` (MIT / Apache-2.0), `flate2` (MIT / Apache-2.0), `serde` / `serde_json` (MIT / Apache-2.0), `sha2` (MIT / Apache-2.0), `chrono` (MIT / Apache-2.0), `winres` (MIT). Zero networking or telemetry crates are included.
