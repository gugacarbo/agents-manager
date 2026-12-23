//! Codex refreshes through the shared quota freshness window.

use super::*;

impl CodexAccountsState {
    /// Refreshes one account; `force` bypasses the automatic freshness window.
    pub(super) fn refresh_one_shared(
        &self,
        account_id: &str,
        force: bool,
    ) -> Result<CodexAccount, String> {
        crate::quota_freshness::refresh(
            &format!("codex:{account_id}"),
            force,
            || {
                self.list()?
                    .into_iter()
                    .find(|item| item.id == account_id)
                    .ok_or_else(|| "The selected Codex account no longer exists.".to_owned())
            },
            || self.refresh_one_fetch(account_id),
            |account| account.error.is_none(),
        )
    }
}
