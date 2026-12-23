//! Private registry file and keyring entries of the Platon accounts.

use super::*;
use crate::account_store::RegistryFile;

pub(crate) fn private_store() -> Result<PathBuf, String> {
    crate::commands::data_dir()
        .map(|path| path.join("platon-accounts"))
        .map_err(|_| "Could not locate the Platon account store.".to_owned())
}

impl RegistryFile for Registry {
    const UNREADABLE: &'static str = "Could not open the Platon account store.";
    const UNSAVED: &'static str = "Could not save Platon accounts.";
}

pub(super) fn registry_store() -> Result<AccountStore<'static, Registry>, String> {
    Ok(AccountStore::new(private_store()?, &REGISTRY_LOCKS))
}

pub(super) fn lookup_secret_optional(account_id: &str) -> Result<Option<String>, String> {
    crate::secret_store::lookup_optional(SECRET_APPLICATION, account_id)
}

pub(super) fn lookup_secret(account_id: &str) -> Result<String, String> {
    crate::secret_store::lookup(SECRET_APPLICATION, account_id)
}

pub(super) fn store_secret(account_id: &str, secret: &str) -> Result<(), String> {
    crate::secret_store::store(SECRET_APPLICATION, account_id, "Platon API key", secret)
}

pub(super) fn remove_secret(account_id: &str) -> Result<(), String> {
    crate::secret_store::remove(SECRET_APPLICATION, account_id)
}

pub(super) fn discard_secret(account_id: &str) {
    let _ = remove_secret(account_id);
}
