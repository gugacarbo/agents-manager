//! Shared freshness window for quota refreshes.
//!
//! The main window and the tray menu run independent TanStack Query clients,
//! so the same automatic refresh can arrive twice within seconds. One caller
//! fetches; the others wait for it and reuse the snapshot it saved, as does
//! anyone asking again while a successful check is still fresh.

use std::{
    collections::{HashMap, HashSet},
    sync::{Condvar, Mutex, OnceLock},
    time::{Duration, Instant},
};

/// How long a successful refresh stays reusable for automatic callers.
pub(crate) const QUOTA_FRESH_TTL: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Checks {
    successful: HashMap<String, Instant>,
    running: HashSet<String>,
}

impl Checks {
    fn is_fresh(&self, key: &str) -> bool {
        self.successful
            .get(key)
            .is_some_and(|checked_at| checked_at.elapsed() < QUOTA_FRESH_TTL)
    }
}

fn checks() -> &'static (Mutex<Checks>, Condvar) {
    static CHECKS: OnceLock<(Mutex<Checks>, Condvar)> = OnceLock::new();
    CHECKS.get_or_init(Default::default)
}

/// Returns `true` when `key` was successfully refreshed within the TTL.
#[cfg(test)]
pub(crate) fn is_fresh(key: &str) -> bool {
    checks().0.lock().is_ok_and(|checks| checks.is_fresh(key))
}

/// Records that `key` was just refreshed successfully.
pub(crate) fn record_success(key: &str) {
    if let Ok(mut checks) = checks().0.lock() {
        checks.successful.insert(key.to_owned(), Instant::now());
    }
}

/// Reserves `key` for an automatic refresh, to be ended by [`settle`].
///
/// Returns `false` when the saved snapshot answers the request: either a
/// recent success covers it, or another automatic refresh was running and
/// this call waited for it to finish, successfully or not.
pub(crate) fn claim_automatic(key: &str) -> bool {
    let (lock, finished) = checks();
    let Ok(mut checks) = lock.lock() else {
        return true;
    };
    if checks.running.contains(key) {
        let _done = finished.wait_while(checks, |checks| checks.running.contains(key));
        return false;
    }
    if checks.is_fresh(key) {
        return false;
    }
    checks.running.insert(key.to_owned());
    true
}

/// Ends a refresh of `key`: a success opens the freshness window, a failure
/// leaves the next automatic caller free to retry.
pub(crate) fn settle(key: &str, succeeded: bool) {
    let (lock, finished) = checks();
    if let Ok(mut checks) = lock.lock() {
        checks.running.remove(key);
        if succeeded {
            checks.successful.insert(key.to_owned(), Instant::now());
        } else {
            checks.successful.remove(key);
        }
        finished.notify_all();
    }
}

/// Forgets `key`, e.g. when its account or credential changes.
pub(crate) fn invalidate(key: &str) {
    if let Ok(mut checks) = checks().0.lock() {
        checks.successful.remove(key);
    }
}

/// Ends the claim even when the fetch panics, so no waiter is left behind.
struct Claim<'a>(&'a str);

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        settle(self.0, false);
    }
}

/// Runs one quota refresh of `key`. An automatic call (`force` unset) answers
/// with `cached` when [`claim_automatic`] says so; a manual one always fetches.
pub(crate) fn refresh<T>(
    key: &str,
    force: bool,
    cached: impl FnOnce() -> Result<T, String>,
    fetch: impl FnOnce() -> Result<T, String>,
    succeeded: impl FnOnce(&T) -> bool,
) -> Result<T, String> {
    let claim = if force {
        None
    } else if claim_automatic(key) {
        Some(Claim(key))
    } else {
        return cached();
    };
    let result = fetch();
    let success = result.as_ref().is_ok_and(succeeded);
    if let Some(claim) = claim {
        // Settled here with the real outcome instead of on drop.
        std::mem::forget(claim);
        settle(key, success);
    } else if success {
        record_success(key);
    } else {
        invalidate(key);
    }
    result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::{sync::mpsc, thread};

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
        settle(key, false);
        assert!(claim_automatic(key));
        settle(key, true);
        assert!(!claim_automatic(key));
        invalidate(key);
    }

    #[test]
    fn automatic_callers_wait_for_the_running_refresh_and_get_its_result() {
        for (key, outcome) in [("test:wait-ok", true), ("test:wait-failed", false)] {
            let saved = &Mutex::new("old");
            let (entered_tx, entered_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel::<()>();
            let (second_tx, second_rx) = mpsc::channel();
            let read = move || Ok(*saved.lock().unwrap());
            thread::scope(|scope| {
                scope.spawn(move || {
                    let fetch = || {
                        entered_tx.send(()).unwrap();
                        release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                        *saved.lock().unwrap() = "new";
                        read()
                    };
                    refresh(key, false, read, fetch, |_| outcome)
                });
                entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                scope.spawn(move || {
                    let fetch = || Err("fetched twice".to_owned());
                    second_tx.send(refresh(key, false, read, fetch, |_| true))
                });
                // It must not answer with the old snapshot meanwhile.
                assert!(second_rx.recv_timeout(Duration::from_millis(100)).is_err());
                release_tx.send(()).unwrap();
                let second = second_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                assert_eq!(second, Ok("new"));
            });
            assert_eq!(is_fresh(key), outcome);
            invalidate(key);
        }
    }

    #[test]
    fn a_panicking_fetch_releases_the_claim() {
        let key = "test:panic";
        let result = std::panic::catch_unwind(|| {
            refresh::<()>(key, false, || Ok(()), || panic!("fetch"), |()| true)
        });
        assert!(result.is_err());
        assert!(claim_automatic(key));
        settle(key, false);
    }
}
