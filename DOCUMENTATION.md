# Semester — Architecture & Technical Documentation

Semester is a local-first, cross-platform academic workspace for **Windows Desktop** (Tauri v2 + React + Rust) and **Android** (Jetpack Compose + Kotlin + Rust via UniFFI).

Website & Downloads: [https://semester.kuberbassi.com/](https://semester.kuberbassi.com/)

---

## 1. Repository Layout

| Directory | Role |
| :--- | :--- |
| `semester-core/` | Shared Rust library: SQLite workspace, attendance and result calculations, ExamWeb parsing, timetable QR codec, and snapshot merge. |
| `src-tauri/` | Native Windows Desktop Tauri v2 host: SQLite engine, Windows DPAPI secret encryption, localhost loopback PKCE Google Drive sync, live IPU ExamWeb session client, and offline/BYOK AI assistant. |
| `frontend/` | React 19 + TypeScript + Vite desktop UI styled with Obsidian Dark & Studio Light themes. |
| `semester-android/` | Native Android app: Jetpack Compose, Kotlin, generated UniFFI bindings, QR scanning, schedule alerts, and WorkManager background sync. |
| `docs/` | Static landing & installer download page deployed automatically to GitHub Pages via `.github/workflows/pages.yml`. |
| `.github/workflows/` | Automated CI (`quality.yml`), GitHub Pages deployment (`pages.yml`), and tagged multi-platform releases (`release.yml`). |

---

## 2. Local Data Storage & Safety

- **SQLite WAL Mode**: Both Desktop (`semester_desktop_v2.db`) and Android (`semester_workspace_v2.db`) run SQLite in WAL mode with foreign keys enabled and atomic transactions.
- **Desktop Safety Snapshots**: The desktop database creates local safety snapshots before backup import and workspace wipe operations. See `src-tauri/src/db.rs` for the relevant paths and error handling.
- **Empty-Device Sync Protection**: A sync pulls available peer snapshots before deciding whether to upload; an empty workspace is not uploaded or used to create a rolling backup.
- **Zero Telemetry**: No analytics servers or third-party databases store student records. Sync lives strictly inside the user's private Google Drive `appDataFolder`.

---

## 3. Attendance & Credit Rules

### Attendance Accounting
- `present`, `late`, `duty`, `substituted`: `+1 attended`, `+1 total`.
- `absent`: `+0 attended`, `+1 total`.
- `approved_medical` / `medical`: Excluded from eligible denominator (`(attended - medical) / (total - medical)`); raw "medical counted absent" percentage is also shown for transparency.
- `cancelled`: `+0 attended`, `+0 total`.
- Attendance marking is intentionally scoped to **Dashboard → Today's Classes** and **Attendance Calendar** (keeping Dashboard subject cards and Timetable clean and unmixed).

### 4-Tier Result Credit Resolver
When computing GGSIPU Ordinance 11 SGPA & CGPA:
1. **Manual override** saved on the Result row (also syncs back to the linked Dashboard subject).
2. **Linked Dashboard subject** matched by canonical subject code, normalized name, or abbreviation.
3. **Explicit portal credits** (when provided by ExamWeb).
4. **Known IPU scheme entries and fallback** when credits are unavailable. The resolver first checks known subject codes, then uses category defaults:
   - Labs, Practicals, Workshop, Engineering Graphics / Drawing / CAD → **1 credit**
   - NUES, HVPE, Human Values, Ethics, Constitution, UHV → **2 credits**
   - Theory subjects → **3 credits**

### Bidirectional Profile ↔ Results Sync
- Fetching IPU ExamWeb results automatically enriches local profile fields (`name`, `enrollment_number`, `college`, `course`, `branch`, `batch`, `admission_year`, `current_semester`).
- Opening Results Transcript fills any missing metadata from the local profile so both views remain consistent.

---

## 4. Offline Timetable QR (`SEMQR2`)

- Encodes period timings, a deduplicated subject dictionary, and compact slot tuples into a single `SEMQR2:{...}` string.
- Works 100% offline between Windows Desktop and Android via:
  - Built-in **CameraX + ZXing** live camera scanner (zero Play Services module dependency),
  - **Gallery QR image** decoder, or
  - **Copy / Paste** share code.
- Automatically links matching existing subjects or creates missing courses in the target semester.

---

## 5. Architecture and synchronization

```mermaid
flowchart LR
    UI[Windows React UI] --> Host[Tauri commands / Windows host]
    Android[Android Compose UI] --> Kotlin[Kotlin repository]
    Kotlin -->|UniFFI generated bindings| Core[Shared Rust core]
    Host --> Core
    Host --> WDB[(Windows SQLite)]
    Core --> ADB[(Android SQLite)]
    Host --> Drive[Google Drive appDataFolder]
    Kotlin --> Drive
    Host --> Portal[IPU ExamWeb]
```

The shared crate contains academic calculations, workspace and database operations, result parsing, QR encoding and the snapshot merge implementation. Windows uses a Tauri host and also has platform-specific database and network code; Android calls the exported Rust API through generated UniFFI Kotlin bindings and a native library. The UIs, authentication, scheduling and platform services remain platform-specific. Start with `semester-core/src/lib.rs`, `semester-core/src/workspace.rs`, `src-tauri/src/drive_sync.rs` and `semester-android/app/src/main/java/com/semester/app/core/CoreRepository.kt`.

### Offline-first lifecycle

```mermaid
flowchart TD
    Edit[User changes workspace] --> Local[(Local SQLite)]
    Local -->|Drive connected and sync runs| Pull[Read changed peer snapshots]
    Pull --> Merge[Merge into local workspace]
    Merge --> Empty{Workspace empty?}
    Empty -->|No and changed| Push[Upload device snapshot and maintain rolling backups]
    Empty -->|Yes| Skip[Skip empty upload]
    Pull -->|Network or authentication failure| Retry[Keep local data; sync again when available]
```

Local SQLite is the primary workspace, and normal edits do not need Drive. Connecting Drive is optional. When a sync is triggered and connectivity and authorization permit it, the clients read changed peer device files, merge them into local state, then upload their own nonempty snapshot if needed. Sync can run automatically when enabled or be requested manually; reconnection alone is not a guarantee of immediate completion. Errors are surfaced by the clients and a later sync can retry. A fresh device with no peers and no subjects can fall back to a rolling backup.

Drive access uses `drive.appdata` and separate per-device snapshot files inside the application's hidden `appDataFolder`. Content hashes and peer modification times avoid some redundant transfers. Rolling cloud backups provide recovery points; desktop additionally creates local safety snapshots before destructive operations. These mechanisms reduce risk but are not a substitute for keeping an independent export.

### Conflict behavior, retries, and limits

The shared merge matches records by entity keys. For many competing records it chooses the later timestamp; an equal timestamp is resolved deterministically using canonical JSON. Note content and archive state are resolved separately. Timestamped tombstones propagate deletions and suppress older matching records. Profiles also preserve nonempty identity fields from the other snapshot where possible.

This produces deterministic conflict resolution under the supported merge rules — it is **not** mathematically lossless for every concurrent edit. Two offline edits to the same field can result in one winning, and timestamp ordering depends on each device's local clock. Tombstones are pruned after 45 days by the sync clients, so a device returning after a long absence can carry stale state.

Reliability and recovery behavior:
- **Per-device files & safe updates**: Each device writes only its own `semester_device_<id>.json` file in `appDataFolder`. On `PATCH`, only HTTP `404` (cached file deleted remotely) triggers creating a replacement file. HTTP `401`, `403`, `429`, `5xx`, and network errors fail without creating duplicate device files.
- **Metadata safety**: Failed uploads never advance `last_synced_hash` or `last_synced_at`. Rolling `semester_backup_*.json` snapshot timestamps advance only after a backup upload succeeds.
- **Pagination & ID validation**: Drive file listings follow `nextPageToken` up to a bounded 10-page limit (`pageSize=100` / `50`). File identifiers are validated before constructing API URLs.
- **Retry & backoff**: Desktop tracks an explicit `retry_at` deadline using bounded exponential backoff (`30s` to `30m`, respecting `Retry-After`). Failed edit-triggered syncs preserve `dirty=true` and wake when `retry_at` arrives without starving behind new edits or busy-looping. Android `GoogleDriveBackupWorker` returns `Result.failure()` for authentication errors (HTTP `401` / `invalid_grant`), `Result.retry()` (bounded to 4 attempts) for rate-limit and transient network/server failures, and leaves local SQLite data untouched regardless of cloud outcome.

Remaining limitations:
- Sync requires connectivity and valid Google OAuth authorization; there is no central sync server or push notification channel.
- Device clock skew can affect last-write-wins ordering.
- Large workspaces exceeding the 25 MB snapshot cap cannot upload.
- Independent manual exports remain recommended for important academic records.

See `semester-core/src/sync.rs`, `src-tauri/src/drive_sync.rs`, `semester-android/app/src/main/java/com/semester/app/sync/GoogleDriveSyncEngine.kt`, and `GoogleDriveBackupWorker.kt` for implementation details.

### Academic calculations

The core computes subject and overall attendance from attended and eligible totals. For a target `T`, safe skips solve `attended / (total + skips) >= T`; recovery solves `(attended + classes) / (total + classes) >= T`. The implementation handles the 100% target separately. Medical-adjusted functions subtract medical counts from the relevant totals, while attendance statuses determine how individual marks affect the stored counters. See `semester-core/src/calculations.rs` and the workspace attendance implementation for details and edge cases.

SGPA is the sum of credit-weighted grade points divided by total credits; cumulative calculations use semester credit weights. When result credits are absent, the workspace can use a manual override, match a dashboard subject, use portal credits, or apply a subject-type fallback. Audit/non-credit subjects can carry zero credits; typical fallbacks include theory 3, labs 1 and NUES/HVPE 2. These are application estimates, so check them against the official scheme and correct them where needed.

### ExamWeb boundary

The desktop client opens an ExamWeb session and presents the portal's CAPTCHA for the student to enter; it does not bypass it. Depending on the portal login form, the client applies the portal's password-plus-CAPTCHA hash before submitting credentials. Returned result data is parsed and normalized locally and saved in the workspace. Accessing the portal requires connectivity and depends on the external service; previously saved results remain available offline. See `src-tauri/src/ipu.rs` and `semester-core/src/results.rs`.

---

## 6. Verification & Release Pipelines

- **Rust Core tests**: `cargo test --manifest-path semester-core/Cargo.toml`
- **Frontend & domain checks**: `npm run test:unit` and `npm run build --workspace frontend`
- **Windows desktop backend**: `cargo test --manifest-path src-tauri/Cargo.toml --lib` on `windows-latest`.
- **GitHub Pages**: Automatic deploy on pushes to `main` touching `docs/**` (`.github/workflows/pages.yml`); no release secrets required.
- **Native GitHub Releases**: Builds and signs the Android APK and Tauri updater bundle for the Windows NSIS installer on `v*` or `semester-v*` tags, or a manual **Release Native Apps** run (`.github/workflows/release.yml`). Requires the eight repository Actions secrets documented in [docs/RELEASING.md](docs/RELEASING.md); local ignored key files are not available to runners. The updater signature is not Windows Authenticode code signing.
