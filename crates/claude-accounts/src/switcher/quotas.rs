//! Usage refresh. Network calls run without `operation.lock`, so a slow API
//! never blocks a switch; state is re-read before anything is written.

use super::{
    AccountUsage, BASE_BACKOFF, ClaudeDesktopSwitcher, MAX_BACKOFF, PersistedState, SwitcherError,
    SwitcherStateView, usage_is_fresh,
};
use crate::problem::AccountProblem;
use crate::source::{QuotaWindows, SourceError};
use std::time::Duration;

/// How long fetched results wait for another operation before being dropped.
const MERGE_LOCK_WAIT: Duration = Duration::from_secs(30);

type Fetched = (String, Result<QuotaWindows, SourceError>);

/// Releases the accounts claimed by one refresh.
struct Claim<'a> {
    switcher: &'a ClaudeDesktopSwitcher,
    ids: Vec<String>,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if let Ok(mut in_flight) = self.switcher.in_flight.lock() {
            for id in &self.ids {
                in_flight.remove(id);
            }
        }
    }
}

impl ClaudeDesktopSwitcher {
    /// Refreshes usage quotas for `account_id` (or all saved accounts when `None`) without
    /// requiring Claude Desktop to be closed. Automatic callers should use
    /// [`Self::refresh_quotas_automatic`]; `force` bypasses the freshness window.
    pub fn refresh_quotas(
        &self,
        account_id: Option<&str>,
    ) -> Result<SwitcherStateView, SwitcherError> {
        self.refresh_quotas_inner(account_id, false)
    }

    /// Refreshes quotas honoring the automatic freshness window: accounts
    /// checked within the automatic TTL keep their cached snapshot
    /// instead of fetching upstream again.
    pub fn refresh_quotas_automatic(
        &self,
        account_id: Option<&str>,
    ) -> Result<SwitcherStateView, SwitcherError> {
        self.refresh_quotas_inner(account_id, true)
    }

    pub(super) fn refresh_quotas_inner(
        &self,
        account_id: Option<&str>,
        automatic: bool,
    ) -> Result<SwitcherStateView, SwitcherError> {
        let active = self.read_active_account()?;
        self.notice_sign_in(active.as_deref(), self.now());
        let discovered = match active {
            Some(ref uuid) if self.register_active(uuid, MERGE_LOCK_WAIT)? => Some(uuid.as_str()),
            _ => None,
        };

        let mut single_error = None;
        let mut jobs = Vec::new();
        let mut results: Vec<Fetched> = Vec::new();
        let mut claim = Claim {
            switcher: self,
            ids: Vec::new(),
        };
        {
            // Tokens are read under the lock so a switch cannot swap the
            // config between choosing its account and reading it.
            let _lock = self.acquire_operation_lock()?;
            let active = self.read_active_account()?;
            let state = self.load_state()?;
            let now_ms = self.now_ms()?;
            if let Some(id) = account_id
                && !state.accounts.iter().any(|a| a.uuid == id)
            {
                return Err(SwitcherError::AccountNotFound);
            }
            for account in &state.accounts {
                let uuid = account.uuid.as_str();
                let wanted = match account_id {
                    Some(id) => id == uuid,
                    None => discovered != Some(uuid),
                };
                if !wanted {
                    continue;
                }
                if self.is_rate_limited(&state, uuid, now_ms) {
                    single_error = Some(SwitcherError::RateLimited);
                    continue;
                }
                if automatic && usage_is_fresh(&state, uuid, self.now()) {
                    continue;
                }
                let claimed = self
                    .in_flight
                    .lock()
                    .map_or(true, |mut ids| ids.insert(uuid.to_owned()));
                if claimed {
                    claim.ids.push(uuid.to_owned());
                } else if automatic {
                    continue;
                }
                match self.token_for(uuid, active.as_deref()) {
                    Ok(token) => jobs.push((uuid.to_owned(), token)),
                    Err(err) => results.push((uuid.to_owned(), Err(err))),
                }
            }
        }

        for (uuid, token) in jobs {
            let result = self.api.fetch_usage(&token);
            // A locked keyring fails every account: keep what we have and stop.
            let systemic = matches!(result, Err(SourceError::KeyringUnavailable));
            results.push((uuid, result));
            if systemic {
                break;
            }
        }

        let _lock = self.lock_within(MERGE_LOCK_WAIT)?;
        let active = self.read_active_account()?;
        let mut state = self.load_state()?;
        let now_ms = self.now_ms()?;
        // Errors sort last so earlier answers are saved along with them.
        results.sort_by_key(|(_, result)| matches!(result, Err(SourceError::KeyringUnavailable)));
        let mut failure = None;
        for (uuid, result) in results {
            // Removed while we were fetching.
            if !state.accounts.iter().any(|a| a.uuid == uuid) {
                continue;
            }
            match self.apply_usage(&mut state, &uuid, now_ms, result) {
                Ok(Some(err)) => single_error = Some(err),
                Ok(None) => {}
                Err(err) => failure = Some(err),
            }
        }
        self.save_state(&state)?;
        match (failure, single_error) {
            (Some(err), _) => Err(err),
            (None, Some(err)) if account_id.is_some() => Err(err),
            _ => Ok(self.build_view(&state, active.as_deref())),
        }
    }

