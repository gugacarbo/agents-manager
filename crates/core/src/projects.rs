use crate::{
    domain::{ProjectEntry, ProjectSummary},
    error::CoreError,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

/// Cross-process advisory lock for the registry read-modify-write cycle
/// (the in-process `Mutex` in the Tauri layer cannot coordinate two app
/// instances). Implemented as an O_EXCL lock file next to the registry.
///
/// A heartbeat thread in `RegistryGuard` refreshes the lockfile mtime
/// every ~2s while the holder lives, so a live holder never crosses the
/// 10s stale threshold however long the critical section takes. Only a
/// crashed holder (no heartbeat, `Drop` never runs) leaves a lock that
/// goes stale. Breaking a stale lock and releasing it both claim the
/// file by renaming it to a unique name first: rename is atomic, so
/// exactly one breaker/release wins the current lockfile instead of a
/// blind `remove_file` racing a successor's fresh lock. Each holder
/// writes a unique token; after claiming by rename the token is checked
/// in the claimed file before it is deleted, so a holder whose lock was
/// broken as stale cannot delete a successor's lock.
pub(crate) struct RegistryGuard {
    path: std::path::PathBuf,
    token: String,
    stop: Option<std::sync::mpsc::Sender<()>>,
    heartbeat: Option<std::thread::JoinHandle<()>>,
}

fn unique_lock_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!(
        "{}-{nanos}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Releases a lockfile that `Drop` claimed by rename. When the claimed
/// file is ours it is deleted. When it is a successor's lock moved aside
/// by our rename, it is restored without overwriting an occupied
/// `lock_path` *on the hard-link path*: the hard-link restore only
/// succeeds while the path is absent (`EEXIST` means a successor won and
/// the path is left untouched), and on success the claim alias is dropped
/// (same inode). Only when a newer lock already occupies `lock_path` is
/// the claimed file a superseded duplicate that is safe to delete. On
/// filesystems without hard-link support that guarantee does not hold —
/// see the residual race below.
///
/// Residual race (filesystems without hard-link support only): the
/// hard-link restore fails as unsupported (EPERM/EXDEV/ENOSYS) and there
/// is no `renameat2(RENAME_NOREPLACE)` available (`libc` is not a
/// dependency of this crate), so the claimed file is renamed back after
/// an absent-check. That check-then-rename window (microseconds) is
/// still racy: a successor creating its lock in the window would have
/// its inode replaced by the Unix `rename`, letting two holders proceed.
fn release_claimed_lock(
    claimed: &Path,
    lock_path: &Path,
    ours: bool,
    hard_link: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) {
    if ours {
        let _ = fs::remove_file(claimed);
        return;
    }
    match hard_link(claimed, lock_path) {
        Ok(()) => {
            let _ = fs::remove_file(claimed);
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // `EEXIST`: a successor already created its lock at the path
            // between our claim and this restore. Never touch that path;
            // the claimed inode is a superseded duplicate of the lock the
            // successor replaced, so the claim alias is safe to delete.
            let _ = fs::remove_file(claimed);
        }
        Err(_) if fs::symlink_metadata(lock_path).is_err() => {
            // Hard-link unsupported on this filesystem: rename the claimed
            // successor lock back into place (never delete another
            // holder's only lock copy) while the path is absent. See the
            // declared residual race above: Unix `rename` replaces the
            // destination, so a successor created between this check and
            // the rename would be overwritten.
            let _ = fs::rename(claimed, lock_path);
        }
        Err(_) => {
            // A newer lock occupies the path; the claimed file is a
            // superseded duplicate of an already-replaced lock.
            let _ = fs::remove_file(claimed);
        }
    }
}

/// Removes orphaned `*.lock.stale-*` / `*.lock.release-*` claim files
/// left behind by crashed holders or lost restore races, once they are
/// older than the stale threshold. Fresh claims are kept: a concurrent
/// release may still be about to restore or verify one.
fn sweep_stale_lock_claims(lock_path: &Path, stale_after: std::time::Duration) {
    let Some(parent) = lock_path.parent() else {
        return;
    };
    let lock_name = lock_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "projects.json.lock".to_owned());
    let prefixes = [
        format!("{lock_name}.stale-"),
        format!("{lock_name}.release-"),
    ];
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !prefixes
            .iter()
            .any(|prefix| name.starts_with(prefix.as_str()))
        {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > stale_after));
        if stale {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Atomically claims `lock_path` by renaming it aside. Returns the claim
/// path only for the caller whose rename succeeded.
fn claim_lockfile(lock_path: &Path, purpose: &str) -> Option<std::path::PathBuf> {
    let file_name = lock_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "projects.json.lock".to_owned());
    let claimed =
        lock_path.with_file_name(format!("{file_name}.{purpose}-{}", unique_lock_suffix()));
    fs::rename(lock_path, &claimed).ok().map(|()| claimed)
}

impl Drop for RegistryGuard {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(heartbeat) = self.heartbeat.take() {
            let _ = heartbeat.join();
        }
        // Claim by rename instead of check-then-remove: between reading
        // the token and `remove_file` a successor could have broken this
        // (stale) lock and created its own; the rename atomically takes
        // whichever file is current, and the token is verified on the
        // claimed inode before anything is deleted.
        let Some(claimed) = claim_lockfile(&self.path, "release") else {
            return;
        };
        let ours = fs::read_to_string(&claimed).is_ok_and(|c| c.trim() == self.token);
        release_claimed_lock(&claimed, &self.path, ours, |from, to| {
            fs::hard_link(from, to)
        });
    }
}

