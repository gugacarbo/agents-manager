//! Snapshots taken before the library overwrites or removes anything.
use super::{atomic::atomic, hash, io};
use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

/// Index beside the backups: maps each backup file back to the path it saved.
const MANIFEST_NAME: &str = "manifest.json";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestEntry {
    file: String,
    original_path: String,
    created_at: String,
}

/// Records a backup in the manifest and drops entries whose file was rotated
/// away. Best-effort: the backup itself is already on disk.
fn record_backup(dir: &Path, backup: &Path, original: &Path) {
    let manifest_path = dir.join(MANIFEST_NAME);
    let mut entries: Vec<ManifestEntry> = fs::read(&manifest_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let Some(file) = backup.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return;
    };
    entries.push(ManifestEntry {
        file,
        original_path: original.to_string_lossy().into_owned(),
        created_at: chrono::Utc::now().to_rfc3339(),
    });
    entries.retain(|entry| dir.join(&entry.file).exists());
    let result = serde_json::to_vec_pretty(&entries)
        .map_err(CoreError::from)
        .and_then(|bytes| atomic(&manifest_path, &bytes));
    if let Err(err) = result {
        eprintln!(
            "failed to update backup manifest in {}: {err}",
            dir.display()
        );
    }
}

pub(super) fn backup_file(dir: &Path, target: &Path) -> Result<Option<String>, CoreError> {
    let bytes = match fs::read(target) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    fs::create_dir_all(dir)?;
    let prefix = hash(target.to_string_lossy().as_bytes());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| io(e.to_string()))?
        .as_nanos();
    let mut f = tempfile::Builder::new()
        .prefix(&format!("{prefix}-{nanos:039}-"))
        .tempfile_in(dir)?;
    f.write_all(&bytes)?;
    f.as_file().sync_all()?;
    let (_, path) = f.keep().map_err(|e| CoreError::from(e.error))?;
    record_backup(dir, &path, target);
    let mut all = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(&format!("{prefix}-"))
        })
        .map(|e| e.path())
        .collect::<Vec<_>>();
    all.sort();
    let excess = all.len().saturating_sub(20);
    for old in all.into_iter().take(excess) {
        fs::remove_file(old)?;
    }
    Ok(Some(path.to_string_lossy().into_owned()))
}
pub(super) fn backup_skill_tree(dir: &Path, skill_dir: &Path) -> Result<Option<String>, CoreError> {
    if fs::symlink_metadata(skill_dir).is_err() {
        return Ok(None);
    }
    fs::create_dir_all(dir)?;
    let prefix = hash(skill_dir.to_string_lossy().as_bytes());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| io(e.to_string()))?
        .as_nanos();
    let bucket = dir.join(format!("skill-{prefix}-{nanos:039}"));
    copy_preserving_links(skill_dir, &bucket, true)?;
    record_backup(dir, &bucket, skill_dir);
    let bucket_prefix = format!("skill-{prefix}-");
    let mut all = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&bucket_prefix))
        .map(|e| e.path())
        .collect::<Vec<_>>();
    all.sort();
    let excess = all.len().saturating_sub(20);
    for old in all.into_iter().take(excess) {
        let _ = fs::remove_dir_all(&old);
    }
    Ok(Some(bucket.to_string_lossy().into_owned()))
}
/// Copies a tree for a backup: symlinks other than the root `SKILL.md` are
/// recorded as links, so a tree the library cannot sync can still be removed.
fn copy_preserving_links(source: &Path, target: &Path, root: bool) -> Result<(), CoreError> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let dest = target.join(entry.file_name());
        if kind.is_dir() {
            copy_preserving_links(&entry.path(), &dest, false)?;
        } else if kind.is_file() || (root && entry.file_name() == "SKILL.md") {
            fs::copy(entry.path(), &dest)?;
        } else if kind.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(fs::read_link(entry.path())?, &dest)?;
        }
    }
    Ok(())
}
