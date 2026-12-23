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
    let mut command = std::process::Command::new("gsettings");
    command.host_env().args(args);
    run_bounded(command, "gsettings", GSETTINGS_TIMEOUT)
}

/// Runs `command` for at most `timeout`. Both pipes are drained while it runs, so output larger
/// than the pipe buffer cannot stall the child, and the child is killed on every error path.
#[cfg(any(target_os = "linux", all(test, unix)))]
fn run_bounded(
    mut command: std::process::Command,
    program: &str,
    timeout: std::time::Duration,
) -> Result<String, CoreError> {
    use std::process::Stdio;

    let io_error = |message: String| CoreError::IoError { message };
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| io_error(format!("failed to run {program}: {err}")))?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());

    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io_error(match result {
                    Err(err) => format!("failed to wait for {program}: {err}"),
                    _ => format!("{program} did not answer in time"),
                }));
            }
        }
    };

    // Bounded too: a grandchild may keep a pipe open after the child exits.
    let read = |pipe: std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>| {
        pipe.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            .map_err(|_| io_error(format!("{program} did not answer in time")))?
            .map_err(|err| io_error(format!("failed to read {program} output: {err}")))
    };
    let stdout = read(stdout)?;
    let stderr = read(stderr)?;
    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr).trim().to_owned();
        return Err(io_error(if stderr.is_empty() {
            format!("{program} exited with status {status}")
        } else {
            stderr
        }));
    }

    Ok(String::from_utf8_lossy(&stdout).trim().to_owned())
}

/// Reads `pipe` to the end on its own thread.
#[cfg(any(target_os = "linux", all(test, unix)))]
fn drain(
    pipe: Option<impl std::io::Read + Send + 'static>,
) -> std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut output = Vec::new();
        let result = match pipe {
            Some(mut pipe) => pipe.read_to_end(&mut output).map(|_| output),
            None => Ok(output),
        };
        let _ = tx.send(result);
    });
    rx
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
            let name = crate::native_text::text(crate::native_text::Text::ShortcutName);
            run_gsettings(&["set", &schema_with_path, "name", name])?;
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

/// Serializes every write of the OS keybinding.
static SYNC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Synchronizes the configured global tray shortcut with the desktop environment.
pub(crate) fn sync_tray_shortcut(shortcut: Option<&str>) -> Result<(), CoreError> {
    sync_latest_tray_shortcut(|| shortcut.map(str::to_owned))
}

/// Like [`sync_tray_shortcut`], but reads the shortcut only once no other sync is running, so a
/// background sync that waited cannot write back a value that has since been replaced.
pub(crate) fn sync_latest_tray_shortcut(
    read: impl FnOnce() -> Option<String>,
) -> Result<(), CoreError> {
    serialized(read, |shortcut| apply_tray_shortcut(shortcut.as_deref()))
}

fn serialized<T>(
    read: impl FnOnce() -> T,
    apply: impl FnOnce(T) -> Result<(), CoreError>,
) -> Result<(), CoreError> {
    let _guard = SYNC_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    apply(read())
}

fn apply_tray_shortcut(shortcut: Option<&str>) -> Result<(), CoreError> {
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

    #[cfg(unix)]
    fn shell(script: &str) -> std::process::Command {
        let mut command = std::process::Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[cfg(unix)]
    #[test]
    fn drains_output_larger_than_the_pipe_buffer() {
        let script = "head -c 300000 /dev/zero | tr '\\0' a; head -c 300000 /dev/zero >&2";
        let output = run_bounded(shell(script), "sh", std::time::Duration::from_secs(10));
        assert_eq!(output.map(|out| out.len()).ok(), Some(300_000));
    }

    #[cfg(unix)]
    #[test]
    fn gives_up_at_the_timeout_on_a_hung_command() {
        let started = std::time::Instant::now();
        let result = run_bounded(
            shell("exec sleep 30"),
            "sh",
            std::time::Duration::from_millis(100),
        );
        assert!(result.is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    #[test]
    fn a_sync_that_waited_applies_the_value_current_when_it_runs() {
        let current = std::sync::Arc::new(std::sync::Mutex::new("old"));
        let (applied_tx, applied_rx) = std::sync::mpsc::channel();
        let guard = SYNC_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let thread = std::thread::spawn({
            let current = std::sync::Arc::clone(&current);
            move || {
                serialized(
                    || current.lock().map(|value| *value).ok(),
                    |value| {
                        let _ = applied_tx.send(value);
                        Ok(())
                    },
                )
            }
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        if let Ok(mut value) = current.lock() {
            *value = "new";
        }
        drop(guard);
        assert!(thread.join().is_ok_and(|result| result.is_ok()));
        assert_eq!(applied_rx.recv().ok().flatten(), Some("new"));
    }
}
