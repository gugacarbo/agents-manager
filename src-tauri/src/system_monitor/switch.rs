//! The persisted on/off switch of the system monitor, read at startup and changed by commands.

use super::SystemMonitorStorage;
use super::recorder::RecorderControl;

/// Used until the switch is saved for the first time: a new installation starts with the monitor on.
pub const DEFAULT_ENABLED: bool = true;

/// Returns the switch value saved in the database, or the default when none is saved or it cannot
/// be read. Called before any window opens, so the recorder starts in the right state.
pub fn initial_enabled(storage: &SystemMonitorStorage) -> bool {
    match storage.monitor_enabled() {
        Ok(saved) => saved.unwrap_or(DEFAULT_ENABLED),
        Err(err) => {
            eprintln!("system monitor switch could not be read ({err}); using the default");
            DEFAULT_ENABLED
        }
    }
}

/// Live reading for the UI. While the switch is off it returns an empty snapshot and does not
/// sample, so nothing reads sensors or `nvidia-smi` in the background of a switched-off monitor.
pub fn live_snapshot(
    control: &RecorderControl,
    sample: impl FnOnce() -> super::SystemMetricsSnapshot,
) -> super::SystemMetricsSnapshot {
    if control.is_enabled() {
        sample()
    } else {
        super::SystemMetricsSnapshot::default()
    }
}

/// Saves the switch first and changes the recorder only after the save succeeded. On failure the
/// recorder keeps its previous state and the error is returned.
pub fn set_enabled(
    storage: &SystemMonitorStorage,
    control: &RecorderControl,
    enabled: bool,
) -> Result<(), String> {
    storage.set_monitor_enabled(enabled)?;
    control.set_enabled(enabled);
    Ok(())
}

/// Applies the value the UI kept in localStorage before the switch moved to the backend. A value
/// saved earlier wins, so the migration can run more than once without overriding a choice.
/// Returns the value in effect.
pub fn adopt_legacy_enabled(
    storage: &SystemMonitorStorage,
    control: &RecorderControl,
    enabled: bool,
) -> Result<bool, String> {
    let effective = storage.adopt_monitor_enabled(enabled)?;
    control.set_enabled(effective);
    Ok(effective)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_new_installation_starts_with_the_monitor_on() {
        let storage = SystemMonitorStorage::open_in_memory().unwrap();
        assert!(initial_enabled(&storage));
    }

    #[test]
    fn a_saved_switch_is_known_at_startup_after_a_restart() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("system-monitor.db");
        let control = RecorderControl::new(true);
        {
            let storage = SystemMonitorStorage::open(&path).unwrap();
            set_enabled(&storage, &control, false).unwrap();
        }

        let reopened = SystemMonitorStorage::open(&path).unwrap();
        assert!(!initial_enabled(&reopened));
    }

    #[test]
    fn a_live_reading_while_off_does_not_sample() {
        let control = RecorderControl::new(false);
        let mut sampled = false;
        let reading = live_snapshot(&control, || {
            sampled = true;
            super::super::SystemMetricsSnapshot::default()
        });
        assert!(!sampled);
        assert_eq!(reading, super::super::SystemMetricsSnapshot::default());

        control.set_enabled(true);
        let mut sampled_when_on = false;
        live_snapshot(&control, || {
            sampled_when_on = true;
            super::super::SystemMetricsSnapshot::default()
        });
        assert!(sampled_when_on);
    }

    #[test]
    fn a_failed_save_leaves_the_recorder_in_its_previous_state() {
        let storage = SystemMonitorStorage::unavailable();
        let control = RecorderControl::new(true);

        assert!(set_enabled(&storage, &control, false).is_err());
        assert!(control.is_enabled());
    }

    #[test]
    fn switching_applies_the_new_value_to_the_recorder() {
        let storage = SystemMonitorStorage::open_in_memory().unwrap();
        let control = RecorderControl::new(true);

        set_enabled(&storage, &control, false).unwrap();
        assert!(!control.is_enabled());
        set_enabled(&storage, &control, true).unwrap();
        assert!(control.is_enabled());
    }

    #[test]
    fn migration_applies_the_legacy_value_when_nothing_is_saved_yet() {
        let storage = SystemMonitorStorage::open_in_memory().unwrap();
        let control = RecorderControl::new(true);

        assert!(!adopt_legacy_enabled(&storage, &control, false).unwrap());
        assert!(!control.is_enabled());
        assert!(!initial_enabled(&storage));
    }

    #[test]
    fn migration_keeps_a_value_saved_before_and_does_not_repeat_over_it() {
        let storage = SystemMonitorStorage::open_in_memory().unwrap();
        let control = RecorderControl::new(true);
        set_enabled(&storage, &control, true).unwrap();
        set_enabled(&storage, &control, false).unwrap();

        assert!(!adopt_legacy_enabled(&storage, &control, true).unwrap());
        assert!(!control.is_enabled());
    }
}
