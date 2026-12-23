//! Desktop entry that lets a debug build show its own name and icon on Linux.

use super::APP_ICON_PNG;

pub(super) fn ensure_dev_desktop_entry() {
    let Some(base_dirs) = directories::BaseDirs::new() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = write_dev_desktop_entry_in(base_dirs.data_local_dir(), &exe);
}

/// Dev builds use their own file name to avoid shadowing the installed entry.
pub(super) const DEV_DESKTOP_FILE: &str = "dev.agentsmanager.app.dev.desktop";

/// Removes the legacy dev desktop entry only when it points at a debug binary.
pub(super) fn remove_previous_dev_desktop_entry(apps_dir: &std::path::Path) {
    let legacy = apps_dir.join("dev.agentsmanager.app.desktop");
    if std::fs::read_to_string(&legacy)
        .is_ok_and(|content| content.contains("/target/debug/agents-manager"))
    {
        let _ = std::fs::remove_file(legacy);
    }
}

pub(super) fn write_dev_desktop_entry_in(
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
