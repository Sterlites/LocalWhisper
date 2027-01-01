# Code Signing Policy

Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

## Scope & Signing Eligibility

- **Signed Artifacts:** Only official Windows x64 release binaries (`LocalWhisper.exe`) built from the `main` branch of [`Sterlites/LocalWhisper`](https://github.com/Sterlites/LocalWhisper) by GitHub Actions (`.github/workflows/release.yml`) are eligible for code signing.
- **No Local / Ad-Hoc Signing:** No developer or maintainer has direct access to private signing keys. All signing requests are submitted exclusively by GitHub Actions on verified release builds.

## Roles & Responsibilities

- **Committers & Reviewers:** Repository maintainers of `Sterlites/LocalWhisper` review all pull requests before merging to `main`.
- **Approvers:** Release signing requests in SignPath are approved by repository maintainers after confirming all CI checks pass (`test-core`, `test-rust`, `build-win-app`, `build-rust-win`).

## Build Provenance & Security Controls

Every signed `LocalWhisper.exe` build must pass the following automated checks in GitHub Actions prior to signing:

1. **Pinned Upstream Dependencies:** `dkaraush/tinyasr` is pinned to an exact Git commit SHA (`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`).
2. **Embedded Model Integrity:** All 5 quantized offline neural models are verified against SHA-256 digests in [`models/manifest.json`](models/manifest.json).
3. **Zero-Network Static Audit:** `dumpbin /dependents` and Cargo dependency audits verify that `LocalWhisper.exe` links zero networking libraries and zero non-OS runtime DLLs.
4. **Post-Signing Checksum:** `LocalWhisper.exe.sha256` is computed **after** Authenticode signing so users and the opt-in updater verify the exact signed release binary.

## Privacy Policy

LocalWhisper processes all audio and speech-to-text recognition **100% locally on the user's device**. The application transmits zero audio, zero transcripts, and zero telemetry to any external server. The only optional network request is an explicit user-confirmed read-only check against GitHub Releases when the user clicks **Check & Update to Latest**. See [`SECURITY.md`](SECURITY.md) for vulnerability reporting.
