<p align="center">
  <img src="docs/brand-logo.svg" alt="Semester Logo" width="112" />
</p>

<h1 align="center">Semester</h1>

<p align="center">
  <strong>Local-first academic workspace for Windows &amp; Android, powered by a shared Rust and SQLite core.</strong><br />
  Track attendance, live timetables, IPU ExamWeb results, practicals, exam dates, and notes — all stored locally on your device with private 2-way Google Drive sync.
</p>

<p align="center">
  <a href="https://semester.kuberbassi.com/"><strong>Official Website &amp; Downloads</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/kuberbassi/semester/releases/latest"><strong>Latest Release</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="DOCUMENTATION.md"><strong>Architecture Docs</strong></a>
  &nbsp;&middot;&nbsp;
  <a href="BUILD_AND_RELEASE.md"><strong>Build &amp; Release Guide</strong></a>
</p>

---

## Downloads

Get the latest installers directly from [semester.kuberbassi.com](https://semester.kuberbassi.com/) or [GitHub Releases](https://github.com/kuberbassi/semester/releases/latest):

| Platform | Package | Requirements |
| :--- | :--- | :--- |
| **Windows Desktop** | Latest NSIS setup installer from GitHub Releases | Windows 10 / 11 (64-bit) |
| **Android** | Latest signed APK from GitHub Releases (ARM64 + x86_64) | Android 8.0+ (API 26+) |

---

## Key Features

- **Local-First Engine**: Shared Rust logic and SQLite storage across Windows and Android. Core workspace features work offline.
- **Dashboard & Bunk Guard**: Live liquid attendance gauges, safe-skip / recovery calculations, medical leave adjustments, and slot-ordered **Today's Classes** with real-time period indicators (`Red` done · `Green` active · `Blue` upcoming).
- **Timetable & Calendar Attendance**: Monday–Friday timetable builder with linked course classrooms, Monday–Sunday attendance calendar, Present / Absent / Medical / Substituted (linked to enrolled courses) / Cancelled tracking, and offline **2-Way QR Timetable Share & Camera Scanner**.
- **IPU ExamWeb Results Vault**: Direct `examweb.ggsipu.ac.in` sync with manual CAPTCHA verification, automatic profile linking, smart credit fallback (`Theory = 3`, `Lab / Engineering Graphics = 1`, `NUES / HVPE = 2`), CGPA/SGPA analytics, and printable PDF transcript export.
- **Academic Studio**: Rich notes & checklists with **Exam Mode** (Google-Calendar-style upcoming exam & practical alerts), Practicals/Assignments & Hardcopy tracker, and self-paced Online Courses tracker.
- **Private 2-Way Google Drive Sync**: Merges per-device snapshots in your hidden Google Drive `appDataFolder`, with empty-device upload protection and rolling backups. Concurrent edits use timestamp-based rules; see the [sync documentation](DOCUMENTATION.md#conflict-behavior-and-limits) for limitations.
- **Android Schedule Alerts**: Pre-class and exam reminders.
- **Built-In Local AI + Optional BYOK**: Instant offline academic assistant out of the box, plus optional bring-your-own Gemini or Groq API key encrypted locally.

---

## How it fits together

The Windows app uses React and a Tauri host; the Android app uses Jetpack Compose and calls the shared Rust core through UniFFI. Local SQLite holds each device's workspace. Google Drive sync is optional: when it runs, devices merge peer snapshots and publish their own state. The core contains attendance calculations, result parsing, QR sharing and merge rules, with platform-specific services around them.

```mermaid
flowchart LR
    W["Windows: React and Tauri"] --> CORE["Shared Rust core"]
    A["Android: Compose and UniFFI"] --> CORE
    CORE --> DB["Local SQLite workspace"]
    DB -. optional snapshots .-> DRIVE["Google Drive app data"]
```

The [architecture documentation](DOCUMENTATION.md#5-architecture-and-synchronization) includes diagrams, the offline and sync lifecycle, conflict and recovery limits, academic calculations and ExamWeb integration.

## Repository Structure

```text
semester/
├── semester-core/       # Shared Rust + SQLite workspace, math, IPU parser, QR & CRDT sync engine
├── src-tauri/           # Windows Desktop Tauri v2 backend (SQLite, DPAPI crypto, Drive sync, IPU)
├── frontend/            # React + TypeScript + Vite desktop UI
├── semester-android/    # Native Jetpack Compose Android app (UniFFI Rust bridge, CameraX QR)
├── docs/                # GitHub Pages download & landing site (https://semester.kuberbassi.com/)
├── scripts/             # Android build/deploy helper scripts
└── tests/               # Unit quality tests
```

---

## Building From Source

### Prerequisites
- **Node.js 22+**, **Rust stable**, **JDK 21**
- For Windows installers: **NSIS 3+**
- For Android: **Android SDK + NDK 27.2.12479018** and `cargo-ndk`

### Windows Desktop (Tauri v2)
```powershell
npm install
cargo test --manifest-path semester-core/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
npx @tauri-apps/cli@2 build --bundles nsis
```

### Android Release APK
```powershell
powershell -ExecutionPolicy Bypass -File scripts/android-dev.ps1 build -Release
```

### Publishing signed app updates
GitHub Actions builds and publishes both native apps on `vX.Y.Z` or `semester-vX.Y.Z` tags, or when **Release Native Apps** is run manually. CI needs the signing and OAuth repository secrets; local ignored key files are not available to GitHub-hosted runners. See [docs/RELEASING.md](docs/RELEASING.md) for setup details and one-time update migration notes. The Tauri updater signature is not an Authenticode publisher signature for Windows.

---

## License

Released under the [AGPL-3.0-only](LICENSE).


Copyright © 2025 Kuber Bassi. Original project source code is licensed under the [GNU Affero General Public License v3.0 only](LICENSE). Third-party components and assets retain their own licenses and notices.


## Code signing policy

See [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) for signing status, team roles, privacy policy, and verification details. Windows installers are currently unsigned and verified with SHA-256 checksums and GitHub Artifact Attestations (free SignPath Foundation signing deferred until broader community visibility).
