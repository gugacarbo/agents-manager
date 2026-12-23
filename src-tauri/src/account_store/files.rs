//! The private `accounts.json` of one provider: how it is read and replaced.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use serde::{Serialize, de::DeserializeOwned};

use super::read_registry_file;

pub(crate) const REGISTRY_FILE: &str = "accounts.json";

/// What a provider saves, with the messages shown when its file cannot be
/// used and the checks it needs beyond the common ones.
pub(crate) trait RegistryFile: Serialize + DeserializeOwned + Default {
    const UNREADABLE: &'static str;
    const UNSAVED: &'static str;

    /// Runs before the file is read.
    fn prepare_read(dir: &Path) -> Result<(), String> {
        create_private_dir(dir).map_err(|_| Self::UNREADABLE.to_owned())
    }

    /// Creates the directory the file is written to.
    fn prepare_write(dir: &Path) -> std::io::Result<()> {
        create_private_dir(dir)
    }

    /// Completes and validates a registry just read.
    fn loaded(&mut self) -> Result<(), String> {
        Ok(())
    }
}

fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Reads without locking; concurrent writers go through `AccountStore`.
pub(crate) fn load<T: RegistryFile>(dir: &Path) -> Result<T, String> {
    T::prepare_read(dir)?;
    let mut registry: T = read_registry_file(&dir.join(REGISTRY_FILE), T::UNREADABLE)?;
    registry.loaded()?;
    Ok(registry)
}

/// Atomically replaces the file with an owner-only one.
pub(crate) fn save<T: RegistryFile>(dir: &Path, registry: &T) -> Result<(), String> {
    let unsaved = || T::UNSAVED.to_owned();
    let bytes = serde_json::to_vec(registry).map_err(|_| unsaved())?;
    T::prepare_write(dir).map_err(|_| unsaved())?;
    write_private(dir, &bytes).map_err(|_| unsaved())
}

fn write_private(dir: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temporary = dir.join(format!("accounts-{}.tmp", uuid::Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = options.open(&temporary).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, dir.join(REGISTRY_FILE))
    });
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
#[cfg(unix)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Sample {
        accounts: Vec<String>,
    }

    impl RegistryFile for Sample {
        const UNREADABLE: &'static str = "unreadable";
        const UNSAVED: &'static str = "unsaved";
    }

    #[test]
    fn saved_registry_is_private_and_leaves_no_temporary_file() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("store");
        save(
            &dir,
            &Sample {
                accounts: vec!["a".into()],
            },
        )
        .unwrap();

        assert_eq!(load::<Sample>(&dir).unwrap().accounts, ["a"]);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join(REGISTRY_FILE)), 0o600);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
}
