//! Locks that order the work on Meta accounts without holding the registry lock
//! across the keyring, which may wait minutes for the user.
//!
//! Acquire in this order: `refresh` or `ADDITIONS`, then `credentials`, then
//! the registry lock.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

type PerAccount = OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>>;

/// Held while an account is added or signed in, so two of them cannot both
/// decide that the same account is new.
pub(super) static ADDITIONS: Mutex<()> = Mutex::new(());

/// Held by one refresh of an account at a time: a second renewal would spend a
/// refresh token the first one is still saving.
pub(super) fn refresh(account_id: &str) -> Arc<Mutex<()>> {
    static LOCKS: PerAccount = OnceLock::new();
    of(&LOCKS, account_id)
}

/// Held while the stored credentials of an account, and what is recorded about
/// them, are read for renewal or changed.
pub(super) fn credentials(account_id: &str) -> Arc<Mutex<()>> {
    static LOCKS: PerAccount = OnceLock::new();
    of(&LOCKS, account_id)
}

/// The locks guard no data, so a poisoned one is still usable.
pub(super) fn hold(lock: &Mutex<()>) -> MutexGuard<'_, ()> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

fn of(locks: &PerAccount, account_id: &str) -> Arc<Mutex<()>> {
    let mut locks = locks
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Arc::clone(locks.entry(account_id.to_owned()).or_default())
}
