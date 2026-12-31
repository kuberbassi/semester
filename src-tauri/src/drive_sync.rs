use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::Utc;
use rand::{Rng, RngCore};
use reqwest::Client;
use semester_core::sync::merge_workspace_snapshots;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Notify};

use crate::db::DesktopDb;
use crate::external;

const DRIVE_BACKUP_QUERY: &str =
    "name contains 'semester_backup_' or name contains 'zenith_backup_'";
const DRIVE_DEVICE_QUERY: &str = "name contains 'semester_device_'";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";
pub const OAUTH_FIXED_PORT: u16 = 43819;
const MAX_DRIVE_BACKUP_BYTES: usize = 25 * 1024 * 1024;
const DEBOUNCE_QUIET_SECS: u64 = 3;
const DEBOUNCE_MAX_SECS: u64 = 15;
const ADAPTIVE_INTERVALS_SECS: [u64; 4] = [120, 300, 600, 900]; // 2m -> 5m -> 10m -> 15m idle
const BACKOFF_STEPS_SECS: [u64; 6] = [30, 60, 120, 300, 900, 1800]; // 30s -> 30m cap
const ROLLING_SNAPSHOT_INTERVAL_SECS: i64 = 1800; // 30 minutes
const MAX_LIST_PAGES: usize = 10;
const DEFAULT_DRIVE_FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
const DEFAULT_DRIVE_UPLOAD_URL: &str = "https://www.googleapis.com/upload/drive/v3/files";

#[derive(Debug, Default)]
struct AdaptiveSyncPolicy {
    idle_step: usize,
    backoff_step: usize,
    retry_at: Option<Instant>,
}

impl AdaptiveSyncPolicy {
    fn current_idle_secs(&self) -> u64 {
        ADAPTIVE_INTERVALS_SECS[self.idle_step.min(ADAPTIVE_INTERVALS_SECS.len() - 1)]
    }

    fn record_success(&mut self, had_activity: bool) {
        self.backoff_step = 0;
        self.retry_at = None;
        if had_activity {
            self.idle_step = 0;
        } else if self.idle_step + 1 < ADAPTIVE_INTERVALS_SECS.len() {
            self.idle_step += 1;
        }
    }

    fn record_failure(&mut self, retry_after_secs: Option<u64>) -> u64 {
        self.record_failure_at(Instant::now(), retry_after_secs)
    }

    fn record_failure_at(&mut self, now: Instant, retry_after_secs: Option<u64>) -> u64 {
        let base = BACKOFF_STEPS_SECS[self.backoff_step.min(BACKOFF_STEPS_SECS.len() - 1)];
        if self.backoff_step + 1 < BACKOFF_STEPS_SECS.len() {
            self.backoff_step += 1;
        }
        let wait = retry_after_secs
            .map(|s| s.clamp(5, 1800))
            .unwrap_or(base)
            .max(base.min(1800));
        self.retry_at = Some(now + Duration::from_secs(wait));
        wait
    }

    fn next_sleep_duration(&self, now: Instant) -> Duration {
        if let Some(deadline) = self.retry_at {
            return deadline.saturating_duration_since(now);
        }
        with_jitter(self.current_idle_secs())
    }

    fn is_in_backoff(&self, now: Instant) -> bool {
        self.retry_at.is_some_and(|d| now < d)
    }

    fn next_interval_secs(&self) -> u64 {
        if self.backoff_step > 0 {
            BACKOFF_STEPS_SECS[(self.backoff_step - 1).min(BACKOFF_STEPS_SECS.len() - 1)]
        } else {
            self.current_idle_secs()
        }
    }
}

fn with_jitter(base_secs: u64) -> Duration {
    let factor: f64 = rand::thread_rng().gen_range(0.85..=1.15);
    let secs = ((base_secs as f64) * factor).round().max(5.0) as u64;
    Duration::from_secs(secs)
}

fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|s| s.clamp(5, 1800))
}

fn is_rate_limited_err(err: &str) -> bool {
    err.contains("HTTP 429") || err.contains("HTTP 403") || err.contains("rate limit")
}

#[derive(Default)]
struct SyncMetrics {
    list_requests: AtomicU64,
    read_requests: AtomicU64,
    write_requests: AtomicU64,
    skipped_noop_count: AtomicU64,
    rate_limited_count: AtomicU64,
    error_count: AtomicU64,
    last_duration_ms: AtomicU64,
    current_poll_secs: AtomicU64,
}

impl SyncMetrics {
    fn snapshot(&self) -> Value {
        json!({
            "list_requests": self.list_requests.load(Ordering::Relaxed),
            "read_requests": self.read_requests.load(Ordering::Relaxed),
            "write_requests": self.write_requests.load(Ordering::Relaxed),
            "skipped_noop_count": self.skipped_noop_count.load(Ordering::Relaxed),
            "rate_limited_count": self.rate_limited_count.load(Ordering::Relaxed),
            "error_count": self.error_count.load(Ordering::Relaxed),
            "last_duration_ms": self.last_duration_ms.load(Ordering::Relaxed),
            "current_poll_secs": self.current_poll_secs.load(Ordering::Relaxed),
        })
    }
}
const BUNDLED_DESKTOP_CLIENT_ID: Option<&str> = option_env!("GOOGLE_DESKTOP_CLIENT_ID");
const BUNDLED_DESKTOP_CLIENT_SECRET: Option<&str> = option_env!("GOOGLE_DESKTOP_CLIENT_SECRET");

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn validate_drive_file_id(file_id: &str) -> Result<&str, String> {
    let trimmed = file_id.trim();
    if trimmed.len() < 8
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Invalid Google Drive file identifier.".to_string());
    }
    Ok(trimmed)
}

pub fn sanitize_device_id(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect();
    if clean.is_empty() {
        "desktop-default".to_string()
    } else {
        clean
    }
}

pub fn device_state_filename(device_id: &str) -> String {
    format!("semester_device_{}.json", sanitize_device_id(device_id))
}

fn bundled_desktop_client_id() -> Option<&'static str> {
    BUNDLED_DESKTOP_CLIENT_ID
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn bundled_desktop_client_secret() -> Option<&'static str> {
    BUNDLED_DESKTOP_CLIENT_SECRET
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Lossless 2-Way Google Drive Sync Coordinator (Per-Device Files + CRDT/LWW + Tombstones):
/// - Each device ONLY writes its own `semester_device_<device_id>.json` file (in-place PATCH),
///   making concurrent cross-device file overwrites mathematically impossible.
/// - Pulls changed peer files (checked by lightweight `modifiedTime` metadata), merges via
///   the shared `semester-core` CRDT/LWW + Tombstone engine, and atomically updates local SQLite.
/// - Smart debounced push (3s quiet window, 15s max latency) coalesces rapid edits into 1 upload.
/// - Rolling `semester_backup_*.json` snapshots (latest 5 kept) remain available for manual restore.
pub struct DriveSyncManager {
    db: Arc<DesktopDb>,
    http: Client,
    drive_files_url: String,
    drive_upload_url: String,
    dirty: AtomicBool,
    syncing: AtomicBool,
    window_active: AtomicBool,
    notify: Notify,
    last_error: Mutex<Option<String>>,
    policy: Mutex<AdaptiveSyncPolicy>,
    metrics: SyncMetrics,
}

