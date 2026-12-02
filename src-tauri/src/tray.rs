use tauri::{
    Manager,
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

#[cfg(target_os = "linux")]
use agents_manager_claude_accounts::switcher::SwitcherStateView;

use crate::preferences_state::PreferencesState;
#[cfg(target_os = "linux")]
use crate::tray_icon::{ICON_SIZE, TrayUsageSnapshot, format_tray_tooltip, render_tray_icon};

const APP_ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");
#[cfg(not(target_os = "linux"))]
const TRAY_ICON_PNG: &[u8] = include_bytes!("../icons/tray.png");
const TRAY_ID: &str = "main-tray";

fn restore_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Registers the desktop system tray icon and context menu (`Open Agents Manager` / `Quit`).
pub fn setup_tray<R: tauri::Runtime>(app: &tauri::App<R>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Open Agents Manager", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Agents Manager")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => restore_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                restore_main_window(tray.app_handle());
            }
        });

    #[cfg(target_os = "linux")]
    {
        let icon = Image::new_owned(
            render_tray_icon(&TrayUsageSnapshot::Offline),
            ICON_SIZE,
            ICON_SIZE,
        );
        tray = tray.icon(icon);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let tray_icon = Image::from_bytes(TRAY_ICON_PNG)
            .ok()
            .or_else(|| app.default_window_icon().cloned());
        if let Some(icon) = tray_icon {
            tray = tray.icon(icon);
        }
    }

    if let Some(window) = app.get_webview_window("main")
        && let Ok(app_icon) = Image::from_bytes(APP_ICON_PNG)
    {
        let _ = window.set_icon(app_icon);
    }

    #[cfg(all(debug_assertions, target_os = "linux"))]
    ensure_dev_desktop_entry();

    tray.build(app)?;

    #[cfg(target_os = "linux")]
    {
        let tray_handle = app.handle().clone();
        let _ = TRAY_UPDATER.set(Box::new(move |state| {
            update_tray_from_switcher_state(&tray_handle, state);
        }));
        spawn_tray_usage_sync(app.handle().clone());
    }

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

/// Updates the Linux system tray icon and tooltip from the given Claude switcher state.
#[cfg(target_os = "linux")]
pub fn update_tray_from_switcher_state<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &SwitcherStateView,
) {
    let snapshot = snapshot_from_switcher_state(state);
    let icon = Image::new_owned(render_tray_icon(&snapshot), ICON_SIZE, ICON_SIZE);
    let tooltip = format_tray_tooltip(&snapshot);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_icon(Some(icon));
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

#[cfg(target_os = "linux")]
fn spawn_tray_usage_sync<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    let _ = std::thread::Builder::new()
        .name("tray-usage-sync".to_owned())
        .spawn(move || {
            if let Ok(state) = crate::commands::claude_switcher::read_current_state() {
                update_tray_from_switcher_state(&app, &state);
            }

            loop {
                if app.tray_by_id(TRAY_ID).is_none() {
                    break;
                }
                if let Ok(state) = crate::commands::claude_switcher::refresh_active_account_quota()
                    .or_else(|_| crate::commands::claude_switcher::read_current_state())
                {
                    update_tray_from_switcher_state(&app, &state);
                }
                std::thread::sleep(std::time::Duration::from_secs(300));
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
        "[Desktop Entry]\nType=Application\nName=Agents Manager\nComment=Manage local and remote AI coding agent configurations\nExec={}\nIcon=agents-manager\nTerminal=false\nCategories=Development;Utility;\nStartupWMClass=agents-manager\n",
        exe.display(),
    );
    if std::fs::read_to_string(&desktop_path).ok().as_deref() != Some(desktop_content.as_str()) {
        std::fs::create_dir_all(&apps_dir)?;
        std::fs::write(&desktop_path, desktop_content)?;
    }
    Ok(())
}

/// Intercepts `main` window close requests and hides the window when tray mode is enabled.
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
        assert!(content.contains(&format!("Exec={}", exe.display())));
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
