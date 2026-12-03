use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use tauri::{Manager, image::Image};

#[cfg(not(target_os = "linux"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

#[cfg(target_os = "linux")]
use agents_manager_claude_accounts::switcher::SwitcherStateView;

use crate::preferences_state::PreferencesState;
#[cfg(target_os = "linux")]
use crate::tray_icon::{ICON_SIZE, TrayUsageSnapshot, format_tray_tooltip, render_tray_icon};

const APP_ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");
#[cfg(not(target_os = "linux"))]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../icons/tray.png");
#[cfg(not(target_os = "linux"))]
const TRAY_ID: &str = "main-tray";

pub const TRAY_MENU_LABEL: &str = "tray-menu";
const TRAY_MENU_WIDTH: f64 = 360.0;
const TRAY_MENU_MIN_HEIGHT_PX: u32 = 120;
const TRAY_MENU_MAX_HEIGHT_PX: u32 = 400;
const TOP_BAR_MARGIN: i32 = 36;
const SCREEN_EDGE_MARGIN: i32 = 12;
const POPOVER_ANCHOR_GAP: i32 = 6;
const TRAY_POSITION_FILE: &str = "tray-position.json";
const BLUR_REOPEN_COOLDOWN: Duration = Duration::from_millis(250);

static LAST_TRAY_BLUR_HIDE: Mutex<Option<Instant>> = Mutex::new(None);
static PINNED_TRAY_POS: Mutex<Option<(i32, i32)>> = Mutex::new(None);
static PROGRAMMATIC_MOVE: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct PersistedTrayPos {
    x: i32,
    y: i32,
}

fn tray_position_path() -> Option<std::path::PathBuf> {
    crate::commands::data_dir()
        .ok()
        .map(|dir| dir.join(TRAY_POSITION_FILE))
}

fn load_tray_pos_from(path: &std::path::Path) -> Option<(i32, i32)> {
    let bytes = std::fs::read(path).ok()?;
    let pos: PersistedTrayPos = serde_json::from_slice(&bytes).ok()?;
    Some((pos.x, pos.y))
}

fn save_tray_pos_to(path: &std::path::Path, pos: (i32, i32)) -> std::io::Result<()> {
    use std::io::Write;

    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("tray position path has no parent: {}", path.display()),
        )
    })?;
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let payload = serde_json::to_vec_pretty(&PersistedTrayPos { x: pos.0, y: pos.1 })
        .map_err(std::io::Error::other)?;
    temp.write_all(&payload)?;
    temp.persist(path).map_err(|err| err.error)?;
    Ok(())
}

fn load_pinned_tray_pos() -> Option<(i32, i32)> {
    if let Ok(guard) = PINNED_TRAY_POS.lock()
        && let Some(pos) = *guard
    {
        return Some(pos);
    }

    let disk_pos = tray_position_path().and_then(|path| load_tray_pos_from(&path));
    if let Some(pos) = disk_pos
        && let Ok(mut guard) = PINNED_TRAY_POS.lock()
        && guard.is_none()
    {
        *guard = Some(pos);
    }
    disk_pos
}

fn save_pinned_tray_pos(pos: (i32, i32)) {
    let changed = if let Ok(mut guard) = PINNED_TRAY_POS.lock() {
        if *guard == Some(pos) {
            false
        } else {
            *guard = Some(pos);
            true
        }
    } else {
        false
    };

    if changed && let Some(path) = tray_position_path() {
        let _ = save_tray_pos_to(&path, pos);
    }
}

fn record_tray_blur_hide() {
    if let Ok(mut guard) = LAST_TRAY_BLUR_HIDE.lock() {
        *guard = Some(Instant::now());
    }
}

fn recently_blurred() -> bool {
    LAST_TRAY_BLUR_HIDE
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some_and(|instant| instant.elapsed() < BLUR_REOPEN_COOLDOWN)
}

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
        let _ = window.emit("tray-menu-pointer-leave", ());
        let _ = window.hide();
    }
}