impl DriveSyncManager {
    pub fn new(db: Arc<DesktopDb>) -> Arc<Self> {
        let mgr = Self::with_endpoints(
            db,
            DEFAULT_DRIVE_FILES_URL.to_string(),
            DEFAULT_DRIVE_UPLOAD_URL.to_string(),
        );
        let bg = Arc::clone(&mgr);
        tauri::async_runtime::spawn(async move {
            bg.background_loop().await;
        });
        mgr
    }

    fn with_endpoints(
        db: Arc<DesktopDb>,
        drive_files_url: String,
        drive_upload_url: String,
    ) -> Arc<Self> {
        let http = Client::builder()
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("Failed to construct Drive HTTP client");

        Arc::new(Self {
            db,
            http,
            drive_files_url,
            drive_upload_url,
            dirty: AtomicBool::new(false),
            syncing: AtomicBool::new(false),
            window_active: AtomicBool::new(true),
            notify: Notify::new(),
            last_error: Mutex::new(None),
            policy: Mutex::new(AdaptiveSyncPolicy::default()),
            metrics: SyncMetrics::default(),
        })
    }

    /// Marks local state as modified and wakes the debounced background 2-way sync worker.
    pub fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::SeqCst);
        self.notify.notify_one();
    }

    /// Pauses periodic background Drive pulls while the window is unfocused/idle.
    /// Local edits still push immediately after debounce.
    pub fn set_window_active(&self, active: bool) {
        self.window_active.store(active, Ordering::Relaxed);
    }

    fn is_auto_sync_ready(&self) -> bool {
        let enabled = self
            .db
            .get_meta("auto_sync_enabled")
            .ok()
            .flatten()
            .map(|v| v == "true")
            .unwrap_or(true);
        let linked = self
            .db
            .get_meta("google_refresh_token")
            .ok()
            .flatten()
            .map(|v| !v.is_empty())
            .unwrap_or(false);
        enabled && linked
    }

    async fn background_loop(self: Arc<Self>) {
        // Gentle jittered startup pull (3-6s after launch) to merge mobile edits smoothly
        let initial_delay = Duration::from_millis(rand::thread_rng().gen_range(3000..=6000));
        tokio::time::sleep(initial_delay).await;
        if self.is_auto_sync_ready() {
            match self.sync_two_way(false).await {
                Ok(res) => {
                    *self.last_error.lock().await = None;
                    let active = res["merged"] == true || res["uploaded"] == true;
                    let mut p = self.policy.lock().await;
                    p.record_success(active);
                    self.metrics
                        .current_poll_secs
                        .store(p.next_interval_secs(), Ordering::Relaxed);
                }
                Err(err) => {
                    *self.last_error.lock().await = Some(err.clone());
                    let mut p = self.policy.lock().await;
                    let wait = p.record_failure(None);
                    self.metrics.current_poll_secs.store(wait, Ordering::Relaxed);
                }
            }
        }

        loop {
            let now = Instant::now();
            let (sleep_for, in_backoff, poll_secs) = {
                let p = self.policy.lock().await;
                (
                    p.next_sleep_duration(now),
                    p.is_in_backoff(now),
                    p.next_interval_secs(),
                )
            };
            self.metrics
                .current_poll_secs
                .store(poll_secs, Ordering::Relaxed);

            let woken_by_edit = tokio::select! {
                _ = self.notify.notified() => true,
                _ = tokio::time::sleep(sleep_for) => false,
            };

            if woken_by_edit {
                // While waiting for a scheduled backoff retry deadline, preserve dirty=true
                // and let the retry deadline fire instead of hammering Drive on every edit.
                if in_backoff && self.policy.lock().await.is_in_backoff(Instant::now()) {
                    continue;
                }
                // Smart coalescing debounce: wait until 3s of quiet, or max 15s elapsed
                let start = Instant::now();
                loop {
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(DEBOUNCE_QUIET_SECS)) => {
                            break;
                        }
                        _ = self.notify.notified() => {
                            if start.elapsed() >= Duration::from_secs(DEBOUNCE_MAX_SECS) {
                                break;
                            }
                        }
                    }
                }
                if !self.dirty.load(Ordering::SeqCst) {
                    continue;
                }
            } else {
                // Retry deadline or periodic poll elapsed.
                let has_dirty = self.dirty.load(Ordering::SeqCst);
                if !has_dirty && !self.window_active.load(Ordering::Relaxed) {
                    continue;
                }
            }

            if !self.is_auto_sync_ready() {
                continue;
            }

            let consumed_dirty = self.dirty.swap(false, Ordering::SeqCst);
            match self.sync_two_way(false).await {
                Ok(res) => {
                    *self.last_error.lock().await = None;
                    let active = consumed_dirty || res["merged"] == true || res["uploaded"] == true;
                    let mut p = self.policy.lock().await;
                    p.record_success(active);
                    self.metrics
                        .current_poll_secs
                        .store(p.next_interval_secs(), Ordering::Relaxed);
                }
                Err(err) => {
                    *self.last_error.lock().await = Some(err.clone());
                    let mut p = self.policy.lock().await;
                    let wait = if is_rate_limited_err(&err) && p.backoff_step > 0 && p.retry_at.is_some() {
                        p.next_interval_secs()
                    } else {
                        p.record_failure(None)
                    };
                    self.metrics.current_poll_secs.store(wait, Ordering::Relaxed);
                    if consumed_dirty {
                        // Keep dirty=true so the scheduled retry deadline wakes and uploads.
                        self.dirty.store(true, Ordering::SeqCst);
                    }
                }
            }
        }
    }

    /// Native Desktop Google OAuth2 (PKCE S256 + Fixed Local Loopback Callback):
    /// Uses the app's private build-time Desktop OAuth client (never exposed in the UI or user DB).
    /// Each user signs into their own Google Account in their default browser, and tokens are
    /// encrypted locally via Windows DPAPI to access only that user's private Drive `appDataFolder`.
    pub async fn start_google_oauth(
        &self,
        fallback_client_id: Option<&str>,
    ) -> Result<Value, String> {
        let cid_owned = bundled_desktop_client_id()
            .map(str::to_string)
            .or_else(|| {
                fallback_client_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && *s != "missing-client-id" && *s != "your_google_client_id_here")
                    .map(str::to_string)
            })
            .ok_or_else(|| {
                "Google Drive OAuth is not configured in this build. Please contact the app publisher.".to_string()
            })?;
        let cid = cid_owned.as_str();
        let resolved_secret = bundled_desktop_client_secret().map(str::to_string);

        let listener = match TcpListener::bind(("127.0.0.1", OAUTH_FIXED_PORT)).await {
            Ok(l) => l,
            Err(_) => match TcpListener::bind(("127.0.0.1", OAUTH_FIXED_PORT + 1)).await {
                Ok(l) => l,
                Err(_) => TcpListener::bind("127.0.0.1:0")
                    .await
                    .map_err(|e| format!("Failed to bind local OAuth callback listener: {}", e))?,
            },
        };
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let redirect_uri = format!("http://127.0.0.1:{}/oauth/callback", port);

        // PKCE S256 verifier + challenge + state
        let mut verifier_bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut verifier_bytes);
        let code_verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(verifier_bytes);

        let mut sha = Sha256::new();
        sha.update(code_verifier.as_bytes());
        let code_challenge =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha.finalize());

        let mut state_bytes = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut state_bytes);
        let state = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_bytes);

        let scopes = "openid email profile https://www.googleapis.com/auth/drive.appdata";
        let auth_url = format!(
            "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&code_challenge={}&code_challenge_method=S256&state={}",
            urlencoding::encode(cid),
            urlencoding::encode(&redirect_uri),
            urlencoding::encode(scopes),
            urlencoding::encode(&code_challenge),
            urlencoding::encode(&state)
        );

        external::open_url(&auth_url)?;

        let deadline = Instant::now() + Duration::from_secs(180);
        let mut code: Option<String> = None;
        let mut returned_state: Option<String> = None;
        let mut oauth_error: Option<String> = None;

        for _attempt in 0..12 {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err("Google sign-in timed out. Please try again.".to_string());
            }
            let (mut stream, _) = tokio::time::timeout(remaining, listener.accept())
                .await
                .map_err(|_| "Google sign-in timed out. Please try again.".to_string())?
                .map_err(|e| format!("Failed receiving OAuth callback: {}", e))?;

            let mut buf = vec![0u8; 8192];
            let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf))
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or(0);
            let req_str = String::from_utf8_lossy(&buf[..n]);
            let first_line = req_str.lines().next().unwrap_or("");
            let mut line_parts = first_line.split_whitespace();
            let method = line_parts.next().unwrap_or("");
            let path_part = line_parts.next().unwrap_or("");
            let route = path_part.split('?').next().unwrap_or("");

            if method != "GET" || route != "/oauth/callback" {
                let not_found = "HTTP/1.1 404 Not Found\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(not_found.as_bytes()).await;
                let _ = stream.shutdown().await;
                continue;
            }

            let query = path_part.split('?').nth(1).unwrap_or("");
            for pair in query.split('&') {
                let mut it = pair.splitn(2, '=');
                let k = it.next().unwrap_or("");
                let v = urlencoding::decode(it.next().unwrap_or(""))
                    .unwrap_or_default()
                    .into_owned();
                match k {
                    "code" => code = Some(v),
                    "state" => returned_state = Some(v),
                    "error" => oauth_error = Some(v),
                    _ => {}
                }
            }

            let state_ok = returned_state
                .as_deref()
                .map(|rs| constant_time_eq(rs.as_bytes(), state.as_bytes()))
                .unwrap_or(false);

            let html_response = if oauth_error.is_none() && code.is_some() && state_ok {
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\n\r\n<!doctype html><html><body style='font-family:system-ui,sans-serif;background:#08090d;color:#f8fafc;display:flex;align-items:center;justify-content:center;height:100vh;margin:0'><div style='text-align:center;padding:36px 44px;border-radius:24px;background:#12141b;border:1px solid rgba(255,255,255,0.12)'><h2 style='margin:0 0 8px;color:#818cf8'>Semester Connected</h2><p style='margin:0;color:#9ca7bc;font-size:14px'>Google Account &amp; 2-Way Drive Sync linked. You can close this tab and return to Semester.</p></div></body></html>"
            } else {
                "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\nConnection: close\r\n\r\n<!doctype html><html><body style='font-family:system-ui,sans-serif;background:#08090d;color:#f8fafc;display:flex;align-items:center;justify-content:center;height:100vh;margin:0'><div style='text-align:center;padding:36px 44px;border-radius:24px;background:#12141b;border:1px solid rgba(255,255,255,0.12)'><h2 style='margin:0 0 8px;color:#fb7185'>Authorization Cancelled</h2><p style='margin:0;color:#9ca7bc;font-size:14px'>You can close this tab and retry in Semester.</p></div></body></html>"
            };
            let _ = stream.write_all(html_response.as_bytes()).await;
            let _ = stream.shutdown().await;
            break;
        }

        if let Some(err) = oauth_error {
            return Err(format!("Google sign-in denied: {}", err));
        }
        let state_valid = returned_state
            .as_deref()
            .map(|rs| constant_time_eq(rs.as_bytes(), state.as_bytes()))
            .unwrap_or(false);
        if !state_valid {
            return Err("OAuth state mismatch. Please retry sign-in.".to_string());
        }
        let auth_code =
            code.ok_or_else(|| "No authorization code received from Google.".to_string())?;

        let mut token_params = vec![
            ("client_id", cid.to_string()),
            ("code", auth_code),
            ("code_verifier", code_verifier),
            ("grant_type", "authorization_code".to_string()),
            ("redirect_uri", redirect_uri.clone()),
        ];
        if let Some(ref sec) = resolved_secret {
            token_params.push(("client_secret", sec.clone()));
        }

        let token_resp = self
            .http
            .post(GOOGLE_TOKEN_URL)
            .form(&token_params)
            .send()
            .await
            .map_err(|e| format!("Failed exchanging OAuth code: {}", e))?;

        let token_json: Value = token_resp
            .json()
            .await
            .map_err(|e| format!("Invalid token response from Google: {}", e))?;

        if let Some(err) = token_json.get("error").and_then(|v| v.as_str()) {
            let desc = token_json
                .get("error_description")
                .and_then(|v| v.as_str())
                .unwrap_or(err);
            return Err(format!("Google sign-in could not be completed: {}", desc));
        }

        let access_token = token_json
            .get("access_token")
            .and_then(|v| v.as_str())
            .ok_or("Google did not return an access token")?
            .to_string();
        let refresh_token = token_json
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let expires_in = token_json
            .get("expires_in")
            .and_then(|v| v.as_i64())
            .unwrap_or(3500);
        let expires_at = Utc::now().timestamp() + expires_in - 60;

        let _ = self.db.delete_meta("google_client_secret");
        let _ = self.db.delete_meta("google_client_id");
        self.db.set_secret("google_access_token", &access_token)?;
        self.db
            .set_meta("google_token_expires_at", &expires_at.to_string())?;
        if let Some(rt) = refresh_token {
            self.db.set_secret("google_refresh_token", &rt)?;
        }
        self.db.set_meta("auto_sync_enabled", "true")?;

        if let Ok(ui_resp) = self
            .http
            .get(GOOGLE_USERINFO_URL)
            .bearer_auth(&access_token)
            .send()
            .await
        {
            if let Ok(ui) = ui_resp.json::<Value>().await {
                let patch = json!({
                    "name": ui.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                    "email": ui.get("email").and_then(|v| v.as_str()).unwrap_or(""),
                    "picture": ui.get("picture").and_then(|v| v.as_str()).unwrap_or("")
                });
                let _ = self.db.update_profile(&patch);
            }
        }

        // Perform an immediate lossless 2-way merge with any existing cloud device files or backups!
        let _ = self.sync_two_way(false).await;

        self.db.get_profile()
    }

    async fn get_valid_access_token(&self) -> Result<String, String> {
        let now = Utc::now().timestamp();
        let exp = self
            .db
            .get_meta("google_token_expires_at")?
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);

        if exp > now {
            if let Some(tok) = self.db.get_secret("google_access_token")? {
                if !tok.is_empty() {
                    return Ok(tok);
                }
            }
        }

        let refresh_token = self
            .db
            .get_secret("google_refresh_token")?
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Google Drive is not connected yet.".to_string())?;
        let client_id = bundled_desktop_client_id()
            .map(str::to_string)
            .or_else(|| {
                self.db
                    .get_meta("google_client_id")
                    .ok()
                    .flatten()
                    .filter(|s| !s.is_empty())
            })
            .ok_or_else(|| "Google Drive OAuth is not configured in this build.".to_string())?;
        let client_secret = bundled_desktop_client_secret()
            .map(str::to_string)
            .unwrap_or_default();

        let mut form = vec![
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token".to_string()),
        ];
        if !client_secret.is_empty() {
            form.push(("client_secret", client_secret));
        }

        let resp = self
            .http
            .post(GOOGLE_TOKEN_URL)
            .form(&form)
            .send()
            .await
            .map_err(|e| format!("Token refresh failed (offline?): {}", e))?;
        let body: Value = resp.json().await.map_err(|e| e.to_string())?;
        let access_token = body
            .get("access_token")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                "Google authorization expired. Please reconnect Google Drive.".to_string()
            })?
            .to_string();
        let expires_in = body
            .get("expires_in")
            .and_then(|v| v.as_i64())
            .unwrap_or(3500);
        self.db.set_secret("google_access_token", &access_token)?;
        self.db.set_meta(
            "google_token_expires_at",
            &(Utc::now().timestamp() + expires_in - 60).to_string(),
        )?;
        Ok(access_token)
    }

    pub async fn get_status(&self) -> Result<Value, String> {
        let linked = self
            .db
            .get_meta("google_refresh_token")?
            .map(|v| !v.is_empty())
            .unwrap_or(false)
            || self
                .db
                .get_meta("google_access_token")?
                .map(|v| !v.is_empty())
                .unwrap_or(false);
        let auto_sync = self
            .db
            .get_meta("auto_sync_enabled")?
            .map(|v| v == "true")
            .unwrap_or(true);
        let last_backup = self.db.get_meta("last_synced_at")?;
        let device_id = self.db.get_meta("device_id")?.unwrap_or_default();
        let profile = self.db.get_profile().ok();
        let account_email = profile
            .as_ref()
            .and_then(|p| p.get("email"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let account_name = profile
            .as_ref()
            .and_then(|p| p.get("name"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let last_err = self.last_error.lock().await.clone();

        Ok(json!({
            "google_drive_linked": linked,
            "google_drive_backup_frequency": if auto_sync { "smart_auto" } else { "manual" },
            "auto_sync_enabled": auto_sync,
            "sync_mode": "two_way_crdt",
            "device_id": device_id,
            "account_email": account_email,
            "account_name": account_name,
            "google_drive_last_backup": last_backup,
            "is_syncing": self.syncing.load(Ordering::SeqCst),
            "has_pending_changes": self.dirty.load(Ordering::SeqCst),
            "last_error": last_err
        }))
    }

    pub async fn set_auto_sync(&self, enabled: bool) -> Result<(), String> {
        self.db
            .set_meta("auto_sync_enabled", if enabled { "true" } else { "false" })?;
        if enabled {
            self.mark_dirty();
        }
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<(), String> {
        for key in [
            "google_access_token",
            "google_refresh_token",
            "google_token_expires_at",
            "last_synced_hash",
            "drive_device_file_id",
            "last_snapshot_at",
        ] {
            let _ = self.db.delete_meta(key);
        }
        *self.last_error.lock().await = None;
        Ok(())
    }

    /// Lightweight focus/visibility wakeup check: pulls peer device changes if linked & enabled.
    pub async fn pull_peer_changes(&self) -> Result<Value, String> {
        if !self.is_auto_sync_ready() {
            return Ok(json!({ "merged": false, "skipped": true }));
        }
        self.sync_two_way(false).await
    }

    /// Full Lossless 2-Way Sync:
    /// 1. Pulls all changed peer `semester_device_*.json` files from Google Drive `appDataFolder`.
    /// 2. Merges each peer losslessly through `semester_core::sync::merge_workspace_snapshots`.
    /// 3. Applies any merged updates atomically into local SQLite.
    /// 4. Upserts this device's own `semester_device_<device_id>.json` in-place via PATCH if changed.
    /// 5. Creates a rolling point-in-time `semester_backup_*.json` snapshot on manual sync or every 30 min.
    pub async fn sync_two_way(&self, force_backup: bool) -> Result<Value, String> {
        if self.syncing.swap(true, Ordering::SeqCst) {
            return Ok(
                json!({ "message": "Sync already in progress", "skipped": true, "merged": false }),
            );
        }
        let started = Instant::now();
        let result = self.sync_two_way_inner(force_backup).await;
        self.metrics
            .last_duration_ms
            .store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
        self.syncing.store(false, Ordering::SeqCst);
        match &result {
            Ok(_) => {
                *self.last_error.lock().await = None;
            }
            Err(err) => {
                self.metrics.error_count.fetch_add(1, Ordering::Relaxed);
                *self.last_error.lock().await = Some(err.clone());
            }
        }
        result
    }

    async fn list_files_paginated(
        &self,
        access_token: &str,
        query: &str,
        order_by: &str,
        fields: &str,
        page_size: &str,
        context: &str,
    ) -> Result<Vec<Value>, String> {
        let mut all_files = Vec::new();
        let mut page_token: Option<String> = None;
        for _page in 0..MAX_LIST_PAGES {
            self.metrics.list_requests.fetch_add(1, Ordering::Relaxed);
            let field_spec = format!("nextPageToken,files({fields})");
            let mut req = self
                .http
                .get(&self.drive_files_url)
                .bearer_auth(access_token)
                .query(&[
                    ("spaces", "appDataFolder"),
                    ("q", query),
                    ("orderBy", order_by),
                    ("fields", field_spec.as_str()),
                    ("pageSize", page_size),
                ]);
            if let Some(ref tok) = page_token {
                req = req.query(&[("pageToken", tok.as_str())]);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("Failed {context}: {e}"))?;
            let status = resp.status();
            let retry_after = parse_retry_after(resp.headers());
            let body: Value = resp
                .json()
                .await
                .map_err(|e| format!("Invalid Drive response while {context}: {e}"))?;
            if !status.is_success() {
                let code = status.as_u16();
                if code == 401 {
                    return Err("Google Drive authorization expired (HTTP 401). Please reconnect in Settings.".to_string());
                }
                if code == 403 || code == 429 {
                    self.metrics
                        .rate_limited_count
                        .fetch_add(1, Ordering::Relaxed);
                    self.policy.lock().await.record_failure(retry_after);
                    return Err(format!(
                        "Google Drive rate limit reached (HTTP {code}). Backing off automatically."
                    ));
                }
                return Err(format!("Google Drive returned HTTP {code} while {context}."));
            }
            if let Some(files) = body.get("files").and_then(|v| v.as_array()) {
                all_files.extend(files.iter().cloned());
            }
            match body
                .get("nextPageToken")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                Some(tok) => page_token = Some(tok.to_string()),
                None => return Ok(all_files),
            }
        }
        Err(format!("Google Drive file listing exceeded maximum pagination limit ({MAX_LIST_PAGES} pages)."))
    }

    async fn list_device_files(&self, access_token: &str) -> Result<Vec<Value>, String> {
        self.list_files_paginated(
            access_token,
            DRIVE_DEVICE_QUERY,
            "modifiedTime desc",
            "id,name,modifiedTime,size",
            "100",
            "checking peer devices",
        )
        .await
    }

    async fn download_json_with_token(
        &self,
        access_token: &str,
        file_id: &str,
    ) -> Result<Value, String> {
        let safe_id = validate_drive_file_id(file_id)?;
        self.metrics.read_requests.fetch_add(1, Ordering::Relaxed);
        let resp = self
            .http
            .get(format!("{}/{}", self.drive_files_url, safe_id))
            .bearer_auth(access_token)
            .query(&[("alt", "media")])
            .send()
            .await
            .map_err(|e| format!("Failed downloading Drive file: {}", e))?;
        let status = resp.status();
        let retry_after = parse_retry_after(resp.headers());
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Failed reading Drive file: {}", e))?;
        if !status.is_success() {
            if status.as_u16() == 403 || status.as_u16() == 429 {
                self.metrics
                    .rate_limited_count
                    .fetch_add(1, Ordering::Relaxed);
                if let Some(secs) = retry_after {
                    self.policy.lock().await.record_failure(Some(secs));
                }
                return Err(format!(
                    "Google Drive rate limit reached (HTTP {}). Backing off automatically.",
                    status.as_u16()
                ));
            }
            return Err(format!(
                "Google Drive returned HTTP {} while downloading sync state.",
                status.as_u16()
            ));
        }
        if bytes.len() > MAX_DRIVE_BACKUP_BYTES {
            return Err(
                "Downloaded Drive sync payload exceeds maximum safe size (25 MB).".to_string(),
            );
        }
        serde_json::from_slice::<Value>(&bytes).map_err(|e| format!("Invalid sync JSON: {}", e))
    }

    async fn upload_multipart_file(
        &self,
        access_token: &str,
        filename: &str,
        content: &str,
    ) -> Result<String, String> {
        let metadata = json!({
            "name": filename,
            "parents": ["appDataFolder"]
        });
        let boundary = "-------semester_sync_boundary_9821";
        let body = format!(
            "\r\n--{b}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{b}\r\nContent-Type: application/json\r\n\r\n{data}\r\n--{b}--",
            b = boundary,
            meta = metadata,
            data = content
        );
        self.metrics.write_requests.fetch_add(1, Ordering::Relaxed);
        let resp = self
            .http
            .post(format!("{}?uploadType=multipart&fields=id", self.drive_upload_url))
            .bearer_auth(access_token)
            .header(
                "Content-Type",
                format!("multipart/related; boundary={}", boundary),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| format!("Drive upload failed: {}", e))?;
        let status = resp.status();
        let retry_after = parse_retry_after(resp.headers());
        let res_json: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid Drive upload response: {e}"))?;
        if !status.is_success() {
            let code = status.as_u16();
            if code == 401 {
                return Err("Google Drive authorization expired (HTTP 401). Please reconnect in Settings.".to_string());
            }
            if code == 403 || code == 429 {
                self.metrics
                    .rate_limited_count
                    .fetch_add(1, Ordering::Relaxed);
                self.policy.lock().await.record_failure(retry_after);
                return Err(format!(
                    "Google Drive rate limit reached (HTTP {code}). Backing off automatically."
                ));
            }
            return Err(format!(
                "Google Drive returned HTTP {code} while uploading snapshot."
            ));
        }
        let created_id = res_json
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Google Drive upload response missing file id: {res_json}"))?;
        validate_drive_file_id(created_id).map(str::to_string)
    }

    async fn patch_media_file(
        &self,
        access_token: &str,
        file_id: &str,
        content: &str,
    ) -> Result<bool, String> {
        let safe_id = validate_drive_file_id(file_id)?;
        self.metrics.write_requests.fetch_add(1, Ordering::Relaxed);
        let resp = self
            .http
            .patch(format!("{}/{}?uploadType=media", self.drive_upload_url, safe_id))
            .bearer_auth(access_token)
            .header("Content-Type", "application/json; charset=UTF-8")
            .body(content.to_string())
            .send()
            .await
            .map_err(|e| format!("Drive PATCH failed: {}", e))?;
        let status = resp.status();
        let code = status.as_u16();
        if code == 404 {
            return Ok(false);
        }
        if !status.is_success() {
            let retry_after = parse_retry_after(resp.headers());
            if code == 401 {
                return Err("Google Drive authorization expired (HTTP 401). Please reconnect in Settings.".to_string());
            }
            if code == 403 || code == 429 {
                self.metrics
                    .rate_limited_count
                    .fetch_add(1, Ordering::Relaxed);
                self.policy.lock().await.record_failure(retry_after);
                return Err(format!(
                    "Google Drive rate limit reached (HTTP {code}). Backing off automatically."
                ));
            }
            return Err(format!(
                "Google Drive returned HTTP {code} while updating device state."
            ));
        }
        Ok(true)
    }

    async fn sync_two_way_inner(&self, force_backup: bool) -> Result<Value, String> {
        let access_token = self.get_valid_access_token().await?;

        // Prune tombstones older than 45 days locally before exporting
        {
            let db_prune = Arc::clone(&self.db);
            let _ = tokio::task::spawn_blocking(move || db_prune.prune_old_tombstones(45)).await;
        }

        let device_id = self.db.get_meta("device_id")?.unwrap_or_default();
        let my_filename = device_state_filename(&device_id);
        let device_files = self.list_device_files(&access_token).await?;

        let mut my_file_id = self
            .db
            .get_meta("drive_device_file_id")?
            .filter(|s| validate_drive_file_id(s).is_ok());

        // Discover our own existing device file on Drive if not cached locally
        for f in &device_files {
            if f.get("name").and_then(|v| v.as_str()) == Some(my_filename.as_str()) {
                if let Some(fid) = f.get("id").and_then(|v| v.as_str()) {
                    if validate_drive_file_id(fid).is_ok() {
                        my_file_id = Some(fid.to_string());
                        let _ = self.db.set_meta("drive_device_file_id", fid);
                        break;
                    }
                }
            }
        }

        // ── Phase 1: Pull & Losslessly Merge Changed Peer Device Files ───────
        let mut peers_checked = 0usize;
        let mut merged_any = false;

        let db_local = Arc::clone(&self.db);
        let (mut local_hash, mut local_payload) =
            tokio::task::spawn_blocking(move || db_local.compute_content_hash())
                .await
                .map_err(|e| e.to_string())??;

        let peer_files: Vec<&Value> = device_files
            .iter()
            .filter(|f| f.get("name").and_then(|v| v.as_str()) != Some(my_filename.as_str()))
            .collect();

        for peer in &peer_files {
            let Some(peer_fid) = peer.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            if validate_drive_file_id(peer_fid).is_err() {
                continue;
            }
            let peer_mod = peer
                .get("modifiedTime")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mod_key = format!("peer_mod_{}", peer_fid);
            let cached_mod = self.db.get_meta(&mod_key)?.unwrap_or_default();
            peers_checked += 1;

            // Zero-bandwidth skip when peer file hasn't changed since our last merge
            if !force_backup && !peer_mod.is_empty() && cached_mod == peer_mod {
                self.metrics
                    .skipped_noop_count
                    .fetch_add(1, Ordering::Relaxed);
                continue;
            }

            let peer_payload = self
                .download_json_with_token(&access_token, peer_fid)
                .await?;
            let local_clone = local_payload.clone();
            let merge_res = tokio::task::spawn_blocking(move || {
                merge_workspace_snapshots(&local_clone, &peer_payload)
            })
            .await
            .map_err(|e| e.to_string())??;

            if merge_res.changed_from_local {
                let db_apply = Arc::clone(&self.db);
                let merged_snap = merge_res.snapshot;
                let (new_hash, new_payload) =
                    tokio::task::spawn_blocking(move || -> Result<(String, Value), String> {
                        db_apply.apply_merged_snapshot(&merged_snap)?;
                        db_apply.compute_content_hash()
                    })
                    .await
                    .map_err(|e| e.to_string())??;
                local_hash = new_hash;
                local_payload = new_payload;
                merged_any = true;
            }

            if !peer_mod.is_empty() {
                let _ = self.db.set_meta(&mod_key, peer_mod);
            }
        }

        // Legacy fallback: if NO peer device files exist AND local DB has 0 subjects,
        // merge/restore the latest `semester_backup_*.json` automatically on fresh installs.
        if peer_files.is_empty() {
            let local_subs_empty = local_payload
                .get("subjects")
                .and_then(|v| v.as_array())
                .map(|a| a.is_empty())
                .unwrap_or(true);
            if local_subs_empty {
                if let Ok(backups) = self.list_backups().await {
                    if let Some(latest_id) = backups
                        .first()
                        .and_then(|b| b.get("id"))
                        .and_then(|v| v.as_str())
                    {
                        if let Ok(backup_payload) = self
                            .download_json_with_token(&access_token, latest_id)
                            .await
                        {
                            let local_clone = local_payload.clone();
                            if let Ok(Ok(merge_res)) = tokio::task::spawn_blocking(move || {
                                merge_workspace_snapshots(&local_clone, &backup_payload)
                            })
                            .await
                            {
                                if merge_res.changed_from_local {
                                    let db_apply = Arc::clone(&self.db);
                                    let merged_snap = merge_res.snapshot;
                                    if let Ok(Ok((new_hash, new_payload))) =
                                        tokio::task::spawn_blocking(
                                            move || -> Result<(String, Value), String> {
                                                db_apply.apply_merged_snapshot(&merged_snap)?;
                                                db_apply.compute_content_hash()
                                            },
                                        )
                                        .await
                                    {
                                        local_hash = new_hash;
                                        local_payload = new_payload;
                                        merged_any = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // ── Phase 2: Push Our Own Per-Device State File (In-Place PATCH) ─────
        // Safety Guard: NEVER upload a completely empty workspace shell over Google Drive!
        // This prevents fresh installs or empty devices from polluting Drive or creating empty backups.
        let local_is_empty = is_workspace_snapshot_empty(&local_payload);
        let prev_hash = self.db.get_meta("last_synced_hash")?.unwrap_or_default();
        let needs_upload = !local_is_empty
            && (force_backup || merged_any || prev_hash != local_hash || my_file_id.is_none());

        let mut uploaded = false;
        let mut active_file_id = my_file_id.clone().unwrap_or_default();

        if needs_upload {
            let content = serde_json::to_string(&local_payload).map_err(|e| e.to_string())?;
            let patched = if let Some(ref fid) = my_file_id {
                self.patch_media_file(&access_token, fid, &content).await?
            } else {
                false
            };

            if !patched {
                let created_id = self
                    .upload_multipart_file(&access_token, &my_filename, &content)
                    .await?;
                self.db.set_meta("drive_device_file_id", &created_id)?;
                active_file_id = created_id;
            }
            uploaded = true;

            let now = Utc::now();
            let now_str = now.to_rfc3339();
            self.db.set_meta("last_synced_hash", &local_hash)?;
            self.db.set_meta("last_synced_at", &now_str)?;

            // ── Phase 3: Rolling Point-in-Time Snapshot (`semester_backup_*.json`) ─
            let last_snap_ts = self
                .db
                .get_meta("last_snapshot_at")?
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);
            if force_backup || (now.timestamp() - last_snap_ts >= ROLLING_SNAPSHOT_INTERVAL_SECS) {
                let snap_name =
                    format!("semester_backup_{}.json", now.format("%Y-%m-%dT%H-%M-%SZ"));
                if let Ok(snap_id) = self
                    .upload_multipart_file(&access_token, &snap_name, &content)
                    .await
                {
                    let _ = self
                        .db
                        .set_meta("last_snapshot_at", &now.timestamp().to_string());
                    let _ = self.prune_old_backups(&access_token).await;
                    if force_backup {
                        active_file_id = snap_id;
                    }
                }
            }
        }

        if !merged_any && !uploaded {
            self.metrics
                .skipped_noop_count
                .fetch_add(1, Ordering::Relaxed);
        }

        Ok(json!({
            "message": if merged_any {
                "Merged changes from other devices and synced cleanly"
            } else if uploaded {
                "Synced cleanly to Google Drive"
            } else {
                "Already up to date"
            },
            "file_id": active_file_id,
            "merged": merged_any,
            "uploaded": uploaded,
            "peers_checked": peers_checked,
            "synced_at": self.db.get_meta("last_synced_at")?.unwrap_or_default(),
            "metrics": self.metrics.snapshot()
        }))
    }

    async fn prune_old_backups(&self, access_token: &str) -> Result<(), String> {
        let files = self
            .list_files_paginated(
                access_token,
                DRIVE_BACKUP_QUERY,
                "createdTime desc",
                "id",
                "50",
                "listing backups for pruning",
            )
            .await?;
        for f in files.iter().skip(5) {
            if let Some(raw_fid) = f.get("id").and_then(|v| v.as_str()) {
                if let Ok(fid) = validate_drive_file_id(raw_fid) {
                    let _ = self
                        .http
                        .delete(format!("{}/{}", self.drive_files_url, fid))
                        .bearer_auth(access_token)
                        .send()
                        .await;
                }
            }
        }
        Ok(())
    }

    pub async fn list_backups(&self) -> Result<Vec<Value>, String> {
        let access_token = self.get_valid_access_token().await?;
        let files = self
            .list_files_paginated(
                &access_token,
                DRIVE_BACKUP_QUERY,
                "createdTime desc",
                "id,name,createdTime,size",
                "50",
                "listing Drive backups",
            )
            .await?;
        Ok(files
            .into_iter()
            .map(|f| {
                let size_num = f
                    .get("size")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                json!({
                    "id": f.get("id").cloned().unwrap_or(json!("")),
                    "name": f.get("name").cloned().unwrap_or(json!("backup.json")),
                    "created_at": f.get("createdTime").cloned().unwrap_or(json!("")),
                    "size": size_num
                })
            })
            .collect())
    }

    pub async fn download_backup(&self, file_id: &str) -> Result<Value, String> {
        let access_token = self.get_valid_access_token().await?;
        self.download_json_with_token(&access_token, file_id).await
    }

    pub async fn restore_backup(&self, file_id: &str) -> Result<Value, String> {
        if self.syncing.swap(true, Ordering::SeqCst) {
            return Err("A sync is already in progress. Please wait a moment and try again.".into());
        }
        let result = async {
            let payload = self.download_backup(file_id).await?;
            let db = Arc::clone(&self.db);
            let (res, new_hash) =
                tokio::task::spawn_blocking(move || -> Result<(Value, String), String> {
                    let imported = db.import_backup_json(&payload)?;
                    let (hash, _) = db.compute_content_hash()?;
                    Ok((imported, hash))
                })
                .await
                .map_err(|e| e.to_string())??;

            self.dirty.store(false, Ordering::SeqCst);
            let _ = self.db.set_meta("last_synced_hash", &new_hash);
            let _ = self.db.set_meta("last_synced_at", &Utc::now().to_rfc3339());
            *self.last_error.lock().await = None;
            Ok(res)
        }
        .await;
        self.syncing.store(false, Ordering::SeqCst);
        result
    }
}

/// Returns `true` when a workspace snapshot has zero academic data (no subjects, logs, notes,
/// courses, results, or timetable slots). Used to ensure empty fresh devices never push an
/// empty shell over Google Drive or write empty rolling backups.
fn is_workspace_snapshot_empty(payload: &Value) -> bool {
    let arr_len = |key: &str| {
        payload
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0)
    };
    let tt_has_slots = payload
        .get("timetables")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter().any(|t| {
                t.get("schedule")
                    .and_then(|s| s.as_object())
                    .map(|m| {
                        m.values()
                            .any(|day| day.as_array().map(|a| !a.is_empty()).unwrap_or(false))
                    })
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    arr_len("subjects") == 0
        && arr_len("attendance_logs") == 0
        && arr_len("notes") == 0
        && arr_len("manual_courses") == 0
        && arr_len("semester_results") == 0
        && !tt_has_slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_workspace_guard() {
        assert!(is_workspace_snapshot_empty(&json!({
            "subjects": [],
            "attendance_logs": [],
            "notes": [],
            "manual_courses": [],
            "semester_results": [],
            "timetables": []
        })));
        assert!(!is_workspace_snapshot_empty(&json!({
            "subjects": [{ "id": "s1", "name": "DSA" }],
            "attendance_logs": []
        })));
    }

    #[test]
    fn test_drive_security_validators() {
        assert!(validate_drive_file_id("1AbCdEfGhIjKlMnOpQrStUvWxYz_09-").is_ok());
        assert!(validate_drive_file_id("../etc/passwd").is_err());
        assert!(validate_drive_file_id("abc?alt=media&foo=1").is_err());
        assert!(validate_drive_file_id("short").is_err());
        assert!(constant_time_eq(b"state_abc123", b"state_abc123"));
        assert!(!constant_time_eq(b"state_abc123", b"state_abc124"));
        assert!(!constant_time_eq(b"short", b"longer"));
        assert_eq!(
            device_state_filename("550e8400-e29b/../../evil"),
            "semester_device_550e8400-e29bevil.json"
        );
        assert_eq!(
            device_state_filename("   "),
            "semester_device_desktop-default.json"
        );
    }

    #[test]
    fn test_adaptive_policy_backoff_and_jitter() {
        let mut p = AdaptiveSyncPolicy::default();
        assert_eq!(p.current_idle_secs(), 120);

        // Idle polls step up 2m -> 5m -> 10m -> 15m cap.
        p.record_success(false);
        assert_eq!(p.current_idle_secs(), 300);
        p.record_success(false);
        assert_eq!(p.current_idle_secs(), 600);
        p.record_success(false);
        assert_eq!(p.current_idle_secs(), 900);
        p.record_success(false);
        assert_eq!(p.current_idle_secs(), 900);

        // Activity resets idle back to active cadence (2m).
        p.record_success(true);
        assert_eq!(p.current_idle_secs(), 120);

        // Exponential backoff + Retry-After clamp.
        assert_eq!(p.record_failure(None), 30);
        assert_eq!(p.record_failure(None), 60);
        assert_eq!(p.record_failure(Some(240)), 240);
        assert_eq!(p.record_failure(Some(99999)), 1800);
        p.record_success(false);
        assert_eq!(p.backoff_step, 0);

        // Jitter stays within ±15% bounds.
        for _ in 0..32 {
            let d = with_jitter(100).as_secs();
            assert!((85..=115).contains(&d), "jitter out of range: {d}");
        }

        // Retry-After header parsing.
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::RETRY_AFTER, "45".parse().unwrap());
        assert_eq!(parse_retry_after(&headers), Some(45));
        assert!(is_rate_limited_err("Google Drive rate limit reached (HTTP 429)."));
    }

    #[test]
    fn test_retry_deadline_not_starved_by_edits_during_backoff() {
        let t0 = Instant::now();
        let mut p = AdaptiveSyncPolicy::default();
        let wait = p.record_failure_at(t0, Some(60));
        assert_eq!(wait, 60);
        assert!(p.is_in_backoff(t0 + Duration::from_secs(10)));
        assert!(p.next_sleep_duration(t0 + Duration::from_secs(45)) <= Duration::from_secs(15));
        assert!(!p.is_in_backoff(t0 + Duration::from_secs(60)));
        assert_eq!(p.next_sleep_duration(t0 + Duration::from_secs(60)), Duration::ZERO);
    }

    async fn spawn_mock_drive<F>(handler: F) -> String
    where
        F: Fn(&str, &str) -> (u16, String, Vec<(&'static str, &'static str)>) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = Arc::new(handler);
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else { break };
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    if n == 0 { return; }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first = req.lines().next().unwrap_or("");
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("");
                    let (status, body, extra) = handler(method, path);
                    let mut resp = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                        body.len()
                    );
                    for (k, v) in extra {
                        resp.push_str(&format!("{k}: {v}\r\n"));
                    }
                    resp.push_str("\r\n");
                    resp.push_str(&body);
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });
        format!("http://{addr}")
    }

    fn temp_desktop_db(label: &str) -> (Arc<DesktopDb>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("semester-drive-test-{label}-{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Arc::new(DesktopDb::open(dir.join("test.db")).unwrap());
        db.set_secret("google_access_token", "fake-access-token").unwrap();
        db.set_meta("google_token_expires_at", &(Utc::now().timestamp() + 3600).to_string()).unwrap();
        db.set_meta("device_id", "desktop-test-1").unwrap();
        (db, dir)
    }

    #[tokio::test]
    async fn test_pagination_over_multiple_pages() {
        let (db, dir) = temp_desktop_db("pages");
        let base = spawn_mock_drive(|method, path| {
            assert_eq!(method, "GET");
            if path.contains("pageToken=page2") {
                (200, json!({"files":[{"id":"file_page2_12345","name":"semester_device_b.json","modifiedTime":"2026-01-02T00:00:00Z"}]}).to_string(), vec![])
            } else {
                (200, json!({"nextPageToken":"page2","files":[{"id":"file_page1_12345","name":"semester_device_a.json","modifiedTime":"2026-01-01T00:00:00Z"}]}).to_string(), vec![])
            }
        }).await;
        let mgr = DriveSyncManager::with_endpoints(db, format!("{base}/files"), format!("{base}/upload"));
        let files = mgr.list_device_files("tok").await.unwrap();
        assert_eq!(files.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn test_patch_404_vs_429_and_hash_preservation() {
        let (db, dir) = temp_desktop_db("patch429");
        db.add_subject(&json!({"name":"Algorithms","code":"CS201","semester":3,"credits":4})).unwrap();
        db.set_meta("drive_device_file_id", "existing_file_12345").unwrap();

        let posts_429 = Arc::new(AtomicU64::new(0));
        let posts_c = Arc::clone(&posts_429);
        let base429 = spawn_mock_drive(move |method, path| {
            if method == "GET" && path.starts_with("/files") {
                (200, json!({"files":[{"id":"existing_file_12345","name":"semester_device_desktop-test-1.json","modifiedTime":"2026-01-01T00:00:00Z"}]}).to_string(), vec![])
            } else if method == "PATCH" {
                (429, json!({"error":"rate_limit"}).to_string(), vec![("Retry-After", "90")])
            } else if method == "POST" {
                posts_c.fetch_add(1, Ordering::SeqCst);
                (200, json!({"id":"duplicate_file_12345"}).to_string(), vec![])
            } else {
                (404, "{}".into(), vec![])
            }
        }).await;
        let mgr = DriveSyncManager::with_endpoints(Arc::clone(&db), format!("{base429}/files"), format!("{base429}/upload"));
        let err = mgr.sync_two_way(false).await.unwrap_err();
        assert!(err.contains("429"));
        assert_eq!(posts_429.load(Ordering::SeqCst), 0);
        assert!(db.get_meta("last_synced_hash").unwrap().is_none());
        assert!(mgr.policy.lock().await.is_in_backoff(Instant::now()));

        // HTTP 404 during PATCH should return Ok(false) so caller recreates replacement cleanly.
        let base404 = spawn_mock_drive(|method, _path| {
            if method == "PATCH" {
                (404, json!({"error":"not_found"}).to_string(), vec![])
            } else {
                (200, json!({"id":"recreated_file_12345"}).to_string(), vec![])
            }
        }).await;
        let mgr2 = DriveSyncManager::with_endpoints(db, format!("{base404}/files"), format!("{base404}/upload"));
        assert_eq!(mgr2.patch_media_file("tok", "existing_file_12345", "{}").await.unwrap(), false);
        let created = mgr2.upload_multipart_file("tok", "semester_device_desktop-test-1.json", "{}").await.unwrap();
        assert_eq!(created, "recreated_file_12345");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn test_upload_multipart_rejects_error_status() {
        let (db, dir) = temp_desktop_db("uploaderr");
        let base = spawn_mock_drive(|_m, _p| {
            (500, json!({"error":"server_error"}).to_string(), vec![])
        }).await;
        let mgr = DriveSyncManager::with_endpoints(db, format!("{base}/files"), format!("{base}/upload"));
        let err = mgr.upload_multipart_file("tok", "test.json", "{}").await.unwrap_err();
        assert!(err.contains("500"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
