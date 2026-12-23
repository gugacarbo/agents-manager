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

#[test]
fn a_slow_sample_is_reused_from_the_moment_it_is_ready() {
    let state = SystemMonitorState::default();
    let start = Instant::now();
    let mut samples = 0;
    state.read_at(start, || {
        samples += 1;
        std::thread::sleep(Duration::from_millis(100));
        SystemMetricsSnapshot::default()
    });
    state.read_at(start + Duration::from_millis(950), || {
        samples += 1;
        SystemMetricsSnapshot::default()
    });
    assert_eq!(samples, 1);
}

#[cfg(target_os = "linux")]
#[test]
fn a_hanging_sensor_command_is_abandoned_after_the_timeout() {
    let mut command = std::process::Command::new("sleep");
    command.arg("30");
    let started = Instant::now();
    let output = super::linux_sensors::Probe::new().output(
        command,
        Duration::from_millis(100),
        Duration::ZERO,
    );
    assert!(output.is_none());
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[cfg(target_os = "linux")]
#[test]
fn a_command_that_timed_out_is_not_started_again_right_away() {
    let probe = super::linux_sensors::Probe::new();
    let echo = || {
        let mut command = std::process::Command::new("echo");
        command.arg("ok");
        command
    };
    let timeout = Duration::from_secs(2);
    assert!(probe.output(echo(), timeout, Duration::ZERO).is_some());

    let mut hanging = std::process::Command::new("sleep");
    hanging.arg("30");
    let retry_after = Duration::from_secs(60);
    assert!(
        probe
            .output(hanging, Duration::from_millis(100), retry_after)
            .is_none()
    );
    assert!(probe.output(echo(), timeout, retry_after).is_none());
}
