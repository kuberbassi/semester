use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const REPO_URL: &str = "https://github.com/kuberbassi/semester";
const LATEST_RELEASE_API: &str = "https://api.github.com/repos/kuberbassi/semester/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: u64,
    pub sha256_digest: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
}

fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

fn select_installer_asset(
    assets: &[serde_json::Value],
) -> Option<(String, String, u64, Option<String>)> {
    let pick = |predicate: &dyn Fn(&str) -> bool| -> Option<(String, String, u64, Option<String>)> {
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let lower = name.to_lowercase();
            if predicate(&lower) {
                let url = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())?
                    .to_string();
                let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                let digest = asset
                    .get("digest")
                    .and_then(|v| v.as_str())
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(|s| s.to_lowercase());
                return Some((name.to_string(), url, size, digest));
            }
        }
        None
    };

    // Standard name: Semester-<version>-windows-x64-setup.exe; fall back to legacy names.
    pick(&|n| n.ends_with("-windows-x64-setup.exe"))
        .or_else(|| pick(&|n| n.ends_with("-setup.exe")))
        .or_else(|| pick(&|n| n.ends_with(".exe")))
        .or_else(|| pick(&|n| n.ends_with(".msi")))
}

pub async fn check_for_update(
    http: &reqwest::Client,
    current_version: &str,
) -> Result<UpdateInfo, String> {
    let res = http
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", format!("Semester/{current_version}"))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Update check failed: {e}"))?;

    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("No public release found on GitHub yet".into());
    }
    if res.status() == reqwest::StatusCode::FORBIDDEN
        || res.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return Err("GitHub API rate limit reached; try again shortly".into());
    }
    if !res.status().is_success() {
        return Err(format!("GitHub returned HTTP {}", res.status()));
    }

    let body: serde_json::Value = res
        .json()
        .await
        .map_err(|e| format!("Invalid GitHub release payload: {e}"))?;

    let raw_tag = body
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(current_version);
    let latest_version = raw_tag.trim().trim_start_matches(['v', 'V']).to_string();
    let release_url = body
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{REPO_URL}/releases/latest"));
    let notes = body
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let assets = body
        .get("assets")
        .and_then(|v| v.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let chosen = select_installer_asset(assets);
    let (asset_name, download_url, asset_size, sha256_digest) = match chosen {
        Some((name, url, sz, dig)) => (Some(name), Some(url), sz, dig),
        None => (None, None, 0, None),
    };

    Ok(UpdateInfo {
        current_version: current_version.to_string(),
        latest_version: latest_version.clone(),
        update_available: is_newer_version(current_version, &latest_version),
        release_url,
        download_url,
        asset_name,
        asset_size,
        sha256_digest,
        notes,
    })
}

fn is_allowed_release_download_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://github.com/kuberbassi/semester/releases/download/")
        || trimmed.starts_with("https://objects.githubusercontent.com/")
        || trimmed.starts_with("https://release-assets.githubusercontent.com/")
}

