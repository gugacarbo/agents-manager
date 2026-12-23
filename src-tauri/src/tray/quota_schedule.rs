//! Sleeps between quota sync ticks, waking early when the configured interval changes so a
//! new setting applies at once instead of after the old interval has run out.

use std::time::{Duration, Instant};

use tauri::Manager;

use crate::preferences_state::PreferencesState;

const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Returns the configured quota refresh interval in minutes, or `None` when disabled.
pub(super) fn configured_interval_mins<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Option<u32> {
    app.try_state::<PreferencesState>()?
        .quota_refresh_interval_mins()
}

/// Sleeps until `secs` have passed since `started`. Returns early when `is_closed` turns true or
/// when `current()` differs from `interval_mins`, the value this tick was scheduled with.
pub(super) fn sleep_until_next_tick(
    started: Instant,
    secs: u64,
    interval_mins: Option<u32>,
    current: impl Fn() -> Option<u32>,
    is_closed: impl Fn() -> bool,
) {
    let due = started + Duration::from_secs(secs);
    loop {
        let remaining = due.saturating_duration_since(Instant::now());
        if remaining.is_zero() || is_closed() {
            return;
        }
        std::thread::sleep(POLL_INTERVAL.min(remaining));
        if current() != interval_mins {
            return;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn a_changed_interval_wakes_the_sleep_before_the_old_one_expires() {
        let started = Instant::now();
        let current = Cell::new(Some(120));
        let polls = Cell::new(0_u32);
        let begin = Instant::now();

        sleep_until_next_tick(
            started,
            7_200,
            Some(120),
            || {
                polls.set(polls.get() + 1);
                current.set(Some(5));
                current.get()
            },
            || false,
        );

        assert!(begin.elapsed() < Duration::from_secs(10));
        assert_eq!(polls.get(), 1);
    }

    #[test]
    fn sleeps_out_the_full_interval_when_nothing_changes() {
        let started = Instant::now() - Duration::from_secs(60);
        let begin = Instant::now();
        sleep_until_next_tick(started, 62, Some(1), || Some(1), || false);
        assert!(begin.elapsed() < Duration::from_secs(5));
    }
}
