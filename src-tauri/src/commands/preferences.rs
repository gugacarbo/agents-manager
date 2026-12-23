use super::data_dir;
use agents_manager_core::domain::AppPreferences;
use agents_manager_core::error::CoreError;
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};
use tauri::Manager as _;
use tauri_plugin_autostart::ManagerExt as _;

/// Syncs the OS autostart entry (Linux `.desktop`, macOS LaunchAgent,
/// Windows registry) with the persisted `launch_on_startup` preference.
/// A no-op when the autostart plugin is not registered (dev mode and IPC tests).
pub(crate) fn sync_autostart_with_preferences<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<(), CoreError> {
    let Some(currently_enabled) = autostart_is_enabled(app) else {
        return Ok(());
    };
    // Corrupt/unreadable preferences must not enable autostart from defaults:
    // skip the sync entirely (the UI surfaces the load error) instead of
    // treating an unreadable file as `launch_on_startup = true`.
    let preferences = match load_initial_preferences() {
        Ok(preferences) => preferences,
        Err(err) => {
            eprintln!("skipping autostart sync; preferences could not be loaded: {err}");
            return Ok(());
        }
    };
    if preferences.launch_on_startup {
        // Always re-enable: `is_enabled()` only checks that the autostart
        // entry exists, so a stale `Exec=` pointing at a moved/old binary
        // would never be rewritten without this idempotent call.
        app.autolaunch().enable().map_err(map_autostart_error)?;
    } else if currently_enabled {
        app.autolaunch().disable().map_err(map_autostart_error)?;
    }
    Ok(())
}

fn map_autostart_error(err: tauri_plugin_autostart::Error) -> CoreError {
    CoreError::IoError {
        message: err.to_string(),
    }
}

/// Returns whether OS autostart is currently enabled, or `None` when the
/// autostart plugin is not registered (e.g. IPC tests).
fn autostart_is_enabled<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<bool> {
    app.try_state::<tauri_plugin_autostart::AutoLaunchManager>()?;
    match app.autolaunch().is_enabled() {
        Ok(enabled) => Some(enabled),
        Err(err) => {
            eprintln!("failed to read autostart state: {err}");
            None
        }
    }
}

fn sync_autostart<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    enabled: bool,
) -> Result<(), CoreError> {
    if app
        .try_state::<tauri_plugin_autostart::AutoLaunchManager>()
        .is_none()
    {
        return Ok(());
    }
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(map_autostart_error)
    } else {
        manager.disable().map_err(map_autostart_error)
    }
}

static PREFERENCES_LOCK: Mutex<()> = Mutex::new(());

fn preferences_lock() -> Result<MutexGuard<'static, ()>, CoreError> {
    PREFERENCES_LOCK.lock().map_err(|err| CoreError::IoError {
        message: err.to_string(),
    })
}

fn preferences_path() -> Result<PathBuf, CoreError> {
    Ok(data_dir()?.join("preferences.json"))
}

/// Loads preferences at startup. `NotFound` yields defaults (see core
/// `load_preferences`); parse/IO errors propagate so callers can skip
/// side-effecting syncs (autostart) instead of acting on defaults.
pub(crate) fn load_initial_preferences() -> Result<AppPreferences, CoreError> {
    let _guard = preferences_lock()?;
    agents_manager_core::preferences::load_preferences(&preferences_path()?)
}

/// Reads persisted desktop preferences and refreshes the in-memory tray state.
#[tauri::command]
#[specta::specta]
pub fn get_app_preferences(
    state: tauri::State<'_, crate::preferences_state::PreferencesState>,
) -> Result<AppPreferences, CoreError> {
    let _guard = preferences_lock()?;
    let prefs = agents_manager_core::preferences::load_preferences(&preferences_path()?)?;
    state.update(&prefs);
    Ok(prefs)
}

/// Captures the in-memory preferences through the [`PreferencesState`]
/// getters, before they are overwritten by a new save. This is the only
/// source for restoring that state when the previous file was unreadable
/// (e.g. corrupt), so `load_preferences` yielded no `previous` value.
fn snapshot_preferences_state(
    state: &crate::preferences_state::PreferencesState,
) -> AppPreferences {
    AppPreferences {
        minimize_to_tray: state.minimize_to_tray(),
        tray_shortcut: state.tray_shortcut(),
        launch_on_startup: state.launch_on_startup(),
        quota_refresh_interval_mins: state.quota_refresh_interval_mins(),
    }
}

