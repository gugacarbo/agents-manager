//! Cross-platform external URL opening for OAuth sign-in flows.

use std::{
    process::{Command, Stdio},
    thread,
    time::Duration,
};

use agents_manager_core::host_command::HostCommandExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetOs {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Linux,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    MacOs,
}

impl TargetOs {
    fn current() -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        {
            Ok(Self::Linux)
        }
        #[cfg(target_os = "macos")]
        {
            Ok(Self::MacOs)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            Err("Could not open the sign-in page in a browser.".to_owned())
        }
    }
}

fn opener_program_for(os: TargetOs) -> &'static str {
    match os {
        TargetOs::Linux => "xdg-open",
        TargetOs::MacOs => "/usr/bin/open",
    }
}

fn validate_external_url(url: &str) -> Result<(), String> {
    let parsed = url::Url::parse(url)
        .map_err(|_| "Could not open the sign-in page in a browser.".to_owned())?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return Err("Could not open the sign-in page in a browser.".to_owned());
    }
    Ok(())
}

fn build_open_command(os: TargetOs, url: &str) -> Result<Command, String> {
    validate_external_url(url)?;
    let mut command = Command::new(opener_program_for(os));
    command
        .host_env()
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

/// Opens an external `http://` or `https://` URL in the user's default browser.
pub(crate) fn open_external_url(url: &str) -> Result<(), String> {
    let os = TargetOs::current()?;
    let mut opener = build_open_command(os, url)?
        .spawn()
        .map_err(|_| "Could not open the sign-in page in a browser.".to_owned())?;
    thread::sleep(Duration::from_millis(100));
    if opener
        .try_wait()
        .is_ok_and(|status| status.is_some_and(|status| !status.success()))
    {
        return Err("Could not open the sign-in page in a browser.".to_owned());
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn builds_platform_specific_open_command_and_validates_scheme() {
        let linux_cmd =
            build_open_command(TargetOs::Linux, "https://example.com/auth").expect("linux cmd");
        assert_eq!(linux_cmd.get_program(), OsStr::new("xdg-open"));
        assert_eq!(
            linux_cmd.get_args().collect::<Vec<_>>(),
            vec![OsStr::new("https://example.com/auth")]
        );

        let macos_cmd =
            build_open_command(TargetOs::MacOs, "http://127.0.0.1:8080/cb").expect("macos cmd");
        assert_eq!(macos_cmd.get_program(), OsStr::new("/usr/bin/open"));
        assert_eq!(
            macos_cmd.get_args().collect::<Vec<_>>(),
            vec![OsStr::new("http://127.0.0.1:8080/cb")]
        );

        assert!(build_open_command(TargetOs::Linux, "file:///etc/passwd").is_err());
        assert!(build_open_command(TargetOs::MacOs, "javascript:alert(1)").is_err());
        assert!(build_open_command(TargetOs::Linux, "not a url").is_err());
    }
}
