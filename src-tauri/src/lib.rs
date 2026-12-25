mod ai;
mod crypto;
mod db;
mod drive_sync;
mod external;
mod ipu;
mod startup;
mod updater;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use ai::{AiManager, ChatTurn, SaveAiConfigInput};
use db::DesktopDb;
use drive_sync::DriveSyncManager;
use ipu::{IpuCaptchaSession, IpuFieldNames, IpuSessionManager};
use semester_core::models::{BunkGuard, SemesterResultData, TimetableSlot};
use serde_json::Value;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    RunEvent, WindowEvent,
};
use tauri::{AppHandle, Emitter, Manager, State};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const TRAY_ID: &str = "semester-tray";

static ALLOW_EXIT: AtomicBool = AtomicBool::new(false);
static UPDATE_BUSY: AtomicBool = AtomicBool::new(false);
static TRAY_STATUS_GEN: AtomicU64 = AtomicU64::new(0);

struct UpdateBusyGuard;

impl UpdateBusyGuard {
    fn try_acquire() -> Option<Self> {
        UPDATE_BUSY
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for UpdateBusyGuard {
    fn drop(&mut self) {
        UPDATE_BUSY.store(false, Ordering::SeqCst);
    }
}

pub struct AppState {
    pub db: Arc<DesktopDb>,
    pub sync: Arc<DriveSyncManager>,
    pub ipu: Arc<IpuSessionManager>,
    pub ai: Arc<AiManager>,
    pub app_data_dir: PathBuf,
    pub latest_update: Arc<Mutex<Option<updater::UpdateInfo>>>,
    pub http: reqwest::Client,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub tray_startup_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub tray_auto_update_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub tray_check_update_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

fn exit_app_cleanly(app: &AppHandle) {
    ALLOW_EXIT.store(true, Ordering::Relaxed);
    app.exit(0);
}

fn show_main_window(app: &AppHandle) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_c.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    });
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn update_tray_startup(app: &AppHandle, enabled: bool) {
    if let Some(st) = app.try_state::<AppState>() {
        if let Ok(guard) = st.tray_startup_item.lock() {
            if let Some(item) = guard.as_ref() {
                let item_c = item.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = item_c.set_checked(enabled);
                });
            }
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn update_tray_startup(_app: &AppHandle, _enabled: bool) {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn update_tray_auto_update(app: &AppHandle, enabled: bool) {
    if let Some(st) = app.try_state::<AppState>() {
        if let Ok(guard) = st.tray_auto_update_item.lock() {
            if let Some(item) = guard.as_ref() {
                let item_c = item.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = item_c.set_checked(enabled);
                });
            }
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn update_tray_auto_update(_app: &AppHandle, _enabled: bool) {}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn update_tray_check_status(app: &AppHandle, label: &str, enabled: bool) {
    if let Some(st) = app.try_state::<AppState>() {
        if let Ok(guard) = st.tray_check_update_item.lock() {
            if let Some(item) = guard.as_ref() {
                let item_c = item.clone();
                let label_s = label.to_string();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = item_c.set_text(label_s);
                    let _ = item_c.set_enabled(enabled);
                });
            }
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn update_tray_check_status(_app: &AppHandle, _label: &str, _enabled: bool) {}

pub(crate) fn update_tray_download_progress(app: &AppHandle, version: &str, stage: &str, percent: u8) {
    let label = match stage {
        "verifying" => format!("Verifying Update v{version}..."),
        "launching" => format!("Applying Update v{version}..."),
        _ => format!("Downloading v{version} ({percent}%)..."),
    };
    update_tray_check_status(app, &label, false);
}

fn idle_check_label(latest: Option<&updater::UpdateInfo>) -> String {
    match latest {
        Some(info) if info.update_available && info.download_url.is_some() => {
            format!("Install Update v{}", info.latest_version)
        }
        _ => "Check for Updates".to_string(),
    }
}

fn schedule_tray_status_reset(app: AppHandle) {
    let gen_id = TRAY_STATUS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        if TRAY_STATUS_GEN.load(Ordering::SeqCst) != gen_id || UPDATE_BUSY.load(Ordering::Relaxed) {
            return;
        }
        let cached = app
            .try_state::<AppState>()
            .and_then(|st| st.latest_update.lock().ok().and_then(|g| g.clone()));
        let label = idle_check_label(cached.as_ref());
        update_tray_check_status(&app, &label, true);
    });
}

async fn apply_update_inner(app: &AppHandle, info: &updater::UpdateInfo) -> Result<(), String> {
    let st = app
        .try_state::<AppState>()
        .ok_or_else(|| "Application state is unavailable".to_string())?;
    let version = app.package_info().version.to_string();

    TRAY_STATUS_GEN.fetch_add(1, Ordering::SeqCst);
    let _ = app.emit("update-installing", true);
    update_tray_download_progress(app, &info.latest_version, "downloading", 0);
    log::info!(
        "Downloading Semester update v{} -> v{}",
        version,
        info.latest_version
    );

    let installer_path =
        match updater::download_installer(app, &st.app_data_dir, info, &version).await {
            Ok(p) => p,
            Err(err) => {
                log::error!("Update download failed: {err}");
                let _ = app.emit("update-installing", false);
                let _ = app.emit("update-error", err.clone());
                let fallback = idle_check_label(Some(info));
                update_tray_check_status(app, &fallback, true);
                return Err(err);
            }
        };

    if let Err(err) = updater::spawn_installer(&installer_path) {
        log::error!("Installer launch failed: {err}");
        let _ = app.emit("update-installing", false);
        let _ = app.emit("update-error", err.clone());
        let fallback = idle_check_label(Some(info));
        update_tray_check_status(app, &fallback, true);
        return Err(err);
    }

    exit_app_cleanly(app);
    Ok(())
}

async fn run_update_cycle(
    app: AppHandle,
    auto_install_override: Option<bool>,
    surface_errors: bool,
) {
    let Some(_guard) = UpdateBusyGuard::try_acquire() else {
        return;
    };
    let Some(st) = app.try_state::<AppState>() else {
        return;
    };
    let version = app.package_info().version.to_string();

    TRAY_STATUS_GEN.fetch_add(1, Ordering::SeqCst);
    let _ = app.emit("update-checking", true);
    update_tray_check_status(&app, "Checking for Updates...", false);

    let res = updater::check_for_update(&st.http, &version).await;
    let _ = app.emit("update-checking", false);

    let info = match res {
        Ok(i) => i,
        Err(err) => {
            log::warn!("Update check failed: {err}");
            if surface_errors {
                let _ = app.emit("update-error", err);
                update_tray_check_status(&app, "Update Check Failed", true);
                schedule_tray_status_reset(app);
            } else {
                let cached = st.latest_update.lock().ok().and_then(|g| g.clone());
                let label = idle_check_label(cached.as_ref());
                update_tray_check_status(&app, &label, true);
            }
            return;
        }
    };

    if let Ok(mut guard) = st.latest_update.lock() {
        *guard = Some(info.clone());
    }
    let _ = app.emit("update-checked", info.clone());

    if !info.update_available {
        if surface_errors {
            update_tray_check_status(&app, &format!("Up to date (v{version})"), true);
            schedule_tray_status_reset(app);
        } else {
            update_tray_check_status(&app, "Check for Updates", true);
        }
        return;
    }

    let auto_install = auto_install_override
        .unwrap_or_else(|| st.db.get_bool_pref("auto_update", true));

    let _ = app.emit("update-available", info.clone());

    if auto_install && info.download_url.is_some() {
        let _ = apply_update_inner(&app, &info).await;
    } else {
        let label = idle_check_label(Some(&info));
        update_tray_check_status(&app, &label, true);
    }
}

// ─── Legacy semester-core pure math commands ─────────────────────────────────

#[tauri::command]
fn core_calculate_percentage(attended: u32, total: u32) -> f64 {
    semester_core::calculations::calculate_percentage(attended, total)
}

#[tauri::command]
fn core_calculate_bunk_guard(attended: u32, total: u32, target: u32) -> BunkGuard {
    semester_core::calculations::calculate_bunk_guard(attended, total, target)
}

#[tauri::command]
fn core_simulate_future_attendance(
    attended: u32,
    total: u32,
    future_classes: u32,
    future_attended: u32,
) -> f64 {
    semester_core::calculations::simulate_future_attendance(
        attended,
        total,
        future_classes,
        future_attended,
    )
}

#[tauri::command]
fn core_export_timetable_qr(slots: Vec<TimetableSlot>) -> Result<String, String> {
    semester_core::sync::export_timetable_qr_string(slots)
}

#[tauri::command]
fn core_import_timetable_qr(payload: String) -> Result<Vec<TimetableSlot>, String> {
    semester_core::sync::import_timetable_qr_string(&payload)
}

#[tauri::command]
fn core_parse_ipu_results(
    json_str: String,
    default_semester: u32,
) -> Result<SemesterResultData, String> {
    semester_core::results::parse_ipu_raw_json(&json_str, default_semester)
}

// ─── External Browser / Mail Opener ──────────────────────────────────────────

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    external::open_url(&url)
}

// ─── Multi-Core Async SQLite Commands (spawn_blocking prevents UI stalls) ────

#[tauri::command]
async fn db_get_profile(state: State<'_, AppState>) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_profile())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_update_profile(state: State<'_, AppState>, patch: Value) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.update_profile(&patch))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_get_preferences(state: State<'_, AppState>) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_preferences())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_update_preferences(state: State<'_, AppState>, patch: Value) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.update_preferences(&patch))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_get_dashboard(state: State<'_, AppState>, semester: i64) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_dashboard_data(semester))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_get_subjects(
    state: State<'_, AppState>,
    semester: Option<i64>,
) -> Result<Vec<Value>, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_subjects(semester))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_get_subject(
    state: State<'_, AppState>,
    subject_id: String,
) -> Result<Option<Value>, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_subject_by_id(&subject_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_add_subject(state: State<'_, AppState>, payload: Value) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.add_subject(&payload))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_update_subject(
    state: State<'_, AppState>,
    subject_id: String,
    patch: Value,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.update_subject(&subject_id, &patch))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_delete_subject(state: State<'_, AppState>, subject_id: String) -> Result<bool, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.delete_subject(&subject_id))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_mark_attendance(
    state: State<'_, AppState>,
    subject_id: String,
    status: String,
    date: String,
    notes: Option<String>,
    substituted_by: Option<String>,
    semester: Option<i64>,
    log_type: Option<String>,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || {
        db.mark_attendance(
            &subject_id,
            &status,
            &date,
            notes.as_deref().unwrap_or(""),
            substituted_by.as_deref().unwrap_or(""),
            semester,
            log_type.as_deref().unwrap_or("Lecture"),
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_edit_attendance(
    state: State<'_, AppState>,
    log_id: String,
    status: String,
    notes: Option<String>,
    date: Option<String>,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || {
        db.edit_attendance(&log_id, &status, notes.as_deref(), date.as_deref())
    })
    .await
    .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_delete_attendance(state: State<'_, AppState>, log_id: String) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.delete_attendance(&log_id))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_mark_all_attendance(
    state: State<'_, AppState>,
    classes: Vec<Value>,
    status: String,
    date: String,
    semester: i64,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || {
        db.mark_all_attendance(&classes, &status, &date, semester)
    })
    .await
    .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_unmark_attendance_logs(
    state: State<'_, AppState>,
    log_ids: Vec<String>,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.unmark_attendance_logs(&log_ids))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_get_calendar_data(
    state: State<'_, AppState>,
    year: i32,
    month: u32,
    semester: Option<i64>,
) -> Result<Vec<Value>, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_calendar_data(year, month, semester))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_get_logs_for_date(
    state: State<'_, AppState>,
    date: String,
    semester: Option<i64>,
) -> Result<Vec<Value>, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_logs_for_date(&date, semester))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_get_classes_for_date(
    state: State<'_, AppState>,
    date: String,
    semester: i64,
) -> Result<Vec<Value>, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_classes_for_date(&date, semester))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_get_timetable(state: State<'_, AppState>, semester: i64) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_timetable(semester))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_save_timetable_structure(
    state: State<'_, AppState>,
    semester: i64,
    periods: Value,
) -> Result<(), String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.save_timetable_structure(semester, &periods))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(())
}

