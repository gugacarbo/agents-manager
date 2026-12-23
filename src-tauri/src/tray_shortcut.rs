use agents_manager_core::error::CoreError;
#[cfg(target_os = "linux")]
use agents_manager_core::host_command::HostCommandExt;

#[cfg(target_os = "linux")]
const MEDIA_KEYS_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
#[cfg(target_os = "linux")]
const CUSTOM_BINDING_SCHEMA: &str =
    "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
#[cfg(target_os = "linux")]
const CUSTOM_BINDING_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/agents-manager-tray/";
#[cfg(target_os = "linux")]
const CUSTOM_BINDING_NAME: &str = "Agents Manager - Open tray menu";
#[cfg(target_os = "linux")]
const DBUS_BUS_NAME: &str = "dev.agentsmanager.app";
#[cfg(target_os = "linux")]
const DBUS_OBJECT_PATH: &str = "/dev/agentsmanager/Tray";
#[cfg(target_os = "linux")]
const DBUS_INTERFACE: &str = "dev.agentsmanager.Tray";
#[cfg(target_os = "linux")]
const DBUS_METHOD: &str = "ToggleTrayMenu";

#[cfg(any(target_os = "linux", test))]
fn is_gnome_desktop(xdg_current_desktop: Option<&str>) -> bool {
    xdg_current_desktop.is_some_and(|value| {
        value
            .split(':')
            .any(|entry| entry.trim().eq_ignore_ascii_case("gnome"))
    })
}

#[cfg(any(target_os = "linux", test))]
fn parse_gsettings_strv(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "@as []" || trimmed == "[]" {
        return Vec::new();
    }
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);

    inner
        .split(',')
        .filter_map(|item| {
            let item = item.trim();
            let unquoted = item
                .strip_prefix('\'')
                .and_then(|s| s.strip_suffix('\''))
                .or_else(|| item.strip_prefix('"').and_then(|s| s.strip_suffix('"')))
                .unwrap_or(item)
                .trim();
            if unquoted.is_empty() {
                None
            } else {
                Some(unquoted.to_owned())
            }
        })
        .collect()
}

#[cfg(any(target_os = "linux", test))]
fn format_gsettings_strv(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".to_owned();
    }
    let quoted: Vec<String> = items
        .iter()
        .map(|item| format!("'{}'", item.replace('\'', "\\'")))
        .collect();
    format!("[{}]", quoted.join(", "))
}

