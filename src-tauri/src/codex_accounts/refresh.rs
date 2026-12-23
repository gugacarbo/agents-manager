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

/// Keeps an account in `refreshing`. Released on drop, so a panic while the
/// profile is in use leaves no caller waiting forever.
pub(super) struct AccountClaim<'a> {
    state: &'a CodexAccountsState,
    account_id: String,
}

impl<'a> AccountClaim<'a> {
    pub(super) fn new(
        state: &'a CodexAccountsState,
        inner: &mut StateInner,
        account_id: &str,
    ) -> Self {
        inner.refreshing.insert(account_id.to_owned());
        Self {
            state,
            account_id: account_id.to_owned(),
        }
    }
}

impl Drop for AccountClaim<'_> {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.state.inner.lock() {
            inner.refreshing.remove(&self.account_id);
        }
        self.state.refresh_done.notify_all();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_during_a_refresh_releases_the_account() {
        let state = CodexAccountsState::default();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _claim = AccountClaim::new(&state, &mut state.inner.lock().unwrap(), "one");
            assert!(state.inner.lock().unwrap().refreshing.contains("one"));
            panic!("quota read failed");
        }));
        assert!(panicked.is_err());
        assert!(!state.inner.lock().unwrap().refreshing.contains("one"));
    }
}
