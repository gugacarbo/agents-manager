//! Crash recovery for sign-in changes. The journal exists only while Desktop's
//! credentials are being rewritten; finding it later means the change was cut
//! short (power loss, kill, failed rollback) and cookies and config may belong
//! to different accounts.

use super::{ClaudeDesktopSwitcher, SwitcherError};
use crate::desktop::{token_cache_of, write_file_atomic};
use crate::snapshots::{backup_keeping, restore_backup};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Serialize)]
struct Journal {
    /// Directory name, under the backups dir, holding the previous sign-in.
    backup: String,
    target: Option<String>,
}

impl ClaudeDesktopSwitcher {
    fn journal_path(&self) -> PathBuf {
        self.store_dir.join("pending-switch.json")
    }

    pub(super) fn has_pending_journal(&self) -> bool {
        fs::symlink_metadata(self.journal_path()).is_ok()
    }

    pub(super) fn begin_journal(
        &self,
        backup_dir: &Path,
        target: Option<&str>,
    ) -> Result<(), SwitcherError> {
        let journal = Journal {
            backup: backup_dir
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or(SwitcherError::StorageUnavailable)?
                .to_owned(),
            target: target.map(ToOwned::to_owned),
        };
        let data = serde_json::to_vec(&journal).map_err(|_| SwitcherError::StorageUnavailable)?;
        write_file_atomic(&self.journal_path(), &data)
            .map_err(|_| SwitcherError::StorageUnavailable)
    }

    pub(super) fn clear_journal(&self) -> io::Result<()> {
        match fs::remove_file(self.journal_path()) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        }
    }

    /// Last step of a sign-in change: a journal left behind would make the next
    /// operation undo it, so failing to remove it fails the change now.
    pub(super) fn commit_journal(&self) -> Result<(), SwitcherError> {
        self.clear_journal()
            .map_err(|_| SwitcherError::StorageUnavailable)
    }

    /// Recovers before an operation, quitting and reopening Desktop around it.
    /// A journal that cannot be applied is set aside and reported once.
    pub(super) fn settle_interrupted(&self) -> Result<(), SwitcherError> {
        if !self.has_pending_journal() {
            return Ok(());
        }
        let was_running = self.desktop_running();
        let launch = self.process.restart_launch();
        self.quit_desktop()?;
        let result = self.recover_interrupted();
        if result.is_err() && self.journal_is_unusable() {
            let failed = self.store_dir.join("pending-switch.failed.json");
            let _ = fs::rename(self.journal_path(), failed);
        }
        if was_running {
            let _ = self.restart_desktop(&launch, None);
        }
        result
    }

    fn read_journal(&self) -> Option<(Journal, PathBuf)> {
        let data = fs::read(self.journal_path()).ok()?;
        let journal: Journal = serde_json::from_slice(&data).ok()?;
        // A bare name only: never restore from outside the backups dir.
        let name = Path::new(&journal.backup).file_name()?;
        let dir = self.backups_dir().join(name);
        dir.join("config.json").is_file().then_some((journal, dir))
    }

    fn journal_is_unusable(&self) -> bool {
        self.read_journal().is_none()
    }

    /// Puts the previous sign-in back. Desktop must be closed.
    pub(super) fn recover_interrupted(&self) -> Result<(), SwitcherError> {
        if !self.has_pending_journal() {
            return Ok(());
        }
        let (journal, previous) = self.read_journal().ok_or(SwitcherError::RollbackFailed)?;
        let current = token_cache_of(&self.desktop.config_path()).ok();
        let expected = [
            Some(previous.join("config.json")),
            journal
                .target
                .map(|uuid| self.profile_dir(&uuid).join("config.json")),
        ];
        // Any other token means Desktop signed in again since: keep that.
        let untouched = current.is_none_or(|current| {
            expected
                .iter()
                .flatten()
                .any(|path| token_cache_of(path).is_ok_and(|token| token == current))
        });
        if untouched {
            let replaced = backup_keeping(&self.desktop, &self.backups_dir(), Some(&previous))
                .map_err(|_| SwitcherError::RollbackFailed)?;
            if restore_backup(&self.desktop, &previous).is_err() {
                // Retried on every state read: copies must not pile up and
                // push the good backups out.
                let _ = fs::remove_dir_all(replaced);
                return Err(SwitcherError::RollbackFailed);
            }
        }
        self.commit_journal()
    }
}
