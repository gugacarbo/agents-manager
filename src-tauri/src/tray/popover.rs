//! The tray popover window: creation, presentation, sizing and hiding.

use std::time::Duration;

use tauri::Manager;

use super::{
    TRAY_MENU_LABEL, clamp_popover_position, compute_popover_position, load_pinned_tray_pos,
    record_programmatic_hide, record_programmatic_move, rect_index_containing,
    save_pinned_tray_pos, sni_logical_to_physical, sni_point_to_physical,
};

pub(super) const TRAY_MENU_WIDTH: f64 = 360.0;
pub(super) const TRAY_MENU_MIN_HEIGHT_PX: u32 = 120;
pub(super) const TRAY_MENU_MAX_HEIGHT_PX: u32 = 400;

pub(crate) fn restore_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub(crate) fn hide_tray_menu<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Emitter;

    if let Some(window) = app.get_webview_window(TRAY_MENU_LABEL) {
        record_programmatic_hide();
        let _ = window.emit("tray-menu-pointer-leave", ());
        let _ = window.hide();
    }
}

#[cfg(target_os = "linux")]
pub(super) fn attach_leave_listener_to_widget<R: tauri::Runtime>(
    widget: &gtk::Widget,
    window: &tauri::WebviewWindow<R>,
) {
    use gtk::prelude::{Cast, ContainerExt, WidgetExt, WidgetExtManual};
    use tauri::Emitter;

    widget.add_events(gdk::EventMask::LEAVE_NOTIFY_MASK);
    let emit_win = window.clone();
    widget.connect_leave_notify_event(move |_, ev| {
        if ev.mode() == gdk::CrossingMode::Normal && ev.detail() != gdk::NotifyType::Inferior {
            let _ = emit_win.emit("tray-menu-pointer-leave", ());
        }
        gtk::glib::Propagation::Proceed
    });

    if let Some(container) = widget.downcast_ref::<gtk::Container>() {
        container.foreach(|child| {
            attach_leave_listener_to_widget(child, window);
        });
    }
}

#[cfg(target_os = "linux")]
pub(super) fn install_tray_pointer_leave_listener<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
) {
    use gtk::prelude::Cast;

    if let Ok(gtk_win) = window.gtk_window() {
        attach_leave_listener_to_widget(gtk_win.upcast_ref::<gtk::Widget>(), window);
    }
}

#[cfg(not(target_os = "linux"))]
pub(super) fn install_tray_pointer_leave_listener<R: tauri::Runtime>(
    _window: &tauri::WebviewWindow<R>,
) {
}

#[cfg(target_os = "linux")]
pub(super) fn present_tray_window_with_server_time<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
) {
    use gdk::prelude::Cast;
    use gtk::prelude::{GtkWindowExt, WidgetExt};

    let Ok(gtk_win) = window.gtk_window() else {
        let _ = window.set_focus();
        return;
    };
    gtk_win.set_accept_focus(true);
    gtk_win.set_focus_on_map(true);
    gtk_win.show_all();

    if let Some(gdk_win) = gtk_win.window()
        && let Some(x11_win) = gdk_win.downcast_ref::<gdkx11::X11Window>()
    {
        let server_time = gdkx11::functions::x11_get_server_time(x11_win);
        x11_win.set_user_time(server_time);
        gdk_win.focus(server_time);
        gtk_win.present_with_time(server_time);
        return;
    }

    gtk_win.present();
}

#[cfg(not(target_os = "linux"))]
pub(super) fn present_tray_window_with_server_time<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
) {
    let _ = window.set_focus();
}

pub(crate) fn resize_tray_menu<R: tauri::Runtime>(app: &tauri::AppHandle<R>, height: u32) {
    let clamped = height.clamp(TRAY_MENU_MIN_HEIGHT_PX, TRAY_MENU_MAX_HEIGHT_PX);
    if let Some(window) = app.get_webview_window(TRAY_MENU_LABEL) {
        let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
            TRAY_MENU_WIDTH,
            f64::from(clamped),
        )));
    }
}

