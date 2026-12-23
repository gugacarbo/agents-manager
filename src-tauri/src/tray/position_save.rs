//! Debounced write that can still be flushed when the process exits before the delay ends.

use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(super) struct Debounced {
    /// Held while writing, so a flush waits for a write already in progress.
    state: Mutex<State>,
}

struct State {
    /// When the pending save is due; `None` when nothing is waiting.
    due: Option<Instant>,
    /// Whether a thread is already waiting for `due`.
    waiting: bool,
    #[cfg(test)]
    threads_started: u32,
}

impl Debounced {
    pub(super) const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                due: None,
                waiting: false,
                #[cfg(test)]
                threads_started: 0,
            }),
        }
    }

    /// Runs `save` once no further call has arrived for `delay`. One thread serves a whole burst
    /// of calls: each call only pushes the due time forward.
    pub(super) fn schedule(&'static self, delay: Duration, save: fn()) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.due = Some(Instant::now() + delay);
        if state.waiting {
            return;
        }
        state.waiting = std::thread::Builder::new()
            .name("tray-position-save".to_owned())
            .spawn(move || self.wait_and_save(save))
            .is_ok();
        #[cfg(test)]
        {
            state.threads_started += 1;
        }
    }

    fn wait_and_save(&self, save: fn()) {
        loop {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            let remaining = state
                .due
                .map(|due| due.saturating_duration_since(Instant::now()));
            match remaining {
                Some(remaining) if !remaining.is_zero() => {
                    drop(state);
                    std::thread::sleep(remaining);
                }
                _ => {
                    state.waiting = false;
                    if state.due.take().is_some() {
                        save();
                    }
                    return;
                }
            }
        }
    }

    /// Runs `save` now if a scheduled one has not happened yet.
    pub(super) fn flush(&self, save: impl FnOnce()) {
        if let Ok(mut state) = self.state.lock()
            && state.due.take().is_some()
        {
            save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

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

    #[test]
    fn a_burst_of_calls_uses_one_thread_and_saves_once() {
        static DEBOUNCED: Debounced = Debounced::new();
        static SAVES: AtomicU64 = AtomicU64::new(0);
        fn save() {
            SAVES.fetch_add(1, Ordering::SeqCst);
        }
        for _ in 0..100 {
            DEBOUNCED.schedule(Duration::from_millis(200), save);
        }
        let threads = DEBOUNCED.state.lock().map(|state| state.threads_started);
        assert_eq!(threads.ok(), Some(1));
        let deadline = Instant::now() + Duration::from_secs(5);
        while SAVES.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(SAVES.load(Ordering::SeqCst), 1);
    }
}
