//! Locked read-modify-write access to a provider account registry.
//!
//! The guard never leaves these methods, so a caller cannot re-enter the lock
//! or write back a registry copy loaded before slow work.

use std::sync::{Mutex, MutexGuard};

pub(crate) struct AccountStore<'a, T> {
    pub lock: &'a Mutex<()>,
    pub load: &'a dyn Fn() -> Result<T, String>,
    pub save: &'a dyn Fn(&T) -> Result<(), String>,
}

impl<T> AccountStore<'_, T> {
    fn guard(&self) -> Result<MutexGuard<'_, ()>, String> {
        self.lock
            .lock()
            .map_err(|_| "The account store is unavailable.".to_owned())
    }

    pub(crate) fn read(&self) -> Result<T, String> {
        let _guard = self.guard()?;
        (self.load)()
    }

    /// Applies `change` to a freshly loaded registry and saves it only when
    /// `change` succeeds. `change` must not access the same store.
    pub(crate) fn update<R>(
        &self,
        change: impl FnOnce(&mut T) -> Result<R, String>,
    ) -> Result<R, String> {
        let _guard = self.guard()?;
        let mut registry = (self.load)()?;
        let result = change(&mut registry)?;
        (self.save)(&registry)?;
        Ok(result)
    }
}