/// Tri-state of the preferences file captured before a save. Collapsing
/// these into `Option` (absent vs. unreadable) made rollback delete bytes
/// it never read while reporting a clean first-save rollback.
#[derive(Debug)]
enum PreviousFileState {
    /// No file existed before the save (`NotFound`).
    Absent,
    /// The previous file was read successfully; rollback rewrites these bytes.
    Bytes(Vec<u8>),
    /// A file existed but could not be read (e.g. a directory, permissions).
    /// Its bytes are unknown, so rollback must refuse to remove/restore
    /// anything and surface this error as a rollback failure instead.
    Unreadable(CoreError),
}

/// Captures the pre-save file state plus the parsed previous preferences.
/// `Absent` still yields `Some(defaults)` from `load_preferences`, preserving
/// the original first-save semantics.
fn capture_previous_file(path: &Path) -> (Option<AppPreferences>, PreviousFileState) {
    match std::fs::read(path) {
        Ok(bytes) => (
            agents_manager_core::preferences::load_preferences(path).ok(),
            PreviousFileState::Bytes(bytes),
        ),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => (
            agents_manager_core::preferences::load_preferences(path).ok(),
            PreviousFileState::Absent,
        ),
        Err(err) => (None, PreviousFileState::Unreadable(CoreError::from(err))),
    }
}

/// Restores the preferences file to its pre-save contents: rewriting the
/// previous bytes when there were any, or removing the just-written file
/// when this was the first save (`Absent`). For `Unreadable`, removal is
/// refused (the original bytes were never read) and the capture error is
/// returned so the caller signals divergence instead of a clean rollback.
///
/// `NotFound` on removal is success: the file being absent is exactly the
/// rolled-back state.
fn rollback_preferences_file(
    path: &Path,
    previous_file: &PreviousFileState,
) -> Result<(), CoreError> {
    match previous_file {
        PreviousFileState::Bytes(bytes) => {
            agents_manager_core::preferences::write_atomic(path, bytes)
        }
        PreviousFileState::Absent => match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(CoreError::from(err)),
        },
        PreviousFileState::Unreadable(err) => Err(CoreError::IoError {
            message: format!(
                "previous preferences file was unreadable; refusing to remove it during rollback: {err}"
            ),
        }),
    }
}

/// Rolls a failed save back on a best-effort basis: the file, the in-memory
/// state, and the OS effects (tray shortcut + autostart, resynchronized
/// through the given closures from the restored values). Every step is
/// attempted even when an earlier one fails; each failure is logged and
/// collected so the caller can signal that file/state/OS may diverge
/// instead of silently returning only the original save error.
///
/// The restored preferences are `previous` when the old file could be
/// parsed; otherwise (corrupt previous file with readable bytes, or an
/// unreadable previous file) they are the `state_snapshot` captured before
/// the save. An `Unreadable` previous file contributes its capture error
/// to the rollback failures (see [`rollback_preferences_file`]).
fn rollback_failed_preferences_save(
    path: &Path,
    previous_file: &PreviousFileState,
    previous: Option<&AppPreferences>,
    state_snapshot: &AppPreferences,
    state: &crate::preferences_state::PreferencesState,
    mut resync_tray_shortcut: impl FnMut(Option<&str>) -> Result<(), CoreError>,
    mut resync_autostart: impl FnMut(bool) -> Result<(), CoreError>,
) -> Result<(), Vec<CoreError>> {
    let mut failures = Vec::new();
    if let Err(err) = rollback_preferences_file(path, previous_file) {
        eprintln!("rollback of preferences file failed: {err}");
        failures.push(err);
    }
    let restored = previous.unwrap_or(state_snapshot);
    state.update(restored);
    if let Err(err) = resync_tray_shortcut(restored.tray_shortcut.as_deref()) {
        eprintln!("rollback resync of tray shortcut failed: {err}");
        failures.push(err);
    }
    if let Err(err) = resync_autostart(restored.launch_on_startup) {
        eprintln!("rollback resync of autostart failed: {err}");
        failures.push(err);
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures)
    }
}

