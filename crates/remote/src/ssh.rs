use agents_manager_core::{
    domain::{SshConnection, SshEnvironment, SshEnvironmentDraft, SshErrorKind, SshInventory},
    error::CoreError,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
/// POSIX inventory probe run on the remote host (see `inventory_command`).
const INVENTORY_SCRIPT: &str = r#"am_has_agent() {
    command -v "$1" >/dev/null 2>&1 ||
        { test -n "${HOME:-}" && test -f "$HOME/.local/bin/$1" && test -x "$HOME/.local/bin/$1"; }
}
printf 'AM_SSH_INVENTORY_V1\n'
printf 'host='; hostname
printf 'user='; id -un
if am_has_agent claude; then printf 'claude=1\n'; else printf 'claude=0\n'; fi
if am_has_agent codex; then printf 'codex=1\n'; else printf 'codex=0\n'; fi
printf 'AM_SSH_END_V1\n'"#;

fn error(kind: SshErrorKind, message: &str) -> CoreError {
    CoreError::SshError {
        kind,
        message: message.into(),
    }
}
fn valid(value: &str, host: bool) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && !value.starts_with('-')
        && value.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'.' | b'_' | b'-')
                || (host && matches!(b, b':' | b'[' | b']' | b'%'))
        })
}
/// Alias/user predicate shared with alias discovery: a suggested alias is
/// always one `validate()` accepts.
pub fn is_valid_alias(value: &str) -> bool {
    valid(value, false)
}
/// Host predicate shared with `validate()` (also allows `:`/`[`/`]`/`%` for
/// IPv6 literals and zone ids).
pub fn is_valid_host(value: &str) -> bool {
    valid(value, true)
}
pub fn validate(draft: &SshEnvironmentDraft) -> Result<(), CoreError> {
    if draft.name.trim().is_empty()
        || draft.name.len() > 255
        || draft.name.chars().any(char::is_control)
    {
        return Err(error(
            SshErrorKind::InvalidInput,
            "Enter a valid environment name.",
        ));
    }
    let valid_connection = match &draft.connection {
        SshConnection::Alias { alias } => valid(alias, false),
        SshConnection::Manual { host, user, port } => {
            valid(host, true) && valid(user, false) && *port > 0
        }
    };
    if !valid_connection {
        return Err(error(
            SshErrorKind::InvalidInput,
            "Enter a valid SSH destination, user and port.",
        ));
    }
    Ok(())
}
/// Lists the usable environments. An entry that fails validation (or repeats
/// an id) is logged and skipped, so one bad entry never hides the others.
pub fn list_environments(registry: &Path) -> Result<Vec<SshEnvironment>, CoreError> {
    match fs::read(registry) {
        Ok(bytes) => {
            let values: Vec<serde_json::Value> = serde_json::from_slice(&bytes)?;
            Ok(usable_entries(values))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}
/// Strict load used before any write: a corrupt registry is refused wholesale,
/// so saving can never silently drop an invalid sibling entry.
fn load_strict(registry: &Path) -> Result<Vec<SshEnvironment>, CoreError> {
    match fs::read(registry) {
        Ok(bytes) => {
            let items: Vec<SshEnvironment> = serde_json::from_slice(&bytes)?;
            validate_registry_entries(&items)?;
            Ok(items)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}
/// Keeps the well-formed, unique entries and logs each discarded one.
fn usable_entries(values: Vec<serde_json::Value>) -> Vec<SshEnvironment> {
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::new();
    for (index, value) in values.into_iter().enumerate() {
        let described = registry_entry_id(&value)
            .map(|id| format!("id {id:?}"))
            .unwrap_or_else(|| format!("entry #{index}"));
        match serde_json::from_value::<SshEnvironment>(value) {
            Ok(entry) if entry_is_well_formed(&entry) && seen.insert(entry.id.clone()) => {
                kept.push(entry);
            }
            _ => eprintln!("Skipping invalid SSH environment registry {described}."),
        }
    }
    kept
}
fn entry_is_well_formed(entry: &SshEnvironment) -> bool {
    entry.id.trim() == entry.id
        && !entry.id.is_empty()
        && entry.id.len() <= 255
        && !entry.id.chars().any(char::is_control)
        && validate(&SshEnvironmentDraft {
            name: entry.name.clone(),
            connection: entry.connection.clone(),
        })
        .is_ok()
}
fn registry_error(message: &str) -> CoreError {
    error(SshErrorKind::InvalidInput, message)
}
/// Quarantines a hand-edited/corrupt registry by refusing it wholesale with a
/// visible error: invalid entries and duplicate ids would otherwise make
/// lookups silently pick the first match and removals delete several entries.
fn validate_registry_entries(items: &[SshEnvironment]) -> Result<(), CoreError> {
    let mut seen = std::collections::HashSet::new();
    for item in items {
        if item.id.trim() != item.id
            || item.id.is_empty()
            || item.id.len() > 255
            || item.id.chars().any(char::is_control)
            || !seen.insert(item.id.clone())
        {
            return Err(registry_error(
                "The SSH environment registry contains invalid or duplicate entries. \
                 Fix or remove the registry file and try again.",
            ));
        }
        validate(&SshEnvironmentDraft {
            name: item.name.clone(),
            connection: item.connection.clone(),
        })
        .map_err(|_| {
            registry_error(
                "The SSH environment registry contains an invalid entry. \
                 Fix or remove the registry file and try again.",
            )
        })?;
    }
    Ok(())
}
fn store<T: serde::Serialize>(registry: &Path, items: &[T]) -> Result<(), CoreError> {
    let parent = registry
        .parent()
        .ok_or_else(|| error(SshErrorKind::InvalidInput, "Invalid registry path."))?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&serde_json::to_vec_pretty(items)?)?;
    temp.as_file().sync_all()?;
    temp.persist(registry)
        .map_err(|e| CoreError::from(e.error))?;
    Ok(())
}
pub fn save_environment(
    registry: &Path,
    id: Option<&str>,
    draft: &SshEnvironmentDraft,
) -> Result<SshEnvironment, CoreError> {
    validate(draft)?;
    let mut items = load_strict(registry)?;
    let id = if let Some(id) = id {
        if !items.iter().any(|e| e.id == id) {
            return Err(CoreError::NotFound { target: id.into() });
        }
        id.to_owned()
    } else {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| error(SshErrorKind::Protocol, "System clock unavailable."))?
            .as_nanos();
        format!(
            "{:x}",
            Sha256::digest(format!("{nanos}-{}", draft.name).as_bytes())
        )
    };
    let env = SshEnvironment {
        id,
        name: draft.name.clone(),
        connection: draft.connection.clone(),
    };
    // Refuse a second registration of the same destination (a different name
    // for the same target only multiplies ssh processes on list/open).
    if items
        .iter()
        .any(|item| item.id != env.id && item.connection == env.connection)
    {
        return Err(error(
            SshErrorKind::InvalidInput,
            "An environment with the same SSH destination already exists.",
        ));
    }
    // Replace in place on edit so registration order is stable.
    match items.iter().position(|item| item.id == env.id) {
        Some(index) => items[index] = env.clone(),
        None => items.push(env.clone()),
    }
    store(registry, &items)?;
    Ok(env)
}
/// Raw registry entries, one JSON value per entry. Removal works on this
/// per-entry view so a single corrupt entry never blocks deleting another.
fn read_registry_values(registry: &Path) -> Result<Vec<serde_json::Value>, CoreError> {
    match fs::read(registry) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| {
            registry_error(
                "The SSH environment registry file is not a JSON array; \
                 it cannot be edited per-entry. Fix the registry file and try again.",
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}
fn registry_entry_id(value: &serde_json::Value) -> Option<&str> {
    value.get("id").and_then(serde_json::Value::as_str)
}
pub fn remove_environment(registry: &Path, id: &str) -> Result<(), CoreError> {
    // Removal tolerates invalid sibling entries: match by raw `id` and keep
    // every other entry verbatim, so a fixable entry is never discarded.
    // Listing/saving still refuse a corrupt registry wholesale.
    let values = read_registry_values(registry)?;
    let before = values.len();
    let remaining: Vec<serde_json::Value> = values
        .into_iter()
        .filter(|value| registry_entry_id(value) != Some(id))
        .collect();
    if before == remaining.len() {
        return Err(CoreError::NotFound { target: id.into() });
    }
    store(registry, &remaining)
}
pub(crate) fn terminate(child: &mut std::process::Child) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        let _ = nix::sys::signal::killpg(
            nix::unistd::Pid::from_raw(pid),
            nix::sys::signal::Signal::SIGKILL,
        );
    }
    let _ = child.kill();
    let _ = child.wait();
}
/// Spawns `command`, retrying only `ETXTBSY` for a few milliseconds.
///
/// Linux returns `ETXTBSY` when the executable is being replaced or written at the exact instant of
/// the `execve` (for example the `ssh` package being upgraded), and the window is transient. Any
/// other error is returned immediately, unchanged.
pub(crate) fn spawn_retrying_txtbusy(
    command: &mut Command,
) -> std::io::Result<std::process::Child> {
    /// `ETXTBSY` on Linux.
    #[cfg(target_os = "linux")]
    const ETXTBSY: i32 = 26;
    #[cfg(not(target_os = "linux"))]
    {
        command.spawn()
    }
    #[cfg(target_os = "linux")]
    {
        let mut attempts = 0;
        loop {
            match command.spawn() {
                Err(e) if e.raw_os_error() == Some(ETXTBSY) && attempts < 5 => {
                    attempts += 1;
                    thread::sleep(Duration::from_millis(25));
                }
                other => return other,
            }
        }
    }
}
/// Hardened OpenSSH `-o` arguments shared by every non-config invocation.
///
/// These include the proxy/control overrides that keep a connection direct and
/// unauthenticated-by-reuse. Config-only (`-G`) invocations deliberately omit the
/// proxy overrides (see [`hardened_args`]) so proxy configuration stays visible
/// to the caller that rejects it.
const BASE_HARDENED_ARGS: &[&str] = &[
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
fn connect_timeout_arg(timeout: Duration) -> String {
    format!("ConnectTimeout={}", timeout.as_secs().clamp(1, 3600))
}
const PROXY_HARDENED_ARGS: &[&str] = &[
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
fn hardened_args(config_only: bool, timeout: Duration) -> Vec<String> {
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
const CHILD_ENV_ALLOWLIST: &[&str] = &["HOME", "PATH", "SSH_AUTH_SOCK", "USER", "LOGNAME", "LANG"];

fn configure_child_env(command: &mut Command) {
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

fn trim_appdir_entries(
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
fn ssh_program(program: &Path) -> PathBuf {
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
fn proxy_kind(resolved: &str) -> Option<&'static str> {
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

/// Classifies ssh stderr (pinned to `LC_MESSAGES=C`) into typed error kinds.
/// Raw stderr text is never surfaced; only these generic messages are.
/// Maps the captured stderr of a failed remote session start to the error the
/// user can act on. `msg` must be lowercase. Returns `None` when stderr says
/// nothing usable, so the caller keeps its own message.
pub(crate) fn classify_session_failure(msg: &str) -> Option<CoreError> {
    let msg = msg.trim();
    if msg.is_empty() {
        return None;
    }
    if msg.contains("python3") && (msg.contains("not found") || msg.contains("no such file")) {
        return Some(error(
            SshErrorKind::Protocol,
            "Remote host has no /usr/bin/python3, which the remote library requires.",
        ));
    }
    Some(classify_stderr(msg))
}

fn classify_stderr(msg: &str) -> CoreError {
    if msg.contains("host key")
        || msg.contains("remote host identification")
        || msg.contains("no matching host key")
        || msg.contains("offending ssh key")
    {
        error(
            SshErrorKind::HostKey,
            "Host key verification failed. Verify the host identity with OpenSSH outside the app.",
        )
    } else if msg.contains("permission denied")
        || msg.contains("authentication failed")
        || msg.contains("authentication cancel")
        || msg.contains("auth failed")
    {
        error(
            SshErrorKind::Authentication,
            "SSH authentication failed. Configure non-interactive OpenSSH authentication outside the app.",
        )
    } else if msg.contains("timed out") || msg.contains("timedout") || msg.contains("timeout") {
        error(SshErrorKind::Timeout, "SSH connection timed out.")
    } else {
        error(
            SshErrorKind::Connection,
            "SSH connection failed. Check the destination and OpenSSH configuration.",
        )
    }
}

/// Drains `reader` to EOF keeping at most `cap + 1` bytes.
///
/// Bytes beyond the cap are discarded (but still read) so a chatty child never
/// blocks on a full pipe merely because its output exceeded the limit.
fn drain_capped(mut reader: impl Read, cap: usize) -> (Vec<u8>, bool) {
    let mut kept = Vec::new();
    let mut total = 0usize;
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                total = total.saturating_add(read);
                if kept.len() <= cap {
                    let room = cap + 1 - kept.len();
                    kept.extend_from_slice(&buffer[..read.min(room)]);
                }
            }
        }
    }
    (kept, total > cap)
}

#[derive(Debug, Clone)]
pub struct SshTransport {
    program: PathBuf,
    config: Option<PathBuf>,
    timeout: Duration,
}
impl Default for SshTransport {
    fn default() -> Self {
        Self {
            program: PathBuf::from("ssh"),
            config: None,
            timeout: Duration::from_secs(15),
        }
    }
}
impl SshTransport {
    pub fn new(program: PathBuf, config: Option<PathBuf>, timeout: Duration) -> Self {
        Self {
            program,
            config,
            timeout,
        }
    }
    fn run(&self, draft: &SshEnvironmentDraft, config_only: bool) -> Result<String, CoreError> {
        self.run_with_destination(draft, config_only, None, Instant::now() + self.timeout)
    }
    fn run_with_destination(
        &self,
        draft: &SshEnvironmentDraft,
        config_only: bool,
        destination: Option<(&str, Option<&str>)>,
        deadline: Instant,
    ) -> Result<String, CoreError> {
        validate(draft)?;
        let mut command = Command::new(ssh_program(&self.program));
        configure_child_env(&mut command);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(config) = &self.config {
            command.arg("-F").arg(config);
        }
        if config_only {
            // `-G` only prints the effective configuration and never connects;
            // proxy overrides are omitted here on purpose so a configured
            // proxy remains detectable (and rejected) by the caller.
            // LogLevel is pinned here (never on `-v` session commands, which
            // need debug output) so diagnostics stay classifiable.
            command
                .arg("-G")
                .arg("-o")
                .arg("LogLevel=ERROR")
                .args(hardened_args(true, self.timeout));
        } else {
            command.arg("-T").args(hardened_args(false, self.timeout));
        }
        if let Some((host, user)) = destination {
            if let Some(user) = user {
                command.arg("-l").arg(user);
            }
            command.arg(host);
        } else {
            match &draft.connection {
                SshConnection::Alias { alias } => {
                    command.arg(alias);
                }
                SshConnection::Manual { host, user, port } => {
                    command
                        .arg("-l")
                        .arg(user)
                        .arg("-p")
                        .arg(port.to_string())
                        .arg(host);
                }
            }
        }
        if !config_only {
            // Sent base64-encoded and run by a piped `/bin/sh`, so the login
            // shell (fish, csh, ...) never parses the POSIX script.
            command.arg(format!(
                "printf %s {} | /usr/bin/base64 -d | /bin/sh",
                crate::remote_config::encode_base64(INVENTORY_SCRIPT.as_bytes())
            ));
        }
        let mut child = spawn_retrying_txtbusy(&mut command).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                error(
                    SshErrorKind::ClientUnavailable,
                    "OpenSSH client is unavailable.",
                )
            } else {
                error(
                    SshErrorKind::Connection,
                    &format!("Could not start the SSH client: {e}."),
                )
            }
        })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| error(SshErrorKind::Protocol, "SSH output unavailable."))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| error(SshErrorKind::Protocol, "SSH error output unavailable."))?;
        let (out_tx, out_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = out_tx.send(drain_capped(stdout, 65536));
        });
        let (err_tx, err_rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = err_tx.send(drain_capped(stderr, 65536));
        });
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                Ok(None) => {
                    terminate(&mut child);
                    return Err(error(SshErrorKind::Timeout, "SSH connection timed out."));
                }
                Err(_) => {
                    terminate(&mut child);
                    return Err(error(SshErrorKind::Connection, "SSH process failed."));
                }
            }
        };
        // The child exited, but a descendant may still hold a pipe open, so the
        // reader threads cannot be joined without a deadline: bound the wait by
        // the (remaining) operation timeout plus a short grace for flush, and
        // fail as Protocol instead of blocking past the timeout.
        let join_deadline = Instant::now()
            + deadline
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(100));
        let recv_capped = |rx: &std::sync::mpsc::Receiver<(Vec<u8>, bool)>| {
            rx.recv_timeout(join_deadline.saturating_duration_since(Instant::now()))
        };
        let (output, stdout_overflow) = match recv_capped(&out_rx) {
            Ok(value) => value,
            Err(_) => {
                terminate(&mut child);
                return Err(error(SshErrorKind::Protocol, "SSH output unavailable."));
            }
        };
        let (stderr, _) = match recv_capped(&err_rx) {
            Ok(value) => value,
            Err(_) => {
                terminate(&mut child);
                return Err(error(
                    SshErrorKind::Protocol,
                    "SSH error output unavailable.",
                ));
            }
        };
        if !status.success() {
            let msg = String::from_utf8_lossy(&stderr).to_lowercase();
            return Err(classify_stderr(&msg));
        }
        if stdout_overflow || output.len() > 65536 {
            return Err(error(
                SshErrorKind::Protocol,
                "SSH output exceeded the limit.",
            ));
        }
        String::from_utf8(output)
            .map_err(|_| error(SshErrorKind::Protocol, "SSH output was not valid UTF-8."))
    }
    pub(crate) fn resolved_port(&self, draft: &SshEnvironmentDraft) -> Result<u16, CoreError> {
        self.resolved_port_with_deadline(draft, Instant::now() + self.timeout)
    }
    fn resolved_port_with_deadline(
        &self,
        draft: &SshEnvironmentDraft,
        deadline: Instant,
    ) -> Result<u16, CoreError> {
        let resolved = self.run_with_destination(draft, true, None, deadline)?;
        if let Some(kind) = proxy_kind(&resolved) {
            // Actionable, visible in the Environments UI (test/inspect errors
            // are shown there verbatim): the destination only works via a
            // proxy, which direct-connection features refuse.
            return Err(error(
                SshErrorKind::Protocol,
                &format!(
                    "This destination resolves via {kind} in your OpenSSH configuration, \
                     which this app does not use. Remove the proxy for this host in your \
                     ssh config, or connect with OpenSSH outside the app."
                ),
            ));
        }
        resolved
            .lines()
            .find_map(|line| line.strip_prefix("port "))
            .and_then(|port| port.parse::<u16>().ok())
            .filter(|port| *port > 0)
            .ok_or_else(|| error(SshErrorKind::Protocol, "Could not resolve the SSH port."))
    }
    /// Returns OpenSSH's resolved direct route for this saved environment.
    pub fn conversation_route(
        &self,
        draft: &SshEnvironmentDraft,
    ) -> Result<(String, String, u16), CoreError> {
        self.parse_conversation_route(&self.run(draft, true)?)
    }
    /// Resolves a host reference from a Claude session without overriding OpenSSH's configured port.
    pub fn conversation_reference_route(
        &self,
        ssh_host: &str,
        user: Option<&str>,
    ) -> Result<(String, String, u16), CoreError> {
        let (host, embedded_user) = match ssh_host.split_once('@') {
            Some((embedded, host)) if !host.contains('@') => (host, Some(embedded)),
            Some(_) => {
                return Err(error(
                    SshErrorKind::InvalidInput,
                    "Invalid SSH session host.",
                ));
            }
            None => (ssh_host, None),
        };
        let resolved_user = match (embedded_user, user) {
            (Some(embedded), Some(user)) if embedded != user => {
                return Err(error(
                    SshErrorKind::InvalidInput,
                    "Conflicting SSH session users.",
                ));
            }
            (Some(embedded), _) => Some(embedded),
            (None, user) => user,
        };
        if !valid(host, true) || resolved_user.is_some_and(|value| !valid(value, false)) {
            return Err(error(
                SshErrorKind::InvalidInput,
                "Invalid SSH session route.",
            ));
        }
        let draft = SshEnvironmentDraft {
            name: "session reference".into(),
            connection: SshConnection::Alias { alias: host.into() },
        };
        let output = self.run_with_destination(
            &draft,
            true,
            Some((host, resolved_user)),
            Instant::now() + self.timeout,
        )?;
        self.parse_conversation_route(&output)
    }
    fn parse_conversation_route(&self, resolved: &str) -> Result<(String, String, u16), CoreError> {
        if resolved.lines().any(|line| {
            line.strip_prefix("proxycommand ")
                .or_else(|| line.strip_prefix("proxyjump "))
                .is_some_and(|value| !value.eq_ignore_ascii_case("none"))
        }) {
            return Err(error(
                SshErrorKind::Protocol,
                "Session discovery requires a directly authenticated SSH connection.",
            ));
        }
        let field = |name: &str| {
            resolved
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .filter(|value| !value.is_empty())
        };
        let host = field("hostname ")
            .ok_or_else(|| error(SshErrorKind::Protocol, "Could not resolve the SSH host."))?;
        let user = field("user ")
            .ok_or_else(|| error(SshErrorKind::Protocol, "Could not resolve the SSH user."))?;
        let port = field("port ")
            .and_then(|value| value.parse::<u16>().ok())
            .filter(|port| *port > 0)
            .ok_or_else(|| error(SshErrorKind::Protocol, "Could not resolve the SSH port."))?;
        Ok((host.into(), user.into(), port))
    }
    pub(crate) fn remote_command(
        &self,
        draft: &SshEnvironmentDraft,
        remote: &str,
    ) -> Result<Command, CoreError> {
        validate(draft)?;
        let mut command = Command::new(ssh_program(&self.program));
        configure_child_env(&mut command);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        if let Some(config) = &self.config {
            command.arg("-F").arg(config);
        }
        command
            .arg("-v")
            .arg("-T")
            .args(hardened_args(false, self.timeout));
        match &draft.connection {
            SshConnection::Alias { alias } => {
                command.arg(alias);
            }
            SshConnection::Manual { host, user, port } => {
                command
                    .arg("-l")
                    .arg(user)
                    .arg("-p")
                    .arg(port.to_string())
                    .arg(host);
            }
        }
        command
            .arg(remote)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Ok(command)
    }
    pub(crate) fn operation_timeout(&self) -> Duration {
        self.timeout
    }
    pub fn inventory(&self, draft: &SshEnvironmentDraft) -> Result<SshInventory, CoreError> {
        // One deadline for the whole operation (not one per ssh invocation):
        // both `-G` resolutions and the real connection share it.
        let deadline = Instant::now() + self.timeout;
        // Reuse resolved_port() so inventory rejects proxy-routed destinations
        // exactly like remote editing does, instead of re-parsing `ssh -G` here.
        let port = self.resolved_port_with_deadline(draft, deadline)?;
        let output = self.run_with_destination(draft, false, None, deadline)?;
        // TOCTOU guard: the config may have changed between the first `-G`
        // and the real connection. Re-resolve and discard the inventory if
        // the port no longer matches the one reported to the user.
        let confirmed = self.resolved_port_with_deadline(draft, deadline)?;
        if confirmed != port {
            return Err(error(
                SshErrorKind::Protocol,
                "The SSH configuration changed while connecting; try again.",
            ));
        }
        let mut lines = output.lines();
        if lines.next() != Some("AM_SSH_INVENTORY_V1") {
            return Err(error(
                SshErrorKind::Protocol,
                "Unexpected SSH inventory output.",
            ));
        }
        let host = lines
            .next()
            .and_then(|s| s.strip_prefix("host="))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| error(SshErrorKind::Protocol, "Remote host identity unavailable."))?;
        let user = lines
            .next()
            .and_then(|s| s.strip_prefix("user="))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                error(
                    SshErrorKind::Protocol,
                    "Remote account identity unavailable.",
                )
            })?;
        let claude = match lines.next() {
            Some("claude=1") => true,
            Some("claude=0") => false,
            _ => return Err(error(SshErrorKind::Protocol, "Invalid SSH inventory.")),
        };
        let codex = match lines.next() {
            Some("codex=1") => true,
            Some("codex=0") => false,
            _ => return Err(error(SshErrorKind::Protocol, "Invalid SSH inventory.")),
        };
        if lines.next() != Some("AM_SSH_END_V1") || lines.next().is_some() {
            return Err(error(SshErrorKind::Protocol, "Invalid SSH inventory."));
        }
        Ok(SshInventory {
            host: host.into(),
            user: user.into(),
            port,
            claude,
            codex,
        })
    }
}
pub fn inventory(draft: &SshEnvironmentDraft) -> Result<SshInventory, CoreError> {
    SshTransport::default().inventory(draft)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn joined(args: &[String]) -> String {
        args.join(" ")
    }

    #[test]
    fn hardened_args_are_shared_and_proxy_overrides_skip_config_mode() {
        let run_args = joined(&hardened_args(false, Duration::from_secs(15)));
        assert!(
            run_args.contains("ConnectTimeout=15"),
            "run args: {run_args}"
        );
        for expected in PROXY_HARDENED_ARGS {
            assert!(run_args.contains(expected), "run args missing {expected}");
        }
        let config_args = joined(&hardened_args(true, Duration::from_secs(7)));
        assert!(
            config_args.contains("ConnectTimeout=7"),
            "ConnectTimeout must derive from the transport timeout: {config_args}"
        );
        assert_eq!(
            connect_timeout_arg(Duration::from_millis(200)),
            "ConnectTimeout=1"
        );
        for expected in BASE_HARDENED_ARGS {
            assert!(config_args.contains(expected), "-G args missing {expected}");
        }
        assert!(
            !config_args.contains("ProxyJump") && !config_args.contains("ProxyCommand"),
            "-G mode must not hide a configured proxy: {config_args}"
        );
        // remote_command uses the same helper, so its argv carries the full set.
        let draft = SshEnvironmentDraft {
            name: "x".into(),
            connection: SshConnection::Alias {
                alias: "lab".into(),
            },
        };
        let command = SshTransport::default()
            .remote_command(&draft, "true")
            .unwrap();
        let argv = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        for expected in PROXY_HARDENED_ARGS.iter().chain(BASE_HARDENED_ARGS.iter()) {
            assert!(
                argv.contains(expected),
                "remote argv missing {expected}: {argv}"
            );
        }
        assert!(
            argv.starts_with("-v -T"),
            "remote argv keeps -v -T prefix: {argv}"
        );
    }

    #[test]
    fn child_env_is_an_allowlist_with_c_locale() {
        let mut command = Command::new("ssh");
        configure_child_env(&mut command);
        let envs: Vec<(String, String)> = command
            .get_envs()
            .filter_map(|(key, value)| {
                value.map(|v| {
                    (
                        key.to_string_lossy().into_owned(),
                        v.to_string_lossy().into_owned(),
                    )
                })
            })
            .collect();
        assert!(
            envs.iter()
                .any(|(k, _)| CHILD_ENV_ALLOWLIST.contains(&k.as_str()))
        );
        assert!(
            envs.iter()
                .all(|(k, _)| CHILD_ENV_ALLOWLIST.contains(&k.as_str()) || k == "LC_MESSAGES"),
            "non-allowlisted variables leaked: {envs:?}"
        );
        assert!(envs.iter().any(|(k, v)| k == "LC_MESSAGES" && v == "C"));
        assert!(!envs.iter().any(|(k, _)| k == "LD_PRELOAD"));
    }

    #[test]
    fn bare_ssh_resolves_to_absolute_system_path() {
        let resolved = ssh_program(Path::new("ssh"));
        if Path::new("/usr/bin/ssh").exists() {
            assert_eq!(resolved, PathBuf::from("/usr/bin/ssh"));
        }
        assert_eq!(
            ssh_program(Path::new("/custom/ssh")),
            PathBuf::from("/custom/ssh")
        );
        assert_eq!(ssh_program(Path::new("./ssh")), PathBuf::from("./ssh"));
    }

    #[test]
    fn stderr_classification_covers_host_key_auth_and_timeout() {
        let kind = |msg: &str| match classify_stderr(msg) {
            CoreError::SshError { kind, .. } => kind,
            other => panic!("expected SshError, got {other:?}"),
        };
        assert_eq!(kind("host key verification failed"), SshErrorKind::HostKey);
        assert_eq!(
            kind("warning: remote host identification has changed"),
            SshErrorKind::HostKey
        );
        assert_eq!(kind("no matching host key type"), SshErrorKind::HostKey);
        assert_eq!(
            kind("permission denied (publickey,password)"),
            SshErrorKind::Authentication
        );
        assert_eq!(
            kind("keyboard-interactive/pam: authentication failed"),
            SshErrorKind::Authentication
        );
        assert_eq!(kind("connection timed out"), SshErrorKind::Timeout);
        assert_eq!(kind("connect timeout"), SshErrorKind::Timeout);
        assert_eq!(
            kind("could not resolve hostname x"),
            SshErrorKind::Connection
        );
    }

    #[test]
    fn drain_capped_keeps_cap_plus_one_and_reports_overflow() {
        let (kept, overflow) = drain_capped(std::io::Cursor::new(vec![b'a'; 70_000]), 65536);
        assert_eq!(kept.len(), 65537);
        assert!(overflow);
        let (kept, overflow) = drain_capped(std::io::Cursor::new(vec![b'a'; 65536]), 65536);
        assert_eq!(kept.len(), 65536);
        assert!(!overflow);
        let (kept, overflow) = drain_capped(std::io::Cursor::new(vec![b'a'; 10]), 65536);
        assert_eq!(kept.len(), 10);
        assert!(!overflow);
    }

    #[test]
    fn remove_environment_tolerates_corrupt_sibling_entries() {
        let temp = tempfile::tempdir().unwrap();
        let registry = temp.path().join("ssh-environments.json");
        fs::write(
            &registry,
            r#"[
              {"id":"good","name":"Good","connection":{"mode":"alias","alias":"work"}},
              {"id":"bad-alias","name":"Bad","connection":{"mode":"alias","alias":"-bad"}},
              {"id":"shapeless"}
            ]"#,
        )
        .unwrap();
        // Listing skips the invalid siblings and keeps the valid entry...
        let ids: Vec<String> = list_environments(&registry)
            .unwrap()
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(ids, vec!["good".to_owned()]);
        // ...removing the valid entry works without a manual edit, and the
        // invalid siblings stay on disk verbatim for repair.
        remove_environment(&registry, "good").unwrap();
        assert_eq!(list_environments(&registry).unwrap(), vec![]);
        let remaining: Vec<serde_json::Value> =
            serde_json::from_slice(&fs::read(&registry).unwrap()).unwrap();
        assert_eq!(remaining.len(), 2);
        // An invalid entry itself can also be removed by its raw id.
        fs::write(
            &registry,
            r#"[
              {"id":"broken","name":"","connection":{"mode":"alias","alias":"x"}},
              {"id":"kept","name":"Kept","connection":{"mode":"alias","alias":"y"}}
            ]"#,
        )
        .unwrap();
        remove_environment(&registry, "broken").unwrap();
        let items = list_environments(&registry).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "kept");
    }
}
