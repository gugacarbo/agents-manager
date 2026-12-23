use super::*;
use crate::preferences_state::PreferencesState;
use std::cell::RefCell;

fn prefs(
    tray_shortcut: Option<&str>,
    launch_on_startup: bool,
    minimize_to_tray: bool,
    quota_refresh_interval_mins: Option<u32>,
) -> AppPreferences {
    AppPreferences {
        minimize_to_tray,
        tray_shortcut: tray_shortcut.map(str::to_string),
        launch_on_startup,
        quota_refresh_interval_mins,
    }
}

fn assert_state_matches(state: &PreferencesState, expected: &AppPreferences) {
    assert_eq!(state.minimize_to_tray(), expected.minimize_to_tray);
    assert_eq!(state.tray_shortcut(), expected.tray_shortcut);
    assert_eq!(state.launch_on_startup(), expected.launch_on_startup);
    assert_eq!(
        state.quota_refresh_interval_mins(),
        expected.quota_refresh_interval_mins
    );
}

#[test]
fn rollback_first_save_removes_new_file_and_restores_previous_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    let previous = prefs(None, false, true, Some(3));
    let saved = prefs(Some("Ctrl+Shift+J"), true, false, Some(9));
    agents_manager_core::preferences::save_preferences(&path, saved.clone()).unwrap();

    let state = PreferencesState::new(previous.clone(), true);
    let state_snapshot = snapshot_preferences_state(&state);
    state.update(&saved);

    let shortcut_resyncs = RefCell::new(Vec::new());
    let autostart_resyncs = RefCell::new(Vec::new());
    rollback_failed_preferences_save(
        &path,
        &PreviousFileState::Absent,
        Some(&previous),
        &state_snapshot,
        &state,
        |shortcut| {
            shortcut_resyncs
                .borrow_mut()
                .push(shortcut.map(str::to_string));
            Ok(())
        },
        |enabled| {
            autostart_resyncs.borrow_mut().push(enabled);
            Ok(())
        },
    )
    .unwrap();

    assert!(!path.exists(), "first-save file must be removed");
    assert_state_matches(&state, &previous);
    assert_eq!(*shortcut_resyncs.borrow(), vec![None]);
    assert_eq!(*autostart_resyncs.borrow(), vec![false]);
}

#[test]
fn rollback_corrupt_previous_file_restores_snapshot_state_and_resyncs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    let corrupt_bytes = b"{not json";
    std::fs::write(&path, corrupt_bytes).unwrap();
    // A corrupt previous file parses to `None`, as in `set_app_preferences`.
    let previous = agents_manager_core::preferences::load_preferences(&path).ok();
    assert!(previous.is_none());

    let original = prefs(Some("Ctrl+Shift+K"), false, true, None);
    let saved = prefs(Some("Ctrl+Shift+J"), true, false, Some(9));
    agents_manager_core::preferences::save_preferences(&path, saved.clone()).unwrap();

    let state = PreferencesState::new(original.clone(), true);
    let state_snapshot = snapshot_preferences_state(&state);
    assert_eq!(state_snapshot, original);
    state.update(&saved);
    assert_state_matches(&state, &saved);

    let shortcut_resyncs = RefCell::new(Vec::new());
    let autostart_resyncs = RefCell::new(Vec::new());
    rollback_failed_preferences_save(
        &path,
        &PreviousFileState::Bytes(corrupt_bytes.to_vec()),
        previous.as_ref(),
        &state_snapshot,
        &state,
        |shortcut| {
            shortcut_resyncs
                .borrow_mut()
                .push(shortcut.map(str::to_string));
            Ok(())
        },
        |enabled| {
            autostart_resyncs.borrow_mut().push(enabled);
            Ok(())
        },
    )
    .unwrap();

    assert_eq!(std::fs::read(&path).unwrap(), corrupt_bytes);
    assert_state_matches(&state, &original);
    assert_eq!(
        *shortcut_resyncs.borrow(),
        vec![Some("Ctrl+Shift+K".to_string())]
    );
    assert_eq!(*autostart_resyncs.borrow(), vec![false]);
}

