//! Versioned persistence for SPEC-0010 exceptions and undo records.
//!
//! Lives OUTSIDE the profiles: the caller passes the storage directory (never
//! `$HOME` directly). Layout: `exceptions.json`, `undo/<operation>.json` and
//! `recovery/`. All writes are atomic with mode `0600`. Retention keeps the
//! last [`RETAINED_OPERATIONS`] completed operations per destination and never
//! expires pending recovery.
use agents_manager_core::error::CoreError;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Completed operations retained per destination.
pub const RETAINED_OPERATIONS: usize = 20;

/// Per-destination persistent exceptions (`destination -> field ids`).
pub type ExceptionMap = BTreeMap<String, Vec<String>>;

/// Status of a stored undo operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationStatus {
    Applied,
    Undone,
    RecoveryPending,
}

/// How a file's undo record should be interpreted at undo time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileUndoStatus {
    Applied,
    Stale,
    Conflict,
    RecoveryPending,
}

/// Undo record for one file inside one operation.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct FileUndo {
    pub file: String,
    /// Field-level undo entries for fields actually applied on this file.
    pub fields: Vec<UndoFieldRecord>,
    /// Hash observed right after the apply, when the file was mutated.
    pub post_apply_sha256: Option<String>,
    pub status: FileUndoStatus,
}

/// Field-level undo entry: the PREVIOUS value only (or absence), plus the
/// value applied — never a secret literal (sensitive fields are blocked
/// before they reach any journal).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct UndoFieldRecord {
    pub field_id: String,
    pub pointer: String,
    /// Previous value or explicit absence (absence removes the field).
    pub previous: PreviousValue,
    /// The value this operation applied.
    pub applied: serde_json::Value,
}

/// Previous value of a field, including explicit absence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreviousValue {
    Absent,
    Value(serde_json::Value),
}

/// Stored journal for one operation id.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct OperationJournal {
    pub operation_id: String,
    pub destination_id: String,
    pub status: OperationStatus,
    pub files: Vec<FileUndo>,
    /// Unix epoch milliseconds when the journal was first persisted.
    /// Drives temporal retention; missing legacy timestamps fall back to
    /// epoch zero and are pruned before newer journals.
    #[serde(default)]
    pub created_at: i64,
}

pub struct PreferenceStore {
    /// Storage root (caller-resolved; never `$HOME` directly).
    pub root: PathBuf,
}

fn ensure_mode_0600(path: &Path) -> Result<(), CoreError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn write_atomic_0600(path: &Path, content: &str) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or_else(|| CoreError::InvalidPath {
            path: path.display().to_string(),
        })?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    temp.write_all(content.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| CoreError::from(e.error))?;
    ensure_mode_0600(path)?;
    Ok(())
}

impl PreferenceStore {
    /// Creates a store rooted at `root` (caller-resolved, never `$HOME`).
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn undo_dir(&self) -> PathBuf {
        self.root.join("undo")
    }

    fn recovery_dir(&self) -> PathBuf {
        self.root.join("recovery")
    }

    fn journal_path(&self, operation_id: &str) -> PathBuf {
        self.undo_dir().join(format!("{operation_id}.json"))
    }

    fn destination_journal_path(&self, destination_id: &str, operation_id: &str) -> PathBuf {
        self.undo_dir()
            .join(destination_id)
            .join(format!("{operation_id}.json"))
    }

    fn destination_recovery_path(&self, destination_id: &str, operation_id: &str) -> PathBuf {
        self.recovery_dir()
            .join(destination_id)
            .join(format!("{operation_id}.json"))
    }

