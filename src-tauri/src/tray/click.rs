//! Turns tray icon clicks into menu actions, with blur and double-click guards.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{ensure_tray_menu_window, hide_tray_menu, show_tray_menu, toggle_extra_tray_icons};

pub(super) const BLUR_REOPEN_COOLDOWN: Duration = Duration::from_millis(250);
pub(super) const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(400);
pub(super) const PROGRAMMATIC_HIDE_BLUR_GUARD: Duration = Duration::from_millis(150);
pub(super) static LAST_TRAY_BLUR_HIDE: Mutex<Option<Instant>> = Mutex::new(None);
pub(super) static LAST_TRAY_CLICK_AT: Mutex<Option<Instant>> = Mutex::new(None);
pub(super) static LAST_PROGRAMMATIC_HIDE: Mutex<Option<Instant>> = Mutex::new(None);

pub(super) fn record_tray_blur_hide() {
    if recently_programmatically_hidden() {
        return;
    }
    if let Ok(mut guard) = LAST_TRAY_BLUR_HIDE.lock() {
        *guard = Some(Instant::now());
    }
}

pub(super) fn recently_blurred() -> bool {
    LAST_TRAY_BLUR_HIDE
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some_and(|instant| instant.elapsed() < BLUR_REOPEN_COOLDOWN)
}

pub(super) fn record_programmatic_hide() {
    if let Ok(mut guard) = LAST_PROGRAMMATIC_HIDE.lock() {
        *guard = Some(Instant::now());
    }
}

pub(super) fn recently_programmatically_hidden() -> bool {
    LAST_PROGRAMMATIC_HIDE
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some_and(|instant| instant.elapsed() < PROGRAMMATIC_HIDE_BLUR_GUARD)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TrayClickAction {
    Ignore,
    OpenMenu,
    CloseMenu,
    ToggleExtraAccounts,
}

pub(super) fn decide_tray_click_action(
    now: Instant,
    menu_visible: bool,
    is_recently_blurred: bool,
    last_click_at: &mut Option<Instant>,
) -> TrayClickAction {
    if let Some(prev) = *last_click_at
        && now.saturating_duration_since(prev) < DOUBLE_CLICK_WINDOW
    {
        *last_click_at = None;
        return TrayClickAction::ToggleExtraAccounts;
    }

    if menu_visible {
        *last_click_at = Some(now);
        return TrayClickAction::CloseMenu;
    }

    if is_recently_blurred {
        return TrayClickAction::Ignore;
    }

    *last_click_at = Some(now);
    TrayClickAction::OpenMenu
}

pub(crate) fn toggle_tray_menu_from_shortcut<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Ok(window) = ensure_tray_menu_window(&app_handle) else {
            return;
        };
        if window.is_visible().unwrap_or(false) {
            hide_tray_menu(&app_handle);
        } else {
            show_tray_menu(&app_handle, &window, None);
        }
    });
}

pub(crate) fn toggle_tray_menu<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    click: Option<(i32, i32)>,
) {
    let Ok(window) = ensure_tray_menu_window(app) else {
        return;
    };

    let menu_visible = window.is_visible().unwrap_or(false);
    let blurred = recently_blurred();
    let action = match LAST_TRAY_CLICK_AT.lock() {
        Ok(mut guard) => {
            decide_tray_click_action(Instant::now(), menu_visible, blurred, &mut guard)
        }
        Err(_) => {
            if menu_visible {
                TrayClickAction::CloseMenu
            } else if blurred {
                TrayClickAction::Ignore
            } else {
                TrayClickAction::OpenMenu
            }
        }
    };

    match action {
        TrayClickAction::Ignore => return,
        TrayClickAction::CloseMenu => {
            hide_tray_menu(app);
            return;
        }
        TrayClickAction::ToggleExtraAccounts => {
            hide_tray_menu(app);
            let _ = toggle_extra_tray_icons(app);
            return;
        }
        TrayClickAction::OpenMenu => {}
    }

    show_tray_menu(app, &window, click);
}
