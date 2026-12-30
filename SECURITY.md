# Security Policy

LocalWhisper is designed to operate **100% offline** with zero outbound network access, zero API keys, and zero telemetry.

## Reporting a Vulnerability

If you discover a security or privacy issue (for example: unexpected network egress, clipboard leakage, checksum bypass, or unsafe native memory handling), please report it privately through **GitHub Security Advisories** on this repository rather than opening a public issue.

Please include:
- A concise description of the issue and potential impact
- Steps to reproduce or a minimal proof of concept
- Your Windows version and LocalWhisper commit SHA

## Scope Notes

- All runtime binaries and quantized model artifacts are pinned by SHA-256 in [`models/manifest.json`](models/manifest.json).
- `native/win-x64/tinyasr.dll` is built reproducibly by GitHub Actions from an exact pinned commit of `dkaraush/tinyasr`.
- Local diagnostic files (`config.local.json`, `daemon.log`, `perf.log`, `last_capture.wav`) are gitignored by default and never meant to be committed or shared.
