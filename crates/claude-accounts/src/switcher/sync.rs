//! Best-effort chat and project synchronisation. None of it is part of the
//! sign-in transaction: a file that cannot be read or written is left alone,
//! the rest carries on and the result names what was left out.

use super::{
    ClaudeDesktopSwitcher, PersistedAccount, SSH_IMPORT_WAIT, SwitcherError, SwitcherStateView,
    is_valid_account_id,
};
use crate::sessions::sync_sessions;
use crate::snapshots::{backup, save_profile_for};
use crate::spaces::sync_spaces;
use crate::ssh_import::{
    SshChat, fetch_ssh_chats, keep_failed_hosts, load_ssh_cache, save_ssh_cache, tidy_chats,
    write_ssh_chats,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SyncIssueCode {
    Chats,
    Projects,
    ArchivedIndex,
    SshChats,
    /// An SSH host that could not be queried; `path` holds the host.
    SshHost,
    ChatCleanup,
    /// Desktop was reopened and could not be closed again: nothing was synchronised.
    DesktopOpen,
}

#[derive(Clone, Debug, Deserialize, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncIssue {
    pub code: SyncIssueCode,
    pub path: String,
}

fn report(issues: &mut Vec<SyncIssue>, code: SyncIssueCode, path: &Path) {
    let issue = SyncIssue {
        code,
        path: path.to_string_lossy().into_owned(),
    };
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

fn report_all(issues: &mut Vec<SyncIssue>, code: SyncIssueCode, paths: Vec<PathBuf>) {
    for path in paths {
        report(issues, code, &path);
    }
}

fn is_unreadable_json(path: &Path) -> bool {
    match fs::read(path) {
        Ok(data) => serde_json::from_slice::<serde_json::Value>(&data).is_err(),
        Err(err) => err.kind() != io::ErrorKind::NotFound,
    }
}

impl ClaudeDesktopSwitcher {
    fn spaces_seen_path(&self) -> PathBuf {
        self.store_dir.join("spaces-seen.json")
    }

    fn ssh_cache_path(&self) -> PathBuf {
        self.store_dir.join("ssh-chats.json")
    }

    fn superseded_dir(&self) -> PathBuf {
        self.store_dir.join("superseded-chats")
    }

    /// Scans the SSH hosts and returns their chats, caching them unless the
    /// existing cache is unreadable.
    pub(super) fn run_ssh_fetch(
        &self,
        timeout: Duration,
        issues: &mut Vec<SyncIssue>,
    ) -> Vec<SshChat> {
        let configs = self.desktop.dir().join("ssh_configs.json");
        if is_unreadable_json(&configs) {
            report(issues, SyncIssueCode::SshChats, &configs);
        }
        let (fresh, failed) = fetch_ssh_chats(
            &*self.ssh,
            self.desktop.dir(),
            &self.desktop.sessions_dir(),
            timeout,
        );
        let mut unreached: Vec<_> = failed.iter().collect();
        unreached.sort();
        for host in unreached {
            report(issues, SyncIssueCode::SshHost, Path::new(host));
        }
        let path = self.ssh_cache_path();
        let Ok(cached) = load_ssh_cache(&path) else {
            report(issues, SyncIssueCode::SshChats, &path);
            return fresh;
        };
        let merged = if failed.is_empty() {
            fresh
        } else {
            keep_failed_hosts(fresh, &cached, &failed)
        };
        if save_ssh_cache(&path, &merged).is_err() {
            report(issues, SyncIssueCode::SshChats, &path);
        }
        merged
    }

    /// Whether Desktop was reopened while the sync was running, which stops it
    /// before the next write. The new window is the user's: it is not closed.
    fn reopened(&self, issues: &mut Vec<SyncIssue>) -> bool {
        let running = self.desktop_running();
        if running {
            report(issues, SyncIssueCode::DesktopOpen, self.desktop.dir());
        }
        running
    }

    /// Copies chats and projects into `account` and retires superseded chats.
    /// The account ids must already be validated.
    pub(super) fn sync_chats(
        &self,
        account: &PersistedAccount,
        ssh_chats: &[SshChat],
        issues: &mut Vec<SyncIssue>,
    ) {
        if self.ensure_desktop_quit().is_err() {
            report(issues, SyncIssueCode::DesktopOpen, self.desktop.dir());
            return;
        }
        let (uuid, org) = (account.uuid.as_str(), account.org_uuid.as_str());
        let sessions = self.desktop.sessions_dir();
        let target = sessions.join(uuid).join(org);

        let mut failed = Vec::new();
        if sync_sessions(&sessions, uuid, org, &mut failed).is_err() {
            failed.push(target.clone());
        }
        report_all(issues, SyncIssueCode::Chats, failed);
        if self.reopened(issues) {
            return;
        }

        let spaces = self.desktop.spaces_dir();
        let mut failed = Vec::new();
        let seen = self.spaces_seen_path();
        if sync_spaces(&spaces, uuid, org, &seen, &mut failed).is_err() {
            failed.push(spaces.join(uuid).join(org).join("spaces.json"));
        }
        report_all(issues, SyncIssueCode::Projects, failed);

        let now: DateTime<Utc> = self.now().into();
        if self.reopened(issues) {
            return;
        }
        if !ssh_chats.is_empty() && write_ssh_chats(&sessions, uuid, org, ssh_chats, now).is_err() {
            report(issues, SyncIssueCode::SshChats, &target);
        }

        if self.reopened(issues) {
            return;
        }
        let mut failed = Vec::new();
        tidy_chats(
            &sessions,
            &self.superseded_dir(),
            uuid,
            org,
            ssh_chats,
            &mut failed,
        );
        for path in failed {
            let code = if path.ends_with("archived-sessions.idx") {
                SyncIssueCode::ArchivedIndex
            } else {
                SyncIssueCode::ChatCleanup
            };
            report(issues, code, &path);
        }
    }

    /// Syncs sessions, spaces, and optional SSH chats into the currently signed-in account.
    pub fn import_chats(&self) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        self.settle_interrupted()?;
        let mut state = self.load_state()?;

        self.settle_sign_in();
        let mut issues = Vec::new();
        let ssh_chats = if state.ssh_import {
            self.run_ssh_fetch(SSH_IMPORT_WAIT, &mut issues)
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
        self.relaunch_on_err(&launch, state.app_exe.as_deref(), bk)?;

        self.requit_desktop(&launch, state.app_exe.as_deref())?;
        let account = (|| -> Result<PersistedAccount, SwitcherError> {
            let active = self
                .read_active_account()?
                .ok_or(SwitcherError::Unauthenticated)?;
            if !is_valid_account_id(&active) {
                return Err(SwitcherError::InvalidConfig);
            }
            let acct = state
                .accounts
                .iter()
                .find(|a| a.uuid == active)
                .cloned()
                .ok_or(SwitcherError::AccountNotFound)?;
            if !is_valid_account_id(&acct.uuid) || !is_valid_account_id(&acct.org_uuid) {
                return Err(SwitcherError::InvalidConfig);
            }
            save_profile_for(&self.desktop, &self.profile_dir(&active), &active)
                .map_err(|_| SwitcherError::StorageUnavailable)?;
            Ok(acct)
        })();
        let account = self.relaunch_on_err(&launch, state.app_exe.as_deref(), account)?;
        self.sync_chats(&account, &ssh_chats, &mut issues);

        // Import is already effective; a relaunch failure is not a failure.
        let relaunch_failed = self
            .restart_desktop(&launch, state.app_exe.as_deref())
            .is_err();
        let active = self.read_active_account()?;
        let mut view = self.build_view(&state, active.as_deref());
        view.relaunch_failed = relaunch_failed;
        view.sync_issues = issues;
        Ok(view)
    }
}
