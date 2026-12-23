//! Usage refresh. Keyring lookups and network calls run without
//! `operation.lock`, so neither a locked keyring nor a slow API blocks a switch;
//! state is re-read before anything is written.

use super::{
    AccountUsage, BASE_BACKOFF, ClaudeDesktopSwitcher, MAX_BACKOFF, PersistedState, SwitcherError,
    SwitcherStateView, usage_is_fresh,
};
use crate::desktop::token_cache_of;
use crate::problem::AccountProblem;
use crate::source::{QuotaWindows, SourceError};
use chrono::DateTime;
use std::io;
use std::time::{Duration, SystemTime};

/// How long fetched results wait for another operation before being dropped.
const MERGE_LOCK_WAIT: Duration = Duration::from_secs(30);

struct Fetched {
    uuid: String,
    /// The encrypted sign-in the answer was asked with.
    cache: Option<String>,
    asked_at: SystemTime,
    result: Result<QuotaWindows, SourceError>,
}

/// Decrypts a saved sign-in, which may ask the desktop keyring.
#[cfg(unix)]
pub(super) fn token_from_cache(
    cache: &str,
    uuid: &str,
    now_ms: i64,
) -> Result<String, SourceError> {
    crate::source::select_token(&crate::source::decrypt_cache(cache)?, uuid, now_ms)
}

#[cfg(not(unix))]
pub(super) fn token_from_cache(
    _cache: &str,
    _uuid: &str,
    _now_ms: i64,
) -> Result<String, SourceError> {
    Err(SourceError::Unavailable)
}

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
        let mut saved = Vec::new();
        let mut claim = Claim {
            switcher: self,
            ids: Vec::new(),
        };
        let now_ms = {
            // Sign-ins are read under the lock so a switch cannot swap the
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
                saved.push((uuid.to_owned(), self.sign_in_of(uuid, active.as_deref())));
            }
            now_ms
        };

        let mut jobs = Vec::new();
        let mut results: Vec<Fetched> = Vec::new();
        for (uuid, cache) in saved {
            let (cache, token) = match cache {
                Ok(cache) => {
                    let token = token_from_cache(&cache, &uuid, now_ms);
                    (Some(cache), token)
                }
                Err(err) => (None, Err(err)),
            };
            // A locked keyring fails every account: keep what we have and stop.
            let systemic = token == Err(SourceError::KeyringUnavailable);
            match token {
                Ok(token) => jobs.push((uuid, cache, token)),
                Err(err) => results.push(Fetched {
                    uuid,
                    cache,
                    asked_at: self.now(),
                    result: Err(err),
                }),
            }
            if systemic {
                break;
            }
        }

        for (uuid, cache, token) in jobs {
            let asked_at = self.now();
            let result = self.api.fetch_usage(&token);
            results.push(Fetched {
                uuid,
                cache,
                asked_at,
                result,
            });
        }

        let _lock = self.lock_within(MERGE_LOCK_WAIT)?;
        let active = self.read_active_account()?;
        let mut state = self.load_state()?;
        let now_ms = self.now_ms()?;
        // Errors sort last so earlier answers are saved along with them.
        results.sort_by_key(|fetched| fetched.result == Err(SourceError::KeyringUnavailable));
        let mut failure = None;
        for fetched in results {
            if self.is_outdated(&state, &fetched, active.as_deref()) {
                continue;
            }
            let Fetched {
                uuid,
                asked_at,
                result,
                ..
            } = fetched;
            match self.apply_usage(&mut state, &uuid, now_ms, asked_at, result) {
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

    /// The encrypted sign-in of `uuid`: Desktop's own for the active account,
    /// the saved snapshot for the others.
    pub(super) fn sign_in_of(
        &self,
        uuid: &str,
        active: Option<&str>,
    ) -> Result<String, SourceError> {
        let config_path = if active == Some(uuid) {
            self.desktop.config_path()
        } else {
            self.profile_dir(uuid).join("config.json")
        };
        token_cache_of(&config_path).map_err(|err| match err.kind() {
            io::ErrorKind::NotFound => SourceError::Unauthenticated,
            _ => SourceError::Incompatible,
        })
    }

    /// Whether the account changed while its answer was on the way: it was
    /// removed, a newer reading was saved, or the rejected sign-in was replaced.
    fn is_outdated(&self, state: &PersistedState, fetched: &Fetched, active: Option<&str>) -> bool {
        let Some(account) = state.accounts.iter().find(|a| a.uuid == fetched.uuid) else {
            return true;
        };
        let newer = account
            .usage
            .as_ref()
            .and_then(|usage| DateTime::parse_from_rfc3339(&usage.checked_at).ok())
            .map(SystemTime::from)
            // A reading from the future was saved before the clock went back:
            // it must not keep every later answer out.
            .is_some_and(|checked_at| checked_at > fetched.asked_at && checked_at <= self.now());
        let rejected = matches!(
            fetched.result,
            Err(SourceError::Unauthenticated | SourceError::TokenExpired)
        );
        let replaced = rejected
            && self.sign_in_of(&fetched.uuid, active).ok().as_ref() != fetched.cache.as_ref();
        newer || replaced
    }

    fn apply_usage(
        &self,
        state: &mut PersistedState,
        uuid: &str,
        now_ms: i64,
        asked_at: SystemTime,
        result: Result<QuotaWindows, SourceError>,
    ) -> Result<Option<SwitcherError>, SwitcherError> {
        let windows = match result {
            Ok(windows) => windows,
            Err(err) => return self.map_source_error(state, uuid, now_ms, err),
        };
        self.clear_rate_limit(state, uuid);
        let usage = AccountUsage::from_windows(windows, asked_at);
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