#[cfg(target_os = "linux")]
fn attach_leave_listener_to_widget<R: tauri::Runtime>(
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
fn install_tray_pointer_leave_listener<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
    use gtk::prelude::Cast;

    if let Ok(gtk_win) = window.gtk_window() {
        attach_leave_listener_to_widget(gtk_win.upcast_ref::<gtk::Widget>(), window);
    }
}

#[cfg(not(target_os = "linux"))]
fn install_tray_pointer_leave_listener<R: tauri::Runtime>(_window: &tauri::WebviewWindow<R>) {}

#[cfg(target_os = "linux")]
fn present_tray_window_with_server_time<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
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
fn present_tray_window_with_server_time<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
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

fn ensure_tray_menu_window<R: tauri::Runtime>(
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

fn compute_popover_position(
    click: Option<(i32, i32)>,
    work_area_pos: (i32, i32),
    work_area_size: (u32, u32),
    popover_size: (u32, u32),
) -> (i32, i32) {
    let (work_x, work_y) = work_area_pos;
    let work_w = i32::try_from(work_area_size.0).unwrap_or(1920);
    let work_h = i32::try_from(work_area_size.1).unwrap_or(1080);
    let pop_w = i32::try_from(popover_size.0).unwrap_or(360);
    let pop_h = i32::try_from(popover_size.1).unwrap_or(400);

    let min_x = work_x + SCREEN_EDGE_MARGIN;
    let max_x = (work_x + work_w - pop_w - SCREEN_EDGE_MARGIN).max(min_x);
    let min_y = work_y + POPOVER_ANCHOR_GAP;
    let max_y = (work_y + work_h - pop_h - SCREEN_EDGE_MARGIN).max(min_y);

    match click {
        Some((click_x, click_y)) if click_x > 0 || click_y > 0 => {
            let x = (click_x - pop_w / 2).clamp(min_x, max_x);
            let y = (click_y + POPOVER_ANCHOR_GAP).clamp(min_y, max_y);
            (x, y)
        }
        _ => {
            let fallback_y = (work_y + TOP_BAR_MARGIN).clamp(min_y, max_y);
            (max_x, fallback_y)
        }
    }
}

fn find_monitor_for_point<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    window: &tauri::WebviewWindow<R>,
    point: Option<(i32, i32)>,
) -> Option<tauri::Monitor> {
    if let Some((px, py)) = point
        && (px > 0 || py > 0)
        && let Ok(monitors) = app.available_monitors()
        && let Some(found) = monitors.into_iter().find(|m| {
            let pos = m.position();
            let size = m.size();
            let w = i32::try_from(size.width).unwrap_or(i32::MAX);
            let h = i32::try_from(size.height).unwrap_or(i32::MAX);
            px >= pos.x && px < pos.x + w && py >= pos.y && py < pos.y + h
        })
    {
        return Some(found);
    }

    app.primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.current_monitor().ok().flatten())
}

pub(crate) fn toggle_tray_menu<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    click: Option<(i32, i32)>,
) {
    let Ok(window) = ensure_tray_menu_window(app) else {
        return;
    };

    if window.is_visible().unwrap_or(false) {
        let _ = window.hide();
        return;
    }

    if recently_blurred() {
        return;
    }

    let monitor = find_monitor_for_point(app, &window, click);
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
        Some((cx, cy)) if cx > 0 || cy > 0 => {
            let target = compute_popover_position(Some((cx, cy)), work_pos, work_size, pop_size);
            save_pinned_tray_pos(target);
            target
        }
        _ => load_pinned_tray_pos()
            .unwrap_or_else(|| compute_popover_position(None, work_pos, work_size, pop_size)),
    };

    let pos = tauri::Position::Physical(tauri::PhysicalPosition::new(x, y));
    PROGRAMMATIC_MOVE.store(true, Ordering::Relaxed);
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
            PROGRAMMATIC_MOVE.store(false, Ordering::Relaxed);
        });
    });
}

