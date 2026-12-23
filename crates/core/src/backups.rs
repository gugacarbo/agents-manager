//! The way back to the versions replaced by a save. Each backup directory has
//! a `manifest.json` mapping its files to the path they were taken from.
use crate::{
    config::{self, detect_secrets},
    domain::{ConfigBackup, ConfigBackupPreview, SaveConfigRequest, SaveConfigResult},
    error::CoreError,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

const MANIFEST_NAME: &str = "manifest.json";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestEntry {
    file: String,
    original_path: String,
    created_at: String,
}

fn manifest(dir: &Path) -> Vec<ManifestEntry> {
    fs::read(dir.join(MANIFEST_NAME))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_manifest(dir: &Path, entries: &[ManifestEntry]) -> Result<(), CoreError> {
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(&serde_json::to_vec_pretty(entries)?)?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join(MANIFEST_NAME))
        .map_err(|e| CoreError::from(e.error))?;
    Ok(())
}

/// Adds a backup to the manifest and drops rotated entries. Best-effort: the
/// save it belongs to has already landed.
pub(crate) fn record(dir: &Path, backup: &Path, original: &Path) {
    let Some(file) = backup.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return;
    };
    let mut entries = manifest(dir);
    entries.push(ManifestEntry {
        file,
        original_path: original.to_string_lossy().into_owned(),
        created_at: chrono::Utc::now().to_rfc3339(),
    });
    entries.retain(|entry| dir.join(&entry.file).exists());
    if let Err(error) = write_manifest(dir, &entries) {
        eprintln!(
            "failed to update backup manifest in {}: {error}",
            dir.display()
        );
    }
}

/// Manifest entries of `path` whose backup is still a regular file directly
/// inside `dir` (skill tree snapshots and links are left out).
fn entries_for<'a>(
    dirs: &'a [PathBuf],
    path: &'a str,
) -> impl Iterator<Item = (PathBuf, ManifestEntry)> + 'a {
    let target = fs::canonicalize(path).ok();
    dirs.iter().flat_map(move |dir| {
        let target = target.clone();
        manifest(dir).into_iter().filter_map(move |entry| {
            let same = entry.original_path == path
                || target
                    .as_ref()
                    .is_some_and(|t| fs::canonicalize(&entry.original_path).is_ok_and(|o| o == *t));
            let plain = Path::new(&entry.file).file_name() == Some(entry.file.as_ref());
            let file = dir.join(&entry.file);
            let regular = plain && fs::symlink_metadata(&file).is_ok_and(|m| m.is_file());
            (same && regular).then_some((file, entry))
        })
    })
}

/// Versions of `path`, newest first. The caller authorizes `path`.
pub fn list(dirs: &[PathBuf], path: &str) -> Vec<ConfigBackup> {
    let mut backups: Vec<ConfigBackup> = entries_for(dirs, path)
        .map(|(_, entry)| ConfigBackup {
            id: entry.file,
            created_at: entry.created_at,
        })
        .collect();
    backups.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    backups
}

fn content(dirs: &[PathBuf], path: &str, id: &str) -> Result<String, CoreError> {
    let (file, _) = entries_for(dirs, path)
        .find(|(_, entry)| entry.file == id)
        .ok_or_else(|| CoreError::NotFound {
            target: "backup".into(),
        })?;
    Ok(fs::read_to_string(file)?)
}

pub fn read(dirs: &[PathBuf], path: &str, id: &str) -> Result<ConfigBackupPreview, CoreError> {
    let content = content(dirs, path, id)?;
    let secret_spans = detect_secrets(&content);
    Ok(ConfigBackupPreview {
        content,
        secret_spans,
    })
}

/// Restores a version through the normal save path: the current one is backed
/// up first and an `expected_sha256` that no longer matches is a conflict.
pub fn restore(
    dirs: &[PathBuf],
    backups_dir: &Path,
    path: &str,
    id: &str,
    expected_sha256: &str,
) -> Result<SaveConfigResult, CoreError> {
    config::save(
        &SaveConfigRequest {
            path: path.to_owned(),
            content: content(dirs, path, id)?,
            expected_sha256: expected_sha256.to_owned(),
            force_overwrite: None,
        },
        backups_dir,
        true,
    )
}
