//! Removal of a Meta account and its stored credentials.

use super::*;

/// Deletes the stored credentials before the registry entry. If the keyring
/// refuses, the account stays listed and the removal can be retried; the
/// reverse order would leave secrets behind with no account to retry from.
pub(super) fn remove_with(env: &MetaEnv<'_>, account_id: &str) -> Result<(), String> {
    let account = get_account(&env.read()?, account_id)?;
    if account.credential_source != MetaCredentialSource::Environment {
        env.secrets.remove(account_id)?;
    }
    env.secrets.remove(&refresh_secret_key(account_id))?;
    env.update(|registry| {
        let position = registry
            .accounts
            .iter()
            .position(|account| account.id == account_id)
            .ok_or_else(|| "Meta account was not found.".to_owned())?;
        registry.accounts.remove(position);
        Ok(())
    })
}
