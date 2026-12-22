use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[cfg(any(target_os = "linux", all(test, unix)))]
use std::collections::HashMap;
#[cfg(unix)]
use std::sync::{Arc, OnceLock, atomic::AtomicU64, atomic::AtomicUsize};

use tauri::{Manager, image::Image};

#[cfg(not(target_os = "linux"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

#[cfg(all(test, unix))]
use agents_manager_claude_accounts::switcher::SwitcherAccount;
#[cfg(unix)]
use agents_manager_claude_accounts::switcher::SwitcherStateView;

use crate::preferences_state::PreferencesState;

mod sync;

#[cfg(all(unix, not(target_os = "linux")))]
use crate::tray_icon::{
    ICON_SIZE, render_loading_frame, render_switching_frame, render_tray_icon_rgba,
    render_tray_icon_rgba_with_palette,
};
#[cfg(unix)]
use crate::tray_icon::{
    LOADING_TOOLTIP, SWITCH_ANIMATION_FRAMES, SWITCHING_TOOLTIP, TrayUsageSnapshot,
    format_tray_tooltip, resolve_weekly_bottleneck,
};
#[cfg(target_os = "linux")]
use crate::tray_icon::{
    render_loading_frame_set, render_switching_frame_set, render_tray_icon_set,
    render_tray_icon_set_with_palette,
};
pub use sync::{
    get_tray_icon_state, set_primary_tray_account, sync_tray_favorites, sync_tray_gauge_palettes,
    sync_tray_gauge_thresholds, sync_tray_monitor_metrics, sync_tray_weekly_bottleneck_providers,
    toggle_extra_tray_icons, toggle_monitor_tray_icons,
};

const APP_ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");
#[cfg(not(unix))]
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
const DOUBLE_CLICK_WINDOW: Duration = Duration::from_millis(400);
const PROGRAMMATIC_HIDE_BLUR_GUARD: Duration = Duration::from_millis(150);

static LAST_TRAY_BLUR_HIDE: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_TRAY_CLICK_AT: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_PROGRAMMATIC_HIDE: Mutex<Option<Instant>> = Mutex::new(None);
static PINNED_TRAY_POS: Mutex<Option<(i32, i32)>> = Mutex::new(None);
static PROGRAMMATIC_MOVE: AtomicBool = AtomicBool::new(false);
/// Late `Moved` events (compositor repositioning after our move) are
/// suppressed for this long instead of the old fixed 25ms flag window.
const PROGRAMMATIC_MOVE_SUPPRESS: Duration = Duration::from_millis(500);
static LAST_PROGRAMMATIC_MOVE: Mutex<Option<Instant>> = Mutex::new(None);

fn record_programmatic_move() {
    PROGRAMMATIC_MOVE.store(true, Ordering::Relaxed);
    if let Ok(mut guard) = LAST_PROGRAMMATIC_MOVE.lock() {
        *guard = Some(Instant::now());
    }
}

fn recently_programmatically_moved() -> bool {
    PROGRAMMATIC_MOVE.load(Ordering::Relaxed)
        && LAST_PROGRAMMATIC_MOVE
            .lock()
            .ok()
            .and_then(|guard| *guard)
            .is_some_and(|instant| instant.elapsed() < PROGRAMMATIC_MOVE_SUPPRESS)
}
#[cfg(target_os = "linux")]
static NEXT_SNI_BUS_SEQ: AtomicU64 = AtomicU64::new(2);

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
    if recently_programmatically_hidden() {
        return;
    }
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

fn record_programmatic_hide() {
    if let Ok(mut guard) = LAST_PROGRAMMATIC_HIDE.lock() {
        *guard = Some(Instant::now());
    }
}

