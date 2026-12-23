#[cfg(unix)]
mod account_store;
#[cfg(target_os = "linux")]
mod appimage_restart;
#[cfg(unix)]
mod codex_accounts;
pub mod commands;
#[cfg(unix)]
mod meta_accounts;
#[cfg(unix)]
mod native_text;
mod open_url;
#[cfg(unix)]
mod openrouter_accounts;
#[cfg(unix)]
mod platon_accounts;
mod preferences_file;
mod preferences_state;
#[cfg(unix)]
mod provider_failure;
mod provider_http;
#[cfg(unix)]
mod quota_freshness;
#[cfg(unix)]
mod quota_sync;
#[cfg(unix)]
mod secret_store;
#[cfg(unix)]
mod shell_env;
#[cfg(target_os = "linux")]
mod sni_tray;
mod sync_preview;
mod system_monitor;
mod tray;
mod tray_accounts;
#[cfg(unix)]
mod tray_icon;
#[cfg(target_os = "linux")]
mod tray_monitor_icon;
mod tray_palette;
mod tray_shortcut;
mod watcher;

use std::path::{Path, PathBuf};

use specta_typescript::Typescript;
use tauri_specta::{Builder, collect_commands};

// tauri-specta rc29 `Builder::commands` overwrites the command registry, so
// base and unix commands must be registered in a single `.commands()` call.
macro_rules! with_all_commands {
    ($builder:expr, $runtime:path, [$($base:tt)*]) => {{
        #[cfg(unix)]
        let commands = collect_commands![
            $($base)*
            commands::claude_switcher::get_claude_switcher_state::<$runtime>,
            commands::claude_switcher::add_claude_desktop_account::<$runtime>,
            commands::claude_switcher::switch_claude_desktop_account::<$runtime>,
            commands::claude_switcher::refresh_claude_desktop_quotas::<$runtime>,
            commands::claude_switcher::import_claude_desktop_chats::<$runtime>,
            commands::claude_switcher::set_claude_ssh_import::<$runtime>,
            commands::claude_switcher::remove_claude_desktop_account::<$runtime>,
            commands::account_notices::get_account_registry_notices::<$runtime>,
            commands::account_notices::dismiss_account_registry_notice::<$runtime>,
            commands::codex_accounts::get_codex_accounts::<$runtime>,
            commands::codex_accounts::start_codex_login::<$runtime>,
            commands::codex_accounts::complete_codex_login::<$runtime>,
            commands::codex_accounts::cancel_codex_login::<$runtime>,
            commands::codex_accounts::remove_codex_account::<$runtime>,
            commands::codex_accounts::refresh_codex_account_quotas::<$runtime>,
            commands::codex_accounts::refresh_all_codex_account_quotas::<$runtime>,
            commands::platon_accounts::get_platon_accounts::<$runtime>,
            commands::platon_accounts::add_platon_account::<$runtime>,
            commands::platon_accounts::refresh_platon_account::<$runtime>,
            commands::platon_accounts::test_platon_rate_limits::<$runtime>,
            commands::platon_accounts::remove_platon_account::<$runtime>,
            commands::meta_accounts::get_meta_accounts::<$runtime>,
            commands::meta_accounts::add_meta_account::<$runtime>,
            commands::meta_accounts::refresh_meta_account::<$runtime>,
            commands::meta_accounts::remove_meta_account::<$runtime>,
            commands::meta_accounts::start_meta_login::<$runtime>,
            commands::meta_accounts::complete_meta_login::<$runtime>,
            commands::meta_accounts::cancel_meta_login::<$runtime>,
            commands::openrouter_accounts::get_openrouter_accounts::<$runtime>,
            commands::openrouter_accounts::add_openrouter_account::<$runtime>,
            commands::openrouter_accounts::connect_openrouter_account::<$runtime>,
            commands::openrouter_accounts::cancel_openrouter_connection::<$runtime>,
            commands::openrouter_accounts::refresh_openrouter_account::<$runtime>,
            commands::openrouter_accounts::remove_openrouter_account::<$runtime>,
        ];
        #[cfg(not(unix))]
        let commands = collect_commands![$($base)*];
        $builder.commands(commands)
    }};
}

