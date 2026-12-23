//! Background thread that persists telemetry and refreshes the sensor tray icons.
//!
//! The recorder samples only while the monitor switch is on. Switching it off ends the current
//! cycle at once: no sampling, no new rows and no external sensor commands until it is
//! switched on again. Stored history is kept until it expires.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::clock::{ClockReference, boot_id, uptime as since_boot};
use super::{SystemMetricsSnapshot, SystemMonitorState, SystemMonitorStorage, storage::now_ms};

const RECORD_INTERVAL: Duration = Duration::from_secs(5);

/// Advances the retention clock by the time elapsed since the last tick, never past the wall
/// clock.
///
/// Retention must not follow the wall clock: a forward step (manual change, bad RTC, NTP
/// correction) would otherwise age out the whole history at once. Rows are still stamped with
/// wall time; only the expiry decision uses this clock. A backward step is followed at once:
/// otherwise the rows stamped after it would look expired and be deleted as they arrive.
pub fn advance_retention_clock(retention_ms: i64, elapsed: Duration, wall_ms: i64) -> i64 {
    retention_ms
        .saturating_add(i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .min(wall_ms)
}

#[derive(Debug, Clone, Copy)]
struct ControlState {
    enabled: bool,
    /// Bumped on every change, so a waiting recorder wakes even when the switch flips back.
    generation: u64,
}

/// The monitor switch as the recorder sees it. Commands change it; the recorder thread waits on it.
#[derive(Debug)]
pub struct RecorderControl {
    state: Mutex<ControlState>,
    changed: Condvar,
}

impl RecorderControl {
    pub fn new(enabled: bool) -> Self {
        Self {
            state: Mutex::new(ControlState {
                enabled,
                generation: 0,
            }),
            changed: Condvar::new(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.lock().enabled
    }

    /// Changes the switch and wakes the recorder at once.
    pub fn set_enabled(&self, enabled: bool) {
        let mut state = self.lock();
        if state.enabled != enabled {
            state.enabled = enabled;
            state.generation = state.generation.wrapping_add(1);
            self.changed.notify_all();
        }
    }

    fn lock(&self) -> MutexGuard<'_, ControlState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits up to `limit` for the switch to be on. Returns whether it is.
    fn wait_until_enabled(&self, limit: Duration) -> bool {
        let state = self.lock();
        let (state, _) = self
            .changed
            .wait_timeout_while(state, limit, |current| !current.enabled)
            .unwrap_or_else(PoisonError::into_inner);
        state.enabled
    }

    /// Waits up to `interval` for the next cycle. Returns `false` as soon as the switch is off.
    fn wait_for_cycle(&self, interval: Duration) -> bool {
        let state = self.lock();
        if !state.enabled {
            return false;
        }
        let generation = state.generation;
        let (state, _) = self
            .changed
            .wait_timeout_while(state, interval, |current| current.generation == generation)
            .unwrap_or_else(PoisonError::into_inner);
        state.enabled
    }
}

/// Retention clock plus the boot-time baseline used to advance it.
pub(super) struct RetentionClock {
    pub(super) retention_ms: i64,
    last_boot: Option<Duration>,
    last_tick: Instant,
}

impl RetentionClock {
    pub(super) fn start(clock_ms: i64) -> Self {
        Self {
            retention_ms: clock_ms,
            last_boot: since_boot(),
            last_tick: Instant::now(),
        }
    }

    /// Saves the clock so the next start can tell whether the wall clock is trustworthy.
    fn save_reference(&self, storage: &SystemMonitorStorage) {
        let (Some(uptime), Some(boot_id)) = (self.last_boot, boot_id()) else {
            return;
        };
        let reference = ClockReference {
            clock_ms: self.retention_ms,
            uptime_ms: i64::try_from(uptime.as_millis()).unwrap_or(i64::MAX),
            boot_id,
        };
        if let Err(err) = storage.record_clock_reference(&reference) {
            eprintln!("failed to save system monitor clock reference: {err}");
        }
    }

    /// Time spent with the switch off counts too, so retention keeps following real time.
    pub(super) fn advance(&mut self, wall_ms: i64) {
        let boot = since_boot();
        let elapsed = match (boot, self.last_boot) {
            (Some(boot), Some(last)) => boot.saturating_sub(last),
            _ => self.last_tick.elapsed(),
        };
        self.retention_ms = advance_retention_clock(self.retention_ms, elapsed, wall_ms);
        self.last_tick = Instant::now();
        self.last_boot = boot;
    }
}

/// Cycles between two retention passes.
const PRUNE_EVERY: u32 = 60;

/// Deletes expired samples and saves the clock reference.
fn expire(storage: &SystemMonitorStorage, clock: &RetentionClock) {
    if let Err(err) = storage.prune_expired(clock.retention_ms) {
        eprintln!("failed to prune expired system monitor samples: {err}");
    }
    clock.save_reference(storage);
}

/// Starts the recorder thread. It runs for the life of the process and follows `control`.
pub fn spawn(storage: Arc<SystemMonitorStorage>, control: Arc<RecorderControl>) {
    super::summary::spawn(Arc::clone(&storage));
    let _ = std::thread::Builder::new()
        .name("system-monitor-recorder".into())
        .spawn(move || {
            // Private delta state: every persisted row covers one full interval.
            let state = SystemMonitorState::default();
            run(
                &storage,
                &control,
                RECORD_INTERVAL,
                || state.snapshot(),
                crate::tray::notify_system_monitor_snapshot,
            );
        });
}

/// Records one row per `interval` while the switch is on.
///
/// `sample` and `notify` are injected so tests can count samples without touching sensors or the
/// tray. Each time sampling resumes, the delta counters are primed first, so the first persisted
/// row covers one full interval rather than the whole paused period.
fn run(
    storage: &SystemMonitorStorage,
    control: &RecorderControl,
    interval: Duration,
    mut sample: impl FnMut() -> SystemMetricsSnapshot,
    notify: impl Fn(&SystemMetricsSnapshot),
) {
    let mut clock = RetentionClock::start(storage.trusted_clock_ms(now_ms()));
    let mut sample_counter: u32 = 0;
    loop {
        if !control.is_enabled() {
            // Icons show no reading while off; they must not freeze on the last one.
            notify(&SystemMetricsSnapshot::default());
            // Stored history keeps expiring while the switch is off.
            loop {
                clock.advance(now_ms());
                expire(storage, &clock);
                if control.wait_until_enabled(interval.saturating_mul(PRUNE_EVERY)) {
                    break;
                }
            }
        }
        clock.advance(now_ms());
        notify(&sample());
        while control.wait_for_cycle(interval) {
            let now = now_ms();
            clock.advance(now);
            let snapshot = sample();
            // The switch may have been turned off while the sensors were read. Nothing is
            // shown or written after that, and the outer loop waits for the switch.
            if !control.is_enabled() {
                break;
            }
            notify(&snapshot);
            if let Err(err) = storage.insert_snapshot(now, &snapshot) {
                eprintln!("failed to record system monitor sample: {err}");
            }
            sample_counter = sample_counter.wrapping_add(1);
            if sample_counter.is_multiple_of(PRUNE_EVERY) {
                expire(storage, &clock);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn retention_clock_advances_by_elapsed_time_only_so_a_wall_clock_jump_cannot_expire_history() {
        let week_ahead = 1_000 + 8 * 86_400_000;
        assert_eq!(
            advance_retention_clock(1_000, Duration::from_secs(5), week_ahead),
            6_000
        );
        assert_eq!(
            advance_retention_clock(1_000, Duration::ZERO, week_ahead),
            1_000
        );
    }

    #[test]
    fn retention_clock_follows_a_backward_wall_clock_step() {
        let corrected = 2_000;
        assert_eq!(
            advance_retention_clock(700_000_000, Duration::from_secs(5), corrected),
            corrected
        );
    }

    fn wait_for(condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !condition() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn start_recorder(
        storage: Arc<SystemMonitorStorage>,
        control: Arc<RecorderControl>,
        samples: Arc<AtomicUsize>,
    ) {
        std::thread::spawn(move || {
            run(
                &storage,
                &control,
                Duration::from_millis(5),
                || {
                    samples.fetch_add(1, Ordering::SeqCst);
                    SystemMetricsSnapshot::default()
                },
                |_| {},
            );
        });
    }

    #[test]
    fn no_samples_or_rows_are_taken_while_the_switch_is_off() {
        let storage = Arc::new(SystemMonitorStorage::open_in_memory().unwrap());
        let control = Arc::new(RecorderControl::new(false));
        let samples = Arc::new(AtomicUsize::new(0));
        start_recorder(
            Arc::clone(&storage),
            Arc::clone(&control),
            Arc::clone(&samples),
        );

        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(samples.load(Ordering::SeqCst), 0);
        assert_eq!(storage.storage_info().unwrap().sample_count, 0);
    }

    #[test]
    fn switching_on_resumes_sampling_and_switching_off_stops_it_at_once() {
        let storage = Arc::new(SystemMonitorStorage::open_in_memory().unwrap());
        let control = Arc::new(RecorderControl::new(false));
        let samples = Arc::new(AtomicUsize::new(0));
        start_recorder(
            Arc::clone(&storage),
            Arc::clone(&control),
            Arc::clone(&samples),
        );

        control.set_enabled(true);
        wait_for(|| storage.storage_info().unwrap().sample_count >= 2);
        assert!(storage.storage_info().unwrap().sample_count >= 2);

        control.set_enabled(false);
        std::thread::sleep(Duration::from_millis(50));
        let stopped_samples = samples.load(Ordering::SeqCst);
        let stopped_rows = storage.storage_info().unwrap().sample_count;
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(samples.load(Ordering::SeqCst), stopped_samples);
        assert_eq!(storage.storage_info().unwrap().sample_count, stopped_rows);
    }

    #[test]
    fn a_switch_turned_off_during_a_sample_writes_nothing() {
        let storage = Arc::new(SystemMonitorStorage::open_in_memory().unwrap());
        let control = Arc::new(RecorderControl::new(true));
        let samples = Arc::new(AtomicUsize::new(0));
        let sensor_control = Arc::clone(&control);
        let sensor_samples = Arc::clone(&samples);
        let run_storage = Arc::clone(&storage);
        let run_control = Arc::clone(&control);
        std::thread::spawn(move || {
            run(
                &run_storage,
                &run_control,
                Duration::from_millis(5),
                || {
                    // Stands in for a slow sensor read that overlaps with the switch going off.
                    if sensor_samples.fetch_add(1, Ordering::SeqCst) == 0 {
                        sensor_control.set_enabled(false);
                    }
                    SystemMetricsSnapshot::default()
                },
                |_| {},
            );
        });

        wait_for(|| samples.load(Ordering::SeqCst) >= 1);
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(samples.load(Ordering::SeqCst), 1);
        assert_eq!(storage.storage_info().unwrap().sample_count, 0);
    }

    #[test]
    fn history_recorded_before_switching_off_is_kept() {
        let storage = Arc::new(SystemMonitorStorage::open_in_memory().unwrap());
        let control = Arc::new(RecorderControl::new(true));
        let samples = Arc::new(AtomicUsize::new(0));
        start_recorder(
            Arc::clone(&storage),
            Arc::clone(&control),
            Arc::clone(&samples),
        );

        wait_for(|| storage.storage_info().unwrap().sample_count >= 1);
        control.set_enabled(false);
        std::thread::sleep(Duration::from_millis(30));
        assert!(storage.storage_info().unwrap().sample_count >= 1);
    }

    #[test]
    fn expired_history_is_pruned_while_the_switch_stays_off() {
        let storage = Arc::new(SystemMonitorStorage::open_in_memory().unwrap());
        let control = Arc::new(RecorderControl::new(false));
        start_recorder(
            Arc::clone(&storage),
            Arc::clone(&control),
            Arc::new(AtomicUsize::new(0)),
        );
        // After the first pass, so that only a periodic one can remove it.
        std::thread::sleep(Duration::from_millis(30));
        storage
            .insert_snapshot(now_ms() - 8 * 86_400_000, &SystemMetricsSnapshot::default())
            .unwrap();

        wait_for(|| storage.storage_info().unwrap().sample_count == 0);
        assert_eq!(storage.storage_info().unwrap().sample_count, 0);
    }
}