fn recently_programmatically_hidden() -> bool {
    LAST_PROGRAMMATIC_HIDE
        .lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some_and(|instant| instant.elapsed() < PROGRAMMATIC_HIDE_BLUR_GUARD)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayClickAction {
    Ignore,
    OpenMenu,
    CloseMenu,
    ToggleExtraAccounts,
}

fn decide_tray_click_action(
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

/// Clamps a top-left position so the whole popover fits inside the work area
/// (same bounds `compute_popover_position` applies to click positions).
fn clamp_popover_position(
    pos: (i32, i32),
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
    (pos.0.clamp(min_x, max_x), pos.1.clamp(min_y, max_y))
}

/// Converts a StatusNotifierItem point (logical pixels) to physical space
/// using the scale of the monitor that contains the point in logical space:
/// `physical = monitor_physical_origin + (logical - monitor_logical_origin) * monitor_scale`,
/// where a monitor's logical origin/size are its physical ones divided by its
/// own scale. Using the popover window's scale for every monitor misplaces
/// the popover on mixed-DPI setups where the clicked monitor differs from
/// the window's monitor. Returns `None` when no monitor contains the point,
/// so callers can fall back to the window-scale conversion.
///
/// Limitation: deriving logical origins as `physical_origin / scale` assumes
/// the logical layout is the physical layout scaled per monitor. A compositor
/// with a fully independent mixed-DPI logical layout (contiguous logical
/// stacking across different scales) is not perfectly modelled; under the
/// forced-XWayland configuration the app uses on Linux all monitors share one
/// scale, where this reduces to the previous absolute conversion.
fn sni_logical_to_physical(
    point: (i32, i32),
    monitors: &[(i32, i32, u32, u32, f64)],
) -> Option<(i32, i32)> {
    let valid_scale = |s: f64| if s.is_finite() && s > 0.0 { s } else { 1.0 };
    for &(x, y, w, h, scale_factor) in monitors {
        let scale = valid_scale(scale_factor);
        let logical_origin = (
            (f64::from(x) / scale).round() as i32,
            (f64::from(y) / scale).round() as i32,
        );
        let logical_size = (
            (f64::from(w) / scale).round() as i32,
            (f64::from(h) / scale).round() as i32,
        );
        if point.0 >= logical_origin.0
            && point.0 < logical_origin.0.saturating_add(logical_size.0)
            && point.1 >= logical_origin.1
            && point.1 < logical_origin.1.saturating_add(logical_size.1)
        {
            let convert = |physical_origin: i32, logical: i32, logical_origin: i32| {
                #[allow(clippy::cast_possible_truncation)]
                {
                    (f64::from(physical_origin)
                        + (f64::from(logical - logical_origin) * scale).round())
                    .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
                }
            };
            return Some((
                convert(x, point.0, logical_origin.0),
                convert(y, point.1, logical_origin.1),
            ));
        }
    }
    None
}

/// Converts a StatusNotifierItem point (logical pixels) to physical space.
fn sni_point_to_physical(point: (i32, i32), scale_factor: f64) -> (i32, i32) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    #[allow(clippy::cast_possible_truncation)]
    let convert = |v: i32| {
        (f64::from(v) * scale)
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
    };
    (convert(point.0), convert(point.1))
}

/// Index of the first rect `(x, y, w, h)` containing `point`.
fn rect_index_containing(point: (i32, i32), rects: &[(i32, i32, u32, u32)]) -> Option<usize> {
    let (px, py) = point;
    rects.iter().position(|&(x, y, w, h)| {
        let w = i32::try_from(w).unwrap_or(i32::MAX);
        let h = i32::try_from(h).unwrap_or(i32::MAX);
        px >= x && px < x.saturating_add(w) && py >= y && py < y.saturating_add(h)
    })
}

fn monitor_rects(monitors: &[tauri::Monitor]) -> Vec<(i32, i32, u32, u32)> {
    monitors
        .iter()
        .map(|m| {
            let pos = m.position();
            let size = m.size();
            (pos.x, pos.y, size.width, size.height)
        })
        .collect()
}

fn find_monitor_for_point<R: tauri::Runtime>(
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

fn show_tray_menu<R: tauri::Runtime>(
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
        if let Ok(mut guard) = TRAY_CONTROLLER.lock() {
            *guard = Some(TrayController::new(
                PrimaryTrayTarget(handle.clone()),
                toggle_cb,
                open_main_cb,
            ));
        }
        spawn_tray_usage_sync(app.handle().clone(), move || handle.is_closed());
        crate::tray_shortcut::spawn_tray_dbus_control(app.handle().clone());
    }

    let initial_shortcut = app.state::<PreferencesState>().tray_shortcut();
    let _ = crate::tray_shortcut::sync_tray_shortcut(initial_shortcut.as_deref());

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
            spawn_tray_usage_sync(app.handle().clone(), move || sink.is_closed());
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

/// Prefix of legacy sign-in `.desktop` handlers.
#[cfg(target_os = "linux")]
const LEGACY_LOGIN_ENTRY_PREFIX: &str = "agents-manager-claude-login-";

/// Removes legacy sign-in handlers and stale `mimeapps.list` defaults.
#[cfg(target_os = "linux")]
fn cleanup_legacy_desktop_entries() {
    let Some(base_dirs) = directories::BaseDirs::new() else {
        return;
    };
    let apps_dir = base_dirs.data_local_dir().join("applications");
    remove_legacy_login_entries_in(&apps_dir);
    for mimeapps in [
        base_dirs.config_dir().join("mimeapps.list"),
        apps_dir.join("mimeapps.list"),
    ] {
        let _ = strip_legacy_login_associations(&mimeapps);
    }
}

#[cfg(target_os = "linux")]
fn remove_legacy_login_entries_in(apps_dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(apps_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(LEGACY_LOGIN_ENTRY_PREFIX) && name.ends_with(".desktop") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(target_os = "linux")]
fn strip_legacy_login_associations(mimeapps: &std::path::Path) -> std::io::Result<()> {
    let content = match std::fs::read_to_string(mimeapps) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !content.contains(LEGACY_LOGIN_ENTRY_PREFIX) {
        return Ok(());
    }
    let mut kept = String::with_capacity(content.len());
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            kept.push_str(line);
            kept.push('\n');
            continue;
        };
        let handlers: Vec<&str> = value
            .split(';')
            .filter(|handler| !handler.trim().starts_with(LEGACY_LOGIN_ENTRY_PREFIX))
            .collect();
        if handlers.iter().all(|handler| handler.trim().is_empty()) {
            continue;
        }
        kept.push_str(key);
        kept.push('=');
        kept.push_str(&handlers.join(";"));
        kept.push('\n');
    }
    std::fs::write(mimeapps, kept)
}

#[cfg(target_os = "linux")]
type TrayFrame = Vec<crate::sni_tray::ArgbIcon>;

#[cfg(target_os = "linux")]
#[derive(Clone)]
struct PrimaryTrayTarget(crate::sni_tray::SniTrayHandle);

#[cfg(target_os = "linux")]
impl PrimaryTrayTarget {
    fn update_snapshot(
        &self,
        snapshot: &TrayUsageSnapshot,
        bottleneck: bool,
        tooltip: String,
        palette: Option<&crate::tray_accounts::ProviderGaugePalette>,
        thresholds: agents_manager_claude_accounts::quota_icon::QuotaThresholds,
    ) {
        let icons = crate::sni_tray::rgba_set_to_argb_icons(render_tray_icon_set_with_palette(
            snapshot, bottleneck, palette, thresholds,
        ));
        self.0.update(icons, tooltip);
    }

    fn update_frame(&self, frame: &TrayFrame, tooltip: &str) {
        self.0.update(frame.clone(), tooltip.to_owned());
    }

    fn is_closed(&self) -> bool {
        self.0.is_closed()
    }
}

#[cfg(target_os = "linux")]
fn render_switching_cached_frame(frame_index: usize) -> TrayFrame {
    crate::sni_tray::rgba_set_to_argb_icons(render_switching_frame_set(frame_index))
}

#[cfg(target_os = "linux")]
fn render_loading_cached_frame(frame_index: usize) -> TrayFrame {
    crate::sni_tray::rgba_set_to_argb_icons(render_loading_frame_set(frame_index))
}

#[cfg(all(unix, not(target_os = "linux")))]
type TrayFrame = Vec<u8>;

#[cfg(all(unix, not(target_os = "linux")))]
trait NativeTraySink: Send + Sync {
    fn update_rgba(&self, rgba: Vec<u8>, tooltip: &str);
    fn is_closed(&self) -> bool;
}

#[cfg(all(unix, not(target_os = "linux")))]
struct TauriTraySink<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
}

#[cfg(all(unix, not(target_os = "linux")))]
impl<R: tauri::Runtime> NativeTraySink for TauriTraySink<R> {
    fn update_rgba(&self, rgba: Vec<u8>, tooltip: &str) {
        if let Some(tray) = self.app.tray_by_id(TRAY_ID) {
            let image = Image::new_owned(rgba, ICON_SIZE, ICON_SIZE);
            let _ = tray.set_icon(Some(image));
            let _ = tray.set_tooltip(Some(tooltip));
        }
    }

