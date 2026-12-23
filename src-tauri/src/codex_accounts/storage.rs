//! Private directories and registry file of the Codex accounts.

use super::*;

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

pub(super) fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    create_private_dir(parent)?;
    let temporary = path.with_extension(format!("tmp-{}", make_id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

pub(super) fn load_registry(root: &Path) -> Result<Registry, String> {
    let path = root.join("accounts.json");
    if fs::symlink_metadata(root).is_ok_and(|metadata| metadata.file_type().is_symlink())
        || fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_symlink())
    {
        return Err("Codex account data could not be read.".to_owned());
    }
    let mut registry: Registry =
        crate::account_store::read_registry_file(&path, "Codex account data could not be read.")?;
    for account in &mut registry.accounts {
        if account.profile_id.is_empty() {
            account.profile_id.clone_from(&account.id);
        }
        if !safe_account_id(&account.id) || !safe_account_id(&account.profile_id) {
            return Err("Codex account data could not be read.".to_owned());
        }
    }
    Ok(registry)
}

pub(super) fn save_registry(root: &Path, registry: &Registry) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(registry)
        .map_err(|_| "Codex account data could not be saved.".to_owned())?;
    write_private(&root.join("accounts.json"), &bytes)
        .map_err(|_| "Codex account data could not be saved.".to_owned())
}