macro_rules! build_specta {
    ($runtime:path) => {
        with_all_commands!(
            Builder::<$runtime>::new(),
            $runtime,
            [
                smoke_ready::report_smoke_ready,
                commands::list_agents,
                commands::fetch_ai_models,
                commands::ai_key_configured,
                commands::save_ai_key,
                commands::list_agent_configs,
                commands::read_config_file,
                commands::save_config_file,
                commands::list_config_backups,
                commands::read_config_backup,
                commands::restore_config_backup,
                commands::watch_config_file,
                watcher::unwatch_config_file,
                commands::list_projects,
                commands::register_project,
                commands::remove_project,
                commands::list_project_configs,
                commands::preview_structured_save,
                commands::save_structured_config,
                commands::list_library_items,
                commands::read_library_item,
                commands::promote_to_library,
                commands::save_library_item,
                commands::delete_library_item,
                commands::list_library_item_versions,
                commands::read_library_item_version,
                commands::restore_library_item_version,
                commands::unlink_sync,
                commands::preview_sync,
                commands::apply_sync,
                commands::discover_library_import_candidates,
                commands::import_to_library,
                commands::get_library_source,
                commands::set_library_source,
                commands::list_ssh_environments,
                commands::list_ssh_aliases,
                commands::save_ssh_environment,
                commands::remove_ssh_environment,
                commands::test_ssh_connection,
                commands::inspect_ssh_environment,
                commands::get_app_preferences::<$runtime>,
                commands::get_system_metrics,
                commands::get_system_metrics_history,
                commands::get_system_monitor_storage_info,
                commands::set_system_monitor_retention,
                commands::clear_system_monitor_history,
                commands::get_system_monitor_enabled,
                commands::set_system_monitor_enabled::<$runtime>,
                commands::migrate_system_monitor_enabled::<$runtime>,
                commands::set_app_preferences::<$runtime>,
                commands::open_main_window::<$runtime>,
                commands::hide_tray_menu::<$runtime>,
                commands::resize_tray_menu::<$runtime>,
                commands::toggle_tray_menu::<$runtime>,
                commands::get_tray_icon_state::<$runtime>,
                commands::set_primary_tray_account::<$runtime>,
                commands::sync_tray_favorites::<$runtime>,
                commands::sync_tray_gauge_palettes::<$runtime>,
                commands::sync_tray_gauge_thresholds::<$runtime>,
                commands::sync_tray_weekly_bottleneck_providers::<$runtime>,
                commands::toggle_extra_tray_icons::<$runtime>,
                commands::sync_tray_monitor_metrics::<$runtime>,
                commands::toggle_monitor_tray_icons::<$runtime>,
                commands::set_native_language::<$runtime>,
                commands::quit_app::<$runtime>,
            ]
        )
    };
}

fn specta_builder() -> Builder<tauri::Wry> {
    build_specta!(tauri::Wry)
}

#[cfg(all(test, unix))]
fn test_specta_builder() -> Builder<tauri::test::MockRuntime> {
    build_specta!(tauri::test::MockRuntime)
}

#[cfg(all(test, unix))]
fn with_ipc_handler<R: tauri::Runtime>(
    app: tauri::Builder<R>,
    specta: &Builder<R>,
) -> tauri::Builder<R> {
    configure_app(app, specta, false)
}

