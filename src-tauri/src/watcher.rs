use agents_manager_core::error::CoreError;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::HashMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub type ChangeEmitter = Arc<dyn Fn(PathBuf) + Send + Sync>;

/// Multi-path watcher state: one watcher per watched file, keyed by
/// path. Opening a second file keeps the first watch alive (events for
/// either path still fire); re-watching the same path replaces its
/// watcher (the old one is dropped, unwatched); `unwatch` removes a
/// path's watcher when its editor closes so no stale watchers leak.
#[derive(Default)]
pub struct WatchState {
    pub watchers: Mutex<HashMap<PathBuf, RecommendedWatcher>>,
    pub emitter: Mutex<Option<ChangeEmitter>>,
}

impl WatchState {
    /// Starts watching `path`, replacing any previous watcher for the
    /// same path (the dropped watcher unwatches the old registration).
    pub fn watch(
        &self,
        path: &Path,
        on_change: impl Fn(PathBuf) + Send + 'static,
    ) -> Result<(), CoreError> {
        let watcher = watch_path(path, on_change)?;
        self.watchers
            .lock()
            .map_err(|err| CoreError::IoError {
                message: err.to_string(),
            })?
            .insert(path.to_path_buf(), watcher);
        Ok(())
    }

    /// Stops watching `path` (dropping its watcher unwatches it).
    /// Returns whether a watcher was actually removed.
    pub fn unwatch(&self, path: &Path) -> Result<bool, CoreError> {
        Ok(self
            .watchers
            .lock()
            .map_err(|err| CoreError::IoError {
                message: err.to_string(),
            })?
            .remove(path)
            .is_some())
    }

    /// Paths currently watched, for diagnostics/tests.
    pub fn watched_paths(&self) -> Result<Vec<PathBuf>, CoreError> {
        Ok(self
            .watchers
            .lock()
            .map_err(|err| CoreError::IoError {
                message: err.to_string(),
            })?
            .keys()
            .cloned()
            .collect())
    }
}

pub fn watch_path(
    path: &Path,
    on_change: impl Fn(PathBuf) + Send + 'static,
) -> Result<RecommendedWatcher, CoreError> {
    let target = path.to_path_buf();
    let parent = path.parent().ok_or_else(|| CoreError::PathNotAllowed {
        path: path.display().to_string(),
    })?;
    // FSEvents reports canonical paths (for example /private/var instead of /var).
    // Resolve only the parent: the file may be missing or replaced atomically.
    let parent = fs::canonicalize(parent).map_err(|err| CoreError::IoError {
        message: err.to_string(),
    })?;
    let watched_directory = parent.clone();
    let last_hash = Arc::new(Mutex::new(observed_hash(&target)));
    let last_observed_hash = Arc::clone(&last_hash);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event
            // Reading to hash the file can itself emit access events on Linux.
            && !matches!(event.kind, notify::EventKind::Access(_))
            && event.paths.iter().any(|event_path| {
                event_path == &watched_directory
                    || event_path.parent() == Some(watched_directory.as_path())
            })
        {
            let Some(current_hash) = observed_hash(&target) else {
                return;
            };
            let Ok(mut last_hash) = last_observed_hash.lock() else {
                return;
            };
            if last_hash.as_ref() != Some(&current_hash) {
                *last_hash = Some(current_hash);
                on_change(target.clone());
            }
        }
    })
    .map_err(|err| CoreError::IoError {
        message: err.to_string(),
    })?;
    watcher
        .watch(&parent, RecursiveMode::NonRecursive)
        .map_err(|err| CoreError::IoError {
            message: err.to_string(),
        })?;
    Ok(watcher)
}

fn observed_hash(path: &Path) -> Option<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(_) => agents_manager_core::config::disk_sha256(path)
            .ok()
            .map(Some),
        Err(error) if error.kind() == ErrorKind::NotFound => Some(None),
        Err(_) => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// Writes fresh content to `path` until an event for it arrives or
    /// the budget runs out (notify delivery is asynchronous).
    fn write_until_event(path: &Path, rx: &mpsc::Receiver<PathBuf>, tag: &str) -> Option<PathBuf> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut attempt = 0u32;
        while std::time::Instant::now() < deadline {
            attempt += 1;
            fs::write(path, format!("{tag}-{attempt}")).unwrap();
            match rx.recv_timeout(std::time::Duration::from_millis(300)) {
                Ok(changed) if changed == path => return Some(changed),
                Ok(_) => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            }
        }
        None
    }

    #[test]
    fn opening_second_file_keeps_first_watch_and_unwatch_stops_it() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.json");
        let b = dir.path().join("b.json");
        fs::write(&a, "a-0").unwrap();
        fs::write(&b, "b-0").unwrap();
        // WatchState keys watchers by the path as given; events carry
        // that same path, so normalize the expected values to it.
        let (tx, rx) = mpsc::channel::<PathBuf>();
        let state = WatchState::default();
        let tx_a = tx.clone();
        state
            .watch(&a, move |changed| {
                let _ = tx_a.send(changed);
            })
            .unwrap();
        let tx_b = tx.clone();
        state
            .watch(&b, move |changed| {
                let _ = tx_b.send(changed);
            })
            .unwrap();
        drop(tx);

        let mut watched = state.watched_paths().unwrap();
        watched.sort();
        assert_eq!(watched, vec![a.clone(), b.clone()]);

        // Opening B must not unregister A: events for both still fire.
        assert_eq!(
            write_until_event(&a, &rx, "a").as_deref(),
            Some(a.as_path())
        );
        assert_eq!(
            write_until_event(&b, &rx, "b").as_deref(),
            Some(b.as_path())
        );

        // Re-watching the same path replaces its watcher (no duplicate
        // registration/leak of the previous watcher for that path).
        let (tx_rewatch, _rx_rewatch) = mpsc::channel::<PathBuf>();
        state
            .watch(&a, move |changed| {
                let _ = tx_rewatch.send(changed);
            })
            .unwrap();
        assert_eq!(state.watched_paths().unwrap().len(), 2);

        // Unwatching A stops its events; B keeps firing.
        assert!(state.unwatch(&a).unwrap());
        assert!(!state.unwatch(&a).unwrap(), "second unwatch is a no-op");
        assert_eq!(state.watched_paths().unwrap(), vec![b.clone()]);
        assert_eq!(
            write_until_event(&b, &rx, "b3").as_deref(),
            Some(b.as_path())
        );
        // Drain any events already queued from before the unwatch, so
        // only events generated after this point count below.
        let drain_deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        while std::time::Instant::now() < drain_deadline {
            if rx
                .recv_timeout(std::time::Duration::from_millis(100))
                .is_ok()
            {
                continue;
            }
            break;
        }
        // A is unwatched: a bounded wait yields no event for it.
        fs::write(&a, "a-after-unwatch").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(700);
        while std::time::Instant::now() < deadline {
            if let Ok(changed) = rx.recv_timeout(std::time::Duration::from_millis(100)) {
                assert_ne!(changed, a, "unwatched path must not notify");
            }
        }
    }
}