#[cfg(target_os = "linux")]
const GSETTINGS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Runs `gsettings` and returns its stdout. A hung settings daemon cannot block the caller:
/// the process is killed once `GSETTINGS_TIMEOUT` passes.
#[cfg(target_os = "linux")]
fn run_gsettings(args: &[&str]) -> Result<String, CoreError> {
    use std::process::Stdio;

    let mut command = std::process::Command::new("gsettings");
    command
        .host_env()
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|err| CoreError::IoError {
        message: format!("failed to run gsettings: {err}"),
    })?;

    let deadline = std::time::Instant::now() + GSETTINGS_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CoreError::IoError {
                    message: "gsettings did not answer in time".to_owned(),
                });
            }
            Err(err) => {
                return Err(CoreError::IoError {
                    message: format!("failed to wait for gsettings: {err}"),
                });
            }
        }
    }

    let output = child.wait_with_output().map_err(|err| CoreError::IoError {
        message: format!("failed to read gsettings output: {err}"),
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(CoreError::IoError {
            message: if stderr.is_empty() {
                format!("gsettings exited with status {}", output.status)
            } else {
                stderr
            },
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(target_os = "linux")]
fn build_dbus_trigger_command() -> String {
    if std::process::Command::new("gdbus")
        .host_env()
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
    {
        return format!(
            "gdbus call --session --dest {DBUS_BUS_NAME} --object-path {DBUS_OBJECT_PATH} --method {DBUS_INTERFACE}.{DBUS_METHOD}"
        );
    }

    format!("busctl --user call {DBUS_BUS_NAME} {DBUS_OBJECT_PATH} {DBUS_INTERFACE} {DBUS_METHOD}")
}

#[cfg(target_os = "linux")]
fn sync_gnome_shortcut(shortcut: Option<&str>) -> Result<(), CoreError> {
    if !is_gnome_desktop(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref()) {
        return Ok(());
    }

    let current_raw = run_gsettings(&["get", MEDIA_KEYS_SCHEMA, "custom-keybindings"])?;
    let mut paths = parse_gsettings_strv(&current_raw);
    let schema_with_path = format!("{CUSTOM_BINDING_SCHEMA}:{CUSTOM_BINDING_PATH}");

    match shortcut {
        Some(canonical) => {
            let gtk_accel = agents_manager_core::preferences::to_gtk_accelerator(canonical)?;
            let trigger_command = build_dbus_trigger_command();
            run_gsettings(&["set", &schema_with_path, "name", CUSTOM_BINDING_NAME])?;
            run_gsettings(&["set", &schema_with_path, "command", &trigger_command])?;
            run_gsettings(&["set", &schema_with_path, "binding", &gtk_accel])?;
            if !paths.iter().any(|entry| entry == CUSTOM_BINDING_PATH) {
                paths.push(CUSTOM_BINDING_PATH.to_owned());
                let formatted = format_gsettings_strv(&paths);
                run_gsettings(&["set", MEDIA_KEYS_SCHEMA, "custom-keybindings", &formatted])?;
            }
        }
        None => {
            let had_entry = paths.iter().any(|entry| entry == CUSTOM_BINDING_PATH);
            if had_entry {
                paths.retain(|entry| entry != CUSTOM_BINDING_PATH);
                let formatted = format_gsettings_strv(&paths);
                run_gsettings(&["set", MEDIA_KEYS_SCHEMA, "custom-keybindings", &formatted])?;
                run_gsettings(&["reset", &schema_with_path, "binding"])?;
                run_gsettings(&["reset", &schema_with_path, "command"])?;
                run_gsettings(&["reset", &schema_with_path, "name"])?;
            }
        }
    }

    Ok(())
}

/// Synchronizes the configured global tray shortcut with the desktop environment.
pub(crate) fn sync_tray_shortcut(shortcut: Option<&str>) -> Result<(), CoreError> {
    #[cfg(target_os = "linux")]
    {
        sync_gnome_shortcut(shortcut)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = shortcut;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
struct TrayControlService<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
}

#[cfg(target_os = "linux")]
#[zbus::interface(name = "dev.agentsmanager.Tray")]
impl<R: tauri::Runtime> TrayControlService<R> {
    async fn toggle_tray_menu(&self) {
        crate::tray::toggle_tray_menu_from_shortcut(&self.app);
    }
}

/// Exposes a session D-Bus control endpoint so global OS keybindings can toggle the tray menu.
#[cfg(target_os = "linux")]
pub(crate) fn spawn_tray_dbus_control<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        let service = TrayControlService { app };
        let conn = match zbus::connection::Builder::session()
            .and_then(|b| b.name(DBUS_BUS_NAME))
            .and_then(|b| b.serve_at(DBUS_OBJECT_PATH, service))
        {
            Ok(builder) => match builder.build().await {
                Ok(conn) => conn,
                Err(err) => {
                    eprintln!("failed to connect session D-Bus for tray shortcut: {err}");
                    return;
                }
            },
            Err(err) => {
                eprintln!("failed to configure session D-Bus for tray shortcut: {err}");
                return;
            }
        };

        let _keep_alive = conn;
        std::future::pending::<()>().await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_gnome_desktop_variants() {
        assert!(is_gnome_desktop(Some("ubuntu:GNOME")));
        assert!(is_gnome_desktop(Some("GNOME")));
        assert!(is_gnome_desktop(Some("pop:gnome")));
        assert!(!is_gnome_desktop(Some("KDE")));
        assert!(!is_gnome_desktop(None));
    }

    #[test]
    fn parses_and_formats_gsettings_strv() {
        assert_eq!(parse_gsettings_strv("@as []"), Vec::<String>::new());
        assert_eq!(parse_gsettings_strv("[]"), Vec::<String>::new());
        assert_eq!(
            parse_gsettings_strv(
                "['/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/']"
            ),
            vec!["/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/"]
        );
        assert_eq!(format_gsettings_strv(&[]), "@as []");
        assert_eq!(
            format_gsettings_strv(&["a".to_owned(), "b".to_owned()]),
            "['a', 'b']"
        );
    }
}
