# Microsoft Store (MSIX) Publishing Setup

Publishing `LocalWhisper.msix` on the Microsoft Store gives everyday Windows users a **1-click install with free Microsoft code signing** (zero SmartScreen warnings, zero Defender ASR blocks, and silent background updates).

Every GitHub release already builds and attaches `LocalWhisper.msix` + `LocalWhisper.msix.sha256` automatically via `.github/workflows/release.yml`.

## One-Time Setup (Free — No Credit Card Required)

1. **Register a free individual developer account:**
   - Visit [storedeveloper.microsoft.com](https://storedeveloper.microsoft.com) and complete Microsoft Partner Center onboarding (free for individual developers in ~200 markets).
2. **Reserve the app name `LocalWhisper`:**
   - In Partner Center → **Apps and games** → **New product** → **MSIX or PWA app** → reserve **`LocalWhisper`**.
   - Open **Product management → Product Identity** and copy:
     - **Package/Identity/Name** (e.g. `Sterlites.LocalWhisper` or `12345Sterlites.LocalWhisper`)
     - **Package/Identity/Publisher** (e.g. `CN=XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX`)
3. **Set 2 repository variables in GitHub** (`Settings → Secrets and variables → Actions → Variables`):
   - `MSIX_PACKAGE_IDENTITY_NAME` = your Partner Center `Package/Identity/Name`
   - `MSIX_PUBLISHER` = your Partner Center `Package/Identity/Publisher`
4. **Upload `LocalWhisper.msix` to Partner Center:**
   - After your next GitHub release builds `LocalWhisper.msix` with your exact Store identity, upload `LocalWhisper.msix` in Partner Center and submit for certification (typically 1–3 business days).
   - Microsoft automatically signs the package with its own trusted Store certificate upon approval.