pub async fn download_installer(
    app: &AppHandle,
    app_data_dir: &Path,
    info: &UpdateInfo,
    current_version: &str,
) -> Result<PathBuf, String> {
    let url = info
        .download_url
        .as_deref()
        .filter(|u| is_allowed_release_download_url(u))
        .ok_or_else(|| {
            "Release download URL is missing or points outside the official Semester GitHub repository"
                .to_string()
        })?;

    let asset_name = info
        .asset_name
        .as_deref()
        .unwrap_or("Semester-update-setup.exe");
    let safe_name: String = asset_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();

    let updates_dir = app_data_dir.join("updates");
    fs::create_dir_all(&updates_dir).map_err(|e| e.to_string())?;
    let dest = updates_dir.join(&safe_name);
    let part = updates_dir.join(format!("{safe_name}.part"));

    let client = reqwest::Client::builder()
        .user_agent(format!("Semester/{current_version}"))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;

    let mut res = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Installer download failed: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Installer download returned HTTP {}", res.status()));
    }

    if !is_allowed_release_download_url(res.url().as_str()) {
        return Err("Installer download redirected outside allowed GitHub release hosts".into());
    }

    let total_bytes = res.content_length().unwrap_or(info.asset_size);
    let mut out = File::create(&part).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut first_two = [0u8; 2];
    let mut header_seen: usize = 0;
    let mut last_emit = Instant::now();
    let mut last_tray_bucket: i16 = -1;

    crate::update_tray_download_progress(app, &info.latest_version, "downloading", 0);
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: "downloading".into(),
            downloaded_bytes: 0,
            total_bytes,
            percent: 0,
        },
    );

    while let Some(chunk) = res
        .chunk()
        .await
        .map_err(|e| format!("Installer download interrupted: {e}"))?
    {
        for &b in chunk.iter() {
            if header_seen < 2 {
                first_two[header_seen] = b;
                header_seen += 1;
            } else {
                break;
            }
        }
        out.write_all(&chunk).map_err(|e| e.to_string())?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;

        if last_emit.elapsed() >= Duration::from_millis(100) {
            last_emit = Instant::now();
            let pct = if total_bytes > 0 {
                ((downloaded as f64 / total_bytes as f64) * 96.0).min(96.0) as u8
            } else {
                0
            };
            let bucket = (pct / 10) as i16;
            if bucket > last_tray_bucket {
                last_tray_bucket = bucket;
                crate::update_tray_download_progress(app, &info.latest_version, "downloading", pct);
            }
            let _ = app.emit(
                "update-progress",
                UpdateProgress {
                    stage: "downloading".into(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    percent: pct,
                },
            );
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);

    crate::update_tray_download_progress(app, &info.latest_version, "verifying", 98);
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: "verifying".into(),
            downloaded_bytes: downloaded,
            total_bytes: total_bytes.max(downloaded),
            percent: 98,
        },
    );

    if downloaded == 0 || (safe_name.to_lowercase().ends_with(".exe") && &first_two != b"MZ") {
        let _ = fs::remove_file(&part);
        return Err("Downloaded file is not a valid Windows installer".into());
    }

    if let Some(expected) = &info.sha256_digest {
        let actual = hex::encode(hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&part);
            return Err("Installer SHA-256 verification failed".into());
        }
    }

    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&part, &dest).map_err(|e| e.to_string())?;

    crate::update_tray_download_progress(app, &info.latest_version, "launching", 100);
    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            stage: "launching".into(),
            downloaded_bytes: downloaded,
            total_bytes: downloaded,
            percent: 100,
        },
    );
    Ok(dest)
}

const INSTALLER_ARGS: [&str; 3] = ["/S", "/UPDATE", "/R"];

pub fn spawn_installer(installer_path: &Path) -> Result<(), String> {
    let lower = installer_path.to_string_lossy().to_lowercase();
    if lower.ends_with(".msi") {
        Command::new("msiexec")
            .args(["/i", &installer_path.to_string_lossy(), "/passive"])
            .spawn()
            .map_err(|e| format!("Failed to launch MSI installer: {e}"))?;
    } else {
        // Tauri's NSIS script: /S silent (per-user install, no UAC), /UPDATE preserves data, /R relaunches.
        Command::new(installer_path)
            .args(INSTALLER_ARGS)
            .spawn()
            .map_err(|e| format!("Failed to launch setup installer: {e}"))?;
    }
    Ok(())
}