    fn is_closed(&self) -> bool {
        self.app.tray_by_id(TRAY_ID).is_none()
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
#[derive(Clone)]
struct PrimaryTrayTarget(Arc<dyn NativeTraySink>);

#[cfg(all(unix, not(target_os = "linux")))]
impl PrimaryTrayTarget {
    fn update_snapshot(
        &self,
        snapshot: &TrayUsageSnapshot,
        bottleneck: bool,
        tooltip: String,
        palette: Option<&crate::tray_accounts::ProviderGaugePalette>,
        thresholds: agents_manager_claude_accounts::quota_icon::QuotaThresholds,
    ) {
        let rgba = render_tray_icon_rgba_with_palette(snapshot, bottleneck, palette, thresholds);
        self.0.update_rgba(rgba, &tooltip);
    }

    fn update_frame(&self, frame: &TrayFrame, tooltip: &str) {
        self.0.update_rgba(frame.clone(), tooltip);
    }

    fn is_closed(&self) -> bool {
        self.0.is_closed()
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
fn render_switching_cached_frame(frame_index: usize) -> TrayFrame {
    render_switching_frame(frame_index)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn render_loading_cached_frame(frame_index: usize) -> TrayFrame {
    render_loading_frame(frame_index)
}

#[cfg(unix)]
pub(super) struct TrayController {
    primary: PrimaryTrayTarget,
    primary_key_rendered: Option<String>,
    primary_weekly_bottleneck: bool,
    store: crate::tray_accounts::MultiProviderTrayStore,
    config: crate::tray_accounts::PersistedTrayIconsConfig,
    gauge_palettes: std::collections::HashMap<String, crate::tray_accounts::ProviderGaugePalette>,
    gauge_thresholds: Option<crate::tray_accounts::ProviderGaugeThresholds>,
    #[cfg(target_os = "linux")]
    extra_handles: Vec<(String, crate::sni_tray::SniTrayHandle)>,
    #[cfg(target_os = "linux")]
    extra_weekly_bottlenecks: HashMap<String, bool>,
    #[cfg(target_os = "linux")]
    monitor_handles: Vec<(String, crate::sni_tray::SniTrayHandle)>,
    #[cfg(target_os = "linux")]
    monitor_snapshot: crate::system_monitor::SystemMetricsSnapshot,
    #[cfg(target_os = "linux")]
    toggle_cb: crate::sni_tray::ToggleCallback,
    #[cfg(target_os = "linux")]
    open_main_cb: crate::sni_tray::OpenMainCallback,
}

#[cfg(unix)]
pub(super) fn load_tray_icons_config() -> crate::tray_accounts::PersistedTrayIconsConfig {
    crate::tray_accounts::tray_icons_config_path()
        .map(|path| crate::tray_accounts::load_tray_icons_config_from(&path))
        .unwrap_or_default()
}

#[cfg(unix)]
pub(super) fn persist_tray_icons_config(config: &crate::tray_accounts::PersistedTrayIconsConfig) {
    if let Some(path) = crate::tray_accounts::tray_icons_config_path() {
        let _ = crate::tray_accounts::save_tray_icons_config_to(&path, config);
    }
}

#[cfg(unix)]
impl TrayController {
    #[cfg(target_os = "linux")]
    fn new(
        primary: PrimaryTrayTarget,
        toggle_cb: crate::sni_tray::ToggleCallback,
        open_main_cb: crate::sni_tray::OpenMainCallback,
    ) -> Self {
        Self {
            primary,
            primary_key_rendered: None,
            primary_weekly_bottleneck: false,
            store: crate::tray_accounts::MultiProviderTrayStore::default(),
            config: load_tray_icons_config(),
            gauge_palettes: load_tray_icons_config().gauge_palettes,
            gauge_thresholds: load_tray_icons_config().gauge_thresholds,
            extra_handles: Vec::new(),
            extra_weekly_bottlenecks: HashMap::new(),
            monitor_handles: Vec::new(),
            monitor_snapshot: crate::system_monitor::SystemMetricsSnapshot::default(),
            toggle_cb,
            open_main_cb,
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn new(primary: PrimaryTrayTarget) -> Self {
        Self {
            primary,
            primary_key_rendered: None,
            primary_weekly_bottleneck: false,
            store: crate::tray_accounts::MultiProviderTrayStore::default(),
            config: load_tray_icons_config(),
            gauge_palettes: load_tray_icons_config().gauge_palettes,
            gauge_thresholds: load_tray_icons_config().gauge_thresholds,
        }
    }

    fn sync_state(&mut self, state: SwitcherStateView) {
        self.store.claude = Some(state);
        self.reconcile_all();
    }

    fn sync_codex(&mut self, accounts: Vec<crate::codex_accounts::CodexAccount>) {
        self.store.codex = accounts;
        self.reconcile_all();
    }

    fn sync_platon(&mut self, accounts: Vec<crate::platon_accounts::PlatonAccount>) {
        self.store.platon = accounts;
        self.reconcile_all();
    }

    fn sync_meta(&mut self, accounts: Vec<crate::meta_accounts::MetaAccount>) {
        self.store.meta = accounts;
        self.reconcile_all();
    }

    fn sync_openrouter(&mut self, accounts: Vec<crate::openrouter_accounts::OpenRouterAccount>) {
        self.store.openrouter = accounts;
        self.reconcile_all();
    }

    fn set_primary_account(&mut self, account_key: Option<String>) {
        let normalized = crate::tray_accounts::normalize_account_key(account_key);
        if self.config.primary_account_key != normalized {
            self.config.primary_account_key = normalized;
            persist_tray_icons_config(&self.config);
        }
        self.reconcile_all();
    }

    fn set_gauge_palettes(
        &mut self,
        palettes: std::collections::HashMap<String, crate::tray_accounts::ProviderGaugePalette>,
    ) {
        let normalized = crate::tray_accounts::normalize_gauge_palettes(palettes);
        if self.gauge_palettes != normalized {
            self.gauge_palettes = normalized.clone();
            self.config.gauge_palettes = normalized;
            persist_tray_icons_config(&self.config);
        }
        self.reconcile_all();
    }

    fn set_gauge_thresholds(&mut self, thresholds: crate::tray_accounts::ProviderGaugeThresholds) {
        let normalized = thresholds.normalized();
        let next = if normalized.is_default() {
            None
        } else {
            Some(normalized)
        };
        if self.gauge_thresholds != next {
            self.gauge_thresholds = next;
            self.config.gauge_thresholds = next;
            persist_tray_icons_config(&self.config);
        }
        self.reconcile_all();
    }

    fn quota_thresholds(&self) -> agents_manager_claude_accounts::quota_icon::QuotaThresholds {
        match self.gauge_thresholds.as_ref() {
            Some(thresholds) => thresholds.to_quota_thresholds(),
            None => agents_manager_claude_accounts::quota_icon::QuotaThresholds::default(),
        }
    }

    fn set_weekly_bottleneck_providers(&mut self, providers: Vec<String>) {
        let normalized = crate::tray_accounts::normalize_weekly_bottleneck_providers(providers);
        if self.config.weekly_bottleneck_providers.as_deref() != Some(normalized.as_slice()) {
            self.config.weekly_bottleneck_providers = Some(normalized);
            persist_tray_icons_config(&self.config);
        }
        // Hysteresis state is only valid under the provider set it was resolved with.
        self.primary_weekly_bottleneck = false;
        #[cfg(target_os = "linux")]
        self.extra_weekly_bottlenecks.clear();
        self.reconcile_all();
    }

    fn set_favorites(&mut self, favorites: Vec<String>) {
        let normalized = crate::tray_accounts::normalize_favorite_keys(favorites);
        if self.config.favorite_account_keys != normalized {
            self.config.favorite_account_keys = normalized;
            persist_tray_icons_config(&self.config);
        }
        self.reconcile_all();
    }

    fn set_monitor_metrics(&mut self, metrics: Vec<String>) {
        let normalized = crate::tray_accounts::normalize_monitor_metric_keys(metrics);
        if self.config.monitor_metric_keys != normalized {
            self.config.monitor_metric_keys = normalized;
            persist_tray_icons_config(&self.config);
        }
        self.reconcile_all();
    }

    #[cfg(target_os = "linux")]
    fn update_monitor_snapshot(&mut self, snapshot: &crate::system_monitor::SystemMetricsSnapshot) {
        self.monitor_snapshot = snapshot.clone();
        self.reconcile_monitor_icons();
    }

    #[cfg(target_os = "linux")]
    fn toggle_extras(&mut self) {
        self.config.extras_expanded = !self.config.extras_expanded;
        persist_tray_icons_config(&self.config);
        self.reconcile_all();
    }

    #[cfg(target_os = "linux")]
    fn toggle_monitor_icons(&mut self) {
        self.config.monitor_icons_expanded = !self.config.monitor_icons_expanded;
        persist_tray_icons_config(&self.config);
        self.reconcile_all();
    }

    fn current_icon_state(&self) -> crate::tray_accounts::TrayIconState {
        let effective = self
            .store
            .resolve_primary(
                self.config.primary_account_key.as_deref(),
                Some(&self.config),
            )
            .map(|entry| entry.key);
        let extras = self.store.resolve_extras(
            effective.as_deref(),
            &self.config.favorite_account_keys,
            Some(&self.config),
        );
        crate::tray_accounts::TrayIconState {
            primary_account_key: self.config.primary_account_key.clone(),
            effective_primary_account_key: effective,
            extras_expanded: cfg!(target_os = "linux") && self.config.extras_expanded,
            can_expand_extras: cfg!(target_os = "linux") && !extras.is_empty(),
            monitor_icons_expanded: cfg!(target_os = "linux") && self.config.monitor_icons_expanded,
            can_expand_monitor_icons: cfg!(target_os = "linux")
                && !self.config.monitor_metric_keys.is_empty(),
        }
    }

    fn reconcile_all(&mut self) {
        let primary_entry = self.store.resolve_primary(
            self.config.primary_account_key.as_deref(),
            Some(&self.config),
        );
        let effective_key = primary_entry.as_ref().map(|entry| entry.key.clone());
        if effective_key != self.primary_key_rendered {
            self.primary_weekly_bottleneck = false;
            self.primary_key_rendered = effective_key.clone();
        }
        let primary_palette = primary_entry.as_ref().and_then(|entry| {
            crate::tray_accounts::palette_for_key(&self.gauge_palettes, &entry.key).cloned()
        });
        let thresholds = self.quota_thresholds();
        let (primary_snapshot, primary_tooltip) = match primary_entry {
            Some(entry) => (entry.snapshot, entry.tooltip),
            None => (
                TrayUsageSnapshot::Offline,
                format_tray_tooltip(&TrayUsageSnapshot::Offline),
            ),
        };
        let has_usage_data = primary_snapshot.has_usage_data();
        let prev_has_usage_data = HAS_PRIMARY_USAGE_DATA.swap(has_usage_data, Ordering::SeqCst);
        if has_usage_data
            && !prev_has_usage_data
            && SWITCHING_COUNT.load(Ordering::SeqCst) == 0
            && LOADING_COUNT.load(Ordering::SeqCst) > 0
        {
            // Stop any active loading spinner immediately now that usage data is available.
            ANIM_GEN.fetch_add(1, Ordering::SeqCst);
        }
        let bottleneck =
            resolve_weekly_bottleneck(&primary_snapshot, self.primary_weekly_bottleneck);
        self.primary_weekly_bottleneck = bottleneck;
        if !is_tray_animating() {
            self.primary.update_snapshot(
                &primary_snapshot,
                bottleneck,
                primary_tooltip,
                primary_palette.as_ref(),
                thresholds,
            );
        }
        #[cfg(target_os = "linux")]
        self.reconcile_extras(effective_key.as_deref());
        #[cfg(target_os = "linux")]
        self.reconcile_monitor_icons();
    }

    #[cfg(target_os = "linux")]
    fn reconcile_extras(&mut self, effective_primary_key: Option<&str>) {
        if !self.config.extras_expanded {
            for (_, handle) in self.extra_handles.drain(..) {
                handle.shutdown();
            }
            self.extra_weekly_bottlenecks.clear();
            return;
        }

        let desired = self.store.resolve_extras(
            effective_primary_key,
            &self.config.favorite_account_keys,
            Some(&self.config),
        );

        let mut existing: HashMap<String, crate::sni_tray::SniTrayHandle> =
            self.extra_handles.drain(..).collect();
        let mut next_bottlenecks = HashMap::with_capacity(desired.len());

        for entry in desired {
            let prev_bottleneck = self
                .extra_weekly_bottlenecks
                .get(&entry.key)
                .copied()
                .unwrap_or(false);
            let bottleneck = resolve_weekly_bottleneck(&entry.snapshot, prev_bottleneck);
            next_bottlenecks.insert(entry.key.clone(), bottleneck);
            let palette =
                crate::tray_accounts::palette_for_key(&self.gauge_palettes, &entry.key).cloned();
            let icons = crate::sni_tray::rgba_set_to_argb_icons(render_tray_icon_set_with_palette(
                &entry.snapshot,
                bottleneck,
                palette.as_ref(),
                self.quota_thresholds(),
            ));
            if let Some(handle) = existing.remove(&entry.key) {
                handle.update(icons, entry.tooltip);
                self.extra_handles.push((entry.key, handle));
            } else {
                let seq = NEXT_SNI_BUS_SEQ.fetch_add(1, Ordering::Relaxed);
                let handle = crate::sni_tray::SniTrayHandle::spawn_named(
                    crate::tray_accounts::sni_id_for_account_key(&entry.key),
                    format!("Agents Manager — {}", entry.label),
                    seq.to_string(),
                    icons,
                    entry.tooltip,
                    Arc::clone(&self.toggle_cb),
                    Arc::clone(&self.open_main_cb),
                );
                self.extra_handles.push((entry.key, handle));
            }
        }
        self.extra_weekly_bottlenecks = next_bottlenecks;

        for (_, stale) in existing {
            stale.shutdown();
        }
    }

    #[cfg(target_os = "linux")]
    fn reconcile_monitor_icons(&mut self) {
        if !self.config.monitor_icons_expanded {
            for (_, handle) in self.monitor_handles.drain(..) {
                handle.shutdown();
            }
            return;
        }

        let mut existing: HashMap<String, crate::sni_tray::SniTrayHandle> =
            self.monitor_handles.drain(..).collect();
        for metric in self.config.monitor_metric_keys.clone() {
            let icons = crate::sni_tray::rgba_set_to_argb_icons(
                crate::tray_monitor_icon::render_metric_icon_set(&metric, &self.monitor_snapshot),
            );
            let tooltip = crate::tray_monitor_icon::metric_tooltip(&metric, &self.monitor_snapshot);
            if let Some(handle) = existing.remove(&metric) {
                handle.update(icons, tooltip);
                self.monitor_handles.push((metric, handle));
            } else {
                let seq = NEXT_SNI_BUS_SEQ.fetch_add(1, Ordering::Relaxed);
                let handle = crate::sni_tray::SniTrayHandle::spawn_named(
                    crate::tray_accounts::sni_id_for_monitor_metric(&metric),
                    format!("Agents Manager — {}", metric.to_uppercase()),
                    seq.to_string(),
                    icons,
                    tooltip,
                    Arc::clone(&self.toggle_cb),
                    Arc::clone(&self.open_main_cb),
                );
                self.monitor_handles.push((metric, handle));
            }
        }
        for (_, stale) in existing {
            stale.shutdown();
        }
    }
}

#[cfg(unix)]
pub(super) static TRAY_CONTROLLER: Mutex<Option<TrayController>> = Mutex::new(None);
#[cfg(unix)]
static SWITCHING_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(unix)]
static LOADING_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(unix)]
static HAS_PRIMARY_USAGE_DATA: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
static ANIM_GEN: AtomicU64 = AtomicU64::new(0);
#[cfg(unix)]
static SWITCHING_FRAMES: OnceLock<Vec<TrayFrame>> = OnceLock::new();
#[cfg(unix)]
static LOADING_FRAMES: OnceLock<Vec<TrayFrame>> = OnceLock::new();
#[cfg(unix)]
const ANIMATION_FRAME_INTERVAL: Duration = Duration::from_millis(83);

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayAnimKind {
    Loading,
    Switching,
}

#[cfg(unix)]
fn resolve_anim_kind(
    switching_count: usize,
    loading_count: usize,
    has_primary_usage_data: bool,
) -> Option<TrayAnimKind> {
    if switching_count > 0 {
        Some(TrayAnimKind::Switching)
    } else if loading_count > 0 && !has_primary_usage_data {
        Some(TrayAnimKind::Loading)
    } else {
        None
    }
}

#[cfg(unix)]
fn active_anim_kind() -> Option<TrayAnimKind> {
    resolve_anim_kind(
        SWITCHING_COUNT.load(Ordering::SeqCst),
        LOADING_COUNT.load(Ordering::SeqCst),
        HAS_PRIMARY_USAGE_DATA.load(Ordering::SeqCst),
    )
}

#[cfg(unix)]
fn is_tray_animating() -> bool {
    active_anim_kind().is_some()
}

#[cfg(unix)]
fn switching_animation_frames() -> &'static [TrayFrame] {
    SWITCHING_FRAMES.get_or_init(|| {
        (0..SWITCH_ANIMATION_FRAMES)
            .map(render_switching_cached_frame)
            .collect()
    })
}

#[cfg(unix)]
fn loading_animation_frames() -> &'static [TrayFrame] {
    LOADING_FRAMES.get_or_init(|| {
        (0..SWITCH_ANIMATION_FRAMES)
            .map(render_loading_cached_frame)
            .collect()
    })
}

#[cfg(unix)]
fn sync_tray_animation() {
    let token = ANIM_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(kind) = active_anim_kind() else {
        if let Ok(mut guard) = TRAY_CONTROLLER.lock()
            && let Some(controller) = guard.as_mut()
        {
            controller.reconcile_all();
        }
        return;
    };

    let primary = TRAY_CONTROLLER
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|c| c.primary.clone()));

    if let Some(handle) = primary {
        tauri::async_runtime::spawn(async move {
            let (frames, tooltip) = match kind {
                TrayAnimKind::Switching => (
                    tauri::async_runtime::spawn_blocking(switching_animation_frames)
                        .await
                        .unwrap_or(&[]),
                    SWITCHING_TOOLTIP,
                ),
                TrayAnimKind::Loading => (
                    tauri::async_runtime::spawn_blocking(loading_animation_frames)
                        .await
                        .unwrap_or(&[]),
                    LOADING_TOOLTIP,
                ),
            };
            if frames.is_empty() {
                return;
            }
            let mut idx = 0usize;
            while ANIM_GEN.load(Ordering::SeqCst) == token && !handle.is_closed() {
                handle.update_frame(&frames[idx % frames.len()], tooltip);
                idx = idx.wrapping_add(1);
                let _ = tauri::async_runtime::spawn_blocking(|| {
                    std::thread::sleep(ANIMATION_FRAME_INTERVAL);
                })
                .await;
            }
        });
    }
}

/// RAII guard animating the tray icon during switches/fetches.
#[cfg_attr(not(unix), allow(dead_code))]
pub struct TrayActivityGuard {
    #[cfg(unix)]
    kind: Option<TrayAnimKind>,
}

#[cfg(unix)]
impl Drop for TrayActivityGuard {
    fn drop(&mut self) {
        let Some(kind) = self.kind else {
            return;
        };
        match kind {
            TrayAnimKind::Switching => {
                SWITCHING_COUNT.fetch_sub(1, Ordering::SeqCst);
            }
            TrayAnimKind::Loading => {
                LOADING_COUNT.fetch_sub(1, Ordering::SeqCst);
            }
        }
        sync_tray_animation();
    }
}

/// Starts the dual-arc tray animation for the guard's lifetime.
#[cfg(unix)]
pub fn begin_account_switch() -> TrayActivityGuard {
    SWITCHING_COUNT.fetch_add(1, Ordering::SeqCst);
    sync_tray_animation();
    TrayActivityGuard {
        kind: Some(TrayAnimKind::Switching),
    }
}

/// Starts the hexagonal loading spinner for the guard's lifetime only when
/// there is no prior usage data for the primary tray account.
#[cfg(unix)]
pub fn begin_loading() -> TrayActivityGuard {
    if HAS_PRIMARY_USAGE_DATA.load(Ordering::SeqCst) {
        return TrayActivityGuard { kind: None };
    }
    LOADING_COUNT.fetch_add(1, Ordering::SeqCst);
    sync_tray_animation();
    TrayActivityGuard {
        kind: Some(TrayAnimKind::Loading),
    }
}

/// No-op on non-Unix targets.
#[cfg(not(unix))]
#[allow(dead_code)]
pub fn begin_account_switch() -> TrayActivityGuard {
    TrayActivityGuard {}
}

/// No-op on non-Unix targets.
#[cfg(not(unix))]
#[allow(dead_code)]
pub fn begin_loading() -> TrayActivityGuard {
    TrayActivityGuard {}
}

#[cfg(unix)]
pub(super) fn emit_tray_icon_state<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &crate::tray_accounts::TrayIconState,
) {
    use tauri::Emitter;
    let _ = app.emit("tray-icon-state-changed", state);
}

