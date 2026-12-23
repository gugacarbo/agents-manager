//! Hardened OpenSSH arguments, child environment and proxy detection.
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

/// Hardened OpenSSH `-o` arguments shared by every non-config invocation.
///
/// These include the proxy/control overrides that keep a connection direct and
/// unauthenticated-by-reuse. Config-only (`-G`) invocations deliberately omit the
/// proxy overrides (see [`hardened_args`]) so proxy configuration stays visible
/// to the caller that rejects it.
pub(super) const BASE_HARDENED_ARGS: &[&str] = &[
    "-o",
    "BatchMode=yes",
    "-o",
    "StrictHostKeyChecking=yes",
    "-o",
    "ForwardAgent=no",
    "-o",
    "ClearAllForwardings=yes",
    "-o",
    "PermitLocalCommand=no",
];

/// `ConnectTimeout` derived from the transport's own operation timeout (never
/// a fixed constant), clamped to at least one second.
pub(super) fn connect_timeout_arg(timeout: Duration) -> String {
    format!("ConnectTimeout={}", timeout.as_secs().clamp(1, 3600))
}

pub(super) const PROXY_HARDENED_ARGS: &[&str] = &[
    "-o",
    "ProxyJump=none",
    "-o",
    "ProxyCommand=none",
    "-o",
    "ControlMaster=no",
    "-o",
    "ControlPath=none",
];

/// The single hardened-argument helper for `run` and `remote_command`.
///
/// In `-G` (config-only) mode the proxy overrides are NOT applied: `ssh -G` is
/// used to detect a configured proxy, which callers reject. Every real
/// connection applies the full set, proxy overrides included.
pub(super) fn hardened_args(config_only: bool, timeout: Duration) -> Vec<String> {
    let mut args: Vec<String> = BASE_HARDENED_ARGS
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
    args.push("-o".into());
    args.push(connect_timeout_arg(timeout));
    if !config_only {
        args.extend(PROXY_HARDENED_ARGS.iter().map(|arg| (*arg).to_owned()));
    }
    args
}

/// Environment allowlist for the ssh child: only variables ssh genuinely
/// needs are inherited. Everything else (notably `LD_PRELOAD` and other
/// loader/path hooks a writable `PATH` could abuse via a bare `ssh`) is
/// dropped. AppImage-internal entries are trimmed from the kept values, and
/// `LC_MESSAGES=C` pins ssh's diagnostics to the English substrings used by
/// [`classify_stderr`] regardless of the user's locale.
// XDG_RUNTIME_DIR locates IdentityAgent sockets; KRB5CCNAME locates GSSAPI tickets.
pub(super) const CHILD_ENV_ALLOWLIST: &[&str] = &[
    "HOME",
    "PATH",
    "SSH_AUTH_SOCK",
    "USER",
    "LOGNAME",
    "LANG",
    "XDG_RUNTIME_DIR",
    "KRB5CCNAME",
];

pub(super) fn configure_child_env(command: &mut Command) {
    command.env_clear();
    let appdir = std::env::var_os("APPDIR").filter(|dir| !dir.is_empty());
    for key in CHILD_ENV_ALLOWLIST {
        let Some(value) = std::env::var_os(key) else {
            continue;
        };
        if let Some(trimmed) = trim_appdir_entries(&value, appdir.as_deref()) {
            command.env(key, trimmed);
        }
    }
    command.env("LC_MESSAGES", "C");
}

pub(super) fn trim_appdir_entries(
    value: &std::ffi::OsStr,
    appdir: Option<&std::ffi::OsStr>,
) -> Option<std::ffi::OsString> {
    let (Some(value), Some(appdir)) = (value.to_str(), appdir.and_then(|dir| dir.to_str())) else {
        return Some(value.to_os_string());
    };
    let appdir = appdir.trim_end_matches('/');
    if appdir.is_empty() || !value.contains(appdir) {
        return Some(std::ffi::OsString::from(value));
    }
    let kept: Vec<&str> = value
        .split(':')
        .filter(|entry| !entry.is_empty() && !entry.starts_with(appdir))
        .collect();
    (!kept.is_empty()).then(|| kept.join(":").into())
}

/// Resolves a bare `ssh` program name to an absolute system path when one
/// exists, so a writable directory early in `PATH` cannot shadow the client.
/// An explicitly configured path is used unchanged; if no absolute candidate
/// exists we keep the bare name (PATH lookup) and spawn failure stays typed.
pub(super) fn ssh_program(program: &Path) -> PathBuf {
    if program.components().count() > 1 || program.is_absolute() {
        return program.to_path_buf();
    }
    ["/usr/bin/ssh", "/bin/ssh", "/usr/local/bin/ssh"]
        .iter()
        .map(PathBuf::from)
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| program.to_path_buf())
}

/// Returns `"ProxyJump"`/`"ProxyCommand"` when the `ssh -G` output resolves
/// through a proxy, `None` for a direct route.
pub(super) fn proxy_kind(resolved: &str) -> Option<&'static str> {
    let mut kind = None;
    for line in resolved.lines() {
        if line
            .strip_prefix("proxycommand ")
            .is_some_and(|value| !value.eq_ignore_ascii_case("none"))
        {
            kind = Some("ProxyCommand");
        } else if line
            .strip_prefix("proxyjump ")
            .is_some_and(|value| !value.eq_ignore_ascii_case("none"))
        {
            kind = Some("ProxyJump");
        }
    }
    kind
}