const REGISTRY_LOCK_STALE: std::time::Duration = std::time::Duration::from_secs(10);
const REGISTRY_LOCK_HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(2);
const REGISTRY_LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

fn acquire_registry_lock(registry: &Path) -> Result<RegistryGuard, CoreError> {
    acquire_registry_lock_with(
        registry,
        REGISTRY_LOCK_STALE,
        REGISTRY_LOCK_HEARTBEAT,
        REGISTRY_LOCK_WAIT,
    )
}

/// Shared cross-process file lock (O_EXCL + token + heartbeat + atomic
/// stale-break/release by rename) for other state files such as the
/// library `index.json` / `sync-state.json`. The lock file is
/// `<file_name>.lock` next to `file`.
pub(crate) fn acquire_file_lock(file: &Path) -> Result<RegistryGuard, CoreError> {
    acquire_registry_lock(file)
}

fn acquire_registry_lock_with(
    registry: &Path,
    stale_after: std::time::Duration,
    heartbeat_every: std::time::Duration,
    wait_budget: std::time::Duration,
) -> Result<RegistryGuard, CoreError> {
    let file_name = registry
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "projects.json".to_owned());
    let lock_path = registry.with_file_name(format!("{file_name}.lock"));
    if let Some(parent) = lock_path.parent() {
        fs::create_dir_all(parent)?;
    }
    sweep_stale_lock_claims(&lock_path, stale_after);
    let token = unique_lock_suffix();
    let poll = std::time::Duration::from_millis(50);
    let attempts = (wait_budget.as_millis() / poll.as_millis().max(1)).max(1);
    for _ in 0..attempts {
        match fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(mut file) => {
                let _ = write!(file, "{token}");
                let _ = file.flush();
                let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
                let heartbeat_token = token.clone();
                // The heartbeat owns the lock fd: it reads the token
                // back through the same handle and refreshes mtime on
                // it, closing the window where a token read by path is
                // followed by a touch of a different (successor) file
                // swapped in at that path.
                let heartbeat = std::thread::spawn(move || {
                    loop {
                        match stop_rx.recv_timeout(heartbeat_every) {
                            Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        }
                        // Stop heartbeating a lock we no longer own (it
                        // was claimed/broken by a waiter): touching a
                        // successor's file would keep it alive wrongly.
                        if file.seek(SeekFrom::Start(0)).is_err() {
                            return;
                        }
                        let mut contents = String::new();
                        if file.read_to_string(&mut contents).is_err()
                            || contents.trim() != heartbeat_token
                        {
                            return;
                        }
                        let _ = file.set_modified(std::time::SystemTime::now());
                    }
                });
                return Ok(RegistryGuard {
                    path: lock_path,
                    token,
                    stop: Some(stop_tx),
                    heartbeat: Some(heartbeat),
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Snapshot the current lock's token before claiming: a
                // concurrent waiter may replace the stale lock with a
                // fresh one between this check and the rename below, so
                // the claimed file must be verified after the fact.
                let observed_token = fs::read_to_string(&lock_path).ok();
                let stale = fs::metadata(&lock_path)
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > stale_after));
                if stale && let Some(claimed) = claim_lockfile(&lock_path, "stale") {
                    let claimed_stale = fs::metadata(&claimed)
                        .and_then(|m| m.modified())
                        .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > stale_after));
                    let claimed_token = fs::read_to_string(&claimed).ok();
                    let token_matches = match (&observed_token, &claimed_token) {
                        (Some(observed), Some(claimed_token)) => observed == claimed_token,
                        _ => claimed_stale,
                    };
                    if claimed_stale && token_matches {
                        // The claimed file really is the stale lock:
                        // only this waiter proceeds to recreate it; the
                        // loser loops and contends on O_EXCL.
                        let _ = fs::remove_file(&claimed);
                    } else {
                        // We renamed a successor's fresh lock by
                        // mistake: put it back without overwriting.
                        release_claimed_lock(&claimed, &lock_path, false, |from, to| {
                            fs::hard_link(from, to)
                        });
                    }
                    continue;
                }
                std::thread::sleep(poll);
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(CoreError::IoError {
        message: format!("timed out acquiring file lock: {}", lock_path.display()),
    })
}
/// Best-effort quarantine backup of a registry file that contained
/// malformed/duplicate entries: the original bytes are kept next to the
/// registry under a content-derived name (created at most once per
/// distinct content) so discarding an entry never loses the only copy.
/// Returns the backup path when a new quarantine file was created.
fn quarantine_registry_bytes(registry: &Path, bytes: &[u8]) -> Option<std::path::PathBuf> {
    let digest = format!("{:x}", Sha256::digest(bytes));
    let file_name = registry.file_name()?;
    let backup = registry.with_file_name(format!(
        "{}.quarantine-{}.bak",
        file_name.to_string_lossy(),
        &digest[..12.min(digest.len())]
    ));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&backup)
        .and_then(|mut file| file.write_all(bytes))
    {
        Ok(()) => Some(backup),
        Err(_) => None,
    }
}