/// Updates the system tray icon and tooltip if the tray has been initialized.
#[cfg(unix)]
pub fn notify_switcher_state(state: &SwitcherStateView) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_state(state.clone());
    }
}

/// Updates cached Codex accounts for tray icons.
#[cfg(unix)]
pub fn notify_codex_accounts(accounts: &[crate::codex_accounts::CodexAccount]) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_codex(accounts.to_vec());
    }
}

/// Updates cached Platon accounts for tray icons.
#[cfg(unix)]
pub fn notify_platon_accounts(accounts: &[crate::platon_accounts::PlatonAccount]) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_platon(accounts.to_vec());
    }
}

/// Updates cached Meta accounts for tray icons.
#[cfg(unix)]
pub fn notify_meta_accounts(accounts: &[crate::meta_accounts::MetaAccount]) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_meta(accounts.to_vec());
    }
}

/// Updates cached OpenRouter accounts for tray icons.
#[cfg(unix)]
pub fn notify_openrouter_accounts(accounts: &[crate::openrouter_accounts::OpenRouterAccount]) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_openrouter(accounts.to_vec());
    }
}

/// Refreshes native system-monitor tray icons from the latest local telemetry sample.
#[cfg(target_os = "linux")]
pub fn notify_system_monitor_snapshot(snapshot: &crate::system_monitor::SystemMetricsSnapshot) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.update_monitor_snapshot(snapshot);
    }
}

