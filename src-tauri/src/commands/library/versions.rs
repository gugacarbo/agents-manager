//! Previous versions of an item of the local library.
use super::*;
use agents_manager_core::domain::{ConfigBackup, ConfigBackupPreview};

/// Runs `work` with the local library's source and state directories, under the
/// registry lock. An SSH library keeps no version history to restore from.
fn with_local_library<T>(
    work: impl FnOnce(&Path, &Path) -> Result<T, CoreError>,
) -> Result<T, CoreError> {
    let _guard = registry_lock()?;
    match resolve_active_source_unlocked()? {
        ActiveLibrarySource::Local {
            source_dir,
            state_dir,
        } => work(&source_dir, &state_dir),
        ActiveLibrarySource::Ssh { .. } => Err(io_err(
            "previous versions are only kept for the local library",
        )),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn list_library_item_versions(item_id: String) -> Result<Vec<ConfigBackup>, CoreError> {
    run_blocking(move || {
        with_local_library(|source_dir, state_dir| {
            agents_manager_core::library::list_item_versions(source_dir, state_dir, &item_id)
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn read_library_item_version(
    item_id: String,
    version_id: String,
) -> Result<ConfigBackupPreview, CoreError> {
    run_blocking(move || {
        with_local_library(|source_dir, state_dir| {
            agents_manager_core::library::read_item_version(
                source_dir,
                state_dir,
                &item_id,
                &version_id,
            )
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn restore_library_item_version(
    item_id: String,
    version_id: String,
    expected_sha256: String,
) -> Result<LibraryItem, CoreError> {
    run_blocking(move || {
        with_local_library(|source_dir, state_dir| {
            agents_manager_core::library::restore_item_version(
                source_dir,
                state_dir,
                &item_id,
                &version_id,
                &expected_sha256,
            )
        })
    })
    .await
}
