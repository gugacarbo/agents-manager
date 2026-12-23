//! Applies a language change to the native texts already on screen.

use tauri::Manager;

use crate::preferences_state::PreferencesState;

pub(crate) fn apply_language<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    // Planning again picks up every tooltip in the new language.
    #[cfg(unix)]
    super::publish::update_controller(|controller| controller.refresh_menus());
    let Some(preferences) = app.try_state::<PreferencesState>() else {
        return;
    };
    if !preferences.os_shortcut_sync_enabled() {
        return;
    }
    if preferences.tray_shortcut().is_some() {
        let app = app.clone();
        let _ = std::thread::Builder::new()
            .name("tray-shortcut-rename".to_owned())
            .spawn(move || {
                let _ = crate::tray_shortcut::sync_latest_tray_shortcut(|| {
                    app.state::<PreferencesState>().tray_shortcut()
                });
            });
    }
}
