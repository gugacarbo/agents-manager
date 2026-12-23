use std::time::{Duration, Instant};

use super::{SystemMetricsSnapshot, SystemMonitorState};

#[test]
fn concurrent_readers_share_one_sample_until_it_is_stale() {
    let state = SystemMonitorState::default();
    let start = Instant::now();
    let mut samples = 0;
    for offset_ms in [0, 5, 899, 1000] {
        state.read_at(start + Duration::from_millis(offset_ms), || {
            samples += 1;
            SystemMetricsSnapshot::default()
        });
    }
    assert_eq!(samples, 2);
}

#[cfg(target_os = "linux")]
#[test]
fn a_hanging_sensor_command_is_abandoned_after_the_timeout() {
    let mut command = std::process::Command::new("sleep");
    command.arg("30");
    let started = Instant::now();
    let output = super::linux_sensors::output_within(command, Duration::from_millis(100));
    assert!(output.is_none());
    assert!(started.elapsed() < Duration::from_secs(5));
}