/// No-op system-monitor tray update outside Linux.
#[cfg(not(target_os = "linux"))]
pub fn notify_system_monitor_snapshot(_snapshot: &crate::system_monitor::SystemMetricsSnapshot) {}

#[cfg(all(test, unix))]
fn find_active_account(state: &SwitcherStateView) -> Option<&SwitcherAccount> {
    state.accounts.iter().find(|a| a.active).or_else(|| {
        state
            .active_account_id
            .as_deref()
            .and_then(|id| state.accounts.iter().find(|a| a.uuid == id))
    })
}

#[cfg(all(test, unix))]
fn base_account_label(account: &SwitcherAccount) -> String {
    let display_name = account.display_name.trim();
    let email = account.email.trim();
    if !display_name.is_empty() {
        display_name.to_owned()
    } else if !email.is_empty() {
        email.to_owned()
    } else {
        account.uuid.clone()
    }
}

#[cfg(all(test, unix))]
fn count_base_labels(accounts: &[SwitcherAccount]) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for account in accounts {
        *counts.entry(base_account_label(account)).or_insert(0) += 1;
    }
    counts
}

#[cfg(all(test, unix))]
fn disambiguated_account_label(
    account: &SwitcherAccount,
    label_counts: &HashMap<String, usize>,
) -> String {
    let base = base_account_label(account);
    let email = account.email.trim();
    if label_counts.get(&base).copied().unwrap_or(0) > 1 && !email.is_empty() && email != base {
        format!("{base} ({email})")
    } else {
        base
    }
}

