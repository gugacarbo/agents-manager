use agents_manager_core::{
    domain::{SshConnection, SshEnvironmentDraft, SshErrorKind, SshInventory},
    error::CoreError,
};
mod command;
mod registry;

#[cfg(test)]
use command::{BASE_HARDENED_ARGS, CHILD_ENV_ALLOWLIST, PROXY_HARDENED_ARGS, connect_timeout_arg};
use command::{configure_child_env, hardened_args, proxy_kind, ssh_program};
pub use registry::{list_environments, remove_environment, save_environment};
use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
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
/// Spawns `command`, retrying only the transient `ETXTBSY` (executable being
/// replaced at the instant of the `execve`) for a few milliseconds.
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
/// Classifies ssh stderr (pinned to `LC_MESSAGES=C`) into typed error kinds.
/// Raw stderr text is never surfaced; only these generic messages are.
/// Maps the captured stderr of a failed remote session start to the error the
/// user can act on. `msg` must be lowercase. Returns `None` when stderr says
/// nothing usable, so the caller keeps its own message.
pub(crate) fn classify_session_failure(msg: &str) -> Option<CoreError> {
    // `ssh -v` debug lines echo the remote command and name harmless missing files.
    let said = msg.lines().filter(|line| !line.starts_with("debug"));
    let msg = said.collect::<Vec<_>>().join("\n");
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
mod tests;
