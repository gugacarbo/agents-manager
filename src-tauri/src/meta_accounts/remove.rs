//! Removal of a Meta account and its stored credentials.

use super::*;

/// Deletes the stored credentials before the registry entry. If the keyring
/// refuses, the account stays listed and the removal can be retried; the
/// reverse order would leave secrets behind with no account to retry from.
/// Both happen under the registry lock, so a refresh in flight cannot store
/// renewed tokens in between. Only the keys the account can own are touched:
/// an environment account is removable without any keyring.
pub(super) fn remove_with(env: &MetaEnv<'_>, account_id: &str) -> Result<(), String> {
    // Any unlock prompt is answered here, before the lock the account list needs.
    if get_account(&env.read()?, account_id)?.credential_source != MetaCredentialSource::Environment
    {
        crate::secret_store::for_user(|| env.secrets.lookup_optional(account_id))?;
    }
    env.update(|registry| {
        let position = registry
            .accounts
            .iter()
            .position(|account| account.id == account_id)
            .ok_or_else(|| "Meta account was not found.".to_owned())?;
        let source = &registry.accounts[position].credential_source;
        if *source != MetaCredentialSource::Environment {
            env.secrets.remove(account_id)?;
        }
        if *source == MetaCredentialSource::OAuth {
            env.secrets.remove(&refresh_secret_key(account_id))?;
        }
        registry.accounts.remove(position);
        Ok(())
    })
}
