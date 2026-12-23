//! The persisted on/off switch of the system monitor. It is stored in `preferences.json` (see
//! `preferences_file.rs`), not in the history database. A damaged or in-memory history therefore
//! cannot switch collection on again.

use std::path::Path;

use super::recorder::RecorderControl;
use crate::preferences_file;

/// Used until the switch is saved for the first time: a new installation starts with the monitor on.
pub const DEFAULT_ENABLED: bool = true;

/// Returns the switch value saved in the preferences file at `path`, or the default when none is
/// saved or the file cannot be read. Called before any window opens, so the recorder starts in
/// the right state.
pub fn initial_enabled(path: &Path) -> bool {
    match preferences_file::monitor_enabled(path) {
        Ok(saved) => saved.unwrap_or(DEFAULT_ENABLED),
        Err(err) => {
            eprintln!("system monitor switch could not be read ({err}); using the default");
            DEFAULT_ENABLED
        }
    }
}

/// `initial_enabled` for the app's own preferences file.
pub fn initial_enabled_at_startup() -> bool {
    match crate::commands::preferences_path() {
        Ok(path) => initial_enabled(&path),
        Err(err) => {
            eprintln!("system monitor switch could not be read ({err}); using the default");
            DEFAULT_ENABLED
        }
    }
}

/// Saves the switch first and changes the recorder only after the save succeeded. On failure the
/// recorder keeps its previous state and the error is returned.
pub fn set_enabled(path: &Path, control: &RecorderControl, enabled: bool) -> Result<(), String> {
    preferences_file::set_monitor_enabled(path, enabled).map_err(|err| err.to_string())?;
    control.set_enabled(enabled);
    Ok(())
}

/// Applies the value the UI kept in localStorage before the switch moved to the backend. A value
/// saved earlier wins, so the migration can run more than once without overriding a choice.
/// Returns the value in effect.
pub fn adopt_legacy_enabled(
    path: &Path,
    control: &RecorderControl,
    enabled: bool,
) -> Result<bool, String> {
    let effective =
        preferences_file::adopt_monitor_enabled(path, enabled).map_err(|err| err.to_string())?;
    control.set_enabled(effective);
    Ok(effective)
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::system_monitor::SystemMonitorStorage;
    use crate::system_monitor::recovery::open_or_recover;

    fn damage(path: &Path) {
        std::fs::write(path, vec![b'x'; 4096]).unwrap();
    }

    #[test]
    fn a_new_installation_starts_with_the_monitor_on() {
        let temp = tempfile::tempdir().unwrap();
        assert!(initial_enabled(&temp.path().join("preferences.json")));
    }

    #[test]
    fn a_saved_switch_is_known_at_startup_after_a_restart() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        let control = RecorderControl::new(true);
        set_enabled(&path, &control, false).unwrap();

        assert!(!initial_enabled(&path));
    }

    #[test]
    fn off_stays_off_after_the_history_database_is_moved_aside_and_a_restart() {
        let temp = tempfile::tempdir().unwrap();
        let prefs = temp.path().join("preferences.json");
        let db = temp.path().join("system-monitor.db");
        let control = RecorderControl::new(true);
        set_enabled(&prefs, &control, false).unwrap();

        damage(&db);
        drop(open_or_recover(&db).expect("the damaged history is moved aside"));
        assert!(std::fs::read_dir(temp.path()).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".corrupt-")
        }));

        assert!(!initial_enabled(&prefs));
    }

    #[test]
    fn off_stays_off_when_the_history_is_in_memory_and_after_a_restart() {
        let temp = tempfile::tempdir().unwrap();
        let prefs = temp.path().join("preferences.json");
        let control = RecorderControl::new(true);
        let in_memory = SystemMonitorStorage::open_in_memory().unwrap();
        assert!(!in_memory.is_persistent());
        set_enabled(&prefs, &control, false).unwrap();
        drop(in_memory);

        // The restart opens no history at all; the switch comes from the preferences file.
        assert!(!initial_enabled(&prefs));
    }

    #[test]
    fn a_failed_save_leaves_the_recorder_in_its_previous_state() {
        let temp = tempfile::tempdir().unwrap();
        // A regular file in place of the directory makes the save fail.
        let blocker = temp.path().join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let control = RecorderControl::new(true);

        assert!(set_enabled(&blocker.join("preferences.json"), &control, false).is_err());
        assert!(control.is_enabled());
    }

    #[test]
    fn switching_applies_the_new_value_to_the_recorder() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        let control = RecorderControl::new(true);

        set_enabled(&path, &control, false).unwrap();
        assert!(!control.is_enabled());
        set_enabled(&path, &control, true).unwrap();
        assert!(control.is_enabled());
    }

    #[test]
    fn migration_applies_the_legacy_value_when_nothing_is_saved_yet() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        let control = RecorderControl::new(true);

        assert!(!adopt_legacy_enabled(&path, &control, false).unwrap());
        assert!(!control.is_enabled());
        assert!(!initial_enabled(&path));
    }

    #[test]
    fn migration_keeps_a_value_saved_before_and_does_not_repeat_over_it() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        let control = RecorderControl::new(true);
        set_enabled(&path, &control, true).unwrap();
        set_enabled(&path, &control, false).unwrap();

        assert!(!adopt_legacy_enabled(&path, &control, true).unwrap());
        assert!(!control.is_enabled());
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
}
