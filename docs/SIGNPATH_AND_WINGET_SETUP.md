# Activating SignPath Foundation Code Signing & WinGet Distribution

Both **SignPath Foundation (free OSS Authenticode signing)** and **WinGet (`winget install Sterlites.LocalWhisper`)** are pre-wired in this repository. Follow the two checklists below to activate them.

---

## 1. Activate SignPath Foundation (Free OSS Authenticode Signing)

1. Apply at **https://signpath.org/open-source** with:
   - **Repository:** `https://github.com/Sterlites/LocalWhisper`
   - **License:** Apache 2.0
   - **Code Signing Policy URL:** `https://github.com/Sterlites/LocalWhisper/blob/main/CODE_SIGNING_POLICY.md`
   - **Build System:** GitHub Actions (`.github/workflows/release.yml`)
   - **Artifact:** Single portable Windows x64 Rust binary (`LocalWhisper.exe`)
2. Once approved, configure your SignPath dashboard:
   - **Project slug:** `localwhisper`
   - **Signing policy slug:** `release-signing`
   - **Artifact configuration slug:** `localwhisper-exe`
   - **Trusted build system:** GitHub Actions → `Sterlites/LocalWhisper` → `.github/workflows/release.yml`
3. Add these two values in **GitHub Repository Settings → Secrets and variables → Actions**:
   - **Secret:** `SIGNPATH_API_TOKEN` (from SignPath dashboard)
   - **Variable:** `SIGNPATH_ORG_ID` (your SignPath organization UUID)
4. Every subsequent release on `main` will automatically sign `LocalWhisper.exe`, verify `Get-AuthenticodeSignature` is `Valid`, and compute `LocalWhisper.exe.sha256` over the signed binary.

---

## 2. Submit Initial Package to WinGet (`microsoft/winget-pkgs`)

The official WinGet v1.6 portable manifests for `v0.6.0` are already generated and verified in:
`packaging/winget/manifests/s/Sterlites/LocalWhisper/0.6.0/`

### Option A — 1-Command Submission via `wingetcreate` (Recommended on Windows)
```powershell
winget install Microsoft.WingetCreate
wingetcreate submit packaging\winget\manifests\s\Sterlites\LocalWhisper\0.6.0
```

### Option B — Manual Fork & PR to `microsoft/winget-pkgs`
1. Fork [`microsoft/winget-pkgs`](https://github.com/microsoft/winget-pkgs).
2. Copy `packaging/winget/manifests/s/Sterlites/LocalWhisper/0.6.0/` into `manifests/s/Sterlites/LocalWhisper/0.6.0/` in your fork.
3. Open a PR titled `New package: Sterlites.LocalWhisper version 0.6.0`.

### Enable Automatic WinGet Updates on Every Future Release
Once the initial package is merged into `microsoft/winget-pkgs`:
1. Create a fine-grained or classic GitHub PAT with `public_repo` scope.
2. Save it in **GitHub Repository Settings → Secrets → Actions** as `WINGET_GITHUB_TOKEN`.
3. `.github/workflows/release.yml` will automatically open a WinGet update PR on every new `LocalWhisper` release.
