//! Background thread that persists telemetry and refreshes the sensor tray icons.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{SystemMonitorState, SystemMonitorStorage, storage::now_ms};

const RECORD_INTERVAL: Duration = Duration::from_secs(5);

/// Advances the retention clock by the monotonic time elapsed since the last tick.
///
/// Retention must not follow the wall clock: a forward step (manual change, bad RTC, NTP
/// correction) would otherwise age out the whole history at once. Rows are still stamped with
/// wall time; only the expiry decision uses this clock.
pub fn advance_retention_clock(retention_ms: i64, elapsed: Duration) -> i64 {
    retention_ms.saturating_add(i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
}

pub fn spawn(storage: Arc<SystemMonitorStorage>) {
    let _ = std::thread::Builder::new()
        .name("system-monitor-recorder".into())
        .spawn(move || {
            // Private delta state: every persisted row covers one full interval.
            let state = SystemMonitorState::default();
            // Prime delta counters before the first persisted interval.
            crate::tray::notify_system_monitor_snapshot(&state.snapshot());
            let mut sample_counter: u32 = 0;
            let mut retention_clock_ms = now_ms();
            let mut last_tick = Instant::now();
            loop {
                std::thread::sleep(RECORD_INTERVAL);
                let now = now_ms();
                retention_clock_ms =
                    advance_retention_clock(retention_clock_ms, last_tick.elapsed());
                last_tick = Instant::now();
                let snapshot = state.snapshot();
                crate::tray::notify_system_monitor_snapshot(&snapshot);
                if let Err(err) = storage.insert_snapshot(now, &snapshot) {
                    eprintln!("failed to record system monitor sample: {err}");
                }
                sample_counter = sample_counter.wrapping_add(1);
                if sample_counter.is_multiple_of(60)
                    && let Err(err) = storage.prune_expired(retention_clock_ms)
                {
                    eprintln!("failed to prune expired system monitor samples: {err}");
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retention_clock_advances_by_elapsed_time_only_so_a_wall_clock_jump_cannot_expire_history() {
        assert_eq!(
            advance_retention_clock(1_000, Duration::from_secs(5)),
            6_000
        );
        assert_eq!(advance_retention_clock(1_000, Duration::ZERO), 1_000);
    }
}
