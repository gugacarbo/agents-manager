//! Cleanup of desktop files written by older releases.

/// Prefix of legacy sign-in `.desktop` handlers.
#[cfg(target_os = "linux")]
pub(super) const LEGACY_LOGIN_ENTRY_PREFIX: &str = "agents-manager-claude-login-";

/// Removes legacy sign-in handlers and stale `mimeapps.list` defaults.
#[cfg(target_os = "linux")]
pub(super) fn cleanup_legacy_desktop_entries() {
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
pub(super) fn remove_legacy_login_entries_in(apps_dir: &std::path::Path) {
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
pub(super) fn strip_legacy_login_associations(mimeapps: &std::path::Path) -> std::io::Result<()> {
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
