use crate::desktop::{create_private_dir_all, write_file_atomic};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Pre-mutation contents of the session/space files a switch may touch.
///
/// Rollback never deletes files that were not captured: a file created by
/// the mutation (or by the user) while the mutation ran is moved to a
/// dated quarantine bucket under the store backups dir, so its bytes stay
/// recoverable instead of being silently lost.
pub(super) struct MutationSnapshot {
    pub(super) dirs: Vec<(PathBuf, HashMap<PathBuf, Vec<u8>>)>,
    pub(super) files: HashMap<PathBuf, Option<Vec<u8>>>,
    /// Mode and mtime of the captured files, reapplied when they are rewritten.
    pub(super) meta: HashMap<PathBuf, (fs::Permissions, SystemTime)>,
    pub(super) captured_at: SystemTime,
    pub(super) quarantine_dir: Option<PathBuf>,
}

impl Default for MutationSnapshot {
    fn default() -> Self {
        Self {
            dirs: Vec::new(),
            files: HashMap::new(),
            meta: HashMap::new(),
            captured_at: UNIX_EPOCH,
            quarantine_dir: None,
        }
    }
}

impl MutationSnapshot {
    /// Captures the files of `dir` that a switch or import can rewrite.
    pub(super) fn capture_dir(&mut self, dir: PathBuf) {
        let mut files = HashMap::new();
        collect_snapshot_files(&dir, &mut files);
        for path in files.keys() {
            if let Ok(meta) = fs::metadata(path)
                && let Ok(modified) = meta.modified()
            {
                self.meta
                    .insert(path.clone(), (meta.permissions(), modified));
            }
        }
        self.dirs.push((dir, files));
    }

    /// Writes a captured file back with the mode and mtime it had.
    fn rewrite(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        write_file_atomic(path, bytes)?;
        if let Some((permissions, modified)) = self.meta.get(path) {
            File::options()
                .write(true)
                .open(path)?
                .set_modified(*modified)?;
            fs::set_permissions(path, permissions.clone())?;
        }
        Ok(())
    }

    fn quarantine_root(&self) -> PathBuf {
        if let Some(dir) = &self.quarantine_dir {
            return dir.clone();
        }
        // Manually built snapshots (unit tests) have no store dir; quarantine
        // next to the captured tree instead of deleting anything.
        let captured_ms = self
            .captured_at
            .duration_since(UNIX_EPOCH)
            .map(|age| age.as_millis())
            .unwrap_or_default();
        let stamp = format!("rollback-quarantine-{captured_ms}-{}", std::process::id());
        if let Some((dir, _)) = self.dirs.first()
            && let Some(root) = dir.parent().and_then(Path::parent)
        {
            return root.join(stamp);
        }
        if let Some(path) = self.files.keys().next()
            && let Some(parent) = path.parent()
        {
            return parent.join(stamp);
        }
        PathBuf::from(stamp)
    }

    fn quarantine_file(&self, dest: &Path, source: &Path) -> io::Result<()> {
        if let Some(parent) = dest.parent() {
            create_private_dir_all(parent)?;
        }
        match fs::rename(source, dest) {
            Ok(()) => Ok(()),
            Err(err) if is_cross_device(&err) => self.quarantine_copy_fallback(dest, source),
            Err(err) => Err(err),
        }
    }