/// Registers the desktop system tray icon and custom React popover window.
pub fn setup_tray<R: tauri::Runtime>(app: &tauri::App<R>) -> tauri::Result<()> {
    let _ = load_pinned_tray_pos();
    let _ = ensure_tray_menu_window(app.handle());

    #[cfg(target_os = "linux")]
    {
        let initial_snapshot = TrayUsageSnapshot::Offline;
        let toggle_app = app.handle().clone();
        let open_app = app.handle().clone();
        let handle = crate::sni_tray::SniTrayHandle::spawn(
            crate::sni_tray::rgba_to_argb_icon(render_tray_icon(&initial_snapshot), ICON_SIZE),
            format_tray_tooltip(&initial_snapshot),
            std::sync::Arc::new(move |click| {
                toggle_tray_menu(&toggle_app, click);
            }),
            std::sync::Arc::new(move || {
                restore_main_window(&open_app);
            }),
        );
        let update_handle = handle.clone();
        let _ = TRAY_UPDATER.set(Box::new(move |state| {
            update_sni_from_switcher_state(&update_handle, state);
        }));
        spawn_tray_usage_sync(handle);
    }

    #[cfg(not(target_os = "linux"))]
    {
        let mut tray = TrayIconBuilder::with_id(TRAY_ID)
            .tooltip("Agents Manager")
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left | MouseButton::Right,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    toggle_tray_menu(tray.app_handle(), None);
                }
            });

        let tray_icon = Image::from_bytes(TRAY_ICON_PNG)
            .ok()
            .or_else(|| app.default_window_icon().cloned());
        if let Some(icon) = tray_icon {
            tray = tray.icon(icon);
        }

        tray.build(app)?;
    }

    if let Some(window) = app.get_webview_window("main")
        && let Ok(app_icon) = Image::from_bytes(APP_ICON_PNG)
    {
        let _ = window.set_icon(app_icon);
    }

    #[cfg(all(debug_assertions, target_os = "linux"))]
    ensure_dev_desktop_entry();

    Ok(())
}

#[cfg(target_os = "linux")]
type TrayUpdater = Box<dyn Fn(&SwitcherStateView) + Send + Sync>;

#[cfg(target_os = "linux")]
static TRAY_UPDATER: std::sync::OnceLock<TrayUpdater> = std::sync::OnceLock::new();

/// Updates the system tray icon and tooltip if the tray has been initialized.
#[cfg(target_os = "linux")]
pub fn notify_switcher_state(state: &SwitcherStateView) {
    if let Some(updater) = TRAY_UPDATER.get() {
        updater(state);
    }
}

/// Converts a Claude switcher state view into a tray usage snapshot.
#[cfg(target_os = "linux")]
pub fn snapshot_from_switcher_state(state: &SwitcherStateView) -> TrayUsageSnapshot {
    let active_account = state.accounts.iter().find(|a| a.active).or_else(|| {
        state
            .active_account_id
            .as_deref()
            .and_then(|id| state.accounts.iter().find(|a| a.uuid == id))
    });

    let Some(account) = active_account else {
        return TrayUsageSnapshot::Offline;
    };
    let Some(usage) = account.usage.as_ref() else {
        return TrayUsageSnapshot::Offline;
    };
    if usage.session.is_none() && usage.weekly.is_none() {
        return TrayUsageSnapshot::Offline;
    }

    let display_name = account.display_name.trim();
    let email = account.email.trim();
    let account_label = if !display_name.is_empty() {
        display_name.to_owned()
    } else if !email.is_empty() {
        email.to_owned()
    } else {
        account.uuid.clone()
    };

    TrayUsageSnapshot::Active {
        account_label,
        five_hour: usage.session,
        seven_day: usage.weekly,
    }
}

