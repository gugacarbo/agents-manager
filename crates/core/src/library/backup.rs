//! Snapshots taken before the library overwrites or removes anything.
use super::hash;
use crate::{backups, error::CoreError};
use std::{fs, path::Path};

pub(super) fn backup_file(dir: &Path, target: &Path) -> Result<Option<String>, CoreError> {
    let bytes = match fs::read(target) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let prefix = hash(target.to_string_lossy().as_bytes());
    let path = backups::snapshot(dir, &prefix, &bytes)?;
    backups::rotate(dir, &prefix);
    backups::record(dir, &path, target);
    Ok(Some(path.to_string_lossy().into_owned()))
}
pub(super) fn backup_skill_tree(dir: &Path, skill_dir: &Path) -> Result<Option<String>, CoreError> {
    if fs::symlink_metadata(skill_dir).is_err() {
        return Ok(None);
    }
    fs::create_dir_all(dir)?;
    let prefix = format!("skill-{}", hash(skill_dir.to_string_lossy().as_bytes()));
    let bucket = dir.join(backups::snapshot_name(&prefix)?);
    copy_preserving_links(skill_dir, &bucket, true)?;
    backups::rotate(dir, &prefix);
    backups::record(dir, &bucket, skill_dir);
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
