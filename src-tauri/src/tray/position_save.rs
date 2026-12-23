//! Debounced write that can still be flushed when the process exits before the delay ends.

use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

pub(super) struct Debounced {
    generation: AtomicU64,
    /// Held while writing, so a flush waits for a write already in progress.
    pending: Mutex<bool>,
}

impl Debounced {
    pub(super) const fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            pending: Mutex::new(false),
        }
    }

    /// Runs `save` once no further call has arrived for `delay`.
    pub(super) fn schedule(&'static self, delay: Duration, save: fn()) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = true;
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = std::thread::Builder::new()
            .name("tray-position-save".to_owned())
            .spawn(move || {
                std::thread::sleep(delay);
                if self.generation.load(Ordering::SeqCst) == generation {
                    self.flush(save);
                }
            });
    }

    /// Runs `save` now if a scheduled one has not happened yet.
    pub(super) fn flush(&self, save: impl FnOnce()) {
        if let Ok(mut pending) = self.pending.lock()
            && std::mem::take(&mut *pending)
        {
            save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flush_runs_a_save_still_waiting_for_its_delay_exactly_once() {
        static DEBOUNCED: Debounced = Debounced::new();
        static SAVES: AtomicU64 = AtomicU64::new(0);
        fn save() {
            SAVES.fetch_add(1, Ordering::SeqCst);
        }
        DEBOUNCED.schedule(Duration::from_secs(60), save);
        DEBOUNCED.flush(save);
        DEBOUNCED.flush(save);
        assert_eq!(SAVES.load(Ordering::SeqCst), 1);
    }
}