#[tauri::command]
async fn db_save_timetable_slot(
    state: State<'_, AppState>,
    semester: i64,
    slot: Value,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.save_timetable_slot(semester, &slot))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_delete_timetable_slot(
    state: State<'_, AppState>,
    slot_id: String,
    semester: i64,
    fallback_day: Option<String>,
    fallback_start: Option<String>,
) -> Result<bool, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || {
        db.delete_timetable_slot(
            &slot_id,
            semester,
            fallback_day.as_deref(),
            fallback_start.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_get_manual_courses(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_manual_courses())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_upsert_manual_course(
    state: State<'_, AppState>,
    course_id: Option<String>,
    payload: Value,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || {
        db.upsert_manual_course(course_id.as_deref(), &payload)
    })
    .await
    .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_delete_manual_course(
    state: State<'_, AppState>,
    course_id: String,
) -> Result<bool, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.delete_manual_course(&course_id))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_get_results(state: State<'_, AppState>) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_results_analytics())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_save_results(
    state: State<'_, AppState>,
    enrollment_number: String,
    student_info: Value,
    semesters: Vec<Value>,
    source: Option<String>,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let src = source.unwrap_or_else(|| "manual".to_string());
    let res = tokio::task::spawn_blocking(move || {
        db.save_semester_results_batch(&enrollment_number, &student_info, &semesters, &src)
    })
    .await
    .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_update_result_subject_credit(
    state: State<'_, AppState>,
    semester: i64,
    code: String,
    name: String,
    credits: i64,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || {
        db.update_result_subject_credit(semester, &code, &name, credits)
    })
    .await
    .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_get_notes(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_notes())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_save_note(state: State<'_, AppState>, note: Value) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.save_note(&note))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_delete_note(state: State<'_, AppState>, note_id: String) -> Result<bool, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.delete_note(&note_id))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_get_system_logs(
    state: State<'_, AppState>,
    limit: i64,
    offset: i64,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_system_logs(limit, offset))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_export_backup(state: State<'_, AppState>) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        let (_, payload) = db.compute_content_hash()?;
        Ok(payload)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_export_backup_to_downloads(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let target_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| format!("Could not resolve Downloads directory: {}", e))?;
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.export_backup_to_dir(&target_dir))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn db_import_backup(state: State<'_, AppState>, payload: Value) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.import_backup_json(&payload))
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_wipe_all_data(state: State<'_, AppState>) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.wipe_all_data())
        .await
        .map_err(|e| e.to_string())??;
    state.sync.mark_dirty();
    Ok(res)
}

#[tauri::command]
async fn db_reset_account_completely(state: State<'_, AppState>) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    let res = tokio::task::spawn_blocking(move || db.reset_account_completely())
        .await
        .map_err(|e| e.to_string())??;
    state.sync.disconnect().await?;
    Ok(res)
}

#[tauri::command]
async fn ai_local_query(
    state: State<'_, AppState>,
    message: String,
    semester: i64,
) -> Result<Value, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.query_local_assistant(&message, semester))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ai_get_config(state: State<'_, AppState>) -> Result<Value, String> {
    let ai = Arc::clone(&state.ai);
    tokio::task::spawn_blocking(move || ai.get_config())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ai_save_config(
    state: State<'_, AppState>,
    config: SaveAiConfigInput,
) -> Result<Value, String> {
    let ai = Arc::clone(&state.ai);
    tokio::task::spawn_blocking(move || ai.save_config(&config))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn ai_test_connection(
    state: State<'_, AppState>,
    provider: String,
    api_key: Option<String>,
    model: Option<String>,
) -> Result<Value, String> {
    state
        .ai
        .test_connection(&provider, api_key.as_deref(), model.as_deref())
        .await
}

#[tauri::command]
async fn ai_chat(
    state: State<'_, AppState>,
    message: String,
    history: Vec<ChatTurn>,
    semester: i64,
) -> Result<Value, String> {
    state.ai.chat(&message, &history, semester).await
}

#[tauri::command]
async fn ai_process_note(
    state: State<'_, AppState>,
    content: String,
    action: String,
    custom_prompt: Option<String>,
) -> Result<Value, String> {
    state
        .ai
        .process_note(&content, &action, custom_prompt.as_deref())
        .await
}

// ─── IPU ExamWeb Direct Portal Relay (User Solves CAPTCHA Manually) ──────────

#[tauri::command]
async fn ipu_fetch_captcha(state: State<'_, AppState>) -> Result<IpuCaptchaSession, String> {
    state.ipu.fetch_captcha().await
}

#[tauri::command]
async fn ipu_sync_results(
    state: State<'_, AppState>,
    enrollment_number: String,
    password: String,
    captcha: String,
    hidden_fields: HashMap<String, String>,
    field_names: IpuFieldNames,
    login_action: String,
    hash_password: Option<bool>,
) -> Result<Value, String> {
    let (student_info, semesters) = state
        .ipu
        .login_and_fetch_all(
            &enrollment_number,
            &password,
            &captcha,
            &hidden_fields,
            &field_names,
            &login_action,
            hash_password.unwrap_or(true),
        )
        .await?;

    let db = Arc::clone(&state.db);
    let enroll_clone = enrollment_number.trim().to_string();
    let saved = tokio::task::spawn_blocking(move || {
        db.save_semester_results_batch(&enroll_clone, &student_info, &semesters, "ipu_portal")
    })
    .await
    .map_err(|e| e.to_string())??;

    state.sync.mark_dirty();
    Ok(saved)
}

// ─── Google OAuth2 Desktop PKCE + Smart Automatic Drive AppData Sync ─────────

#[tauri::command]
async fn google_oauth_connect(
    state: State<'_, AppState>,
    client_id: Option<String>,
) -> Result<Value, String> {
    state.sync.start_google_oauth(client_id.as_deref()).await
}

#[tauri::command]
async fn drive_get_status(state: State<'_, AppState>) -> Result<Value, String> {
    state.sync.get_status().await
}

#[tauri::command]
async fn drive_set_auto_sync(state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    state.sync.set_auto_sync(enabled).await
}

#[tauri::command]
async fn drive_sync_now(state: State<'_, AppState>) -> Result<Value, String> {
    state.sync.sync_two_way(true).await
}

#[tauri::command]
async fn drive_pull_sync(state: State<'_, AppState>) -> Result<Value, String> {
    state.sync.pull_peer_changes().await
}

#[tauri::command]
async fn drive_list_backups(state: State<'_, AppState>) -> Result<Vec<Value>, String> {
    state.sync.list_backups().await
}

#[tauri::command]
async fn drive_restore_backup(
    state: State<'_, AppState>,
    file_id: String,
) -> Result<Value, String> {
    state.sync.restore_backup(&file_id).await
}

#[tauri::command]
async fn drive_download_backup(
    state: State<'_, AppState>,
    file_id: String,
) -> Result<Value, String> {
    state.sync.download_backup(&file_id).await
}

#[tauri::command]
async fn drive_download_backup_to_downloads(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    file_id: String,
    created_at: Option<String>,
) -> Result<Value, String> {
    let payload = state.sync.download_backup(&file_id).await?;
    let target_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| format!("Could not resolve Downloads directory: {}", e))?;
    let date_tag = created_at
        .as_deref()
        .and_then(|s| s.get(..10))
        .unwrap_or("snapshot")
        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '-', "_");
    let filename = format!("semester_cloud_backup_{}.json", date_tag);
    let pretty = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || -> Result<Value, String> {
        std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
        let final_path = target_dir.join(&filename);
        std::fs::write(&final_path, pretty.as_bytes()).map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "path": final_path.to_string_lossy().to_string(),
            "filename": filename,
            "size_bytes": pretty.len()
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn save_pdf_to_downloads(
    app: tauri::AppHandle,
    filename: String,
    pdf_base64: String,
) -> Result<Value, String> {
    use base64::Engine as _;
    let clean_name: String = filename
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(120)
        .collect();
    let final_name = if clean_name.to_lowercase().ends_with(".pdf") && clean_name.len() > 4 {
        clean_name
    } else {
        "Semester_Academic_Transcript.pdf".to_string()
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(pdf_base64.trim())
        .map_err(|e| format!("Invalid PDF payload: {}", e))?;
    if bytes.is_empty() || bytes.len() > 20 * 1024 * 1024 {
        return Err("PDF file size is out of safe bounds.".to_string());
    }
    let target_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| format!("Could not resolve Downloads directory: {}", e))?;
    let size = bytes.len();
    tokio::task::spawn_blocking(move || -> Result<Value, String> {
        std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
        let final_path = target_dir.join(&final_name);
        std::fs::write(&final_path, &bytes).map_err(|e| e.to_string())?;
        Ok(serde_json::json!({
            "path": final_path.to_string_lossy().to_string(),
            "filename": final_name,
            "size_bytes": size
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn drive_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    state.sync.disconnect().await
}

// ─── Native GitHub-Release Silent Updater & Startup Commands ────────────────

#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
fn get_cached_update(state: State<'_, AppState>) -> Option<updater::UpdateInfo> {
    state.latest_update.lock().ok().and_then(|g| g.clone())
}

#[tauri::command]
async fn check_for_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<updater::UpdateInfo, String> {
    let _guard = UpdateBusyGuard::try_acquire()
        .ok_or_else(|| "An update check or installation is already running".to_string())?;
    let version = app.package_info().version.to_string();

    TRAY_STATUS_GEN.fetch_add(1, Ordering::SeqCst);
    let _ = app.emit("update-checking", true);
    update_tray_check_status(&app, "Checking for Updates...", false);

    let res = updater::check_for_update(&state.http, &version).await;
    let _ = app.emit("update-checking", false);

    match res {
        Ok(info) => {
            if let Ok(mut guard) = state.latest_update.lock() {
                *guard = Some(info.clone());
            }
            let _ = app.emit("update-checked", info.clone());
            if info.update_available {
                let _ = app.emit("update-available", info.clone());
                let label = idle_check_label(Some(&info));
                update_tray_check_status(&app, &label, true);
            } else {
                update_tray_check_status(&app, &format!("Up to date (v{version})"), true);
                schedule_tray_status_reset(app);
            }
            Ok(info)
        }
        Err(err) => {
            update_tray_check_status(&app, "Update Check Failed", true);
            schedule_tray_status_reset(app);
            Err(err)
        }
    }
}

#[tauri::command]
async fn download_and_install_update(
    app: AppHandle,
    info: updater::UpdateInfo,
) -> Result<(), String> {
    let _guard = UpdateBusyGuard::try_acquire()
        .ok_or_else(|| "An update check or installation is already running".to_string())?;
    apply_update_inner(&app, &info).await
}

#[tauri::command]
async fn get_autostart_enabled(state: State<'_, AppState>) -> Result<bool, String> {
    let db = Arc::clone(&state.db);
    let pref = tokio::task::spawn_blocking(move || db.get_bool_pref("launch_at_startup", true))
        .await
        .map_err(|e| e.to_string())?;
    if cfg!(windows) {
        Ok(pref || startup::is_enabled())
    } else {
        Ok(pref)
    }
}

#[tauri::command]
async fn set_autostart_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    if !cfg!(debug_assertions) {
        startup::set_enabled(enabled)?;
    }
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        db.update_preferences(&serde_json::json!({ "launch_at_startup": enabled }))
    })
    .await
    .map_err(|e| e.to_string())??;
    update_tray_startup(&app, enabled);
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({ "launch_at_startup": enabled }),
    );
    Ok(enabled)
}

#[tauri::command]
async fn get_auto_update_enabled(state: State<'_, AppState>) -> Result<bool, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || db.get_bool_pref("auto_update", true))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_auto_update_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    let db = Arc::clone(&state.db);
    tokio::task::spawn_blocking(move || {
        db.update_preferences(&serde_json::json!({ "auto_update": enabled }))
    })
    .await
    .map_err(|e| e.to_string())??;
    update_tray_auto_update(&app, enabled);
    let _ = app.emit(
        "settings-changed",
        serde_json::json!({ "auto_update": enabled }),
    );
    if enabled {
        let app_c = app.clone();
        tauri::async_runtime::spawn(async move {
            run_update_cycle(app_c, Some(true), false).await;
        });
    }
    Ok(enabled)
}

// ─── Tauri App Entry ─────────────────────────────────────────────────────────

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed resolving app data dir: {}", e))?;
            updater::cleanup_updates_dir(&data_dir);

            let db_path = data_dir.join("semester_desktop_v2.db");
            let db = Arc::new(DesktopDb::open(db_path)?);
            let sync = DriveSyncManager::new(Arc::clone(&db));
            let ipu = Arc::new(IpuSessionManager::new());
            let ai = AiManager::new(Arc::clone(&db));
            let latest_update = Arc::new(Mutex::new(None));
            let http = reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(20))
                .build()
                .unwrap_or_default();

            let launch_at_startup = db.get_bool_pref("launch_at_startup", true);
            let auto_update = db.get_bool_pref("auto_update", true);
            if launch_at_startup && !cfg!(debug_assertions) {
                if let Err(err) = startup::set_enabled(true) {
                    log::warn!("Failed to sync Windows startup entry: {err}");
                }
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            let (tray_startup_handle, tray_auto_update_handle, tray_check_update_handle) = {
                let version = app.package_info().version.to_string();
                let open_main =
                    MenuItem::with_id(app, "open_main", "Open Semester", true, None::<&str>)?;
                let sep1 = PredefinedMenuItem::separator(app)?;
                let startup_item = CheckMenuItem::with_id(
                    app,
                    "toggle_startup",
                    "Start with Windows",
                    true,
                    launch_at_startup,
                    None::<&str>,
                )?;
                let auto_update_item = CheckMenuItem::with_id(
                    app,
                    "toggle_auto_update",
                    "Automatic Updates",
                    true,
                    auto_update,
                    None::<&str>,
                )?;
                let check_update_item = MenuItem::with_id(
                    app,
                    "check_updates",
                    "Check for Updates",
                    true,
                    None::<&str>,
                )?;
                let sep2 = PredefinedMenuItem::separator(app)?;
                let version_item = MenuItem::with_id(
                    app,
                    "version_info",
                    format!("Semester v{version}"),
                    false,
                    None::<&str>,
                )?;
                let github_item =
                    MenuItem::with_id(app, "open_github", "GitHub Repository", true, None::<&str>)?;
                let sep3 = PredefinedMenuItem::separator(app)?;
                let quit = MenuItem::with_id(app, "quit", "Quit Semester", true, None::<&str>)?;
                let menu = Menu::with_items(
                    app,
                    &[
                        &open_main,
                        &sep1,
                        &startup_item,
                        &auto_update_item,
                        &check_update_item,
                        &sep2,
                        &version_item,
                        &github_item,
                        &sep3,
                        &quit,
                    ],
                )?;

                if let Some(icon) = app.default_window_icon().cloned() {
                    let _ = TrayIconBuilder::with_id(TRAY_ID)
                        .icon(icon)
                        .menu(&menu)
                        .show_menu_on_left_click(false)
                        .tooltip(format!("Semester v{version}"))
                        .on_tray_icon_event(|tray, event| {
                            if let TrayIconEvent::DoubleClick {
                                button: MouseButton::Left,
                                ..
                            } = event
                            {
                                show_main_window(tray.app_handle());
                            } else if let TrayIconEvent::Click {
                                button: MouseButton::Left,
                                button_state: MouseButtonState::Up,
                                ..
                            } = event
                            {
                                show_main_window(tray.app_handle());
                            }
                        })
                        .on_menu_event(move |app, event| match event.id.as_ref() {
                            "open_main" => show_main_window(app),
                            "toggle_startup" => {
                                let app_c = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    if let Some(st) = app_c.try_state::<AppState>() {
                                        let next = !st.db.get_bool_pref("launch_at_startup", true);
                                        if !cfg!(debug_assertions) {
                                            if let Err(err) = startup::set_enabled(next) {
                                                log::warn!("Failed to update startup entry: {err}");
                                                update_tray_startup(&app_c, !next);
                                                return;
                                            }
                                        }
                                        let _ = st.db.update_preferences(
                                            &serde_json::json!({ "launch_at_startup": next }),
                                        );
                                        update_tray_startup(&app_c, next);
                                        let _ = app_c.emit(
                                            "settings-changed",
                                            serde_json::json!({ "launch_at_startup": next }),
                                        );
                                    }
                                });
                            }
                            "toggle_auto_update" => {
                                let app_c = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    if let Some(st) = app_c.try_state::<AppState>() {
                                        let next = !st.db.get_bool_pref("auto_update", true);
                                        let _ = st.db.update_preferences(
                                            &serde_json::json!({ "auto_update": next }),
                                        );
                                        update_tray_auto_update(&app_c, next);
                                        let _ = app_c.emit(
                                            "settings-changed",
                                            serde_json::json!({ "auto_update": next }),
                                        );
                                        if next {
                                            run_update_cycle(app_c, Some(true), false).await;
                                        }
                                    }
                                });
                            }
                            "check_updates" => {
                                let app_c = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    let cached_ready = app_c
                                        .try_state::<AppState>()
                                        .and_then(|st| {
                                            st.latest_update.lock().ok().and_then(|g| g.clone())
                                        })
                                        .filter(|info| {
                                            info.update_available && info.download_url.is_some()
                                        });
                                    if let Some(info) = cached_ready {
                                        if let Some(_guard) = UpdateBusyGuard::try_acquire() {
                                            if let Err(err) = apply_update_inner(&app_c, &info).await {
                                                log::warn!("Tray update install failed: {err}");
                                            }
                                        }
                                        return;
                                    }
                                    run_update_cycle(app_c, None, true).await;
                                });
                            }
                            "open_github" => {
                                let _ = external::open_url(updater::REPO_URL);
                            }
                            "quit" => exit_app_cleanly(app),
                            _ => {}
                        })
                        .build(app);
                }

                (
                    Some(startup_item),
                    Some(auto_update_item),
                    Some(check_update_item),
                )
            };

            app.manage(AppState {
                db,
                sync,
                ipu,
                ai,
                app_data_dir: data_dir,
                latest_update,
                http,
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                tray_startup_item: Mutex::new(tray_startup_handle),
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                tray_auto_update_item: Mutex::new(tray_auto_update_handle),
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                tray_check_update_item: Mutex::new(tray_check_update_handle),
            });

            // Background update check: 10s after start, then every 6 hours.
            {
                let app_u = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                    loop {
                        let enabled = app_u
                            .try_state::<AppState>()
                            .map(|st| st.db.get_bool_pref("auto_update", true))
                            .unwrap_or(true);
                        if enabled {
                            run_update_cycle(app_u.clone(), Some(true), false).await;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(6 * 60 * 60)).await;
                    }
                });
            }

            let is_autostart = startup::has_autostart_arg(std::env::args());
            if !is_autostart {
                show_main_window(app.handle());
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if !ALLOW_EXIT.load(Ordering::Relaxed) {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            core_calculate_percentage,
            core_calculate_bunk_guard,
            core_simulate_future_attendance,
            core_export_timetable_qr,
            core_import_timetable_qr,
            core_parse_ipu_results,
            open_external_url,
            get_app_version,
            get_cached_update,
            check_for_update,
            download_and_install_update,
            get_autostart_enabled,
            set_autostart_enabled,
            get_auto_update_enabled,
            set_auto_update_enabled,
            db_get_profile,
            db_update_profile,
            db_get_preferences,
            db_update_preferences,
            db_get_dashboard,
            db_get_subjects,
            db_get_subject,
            db_add_subject,
            db_update_subject,
            db_delete_subject,
            db_mark_attendance,
            db_edit_attendance,
            db_delete_attendance,
            db_mark_all_attendance,
            db_unmark_attendance_logs,
            db_get_calendar_data,
            db_get_logs_for_date,
            db_get_classes_for_date,
            db_get_timetable,
            db_save_timetable_structure,
            db_save_timetable_slot,
            db_delete_timetable_slot,
            db_get_manual_courses,
            db_upsert_manual_course,
            db_delete_manual_course,
            db_get_results,
            db_save_results,
            db_update_result_subject_credit,
            db_get_notes,
            db_save_note,
            db_delete_note,
            db_get_system_logs,
            db_export_backup,
            db_export_backup_to_downloads,
            db_import_backup,
            db_wipe_all_data,
            db_reset_account_completely,
            ai_local_query,
            ai_get_config,
            ai_save_config,
            ai_test_connection,
            ai_chat,
            ai_process_note,
            ipu_fetch_captcha,
            ipu_sync_results,
            google_oauth_connect,
            drive_get_status,
            drive_set_auto_sync,
            drive_sync_now,
            drive_pull_sync,
            drive_list_backups,
            drive_restore_backup,
            drive_download_backup,
            drive_download_backup_to_downloads,
            save_pdf_to_downloads,
            drive_disconnect,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|_app_handle, event| {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() && !ALLOW_EXIT.load(Ordering::Relaxed) {
                api.prevent_exit();
            }
        }
        let _ = event;
    });
}
