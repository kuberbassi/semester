# Native app releases

Release a matching Windows installer and Android APK by pushing a `vX.Y.Z` or `semester-vX.Y.Z` tag. You can also run **Release Native Apps** manually and provide `release_version` without a prefix. The release workflow builds both apps on GitHub, creates the Android SHA-256 manifest and Tauri signature manifest, and publishes all assets to GitHub Releases.

The **Code quality** workflow runs on pushes and pull requests. It tests the shared Rust core, the Windows desktop backend, and the frontend; it does not produce release installers. The Pages workflow deploys `docs/` and does not need the native release secrets. GitHub-hosted runners cannot read ignored files from your local checkout, so native releases use the repository Actions secrets below.

The landing page serves its Framer Motion bundle from `docs/vendor/` so it does not rely on an external module CDN. After updating the installed Framer Motion dependency, run `npm run build:landing-motion` from the repository root and commit the generated bundle. Lenis continues to load separately and falls back to native scrolling if unavailable.

## Required GitHub Actions secrets

The release workflow deliberately stops if release signing or Google Drive OAuth credentials are missing. Android must use the same keystore that signed the installed production APK; Tauri updater artifacts must use the private key that matches the public key committed in `src-tauri/tauri.conf.json`. Both native builds also need the same `GOOGLE_DESKTOP_CLIENT_ID` and `GOOGLE_DESKTOP_CLIENT_SECRET` already used by local builds, or Drive sign-in would be absent from the release.

The required repository Actions secret names are:

- `GOOGLE_DESKTOP_CLIENT_ID`
- `GOOGLE_DESKTOP_CLIENT_SECRET`
- `ANDROID_KEYSTORE_BASE64`
- `ANDROID_KEYSTORE_PASSWORD`
- `ANDROID_KEY_ALIAS`
- `ANDROID_KEY_PASSWORD`
- `TAURI_SIGNING_PRIVATE_KEY`
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`

The Tauri updater signature is not a Windows Authenticode signature. No Windows publisher certificate is configured, so Windows may display an unknown-publisher or SmartScreen warning.

Set the Drive credentials from the ignored root `.env` file without printing their values:

```powershell
$google = ConvertFrom-StringData (Get-Content '.env' -Raw)
$google['GOOGLE_DESKTOP_CLIENT_ID'].Trim().Trim([char[]]@(34, 39)) | gh secret set GOOGLE_DESKTOP_CLIENT_ID --repo kuberbassi/semester
$google['GOOGLE_DESKTOP_CLIENT_SECRET'].Trim().Trim([char[]]@(34, 39)) | gh secret set GOOGLE_DESKTOP_CLIENT_SECRET --repo kuberbassi/semester
```

For this checkout, the generated Tauri keypair is stored locally under the ignored `src-tauri/.tauri/` directory. Back up the private key and its password securely. From PowerShell with `gh` authenticated to `kuberbassi/semester`, set the Tauri secrets without printing their values:

```powershell
Get-Content -Raw src-tauri/.tauri/semester.key | gh secret set TAURI_SIGNING_PRIVATE_KEY --repo kuberbassi/semester
Get-Content -Raw src-tauri/.tauri/semester.key.password | gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo kuberbassi/semester
```

Set the Android secrets from the existing production files. Do not replace the release keystore with a debug key; Android will reject an in-place update if the signer changes.

```powershell
[Convert]::ToBase64String([IO.File]::ReadAllBytes('semester-android/release-keystore.jks')) | gh secret set ANDROID_KEYSTORE_BASE64 --repo kuberbassi/semester
$signing = ConvertFrom-StringData (Get-Content 'semester-android/keystore.properties' -Raw)
$signing['storePassword'] | gh secret set ANDROID_KEYSTORE_PASSWORD --repo kuberbassi/semester
$signing['keyAlias'] | gh secret set ANDROID_KEY_ALIAS --repo kuberbassi/semester
$signing['keyPassword'] | gh secret set ANDROID_KEY_PASSWORD --repo kuberbassi/semester
```

The Android update flow reads `android-latest.json`, accepts only the Semester GitHub Releases download path, checks the downloaded APK's SHA-256, and then opens Android's package installer. Android verifies the APK signer and version before installation. The Windows updater verifies a Tauri signature and only downloads after the user chooses **Install & restart**.

The first signed release adds updater support to existing installations. People on earlier builds need to install that release once from the landing page; later releases can install through each app.