#[cfg(target_os = "linux")]
fn update_sni_from_switcher_state(
    handle: &crate::sni_tray::SniTrayHandle,
    state: &SwitcherStateView,
) {
    let snapshot = snapshot_from_switcher_state(state);
    let icon = crate::sni_tray::rgba_to_argb_icon(render_tray_icon(&snapshot), ICON_SIZE);
    let tooltip = format_tray_tooltip(&snapshot);
    handle.update(icon, tooltip);
}

#[cfg(target_os = "linux")]
fn spawn_tray_usage_sync(handle: crate::sni_tray::SniTrayHandle) {
    let _ = std::thread::Builder::new()
        .name("tray-usage-sync".to_owned())
        .spawn(move || {
            if let Ok(state) = crate::commands::claude_switcher::read_current_state() {
                update_sni_from_switcher_state(&handle, &state);
            }

            loop {
                if handle.is_closed() {
                    break;
                }
                if let Ok(state) = crate::commands::claude_switcher::refresh_active_account_quota()
                    .or_else(|_| crate::commands::claude_switcher::read_current_state())
                {
                    update_sni_from_switcher_state(&handle, &state);
                }
                std::thread::sleep(Duration::from_secs(300));
            }
        });
}

#[cfg(all(debug_assertions, target_os = "linux"))]
fn ensure_dev_desktop_entry() {
    let Some(base_dirs) = directories::BaseDirs::new() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = write_dev_desktop_entry_in(base_dirs.data_local_dir(), &exe);
}

#[cfg(all(debug_assertions, target_os = "linux"))]
fn write_dev_desktop_entry_in(
    data_local_dir: &std::path::Path,
    exe: &std::path::Path,
) -> std::io::Result<()> {
    let icon_dir = data_local_dir.join("icons/hicolor/512x512/apps");
    let icon_path = icon_dir.join("agents-manager.png");
    if std::fs::read(&icon_path).ok().as_deref() != Some(APP_ICON_PNG) {
        std::fs::create_dir_all(&icon_dir)?;
        std::fs::write(&icon_path, APP_ICON_PNG)?;
    }

    let apps_dir = data_local_dir.join("applications");
    let desktop_path = apps_dir.join("dev.agentsmanager.app.desktop");
    let desktop_content = format!(
        "[Desktop Entry]\nType=Application\nName=Agents Manager\nComment=Manage local and remote AI coding agent configurations\nExec=env GDK_BACKEND=x11 {}\nIcon=agents-manager\nTerminal=false\nCategories=Development;Utility;\nStartupWMClass=agents-manager\n",
        exe.display(),
    );
    if std::fs::read_to_string(&desktop_path).ok().as_deref() != Some(desktop_content.as_str()) {
        std::fs::create_dir_all(&apps_dir)?;
        std::fs::write(&desktop_path, desktop_content)?;
    }
    Ok(())
}

