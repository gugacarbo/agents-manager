//! Registration of the account currently signed in to Claude Desktop.

use super::{
    AccountUsage, ClaudeDesktopSwitcher, PersistedState, SIGNED_OUT_PROBLEM, SwitcherError,
    account_from_profile, is_registered, is_valid_account_id,
};
use crate::snapshots::save_profile_for;
use crate::source::SourceError;

#[derive(Default)]
pub(super) struct Discovery {
    /// `state` changed and needs to be persisted.
    pub(super) changed: bool,
    /// Why the signed-in account could not be registered.
    blocked: Option<SwitcherError>,
}

impl Discovery {
    fn blocked(reason: SwitcherError) -> Self {
        Self {
            changed: false,
            blocked: Some(reason),
        }
    }
}

impl ClaudeDesktopSwitcher {
    /// Refuses to go on while the signed-in account has no saved record: clearing
    /// or replacing its sign-in would leave it unreachable from the app.
    pub(super) fn require_registered(
        &self,
        state: &mut PersistedState,
        uuid: &str,
    ) -> Result<(), SwitcherError> {
        let discovery = self.auto_discover_active(state, uuid)?;
        if discovery.changed {
            self.save_state(state)?;
        }
        if is_registered(state, uuid) {
            return Ok(());
        }
        Err(discovery.blocked.unwrap_or(SwitcherError::InvalidConfig))
    }

    pub(super) fn auto_discover_active(
        &self,
        state: &mut PersistedState,
        active_uuid: &str,
    ) -> Result<Discovery, SwitcherError> {
        if !is_valid_account_id(active_uuid) {
            return Ok(Discovery::blocked(SwitcherError::InvalidConfig));
        }
        if is_registered(state, active_uuid) {
            return Ok(Discovery::default());
        }
        let now_ms = self.now_ms()?;
        if self.is_rate_limited(state, active_uuid, now_ms) {
            return Ok(Discovery::blocked(SwitcherError::RateLimited));
        }
        let token = match self.token_for(active_uuid, Some(active_uuid)) {
            Ok(token) => token,
            Err(err) => return Ok(Discovery::blocked(blocking_error(err))),
        };
        let profile = match self.api.fetch_profile(&token) {
            Ok(profile) => profile,
            Err(SourceError::RateLimited { retry_after_secs }) => {
                self.record_rate_limit(state, active_uuid, retry_after_secs, now_ms);
                return Ok(Discovery {
                    changed: true,
                    blocked: Some(SwitcherError::RateLimited),
                });
            }
            Err(err) => return Ok(Discovery::blocked(blocking_error(err))),
        };
        if profile.uuid != active_uuid || !is_valid_account_id(&profile.org_uuid) {
            return Ok(Discovery::blocked(SwitcherError::InvalidConfig));
        }

        let mut usage = None;
        let mut problem = None;
        match self.api.fetch_usage(&token) {
            Ok(windows) => {
                usage = Some(AccountUsage::from_windows(windows, self.now()));
                self.clear_rate_limit(state, active_uuid);
            }
            Err(SourceError::RateLimited { retry_after_secs }) => {
                self.record_rate_limit(state, active_uuid, retry_after_secs, now_ms);
            }
            Err(SourceError::Unauthenticated) => {
                problem = Some(SIGNED_OUT_PROBLEM.to_owned());
            }
            Err(_) => {}
        }

        // Copying cookies while Desktop is still flushing a fresh sign-in
        // can capture a torn snapshot; wait for the commit like switches do.
        self.settle_sign_in();
        let dir = self.profile_dir(active_uuid);
        if save_profile_for(&self.desktop, &dir, active_uuid).is_err() {
            return Err(SwitcherError::StorageUnavailable);
        }

        state
            .accounts
            .push(account_from_profile(profile, usage, problem));
        Ok(Discovery {
            changed: true,
            blocked: None,
        })
    }
}

fn blocking_error(err: SourceError) -> SwitcherError {
    match err {
        SourceError::Unauthenticated => SwitcherError::Unauthenticated,
        SourceError::KeyringUnavailable => SwitcherError::KeyringUnavailable,
        SourceError::RateLimited { .. } => SwitcherError::RateLimited,
        SourceError::Unavailable => SwitcherError::ApiUnavailable,
        SourceError::Incompatible => SwitcherError::InvalidConfig,
    }
}
