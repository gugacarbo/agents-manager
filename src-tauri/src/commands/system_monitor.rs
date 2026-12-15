use std::sync::Arc;

use tauri::State;

use crate::system_monitor::storage::now_ms;
use crate::system_monitor::{
    SystemMetricsHistoryResponse, SystemMetricsSnapshot, SystemMonitorState, SystemMonitorStorage,
    SystemMonitorStorageInfo,
};

/// Returns a point-in-time snapshot of local host system telemetry.
#[tauri::command]
#[specta::specta]
pub fn get_system_metrics(state: State<'_, Arc<SystemMonitorState>>) -> SystemMetricsSnapshot {
    state.snapshot()
}

/// Returns historical system telemetry samples within `range_secs`, downsampled to `max_points`.
#[tauri::command]
#[specta::specta]
pub fn get_system_metrics_history(
    range_secs: u32,
    max_points: u32,
    storage: State<'_, Arc<SystemMonitorStorage>>,
) -> Result<SystemMetricsHistoryResponse, String> {
    storage.query_history(now_ms(), range_secs, max_points)
}

/// Returns SQLite storage summary information for the system monitor history.
#[tauri::command]
#[specta::specta]
pub fn get_system_monitor_storage_info(
    storage: State<'_, Arc<SystemMonitorStorage>>,
) -> Result<SystemMonitorStorageInfo, String> {
    storage.storage_info()
}

/// Updates the telemetry history retention period (1, 7, or 30 days) and prunes expired samples.
#[tauri::command]
#[specta::specta]
pub fn set_system_monitor_retention(
    retention_days: u32,
    storage: State<'_, Arc<SystemMonitorStorage>>,
) -> Result<SystemMonitorStorageInfo, String> {
    storage.set_retention_days(retention_days, now_ms())
}

/// Clears all recorded system monitor telemetry samples and compacts the SQLite database.
#[tauri::command]
#[specta::specta]
pub fn clear_system_monitor_history(
    storage: State<'_, Arc<SystemMonitorStorage>>,
) -> Result<SystemMonitorStorageInfo, String> {
    storage.clear_history()
}
