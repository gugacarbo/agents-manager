//! The two sign-in changes, adding and switching accounts, under the journal.

use super::{
    ClaudeDesktopSwitcher, SSH_SWITCH_WAIT, SwitcherError, SwitcherStateView, format_rfc3339,
    is_registered, is_valid_account_id,
};
use crate::desktop::DesktopLaunch;
use crate::snapshots::{
    backup, clear_sign_in, heal_profile, restore_backup, restore_profile, save_profile_for,
    snapshot_account,
};
use std::path::Path;

impl ClaudeDesktopSwitcher {
    /// Restores the sign-in backup, then relaunches Desktop. A restore failure is reported distinctly
    /// ([`SwitcherError::RollbackFailed`]) instead of being swallowed.
    fn rollback_mutation(
        &self,
        backup_dir: &Path,
        launch: &DesktopLaunch,
        fallback_exe: Option<&Path>,
    ) -> Result<(), SwitcherError> {
        // Never restore over an open Desktop; the journal recovers once it closes.
        let closed = self.ensure_desktop_quit();
        closed.map_err(|_| SwitcherError::RollbackFailed)?;
        let restored = restore_backup(&self.desktop, backup_dir);
        if restored.is_ok() {
            let _ = self.clear_journal();
        }
        // Relaunch even when the restore failed so Desktop is not stranded.
        let _ = self.restart_desktop(launch, fallback_exe);
        if restored.is_err() {
            return Err(SwitcherError::RollbackFailed);
        }
        Ok(())
    }

    /// Saves the currently signed-in account snapshot, clears Desktop sign-in, and relaunches Desktop.
    pub fn add_account(&self) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        self.settle_interrupted()?;
        let mut state = self.load_state()?;

        if let Some(uuid) = self.read_active_account()? {
            self.require_registered(&mut state, &uuid)?;
        }

        self.settle_sign_in();
        let launch = self.process.restart_launch();
        if let Some(ref exe) = launch.exe {
            state.app_exe = Some(exe.clone());
            self.save_state(&state)?;
        }

        self.quit_desktop()?;
        self.clear_signed_in_at();

        let bk = backup(&self.desktop, &self.backups_dir())
            .map_err(|_| SwitcherError::StorageUnavailable);
        let bk = self.relaunch_on_err(&launch, state.app_exe.as_deref(), bk)?;

        self.requit_desktop(&launch, state.app_exe.as_deref())?;
        let mutation = (|| -> Result<(), SwitcherError> {
            let active = self.read_active_account()?;
            if let Some(ref uuid) = active {
                if !is_registered(&state, uuid) {
                    return Err(SwitcherError::InvalidConfig);
                }
                save_profile_for(&self.desktop, &self.profile_dir(uuid), uuid)
                    .map_err(|_| SwitcherError::StorageUnavailable)?;
            }
            self.begin_journal(&bk, None)?;
            clear_sign_in(&self.desktop).map_err(|_| SwitcherError::StorageUnavailable)?;
            self.commit_journal()
        })();

        if let Err(err) = mutation {
            return match self.rollback_mutation(&bk, &launch, state.app_exe.as_deref()) {
                Ok(()) => Err(err),
                Err(rollback_err) => Err(rollback_err),
            };
        }

