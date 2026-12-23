use std::sync::Arc;

use tauri::{Emitter, State};

use crate::commands::{preferences_lock, preferences_path};
use crate::system_monitor::recorder::RecorderControl;
use crate::system_monitor::storage::now_ms;
use crate::system_monitor::switch;
use crate::system_monitor::{
    SystemMetricsHistoryResponse, SystemMetricsSnapshot, SystemMonitorState, SystemMonitorStorage,
    SystemMonitorStorageInfo,
};

/// Runs blocking work off the main thread, which also drives the UI.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| format!("system monitor task failed: {err}"))
}

/// Returns a point-in-time snapshot of local host system telemetry.
#[tauri::command]
#[specta::specta]
pub async fn get_system_metrics(
    state: State<'_, Arc<SystemMonitorState>>,
    control: State<'_, Arc<RecorderControl>>,
) -> Result<SystemMetricsSnapshot, String> {
    let state = Arc::clone(&state);
    let control = Arc::clone(&control);
    blocking(move || switch::live_snapshot(&control, || state.read())).await
}

/// Returns historical system telemetry samples within `range_secs`, downsampled to `max_points`.
#[tauri::command]
#[specta::specta]
pub async fn get_system_metrics_history(
    range_secs: u32,
    max_points: u32,
    storage: State<'_, Arc<SystemMonitorStorage>>,
) -> Result<SystemMetricsHistoryResponse, String> {
    let storage = Arc::clone(&storage);
    blocking(move || storage.query_history(now_ms(), range_secs, max_points)).await?
}

/// Returns SQLite storage summary information for the system monitor history.
#[tauri::command]
#[specta::specta]
pub async fn get_system_monitor_storage_info(
    storage: State<'_, Arc<SystemMonitorStorage>>,
) -> Result<SystemMonitorStorageInfo, String> {
    let storage = Arc::clone(&storage);
    blocking(move || storage.storage_info()).await?
}

/// Updates the telemetry history retention period (1, 7, or 30 days) and prunes expired samples.
#[tauri::command]
#[specta::specta]
pub async fn set_system_monitor_retention(
    retention_days: u32,
    storage: State<'_, Arc<SystemMonitorStorage>>,
) -> Result<SystemMonitorStorageInfo, String> {
    let storage = Arc::clone(&storage);
    blocking(move || {
        let clock_ms = storage.trusted_clock_ms(now_ms());
        storage.set_retention_days(retention_days, clock_ms)
    })
    .await?
}

/// Clears all recorded system monitor telemetry samples and compacts the SQLite database.
#[tauri::command]
#[specta::specta]
pub async fn clear_system_monitor_history(
    storage: State<'_, Arc<SystemMonitorStorage>>,
) -> Result<SystemMonitorStorageInfo, String> {
    let storage = Arc::clone(&storage);
    blocking(move || storage.clear_history()).await?
}

/// Returns whether background system monitor collection is switched on.
#[tauri::command]
#[specta::specta]
pub async fn get_system_monitor_enabled(
    control: State<'_, Arc<RecorderControl>>,
) -> Result<bool, String> {
    Ok(control.is_enabled())
}

/// Tells every window the switch value, so the main window and the tray popover stay in step.
const ENABLED_CHANGED_EVENT: &str = "system-monitor-enabled-changed";

/// Switches background collection on or off and saves the choice in the preferences file. If the
/// save fails, nothing changes and the error is returned.
#[tauri::command]
#[specta::specta]
pub async fn set_system_monitor_enabled<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    enabled: bool,
    control: State<'_, Arc<RecorderControl>>,
) -> Result<bool, String> {
    let control = Arc::clone(&control);
    blocking(move || {
        let _guard = preferences_lock().map_err(|err| err.to_string())?;
        let path = preferences_path().map_err(|err| err.to_string())?;
        switch::set_enabled(&path, &control, enabled)?;
        // Emitted under the lock, so that windows receive the values in the order they were saved.
        let _ = app.emit(ENABLED_CHANGED_EVENT, enabled);
        Ok(enabled)
    })
    .await?
}

/// Applies the localStorage value kept by earlier versions, once. A value already saved wins.
/// Returns the value in effect.
#[tauri::command]
#[specta::specta]
pub async fn migrate_system_monitor_enabled<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    enabled: bool,
    control: State<'_, Arc<RecorderControl>>,
) -> Result<bool, String> {
    let control = Arc::clone(&control);
    blocking(move || {
        let _guard = preferences_lock().map_err(|err| err.to_string())?;
        let path = preferences_path().map_err(|err| err.to_string())?;
        let effective = switch::adopt_legacy_enabled(&path, &control, enabled)?;
        let _ = app.emit(ENABLED_CHANGED_EVENT, effective);
        Ok(effective)
    })
    .await?
}
