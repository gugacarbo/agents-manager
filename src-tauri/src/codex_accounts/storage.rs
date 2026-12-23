//! Private directories and registry file of the Codex accounts.

use super::*;
use crate::account_store::RegistryFile;

pub(crate) fn store_root() -> Result<PathBuf, String> {
    directories::ProjectDirs::from("", "", "agents-manager")
        .map(|dirs| dirs.data_dir().join(PRIVATE_STORE_NAME))
        .ok_or_else(|| "Application data directory is unavailable.".to_owned())
}

pub(super) fn safe_account_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

#[cfg(target_os = "macos")]
pub(super) fn is_macos_system_root_symlink(path: &Path) -> bool {
    matches!(path.to_str(), Some("/var" | "/tmp" | "/etc"))
}

pub(super) fn create_private_dir(path: &Path) -> std::io::Result<()> {
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                #[cfg(target_os = "macos")]
                if is_macos_system_root_symlink(&current) {
                    continue;
                }
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "private profile path contains a symbolic link",
                ));
            }
            Ok(metadata) if !metadata.is_dir() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotADirectory,
                    "private profile path is not a directory",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)?;
            }
            Err(error) => return Err(error),
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

impl RegistryFile for Registry {
    const UNREADABLE: &'static str = "Codex account data could not be read.";
    const UNSAVED: &'static str = "Codex account data could not be saved.";

    /// Refuses a redirected store instead of creating one.
    fn prepare_read(root: &Path) -> Result<(), String> {
        let is_link = |path: &Path| {
            fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
        };
        if is_link(root) || is_link(&root.join("accounts.json")) {
            return Err(Self::UNREADABLE.to_owned());
        }
        Ok(())
    }

    fn prepare_write(root: &Path) -> std::io::Result<()> {
        create_private_dir(root)
    }

    fn loaded(&mut self) -> Result<(), String> {
        for account in &mut self.accounts {
            if account.profile_id.is_empty() {
                account.profile_id.clone_from(&account.id);
            }
            if !safe_account_id(&account.id) || !safe_account_id(&account.profile_id) {
                return Err(Self::UNREADABLE.to_owned());
            }
        }
        Ok(())
    }
}

/// Unlocked access for tests that arrange or inspect the file.
#[cfg(test)]
pub(super) fn load_registry(root: &Path) -> Result<Registry, String> {
    crate::account_store::load(root)
}

#[cfg(test)]
pub(super) fn save_registry(root: &Path, registry: &Registry) -> Result<(), String> {
    crate::account_store::save(root, registry)
}