fn configure_app<R: tauri::Runtime>(
    app: tauri::Builder<R>,
    specta: &Builder<R>,
    enable_tray: bool,
) -> tauri::Builder<R> {
    use tauri::{Emitter, Manager};
    #[cfg(unix)]
    let app = app.manage(commands::claude_switcher::PublishedSwitcherState::default());
    #[cfg(unix)]
    let app = app.manage(codex_accounts::CodexAccountsState::default());
    #[cfg(unix)]
    let app = app.manage(std::sync::Arc::new(
        meta_accounts::MetaAccountsState::default(),
    ));
    let monitor_state = std::sync::Arc::new(system_monitor::SystemMonitorState::default());
    let monitor_storage = std::sync::Arc::new(if enable_tray {
        system_monitor::SystemMonitorStorage::open_default()
    } else {
        system_monitor::SystemMonitorStorage::open_in_memory()
            .unwrap_or_else(|_| system_monitor::SystemMonitorStorage::open_default())
    });
    let recorder_storage = std::sync::Arc::clone(&monitor_storage);
    let recorder_control = std::sync::Arc::new(system_monitor::recorder::RecorderControl::new(
        system_monitor::switch::initial_enabled_at_startup(),
    ));
    app.manage(watcher::WatchState::default())
        .manage(sync_preview::PreviewState::default())
        .manage(monitor_state)
        .manage(monitor_storage)
        .manage(std::sync::Arc::clone(&recorder_control))
        .manage(preferences_state::PreferencesState::new(
            commands::load_initial_preferences().unwrap_or_else(|err| {
                eprintln!("preferences could not be loaded at startup: {err}");
                // Safe fallback: never enable autostart from an unreadable file.
                agents_manager_core::domain::AppPreferences {
                    launch_on_startup: false,
                    ..agents_manager_core::domain::AppPreferences::default()
                }
            }),
            enable_tray,
        ))
        .on_window_event(tray::handle_window_event)
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = app.state::<watcher::WatchState>();
            *state.emitter.lock().map_err(|err| err.to_string())? =
                Some(std::sync::Arc::new(move |changed| {
                    if changed
                        .to_str()
                        .is_none_or(|path| commands::authorized(path).is_err())
                    {
                        return;
                    }
                    let disk_sha256 = agents_manager_core::config::disk_sha256(&changed).ok();
                    let _ = handle.emit(
                        "config-file-changed",
                        commands::ConfigFileChanged {
                            path: changed.to_string_lossy().into_owned(),
                            disk_sha256,
                        },
                    );
                }));
            if enable_tray {
                native_text::init();
                tray::setup_tray(app)?;
                #[cfg(unix)]
                quota_sync::spawn(app.handle().clone());
                system_monitor::recorder::spawn(
                    std::sync::Arc::clone(&recorder_storage),
                    recorder_control,
                );
                // Autostart is accessory: a failure (unwritable autostart dir,
                // full disk) must not abort app startup.
                if let Err(err) = commands::sync_autostart_with_preferences(app.handle()) {
                    eprintln!("failed to sync autostart at startup: {err}");
                }
            }
            #[cfg(target_os = "linux")]
            nudge_main_window_input_region(app.handle());
            Ok(())
        })
        .invoke_handler(specta.invoke_handler())
}

/// Works around a WebKitGTK/GTK bug where a transparent, undecorated window starts with a stale
/// input region, so clicks fall through to the window behind until it is resized or reopened.
/// A 1px size nudge after the first map forces GTK to recompute the input shape.
#[cfg(target_os = "linux")]
fn nudge_main_window_input_region<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager as _;
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    std::thread::spawn(move || {
        for delay_ms in [300_u64, 1200] {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
            if let (Ok(size), Ok(true)) = (window.inner_size(), window.is_maximized().map(|m| !m)) {
                let _ = window.set_size(tauri::PhysicalSize::new(size.width + 1, size.height));
                let _ = window.set_size(size);
            }
        }
    });
}

#[cfg(all(test, unix))]
#[allow(clippy::expect_used)]
mod ipc_smoke;
mod smoke_ready;

/// Returns the canonical path for generated TypeScript IPC bindings.
pub fn default_bindings_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bindings/tauri.ts")
}

/// Exports TypeScript bindings for registered Tauri commands and domain types to `path`.
pub fn export_bindings_to(path: &Path) -> Result<(), String> {
    export_with_builder(&specta_builder(), path)
}

fn export_with_builder(builder: &Builder<tauri::Wry>, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create bindings directory: {err}"))?;
    }

    builder
        .export(Typescript::default(), path)
        .map_err(|err| format!("failed to export TypeScript bindings: {err}"))?;
    let generated = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
    let mut bindings = String::with_capacity(generated.len());
    for line in generated.lines() {
        bindings.push_str(line.trim_end());
        bindings.push('\n');
    }
    if bindings != generated {
        std::fs::write(path, bindings).map_err(|err| err.to_string())?;
    }
    Ok(())
}