    fn apply_usage(
        &self,
        state: &mut PersistedState,
        uuid: &str,
        now_ms: i64,
        result: Result<QuotaWindows, SourceError>,
    ) -> Result<Option<SwitcherError>, SwitcherError> {
        let windows = match result {
            Ok(windows) => windows,
            Err(err) => return self.map_source_error(state, uuid, now_ms, err),
        };
        self.clear_rate_limit(state, uuid);
        let usage = AccountUsage::from_windows(windows, self.now());
        if let Some(acct) = state.accounts.iter_mut().find(|a| a.uuid == uuid) {
            acct.usage = Some(usage);
            acct.problem = None;
        }
        Ok(None)
    }

    fn map_source_error(
        &self,
        state: &mut PersistedState,
        uuid: &str,
        now_ms: i64,
        err: SourceError,
    ) -> Result<Option<SwitcherError>, SwitcherError> {
        match err {
            err @ (SourceError::Unauthenticated | SourceError::TokenExpired) => {
                let problem = match err {
                    SourceError::TokenExpired => AccountProblem::QuotaTokenExpired,
                    _ => AccountProblem::SignedOut,
                };
                if let Some(acct) = state.accounts.iter_mut().find(|a| a.uuid == uuid) {
                    acct.problem = Some(problem);
                }
                Ok(None)
            }
            SourceError::KeyringUnavailable => Err(SwitcherError::KeyringUnavailable),
            SourceError::RateLimited { retry_after_secs } => {
                self.record_rate_limit(state, uuid, retry_after_secs, now_ms);
                Ok(Some(SwitcherError::RateLimited))
            }
            SourceError::Unavailable => Ok(Some(SwitcherError::ApiUnavailable)),
            SourceError::Incompatible => Ok(Some(SwitcherError::InvalidConfig)),
        }
    }

    pub(super) fn is_rate_limited(&self, state: &PersistedState, uuid: &str, now_ms: i64) -> bool {
        state
            .backoff_until_ms
            .get(uuid)
            .is_some_and(|&until_ms| now_ms < until_ms)
    }

    pub(super) fn record_rate_limit(
        &self,
        state: &mut PersistedState,
        uuid: &str,
        retry_after_secs: Option<u64>,
        now_ms: i64,
    ) {
        let strikes = state.strikes.entry(uuid.to_owned()).or_insert(0);
        *strikes = strikes.saturating_add(1);
        let wait = match retry_after_secs {
            Some(secs) if secs > 0 => Duration::from_secs(secs),
            _ => {
                let shift = (*strikes - 1).min(10);
                let factor = 1u32.checked_shl(shift).unwrap_or(u32::MAX);
                BASE_BACKOFF
                    .checked_mul(factor)
                    .unwrap_or(MAX_BACKOFF)
                    .min(MAX_BACKOFF)
            }
        };
        let wait_ms = i64::try_from(wait.as_millis()).unwrap_or(i64::MAX);
        state
            .backoff_until_ms
            .insert(uuid.to_owned(), now_ms.saturating_add(wait_ms));
    }

    pub(super) fn clear_rate_limit(&self, state: &mut PersistedState, uuid: &str) {
        state.strikes.remove(uuid);
        state.backoff_until_ms.remove(uuid);
    }
}