    /// Loads per-destination exceptions, or an empty map when absent.
    pub fn load_exceptions(&self) -> Result<ExceptionMap, CoreError> {
        let path = self.root.join("exceptions.json");
        match fs::read(&path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ExceptionMap::new()),
            Err(e) => Err(e.into()),
        }
    }

    /// Persists exceptions atomically with mode `0600`.
    pub fn save_exceptions(&self, exceptions: &ExceptionMap) -> Result<(), CoreError> {
        let json = serde_json::to_string_pretty(exceptions)?;
        write_atomic_0600(&self.root.join("exceptions.json"), &json)
    }

    /// Saves an operation journal. When `status` is [`OperationStatus::Applied`]
    /// and it lands in `undo/`, retention prunes the oldest completed journals
    /// of the same destination beyond [`RETAINED_OPERATIONS`]. Recovery-pending
    /// records go to `recovery/` and are NEVER expired.
    pub fn save_journal(&self, journal: &OperationJournal) -> Result<PathBuf, CoreError> {
        // Stamp the journal only on first creation: later updates (post-write
        // hash, undo status) must not turn it into a "new" operation for
        // retention purposes.
        let mut journal = journal.clone();
        if journal.created_at == 0 {
            journal.created_at = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|error| CoreError::IoError {
                    message: error.to_string(),
                })?
                .as_millis()
                .try_into()
                .unwrap_or(i64::MAX);
        }
        let journal = &journal;
        let json = serde_json::to_string_pretty(journal)?;
        let completed_path =
            self.destination_journal_path(&journal.destination_id, &journal.operation_id);
        let path = if journal.status == OperationStatus::RecoveryPending {
            let recovery_path =
                self.destination_recovery_path(&journal.destination_id, &journal.operation_id);
            // Move the journal-first record before writing its pending state;
            // a completed duplicate must never shadow recovery.
            if completed_path.exists() && !recovery_path.exists() {
                if let Some(parent) = recovery_path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::rename(&completed_path, &recovery_path)?;
            }
            recovery_path
        } else {
            completed_path
        };
        write_atomic_0600(&path, &json)?;
        if journal.status != OperationStatus::RecoveryPending {
            self.enforce_retention(&journal.destination_id)?;
        }
        Ok(path)
    }

    pub(crate) fn load_destination_journal(
        &self,
        destination_id: &str,
        operation_id: &str,
    ) -> Result<Option<OperationJournal>, CoreError> {
        for path in [
            self.destination_journal_path(destination_id, operation_id),
            self.destination_recovery_path(destination_id, operation_id),
        ] {
            match fs::read(&path) {
                Ok(bytes) => return Ok(Some(serde_json::from_slice(&bytes)?)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(None)
    }

    pub(crate) fn move_destination_journal(
        &self,
        destination_id: &str,
        operation_id: &str,
        pending: bool,
    ) -> Result<(), CoreError> {
        let from = self.destination_journal_path(destination_id, operation_id);
        let to = self.destination_recovery_path(destination_id, operation_id);
        if pending && from.exists() {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            if to.exists() {
                fs::remove_file(from)?;
            } else {
                fs::rename(from, &to)?;
                ensure_mode_0600(&to)?;
            }
        }
        Ok(())
    }

    /// Moves a journal between `undo/` and `recovery/` (and vice-versa),
    /// keeping its id.
    pub fn move_journal(&self, operation_id: &str, pending: bool) -> Result<(), CoreError> {
        let from = self.journal_path(operation_id);
        let to = if pending {
            self.recovery_dir().join(format!("{operation_id}.json"))
        } else {
            self.journal_path(operation_id)
        };
        if from.exists() {
            fs::rename(&from, &to)?;
            ensure_mode_0600(&to)?;
        }
        Ok(())
    }

    /// Loads a journal by operation id, checking legacy and destination-scoped
    /// paths in `undo/` then `recovery/`.
    pub fn load_journal(&self, operation_id: &str) -> Result<Option<OperationJournal>, CoreError> {
        for root in [self.undo_dir(), self.recovery_dir()] {
            let path = root.join(format!("{operation_id}.json"));
            match fs::read(&path) {
                Ok(bytes) => return Ok(Some(serde_json::from_slice(&bytes)?)),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            for journal in self.journals_in(root)? {
                if journal.operation_id == operation_id {
                    return Ok(Some(journal));
                }
            }
        }
        Ok(None)
    }

    fn journals_in(&self, root: PathBuf) -> Result<Vec<OperationJournal>, CoreError> {
        let mut paths = Vec::new();
        let entries = match fs::read_dir(root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                for nested in fs::read_dir(path)?.filter_map(Result::ok) {
                    paths.push(nested.path());
                }
            } else {
                paths.push(path);
            }
        }
        paths.sort();
        let mut journals = Vec::new();
        for path in paths {
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            journals.push(serde_json::from_slice(&fs::read(path)?)?);
        }
        Ok(journals)
    }

    /// Lists journals from both `undo/` and `recovery/`, including legacy files.
    pub fn list_journals(&self) -> Result<Vec<OperationJournal>, CoreError> {
        let mut journals = self.journals_in(self.undo_dir())?;
        journals.extend(self.journals_in(self.recovery_dir())?);
        Ok(journals)
    }

    fn enforce_retention(&self, destination_id: &str) -> Result<(), CoreError> {
        let mut completed: Vec<(PathBuf, OperationJournal)> = Vec::new();
        let root = self.undo_dir().join(destination_id);
        let entries = match fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            let journal: OperationJournal = serde_json::from_slice(&fs::read(&path)?)?;
            if journal.destination_id == destination_id
                && journal.status != OperationStatus::RecoveryPending
            {
                completed.push((path, journal));
            }
        }
        // Temporal retention: oldest operation first. Journals without a
        // timestamp (legacy records) sort at epoch zero. The file name only
        // breaks ties between journals created in the same millisecond.
        completed.sort_by(|a, b| {
            a.1.created_at
                .cmp(&b.1.created_at)
                .then_with(|| a.0.file_name().cmp(&b.0.file_name()))
        });
        let excess = completed.len().saturating_sub(RETAINED_OPERATIONS);
        for (path, _) in completed.into_iter().take(excess) {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    /// Creates the store directories.
    pub fn init(&self) -> Result<(), CoreError> {
        fs::create_dir_all(self.undo_dir())?;
        fs::create_dir_all(self.recovery_dir())?;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn journal(id: &str, destination: &str, status: OperationStatus) -> OperationJournal {
        OperationJournal {
            operation_id: id.to_string(),
            destination_id: destination.to_string(),
            status,
            files: vec![],
            created_at: 0,
        }
    }

    #[test]
    fn persists_and_reloads_exceptions_with_0600() {
        let dir = tempfile::tempdir().unwrap();
        let store = PreferenceStore::new(dir.path().to_owned());
        let mut exceptions = ExceptionMap::new();
        exceptions.insert("dest".into(), vec!["ui.locale".into()]);
        store.save_exceptions(&exceptions).unwrap();
        assert_eq!(store.load_exceptions().unwrap(), exceptions);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.path().join("exceptions.json"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn retention_keeps_recent_and_never_expires_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let store = PreferenceStore::new(dir.path().to_owned());
        store.init().unwrap();
        for index in 0..25 {
            let id = format!("{index:04}");
            let mut record = journal(&id, "dest", OperationStatus::Applied);
            record.files.push(FileUndo {
                file: "config.json".into(),
                fields: vec![UndoFieldRecord {
                    field_id: "ui.locale".into(),
                    pointer: "/locale".into(),
                    previous: PreviousValue::Absent,
                    applied: serde_json::json!("pt-BR"),
                }],
                post_apply_sha256: Some("abc".into()),
                status: FileUndoStatus::Applied,
            });
            store.save_journal(&record).unwrap();
        }
        store
            .save_journal(&journal(
                "pending",
                "dest",
                OperationStatus::RecoveryPending,
            ))
            .unwrap();
        let kept = store.list_journals().unwrap();
        let completed = kept
            .iter()
            .filter(|j| j.status == OperationStatus::Applied)
            .count();
        assert_eq!(completed, RETAINED_OPERATIONS);
        assert!(store.load_journal("pending").unwrap().is_some());
        assert!(store.load_journal("0000").unwrap().is_none());
        assert!(store.load_journal("0006").unwrap().is_some());
    }
}
