//! Previous versions of a library item, taken from the backups its saves made.
use super::*;
use crate::{
    backups,
    domain::{ConfigBackup, ConfigBackupPreview},
};

fn stored(source_dir: &Path, id: &str) -> Result<ItemMeta, CoreError> {
    let meta = get(source_dir, id)?;
    ensure_contained(source_dir, Path::new(&meta.source_path))?;
    Ok(meta)
}

/// The version as the editor shows it: TOML settings are edited as JSON.
fn version_content(meta: &ItemMeta, state_dir: &Path, version: &str) -> Result<String, CoreError> {
    let dirs = [state_dir.join("backups")];
    let raw = backups::content(&dirs, &meta.source_path, version)?;
    if meta.category == ConfigCategory::Settings && is_toml_path(Path::new(&meta.source_path)) {
        normalize_settings_content(&raw, ConfigFormat::Toml)
    } else {
        Ok(raw)
    }
}

/// Newest first.
pub fn list_item_versions(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
) -> Result<Vec<ConfigBackup>, CoreError> {
    let meta = stored(source_dir, id)?;
    Ok(backups::list(
        &[state_dir.join("backups")],
        &meta.source_path,
    ))
}

pub fn read_item_version(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    version: &str,
) -> Result<ConfigBackupPreview, CoreError> {
    let content = version_content(&stored(source_dir, id)?, state_dir, version)?;
    let secret_spans = detect_secrets(&content);
    Ok(ConfigBackupPreview {
        content,
        secret_spans,
    })
}

/// Saves a previous version like any edit: the current one is backed up and a
/// stale `expected_sha256` is a conflict.
pub fn restore_item_version(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    version: &str,
    expected_sha256: &str,
) -> Result<LibraryItem, CoreError> {
    let meta = stored(source_dir, id)?;
    let content = version_content(&meta, state_dir, version)?;
    save_item_with_state(
        source_dir,
        state_dir,
        &SaveLibraryItemRequest {
            item_id: Some(meta.id),
            category: meta.category,
            agent: meta.agent,
            name: meta.name,
            content,
            // Literal secrets in it were already stored once.
            confirm_literal_secrets: Some(true),
            expected_sha256: Some(expected_sha256.to_owned()),
        },
    )
}
