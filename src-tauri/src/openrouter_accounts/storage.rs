//! Private registry file and keyring entries of the OpenRouter accounts.

use super::*;
use crate::account_store::RegistryFile;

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

impl RegistryFile for Registry {
    const UNREADABLE: &'static str = "Could not open the OpenRouter account store.";
    const UNSAVED: &'static str = "Could not save OpenRouter accounts.";
}

pub(super) fn store_at(dir: &Path) -> AccountStore<'static, Registry> {
    AccountStore::new(dir.to_path_buf(), &REGISTRY_LOCKS)
}
