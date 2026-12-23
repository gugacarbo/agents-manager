//! Proof that Claude Desktop is closed before its files are touched.

use super::{ClaudeDesktopSwitcher, SwitcherError};
use crate::process::DesktopLaunch;
use std::path::Path;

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
