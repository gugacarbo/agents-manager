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
