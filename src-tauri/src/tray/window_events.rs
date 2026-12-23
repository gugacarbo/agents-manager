//! Close, blur and move handling for the main window and the tray popover.

use tauri::Manager;

use super::{
    TRAY_MENU_LABEL, recently_programmatically_moved, record_tray_blur_hide, save_pinned_tray_pos,
};
use crate::preferences_state::PreferencesState;

#[cfg(target_os = "linux")]
static PRIMARY_TRAY: std::sync::OnceLock<crate::sni_tray::SniTrayHandle> =
    std::sync::OnceLock::new();

#[cfg(target_os = "linux")]
pub(super) fn track_primary_tray(handle: crate::sni_tray::SniTrayHandle) {
    let _ = PRIMARY_TRAY.set(handle);
}

/// Linux desktops may run without any tray host; elsewhere the menu bar always exists.
fn tray_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        PRIMARY_TRAY
            .get()
            .is_some_and(crate::sni_tray::SniTrayHandle::is_registered)
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// Hiding without a tray icon would leave no way back to the window.
fn hides_on_close(minimize_to_tray: bool, tray_available: bool) -> bool {
    minimize_to_tray && tray_available
}

/// Intercepts `main` close requests to hide to tray and auto-hides `tray-menu` on blur.
pub fn handle_window_event<R: tauri::Runtime>(
    window: &tauri::Window<R>,
    event: &tauri::WindowEvent,
) {
    if window.label() == "main"
        && let tauri::WindowEvent::CloseRequested { api, .. } = event
    {
        let minimize = window.state::<PreferencesState>().minimize_to_tray();
        if hides_on_close(minimize, tray_available()) {
            api.prevent_close();
            let _ = window.hide();
        } else if let Some(tray_window) = window.app_handle().get_webview_window(TRAY_MENU_LABEL) {
            // Closing the main window must exit: destroy the (always prevent-close) tray
            // popover so no window keeps the process alive.
            let _ = tray_window.destroy();
        }
        return;
    }

    if window.label() == TRAY_MENU_LABEL {
        match event {
            tauri::WindowEvent::Moved(pos) => {
                if !recently_programmatically_moved() && window.is_visible().unwrap_or(false) {
                    save_pinned_tray_pos((pos.x, pos.y));
                }
            }
            tauri::WindowEvent::Focused(false) => {
                use tauri::Emitter;

                record_tray_blur_hide();
                let _ = window.emit("tray-menu-pointer-leave", ());
                let _ = window.hide();
            }
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                record_tray_blur_hide();
                let _ = window.hide();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::hides_on_close;

    #[test]
    fn hides_only_when_a_tray_can_bring_the_window_back() {
        assert!(hides_on_close(true, true));
        assert!(!hides_on_close(true, false));
        assert!(!hides_on_close(false, true));
    }
}
