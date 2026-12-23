//! Removing a saved account, including the backups that still hold its sign-in.

use super::{ClaudeDesktopSwitcher, SwitcherError, SwitcherStateView, is_valid_account_id};
use crate::snapshots::{purge_backups_for, remove_profile};

impl ClaudeDesktopSwitcher {
    /// Deletes a saved account snapshot and removes it from `state.json`.
    /// Rejects removing the currently active account.
    pub fn remove_account(&self, account_id: &str) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        self.settle_interrupted()?;
        if !is_valid_account_id(account_id) {
            return Err(SwitcherError::AccountNotFound);
        }
        let active = self.read_active_account()?;
        if active.as_deref() == Some(account_id) {
            return Err(SwitcherError::CannotRemoveActiveAccount);
        }
        let mut state = self.load_state()?;
        let prev_len = state.accounts.len();
        state.accounts.retain(|a| a.uuid != account_id);
        if state.accounts.len() == prev_len {
            return Err(SwitcherError::AccountNotFound);
        }
        self.clear_rate_limit(&mut state, account_id);

        // Persist state before deleting the snapshot: if saving fails,
        // nothing is removed and state.json never points at a missing dir.
        self.save_state(&state)?;
        remove_profile(&self.profile_dir(account_id))
            .map_err(|_| SwitcherError::StorageUnavailable)?;
        purge_backups_for(&self.backups_dir(), account_id);
        Ok(self.build_view(&state, active.as_deref()))
    }
}
