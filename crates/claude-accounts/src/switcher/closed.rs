//! Proof that Claude Desktop is closed before its files are touched.

use super::{ClaudeDesktopSwitcher, SwitcherError};
use crate::process::DesktopLaunch;
use crate::snapshots::{backup_unpruned, prune_backups};
use std::fs;
use std::path::{Path, PathBuf};

const BACKUP_ATTEMPTS: usize = 3;

impl ClaudeDesktopSwitcher {
    fn unrecognized_owner(&self) -> bool {
        #[cfg(unix)]
        {
            crate::singleton::has_live_owner(self.desktop.dir())
        }
        #[cfg(not(unix))]
        {
            false
        }
    }

    pub(super) fn desktop_running(&self) -> bool {
        self.process.is_running() || self.unrecognized_owner()
    }

    /// Quits Desktop and fails closed when its data directory is still locked by
    /// a live process: one the scan does not recognise cannot be quit by us.
    pub(super) fn quit_desktop(&self) -> Result<(), SwitcherError> {
        if !self.process.is_running() && self.unrecognized_owner() {
            return Err(SwitcherError::DesktopUnrecognized);
        }
        self.process.quit()?;
        if self.unrecognized_owner() {
            return Err(SwitcherError::DesktopUnrecognized);
        }
        Ok(())
    }

    /// Re-checks right before mutating files: quits again if Desktop was
    /// reopened since [`Self::quit_desktop`].
    pub(super) fn ensure_desktop_quit(&self) -> Result<(), SwitcherError> {
        if self.desktop_running() {
            self.quit_desktop()?;
        }
        Ok(())
    }

    /// [`Self::ensure_desktop_quit`] ahead of a mutation: nothing has been
    /// written yet, so a failure aborts without restoring anything.
    pub(super) fn requit_desktop(
        &self,
        launch: &DesktopLaunch,
        fallback_exe: Option<&Path>,
    ) -> Result<(), SwitcherError> {
        let closed = self.ensure_desktop_quit();
        self.relaunch_on_err(launch, fallback_exe, closed)
    }

    /// Backs up the sign-in with Desktop closed throughout. A copy taken while it
    /// was reopened may be torn or stale, so it is taken again.
    pub(super) fn backup_while_closed(
        &self,
        launch: &DesktopLaunch,
        fallback_exe: Option<&Path>,
    ) -> Result<PathBuf, SwitcherError> {
        for _ in 0..BACKUP_ATTEMPTS {
            self.requit_desktop(launch, fallback_exe)?;
            let copy = backup_unpruned(&self.desktop, &self.backups_dir())
                .map_err(|_| SwitcherError::StorageUnavailable);
            let copy = self.relaunch_on_err(launch, fallback_exe, copy)?;
            if !self.desktop_running() {
                // Only now: a discarded copy must not evict a good backup.
                prune_backups(&self.backups_dir(), &[Some(&copy)]);
                return Ok(copy);
            }
            let _ = fs::remove_dir_all(copy);
        }
        // Desktop is open: there is nothing to relaunch.
        Err(SwitcherError::DesktopQuitFailed)
    }

    /// Relaunches Desktop when a step after a successful quit fails, so an
    /// aborted switch does not leave Desktop closed.
    pub(super) fn relaunch_on_err<T>(
        &self,
        launch: &DesktopLaunch,
        fallback_exe: Option<&Path>,
        result: Result<T, SwitcherError>,
    ) -> Result<T, SwitcherError> {
        if result.is_err() {
            let _ = self.restart_desktop(launch, fallback_exe);
        }
        result
    }
}