/// Intercepts `main` close requests to hide to tray and auto-hides `tray-menu` on blur.
pub fn handle_window_event<R: tauri::Runtime>(
    window: &tauri::Window<R>,
    event: &tauri::WindowEvent,
) {
    if window.label() == "main"
        && let tauri::WindowEvent::CloseRequested { api, .. } = event
        && window.state::<PreferencesState>().minimize_to_tray()
    {
        api.prevent_close();
        let _ = window.hide();
        return;
    }

    if window.label() == TRAY_MENU_LABEL {
        match event {
            tauri::WindowEvent::Moved(pos) => {
                if !PROGRAMMATIC_MOVE.load(Ordering::Relaxed)
                    && window.is_visible().unwrap_or(false)
                {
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

#[cfg(all(test, debug_assertions, target_os = "linux"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dev_desktop_entry_writes_icon_and_desktop_file() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("agents-manager");
        write_dev_desktop_entry_in(temp.path(), &exe).unwrap();

        let icon = temp
            .path()
            .join("icons/hicolor/512x512/apps/agents-manager.png");
        let desktop = temp
            .path()
            .join("applications/dev.agentsmanager.app.desktop");

        assert_eq!(std::fs::read(&icon).unwrap(), APP_ICON_PNG);
        let content = std::fs::read_to_string(&desktop).unwrap();
        assert!(content.contains("Icon=agents-manager"));
        assert!(content.contains("StartupWMClass=agents-manager"));
        assert!(content.contains(&format!("Exec=env GDK_BACKEND=x11 {}", exe.display())));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod positioning_tests {
    use super::*;

    #[test]
    fn compute_popover_position_anchors_near_click_and_clamps_to_monitor() {
        // Click near top-right bar clamps right edge inside work area margin and places top at y + gap.
        let pos = compute_popover_position(Some((1880, 32)), (0, 32), (1920, 1048), (320, 400));
        assert_eq!(
            pos,
            (1920 - 320 - SCREEN_EDGE_MARGIN, 32 + POPOVER_ANCHOR_GAP)
        );

        // Click near center of top bar centers popover horizontally around click_x and opens below panel y.
        let centered =
            compute_popover_position(Some((1000, 32)), (0, 32), (1920, 1048), (320, 400));
        assert_eq!(centered, (1000 - 160, 32 + POPOVER_ANCHOR_GAP));

        // Click near left edge of work area (with left dock inset) clamps to work_x + SCREEN_EDGE_MARGIN.
        let left_clamped =
            compute_popover_position(Some((90, 32)), (70, 32), (1850, 1048), (320, 400));
        assert_eq!(
            left_clamped,
            (70 + SCREEN_EDGE_MARGIN, 32 + POPOVER_ANCHOR_GAP)
        );

        // Click near bottom edge clamps y so popover fits inside work area.
        let bottom_clamped =
            compute_popover_position(Some((1000, 1060)), (0, 32), (1920, 1048), (320, 400));
        assert_eq!(
            bottom_clamped,
            (1000 - 160, 32 + 1048 - 400 - SCREEN_EDGE_MARGIN)
        );

        // (0, 0) or None falls back to top-right anchor.
        let fallback_zero =
            compute_popover_position(Some((0, 0)), (100, 50), (1920, 1080), (320, 400));
        assert_eq!(
            fallback_zero,
            (100 + 1920 - 320 - SCREEN_EDGE_MARGIN, 50 + TOP_BAR_MARGIN)
        );
        let fallback_none = compute_popover_position(None, (0, 0), (1920, 1080), (320, 400));
        assert_eq!(
            fallback_none,
            (1920 - 320 - SCREEN_EDGE_MARGIN, TOP_BAR_MARGIN)
        );
    }

    #[test]
    fn tray_position_round_trips_to_disk() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("nested/tray-position.json");

        assert_eq!(load_tray_pos_from(&path), None);

        save_tray_pos_to(&path, (1420, 38)).unwrap();
        assert_eq!(load_tray_pos_from(&path), Some((1420, 38)));

        save_tray_pos_to(&path, (980, 44)).unwrap();
        assert_eq!(load_tray_pos_from(&path), Some((980, 44)));

        std::fs::write(&path, "not-valid-json").unwrap();
        assert_eq!(load_tray_pos_from(&path), None);
    }
}

#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod snapshot_tests {
    use super::*;
    use agents_manager_claude_accounts::switcher::{AccountUsage, SwitcherAccount};

    fn make_account(
        uuid: &str,
        display_name: &str,
        email: &str,
        active: bool,
        usage: Option<AccountUsage>,
    ) -> SwitcherAccount {
        SwitcherAccount {
            uuid: uuid.to_owned(),
            org_uuid: "org-1".to_owned(),
            display_name: display_name.to_owned(),
            email: email.to_owned(),
            plan: "pro".to_owned(),
            active,
            usage,
            problem: None,
        }
    }

    fn make_usage(session: Option<f64>, weekly: Option<f64>) -> AccountUsage {
        AccountUsage {
            session,
            session_reset: None,
            weekly,
            weekly_reset: None,
            checked_at: "2026-12-01T13:00:00Z".to_owned(),
        }
    }

    fn make_state(
        accounts: Vec<SwitcherAccount>,
        active_account_id: Option<&str>,
    ) -> SwitcherStateView {
        SwitcherStateView {
            accounts,
            active_account_id: active_account_id.map(str::to_owned),
            ssh_import: false,
            last_switch_at: None,
            desktop_running: false,
        }
    }

    #[test]
    fn active_account_with_usage_returns_active_snapshot() {
        let state = make_state(
            vec![make_account(
                "acct-1",
                "  Work  ",
                "work@example.com",
                true,
                Some(make_usage(Some(42.5), Some(15.0))),
            )],
            Some("acct-1"),
        );

        assert_eq!(
            snapshot_from_switcher_state(&state),
            TrayUsageSnapshot::Active {
                account_label: "Work".to_owned(),
                five_hour: Some(42.5),
                seven_day: Some(15.0),
            }
        );
    }

    #[test]
    fn active_account_without_usage_or_windows_returns_offline() {
        let no_usage = make_state(
            vec![make_account(
                "acct-1",
                "Work",
                "work@example.com",
                true,
                None,
            )],
            Some("acct-1"),
        );
        assert_eq!(
            snapshot_from_switcher_state(&no_usage),
            TrayUsageSnapshot::Offline
        );

        let empty_windows = make_state(
            vec![make_account(
                "acct-1",
                "Work",
                "work@example.com",
                true,
                Some(make_usage(None, None)),
            )],
            Some("acct-1"),
        );
        assert_eq!(
            snapshot_from_switcher_state(&empty_windows),
            TrayUsageSnapshot::Offline
        );
    }

    #[test]
    fn no_active_account_returns_offline() {
        let state = make_state(
            vec![make_account(
                "acct-1",
                "Work",
                "work@example.com",
                false,
                Some(make_usage(Some(25.0), Some(10.0))),
            )],
            None,
        );
        assert_eq!(
            snapshot_from_switcher_state(&state),
            TrayUsageSnapshot::Offline
        );
    }

    #[test]
    fn label_falls_back_from_display_name_to_email_then_uuid() {
        let email_fallback = make_state(
            vec![make_account(
                "acct-1",
                "   ",
                "  user@example.com ",
                true,
                Some(make_usage(Some(10.0), None)),
            )],
            Some("acct-1"),
        );
        assert_eq!(
            snapshot_from_switcher_state(&email_fallback),
            TrayUsageSnapshot::Active {
                account_label: "user@example.com".to_owned(),
                five_hour: Some(10.0),
                seven_day: None,
            }
        );

        let uuid_fallback = make_state(
            vec![make_account(
                "acct-1",
                "",
                "   ",
                true,
                Some(make_usage(None, Some(30.0))),
            )],
            Some("acct-1"),
        );
        assert_eq!(
            snapshot_from_switcher_state(&uuid_fallback),
            TrayUsageSnapshot::Active {
                account_label: "acct-1".to_owned(),
                five_hour: None,
                seven_day: Some(30.0),
            }
        );
    }

    #[test]
    fn falls_back_to_active_account_id_when_active_flag_is_false() {
        let state = make_state(
            vec![
                make_account(
                    "acct-1",
                    "First",
                    "first@example.com",
                    false,
                    Some(make_usage(Some(5.0), Some(10.0))),
                ),
                make_account(
                    "acct-2",
                    "Second",
                    "second@example.com",
                    false,
                    Some(make_usage(Some(60.0), Some(20.0))),
                ),
            ],
            Some("acct-2"),
        );

        assert_eq!(
            snapshot_from_switcher_state(&state),
            TrayUsageSnapshot::Active {
                account_label: "Second".to_owned(),
                five_hour: Some(60.0),
                seven_day: Some(20.0),
            }
        );
    }
}
