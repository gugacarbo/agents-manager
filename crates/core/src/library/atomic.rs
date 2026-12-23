//! Crash-safe replacement of library and target files.
use super::io;
use crate::error::CoreError;
use std::{fs, io::Write, path::Path};

/// Replaces `p` through a same-directory temp file and a rename. An existing
/// target keeps its permission bits, and the directory is synced so the
/// rename survives a crash.
pub(super) fn atomic(p: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    let parent = p.parent().ok_or_else(|| io("missing parent"))?;
    fs::create_dir_all(parent)?;
    let mut f = tempfile::NamedTempFile::new_in(parent)?;
    if let Ok(meta) = fs::metadata(p) {
        fs::set_permissions(f.path(), meta.permissions())?;
    }
    f.write_all(bytes)?;
    f.as_file().sync_all()?;
    f.persist(p).map_err(|e| CoreError::from(e.error))?;
    sync_dir(parent);
    Ok(())
}

/// The rename is already done, so a failed directory sync is logged rather
/// than reported as a failed write (some filesystems refuse directory fsync).
fn sync_dir(dir: &Path) {
    if let Err(error) = fs::File::open(dir).and_then(|d| d.sync_all()) {
        eprintln!(
            "failed to sync directory {} after write (rename may not be durable): {error}",
            dir.display()
        );
    }
}