/// Appends the rollback failures to the original save error without masking
/// it: message-bearing variants keep their variant (and the original text,
/// now followed by the divergence warning); other variants are rendered
/// into an `IoError` carrying the full original message plus the warning.
/// In `set_app_preferences` the only reachable effect errors are `IoError`
/// from the tray-shortcut/autostart syncs, so the lossy fallback is not
/// exercisable there; unit variants such as `ExternalConflict` have no
/// message field to append to and would lose their variant/code here.
fn with_rollback_failure(original: CoreError, rollback_failures: &[CoreError]) -> CoreError {
    let suffix = format!(
        "; rollback failed and preferences file/state/OS may diverge: {}",
        rollback_failures
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    match original {
        CoreError::IoError { message } => CoreError::IoError {
            message: format!("{message}{suffix}"),
        },
        CoreError::PermissionDenied { message } => CoreError::PermissionDenied {
            message: format!("{message}{suffix}"),
        },
        CoreError::SyntaxError { message } => CoreError::SyntaxError {
            message: format!("{message}{suffix}"),
        },
        CoreError::Serialization { message } => CoreError::Serialization {
            message: format!("{message}{suffix}"),
        },
        CoreError::SshError { kind, message } => CoreError::SshError {
            kind,
            message: format!("{message}{suffix}"),
        },
        other => CoreError::IoError {
            message: format!("{other}{suffix}"),
        },
    }
}

/// Persists desktop preferences and updates the in-memory tray state immediately.
#[tauri::command]
#[specta::specta]
pub fn set_app_preferences<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    mut preferences: AppPreferences,
    state: tauri::State<'_, crate::preferences_state::PreferencesState>,
) -> Result<AppPreferences, CoreError> {
    let _guard = preferences_lock()?;
    preferences.tray_shortcut = agents_manager_core::preferences::normalize_tray_shortcut(
        preferences.tray_shortcut.as_deref(),
    )?;
    let path = preferences_path()?;
    // Capture the previous state so a failed side effect can be rolled back
    // completely instead of leaving file/state/OS diverged while the UI is
    // told the save failed (or succeeded).
    let (previous, previous_file) = capture_previous_file(&path);
    // Snapshot before `state.update(&saved)` below: when the previous file
    // had bytes but could not be parsed (`previous` is `None`), this is the
    // state the rollback must restore.
    let state_snapshot = snapshot_preferences_state(&state);
    let os_sync = state.os_shortcut_sync_enabled();

    // Order: persist -> in-memory state -> OS effects.
    let saved = agents_manager_core::preferences::save_preferences(&path, preferences)?;
    state.update(&saved);

    let effect_result = (|| -> Result<(), CoreError> {
        if os_sync {
            crate::tray_shortcut::sync_tray_shortcut(saved.tray_shortcut.as_deref())?;
        }
        sync_autostart(&app, saved.launch_on_startup)?;
        Ok(())
    })();

    if let Err(err) = effect_result {
        // Roll back file + state + OS effects on a best-effort basis, then
        // surface the original error. A failed rollback is logged inside
        // the rollback and appended to the returned error so the caller
        // knows file/state/OS may diverge from the restored values.
        if let Err(rollback_failures) = rollback_failed_preferences_save(
            &path,
            &previous_file,
            previous.as_ref(),
            &state_snapshot,
            &state,
            |shortcut| {
                if os_sync {
                    crate::tray_shortcut::sync_tray_shortcut(shortcut)
                } else {
                    Ok(())
                }
            },
            |enabled| sync_autostart(&app, enabled),
        ) {
            eprintln!(
                "rollback of failed preferences save incomplete; \
                 file/state/OS may diverge: {rollback_failures:?}"
            );
            return Err(with_rollback_failure(err, &rollback_failures));
        }
        return Err(err);
    }
    Ok(saved)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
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

        assert!(
            rollback_preferences_file(&path, &PreviousFileState::Bytes(b"{}".to_vec())).is_err()
        );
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
}