#[cfg(all(test, unix))]
fn snapshot_from_account(account: &SwitcherAccount, account_label: String) -> TrayUsageSnapshot {
    let Some(usage) = account.usage.as_ref() else {
        return TrayUsageSnapshot::Offline;
    };
    if usage.session.is_none() && usage.weekly.is_none() {
        return TrayUsageSnapshot::Offline;
    }
    TrayUsageSnapshot::claude(account_label, usage.session, usage.weekly)
}

#[cfg(all(test, target_os = "linux"))]
fn tooltip_for_account(label: &str, snapshot: &TrayUsageSnapshot) -> String {
    match snapshot {
        TrayUsageSnapshot::Offline => format!("Agents Manager — {label}"),
        TrayUsageSnapshot::Active { .. } => format_tray_tooltip(snapshot),
    }
}

#[cfg(all(test, target_os = "linux"))]
fn build_extra_account_icons(
    state: &SwitcherStateView,
) -> Vec<(String, String, TrayUsageSnapshot, String)> {
    let active_uuid = find_active_account(state).map(|a| a.uuid.as_str());
    let counts = count_base_labels(&state.accounts);

    state
        .accounts
        .iter()
        .filter(|account| Some(account.uuid.as_str()) != active_uuid)
        .map(|account| {
            let label = disambiguated_account_label(account, &counts);
            let snapshot = snapshot_from_account(account, label.clone());
            let tooltip = tooltip_for_account(&label, &snapshot);
            (account.uuid.clone(), label, snapshot, tooltip)
        })
        .collect()
}

/// Converts a Claude switcher state view into a tray usage snapshot.
#[cfg(all(test, unix))]
pub fn snapshot_from_switcher_state(state: &SwitcherStateView) -> TrayUsageSnapshot {
    let Some(account) = find_active_account(state) else {
        return TrayUsageSnapshot::Offline;
    };
    let counts = count_base_labels(&state.accounts);
    let label = disambiguated_account_label(account, &counts);
    snapshot_from_account(account, label)
}

#[cfg(unix)]
fn load_cached_provider_accounts<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(codex_state) = app.try_state::<crate::codex_accounts::CodexAccountsState>()
        && let Ok(accounts) = codex_state.list()
    {
        notify_codex_accounts(&accounts);
    }
    if let Ok(accounts) = crate::platon_accounts::list_accounts() {
        notify_platon_accounts(&accounts);
    }
    if let Ok(accounts) = crate::meta_accounts::list_accounts() {
        notify_meta_accounts(&accounts);
    }
    if let Ok(accounts) = crate::openrouter_accounts::list_accounts() {
        notify_openrouter_accounts(&accounts);
    }
}

#[cfg(unix)]
fn refresh_all_non_claude_accounts<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    // Every saved account, not only the tray-visible ones: the automatic
    // freshness window in each provider coalesces with the window queries,
    // so a tick right after a manual/query refresh reuses cached snapshots.
    if let Some(state) = app.try_state::<crate::codex_accounts::CodexAccountsState>()
        && let Ok(accounts) = state.refresh_all()
    {
        notify_codex_accounts(&accounts);
    }
    if let Ok(current) = crate::platon_accounts::list_accounts() {
        for account in &current {
            let _ = crate::platon_accounts::refresh_account(&account.id);
        }
        if let Ok(accounts) = crate::platon_accounts::list_accounts() {
            notify_platon_accounts(&accounts);
        }
    }
    if let Some(state) = app.try_state::<Arc<crate::meta_accounts::MetaAccountsState>>()
        && let Ok(current) = crate::meta_accounts::list_accounts()
    {
        for account in &current {
            let _ = crate::meta_accounts::refresh_account(&state, &account.id);
        }
        if let Ok(accounts) = crate::meta_accounts::list_accounts() {
            notify_meta_accounts(&accounts);
        }
    }
    if let Ok(current) = crate::openrouter_accounts::list_accounts() {
        for account in &current {
            let _ = crate::openrouter_accounts::refresh_account(&account.id);
        }
        if let Ok(accounts) = crate::openrouter_accounts::list_accounts() {
            notify_openrouter_accounts(&accounts);
        }
    }
}

