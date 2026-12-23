use tauri::{Manager, image::Image};

#[cfg(not(target_os = "linux"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::preferences_state::PreferencesState;

#[cfg(unix)]
mod animation;
mod click;
#[cfg(unix)]
mod controller;
#[cfg(all(debug_assertions, target_os = "linux"))]
mod dev_entry;
mod geometry;
mod language;
#[cfg(unix)]
mod ledger;
#[cfg(target_os = "linux")]
mod legacy_entries;
mod notify;
mod popover;
mod position;
mod position_save;
#[cfg(unix)]
mod publish;
#[cfg(unix)]
mod reconcile;
mod sync;
#[cfg(unix)]
mod targets;
mod window_events;

#[cfg(unix)]
use animation::*;
use click::*;
#[cfg(unix)]
use controller::*;
#[cfg(all(debug_assertions, target_os = "linux"))]
use dev_entry::*;
use geometry::*;
#[cfg(target_os = "linux")]
use legacy_entries::*;
use popover::*;
use position::*;
#[cfg(unix)]
use targets::*;

pub use animation::{begin_account_switch, begin_loading};
pub(crate) use click::{toggle_tray_menu, toggle_tray_menu_from_shortcut};
pub(crate) use language::apply_language;
pub use notify::*;
pub(crate) use popover::{hide_tray_menu, resize_tray_menu, restore_main_window};
pub use position::flush_pinned_tray_pos;
pub use sync::{
    get_tray_icon_state, set_primary_tray_account, sync_tray_favorites, sync_tray_gauge_palettes,
    sync_tray_gauge_thresholds, sync_tray_monitor_metrics, sync_tray_weekly_bottleneck_providers,
    toggle_extra_tray_icons, toggle_monitor_tray_icons,
};
pub use window_events::handle_window_event;

#[cfg(target_os = "linux")]
use crate::tray_icon::render_tray_icon_set;
#[cfg(all(unix, not(target_os = "linux")))]
use crate::tray_icon::{ICON_SIZE, render_tray_icon_rgba};
#[cfg(unix)]
use crate::tray_icon::{TrayUsageSnapshot, format_tray_tooltip};
#[cfg(unix)]
use std::sync::Arc;

const APP_ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");
#[cfg(not(unix))]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../icons/tray.png");
#[cfg(not(target_os = "linux"))]
const TRAY_ID: &str = "main-tray";

pub const TRAY_MENU_LABEL: &str = "tray-menu";

/// Registers the desktop system tray icon and custom React popover window.
pub fn setup_tray<R: tauri::Runtime>(app: &tauri::App<R>) -> tauri::Result<()> {
    let _ = load_pinned_tray_pos();
    let _ = ensure_tray_menu_window(app.handle());

    #[cfg(target_os = "linux")]
    {
        let initial_snapshot = TrayUsageSnapshot::Offline;
        let toggle_app = app.handle().clone();
        let open_app = app.handle().clone();
        let toggle_cb: crate::sni_tray::ToggleCallback = Arc::new(move |click| {
            toggle_tray_menu(&toggle_app, click);
        });
        let open_main_cb: crate::sni_tray::OpenMainCallback = Arc::new(move || {
            restore_main_window(&open_app);
        });
        let handle = crate::sni_tray::SniTrayHandle::spawn(
            crate::sni_tray::rgba_set_to_argb_icons(render_tray_icon_set(&initial_snapshot, false)),
            format_tray_tooltip(&initial_snapshot),
            Arc::clone(&toggle_cb),
            Arc::clone(&open_main_cb),
        );
        window_events::track_primary_tray(handle.clone());
        if let Ok(mut guard) = TRAY_CONTROLLER.lock() {
            let mut controller =
                TrayController::new(PrimaryTrayTarget(handle.clone()), toggle_cb, open_main_cb);
            controller.monitor_switch = app
                .try_state::<Arc<crate::system_monitor::recorder::RecorderControl>>()
                .map(|control| Arc::clone(&control));
            *guard = Some(controller);
        }
        crate::tray_shortcut::spawn_tray_dbus_control(app.handle().clone());
    }

    // Off the main thread: gsettings can be slow on GNOME and would delay the first paint.
    let shortcut_app = app.handle().clone();
    let _ = std::thread::Builder::new()
        .name("tray-shortcut-sync".to_owned())
        .spawn(move || {
            let _ = crate::tray_shortcut::sync_latest_tray_shortcut(|| {
                shortcut_app.state::<PreferencesState>().tray_shortcut()
            });
        });

    #[cfg(not(target_os = "linux"))]
    {
        let mut tray =
            TrayIconBuilder::with_id(TRAY_ID).on_tray_icon_event(|tray, event| match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left | MouseButton::Right,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    toggle_tray_menu(tray.app_handle(), None);
                }
                _ => {}
            });

        #[cfg(unix)]
        {
            let initial_snapshot = TrayUsageSnapshot::Offline;
            let initial_rgba = render_tray_icon_rgba(&initial_snapshot, false);
            tray = tray
                .tooltip(format_tray_tooltip(&initial_snapshot))
                .icon(Image::new_owned(initial_rgba, ICON_SIZE, ICON_SIZE));
        }

        #[cfg(not(unix))]
        {
            tray = tray.tooltip("Agents Manager");
            let tray_icon = Image::from_bytes(TRAY_ICON_PNG)
                .ok()
                .or_else(|| app.default_window_icon().cloned());
            if let Some(icon) = tray_icon {
                tray = tray.icon(icon);
            }
        }

        tray.build(app)?;

        #[cfg(unix)]
        {
            let sink: Arc<dyn NativeTraySink> = Arc::new(TauriTraySink {
                app: app.handle().clone(),
            });
            if let Ok(mut guard) = TRAY_CONTROLLER.lock() {
                *guard = Some(TrayController::new(PrimaryTrayTarget(Arc::clone(&sink))));
            }
        }
    }

    if let Some(window) = app.get_webview_window("main")
        && let Ok(app_icon) = Image::from_bytes(APP_ICON_PNG)
    {
        let _ = window.set_icon(app_icon);
    }

    #[cfg(target_os = "linux")]
    cleanup_legacy_desktop_entries();

    #[cfg(all(debug_assertions, target_os = "linux"))]
    ensure_dev_desktop_entry();

    Ok(())
}

#[cfg(test)]
#[path = "tray/tests.rs"]
mod test_suites;
