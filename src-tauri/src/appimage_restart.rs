//! Restarting the app from inside an AppImage after an update.
//!
//! Tauri restarts by spawning `$APPIMAGE` with this process's environment, so the new AppImage
//! inherits `LD_LIBRARY_PATH` and friends pointing at the old, about-to-be-unmounted `$APPDIR`. Its
//! `AppRun` shebang (`/usr/bin/env`) then loads the bundled `libsystemd` and dies before the app
//! starts. This module performs the restart itself with a host environment instead.

use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};

use agents_manager_core::host_command::HostCommandExt;
use tauri::{AppHandle, RunEvent, Runtime};

static RESTART_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Handles AppImage restarts; call it from the app's run-event callback.
pub fn handle_run_event<R: Runtime>(app: &AppHandle<R>, event: &RunEvent) {
    match event {
        RunEvent::ExitRequested { code, .. } if *code == Some(tauri::RESTART_EXIT_CODE) => {
            RESTART_REQUESTED.store(true, Ordering::Relaxed);
        }
        RunEvent::Exit => {
            let Some(appimage) = restart_target(
                RESTART_REQUESTED.load(Ordering::Relaxed),
                std::env::var_os("APPIMAGE"),
            ) else {
                return;
            };
            relaunch(
                // Otherwise the new process finds the instance name taken and exits.
                || tauri_plugin_single_instance::destroy(app),
                || {
                    if let Err(err) = std::process::Command::new(&appimage)
                        .args(std::env::args_os().skip(1))
                        .host_env()
                        .spawn()
                    {
                        eprintln!(
                            "failed to restart AppImage {}: {err}",
                            appimage.to_string_lossy()
                        );
                    }
                },
            );
            app.cleanup_before_exit();
            std::process::exit(0);
        }
        _ => {}
    }
}

fn relaunch(release_instance: impl FnOnce(), spawn: impl FnOnce()) {
    release_instance();
    spawn();
}

/// The AppImage to relaunch, when a restart was requested and we run from an AppImage.
fn restart_target(requested: bool, appimage: Option<OsString>) -> Option<OsString> {
    appimage.filter(|path| requested && !path.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{relaunch, restart_target};
    use std::ffi::OsString;

    #[test]
    fn releases_the_instance_name_before_spawning() {
        let order = std::cell::RefCell::new(Vec::new());
        relaunch(
            || order.borrow_mut().push("release"),
            || order.borrow_mut().push("spawn"),
        );
        assert_eq!(*order.borrow(), ["release", "spawn"]);
    }

    #[test]
    fn relaunches_only_requested_restarts_from_an_appimage() {
        let appimage = || Some(OsString::from("/home/user/.local/bin/app"));
        assert_eq!(restart_target(true, appimage()), appimage());
        assert_eq!(restart_target(false, appimage()), None);
        assert_eq!(restart_target(true, None), None);
        assert_eq!(restart_target(true, Some(OsString::new())), None);
    }
}