        // The mutation is already effective; a relaunch failure leaves
        // Desktop closed but must not be reported as a failed switch.
        let relaunch_failed = self
            .restart_desktop(&launch, state.app_exe.as_deref())
            .is_err();
        let active = self.read_active_account()?;
        self.record_active_without_sign_in(active.as_deref());
        let mut view = self.build_view(&state, active.as_deref());
        view.relaunch_failed = relaunch_failed;
        Ok(view)
    }

    /// Switches Claude Desktop to `account_id`, backing up and rolling back on error.
    pub fn switch_account(&self, account_id: &str) -> Result<SwitcherStateView, SwitcherError> {
        let lock = self.acquire_operation_lock()?;
        self.settle_interrupted()?;
        if !is_valid_account_id(account_id) {
            return Err(SwitcherError::AccountNotFound);
        }
        let mut state = self.load_state()?;
        let target = state
            .accounts
            .iter()
            .find(|a| a.uuid == account_id)
            .cloned()
            .ok_or(SwitcherError::AccountNotFound)?;
        // The ids name folders the sync writes to after the sign-in is committed.
        if !is_valid_account_id(&target.uuid) || !is_valid_account_id(&target.org_uuid) {
            return Err(SwitcherError::InvalidConfig);
        }

        let current_active = self.read_active_account()?;
        if current_active.as_deref() == Some(account_id) {
            return Ok(self.build_view(&state, current_active.as_deref()));
        }
        heal_profile(&self.profile_dir(account_id))
            .map_err(|_| SwitcherError::StorageUnavailable)?;
        if !self.profile_dir(account_id).join("config.json").is_file() {
            return Err(SwitcherError::ProfileSnapshotMissing);
        }
        if let Ok(owner) = snapshot_account(&self.profile_dir(account_id))
            && owner.as_deref() != Some(account_id)
        {
            return Err(SwitcherError::ProfileSnapshotMissing);
        }

        if let Some(ref uuid) = current_active {
            self.require_registered(&mut state, uuid)?;
        }

        self.settle_sign_in();
        let mut issues = Vec::new();
        let ssh_chats = if state.ssh_import {
            self.run_ssh_fetch(SSH_SWITCH_WAIT, &mut issues)
        } else {
            Vec::new()
        };

        let launch = self.process.restart_launch();
        if let Some(ref exe) = launch.exe {
            state.app_exe = Some(exe.clone());
            self.save_state(&state)?;
        }

        self.quit_desktop()?;
        self.clear_signed_in_at();

        let bk = backup(&self.desktop, &self.backups_dir())
            .map_err(|_| SwitcherError::StorageUnavailable);
        let bk = self.relaunch_on_err(&launch, state.app_exe.as_deref(), bk)?;

        self.requit_desktop(&launch, state.app_exe.as_deref())?;
        let mutation = (|| -> Result<bool, SwitcherError> {
            let active = self.read_active_account()?;
            let changed = active.as_deref() != Some(account_id);
            if changed {
                if let Some(ref prev) = active {
                    if !is_registered(&state, prev) {
                        return Err(SwitcherError::InvalidConfig);
                    }
                    save_profile_for(&self.desktop, &self.profile_dir(prev), prev)
                        .map_err(|_| SwitcherError::StorageUnavailable)?;
                }
                self.begin_journal(&bk, Some(account_id))?;
                restore_profile(&self.desktop, &self.profile_dir(account_id))
                    .map_err(|_| SwitcherError::StorageUnavailable)?;
            }
            self.commit_journal()?;
            Ok(changed)
        })();

        let changed = match mutation {
            Ok(changed) => changed,
            Err(err) => {
                return match self.rollback_mutation(&bk, &launch, state.app_exe.as_deref()) {
                    Ok(()) => Err(err),
                    Err(rollback_err) => Err(rollback_err),
                };
            }
        };

        // The sign-in is committed: chats are best effort and never undo it.
        if changed {
            self.sync_chats(&target, &ssh_chats, &mut issues);
        }

        state.last_switch_at = Some(format_rfc3339(self.now()));
        let persist_result = self.save_state(&state);

        // The switch is already effective in the Desktop directory: neither a
        // relaunch nor a persist failure makes it a failed switch. Persisting
        // is retried after relaunching and only then reported.
        let relaunch_failed = self
            .restart_desktop(&launch, state.app_exe.as_deref())
            .is_err();
        let persist_failed = persist_result.is_err() && self.save_state(&state).is_err();

        let active = self.read_active_account()?;
        self.record_active_without_sign_in(active.as_deref());
        drop(lock);
        if !persist_failed {
            // Best effort: the switch is done whatever the quota answer is.
            let _ = self.refresh_quotas_inner(Some(account_id), true);
            state = self.load_state()?;
        }
        let active = self.read_active_account()?;
        self.record_active_without_sign_in(active.as_deref());
        let mut view = self.build_view(&state, active.as_deref());
        view.persist_failed = persist_failed;
        view.relaunch_failed = relaunch_failed;
        view.sync_issues = issues;
        Ok(view)
    }
}