/// Digests of registry contents whose discarded entries were already
/// logged, so repeated reads of the same malformed file log once per
/// distinct content instead of spamming on every list/register/remove.
fn logged_quarantine_digests() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static LOGGED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    LOGGED.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

/// Quarantines `bytes` and logs the discarded entries (id + reason)
/// exactly once per distinct registry content.
fn quarantine_and_log_discards(registry: &Path, bytes: &[u8], discarded: &[String]) {
    let backup = quarantine_registry_bytes(registry, bytes);
    let digest = format!("{:x}", Sha256::digest(bytes));
    let already_logged = logged_quarantine_digests()
        .lock()
        .is_ok_and(|mut seen| !seen.insert(digest.clone()));
    if already_logged {
        return;
    }
    eprintln!(
        "discarding invalid project registry entries in {} ({}): {}; original quarantined to {}",
        registry.display(),
        &digest[..12.min(digest.len())],
        discarded.join("; "),
        backup
            .as_deref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "<existing quarantine backup>".to_owned()),
    );
}

fn discarded_entry_id(item: &serde_json::Value) -> String {
    item.get("id")
        .and_then(serde_json::Value::as_str)
        .map_or_else(|| "<unknown id>".to_owned(), str::to_owned)
}

/// Tolerant per-entry parse: a semantically invalid entry (wrong types,
/// empty `id`/`root_path`, duplicate `id`) is discarded — after a
/// quarantine backup of the original file — instead of locking every
/// registry operation, including removal of the valid entries. Duplicate
/// ids resolve explicitly: the first occurrence wins. A file that is not
/// a JSON array at all is likewise quarantined and read as empty, so
/// list/register/remove recover instead of failing forever.
fn entries(registry: &Path) -> Result<Vec<ProjectEntry>, CoreError> {
    let bytes = match fs::read(registry) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let parsed: Result<serde_json::Value, _> = serde_json::from_slice(&bytes);
    let Some(array) = parsed.ok().filter(|v| v.is_array()) else {
        quarantine_and_log_discards(
            registry,
            &bytes,
            &["registry is not a JSON array of project entries".to_owned()],
        );
        return Ok(vec![]);
    };
    let mut valid: Vec<ProjectEntry> = Vec::new();
    let mut discarded: Vec<String> = Vec::new();
    for item in array.as_array().into_iter().flatten() {
        match serde_json::from_value::<ProjectEntry>(item.clone()) {
            Ok(entry) if !entry.id.trim().is_empty() && !entry.root_path.trim().is_empty() => {
                if valid.iter().any(|existing| existing.id == entry.id) {
                    // Duplicate id: first occurrence wins (see above).
                    discarded.push(format!("duplicate id {}", entry.id));
                } else {
                    valid.push(entry);
                }
            }
            Ok(entry) => discarded.push(format!(
                "invalid entry id {} (empty id/root_path)",
                entry.id
            )),
            Err(err) => discarded.push(format!(
                "invalid entry id {} ({err})",
                discarded_entry_id(item)
            )),
        }
    }
    if !discarded.is_empty() {
        quarantine_and_log_discards(registry, &bytes, &discarded);
    }
    Ok(valid)
}
fn summary(entry: ProjectEntry, legacy_unavailable: bool) -> ProjectSummary {
    // A root swapped for a symlink (or moved) no longer canonicalizes to the
    // stored path: report Unavailable instead of pretending it is usable.
    let available = !legacy_unavailable
        && fs::canonicalize(&entry.root_path)
            .is_ok_and(|c| c.is_dir() && c.to_str() == Some(entry.root_path.as_str()));
    ProjectSummary {
        id: entry.id,
        name: entry.name,
        root_path: entry.root_path,
        added_at: entry.added_at,
        available,
    }
}
/// Legacy registries written before `register_project` rejected these cases
/// can contain the home directory itself, an ancestor of home, or roots
/// overlapping another registered project. Such entries must read as
/// unavailable (single enforcement point in `list_projects`, which also
/// feeds `authorized_in`): global and project scopes would otherwise
/// collapse onto the same files and removal could not revoke access.
///
/// `home` is the caller's own home source (the same parameter
/// `authorized_in` receives, resolved at the edge via `BaseDirs`), never
/// a raw `$HOME` read here, so authorization and listing agree even when
/// the process environment differs from the resolved home.
///
/// Overlapping pairs: the most specific (innermost) registered root
/// wins and stays available; only the outer entry is unavailable, so a
/// legitimate outer+inner legacy pair keeps the inner project usable
/// and removing the outer entry still works.
fn legacy_unavailable(entry: &ProjectEntry, all: &[ProjectEntry], home: &Path) -> bool {
    let root = Path::new(&entry.root_path);
    let canonical = fs::canonicalize(root).ok();
    if let Ok(home) = home.canonicalize() {
        let candidate = canonical.clone().unwrap_or_else(|| root.to_path_buf());
        if candidate == home || home.starts_with(&candidate) {
            return true;
        }
    }
    if root.parent().is_none() {
        return true;
    }
    let this_owned = canonical.clone().unwrap_or_else(|| root.to_path_buf());
    let this_path: &Path = &this_owned;
    all.iter().any(|other| {
        if other.id == entry.id {
            return false;
        }
        let other_root = Path::new(&other.root_path);
        let other_canonical = fs::canonicalize(other_root).ok();
        let other_path: &Path = other_canonical.as_deref().unwrap_or(other_root);
        if this_path == other_path {
            // Duplicate roots under different ids: ambiguous which
            // registration authorizes the same files.
            return true;
        }
        // Inner (more specific) wins: this entry loses only when another
        // registered root is strictly inside it.
        other_path.starts_with(this_path)
    })
}
pub fn list_projects(registry: &Path, home: &Path) -> Result<Vec<ProjectSummary>, CoreError> {
    let all = entries(registry)?;
    Ok(all
        .iter()
        .cloned()
        .map(|entry| {
            let unavailable = legacy_unavailable(&entry, &all, home);
            summary(entry, unavailable)
        })
        .collect())
}
fn store(registry: &Path, projects: &[ProjectEntry]) -> Result<(), CoreError> {
    let parent = registry.parent().ok_or_else(|| CoreError::InvalidPath {
        path: registry.display().to_string(),
    })?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&serde_json::to_vec_pretty(projects)?)?;
    temp.as_file().sync_all()?;
    temp.persist(registry)
        .map_err(|e| CoreError::from(e.error))?;
    Ok(())
}
/// Normalizes user-entered roots: trims whitespace, expands a leading `~/`
/// against `$HOME`, and rejects relative paths instead of silently resolving
/// them against the process working directory.
fn normalize_root(root: &Path) -> Result<std::path::PathBuf, CoreError> {
    let raw = root.to_string_lossy();
    let trimmed = raw.trim();
    let expanded = if trimmed == "~" {
        std::env::var("HOME")
            .map(std::path::PathBuf::from)
            .map_err(|_| CoreError::InvalidPath {
                path: trimmed.to_owned(),
            })?
    } else if let Some(rest) = trimmed.strip_prefix("~/") {
        let home = std::env::var("HOME").map_err(|_| CoreError::InvalidPath {
            path: trimmed.to_owned(),
        })?;
        std::path::PathBuf::from(home).join(rest)
    } else {
        std::path::PathBuf::from(trimmed)
    };
    if !expanded.is_absolute() {
        return Err(CoreError::InvalidPath {
            path: trimmed.to_owned(),
        });
    }
    Ok(expanded)
}
pub fn register_project(registry: &Path, root: &Path) -> Result<ProjectSummary, CoreError> {
    let normalized = normalize_root(root)?;
    let canonical = fs::canonicalize(&normalized).map_err(|_| CoreError::InvalidPath {
        path: root.display().to_string(),
    })?;
    if !canonical.is_dir() {
        return Err(CoreError::InvalidPath {
            path: root.display().to_string(),
        });
    }
    // The home directory (and the filesystem root) must never be registered
    // as a project: global and project scopes would collapse onto the same
    // files, and removing the "project" could not revoke access.
    let is_home = std::env::var("HOME")
        .ok()
        .and_then(|home| fs::canonicalize(home).ok().map(|h| h == canonical));
    if is_home == Some(true) || canonical.parent().is_none() {
        return Err(CoreError::InvalidPath {
            path: root.display().to_string(),
        });
    }
    let root_path = canonical
        .to_str()
        .ok_or_else(|| CoreError::InvalidPath {
            path: root.display().to_string(),
        })?
        .to_owned();
    let _guard = acquire_registry_lock(registry)?;
    let mut projects = entries(registry)?;
    if let Some(existing) = projects.iter().find(|p| p.root_path == root_path) {
        return Err(CoreError::DuplicateProject {
            id: existing.id.clone(),
            root_path,
        });
    }
    // Reject roots overlapping an already-registered project (ancestor or
    // descendant): overlapping scopes collapse global/project authorization
    // and removal of one root would not revoke access covered by the other.
    if let Some(existing) = projects.iter().find(|p| {
        let other = Path::new(&p.root_path);
        canonical.starts_with(other) || other.starts_with(&canonical)
    }) {
        return Err(CoreError::InvalidPath {
            path: format!("{} (overlaps {})", root_path, existing.root_path),
        });
    }
    let id = format!("{:x}", Sha256::digest(root_path.as_bytes()));
    let name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&root_path)
        .to_owned();
    let entry = ProjectEntry {
        id,
        name,
        root_path,
        added_at: chrono::Utc::now().to_rfc3339(),
    };
    projects.push(entry.clone());
    store(registry, &projects)?;
    Ok(summary(entry, false))
}
pub fn remove_project(registry: &Path, id: &str) -> Result<(), CoreError> {
    let _guard = acquire_registry_lock(registry)?;
    let mut projects = entries(registry)?;
    let before = projects.len();
    projects.retain(|project| project.id != id);
    if projects.len() == before {
        return Err(CoreError::NotFound {
            target: id.to_owned(),
        });
    }
    store(registry, &projects)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn ms(n: u64) -> std::time::Duration {
        std::time::Duration::from_millis(n)
    }

    #[test]
    fn live_holder_heartbeat_keeps_lock_past_stale_threshold() {
        let dir = tempfile::tempdir().unwrap();
        let registry = dir.path().join("projects.json");
        let holder = acquire_registry_lock_with(&registry, ms(250), ms(40), ms(2_000)).unwrap();
        // Hold well past the stale threshold: the heartbeat must keep
        // the lockfile fresh so a contender times out instead of
        // breaking the live holder's lock.
        std::thread::sleep(ms(800));
        let contender_registry = registry.clone();
        let contender = std::thread::spawn(move || {
            acquire_registry_lock_with(&contender_registry, ms(250), ms(40), ms(150)).is_err()
        });
        assert!(contender.join().unwrap(), "live lock must not be broken");
        drop(holder);
        assert!(
            acquire_registry_lock_with(&registry, ms(250), ms(40), ms(500)).is_ok(),
            "released lock must be acquirable again"
        );
    }

    #[test]
    fn two_waiters_do_not_break_a_stale_lock_together() {
        let dir = tempfile::tempdir().unwrap();
        let registry = dir.path().join("projects.json");
        fs::create_dir_all(dir.path()).unwrap();
        let lock_path = dir.path().join("projects.json.lock");
        fs::write(&lock_path, "crashed-holder").unwrap();
        // Age the abandoned lock past any stale threshold used below.
        fs::OpenOptions::new()
            .write(true)
            .open(&lock_path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - ms(60_000))
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<bool>();
        for _ in 0..2 {
            let sender = tx.clone();
            let waiter_registry = registry.clone();
            std::thread::spawn(move || {
                let acquired =
                    acquire_registry_lock_with(&waiter_registry, ms(200), ms(40), ms(400));
                let ok = acquired.is_ok();
                let _ = sender.send(ok);
                // Hold a won lock long enough that the loser exhausts
                // its wait budget against the heartbeat-fresh lock.
                if ok {
                    std::thread::sleep(ms(900));
                }
            });
        }
        drop(tx);
        let mut results = vec![
            rx.recv_timeout(ms(5_000)).unwrap(),
            rx.recv_timeout(ms(5_000)).unwrap(),
        ];
        results.sort();
        // Exactly one waiter wins the rename-claim on the stale file;
        // the other times out instead of also acquiring.
        assert_eq!(results, vec![false, true]);
    }

    #[test]
    fn release_restores_successor_lock_without_overwriting_occupied_path() {
        let dir = tempfile::tempdir().unwrap();
        let lock_path = dir.path().join("projects.json.lock");
        let claimed = dir.path().join("projects.json.lock.release-claimed");
        fs::write(&claimed, "successor-token").unwrap();
        // Preferred path: hard-link restore succeeds only while the path
        // is absent, then the claim alias is dropped.
        release_claimed_lock(&claimed, &lock_path, false, |from, to| {
            fs::hard_link(from, to)
        });
        assert_eq!(
            fs::read_to_string(&lock_path).unwrap(),
            "successor-token",
            "successor lock must be hard-linked back, never deleted"
        );
        assert!(!claimed.exists(), "claim alias is dropped after restore");
        fs::remove_file(&lock_path).unwrap();

        // Filesystem without hard-link support (`libc` is not a dependency
        // of this crate, so no rename-noreplace): with the path absent the
        // claimed successor lock is renamed back instead of deleted. The
        // residual check-then-rename window is declared on
        // `release_claimed_lock`; only the absent-path behaviour is
        // asserted here.
        fs::write(&claimed, "successor-token").unwrap();
        release_claimed_lock(&claimed, &lock_path, false, |_, _| {
            Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
        });
        assert_eq!(
            fs::read_to_string(&lock_path).unwrap(),
            "successor-token",
            "successor lock must be renamed back, never deleted"
        );
        assert!(!claimed.exists(), "claim alias is consumed by the rename");

        // When a newer lock already occupies the path, the claimed file
        // is a superseded duplicate and may be removed.
        let claimed2 = dir.path().join("projects.json.lock.release-claimed2");
        fs::write(&claimed2, "old-successor").unwrap();
        release_claimed_lock(&claimed2, &lock_path, false, |_, _| {
            Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
        });
        assert_eq!(fs::read_to_string(&lock_path).unwrap(), "successor-token");
        assert!(!claimed2.exists());

        // Successor in the window: the path is created by a third party
        // while the (unsupported) hard-link restore is attempted. The
        // claimed file must NOT overwrite it.
        fs::remove_file(&lock_path).unwrap();
        let claimed3 = dir.path().join("projects.json.lock.release-claimed3");
        fs::write(&claimed3, "old-successor").unwrap();
        release_claimed_lock(&claimed3, &lock_path, false, |_, to| {
            let _ = fs::write(to, "third-party-token");
            Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
        });
        assert_eq!(
            fs::read_to_string(&lock_path).unwrap(),
            "third-party-token",
            "third party's lock created in the window must not be overwritten"
        );
        assert!(!claimed3.exists());

        // `EEXIST` from the hard-link restore is the same race observed
        // directly: the occupied path is left untouched.
        let claimed4 = dir.path().join("projects.json.lock.release-claimed4");
        fs::write(&claimed4, "older-successor").unwrap();
        release_claimed_lock(&claimed4, &lock_path, false, |_, _| {
            Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
        });
        assert_eq!(fs::read_to_string(&lock_path).unwrap(), "third-party-token");
        assert!(!claimed4.exists());
    }

    #[test]
    fn sweep_removes_only_stale_claim_orphans() {
        let dir = tempfile::tempdir().unwrap();
        let lock_path = dir.path().join("projects.json.lock");
        let stale_claim = dir.path().join("projects.json.lock.stale-orphan");
        let stale_release = dir.path().join("projects.json.lock.release-orphan");
        let fresh_claim = dir.path().join("projects.json.lock.release-fresh");
        let unrelated = dir.path().join("projects.json.lock");
        for path in [&stale_claim, &stale_release, &fresh_claim, &unrelated] {
            fs::write(path, "x").unwrap();
        }
        for path in [&stale_claim, &stale_release] {
            fs::OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(std::time::SystemTime::now() - ms(60_000))
                .unwrap();
        }
        sweep_stale_lock_claims(&lock_path, ms(250));
        assert!(!stale_claim.exists(), "old stale-claim orphan swept");
        assert!(!stale_release.exists(), "old release-claim orphan swept");
        assert!(fresh_claim.exists(), "fresh claim must be kept");
        assert!(unrelated.exists(), "the lock itself is never swept");
    }

    #[test]
    fn heartbeat_never_touches_successor_lock_swapped_in_at_path() {
        let dir = tempfile::tempdir().unwrap();
        let registry = dir.path().join("projects.json");
        let lock_path = dir.path().join("projects.json.lock");
        let holder = acquire_registry_lock_with(&registry, ms(250), ms(40), ms(2_000)).unwrap();
        // A waiter breaks our lock as stale (rename-claim) and a
        // successor lock appears at the path with its own token.
        let claimed = dir.path().join("projects.json.lock.stale-claimed");
        fs::rename(&lock_path, &claimed).unwrap();
        fs::write(&lock_path, "successor-token").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&lock_path)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - ms(60_000))
            .unwrap();
        let successor_mtime = fs::metadata(&lock_path).unwrap().modified().unwrap();
        // Several heartbeats fire against our (claimed) fd; the
        // successor's file at the path must keep its aged mtime.
        std::thread::sleep(ms(300));
        assert_eq!(
            fs::metadata(&lock_path).unwrap().modified().unwrap(),
            successor_mtime,
            "heartbeat must not refresh a successor's lock"
        );
        drop(holder);
        // Drop claims the successor file by rename, finds it is not
        // ours, and restores it intact at the path.
        assert_eq!(fs::read_to_string(&lock_path).unwrap(), "successor-token");
    }
}