/// WM_CLASS the X11 window reports; must equal `StartupWMClass` in the installed `.desktop` entry.
#[cfg(target_os = "linux")]
const X11_WM_CLASS: &str = "agents-manager";

/// Wayland forbids clients from positioning their own windows, so the `tray-menu` popover would be
/// centered by the compositor. Run on XWayland instead (ADR-0014 anchors the popover to the icon),
/// unless the user picked a backend via `GDK_BACKEND` or no X server is available.
#[cfg(target_os = "linux")]
fn prefer_x11_backend() {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if should_force_x11(
        var("GDK_BACKEND").is_some(),
        var("DISPLAY").is_some(),
        var("WAYLAND_DISPLAY").is_some(),
    ) {
        gdk::set_allowed_backends("x11");
        // On X11 the shell matches a window to its launcher through WM_CLASS, which GTK would
        // otherwise derive as "Agents-manager" and miss `StartupWMClass=agents-manager`, leaving
        // the dock and app switcher without the icon.
        // GDK must be initialised before the class can be set, and it only reads the class when
        // the window is created, so initialising early is safe.
        if gtk::init().is_ok() {
            gdk::set_program_class(X11_WM_CLASS);
        }
    }
}

#[cfg(target_os = "linux")]
fn should_force_x11(gdk_backend_set: bool, has_x_display: bool, has_wayland_display: bool) -> bool {
    !gdk_backend_set && has_x_display && has_wayland_display
}

#[cfg(all(test, target_os = "linux"))]
mod backend_tests {
    use super::should_force_x11;

    #[test]
    fn forces_x11_only_on_wayland_with_xwayland_and_no_user_override() {
        assert!(should_force_x11(false, true, true));
        assert!(!should_force_x11(true, true, true));
        assert!(!should_force_x11(false, false, true));
        assert!(!should_force_x11(false, true, false));
    }
}

fn desktop_builder<R: tauri::Runtime>(app: tauri::Builder<R>) -> tauri::Builder<R> {
    // Must be the first plugin: a second launch hands over to the running process and exits
    // before anything else starts. Dev runs are skipped so they never just focus the installed app.
    let app = if tauri::is_dev() {
        app
    } else {
        app.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::restore_main_window(app);
        }))
    };
    let app = app
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init());
    // Dev and installed builds share the same OS autostart entry and the same
    // updater endpoint: neither plugin may run from a debug build (a dev run
    // could otherwise "update" the debug binary or rewrite autostart to point
    // at it). Mirror the autostart `is_dev` guard for the updater.
    if tauri::is_dev() {
        app
    } else {
        app.plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                None,
            ))
    }
}

/// Launches the Tauri desktop application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
pub fn run() {
    #[cfg(target_os = "linux")]
    prefer_x11_backend();

    let builder = specta_builder();

    #[cfg(debug_assertions)]
    if let Err(err) = export_with_builder(&builder, &default_bindings_path()) {
        eprintln!("failed to export TypeScript bindings: {err}");
    }

    configure_app(desktop_builder(tauri::Builder::default()), &builder, true)
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, _event| {
            // Before the AppImage restart below, which ends the process.
            if matches!(_event, tauri::RunEvent::Exit) {
                tray::flush_pinned_tray_pos();
            }
            #[cfg(target_os = "linux")]
            appimage_restart::handle_run_event(_app, &_event);
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } = &_event
            {
                show_main_window_on_reopen(_app);
            }
        });
}

