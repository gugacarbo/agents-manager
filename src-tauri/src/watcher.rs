use agents_manager_core::error::CoreError;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub type ChangeEmitter = Arc<dyn Fn(PathBuf) + Send + Sync>;

#[derive(Default)]
pub struct WatchState {
    pub watcher: Mutex<Option<RecommendedWatcher>>,
    pub emitter: Mutex<Option<ChangeEmitter>>,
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
