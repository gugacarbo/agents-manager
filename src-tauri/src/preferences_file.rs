//! Reads and writes the parts of `preferences.json` that `AppPreferences` does not own: the system
//! monitor switch, and any field this version does not know. Saves merge into the file instead of
//! replacing it, so those fields survive a save of the other preferences.

use std::path::Path;

use agents_manager_core::{
    domain::AppPreferences,
    error::CoreError,
    preferences::{normalize_tray_shortcut, write_atomic},
};
use serde_json::{Map, Value};

/// Key of the system monitor switch. Only the switch commands write it.
pub(crate) const SYSTEM_MONITOR_ENABLED_KEY: &str = "systemMonitorEnabled";

type Fields = Map<String, Value>;

/// The file as a JSON object. A missing file is empty. A file that is not a JSON object counts as
/// empty and is replaced by the next write, as a preferences save always did. Other read errors
/// are returned.
fn read_fields(path: &Path) -> Result<Fields, CoreError> {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(fields)) => Ok(fields),
            _ => Ok(Fields::new()),
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Fields::new()),
        Err(err) => Err(err.into()),
    }
}

fn write_fields(path: &Path, fields: Fields) -> Result<(), CoreError> {
    write_atomic(path, &serde_json::to_vec_pretty(&Value::Object(fields))?)
}

/// The saved switch, or `None` when it was never saved or the stored value is not a boolean.
pub(crate) fn monitor_enabled(path: &Path) -> Result<Option<bool>, CoreError> {
    Ok(read_fields(path)?
        .get(SYSTEM_MONITOR_ENABLED_KEY)
        .and_then(Value::as_bool))
}

/// Saves the switch, keeping every other field of the file.
pub(crate) fn set_monitor_enabled(path: &Path, enabled: bool) -> Result<(), CoreError> {
    let mut fields = read_fields(path)?;
    fields.insert(SYSTEM_MONITOR_ENABLED_KEY.to_owned(), Value::Bool(enabled));
    write_fields(path, fields)
}

/// Saves `enabled` only when no switch value exists yet, and returns the value in effect.
pub(crate) fn adopt_monitor_enabled(path: &Path, enabled: bool) -> Result<bool, CoreError> {
    match monitor_enabled(path)? {
        Some(saved) => Ok(saved),
        None => {
            set_monitor_enabled(path, enabled)?;
            Ok(enabled)
        }
    }
}

/// Saves the typed preferences. Fields the typed struct does not own, including the switch, are
/// kept as they are in the file.
pub(crate) fn save_preferences(
    path: &Path,
    mut preferences: AppPreferences,
) -> Result<AppPreferences, CoreError> {
    preferences.tray_shortcut = normalize_tray_shortcut(preferences.tray_shortcut.as_deref())?;
    preferences.normalize_quota_refresh_interval();
    let mut fields = read_fields(path)?;
    if let Value::Object(typed) = serde_json::to_value(&preferences)? {
        fields.extend(typed);
    }
    write_fields(path, fields)?;
    Ok(preferences)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn read_json(path: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn a_saved_switch_is_read_back_and_a_missing_file_has_none() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        assert_eq!(monitor_enabled(&path).unwrap(), None);

        set_monitor_enabled(&path, false).unwrap();
        assert_eq!(monitor_enabled(&path).unwrap(), Some(false));
    }

    #[test]
    fn saving_other_preferences_keeps_the_switch_and_unknown_fields() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        std::fs::write(
            &path,
            r#"{"minimizeToTray":true,"futureField":{"a":1},"systemMonitorEnabled":false}"#,
        )
        .unwrap();

        save_preferences(
            &path,
            AppPreferences {
                launch_on_startup: true,
                ..AppPreferences::default()
            },
        )
        .unwrap();

        assert_eq!(monitor_enabled(&path).unwrap(), Some(false));
        let saved = read_json(&path);
        assert_eq!(saved["futureField"], serde_json::json!({"a": 1}));
        assert_eq!(saved["launchOnStartup"], Value::Bool(true));
    }

    #[test]
    fn a_corrupt_file_is_replaced_by_the_next_save_as_before() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("preferences.json");
        std::fs::write(&path, b"not json").unwrap();

        save_preferences(&path, AppPreferences::default()).unwrap();

        assert!(read_json(&path).is_object());
    }

    #[test]
    fn adopting_applies_the_legacy_value_once_and_keeps_the_saved_one() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("preferences.json");

        assert!(!adopt_monitor_enabled(&path, false).unwrap());
        assert!(!adopt_monitor_enabled(&path, true).unwrap());
    }
}