#[test]
fn rollback_file_failure_is_reported_and_appended_to_original_error() {
    // Injected fs failure without chmod tricks (unreliable as root):
    // `path` is a directory, so both the rewrite (`write`) and the
    // first-save removal (`remove_file`) fail deterministically.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    std::fs::create_dir(&path).unwrap();

    assert!(rollback_preferences_file(&path, &PreviousFileState::Bytes(b"{}".to_vec())).is_err());
    assert!(rollback_preferences_file(&path, &PreviousFileState::Absent).is_err());

    let previous = prefs(None, false, true, Some(3));
    let saved = prefs(Some("Ctrl+Shift+J"), true, false, Some(9));
    let state = PreferencesState::new(previous.clone(), true);
    let state_snapshot = snapshot_preferences_state(&state);
    state.update(&saved);

    let shortcut_resyncs = RefCell::new(Vec::new());
    let autostart_resyncs = RefCell::new(Vec::new());
    let failures = rollback_failed_preferences_save(
        &path,
        &PreviousFileState::Bytes(b"{}".to_vec()),
        Some(&previous),
        &state_snapshot,
        &state,
        |shortcut| {
            shortcut_resyncs
                .borrow_mut()
                .push(shortcut.map(str::to_string));
            Ok(())
        },
        |enabled| {
            autostart_resyncs.borrow_mut().push(enabled);
            Ok(())
        },
    )
    .unwrap_err();

    // The file rollback failed, but state and resyncs still ran.
    assert_eq!(failures.len(), 1);
    assert_state_matches(&state, &previous);
    assert_eq!(*shortcut_resyncs.borrow(), vec![None]);
    assert_eq!(*autostart_resyncs.borrow(), vec![false]);
    assert!(
        path.is_dir(),
        "injected failure must leave the file unrestored"
    );

    // The original error is not masked: its text and variant survive,
    // with the divergence warning (including the rollback cause) appended.
    let original = CoreError::IoError {
        message: "autostart sync failed".to_string(),
    };
    let signalled = with_rollback_failure(original, &failures);
    assert!(matches!(signalled, CoreError::IoError { .. }));
    let message = signalled.to_string();
    assert!(message.contains("autostart sync failed"), "{message}");
    assert!(message.contains("rollback failed"), "{message}");
    assert!(message.contains("may diverge"), "{message}");
    assert!(
        message.contains(&failures[0].to_string()),
        "rollback cause must be in the signal: {message}"
    );
}

#[test]
fn rollback_resync_failures_are_reported_and_appended_to_original_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    let previous = prefs(None, false, true, Some(3));
    let saved = prefs(Some("Ctrl+Shift+J"), true, false, Some(9));
    agents_manager_core::preferences::save_preferences(&path, saved.clone()).unwrap();

    let state = PreferencesState::new(previous.clone(), true);
    let state_snapshot = snapshot_preferences_state(&state);
    state.update(&saved);

    let failures = rollback_failed_preferences_save(
        &path,
        &PreviousFileState::Absent,
        Some(&previous),
        &state_snapshot,
        &state,
        |_shortcut| {
            Err(CoreError::IoError {
                message: "shortcut resync failed".to_string(),
            })
        },
        |_enabled| {
            Err(CoreError::IoError {
                message: "autostart resync failed".to_string(),
            })
        },
    )
    .unwrap_err();

    assert!(!path.exists(), "file rollback itself succeeded");
    assert_state_matches(&state, &previous);
    assert_eq!(failures.len(), 2);

    // Unreachable from `set_app_preferences` effects (only `IoError`
    // syncs): a unit variant keeps its rendering but loses its
    // variant/code in the composed `IoError` — hence no `.code` assert.
    let signalled = with_rollback_failure(CoreError::ExternalConflict, &failures);
    let message = signalled.to_string();
    assert!(message.contains("file changed externally"), "{message}");
    assert!(message.contains("shortcut resync failed"), "{message}");
    assert!(message.contains("autostart resync failed"), "{message}");
    assert!(message.contains("may diverge"), "{message}");
}

#[test]
fn rollback_unreadable_previous_file_signals_divergence_and_refuses_remove() {
    // `path` as a directory is deterministically unreadable (no chmod
    // tricks that are unreliable as root). Capturing it must yield the
    // tri-state `Unreadable`, never the first-save `Absent`.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    std::fs::create_dir(&path).unwrap();

    let (previous, previous_file) = capture_previous_file(&path);
    assert!(previous.is_none());
    let capture_err = match &previous_file {
        PreviousFileState::Unreadable(err) => err.clone(),
        other => panic!("expected Unreadable capture, got {other:?}"),
    };

    // Simulate the save having replaced the unreadable entry (writable
    // parent dir) and then an OS effect failing, as in
    // `set_app_preferences`: rollback runs against the captured state.
    std::fs::remove_dir(&path).unwrap();
    let saved_bytes = b"{\"saved\":true}";
    std::fs::write(&path, saved_bytes).unwrap();

    let original_state = prefs(Some("Ctrl+Shift+K"), false, true, None);
    let saved = prefs(Some("Ctrl+Shift+J"), true, false, Some(9));
    let state = PreferencesState::new(original_state.clone(), true);
    let state_snapshot = snapshot_preferences_state(&state);
    state.update(&saved);

    let failures = rollback_failed_preferences_save(
        &path,
        &previous_file,
        previous.as_ref(),
        &state_snapshot,
        &state,
        |_shortcut| Ok(()),
        |_enabled| Ok(()),
    )
    .unwrap_err();

    // The unreadable capture is a rollback failure, the just-saved file
    // is NOT silently removed, yet state/resyncs still ran.
    assert_eq!(failures.len(), 1);
    assert!(
        failures[0].to_string().contains("unreadable"),
        "{:?}",
        failures[0]
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        saved_bytes,
        "rollback must refuse to remove a file whose previous bytes were never read"
    );
    assert_state_matches(&state, &original_state);

    // The composed error signals rollback/divergence and carries the
    // capture cause instead of returning the effect error bare.
    let signalled = with_rollback_failure(
        CoreError::IoError {
            message: "effect failed".to_string(),
        },
        &failures,
    );
    let message = signalled.to_string();
    assert!(message.contains("effect failed"), "{message}");
    assert!(message.contains("rollback failed"), "{message}");
    assert!(message.contains("may diverge"), "{message}");
    assert!(message.contains("unreadable"), "{message}");
    assert!(message.contains(&capture_err.to_string()), "{message}");
}
