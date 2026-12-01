# Semester — Self-Service Build & Release Guide

Simple, copy-paste commands to build, test, and publish new **Windows** and **Android** releases yourself anytime (no AI needed).

---

## 0. Secrets & Keystore Backup (If Setting Up a New PC)

Your signing keystore and Google Drive OAuth `.env` are backed up on your 1 TB HDD at `D:\05-Backups\Semester-Keys\`. Never commit these to Git.

To restore on a fresh PC:
1. Copy `release-keystore.jks` → `semester-android/release-keystore.jks`
2. Copy `keystore.properties` → `semester-android/keystore.properties`
3. Copy `root.env` → `.env` (repo root)

---

## 1. Choose a Release Version

The **Release Native Apps** workflow owns production versioning. Push either a `vX.Y.Z` or `semester-vX.Y.Z` tag, or run the workflow manually with `release_version: X.Y.Z` (without a prefix). It sets the Windows and Android versions consistently and allocates Android's increasing `versionCode`; do not edit version fields by hand for a workflow release. Local `.env`, keystore, and Tauri signing files are not visible to GitHub Actions; configure the repository secrets described in [docs/RELEASING.md](docs/RELEASING.md).

---
## 2. Run All Tests

```powershell
cargo test --manifest-path semester-core/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm.cmd run test:unit
npm.cmd run build --workspace frontend
```

The **Code quality** GitHub Actions workflow runs the shared Rust tests, Windows desktop backend tests, and frontend tests/build on pushes and pull requests. It does not publish installers.

---

## 3. Build Signed Android Release APK

- **If you changed Rust code (`semester-core/`):**
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts\android-dev.ps1 build -Release
  ```
- **If you only changed Kotlin/UI (`semester-android/`):**
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts\android-dev.ps1 build -Release -SkipRust
  ```

**Output APK:** `semester-android\app\build\outputs\apk\release\app-release.apk`

**Verify release signature:**
```powershell
& "$env:LOCALAPPDATA\Android\Sdk\build-tools\36.0.0\apksigner.bat" verify --print-certs semester-android\app\build\outputs\apk\release\app-release.apk
```

**Install in-place on your phone (keeps all your data):**
```powershell
adb install -r semester-android\app\build\outputs\apk\release\app-release.apk
```
*(Never run `adb shell pm clear com.semester.app` unless you intentionally want to wipe phone data.)*

---

## 4. Build Windows Desktop (.exe + NSIS Installer)

```powershell
# Install once if NSIS is not already available.
choco install nsis --yes --no-progress

npx.cmd @tauri-apps/cli@2 build --bundles nsis
```

**Outputs:**
- Installer: `src-tauri\target\release\bundle\nsis\Semester_<VERSION>_x64-setup.exe`
- Portable: `src-tauri\target\release\Semester.exe`

**(The Tauri updater signature is separate from Windows Authenticode code signing. See `docs/RELEASING.md` for GitHub Actions release secrets.)*

---

## 5. Commit & Push Code to GitHub

Always check `git status` first to make sure `.env`, `*.jks`, `keystore.properties`, `*.db`, `*.apk`, and `*.exe` are NOT listed:

```powershell
git status --short
git add -A
git commit -m "your short update message"
git push origin main
```

GitHub Actions runs **Code quality** on pushes and pull requests, including Rust core, Windows desktop backend, and frontend checks. Changes under `docs/` deploy to **https://semester.kuberbassi.com/**. Native installers are built only by **Release Native Apps** after a supported tag push or manual workflow run.

---

## 6. Publish a New GitHub Release

Use the workflow so the APK checksum manifest and signed Tauri `latest.json` are generated and uploaded with the installers. A manual `gh release create` that only uploads EXE/APK files leaves both in-app update feeds unavailable.

To publish from a tag:

```powershell
$ver = "1.1.0"
git tag "semester-v$ver"
git push origin "semester-v$ver"
```

You can also use a `v$ver` tag. Or open **Actions → Release Native Apps → Run workflow** and enter the version without a prefix. The workflow builds the Windows NSIS installer and Android APK on GitHub, then publishes them with both update manifests. The Tauri updater signature is not Windows Authenticode code signing. The landing page reads the latest GitHub release for its download links.