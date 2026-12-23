//! Shared freshness window for quota refreshes.
//!
//! The main window and the tray menu run independent TanStack Query clients,
//! so the same automatic refresh can arrive twice within seconds. Recording
//! the last successful check per account lets a second caller reuse the
//! cached snapshot instead of fetching upstream again.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

/// How long a successful refresh stays reusable for automatic callers.
pub(crate) const QUOTA_FRESH_TTL: Duration = Duration::from_secs(60);

fn last_successful_checks() -> &'static Mutex<HashMap<String, Instant>> {
    static CHECKS: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    CHECKS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Returns `true` when `key` was successfully refreshed within the TTL.
pub(crate) fn is_fresh(key: &str) -> bool {
    last_successful_checks()
        .lock()
        .ok()
        .and_then(|checks| checks.get(key).copied())
        .is_some_and(|checked_at| checked_at.elapsed() < QUOTA_FRESH_TTL)
}

/// Records that `key` was just refreshed successfully.
pub(crate) fn record_success(key: &str) {
    if let Ok(mut checks) = last_successful_checks().lock() {
        checks.insert(key.to_owned(), Instant::now());
    }
}

/// Reserves `key` for an in-progress automatic refresh.
///
/// Automatic callers share one refresh per account: the first claims the key
/// and records the claim as the last-success time, so concurrent or immediate
/// automatic callers reuse the cached snapshot instead of fetching again.
/// Manual refreshes pass `force=true` and skip this claim. Returns `false`
/// when a recent success (or claim) already covers the request.
pub(crate) fn claim_automatic(key: &str) -> bool {
    if is_fresh(key) {
        return false;
    }
    let mut checks = match last_successful_checks().lock() {
        Ok(checks) => checks,
        Err(_) => return true,
    };
    // Re-check under the lock: another caller may have claimed meanwhile.
    let now = Instant::now();
    if checks
        .get(key)
        .is_some_and(|checked_at| checked_at.elapsed() < QUOTA_FRESH_TTL)
    {
        return false;
    }
    checks.insert(key.to_owned(), now);
    true
}

/// Settles the claim taken by [`claim_automatic`]: a success keeps the window,
/// a failure releases it so the next automatic caller retries.
pub(crate) fn settle(key: &str, succeeded: bool) {
    if succeeded {
        record_success(key);
    } else {
        invalidate(key);
    }
}

/// Forgets `key`, e.g. when its account or credential changes.
pub(crate) fn invalidate(key: &str) {
    if let Ok(mut checks) = last_successful_checks().lock() {
        checks.remove(key);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn records_and_expires_by_key() {
        let key = "test:key";
        invalidate(key);
        assert!(!is_fresh(key));
        record_success(key);
        assert!(is_fresh(key));
        invalidate(key);
        assert!(!is_fresh(key));
    }

    #[test]
    fn failed_automatic_refresh_releases_the_claim_for_a_retry() {
        let key = "test:settle-failure";
        invalidate(key);
        assert!(claim_automatic(key));
        assert!(!claim_automatic(key));
        settle(key, false);
        assert!(claim_automatic(key));
        settle(key, true);
        assert!(!claim_automatic(key));
        invalidate(key);
    }
}
