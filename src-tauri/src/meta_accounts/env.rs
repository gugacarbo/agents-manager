//! Storage and credential access used by the Meta account flows, injectable in tests.

use std::path::PathBuf;

use super::*;
use crate::account_store::AccountStore;

pub(super) trait MetaSecrets: Send + Sync {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String>;
    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String>;
    fn remove(&self, key: &str) -> Result<(), String>;
}

struct KeyringSecrets;

impl MetaSecrets for KeyringSecrets {
    fn lookup_optional(&self, key: &str) -> Result<Option<String>, String> {
        crate::secret_store::lookup_optional(SECRET_APPLICATION, key)
    }

    fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), String> {
        crate::secret_store::store(SECRET_APPLICATION, key, label, secret)
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        crate::secret_store::remove(SECRET_APPLICATION, key)
    }
}

pub(super) struct MetaEnv<'a> {
    pub dir: PathBuf,
    pub api: &'a dyn MetaApi,
    pub secrets: &'a dyn MetaSecrets,
}

impl<'a> MetaEnv<'a> {
    pub(super) fn production(api: &'a dyn MetaApi) -> Result<Self, String> {
        Ok(Self {
            dir: private_store()?,
            api,
            secrets: &KeyringSecrets,
        })
    }

    fn with_store<R>(&self, run: impl FnOnce(AccountStore<'_, Registry>) -> R) -> R {
        run(AccountStore {
            lock: &REGISTRY_LOCK,
            load: &|| read_registry_at(&self.dir),
            save: &|registry| write_registry_at(&self.dir, registry),
        })
    }

    pub(super) fn read(&self) -> Result<Registry, String> {
        self.with_store(|store| store.read())
    }

    pub(super) fn update<R>(
        &self,
        change: impl FnOnce(&mut Registry) -> Result<R, String>,
    ) -> Result<R, String> {
        self.with_store(|store| store.update(change))
    }

    pub(super) fn list(&self) -> Result<Vec<MetaAccount>, String> {
        let registry = self.read()?;
        let cache = session_cache()
            .lock()
            .map_err(|_| "Meta account data is unavailable.".to_owned())?;
        Ok(registry
            .accounts
            .into_iter()
            .map(|account| view_account(account.clone(), cache.get(&account.id)))
            .collect())
    }

    pub(super) fn find(&self, account_id: &str) -> Result<MetaAccount, String> {
        self.list()?
            .into_iter()
            .find(|item| item.id == account_id)
            .ok_or_else(|| "Meta account was not found.".to_owned())
    }

    /// Persists an account status so list/tray views agree after a refresh.
    pub(super) fn persist_status(&self, account_id: &str, status: MetaAccountStatus) {
        let _ = self.update(|registry| {
            if let Some(stored) = registry
                .accounts
                .iter_mut()
                .find(|item| item.id == account_id)
            {
                stored.status = status;
            }
            Ok(())
        });
    }

    pub(super) fn lookup_secret(&self, key: &str) -> Result<String, String> {
        self.secrets.lookup_optional(key)?.ok_or_else(|| {
            "System keyring does not contain this key. Add the account again.".to_owned()
        })
    }

    pub(super) fn credential_for(&self, account: &StoredAccount) -> Result<String, String> {
        match account.credential_source {
            MetaCredentialSource::Environment => {
                let name = account
                    .environment_name
                    .as_deref()
                    .unwrap_or(DEFAULT_ENVIRONMENT_NAME);
                validate_environment_name(name)?;
                crate::shell_env::var(name).ok_or_else(|| {
                    format!(
                        "Environment variable {name} is unavailable. Set it and refresh this account."
                    )
                })
            }
            MetaCredentialSource::SecretService | MetaCredentialSource::OAuth => {
                self.lookup_secret(&account.id)
            }
        }
    }
}
