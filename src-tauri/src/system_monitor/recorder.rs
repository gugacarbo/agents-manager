//! Background thread that persists telemetry and refreshes the sensor tray icons.

use std::sync::Arc;
use std::time::Duration;

use super::{SystemMonitorState, SystemMonitorStorage, storage::now_ms};

const RECORD_INTERVAL: Duration = Duration::from_secs(5);

pub fn spawn(storage: Arc<SystemMonitorStorage>) {
    let _ = std::thread::Builder::new()
        .name("system-monitor-recorder".into())
        .spawn(move || {
            // Private delta state: every persisted row covers one full interval.
            let state = SystemMonitorState::default();
            // Prime delta counters before the first persisted interval.
            crate::tray::notify_system_monitor_snapshot(&state.snapshot());
            let mut sample_counter: u32 = 0;
            loop {
                std::thread::sleep(RECORD_INTERVAL);
                let now = now_ms();
                let snapshot = state.snapshot();
                crate::tray::notify_system_monitor_snapshot(&snapshot);
                if let Err(err) = storage.insert_snapshot(now, &snapshot) {
                    eprintln!("failed to record system monitor sample: {err}");
                }
                sample_counter = sample_counter.wrapping_add(1);
                if sample_counter.is_multiple_of(60)
                    && let Err(err) = storage.prune_expired(now)
                {
                    eprintln!("failed to prune expired system monitor samples: {err}");
                }
            }
        });
}
