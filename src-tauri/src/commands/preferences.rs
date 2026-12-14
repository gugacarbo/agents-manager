use super::data_dir;
use agents_manager_core::domain::AppPreferences;
use agents_manager_core::error::CoreError;
use std::{
    path::PathBuf,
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
    let launch_on_startup = load_initial_preferences().launch_on_startup;
    if launch_on_startup && !currently_enabled {
        app.autolaunch().enable().map_err(map_autostart_error)?;
    } else if !launch_on_startup && currently_enabled {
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

pub(crate) fn load_initial_preferences() -> AppPreferences {
    let Ok(_guard) = preferences_lock() else {
        return AppPreferences::default();
    };
    preferences_path()
        .and_then(|path| agents_manager_core::preferences::load_preferences(&path))
        .unwrap_or_default()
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
    if state.os_shortcut_sync_enabled() {
        crate::tray_shortcut::sync_tray_shortcut(preferences.tray_shortcut.as_deref())?;
    }
    let saved =
        agents_manager_core::preferences::save_preferences(&preferences_path()?, preferences)?;
    state.update(&saved);
    sync_autostart(&app, saved.launch_on_startup)?;
    Ok(saved)
}
