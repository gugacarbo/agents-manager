//! Sync state on disk, its locks and the views that list linked targets.
use super::*;
use std::cell::RefCell;

/// Moves a corrupt state file aside so the library keeps working. Returns
/// `None` when the file changed since the failed read (the caller retries).
/// A rename failure is propagated, never silently restarting over corrupt bytes.
pub(super) fn quarantine_corrupt_json(
    dir: &Path,
    file_name: &str,
    parse_error: &str,
    failed_bytes: &[u8],
) -> Result<Option<PathBuf>, CoreError> {
    let path = dir.join(file_name);
    // Writers hold this lock while they replace the file, so under it the
    // bytes compared below are still the ones renamed.
    let _lock = lock_unless_held(&path)?;
    match fs::read(&path) {
        Ok(current) if current.as_slice() != failed_bytes => {
            eprintln!(
                "warning: {file_name} in {} changed since the corrupt read ({parse_error}); preserving the current file instead of quarantining it",
                dir.display()
            );
            return Ok(None);
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let quarantine = dir.join(format!("{file_name}.quarantine-{stamp}.bak"));
    fs::rename(&path, &quarantine)?;
    eprintln!(
        "warning: {file_name} in {} is corrupt ({parse_error}); quarantined to {} and starting empty",
        dir.display(),
        quarantine.display()
    );
    Ok(Some(quarantine))
}

/// Reads a JSON list of state records. Corrupt contents are quarantined and
/// read as empty, so one bad file cannot block the whole library.
pub(super) fn read_state_list<T: serde::de::DeserializeOwned>(
    dir: &Path,
    file_name: &str,
) -> Result<Vec<T>, CoreError> {
    let path = dir.join(file_name);
    // Bounded retries: when the bytes changed between the failed parse and
    // the quarantine re-read, loop around and parse the current contents.
    for _ in 0..3 {
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        match serde_json::from_slice::<Vec<T>>(&bytes) {
            Ok(parsed) => return Ok(parsed),
            Err(err) => match quarantine_corrupt_json(dir, file_name, &err.to_string(), &bytes)? {
                Some(_quarantine) => return Ok(vec![]),
                None => continue,
            },
        }
    }
    Err(io(format!(
        "{file_name} kept changing while quarantining its corrupt contents"
    )))
}

pub(super) fn links(state_dir: &Path) -> Result<Vec<Link>, CoreError> {
    read_state_list(state_dir, "sync-state.json")
}

/// Cross-process guards for the library state files. Acquired in a
/// fixed order (index first, then sync-state) by every mutating
/// read-modify-write entry point so two app instances cannot lose
/// updates; when source and state share a directory the index lock
/// and the state lock are distinct files but guard distinct files.
pub(super) struct LibraryStateLocks {
    pub(super) _guards: Vec<FileLock>,
}

thread_local! {
    /// State files this thread already locked: the lock is not reentrant.
    static HELD: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct FileLock {
    path: PathBuf,
    _guard: crate::projects::RegistryGuard,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        HELD.with_borrow_mut(|held| held.retain(|p| p != &self.path));
    }
}

fn lock_unless_held(path: &Path) -> Result<Option<FileLock>, CoreError> {
    if HELD.with_borrow(|held| held.iter().any(|p| p == path)) {
        return Ok(None);
    }
    let guard = crate::projects::acquire_file_lock(path)?;
    HELD.with_borrow_mut(|held| held.push(path.to_path_buf()));
    Ok(Some(FileLock {
        path: path.to_path_buf(),
        _guard: guard,
    }))
}

pub(super) fn acquire_library_locks(
    source_dir: Option<&Path>,
    state_dir: &Path,
) -> Result<LibraryStateLocks, CoreError> {
    let mut guards = Vec::new();
    if let Some(source_dir) = source_dir {
        let index_file = source_dir.join("index.json");
        let state_file = state_dir.join("sync-state.json");
        if index_file != state_file {
            guards.extend(lock_unless_held(&index_file)?);
        }
    }
    guards.extend(lock_unless_held(&state_dir.join("sync-state.json"))?);
    Ok(LibraryStateLocks { _guards: guards })
}
/// `source` is the content of an item this machine cannot read from disk
/// (an SSH library); `None` reads it from the recorded path.
pub(super) fn link_to_sync_target(
    l: &Link,
    source: Option<&SourceSnapshot>,
    files: &FileCache,
) -> SyncTarget {
    SyncTarget {
        agent: l.agent,
        scope: l.scope,
        project_id: l.project_id.clone(),
        ssh_env_id: l.ssh_env_id.clone(),
        path: l.target_path.clone(),
        status: status(l, source, files),
        strategy: Some(l.strategy),
    }
}
pub fn list_state_targets(state_dir: &Path, item_id: &str) -> Result<Vec<SyncTarget>, CoreError> {
    let all = links(state_dir)?;
    let files = FileCache::default();
    Ok(all
        .iter()
        .filter(|l| l.item_id == item_id)
        .map(|l| link_to_sync_target(l, None, &files))
        .collect())
}
pub fn list_state_targets_for_ssh(
    state_dir: &Path,
    item_id: &str,
    source_id: &str,
    source: Option<&SourceSnapshot>,
) -> Result<Vec<SyncTarget>, CoreError> {
    let all = links(state_dir)?;
    let files = FileCache::default();
    Ok(all
        .iter()
        .filter(|l| l.item_id == item_id && l.belongs_to(source_id))
        .map(|l| link_to_sync_target(l, source, &files))
        .collect())
}
pub fn list_items_from_external(
    entries: &[ExternalLibraryItem],
    state_dir: &Path,
) -> Result<Vec<LibraryItem>, CoreError> {
    let all = links(state_dir)?;
    let files = FileCache::default();
    Ok(entries
        .iter()
        .map(|entry| LibraryItem {
            id: entry.id.clone(),
            category: entry.category,
            agent: entry.agent,
            name: entry.name.clone(),
            source_path: entry.source_path.clone(),
            has_literal_secrets: entry.has_literal_secrets,
            targets: all
                .iter()
                .filter(|l| l.item_id == entry.id && l.source_id != LOCAL_SOURCE_ID)
                .map(|l| link_to_sync_target(l, entry.source.as_ref(), &files))
                .collect(),
            source_missing: false,
        })
        .collect())
}
pub fn list_items_from_external_scoped(
    entries: &[ExternalLibraryItem],
    state_dir: &Path,
    source_id: &str,
) -> Result<Vec<LibraryItem>, CoreError> {
    let all = links(state_dir)?;
    let files = FileCache::default();
    Ok(entries
        .iter()
        .map(|entry| LibraryItem {
            id: entry.id.clone(),
            category: entry.category,
            agent: entry.agent,
            name: entry.name.clone(),
            source_path: entry.source_path.clone(),
            has_literal_secrets: entry.has_literal_secrets,
            targets: all
                .iter()
                .filter(|l| l.item_id == entry.id && l.belongs_to(source_id))
                .map(|l| link_to_sync_target(l, entry.source.as_ref(), &files))
                .collect(),
            source_missing: false,
        })
        .collect())
}
pub fn clear_item_links_for_ssh(
    state_dir: &Path,
    id: &str,
    source_id: &str,
) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(None, state_dir)?;
    let mut state = links(state_dir)?;
    let before = state.len();
    state.retain(|l| !(l.item_id == id && l.belongs_to(source_id)));
    if state.len() != before {
        write_json(&state_dir.join("sync-state.json"), &state)?;
    }
    Ok(())
}
