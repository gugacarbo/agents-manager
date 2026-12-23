//! Crash recovery for sign-in changes. The journal exists only while Desktop's
//! credentials are being rewritten; finding it later means the change was cut
//! short (power loss, kill, failed rollback) and cookies and config may belong
//! to different accounts.

use super::{ClaudeDesktopSwitcher, SwitcherError};
use crate::desktop::{token_cache_of, write_file_atomic};
use crate::snapshots::{backup_unpruned, check_backup, prune_backups, restore_backup};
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

enum JournalError {
    /// It can never be applied.
    Unusable,
    /// Reading failed for a reason that may pass: the journal is kept.
    Unreadable,
}

impl From<io::Error> for JournalError {
    fn from(err: io::Error) -> Self {
        match err.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::InvalidData => Self::Unusable,
            _ => Self::Unreadable,
        }
    }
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
        if result.is_err() && matches!(self.read_journal(), Err(JournalError::Unusable)) {
            self.set_journal_aside();
        }
        if was_running {
            let _ = self.restart_desktop(&launch, None);
        }
        result
    }

    /// Never overwrites a journal set aside earlier.
    fn set_journal_aside(&self) {
        let mut failed = self.store_dir.join("pending-switch.failed.json");
        let mut suffix = 1usize;
        while fs::symlink_metadata(&failed).is_ok() {
            failed = self
                .store_dir
                .join(format!("pending-switch.failed-{suffix}.json"));
            suffix += 1;
        }
        let _ = fs::rename(self.journal_path(), failed);
    }

    fn read_journal(&self) -> Result<(Journal, PathBuf), JournalError> {
        let data = fs::read(self.journal_path())?;
        let journal: Journal = serde_json::from_slice(&data).map_err(|_| JournalError::Unusable)?;
        // A bare name only: never restore from outside the backups dir.
        let name = Path::new(&journal.backup)
            .file_name()
            .ok_or(JournalError::Unusable)?;
        let dir = self.backups_dir().join(name);
        check_backup(&self.desktop, &dir)?;
        // Without a saved `config.json`, recovery would sign Desktop out.
        fs::metadata(dir.join("config.json"))?;
        Ok((journal, dir))
    }

    /// Puts the previous sign-in back. Desktop must be closed.
    pub(super) fn recover_interrupted(&self) -> Result<(), SwitcherError> {
        if !self.has_pending_journal() {
            return Ok(());
        }
        let (journal, previous) = self
            .read_journal()
            .map_err(|_| SwitcherError::RollbackFailed)?;
        let current = match token_cache_of(&self.desktop.config_path()) {
            Ok(token) => Some(token),
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) =>
            {
                None
            }
            // It may hold a newer sign-in: decide once it can be read.
            Err(_) => return Err(SwitcherError::RollbackFailed),
        };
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
            self.restore_interrupted(&previous)?;
        }
        self.commit_journal()
    }

    fn restore_interrupted(&self, previous: &Path) -> Result<(), SwitcherError> {
        let root = self.backups_dir();
        let replaced =
            backup_unpruned(&self.desktop, &root).map_err(|_| SwitcherError::RollbackFailed)?;
        // Checked last: Desktop may have been opened since the caller looked.
        if self.desktop_running() {
            let _ = fs::remove_dir_all(replaced);
            return Err(SwitcherError::DesktopQuitFailed);
        }
        if restore_backup(&self.desktop, previous).is_err() {
            // Retried on every state read: copies of an unchanged sign-in must
            // not pile up. One that was partly overwritten is worth keeping.
            if self.sign_in_matches(&replaced) {
                let _ = fs::remove_dir_all(replaced);
            }
            return Err(SwitcherError::RollbackFailed);
        }
        // Only now: retention must not evict anything for a restore that failed.
        prune_backups(&root, &[Some(&replaced), Some(previous)]);
        Ok(())
    }

    fn sign_in_matches(&self, copy: &Path) -> bool {
        let mut files = self.desktop.cookie_files().to_vec();
        files.push(self.desktop.config_path());
        files.iter().all(|file| {
            let saved = file.file_name().map(|name| copy.join(name));
            saved.is_some_and(|saved| fs::read(saved).ok() == fs::read(file).ok())
        })
    }
}
