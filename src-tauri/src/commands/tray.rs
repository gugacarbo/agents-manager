use crate::tray_accounts::TrayIconState;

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

/// Returns the current tray icon selection and extra-icons expansion state.
#[tauri::command]
#[specta::specta]
pub fn get_tray_icon_state<R: tauri::Runtime>(
    _app: tauri::AppHandle<R>,
) -> Result<TrayIconState, String> {
    Ok(crate::tray::get_tray_icon_state())
}

/// Selects which account (`"<provider>:<id>"`) is displayed in the primary system tray icon.
/// Pass `null` to restore automatic selection (active Claude account).
#[tauri::command]
#[specta::specta]
pub fn set_primary_tray_account<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    account_key: Option<String>,
) -> Result<TrayIconState, String> {
    Ok(crate::tray::set_primary_tray_account(&app, account_key))
}

/// Syncs the list of favorite account keys (`"<provider>:<id>"`) used for extra tray icons.
#[tauri::command]
#[specta::specta]
pub fn sync_tray_favorites<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    favorites: Vec<String>,
) -> Result<TrayIconState, String> {
    Ok(crate::tray::sync_tray_favorites(&app, favorites))
}

/// Syncs custom per-provider gauge palettes (`provider -> {normal,warning,critical,offline}`)
/// so the native tray icons match the in-app gauge colors.
#[tauri::command]
#[specta::specta]
pub fn sync_tray_gauge_palettes<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    palettes: std::collections::HashMap<String, crate::tray_accounts::ProviderGaugePalette>,
) -> Result<(), String> {
    crate::tray::sync_tray_gauge_palettes(&app, palettes);
    Ok(())
}

/// Syncs the shared gauge thresholds (`{ringWarningPct, ringCriticalPct,
/// fillWarningPct, fillCriticalPct}`) so the native tray icons match the
/// in-app tier settings.
#[tauri::command]
#[specta::specta]
pub fn sync_tray_gauge_thresholds<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    thresholds: crate::tray_accounts::ProviderGaugeThresholds,
) -> Result<(), String> {
    crate::tray::sync_tray_gauge_thresholds(&app, thresholds);
    Ok(())
}

/// Syncs the providers with weekly-bottleneck mode enabled so the native tray
/// icons match the in-app gauge preference.
#[tauri::command]
#[specta::specta]
pub fn sync_tray_weekly_bottleneck_providers<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    providers: Vec<String>,
) -> Result<(), String> {
    crate::tray::sync_tray_weekly_bottleneck_providers(&app, providers);
    Ok(())
}

/// Toggles visibility of extra system tray icons for the other favorite accounts.
#[tauri::command]
#[specta::specta]
pub fn toggle_extra_tray_icons<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<TrayIconState, String> {
    Ok(crate::tray::toggle_extra_tray_icons(&app))
}

/// Syncs enabled system-monitor sensor keys used by additional native tray icons.
#[tauri::command]
#[specta::specta]
pub fn sync_tray_monitor_metrics<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    metrics: Vec<String>,
) -> Result<TrayIconState, String> {
    Ok(crate::tray::sync_tray_monitor_metrics(&app, metrics))
}

/// Toggles native tray icons for the enabled system-monitor sensors.
#[tauri::command]
#[specta::specta]
pub fn toggle_monitor_tray_icons<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<TrayIconState, String> {
    Ok(crate::tray::toggle_monitor_tray_icons(&app))
}

/// Exits the desktop application.
#[tauri::command]
#[specta::specta]
pub fn quit_app<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    app.exit(0);
}

/// Sets the language of the native texts (tray tooltips, tray menu, shortcut name) to the one
/// the interface renders, and saves it for the next startup.
#[tauri::command]
#[specta::specta]
pub fn set_native_language<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    language: String,
) -> Result<(), String> {
    if crate::native_text::set(&language).map_err(|err| err.to_string())? {
        crate::tray::apply_language(&app);
    }
    Ok(())
}
