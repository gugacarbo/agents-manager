//! Removal of a Codex account together with its isolated profile.

use super::*;

/// Logs a profile out and deletes it. Only a real directory directly inside
/// the `profiles` directory is touched; links are never followed.
pub(super) fn retire_profile(root: &Path, profile_id: &str, executable: &OsStr) {
    if !safe_account_id(profile_id) {
        return;
    }
    let profiles = root.join("profiles");
    if fs::symlink_metadata(&profiles).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return;
    }
    let profile = profiles.join(profile_id);
    if !fs::symlink_metadata(&profile)
        .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink())
    {
        return;
    }
    let _ = RpcClient::spawn_with(&profile, executable)
        .map_err(ProviderFailure::from)
        .and_then(|mut client| {
            client.initialize()?;
            client.request("account/logout", Value::Null).map(|_| ())
        });
    let _ = fs::remove_dir_all(profile);
}

impl CodexAccountsState {
    /// Removes an account. Refused while a sign-in that reconnects it is
    /// running. Waits for an in-flight quota read of it to finish, and holds
    /// the account claimed meanwhile, so no process uses the profile while it
    /// is deleted.
    pub fn remove_account(&self, account_id: &str) -> Result<(), String> {
        let root = self.root()?;
        {
            let mut inner = self.lock_inner()?;
            while inner.refreshing.contains(account_id) {
                inner = self
                    .refresh_done
                    .wait(inner)
                    .map_err(|_| "Codex account service is unavailable.".to_owned())?;
            }
            let reconnecting = inner
                .attempts
                .values()
                .any(|attempt| attempt.reconnect_id.as_deref() == Some(account_id))
                || inner
                    .completing_reconnects
                    .values()
                    .any(|reconnected| reconnected == account_id);
            if reconnecting {
                return Err(
                    "Finish or cancel the sign-in for this Codex account before removing it."
                        .to_owned(),
                );
            }
            inner.refreshing.insert(account_id.to_owned());
        }
        let result = self.remove_claimed(&root, account_id);
        if let Ok(mut inner) = self.lock_inner() {
            inner.refreshing.remove(account_id);
            self.refresh_done.notify_all();
        }
        result
    }

    fn remove_claimed(&self, root: &Path, account_id: &str) -> Result<(), String> {
        // Registry first: once the account is gone it cannot be selected or
        // refreshed again, even if deleting its profile fails below.
        let profile_id = self.update_registry(root, |registry| {
            let position = registry
                .accounts
                .iter()
                .position(|account| account.id == account_id)
                .ok_or_else(|| "The selected Codex account no longer exists.".to_owned())?;
            Ok(registry.accounts.remove(position).profile_id)
        })?;
        retire_profile(root, &profile_id, &self.executable);
        crate::quota_freshness::invalidate(&format!("codex:{account_id}"));
        Ok(())
    }
}
