//! Storage and credential access used by the Meta account flows, injectable in tests.

use std::path::PathBuf;

use super::*;
use crate::account_store::AccountStore;
use crate::secret_store::{Keyring, SecretIo};

pub(super) struct MetaEnv<'a> {
    pub dir: PathBuf,
    pub api: &'a dyn MetaApi,
    pub secrets: &'a dyn SecretIo,
}

impl<'a> MetaEnv<'a> {
    pub(super) fn production(api: &'a dyn MetaApi) -> Result<Self, String> {
        Ok(Self {
            dir: private_store()?,
            api,
            secrets: &Keyring(SECRET_APPLICATION),
        })
    }

    fn store(&self) -> AccountStore<'static, Registry> {
        AccountStore::new(self.dir.clone(), &REGISTRY_LOCKS)
    }

    pub(super) fn read(&self) -> Result<Registry, String> {
        self.store().read()
    }

    pub(super) fn update<R>(
        &self,
        change: impl FnOnce(&mut Registry) -> Result<R, String>,
    ) -> Result<R, String> {
        self.store().update(change)
    }

    /// Reads once no registry change is in progress and keeps changes out
    /// while `act` runs.
    pub(super) fn with_current<R>(
        &self,
        act: impl FnOnce(&Registry) -> Result<R, String>,
    ) -> Result<R, String> {
        self.store().with_current(act)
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
                self.secrets.lookup(&account.id)
            }
        }
    }
}