    /// Cross-filesystem fallback (store and `~/.config/claude` on distinct
    /// mounts): copy, verify size + FNV-1a hash, and only then remove the
    /// origin — a failed copy/verify never loses the only bytes.
    fn quarantine_copy_fallback(&self, dest: &Path, source: &Path) -> io::Result<()> {
        if let Some(parent) = dest.parent() {
            create_private_dir_all(parent)?;
        }
        let metadata = fs::symlink_metadata(source)?;
        if metadata.is_dir() {
            // Empty dir (swept as residue): recreating it is enough —
            // `fs::copy` on a dir would fail spuriously on EXDEV.
            fs::create_dir_all(dest)?;
            return fs::remove_dir(source);
        }
        if metadata.file_type().is_symlink() {
            let target = fs::read_link(source)?;
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&target, dest)?;
            }
            #[cfg(not(unix))]
            {
                let _ = target;
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "cross-device symlink quarantine requires unix",
                ));
            }
            // Verify the recreated link points where the origin did.
            if fs::read_link(dest)? != target {
                let _ = fs::remove_file(dest);
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "quarantine symlink verification failed",
                ));
            }
            return fs::remove_file(source);
        }
        fs::copy(source, dest)?;
        let (src_size, src_hash) = file_size_and_hash(source)?;
        let (dst_size, dst_hash) = file_size_and_hash(dest)?;
        if src_size != dst_size || src_hash != dst_hash {
            let _ = fs::remove_file(dest);
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "quarantine copy verification failed",
            ));
        }
        fs::remove_file(source)
    }

    /// Copy (never rename/remove) the current contents of a captured path
    /// to quarantine when they differ from the captured bytes: the path is
    /// about to be rewritten with the captured content, so without this
    /// copy whatever the user wrote during the mutation would be lost
    /// same-path. The origin stays in place for the atomic rewrite.
    fn preserve_current_if_different(
        &self,
        dest: &Path,
        source: &Path,
        captured: &[u8],
    ) -> io::Result<()> {
        let current = match fs::read(source) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err),
        };
        if current == captured {
            return Ok(());
        }
        if let Some(parent) = dest.parent() {
            create_private_dir_all(parent)?;
        }
        fs::copy(source, dest)?;
        let (src_size, src_hash) = file_size_and_hash(source)?;
        let (dst_size, dst_hash) = file_size_and_hash(dest)?;
        if src_size != dst_size || src_hash != dst_hash {
            let _ = fs::remove_file(dest);
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "quarantine copy verification failed",
            ));
        }
        Ok(())
    }

    /// Best-effort restore: captured content is written back first, then
    /// uncaptured entries created during the mutation are quarantined.
    /// Errors are accumulated (`Vec`) instead of aborting at the first one,
    /// so a single failing rename never hides the captured content already
    /// restored — and never loses sight of what remains. Any accumulated
    /// error is returned after all steps were attempted.
    pub(super) fn restore(&self) -> io::Result<()> {
        let quarantine = self.quarantine_root();
        let mut errors: Vec<io::Error> = Vec::new();
        // 1. Captured content first. Before rewriting a captured path,
        // preserve its current (differing) contents in quarantine —
        // write_file_atomic would otherwise destroy them same-path.
        for (index, (dir, files)) in self.dirs.iter().enumerate() {
            if let Err(err) = create_private_dir_all(dir) {
                errors.push(err);
            }
            for (path, bytes) in files {
                let relative = path.strip_prefix(dir).unwrap_or_else(|_| {
                    path.file_name()
                        .map_or_else(|| Path::new("file"), Path::new)
                });
                let dest = quarantine
                    .join(index.to_string())
                    .join(".overwritten")
                    .join(relative);
                if fs::read(path).is_ok_and(|current| current == *bytes) {
                    continue;
                }
                if let Err(err) = self.preserve_current_if_different(&dest, path, bytes) {
                    // Never overwrite the live path when preserving its
                    // diverged contents failed: rewriting it would destroy
                    // the only copy. Keep the error and move on.
                    errors.push(err);
                    continue;
                }
                if let Err(err) = self.rewrite(path, bytes) {
                    errors.push(err);
                }
            }
        }
        for (index, (path, bytes)) in self.files.iter().enumerate() {
            if let Some(bytes) = bytes {
                let name = path.file_name().map_or_else(
                    || "file".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let dest = quarantine
                    .join("files")
                    .join(".overwritten")
                    .join(format!("{index}-{name}"));
                if fs::read(path).is_ok_and(|current| current == *bytes) {
                    continue;
                }
                if let Err(err) = self.preserve_current_if_different(&dest, path, bytes) {
                    // Same guard as the dirs lane: do not overwrite the
                    // live path without a preserved copy of its contents.
                    errors.push(err);
                    continue;
                }
                if let Err(err) = write_file_atomic(path, bytes) {
                    errors.push(err);
                }
            }
        }
        // 2. Quarantine whatever was not captured (never delete it).
        for (index, (dir, files)) in self.dirs.iter().enumerate() {
            let mut current = HashMap::new();
            collect_snapshot_files(dir, &mut current);
            for path in current.keys() {
                if files.contains_key(path) {
                    continue;
                }
                let relative = path.strip_prefix(dir).unwrap_or_else(|_| {
                    path.file_name()
                        .map_or_else(|| Path::new("file"), Path::new)
                });
                let dest = quarantine.join(index.to_string()).join(relative);
                if let Err(err) = self.quarantine_file(&dest, path) {
                    errors.push(err);
                }
            }
            // Symlinks created during the mutation (mtime at/after capture,
            // so pre-existing links are left alone) are quarantined too:
            // the recursive file sweep above does not follow/register them.
            for path in collect_snapshot_symlinks(dir) {
                if modified_at_or_after_capture(&path, self.captured_at)
                    && let Err(err) = self.quarantine_file(
                        &quarantine
                            .join(index.to_string())
                            .join(".symlinks")
                            .join(path.strip_prefix(dir).unwrap_or(Path::new("link"))),
                        &path,
                    )
                {
                    errors.push(err);
                }
            }
            // Empty dirs created during the mutation: quarantine them
            // (deepest first) instead of leaving rollback residue behind.
            let mut subdirs = collect_snapshot_dirs(dir);
            subdirs.sort_by_key(|a| std::cmp::Reverse(a.components().count()));
            for path in subdirs {
                if modified_at_or_after_capture(&path, self.captured_at)
                    && fs::read_dir(&path).is_ok_and(|mut read| read.next().is_none())
                    && let Err(err) = self.quarantine_file(
                        &quarantine
                            .join(index.to_string())
                            .join(".dirs")
                            .join(path.strip_prefix(dir).unwrap_or(Path::new("dir"))),
                        &path,
                    )
                {
                    errors.push(err);
                }
            }
        }
        for (index, (path, bytes)) in self.files.iter().enumerate() {
            if bytes.is_none() && fs::symlink_metadata(path).is_ok() {
                // Absent at capture: created after the snapshot. Quarantine
                // instead of deleting it (symlink_metadata also sees broken
                // symlinks, unlike Path::exists).
                let name = path.file_name().map_or_else(
                    || "file".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let dest = quarantine.join("files").join(format!("{index}-{name}"));
                if let Err(err) = self.quarantine_file(&dest, path) {
                    errors.push(err);
                }
            }
        }
        match errors.len() {
            0 => Ok(()),
            1 => Err(errors
                .into_iter()
                .next()
                .unwrap_or_else(|| io::Error::other("rollback restore failed"))),
            _ => {
                let detail = errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ");
                Err(io::Error::other(format!(
                    "rollback restore failed with {} errors: {detail}",
                    errors.len()
                )))
            }
        }
    }
}

/// Drops all but the `keep` most recently modified quarantine buckets
/// under `root` (bucket mtime, name as tie-break). Older buckets are
/// removed wholesale — including any user rescue file inside them.
pub(super) fn prune_quarantine_buckets(root: &Path, keep: usize) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(root) else {
        return Ok(());
    };
    let mut buckets: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            buckets.push((
                entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH),
                entry.path(),
            ));
        }
    }
    buckets.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut first_error: Option<io::Error> = None;
    for (_, path) in buckets.into_iter().skip(keep) {
        if let Err(err) = fs::remove_dir_all(&path)
            && first_error.is_none()
        {
            first_error = Some(err);
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn is_cross_device(err: &io::Error) -> bool {
    // EXDEV (18 on Linux/macOS) when source and quarantine live on
    // different filesystems; ErrorKind::CrossesDevices where available.
    err.kind() == io::ErrorKind::CrossesDevices || err.raw_os_error() == Some(18)
}

fn file_size_and_hash(path: &Path) -> io::Result<(u64, u64)> {
    use std::io::Read as _;
    let mut file = File::open(path)?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut size: u64 = 0;
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        size += read as u64;
        for byte in &buffer[..read] {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    Ok((size, hash))
}

/// Whether `path` was modified at/after capture, compared at second
/// granularity: some filesystems truncate mtimes, which would otherwise
/// hide entries created in the same second as the capture.
fn modified_at_or_after_capture(path: &Path, captured_at: SystemTime) -> bool {
    let modified_secs = path_modified_at(path)
        .duration_since(UNIX_EPOCH)
        .map(|age| age.as_secs())
        .unwrap_or_default();
    let captured_secs = captured_at
        .duration_since(UNIX_EPOCH)
        .map(|age| age.as_secs())
        .unwrap_or_default();
    modified_secs >= captured_secs
}

fn path_modified_at(path: &Path) -> SystemTime {
    fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(UNIX_EPOCH)
}

/// Recursively collects symlink paths under `dir` (never followed).
fn collect_snapshot_symlinks(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                out.push(entry.path());
            } else if file_type.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    out
}

/// Recursively collects real subdirectories under `dir` (root excluded,
/// symlinked dirs not followed).
fn collect_snapshot_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                out.push(entry.path());
                stack.push(entry.path());
            }
        }
    }
    out
}

/// Only chat indexes and project lists are written by a switch or import; the
/// rest of those trees (uploads, outputs) can be huge and is never touched.
fn is_mutable_file(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|name| {
        name == "spaces.json"
            || name == "archived-sessions.idx"
            || (name.starts_with("local_") && name.ends_with(".json"))
    })
}

/// Recursively collects regular files under `dir` (symlinks are not followed).
pub(super) fn collect_snapshot_files(dir: &Path, out: &mut HashMap<PathBuf, Vec<u8>>) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file()
                && is_mutable_file(&entry.file_name())
                && let Ok(bytes) = fs::read(&path)
            {
                out.insert(path, bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests;