/// A Dock click with the main window hidden brings it back, as macOS users expect.
#[cfg(target_os = "macos")]
fn show_main_window_on_reopen<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager as _;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn desktop_builder_does_not_register_autostart_or_updater_in_dev_mode() {
        use tauri::Manager as _;

        if !tauri::is_dev() {
            return;
        }
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".into(), serde_json::json!({ "pubkey": "" }));
        let app = desktop_builder(tauri::test::mock_builder())
            .build(context)
            .unwrap();

        assert!(
            app.try_state::<tauri_plugin_autostart::AutoLaunchManager>()
                .is_none(),
            "development runs must not be able to update OS autostart"
        );
        // `UpdaterState` is private to the plugin, so probe registration via
        // the public plugin store: removing a registered plugin returns true.
        assert!(
            !app.handle().remove_plugin("updater"),
            "development runs must not register the updater plugin"
        );
    }

    #[test]
    fn exports_typescript_bindings_to_temp_file() {
        let temp = tempdir().unwrap();
        let bindings_path = temp.path().join("bindings.ts");

        export_bindings_to(&bindings_path).unwrap();

        let content = fs::read_to_string(&bindings_path).unwrap();
        assert!(content.contains("listSshEnvironments"));
        assert!(content.contains("testSshConnection"));
        assert!(content.contains("inspectSshEnvironment"));
        assert!(content.contains("listAgents"));
        assert!(content.contains("discoverLibraryImportCandidates"));
        assert!(content.contains("importToLibrary"));
        assert!(content.contains("getLibrarySource"));
        assert!(content.contains("setLibrarySource"));
        assert!(content.contains("LibrarySourceConfig"));
        assert!(content.contains("LibrarySourceKind"));
        assert!(content.contains("LibraryImportCandidate"));
        assert!(content.contains("LibraryImportRequest"));
        assert!(content.contains("LibraryImportResult"));
        assert!(content.contains("getAppPreferences"));
        assert!(content.contains("setAppPreferences"));
        assert!(content.contains("openMainWindow"));
        assert!(content.contains("hideTrayMenu"));
        assert!(content.contains("resizeTrayMenu"));
        assert!(content.contains("toggleTrayMenu"));
        assert!(content.contains("quitApp"));
        #[cfg(unix)]
        {
            assert!(content.contains("getClaudeSwitcherState"));
            assert!(content.contains("switchClaudeDesktopAccount"));
            assert!(content.contains("SwitcherStateView"));
            assert!(content.contains("SwitcherError"));
            assert!(content.contains("addPlatonAccount"));
            assert!(content.contains("addMetaAccount"));
            assert!(content.contains("addOpenrouterAccount"));
            assert!(content.contains("getCodexAccounts"));
        }
        assert!(content.contains("AppPreferences"));
        assert!(content.contains("AgentSummary"));
        assert!(content.contains("CoreError"));
    }

    #[test]
    #[cfg(unix)]
    fn committed_typescript_bindings_are_up_to_date() {
        let temp = tempdir().unwrap();
        let generated_path = temp.path().join("tauri.ts");

        export_bindings_to(&generated_path).unwrap();

        let generated = fs::read_to_string(&generated_path).unwrap();
        let committed = fs::read_to_string(default_bindings_path()).unwrap();
        assert_eq!(
            committed, generated,
            "src/bindings/tauri.ts is out of sync with Rust commands/types; regenerate with: cargo test -p agents-manager export_bindings_to_repo -- --ignored"
        );
    }

    #[test]
    #[ignore]
    #[cfg(unix)]
    fn export_bindings_to_repo() {
        export_bindings_to(&default_bindings_path()).unwrap();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod watcher_tests {
    use super::watcher::watch_path;
    use std::{fs, sync::mpsc, time::Duration};
    #[test]
    fn watcher_detects_atomic_replacement_and_ignores_other_files() {
        // Backends can report absolute, canonical paths even for a relative watch request.
        let temp = tempfile::tempdir_in(".").unwrap();
        let target = std::path::Path::new(temp.path().file_name().unwrap()).join("config.toml");
        fs::write(&target, "before").unwrap();
        let (tx, rx) = mpsc::channel();
        let _watcher = watch_path(&target, move |path| {
            tx.send(path).unwrap();
        })
        .unwrap();
        fs::write(temp.path().join("other"), "ignored").unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_err());
        let staged = temp.path().join("staged");
        fs::write(&staged, "after").unwrap();
        fs::rename(staged, &target).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), target);
    }
}
