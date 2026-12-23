//! Snapshots taken before a save or removal, and the way back to them. Each
//! backup directory has a `manifest.json` mapping its files to the path they
//! were taken from.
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
    time::{SystemTime, UNIX_EPOCH},
};

const MANIFEST_NAME: &str = "manifest.json";
/// Snapshots kept for each original path.
const KEPT_PER_PATH: usize = 20;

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

fn now_nanos() -> Result<u128, CoreError> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| CoreError::IoError {
            message: e.to_string(),
        })?
        .as_nanos())
}

/// A snapshot name that sorts by creation time among those of one `prefix`.
pub(crate) fn snapshot_name(prefix: &str) -> Result<String, CoreError> {
    Ok(format!("{prefix}-{:039}", now_nanos()?))
}

/// Writes `bytes` to a new snapshot file in `dir`.
pub(crate) fn snapshot(dir: &Path, prefix: &str, bytes: &[u8]) -> Result<PathBuf, CoreError> {
    fs::create_dir_all(dir)?;
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{}-", snapshot_name(prefix)?))
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep().map_err(|e| CoreError::from(e.error))?;
    Ok(path)
}

/// Removes the oldest snapshots (files or trees) named `{prefix}-*` beyond the
/// limit. Best-effort: a failure must not fail the save it follows.
pub(crate) fn rotate(dir: &Path, prefix: &str) {
    let Ok(found) = fs::read_dir(dir) else {
        return;
    };
    let prefix = format!("{prefix}-");
    let mut snapshots = found
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    snapshots.sort();
    let excess = snapshots.len().saturating_sub(KEPT_PER_PATH);
    for old in snapshots.into_iter().take(excess) {
        let is_dir = fs::symlink_metadata(&old).is_ok_and(|m| m.is_dir());
        let removed = if is_dir {
            fs::remove_dir_all(&old)
        } else {
            fs::remove_file(&old)
        };
        if let Err(error) = removed {
            eprintln!("failed to rotate backup {}: {error}", old.display());
        }
    }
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

/// Whether another spelling of a backed up path is the file `target`. A path
/// that is itself a link now may have held content of its own when it was
/// backed up (a destination later linked to the library), so only its own
/// name lists it.
fn same_file(original: &Path, target: &Path) -> bool {
    !fs::symlink_metadata(original).is_ok_and(|m| m.is_symlink())
        && fs::canonicalize(original).is_ok_and(|o| o == target)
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
                    .is_some_and(|t| same_file(Path::new(&entry.original_path), t));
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

pub(crate) fn content(dirs: &[PathBuf], path: &str, id: &str) -> Result<String, CoreError> {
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
