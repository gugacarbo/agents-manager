/// Hides the tray popover and restores focus to the main application window.
#[tauri::command]
#[specta::specta]
pub fn open_main_window<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    crate::tray::hide_tray_menu(&app);
    crate::tray::restore_main_window(&app);
    Ok(())
}

/// Hides the custom tray popover window if it is currently open.
#[tauri::command]
#[specta::specta]
pub fn hide_tray_menu<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    crate::tray::hide_tray_menu(&app);
    Ok(())
}

/// Resizes the custom tray popover window height to fit its content up to the maximum height.
#[tauri::command]
#[specta::specta]
pub fn resize_tray_menu<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    height: u32,
) -> Result<(), String> {
    crate::tray::resize_tray_menu(&app, height);
    Ok(())
}

/// Toggles visibility of the custom tray popover window.
#[tauri::command]
#[specta::specta]
pub fn toggle_tray_menu<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    crate::tray::toggle_tray_menu_from_shortcut(&app);
    Ok(())
}

/// Exits the desktop application.
#[tauri::command]
#[specta::specta]
pub fn quit_app<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    app.exit(0);
}
