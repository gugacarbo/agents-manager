use super::{ConfigRoots, authorized, data_dir, library_state_dir, registry_lock, run_blocking};
use crate::watcher::WatchState;
use agents_manager_core::backups;
use agents_manager_core::domain::{
    ConfigBackup, ConfigBackupPreview, ConfigDocument, SaveConfigRequest, SaveConfigResult,
    StructuredPreviewResult, StructuredSaveRequest,
};
use agents_manager_core::error::CoreError;
use std::path::{Path, PathBuf};

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConfigFileChanged {
    pub path: String,
    pub disk_sha256: Option<String>,
}

#[tauri::command]
#[specta::specta]
pub async fn read_config_file(path: String) -> Result<ConfigDocument, CoreError> {
    run_blocking(move || {
        let _guard = registry_lock()?;
        read_config_with(&ConfigRoots::current()?, Path::new(&path))
    })
    .await
}

fn read_config_with(roots: &ConfigRoots, path: &Path) -> Result<ConfigDocument, CoreError> {
    agents_manager_core::config::read_config(roots.authorize(path)?)
}

#[tauri::command]
#[specta::specta]
pub async fn save_config_file(request: SaveConfigRequest) -> Result<SaveConfigResult, CoreError> {
    run_blocking(move || {
        let _guard = registry_lock()?;
        save_config_with(
            &ConfigRoots::current()?,
            &data_dir()?.join("backups"),
            &request,
        )
    })
    .await
}

fn save_config_with(
    roots: &ConfigRoots,
    backups_dir: &Path,
    request: &SaveConfigRequest,
) -> Result<SaveConfigResult, CoreError> {
    roots.authorize(Path::new(&request.path))?;
    agents_manager_core::config::save_config(request, backups_dir)
}

#[tauri::command]
#[specta::specta]
pub async fn preview_structured_save(
    request: StructuredSaveRequest,
    draft_content: Option<String>,
) -> Result<StructuredPreviewResult, CoreError> {
    run_blocking(move || {
        let _guard = registry_lock()?;
        preview_structured_with(&ConfigRoots::current()?, &request, draft_content.as_deref())
    })
    .await
}

fn preview_structured_with(
    roots: &ConfigRoots,
    request: &StructuredSaveRequest,
    draft_content: Option<&str>,
) -> Result<StructuredPreviewResult, CoreError> {
    let entry = roots.authorize(Path::new(&request.path))?;
    agents_manager_core::structured::preview_structured(entry, request, draft_content)
}

#[tauri::command]
#[specta::specta]
pub async fn save_structured_config(
    request: StructuredSaveRequest,
    draft_content: Option<String>,
) -> Result<SaveConfigResult, CoreError> {
    run_blocking(move || {
        let _guard = registry_lock()?;
        save_structured_with(
            &ConfigRoots::current()?,
            &data_dir()?.join("backups"),
            &request,
            draft_content.as_deref(),
        )
    })
    .await
}

fn save_structured_with(
    roots: &ConfigRoots,
    backups_dir: &Path,
    request: &StructuredSaveRequest,
    draft_content: Option<&str>,
) -> Result<SaveConfigResult, CoreError> {
    let entry = roots.authorize(Path::new(&request.path))?;
    agents_manager_core::structured::save_structured(entry, request, backups_dir, draft_content)
}

/// Config saves and library syncs keep separate backup directories.
fn backup_dirs() -> Result<[PathBuf; 2], CoreError> {
    Ok([
        data_dir()?.join("backups"),
        library_state_dir()?.join("backups"),
    ])
}

