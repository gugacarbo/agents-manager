use crate::{
    domain::{ConfigDocument, ConfigFileEntry, SaveConfigRequest, SaveConfigResult, SecretSpan},
    error::CoreError,
};
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn disk_sha256(path: &Path) -> Result<String, CoreError> {
    Ok(hash(&fs::read(path)?))
}

pub fn read_config(entry: ConfigFileEntry) -> Result<ConfigDocument, CoreError> {
    // A missing file (discovered `exists=false` entry) opens as an empty
    // document whose hash indicates absence, so the UI can create it via
    // save with the absence sentinel; other I/O errors still surface.
    let content = match fs::read_to_string(&entry.path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let sha256 = hash(content.as_bytes());
    let secret_spans = detect_secrets(&content);
    Ok(ConfigDocument {
        entry,
        content,
        sha256,
        secret_spans,
    })
}

pub fn detect_secrets(content: &str) -> Vec<SecretSpan> {
    // Quoted values (JSON/TOML strings) plus bare TOML values (group 4) so
    // unquoted secrets under sensitive keys are still masked; prose/values
    // without an assignment shape are out of scope for this detector.
    let Ok(assignments) = Regex::new(
        r#"(?i)["']?([a-z0-9_.-]+)["']?\s*[:=]\s*(?:"((?:\\.|[^"\\\r\n])*)"|'([^'\r\n]*)'|([^\s#"'\[\{,\]]+))"#,
    ) else {
        return vec![];
    };
    let Ok(objects) = Regex::new(r#"(?i)["']?(?:env|headers)["']?\s*[:=]\s*\{([^{}]*)\}"#) else {
        return vec![];
    };
    let Ok(sections) = Regex::new(r"(?im)^\s*\[(?:[^\]\r\n]*[.])?(?:env|headers)\]\s*$") else {
        return vec![];
    };
    let mut ranges: Vec<(usize, usize)> = objects
        .captures_iter(content)
        .filter_map(|c| c.get(1).map(|m| (m.start(), m.end())))
        .collect();
    let Ok(any_section) = Regex::new(r"(?m)^\s*\[[^\]\r\n]+\]\s*$") else {
        return vec![];
    };
    for section in sections.find_iter(content) {
        let end = any_section
            .find_at(content, section.end())
            .map_or(content.len(), |m| m.start());
        ranges.push((section.end(), end));
    }
    assignments
        .captures_iter(content)
        .filter_map(|capture| {
            let key = capture.get(1)?.as_str().to_lowercase();
            let value = capture
                .get(2)
                .or_else(|| capture.get(3))
                .or_else(|| capture.get(4))?;
            let sensitive = [
                "token",
                "secret",
                "password",
                "passwd",
                "api_key",
                "api-key",
                "apikey",
                "authorization",
                "credential",
                "cookie",
                "session",
                "dsn",
                "private_key",
                "access_key",
            ]
            .iter()
            .any(|needle| key.contains(needle))
                || ranges
                    .iter()
                    .any(|(start, end)| value.start() >= *start && value.end() <= *end);
            if !sensitive || (value.as_str().starts_with("${") && value.as_str().ends_with('}')) {
                return None;
            }
            Some(SecretSpan {
                start_byte: u32::try_from(value.start()).ok()?,
                end_byte: u32::try_from(value.end()).ok()?,
                kind: key,
            })
        })
        .collect()
}

fn validate(path: &Path, content: &str) -> Result<(), CoreError> {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
    match extension.to_ascii_lowercase().as_str() {
        "json" => {
            serde_json::from_str::<serde_json::Value>(content).map_err(|e| {
                CoreError::SyntaxError {
                    message: e.to_string(),
                }
            })?;
        }
        "toml" => {
            content
                .parse::<toml::Table>()
                .map_err(|e| CoreError::SyntaxError {
                    message: e.message().to_owned(),
                })?;
        }
        _ => {}
    }
    Ok(())
}

/// Hash sentinel indicating "the file did not exist when read": either the
/// empty string or the SHA-256 of empty content.
pub fn indicates_absent(expected_sha256: &str) -> bool {
    expected_sha256.is_empty() || expected_sha256 == hash(b"")
}

/// `fsync` of a directory (Unix) so a rename/`keep` landing in it is
/// durable across a power loss, not only the file contents. Returns the
/// I/O error instead of swallowing it: every call site sits *after* a
/// successful persist, so — mirroring the best-effort backup rotation —
/// it must log the failure once and never fail the already-saved write.
fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

/// Logs a post-persist directory-sync failure without failing the save
/// that already landed (best-effort policy, like backup rotation).
fn log_sync_dir_failure(dir: &Path, error: &std::io::Error) {
    eprintln!(
        "failed to sync directory {} after save (rename may not be durable): {error}",
        dir.display()
    );
}

fn rotate_backups(backups_dir: &Path, prefix: &str) -> Result<(), CoreError> {
    let mut snapshots = fs::read_dir(backups_dir)?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    snapshots.sort();
    let excess = snapshots.len().saturating_sub(20);
    for old in snapshots.into_iter().take(excess) {
        fs::remove_file(old)?;
    }
    Ok(())
}

/// Replaces `path` atomically with `content` only if the on-disk hash still
/// matches `expected_sha256`. Preserves the current permissions and performs
/// NO full-file backup (callers own their persistence strategy, e.g. the
/// SPEC-0010 projection engine, which journals per-field undo records).
/// Crate-private: the public save path must go through `save_config`, which
/// owns the XDG backup/rotation policy (ADR-0004/0005).
#[allow(dead_code)]
pub(crate) fn replace_file_atomic(
    path: &Path,
    content: &str,
    expected_sha256: &str,
) -> Result<String, CoreError> {
    validate(path, content)?;
    let original = fs::read(path)?;
    if hash(&original) != expected_sha256 {
        return Err(CoreError::ExternalConflict);
    }
    let parent = path.parent().ok_or_else(|| CoreError::InvalidPath {
        path: path.display().to_string(),
    })?;
    let permissions = fs::metadata(path)?.permissions();
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.as_file().set_permissions(permissions)?;
    temp.write_all(content.as_bytes())?;
    temp.as_file().sync_all()?;
    // Re-check right before the swap, guarding against edits during staging.
    if disk_sha256(path)? != expected_sha256 {
        return Err(CoreError::ExternalConflict);
    }
    temp.persist(path).map_err(|e| CoreError::from(e.error))?;
    if let Err(error) = sync_dir(parent) {
        log_sync_dir_failure(parent, &error);
    }
    Ok(hash(content.as_bytes()))
}

pub fn save_config(
    request: &SaveConfigRequest,
    backups_dir: &Path,
) -> Result<SaveConfigResult, CoreError> {
    let path = Path::new(&request.path);
    validate(path, &request.content)?;
    // Reject a dangling symlink (the file itself or any ancestor) with a
    // clear error instead of creating directories/files through it or
    // replacing the link with a regular file: the target may point
    // outside the authorized tree and does not exist yet to resolve.
    for ancestor in path.ancestors() {
        let is_link =
            fs::symlink_metadata(ancestor).is_ok_and(|meta| meta.file_type().is_symlink());
        if is_link
            && matches!(ancestor.canonicalize(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err(CoreError::InvalidPath {
                path: format!(
                    "{} (dangling symlink: {})",
                    request.path,
                    ancestor.display()
                ),
            });
        }
    }
    // Resolve symlinks so the atomic rename replaces the real target instead
    // of silently breaking dotfiles-style links (link -> real file).
    let target = match fs::canonicalize(path) {
        Ok(canonical) => canonical,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => path.to_path_buf(),
        Err(e) => return Err(e.into()),
    };
    let force = request.force_overwrite == Some(true);
    let original: Option<Vec<u8>> = match fs::read(&target) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    match &original {
        Some(bytes) => {
            if !force && hash(bytes) != request.expected_sha256 {
                return Err(CoreError::ExternalConflict);
            }
        }
        None => {
            // A missing file may only be created when the caller read it as
            // absent (empty/empty-hash sentinel) or explicitly forces.
            if !force && !indicates_absent(&request.expected_sha256) {
                return Err(CoreError::ExternalConflict);
            }
        }
    }
    let parent = target.parent().ok_or_else(|| CoreError::InvalidPath {
        path: request.path.clone(),
    })?;
    if original.is_none() {
        fs::create_dir_all(parent)?;
    }
    let permissions = match fs::metadata(&target) {
        Ok(meta) => meta.permissions(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::Permissions::from_mode(0o644)
            }
            #[cfg(not(unix))]
            {
                return Err(e.into());
            }
        }
        Err(e) => return Err(e.into()),
    };
    let prefix = hash(request.path.as_bytes());
    let mut backup_path = String::new();
    if let Some(bytes) = &original {
        fs::create_dir_all(backups_dir)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| CoreError::IoError {
                message: e.to_string(),
            })?
            .as_nanos();
        let mut backup = tempfile::Builder::new()
            .prefix(&format!("{prefix}-{nanos:039}-"))
            .tempfile_in(backups_dir)?;
        backup.write_all(bytes)?;
        backup.as_file().sync_all()?;
        let (_, kept) = backup.keep().map_err(|e| CoreError::from(e.error))?;
        if let Err(error) = sync_dir(backups_dir) {
            log_sync_dir_failure(backups_dir, &error);
        }
        backup_path = kept.to_string_lossy().into_owned();
    }
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.as_file().set_permissions(permissions)?;
    temp.write_all(request.content.as_bytes())?;
    temp.as_file().sync_all()?;
    // Check again after preparing the write, guarding against edits during backup creation.
    // Residual TOCTOU: an edit landing between this recheck and the rename
    // below is overwritten, and the backup then holds the pre-edit content.
    // Closing it would need RENAME_EXCHANGE (Linux) plus a journal; the
    // recheck keeps the window to the rename syscall itself.
    let unchanged = match &original {
        Some(_) => {
            !force
                && fs::read(&target)
                    .map(|bytes| hash(&bytes) == request.expected_sha256)
                    .unwrap_or(false)
        }
        None => force || indicates_absent(&request.expected_sha256) && !target.exists(),
    };
    if !force && !unchanged {
        if !backup_path.is_empty() {
            let _ = fs::remove_file(&backup_path);
        }
        return Err(CoreError::ExternalConflict);
    }
    let persisted = temp.persist(&target).map_err(|e| CoreError::from(e.error));
    if persisted.is_ok()
        && let Err(error) = sync_dir(parent)
    {
        log_sync_dir_failure(parent, &error);
    }
    if let Err(e) = persisted {
        // Best-effort rotation also on failure so orphan backups do not pile up.
        let _ = rotate_backups(backups_dir, &format!("{prefix}-"));
        return Err(e);
    }
    // Rotation is best-effort after a successful persist: the save already
    // landed, so a rotation failure must not be reported as a failed save.
    if !backup_path.is_empty() {
        let _ = rotate_backups(backups_dir, &format!("{prefix}-"));
    }
    Ok(SaveConfigResult {
        sha256: hash(request.content.as_bytes()),
        backup_path,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn sync_dir_surfaces_missing_directory_as_error() {
        // Callers log this once and keep the already-persisted save; the
        // error must reach them instead of being swallowed.
        let missing = Path::new("/nonexistent-agents-manager-dir/config");
        assert!(sync_dir(missing).is_err());
    }

    #[test]
    fn sync_dir_succeeds_for_existing_directory() {
        let dir = tempfile::tempdir().unwrap();
        sync_dir(dir.path()).unwrap();
        log_sync_dir_failure(dir.path(), &std::io::Error::last_os_error());
    }
}
