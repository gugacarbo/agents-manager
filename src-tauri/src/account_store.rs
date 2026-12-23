//! Locked read-modify-write access to a provider account registry.
//!
//! The guard never leaves these methods, so a caller cannot re-enter the lock
//! or write back a registry copy loaded before slow work.

use std::{
    fs,
    io::ErrorKind,
    marker::PhantomData,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

use serde::de::DeserializeOwned;

mod files;
pub(crate) mod notices;

pub(crate) use files::RegistryFile;
#[cfg(test)]
pub(crate) use files::{load, save};

/// The locks of one registry. `change` serializes read-modify-write
/// transactions, which may wait on the keyring; `file` is only ever held for
/// the file access itself, so reading never waits for a transaction.
pub(crate) struct StoreLocks {
    change: Mutex<()>,
    file: Mutex<()>,
}

impl StoreLocks {
    pub(crate) const fn new() -> Self {
        Self {
            change: Mutex::new(()),
            file: Mutex::new(()),
        }
    }

    #[cfg(test)]
    pub(crate) fn changing(&self) -> bool {
        self.change.try_lock().is_err()
    }
}

/// Locked access to the registry kept in one directory.
pub(crate) struct AccountStore<'a, T> {
    dir: PathBuf,
    locks: &'a StoreLocks,
    registry: PhantomData<T>,
}

fn guard(lock: &Mutex<()>) -> Result<MutexGuard<'_, ()>, String> {
    lock.lock()
        .map_err(|_| "The account store is unavailable.".to_owned())
}

impl<'a, T: RegistryFile> AccountStore<'a, T> {
    pub(crate) fn new(dir: PathBuf, locks: &'a StoreLocks) -> Self {
        Self {
            dir,
            locks,
            registry: PhantomData,
        }
    }

    /// The last saved registry. Writes replace the file atomically.
    pub(crate) fn read(&self) -> Result<T, String> {
        // Loading may set a damaged file aside, which must not race a save.
        let _file = guard(&self.locks.file)?;
        files::load(&self.dir)
    }

    /// Applies `change` to a freshly loaded registry and saves it only when
    /// `change` succeeds. `change` must not update the same store.
    pub(crate) fn update<R>(
        &self,
        change: impl FnOnce(&mut T) -> Result<R, String>,
    ) -> Result<R, String> {
        let _change = guard(&self.locks.change)?;
        let mut registry = self.read()?;
        let result = change(&mut registry)?;
        let _file = guard(&self.locks.file)?;
        files::save(&self.dir, &registry)?;
        Ok(result)
    }

    /// Runs `act` on the current registry while no update can change it, so
    /// state kept beside it cannot outlive a removed account.
    pub(crate) fn with_current<R>(
        &self,
        act: impl FnOnce(&T) -> Result<R, String>,
    ) -> Result<R, String> {
        let _change = guard(&self.locks.change)?;
        act(&self.read()?)
    }
}

/// Reads a provider registry file. A missing file is an empty registry. A file
/// that does not parse is moved aside as `accounts.corrupt-<timestamp>.json`
/// so the next save cannot overwrite it, and an empty registry is returned.
/// [`notices`] reports the move to the accounts page. `unreadable` is the error for I/O failures.
pub(crate) fn read_registry_file<T: DeserializeOwned + Default>(
    path: &Path,
    unreadable: &str,
) -> Result<T, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(_) => return Err(unreadable.to_owned()),
    };
    if let Ok(registry) = serde_json::from_slice(&bytes) {
        return Ok(registry);
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let quarantined = path.with_file_name(format!("accounts.corrupt-{stamp}.json"));
    fs::rename(path, &quarantined).map_err(|_| unreadable.to_owned())?;
    Ok(T::default())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::read_registry_file;

    #[derive(Debug, Default, serde::Deserialize, PartialEq)]
    struct Sample {
        accounts: Vec<String>,
    }

    #[test]
    fn corrupt_registry_is_moved_aside_and_an_empty_one_is_returned() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.json");
        std::fs::write(&path, b"{ not json").unwrap();

        let registry: Sample = read_registry_file(&path, "unreadable").unwrap();

        assert_eq!(registry, Sample::default());
        assert!(!path.exists());
        let moved: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("accounts.corrupt-") && name.ends_with(".json"))
            .collect();
        assert_eq!(
            moved.len(),
            1,
            "expected one quarantined file, got {moved:?}"
        );
    }

    #[test]
    fn missing_and_valid_registries_are_read_without_quarantine() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.json");
        let missing: Sample = read_registry_file(&path, "unreadable").unwrap();
        assert_eq!(missing, Sample::default());
        std::fs::write(&path, br#"{"accounts":["a"]}"#).unwrap();
        let valid: Sample = read_registry_file(&path, "unreadable").unwrap();
        assert_eq!(valid.accounts, vec!["a".to_owned()]);
        assert!(path.exists());
    }
}