#[tauri::command]
#[specta::specta]
pub async fn list_config_backups(path: String) -> Result<Vec<ConfigBackup>, CoreError> {
    run_blocking(move || {
        let _guard = registry_lock()?;
        ConfigRoots::current()?.authorize(Path::new(&path))?;
        Ok(backups::list(&backup_dirs()?, &path))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn read_config_backup(
    path: String,
    id: String,
) -> Result<ConfigBackupPreview, CoreError> {
    run_blocking(move || {
        let _guard = registry_lock()?;
        ConfigRoots::current()?.authorize(Path::new(&path))?;
        backups::read(&backup_dirs()?, &path, &id)
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn restore_config_backup(
    path: String,
    id: String,
    expected_sha256: String,
) -> Result<SaveConfigResult, CoreError> {
    run_blocking(move || {
        let _guard = registry_lock()?;
        ConfigRoots::current()?.authorize(Path::new(&path))?;
        let dirs = backup_dirs()?;
        backups::restore(&dirs, &dirs[0], &path, &id, &expected_sha256)
    })
    .await
}

/// Watches a file (see `WatchState`): each path gets its own watcher,
/// so opening a second file keeps change events flowing for the first.
/// Re-watching the same path replaces its watcher; a path's watcher is
/// dropped by `WatchState::unwatch` when its editor closes it.
#[tauri::command]
#[specta::specta]
pub async fn watch_config_file(
    state: tauri::State<'_, WatchState>,
    path: String,
) -> Result<(), CoreError> {
    let to_authorize = path.clone();
    run_blocking(move || authorized(&to_authorize).map(|_| ())).await?;
    let target = PathBuf::from(&path);
    let emitter = state
        .emitter
        .lock()
        .map_err(|err| CoreError::IoError {
            message: err.to_string(),
        })?
        .clone();
    let on_change = emitter.clone();
    state.watch(&target, move |changed| {
        if let Some(emit) = &on_change {
            emit(changed);
        }
    })?;
    // Report the current hash to cover changes between reading and subscribing.
    if let Some(emit) = emitter {
        emit(target);
    }
    Ok(())
}

/// Releases one watch reference for a config file when its editor closes it.
/// Only paths already being watched are affected, so a file whose project was
/// removed meanwhile is released too.
#[tauri::command]
#[specta::specta]
pub fn unwatch_config_file(
    state: tauri::State<'_, WatchState>,
    path: String,
) -> Result<(), CoreError> {
    state.unwatch(Path::new(&path))?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use agents_manager_core::domain::{ConfigCategory, ConfigFileEntry};

    /// Roots with a custom `CODEX_HOME` outside `home`, as when the env var is set.
    fn roots_with_custom_codex(temp: &Path) -> (ConfigRoots, PathBuf, PathBuf) {
        let home = temp.join("home");
        let custom = temp.join("custom-codex");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&custom).unwrap();
        let file = custom.join("config.toml");
        std::fs::write(&file, "model = \"x\"\n").unwrap();
        let secret = custom.join("secret.toml");
        std::fs::write(&secret, "k = 1\n").unwrap();
        let roots = ConfigRoots {
            claude_config_dir: None,
            codex_home: custom,
            registry: temp.join("data/projects.json"),
            home,
        };
        (roots, file, secret)
    }

    #[test]
    fn custom_codex_home_file_is_read_saved_and_structured_through_commands() {
        let temp = tempfile::tempdir().unwrap();
        let (roots, file, secret) = roots_with_custom_codex(temp.path());
        let backups = temp.path().join("backups");
        let hash = agents_manager_core::config::disk_sha256(&file).unwrap();

        // The file is listed by discovery, so the command paths must open it.
        assert!(read_config_with(&roots, &file).is_ok());
        assert!(
            preview_structured_with(
                &roots,
                &StructuredSaveRequest {
                    path: file.to_string_lossy().into_owned(),
                    expected_sha256: hash.clone(),
                    mcp_servers: None,
                    settings_patch: None,
                    settings_remove: Vec::new(),
                    settings_remove_paths: Vec::new(),
                    force_overwrite: None,
                },
                None,
            )
            .is_ok()
        );
        let saved = save_config_with(
            &roots,
            &backups,
            &SaveConfigRequest {
                path: file.to_string_lossy().into_owned(),
                content: "model = \"y\"\n".into(),
                expected_sha256: hash,
                force_overwrite: None,
            },
        );
        assert!(
            saved.is_ok(),
            "save must authorize custom CODEX_HOME: {saved:?}"
        );

        // Siblings in the same dir stay unauthorized.
        assert!(matches!(
            read_config_with(&roots, &secret),
            Err(CoreError::PathNotAllowed { .. })
        ));
    }

    #[test]
    fn config_roots_authorize_is_the_single_entry_point() {
        let temp = tempfile::tempdir().unwrap();
        let (roots, file, _) = roots_with_custom_codex(temp.path());
        let entry: ConfigFileEntry = roots.authorize(&file).unwrap();
        assert_eq!(entry.category, ConfigCategory::Settings);
    }
}
