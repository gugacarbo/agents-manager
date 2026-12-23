//! Registration of the account currently signed in to Claude Desktop.

use super::quotas::token_from_cache;
use super::{
    AccountUsage, ClaudeDesktopSwitcher, PersistedState, SwitcherError, account_from_profile,
    is_registered, is_valid_account_id,
};
use crate::problem::AccountProblem;
use crate::snapshots::save_profile_for;
use crate::source::{AccountProfile, QuotaWindows, SourceError};
use std::fs::File;
use std::time::Duration;

type Fetched = Result<(AccountProfile, Result<QuotaWindows, SourceError>), SourceError>;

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
        let fetched = self.fetch_account(&token);
        // Copying cookies while Desktop is still flushing a fresh sign-in
        // can capture a torn snapshot; wait for the commit like switches do.
        if fetched.is_ok() {
            self.settle_sign_in();
        }
        self.save_discovered(state, active_uuid, fetched)
    }

    /// Registers a newly signed-in account for the periodic callers, fetching
    /// outside `operation.lock`. Returns whether it was added.
    pub(super) fn register_active(
        &self,
        uuid: &str,
        wait: Duration,
    ) -> Result<bool, SwitcherError> {
        if !is_valid_account_id(uuid)
            || self.has_pending_journal()
            || is_registered(&self.load_state()?, uuid)
        {
            return Ok(false);
        }
        // Only the read happens under the lock: the keyring may hang.
        let cache = {
            let Some(_lock) = self.lock_if_free(wait)? else {
                return Ok(false);
            };
            let state = self.load_state()?;
            if is_registered(&state, uuid) || self.is_rate_limited(&state, uuid, self.now_ms()?) {
                return Ok(false);
            }
            match self.sign_in_of(uuid, Some(uuid)) {
                Ok(cache) => cache,
                Err(_) => return Ok(false),
            }
        };
        let Ok(token) = token_from_cache(&cache, uuid, self.now_ms()?) else {
            return Ok(false);
        };
        let fetched = self.fetch_account(&token);
        // Wait for the cookie flush before locking, not while holding it.
        if fetched.is_ok() {
            self.settle_sign_in();
        }
        let Some(_lock) = self.lock_if_free(wait)? else {
            return Ok(false);
        };
        let mut state = self.load_state()?;
        if self.has_pending_journal()
            || is_registered(&state, uuid)
            || self.read_active_account()?.as_deref() != Some(uuid)
        {
            return Ok(false);
        }
        if self.save_discovered(&mut state, uuid, fetched)?.changed {
            self.save_state(&state)?;
        }
        Ok(is_registered(&state, uuid))
    }

    fn lock_if_free(&self, wait: Duration) -> Result<Option<File>, SwitcherError> {
        match self.lock_within(wait) {
            Ok(file) => Ok(Some(file)),
            Err(SwitcherError::OperationInProgress) => Ok(None),
            Err(err) => Err(err),
        }
    }

    fn fetch_account(&self, token: &str) -> Fetched {
        let profile = self.api.fetch_profile(token)?;
        let usage = self.api.fetch_usage(token);
        Ok((profile, usage))
    }

    fn save_discovered(
        &self,
        state: &mut PersistedState,
        active_uuid: &str,
        fetched: Fetched,
    ) -> Result<Discovery, SwitcherError> {
        let now_ms = self.now_ms()?;
        let (profile, fetched_usage) = match fetched {
            Ok(fetched) => fetched,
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
        match fetched_usage {
            Ok(windows) => {
                usage = Some(AccountUsage::from_windows(windows, self.now()));
                self.clear_rate_limit(state, active_uuid);
            }
            Err(SourceError::RateLimited { retry_after_secs }) => {
                self.record_rate_limit(state, active_uuid, retry_after_secs, now_ms);
            }
            Err(SourceError::Unauthenticated) => {
                problem = Some(AccountProblem::SignedOut);
            }
            Err(SourceError::TokenExpired) => {
                problem = Some(AccountProblem::QuotaTokenExpired);
            }
            Err(_) => {}
        }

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
        SourceError::Unauthenticated | SourceError::TokenExpired => SwitcherError::Unauthenticated,
        SourceError::KeyringUnavailable => SwitcherError::KeyringUnavailable,
        SourceError::RateLimited { .. } => SwitcherError::RateLimited,
        SourceError::Unavailable => SwitcherError::ApiUnavailable,
        SourceError::Incompatible => SwitcherError::InvalidConfig,
    }
}