#[cfg(unix)]
fn spawn_tray_usage_sync<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    is_closed: impl Fn() -> bool + Send + 'static,
) {
    use crate::commands::claude_switcher::{
        publish_switcher_state, read_current_state, refresh_all_accounts_quota,
    };
    let _ = std::thread::Builder::new()
        .name("tray-usage-sync".to_owned())
        .spawn(move || {
            {
                let _startup_loading = begin_loading();
                load_cached_provider_accounts(&app);
                if let Ok(state) = read_current_state() {
                    publish_switcher_state(&app, &state);
                }
            }

            // One sync tick: configured interval (secs), or None when disabled.
            fn tick<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<u64> {
                let mins = app
                    .try_state::<PreferencesState>()?
                    .quota_refresh_interval_mins()?;
                let _refresh_loading = begin_loading();
                if let Ok(state) = refresh_all_accounts_quota().or_else(|_| read_current_state()) {
                    publish_switcher_state(app, &state);
                }
                refresh_all_non_claude_accounts(app);
                Some(u64::from(mins) * 60)
            }
            loop {
                if is_closed() {
                    break;
                }
                let secs = tick(&app).unwrap_or(60);
                std::thread::sleep(Duration::from_secs(secs));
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

/// Dev builds use their own file name to avoid shadowing the installed entry.
#[cfg(all(debug_assertions, target_os = "linux"))]
const DEV_DESKTOP_FILE: &str = "dev.agentsmanager.app.dev.desktop";

/// Removes the legacy dev desktop entry only when it points at a debug binary.
#[cfg(all(debug_assertions, target_os = "linux"))]
fn remove_previous_dev_desktop_entry(apps_dir: &std::path::Path) {
    let legacy = apps_dir.join("dev.agentsmanager.app.desktop");
    if std::fs::read_to_string(&legacy)
        .is_ok_and(|content| content.contains("/target/debug/agents-manager"))
    {
        let _ = std::fs::remove_file(legacy);
    }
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
    remove_previous_dev_desktop_entry(&apps_dir);
    let desktop_path = apps_dir.join(DEV_DESKTOP_FILE);
    let desktop_content = format!(
        "[Desktop Entry]\nType=Application\nName=Agents Manager (Dev)\nComment=Manage local and remote AI coding agent configurations\nExec=env GDK_BACKEND=x11 {}\nIcon=agents-manager\nTerminal=false\nNoDisplay=true\nCategories=Development;Utility;\nStartupWMClass=agents-manager\n",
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
    {
        if window.state::<PreferencesState>().minimize_to_tray() {
            api.prevent_close();
            let _ = window.hide();
        } else {
            // Without minimize-to-tray, closing the main window must exit:
            // destroy the (always prevent-close) tray popover so no window
            // keeps the process alive with only a tray icon.
            use tauri::Manager as _;
            if let Some(tray_window) = window.app_handle().get_webview_window(TRAY_MENU_LABEL) {
                let _ = tray_window.destroy();
            }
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
            .join("applications/dev.agentsmanager.app.dev.desktop");

        assert_eq!(std::fs::read(&icon).unwrap(), APP_ICON_PNG);
        let content = std::fs::read_to_string(&desktop).unwrap();
        assert!(content.contains("Name=Agents Manager (Dev)\n"));
        assert!(content.contains("NoDisplay=true\n"));
        assert!(content.contains("Icon=agents-manager"));
        assert!(content.contains("StartupWMClass=agents-manager"));
        assert!(content.contains(&format!("Exec=env GDK_BACKEND=x11 {}", exe.display())));
    }

    #[test]
    fn dev_desktop_entry_removes_previous_debug_entry_but_keeps_installed_one() {
        let temp = tempfile::tempdir().unwrap();
        let apps = temp.path().join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        let legacy = apps.join("dev.agentsmanager.app.desktop");

        std::fs::write(
            &legacy,
            "Exec=/home/u/agents-manager/target/release/agents-manager\n",
        )
        .unwrap();
        remove_previous_dev_desktop_entry(&apps);
        assert!(legacy.exists());

        std::fs::write(
            &legacy,
            "Exec=env GDK_BACKEND=x11 /home/u/agents-manager/target/debug/agents-manager\n",
        )
        .unwrap();
        remove_previous_dev_desktop_entry(&apps);
        assert!(!legacy.exists());
    }
}

#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::unwrap_used)]
mod legacy_cleanup_tests {
    use super::*;

    #[test]
    fn removes_only_leaked_login_entries() {
        let temp = tempfile::tempdir().unwrap();
        let leaked = temp
            .path()
            .join("agents-manager-claude-login-iDowLz.desktop");
        let kept = temp.path().join("dev.agentsmanager.app.desktop");
        std::fs::write(&leaked, "").unwrap();
        std::fs::write(&kept, "").unwrap();

        remove_legacy_login_entries_in(temp.path());

        assert!(!leaked.exists());
        assert!(kept.exists());
    }

    #[test]
    fn strips_login_handlers_from_mimeapps() {
        let temp = tempfile::tempdir().unwrap();
        let mimeapps = temp.path().join("mimeapps.list");
        std::fs::write(
            &mimeapps,
            "[Default Applications]\nx-scheme-handler/http=google-chrome.desktop\nx-scheme-handler/claude=agents-manager-claude-login-iDowLz.desktop\n\n[Added Associations]\nx-scheme-handler/claude=agents-manager-claude-login-nkW1Fm.desktop;com.anthropic.Claude.desktop;\n",
        )
        .unwrap();

        strip_legacy_login_associations(&mimeapps).unwrap();

        assert_eq!(
            std::fs::read_to_string(&mimeapps).unwrap(),
            "[Default Applications]\nx-scheme-handler/http=google-chrome.desktop\n\n[Added Associations]\nx-scheme-handler/claude=com.anthropic.Claude.desktop;\n",
        );
    }

    #[test]
    fn leaves_mimeapps_untouched_without_login_handlers() {
        let temp = tempfile::tempdir().unwrap();
        let mimeapps = temp.path().join("mimeapps.list");
        let original =
            "[Default Applications]\nx-scheme-handler/claude=com.anthropic.Claude.desktop";
        std::fs::write(&mimeapps, original).unwrap();

        strip_legacy_login_associations(&mimeapps).unwrap();

        assert_eq!(std::fs::read_to_string(&mimeapps).unwrap(), original);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod positioning_tests {
    use super::*;

    #[test]
    fn clamp_popover_position_keeps_pinned_popover_inside_work_area() {
        // Pinned near the right/bottom edges (e.g. after a resolution change).
        assert_eq!(
            clamp_popover_position((1900, 1000), (0, 32), (1920, 1048), (320, 400)),
            (
                1920 - 320 - SCREEN_EDGE_MARGIN,
                32 + 1048 - 400 - SCREEN_EDGE_MARGIN
            )
        );
        // Inside positions are unchanged.
        assert_eq!(
            clamp_popover_position((500, 100), (0, 32), (1920, 1048), (320, 400)),
            (500, 100)
        );
    }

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
    fn sni_click_is_scaled_to_physical_before_monitor_lookup() {
        // Mixed scaling under XWayland native scaling: laptop eDP (1536 logical wide)
        // at the left, external HDMI (1920 logical wide, primary) at the right.
        // XWayland exposes both at 2x physical pixels.
        let monitors = [(0, 0, 3072, 1728), (3072, 0, 3840, 2160)];
        // GNOME Shell reports a click on the HDMI top bar in logical coordinates.
        let logical_click = (2400, 16);

        // Without scaling the click would be wrongly matched to the laptop.
        assert_eq!(rect_index_containing(logical_click, &monitors), Some(0));

        let physical = sni_point_to_physical(logical_click, 2.0);
        assert_eq!(physical, (4800, 32));
        assert_eq!(rect_index_containing(physical, &monitors), Some(1));

        let pos = compute_popover_position(Some(physical), (3072, 0), (3840, 2160), (720, 800));
        assert_eq!(pos, (4800 - 360, 32 + POPOVER_ANCHOR_GAP));
    }

    #[test]
    fn sni_point_to_physical_ignores_invalid_scale() {
        assert_eq!(sni_point_to_physical((100, 20), 1.0), (100, 20));
        assert_eq!(sni_point_to_physical((100, 20), 1.25), (125, 25));
        assert_eq!(sni_point_to_physical((100, 20), 0.0), (100, 20));
        assert_eq!(sni_point_to_physical((100, 20), f64::NAN), (100, 20));
    }

    #[test]
    fn sni_logical_to_physical_uses_containing_monitors_scale_and_origin() {
        // Mixed DPI: left monitor 2x at physical origin 0, right monitor 1x
        // whose physical origin follows the left monitor's physical width.
        // Logical rects: (0,0,1920,1080) and (3840,0,1920,1080).
        let monitors = [(0, 0, 3840, 2160, 2.0), (3840, 0, 1920, 1080, 1.0)];
        // On the 2x monitor: offset (100, 20) logical -> (200, 40) physical.
        assert_eq!(
            sni_logical_to_physical((100, 20), &monitors),
            Some((200, 40))
        );
        // On the 1x monitor: physical origin (3840, 0) + offset (160, 16).
        assert_eq!(
            sni_logical_to_physical((4000, 16), &monitors),
            Some((4000, 16))
        );
        // Outside every monitor: caller falls back to the window scale.
        assert_eq!(sni_logical_to_physical((2000, 20), &monitors), None);
        assert_eq!(sni_logical_to_physical((100, 20), &[]), None);
    }

    #[test]
    fn rect_index_containing_rejects_points_outside_every_monitor() {
        let monitors = [(0, 0, 1920, 1080)];
        assert_eq!(rect_index_containing((1919, 1079), &monitors), Some(0));
        assert_eq!(rect_index_containing((1920, 10), &monitors), None);
        assert_eq!(rect_index_containing((-1, 10), &monitors), None);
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

#[cfg(all(test, unix))]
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
            quota_icon: agents_manager_claude_accounts::quota_icon::QuotaIconPlan::offline(),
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
            persist_failed: false,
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
            TrayUsageSnapshot::claude("Work", Some(42.5), Some(15.0))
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
            TrayUsageSnapshot::claude("user@example.com", Some(10.0), None)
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
            TrayUsageSnapshot::claude("acct-1", None, Some(30.0))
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
            TrayUsageSnapshot::claude("Second", Some(60.0), Some(20.0))
        );
    }

    #[test]
    fn double_click_toggles_extra_accounts_instead_of_open_close() {
        let base = Instant::now();
        let mut last_click = None;

        assert_eq!(
            decide_tray_click_action(base, false, false, &mut last_click),
            TrayClickAction::OpenMenu
        );
        assert_eq!(
            decide_tray_click_action(
                base + Duration::from_millis(180),
                true,
                false,
                &mut last_click
            ),
            TrayClickAction::ToggleExtraAccounts
        );
        assert!(last_click.is_none());

        // Single click >= DOUBLE_CLICK_WINDOW closes an open menu cleanly.
        assert_eq!(
            decide_tray_click_action(
                base + Duration::from_millis(700),
                false,
                false,
                &mut last_click
            ),
            TrayClickAction::OpenMenu
        );
        assert_eq!(
            decide_tray_click_action(
                base + Duration::from_millis(1_300),
                true,
                false,
                &mut last_click
            ),
            TrayClickAction::CloseMenu
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn build_extra_account_icons_excludes_active_and_disambiguates_duplicate_names() {
        let state = make_state(
            vec![
                make_account(
                    "acct-1",
                    "Gustavo",
                    "guga_carbo@hotmail.com",
                    true,
                    Some(make_usage(Some(83.0), Some(51.0))),
                ),
                make_account(
                    "acct-2",
                    "Gustavo",
                    "guga.legnaghi@gmail.com",
                    false,
                    Some(make_usage(Some(59.0), Some(48.0))),
                ),
                make_account("acct-3", "Work", "work@example.com", false, None),
            ],
            Some("acct-1"),
        );

        let extras = build_extra_account_icons(&state);
        assert_eq!(extras.len(), 2);
        assert_eq!(extras[0].0, "acct-2");
        assert_eq!(extras[0].1, "Gustavo (guga.legnaghi@gmail.com)");
        assert_eq!(
            extras[0].3,
            "Agents Manager — Gustavo (guga.legnaghi@gmail.com) (5h: 59% · 7d: 48%)"
        );

        assert_eq!(extras[1].0, "acct-3");
        assert_eq!(extras[1].1, "Work");
        assert_eq!(extras[1].2, TrayUsageSnapshot::Offline);
        assert_eq!(extras[1].3, "Agents Manager — Work");
    }

    #[test]
    fn loading_animation_is_only_active_without_prior_usage_data() {
        assert_eq!(resolve_anim_kind(0, 0, false), None);
        assert_eq!(resolve_anim_kind(0, 0, true), None);
        assert_eq!(resolve_anim_kind(0, 1, false), Some(TrayAnimKind::Loading));
        assert_eq!(resolve_anim_kind(0, 1, true), None);
        assert_eq!(resolve_anim_kind(1, 0, true), Some(TrayAnimKind::Switching));
        assert_eq!(resolve_anim_kind(1, 1, true), Some(TrayAnimKind::Switching));
        assert_eq!(
            resolve_anim_kind(1, 1, false),
            Some(TrayAnimKind::Switching)
        );
    }

    #[test]
    fn tray_usage_snapshot_reports_whether_usage_data_exists() {
        assert!(!TrayUsageSnapshot::Offline.has_usage_data());
        assert!(!TrayUsageSnapshot::claude("Work", None, None).has_usage_data());
        assert!(TrayUsageSnapshot::claude("Work", Some(12.0), None).has_usage_data());
        assert!(TrayUsageSnapshot::claude("Work", None, Some(44.0)).has_usage_data());
        assert!(TrayUsageSnapshot::claude("Work", Some(12.0), Some(44.0)).has_usage_data());
    }

    #[test]
    fn begin_loading_skips_animation_when_primary_usage_data_exists() {
        let prev = HAS_PRIMARY_USAGE_DATA.swap(true, Ordering::SeqCst);
        let guard = begin_loading();
        assert_eq!(guard.kind, None);
        assert_eq!(LOADING_COUNT.load(Ordering::SeqCst), 0);
        drop(guard);

        HAS_PRIMARY_USAGE_DATA.store(false, Ordering::SeqCst);
        let guard = begin_loading();
        assert_eq!(guard.kind, Some(TrayAnimKind::Loading));
        assert_eq!(LOADING_COUNT.load(Ordering::SeqCst), 1);
        drop(guard);
        assert_eq!(LOADING_COUNT.load(Ordering::SeqCst), 0);

        HAS_PRIMARY_USAGE_DATA.store(prev, Ordering::SeqCst);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn native_tray_controller_renders_rgba_icon_and_tooltip_on_state_sync() {
        #[derive(Default)]
        struct FakeSink {
            updates: Mutex<Vec<(Vec<u8>, String)>>,
        }

        impl NativeTraySink for FakeSink {
            fn update_rgba(&self, rgba: Vec<u8>, tooltip: &str) {
                self.updates
                    .lock()
                    .unwrap()
                    .push((rgba, tooltip.to_owned()));
            }

            fn is_closed(&self) -> bool {
                false
            }
        }

        let sink = Arc::new(FakeSink::default());
        let mut controller = TrayController::new(PrimaryTrayTarget(
            Arc::clone(&sink) as Arc<dyn NativeTraySink>
        ));

        let active_state = make_state(
            vec![make_account(
                "acct-1",
                "Work",
                "work@example.com",
                true,
                Some(make_usage(Some(42.5), Some(15.0))),
            )],
            Some("acct-1"),
        );
        controller.sync_state(active_state);

        let offline_state = make_state(vec![], None);
        controller.sync_state(offline_state);

        let updates = sink.updates.lock().unwrap();
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].0.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        assert_eq!(updates[0].1, "Agents Manager — Work (5h: 43% · 7d: 15%)");
        assert_eq!(updates[1].0.len(), (ICON_SIZE * ICON_SIZE * 4) as usize);
        assert_ne!(updates[0].0, updates[1].0);
        assert_eq!(updates[1].1, "Agents Manager");
    }
}