pub fn cleanup_updates_dir(app_data_dir: &Path) {
    let dir = app_data_dir.join("updates");
    if dir.exists() {
        let _ = fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn semver_comparison_handles_multi_digit_and_tags() {
        assert!(is_newer_version("3.2.0", "v3.2.1"));
        assert!(is_newer_version("3.2.9", "v3.2.10"));
        assert!(is_newer_version("3.2.0", "v3.3.0-beta.1"));
        assert!(!is_newer_version("3.2.0", "v3.2.0"));
        assert!(!is_newer_version("3.2.0", "v3.1.9"));
        assert!(!is_newer_version("1.0.0", "invalid"));
    }

    #[test]
    fn installer_selection_prefers_nsis_setup_exe_and_parses_sha256() {
        let assets = vec![
            json!({
                "name": "Semester_3.2.1_x64_en-US.msi",
                "browser_download_url": "https://github.com/kuberbassi/semester/releases/download/v3.2.1/Semester_3.2.1_x64_en-US.msi",
                "size": 5600000
            }),
            json!({
                "name": "Semester_3.2.1_x64-setup.exe",
                "browser_download_url": "https://github.com/kuberbassi/semester/releases/download/v3.2.1/Semester_3.2.1_x64-setup.exe",
                "size": 4200000,
                "digest": "sha256:ABCDEF123456"
            }),
        ];
        let picked = select_installer_asset(&assets).unwrap();
        assert_eq!(picked.0, "Semester_3.2.1_x64-setup.exe");
        assert_eq!(picked.2, 4_200_000);
        assert_eq!(picked.3.as_deref(), Some("abcdef123456"));
    }

    #[test]
    fn installer_selection_prefers_standard_windows_x64_name() {
        let assets = vec![
            json!({
                "name": "Semester-3.2.1-windows-x64.msi",
                "browser_download_url": "https://github.com/kuberbassi/semester/releases/download/v3.2.1/Semester-3.2.1-windows-x64.msi",
                "size": 1
            }),
            json!({
                "name": "Semester_3.2.1_x64-setup.exe",
                "browser_download_url": "https://github.com/kuberbassi/semester/releases/download/v3.2.1/Semester_3.2.1_x64-setup.exe",
                "size": 2
            }),
            json!({
                "name": "Semester-3.2.1-windows-x64-setup.exe",
                "browser_download_url": "https://github.com/kuberbassi/semester/releases/download/v3.2.1/Semester-3.2.1-windows-x64-setup.exe",
                "size": 3,
                "digest": "sha256:aa"
            }),
        ];
        let picked = select_installer_asset(&assets).unwrap();
        assert_eq!(picked.0, "Semester-3.2.1-windows-x64-setup.exe");
        assert_eq!(picked.3.as_deref(), Some("aa"));
    }

    #[test]
    fn installer_selection_falls_back_to_msi() {
        let assets = vec![json!({
            "name": "Semester-3.2.1-windows-x64.msi",
            "browser_download_url": "https://github.com/kuberbassi/semester/releases/download/v3.2.1/Semester-3.2.1-windows-x64.msi",
            "size": 1
        })];
        assert_eq!(
            select_installer_asset(&assets).unwrap().0,
            "Semester-3.2.1-windows-x64.msi"
        );
    }

    #[test]
    fn installer_runs_silently_and_relaunches() {
        assert_eq!(INSTALLER_ARGS, ["/S", "/UPDATE", "/R"]);
    }

    #[test]
    fn release_download_url_policy_rejects_untrusted_origins() {
        assert!(is_allowed_release_download_url(
            "https://github.com/kuberbassi/semester/releases/download/v3.2.1/Semester-3.2.1-windows-x64-setup.exe"
        ));
        assert!(is_allowed_release_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/123"
        ));
        assert!(is_allowed_release_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123"
        ));
        assert!(!is_allowed_release_download_url(
            "https://evil.example.com/setup.exe"
        ));
        assert!(!is_allowed_release_download_url(
            "http://github.com/kuberbassi/semester/releases/download/v3.2.1/Semester.exe"
        ));
        assert!(!is_allowed_release_download_url(
            "https://github.com/other/repo/releases/download/v3.2.1/Semester.exe"
        ));
    }
}
