//! Private registry file and keyring entries of the OpenRouter accounts.

use super::*;
use crate::account_store::RegistryFile;

pub(crate) fn private_store() -> Result<PathBuf, String> {
    crate::commands::data_dir()
        .map(|path| path.join("openrouter-accounts"))
        .map_err(|_| "Could not locate the OpenRouter account store.".to_owned())
}

impl RegistryFile for Registry {
    const UNREADABLE: &'static str = "Could not open the OpenRouter account store.";
    const UNSAVED: &'static str = "Could not save OpenRouter accounts.";
}

pub(super) fn store_at(dir: &Path) -> AccountStore<'static, Registry> {
    AccountStore::new(dir.to_path_buf(), &REGISTRY_LOCKS)
}
