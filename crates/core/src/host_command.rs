//! Spawning host programs from inside an AppImage.
//!
//! The AppImage runtime points `LD_LIBRARY_PATH`, `GIO_MODULE_DIR`, `GI_TYPELIB_PATH` and similar
//! variables at the bundled libraries under `$APPDIR`. Host programs such as `secret-tool`, `ssh` or
//! Claude Desktop inherit them, load the bundle's older `glib`/`libsecret` and fail. Every spawn of a
//! host program must go through [`HostCommandExt::host_env`].

use std::ffi::{OsStr, OsString};
use std::process::Command;

/// Variables set by the AppImage runtime itself; meaningless (or misleading) to host programs.
const APPIMAGE_MARKERS: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

/// Restores a host environment on a [`Command`] when running from an AppImage.
pub trait HostCommandExt {
    /// Drops or trims every inherited variable that points inside `$APPDIR`. No-op outside an
    /// AppImage.
    fn host_env(&mut self) -> &mut Self;
}

impl HostCommandExt for Command {
    fn host_env(&mut self) -> &mut Self {
        let Some(appdir) = std::env::var_os("APPDIR").filter(|dir| !dir.is_empty()) else {
            return self;
        };
        for (key, value) in std::env::vars_os() {
            match host_value(&key, &value, &appdir) {
                HostValue::Keep => {}
                HostValue::Remove => {
                    self.env_remove(&key);
                }
                HostValue::Replace(trimmed) => {
                    self.env(&key, trimmed);
                }
            }
        }
        self
    }
}

#[derive(Debug, PartialEq, Eq)]
enum HostValue {
    Keep,
    Remove,
    Replace(OsString),
}

fn host_value(key: &OsStr, value: &OsStr, appdir: &OsStr) -> HostValue {
    if APPIMAGE_MARKERS.iter().any(|marker| key == *marker) {
        return HostValue::Remove;
    }
    let (Some(value), Some(appdir)) = (value.to_str(), appdir.to_str()) else {
        return HostValue::Keep;
    };
    let appdir = appdir.trim_end_matches('/');
    if appdir.is_empty() || !value.contains(appdir) {
        return HostValue::Keep;
    }
    let kept: Vec<&str> = value
        .split(':')
        .filter(|entry| !entry.is_empty() && !entry.starts_with(appdir))
        .collect();
    if kept.is_empty() {
        HostValue::Remove
    } else {
        HostValue::Replace(kept.join(":").into())
    }
}

#[cfg(test)]
mod tests {
    use super::{HostValue, host_value};
    use std::ffi::OsStr;

    const APPDIR: &str = "/tmp/.mount_agentsXYZ";

    fn check(key: &str, value: &str) -> HostValue {
        host_value(OsStr::new(key), OsStr::new(value), OsStr::new(APPDIR))
    }

    #[test]
    fn removes_variables_that_only_point_into_the_bundle() {
        assert_eq!(
            check(
                "LD_LIBRARY_PATH",
                "/tmp/.mount_agentsXYZ/usr/lib/:/tmp/.mount_agentsXYZ/lib64/:"
            ),
            HostValue::Remove
        );
        assert_eq!(
            check(
                "GIO_MODULE_DIR",
                "/tmp/.mount_agentsXYZ//usr/lib/gio/modules"
            ),
            HostValue::Remove
        );
        assert_eq!(
            check("APPIMAGE", "/home/u/.local/bin/app"),
            HostValue::Remove
        );
    }

    #[test]
    fn keeps_host_entries_of_mixed_path_lists() {
        assert_eq!(
            check(
                "PATH",
                "/tmp/.mount_agentsXYZ/usr/bin:/usr/local/bin:/usr/bin"
            ),
            HostValue::Replace("/usr/local/bin:/usr/bin".into())
        );
    }

    #[test]
    fn leaves_unrelated_variables_untouched() {
        assert_eq!(check("HOME", "/home/u"), HostValue::Keep);
        assert_eq!(
            check("XDG_DATA_DIRS", "/usr/local/share/:/usr/share/"),
            HostValue::Keep
        );
    }
}
