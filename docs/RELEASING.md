# Releasing Semester

Releases are fully automated via [`.github/workflows/release.yml`](../.github/workflows/release.yml).

## How the pipeline works

1. **Trigger**: Every push to `main` (ignoring `docs/**`, `**/*.md`, `site/**`, `.github/release-notes/**`, and commits containing `[skip ci]` or `chore(release)`).
2. **`prepare`**: Runs `node scripts/release/next-version.mjs <bump>` against existing `vX.Y.Z` tags to compute the next strict 3-part SemVer (default: `patch`). Skips if `HEAD` already has a `v*` tag.
3. **Parallel builds**:
   - `build-windows` stamps versions via `scripts/release/set-version.mjs`, runs Rust tests, builds the per-user NSIS installer (`installMode = "currentUser"`), and renames it to `Semester-X.Y.Z-windows-x64-setup.exe`.
   - `build-android` stamps versions (`versionCode = X*1000000 + Y*1000 + Z`), tests `semester-core`, builds the Rust Android libs + UniFFI bindings, builds & signs the release APK, verifies the signing certificate SHA-256, and renames it to `Semester-X.Y.Z-android-universal.apk`.
4. **`release`** (runs only after **all** platform builds succeed):
   - Generates `checksums-sha256.txt`.
   - Creates tag `vX.Y.Z` and publishes the GitHub Release with auto-generated notes.
   - Commits the stamped version files back to `main` with `chore(release): vX.Y.Z [skip ci]`.

Existing **Code quality** (`quality.yml`) and **Pages** (`pages.yml`) workflows remain separate.

## Release artifacts

- `Semester-X.Y.Z-windows-x64-setup.exe` (per-user NSIS, silent auto-update via `/S /UPDATE /R`)
- `Semester-X.Y.Z-android-universal.apk` (release-signed, in-app `PackageInstaller` updater)
- `checksums-sha256.txt`

## Forcing a minor or major bump

Run the **Release** workflow manually (`workflow_dispatch`) in GitHub Actions and choose `bump`: `patch` (default), `minor`, or `major`.

## Required repository secrets

- `GOOGLE_DESKTOP_CLIENT_ID`
- `GOOGLE_DESKTOP_CLIENT_SECRET`
- `ANDROID_KEYSTORE_BASE64`
- `ANDROID_KEYSTORE_PASSWORD`
- `ANDROID_KEY_ALIAS`
- `ANDROID_KEY_PASSWORD`

The Android build fails immediately if any signing secret is missing (it never falls back to debug signing for releases). Desktop updates use GitHub Releases API SHA-256 digests directly, so `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` are no longer required.

Set the Drive credentials from `.env` and the Android signing secrets from `semester-android/` using `gh secret set` (without printing secret values):

```powershell
$google = ConvertFrom-StringData (Get-Content '.env' -Raw)
$google['GOOGLE_DESKTOP_CLIENT_ID'].Trim().Trim([char[]]@(34, 39)) | gh secret set GOOGLE_DESKTOP_CLIENT_ID --repo kuberbassi/semester
$google['GOOGLE_DESKTOP_CLIENT_SECRET'].Trim().Trim([char[]]@(34, 39)) | gh secret set GOOGLE_DESKTOP_CLIENT_SECRET --repo kuberbassi/semester

[Convert]::ToBase64String([IO.File]::ReadAllBytes('semester-android/release-keystore.jks')) | gh secret set ANDROID_KEYSTORE_BASE64 --repo kuberbassi/semester
$signing = ConvertFrom-StringData (Get-Content 'semester-android/keystore.properties' -Raw)
$signing['storePassword'] | gh secret set ANDROID_KEYSTORE_PASSWORD --repo kuberbassi/semester
$signing['keyAlias'] | gh secret set ANDROID_KEY_ALIAS --repo kuberbassi/semester
$signing['keyPassword'] | gh secret set ANDROID_KEY_PASSWORD --repo kuberbassi/semester
```


## Ed25519 Checksum Signing Public Key
Releases automatically sign `checksums-sha256.txt` → `checksums-sha256.txt.sig` using the repository's `UPDATE_SIGNING_PRIVATE_KEY` secret. Verify with:
```sh
node scripts/release/sign-checksums.mjs --verify checksums-sha256.txt checksums-sha256.txt.sig MCowBQYDK2VwAyEAimAJ8pMqOmExuQNUjeF1AIj7NJBqrvf3vjRpcJ795E4=
```
