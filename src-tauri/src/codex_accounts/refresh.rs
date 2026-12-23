//! Automatic Codex refreshes that share one freshness window per account.

use super::*;

impl CodexAccountsState {
    pub(super) fn refresh_one_inner_fresh(&self, account_id: &str) -> Result<CodexAccount, String> {
        let key = format!("codex:{account_id}");
        if !crate::quota_freshness::claim_automatic(&key) {
            return self
                .list()?
                .into_iter()
                .find(|item| item.id == account_id)
                .ok_or_else(|| "The selected Codex account no longer exists.".to_owned());
        }
        let result = self.refresh_one_fetch(account_id);
        crate::quota_freshness::settle(
            &key,
            result.as_ref().is_ok_and(|account| account.error.is_none()),
        );
        result
    }
}