pub(super) fn ensure_tray_menu_window<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> tauri::Result<tauri::WebviewWindow<R>> {
    if let Some(window) = app.get_webview_window(TRAY_MENU_LABEL) {
        return Ok(window);
    }

    let max_height = f64::from(TRAY_MENU_MAX_HEIGHT_PX);
    let window = tauri::WebviewWindowBuilder::new(
        app,
        TRAY_MENU_LABEL,
        tauri::WebviewUrl::App("index.html#/tray-menu".into()),
    )
    .title("Agents Manager Tray")
    .inner_size(TRAY_MENU_WIDTH, max_height)
    .min_inner_size(TRAY_MENU_WIDTH, f64::from(TRAY_MENU_MIN_HEIGHT_PX))
    .max_inner_size(TRAY_MENU_WIDTH, max_height)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false)
    .build()?;

    install_tray_pointer_leave_listener(&window);
    Ok(window)
}

pub(super) fn monitor_rects(monitors: &[tauri::Monitor]) -> Vec<(i32, i32, u32, u32)> {
    monitors
        .iter()
        .map(|m| {
            let pos = m.position();
            let size = m.size();
            (pos.x, pos.y, size.width, size.height)
        })
        .collect()
}

pub(super) fn find_monitor_for_point<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    window: &tauri::WebviewWindow<R>,
    point: Option<(i32, i32)>,
) -> Option<tauri::Monitor> {
    if let Some(point) = point
        && (point.0 > 0 || point.1 > 0)
        && let Ok(monitors) = app.available_monitors()
        && let Some(idx) = rect_index_containing(point, &monitor_rects(&monitors))
        && let Some(found) = monitors.into_iter().nth(idx)
    {
        return Some(found);
    }

    app.primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten())
}

pub(super) fn show_tray_menu<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    window: &tauri::WebviewWindow<R>,
    click: Option<(i32, i32)>,
) {
    let scale_factor = window.scale_factor().unwrap_or(1.0);
    let monitors: Vec<(i32, i32, u32, u32, f64)> = app
        .available_monitors()
        .map(|monitors| {
            monitors
                .iter()
                .map(|m| {
                    let pos = m.position();
                    let size = m.size();
                    (pos.x, pos.y, size.width, size.height, m.scale_factor())
                })
                .collect()
        })
        .unwrap_or_default();
    let click = click.filter(|&(cx, cy)| cx > 0 || cy > 0).map(|point| {
        sni_logical_to_physical(point, &monitors)
            .unwrap_or_else(|| sni_point_to_physical(point, scale_factor))
    });
    let monitor = find_monitor_for_point(app, window, click);
    let (work_pos, work_size) = match monitor {
        Some(m) => {
            let work = m.work_area();
            (
                (work.position.x, work.position.y),
                (work.size.width, work.size.height),
            )
        }
        None => ((0, 0), (1920, 1080)),
    };
    let pop_size = window
        .outer_size()
        .map(|s| (s.width, s.height))
        .unwrap_or((360, 400));

    let (x, y) = match click {
        Some(point) => {
            let target = compute_popover_position(Some(point), work_pos, work_size, pop_size);
            save_pinned_tray_pos(target);
            target
        }
        None => load_pinned_tray_pos()
            .and_then(|pinned| {
                // A pinned position from a previous session must be clamped
                // to the work area of the monitor that now contains it --
                // validating only the top-left corner left the popover
                // partially off-screen (controls unreachable) after a
                // resolution/monitor change.
                let monitors = app.available_monitors().ok()?;
                let idx = rect_index_containing(pinned, &monitor_rects(&monitors))?;
                let monitor = monitors.into_iter().nth(idx)?;
                let work = monitor.work_area();
                Some(clamp_popover_position(
                    pinned,
                    (work.position.x, work.position.y),
                    (work.size.width, work.size.height),
                    pop_size,
                ))
            })
            .unwrap_or_else(|| compute_popover_position(None, work_pos, work_size, pop_size)),
    };

    let pos = tauri::Position::Physical(tauri::PhysicalPosition::new(x, y));
    record_programmatic_move();
    let _ = window.set_position(pos);
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_position(pos);

    let immediate_app = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = immediate_app.get_webview_window(TRAY_MENU_LABEL)
            && w.is_visible().unwrap_or(false)
        {
            let _ = w.set_position(pos);
            present_tray_window_with_server_time(&w);
        }
    });

    let app_handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(25));
        let main_app = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let Some(w) = main_app.get_webview_window(TRAY_MENU_LABEL)
                && w.is_visible().unwrap_or(false)
            {
                let _ = w.set_position(pos);
                present_tray_window_with_server_time(&w);
            }
            // Do not clear the flag here: suppression now expires by elapsed
            // time (see `recently_programmatically_moved`), so a compositor
            // `Moved` arriving after this 25ms reposition is still ignored.
        });
    });
}
