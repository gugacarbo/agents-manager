//! Private registry file and keyring entries of the OpenRouter accounts.

use super::*;

pub(super) trait SecretIo: Send + Sync {
    fn store(&self, account_id: &str, secret: &str) -> Result<(), String>;
    fn lookup(&self, account_id: &str) -> Result<String, String>;
    fn lookup_optional(&self, account_id: &str) -> Result<Option<String>, String>;
    fn remove(&self, account_id: &str) -> Result<(), String>;
}

pub(super) struct SecretServiceStore;

impl SecretIo for SecretServiceStore {
    fn store(&self, account_id: &str, secret: &str) -> Result<(), String> {
        crate::secret_store::store(SECRET_APPLICATION, account_id, "OpenRouter API key", secret)
    }

    fn lookup(&self, account_id: &str) -> Result<String, String> {
        crate::secret_store::lookup(SECRET_APPLICATION, account_id)
    }

    fn lookup_optional(&self, account_id: &str) -> Result<Option<String>, String> {
        crate::secret_store::lookup_optional(SECRET_APPLICATION, account_id)
    }

    fn remove(&self, account_id: &str) -> Result<(), String> {
        crate::secret_store::remove(SECRET_APPLICATION, account_id)
    }
}

pub(crate) fn private_store() -> Result<PathBuf, String> {
    crate::commands::data_dir()
        .map(|path| path.join("openrouter-accounts"))
        .map_err(|_| "Could not locate the OpenRouter account store.".to_owned())
}

pub(super) fn set_private_permissions(path: &Path, directory: bool) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            path,
            fs::Permissions::from_mode(if directory { 0o700 } else { 0o600 }),
        )
        .map_err(|_| "Could not secure the OpenRouter account store.".to_owned())?;
    }
    #[cfg(not(unix))]
    let _ = (path, directory);
    Ok(())
}

pub(super) fn read_registry_at(store: &Path) -> Result<Registry, String> {
    fs::create_dir_all(store)
        .map_err(|_| "Could not open the OpenRouter account store.".to_owned())?;
    set_private_permissions(store, true)?;
    crate::account_store::read_registry_file(
        &store.join(REGISTRY_FILE),
        "Could not open the OpenRouter account store.",
    )
}

pub(super) fn write_registry_at(store: &Path, registry: &Registry) -> Result<(), String> {
    fs::create_dir_all(store).map_err(|_| "Could not save OpenRouter accounts.".to_owned())?;
    set_private_permissions(store, true)?;
    let path = store.join(REGISTRY_FILE);
    let temporary = store.join(format!("accounts-{}.tmp", Uuid::new_v4()));
    let bytes = serde_json::to_vec(registry)
        .map_err(|_| "Could not save OpenRouter accounts.".to_owned())?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|_| "Could not save OpenRouter accounts.".to_owned())?;
    if file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(&temporary);
        return Err("Could not save OpenRouter accounts.".to_owned());
    }
    set_private_permissions(&temporary, false)?;
    fs::rename(&temporary, &path).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "Could not save OpenRouter accounts.".to_owned()
    })?;
    Ok(())
}
