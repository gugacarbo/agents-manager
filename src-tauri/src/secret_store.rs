//! Cross-platform Unix keyring access for API keys and OAuth tokens.
//!
//! - Linux uses `secret-tool` (libsecret / Secret Service) with [`HostCommandExt::host_env`] so
//!   AppImage library overrides are stripped.
//! - macOS uses `/usr/bin/security` (Keychain) and passes secrets via `security -i` stdin rather
//!   than process arguments so credentials never appear in `ps`.

use std::{
    io::{Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

#[cfg(any(target_os = "linux", target_os = "macos"))]
use agents_manager_core::host_command::HostCommandExt;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const MAX_SECRET_BYTES: usize = 16 * 1024;
const MAX_STDERR_BYTES: u64 = 16 * 1024;
#[cfg_attr(target_os = "linux", allow(dead_code))]
const MACOS_ERR_SEC_ITEM_NOT_FOUND: i32 = 44;

/// Looks up a secret for `(application, account_id)`, returning `Ok(None)` when absent.
pub(crate) fn lookup_optional(
    application: &str,
    account_id: &str,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "linux")]
    {
        lookup_optional_linux(application, account_id)
    }
    #[cfg(target_os = "macos")]
    {
        lookup_optional_macos(application, account_id)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (application, account_id);
        Err("System keyring is unavailable on this operating system.".to_owned())
    }
}

/// Looks up a secret for `(application, account_id)`, failing when it is missing.
pub(crate) fn lookup(application: &str, account_id: &str) -> Result<String, String> {
    lookup_optional(application, account_id)?.ok_or_else(|| {
        "System keyring does not contain this key. Add the account again.".to_owned()
    })
}

/// Stores or replaces a secret for `(application, account_id)` with human-readable `label`.
pub(crate) fn store(
    application: &str,
    account_id: &str,
    label: &str,
    secret: &str,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        store_linux(application, account_id, label, secret)
    }
    #[cfg(target_os = "macos")]
    {
        store_macos(application, account_id, label, secret)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (application, account_id, label, secret);
        Err("System keyring is unavailable on this operating system.".to_owned())
    }
}

/// Removes any secret stored for `(application, account_id)`, succeeding if already absent.
pub(crate) fn remove(application: &str, account_id: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        remove_linux(application, account_id)
    }
    #[cfg(target_os = "macos")]
    {
        remove_macos(application, account_id)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (application, account_id);
        Err("System keyring is unavailable on this operating system.".to_owned())
    }
}

#[derive(Debug)]
struct CommandOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    stderr: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunError {
    Spawn,
    Stdin,
    Wait,
    TimedOut,
}

fn spawn_pipe_reader(pipe: impl Read + Send + 'static, limit: u64) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.take(limit).read_to_end(&mut buf);
        buf
    })
}

fn stop_process_group(child: &mut Child) {
    if let Ok(pid) = i32::try_from(child.id()) {
        let _ = nix::sys::signal::killpg(
            nix::unistd::Pid::from_raw(pid),
            nix::sys::signal::Signal::SIGKILL,
        );
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn wait_with_timeout(child: &mut Child, timeout: Duration) -> Result<ExitStatus, RunError> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    stop_process_group(child);
                    return Err(RunError::TimedOut);
                }
                thread::sleep(POLL_INTERVAL.min(remaining));
            }
            Err(_) => {
                stop_process_group(child);
                return Err(RunError::Wait);
            }
        }
    }
}

fn run_command_with_timeout(
    command: &mut Command,
    stdin_bytes: Option<&[u8]>,
    capture_output: bool,
    timeout: Duration,
) -> Result<CommandOutput, RunError> {
    if stdin_bytes.is_some() {
        command.stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    if capture_output {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
    } else {
        command.stdout(Stdio::null()).stderr(Stdio::null());
    }
    command.process_group(0);

    let mut child = command.spawn().map_err(|_| RunError::Spawn)?;

    let stdout_reader = child
        .stdout
        .take()
        .map(|stdout| spawn_pipe_reader(stdout, (MAX_SECRET_BYTES + 1) as u64));
    let stderr_reader = child
        .stderr
        .take()
        .map(|stderr| spawn_pipe_reader(stderr, MAX_STDERR_BYTES));

    if let Some(bytes) = stdin_bytes {
        let Some(mut stdin) = child.stdin.take() else {
            stop_process_group(&mut child);
            if let Some(handle) = stdout_reader {
                let _ = handle.join();
            }
            if let Some(handle) = stderr_reader {
                let _ = handle.join();
            }
            return Err(RunError::Stdin);
        };
        if stdin.write_all(bytes).is_err() {
            drop(stdin);
            stop_process_group(&mut child);
            if let Some(handle) = stdout_reader {
                let _ = handle.join();
            }
            if let Some(handle) = stderr_reader {
                let _ = handle.join();
            }
            return Err(RunError::Stdin);
        }
        drop(stdin);
    }

    let status = wait_with_timeout(&mut child, timeout)?;
    let stdout = stdout_reader
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    let stderr = stderr_reader
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();

    Ok(CommandOutput {
        status,
        stdout,
        stderr,
    })
}

fn keyring_unavailable_error() -> String {
    "System keyring is unavailable. Unlock the keyring and try again.".to_owned()
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn is_linux_absent_output(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> bool {
    code == Some(1) && stdout.is_empty() && stderr.is_empty()
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn parse_linux_lookup_output(
    code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> Result<Option<String>, String> {
    if is_linux_absent_output(code, stdout, stderr) {
        return Ok(None);
    }
    if code != Some(0) || stdout.len() > MAX_SECRET_BYTES {
        return Err(
            "System keyring could not read this key. Unlock the keyring and try again.".to_owned(),
        );
    }
    let secret = std::str::from_utf8(stdout)
        .map_err(|_| "System keyring returned an invalid key.".to_owned())?;
    let secret = secret.trim_end_matches(['\r', '\n']).to_owned();
    Ok((!secret.is_empty()).then_some(secret))
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxClearOutcome {
    Removed,
    VerifyAbsence,
    Error,
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn classify_linux_clear_output(
    code: Option<i32>,
    stdout: &[u8],
    stderr: &[u8],
) -> LinuxClearOutcome {
    if code == Some(0) {
        LinuxClearOutcome::Removed
    } else if is_linux_absent_output(code, stdout, stderr) {
        LinuxClearOutcome::VerifyAbsence
    } else {
        LinuxClearOutcome::Error
    }
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn parse_macos_lookup_output(code: Option<i32>, stdout: &[u8]) -> Result<Option<String>, String> {
    if code == Some(MACOS_ERR_SEC_ITEM_NOT_FOUND) {
        return Ok(None);
    }
    if code != Some(0) || stdout.len() > MAX_SECRET_BYTES {
        return Err(
            "System keyring could not read this key. Unlock the keyring and try again.".to_owned(),
        );
    }
    let secret = std::str::from_utf8(stdout)
        .map_err(|_| "System keyring returned an invalid key.".to_owned())?;
    let secret = secret.trim_end_matches(['\r', '\n']).to_owned();
    Ok((!secret.is_empty()).then_some(secret))
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn parse_macos_remove_status(code: Option<i32>) -> Result<(), String> {
    if code == Some(0) || code == Some(MACOS_ERR_SEC_ITEM_NOT_FOUND) {
        Ok(())
    } else {
        Err(
            "System keyring could not remove this key. Unlock the keyring and try again."
                .to_owned(),
        )
    }
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn validate_interactive_arg(value: &str) -> Result<(), String> {
    if value.contains(['\r', '\n', '\0']) {
        return Err("System keyring rejected invalid control characters in key data.".to_owned());
    }
    Ok(())
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn quote_security_arg(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn format_macos_security_add_command(
    application: &str,
    account_id: &str,
    label: &str,
    secret: &str,
) -> Result<String, String> {
    validate_interactive_arg(application)?;
    validate_interactive_arg(account_id)?;
    validate_interactive_arg(label)?;
    validate_interactive_arg(secret)?;
    Ok(format!(
        "add-generic-password -U -s {} -a {} -l {} -w {}\n",
        quote_security_arg(application),
        quote_security_arg(account_id),
        quote_security_arg(label),
        quote_security_arg(secret),
    ))
}

#[cfg(target_os = "linux")]
fn run_secret_tool(args: &[&str]) -> Result<CommandOutput, String> {
    let mut command = Command::new("/usr/bin/secret-tool");
    command.host_env().args(args);
    run_command_with_timeout(&mut command, None, true, COMMAND_TIMEOUT)
        .map_err(|_| keyring_unavailable_error())
}

#[cfg(target_os = "linux")]
fn lookup_optional_linux(application: &str, account_id: &str) -> Result<Option<String>, String> {
    let output = run_secret_tool(&[
        "lookup",
        "application",
        application,
        "account-id",
        account_id,
    ])?;
    parse_linux_lookup_output(output.status.code(), &output.stdout, &output.stderr)
}

#[cfg(target_os = "linux")]
fn store_linux(
    application: &str,
    account_id: &str,
    label: &str,
    secret: &str,
) -> Result<(), String> {
    if secret.contains(['\r', '\n', '\0']) {
        return Err("System keyring rejected invalid control characters in key data.".to_owned());
    }
    let label_arg = format!("--label={label}");
    let mut command = Command::new("/usr/bin/secret-tool");
    command.host_env().args([
        "store",
        label_arg.as_str(),
        "application",
        application,
        "account-id",
        account_id,
    ]);
    let mut payload = Vec::with_capacity(secret.len() + 1);
    payload.extend_from_slice(secret.as_bytes());
    payload.push(b'\n');
    let output = run_command_with_timeout(&mut command, Some(&payload), false, COMMAND_TIMEOUT)
        .map_err(|err| match err {
            RunError::Spawn | RunError::TimedOut => keyring_unavailable_error(),
            RunError::Stdin | RunError::Wait => {
                "System keyring could not store this key. Unlock the keyring and try again."
                    .to_owned()
            }
        })?;
    if !output.status.success() {
        return Err(
            "System keyring could not store this key. Unlock the keyring and try again.".to_owned(),
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn remove_linux(application: &str, account_id: &str) -> Result<(), String> {
    let cleared = run_secret_tool(&[
        "clear",
        "application",
        application,
        "account-id",
        account_id,
    ])?;
    match classify_linux_clear_output(cleared.status.code(), &cleared.stdout, &cleared.stderr) {
        LinuxClearOutcome::Removed => Ok(()),
        LinuxClearOutcome::Error => Err(
            "System keyring could not remove this key. Unlock the keyring and try again."
                .to_owned(),
        ),
        LinuxClearOutcome::VerifyAbsence => {
            // secret-tool clear returns exit code 1 for an absent item; verify that the empty
            // result is absence rather than a locked or unavailable Secret Service before
            // dropping metadata.
            let lookup = run_secret_tool(&[
                "lookup",
                "application",
                application,
                "account-id",
                account_id,
            ])?;
            if is_linux_absent_output(lookup.status.code(), &lookup.stdout, &lookup.stderr) {
                Ok(())
            } else {
                Err(
                    "System keyring could not confirm key removal. Unlock the keyring and try again."
                        .to_owned(),
                )
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn lookup_optional_macos(application: &str, account_id: &str) -> Result<Option<String>, String> {
    let mut command = Command::new("/usr/bin/security");
    command.host_env().args([
        "find-generic-password",
        "-s",
        application,
        "-a",
        account_id,
        "-w",
    ]);
    let output = run_command_with_timeout(&mut command, None, true, COMMAND_TIMEOUT)
        .map_err(|_| keyring_unavailable_error())?;
    parse_macos_lookup_output(output.status.code(), &output.stdout)
}

#[cfg(target_os = "macos")]
fn store_macos(
    application: &str,
    account_id: &str,
    label: &str,
    secret: &str,
) -> Result<(), String> {
    let script = format_macos_security_add_command(application, account_id, label, secret)?;
    let mut command = Command::new("/usr/bin/security");
    command.host_env().arg("-i");
    let output = run_command_with_timeout(
        &mut command,
        Some(script.as_bytes()),
        false,
        COMMAND_TIMEOUT,
    )
    .map_err(|err| match err {
        RunError::Spawn | RunError::TimedOut => keyring_unavailable_error(),
        RunError::Stdin | RunError::Wait => {
            "System keyring could not store this key. Unlock the keyring and try again.".to_owned()
        }
    })?;
    if !output.status.success() {
        return Err(
            "System keyring could not store this key. Unlock the keyring and try again.".to_owned(),
        );
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn remove_macos(application: &str, account_id: &str) -> Result<(), String> {
    let mut command = Command::new("/usr/bin/security");
    command.host_env().args([
        "delete-generic-password",
        "-s",
        application,
        "-a",
        account_id,
    ]);
    let output = run_command_with_timeout(&mut command, None, true, COMMAND_TIMEOUT)
        .map_err(|_| keyring_unavailable_error())?;
    parse_macos_remove_status(output.status.code())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn command_runner_captures_output_and_stdin() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "cat"]);
        let output =
            run_command_with_timeout(&mut command, Some(b"hello\n"), true, Duration::from_secs(2))
                .expect("command completes before timeout");
        assert!(output.status.success());
        assert_eq!(output.stdout, b"hello\n");
    }

    #[test]
    fn command_runner_times_out_hanging_process() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 30"]);
        let started = Instant::now();
        let result = run_command_with_timeout(&mut command, None, true, Duration::from_millis(100));
        assert_eq!(result.expect_err("command times out"), RunError::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn linux_lookup_output_handles_absence_trims_newlines_and_rejects_oversized() {
        assert_eq!(parse_linux_lookup_output(Some(1), b"", b"").unwrap(), None);
        assert!(parse_linux_lookup_output(Some(1), b"", b"locked").is_err());
        assert_eq!(
            parse_linux_lookup_output(Some(0), b"secret-key\r\n", b"").unwrap(),
            Some("secret-key".to_owned())
        );
        assert_eq!(
            parse_linux_lookup_output(Some(0), b"\n", b"").unwrap(),
            None
        );
        assert!(parse_linux_lookup_output(Some(0), &[0xff, 0xfe], b"").is_err());
        let oversized = vec![b'a'; MAX_SECRET_BYTES + 1];
        assert!(parse_linux_lookup_output(Some(0), &oversized, b"").is_err());
    }

    #[test]
    fn linux_clear_output_requires_verification_only_on_empty_exit_1() {
        assert_eq!(
            classify_linux_clear_output(Some(0), b"", b""),
            LinuxClearOutcome::Removed
        );
        assert_eq!(
            classify_linux_clear_output(Some(1), b"", b""),
            LinuxClearOutcome::VerifyAbsence
        );
        assert_eq!(
            classify_linux_clear_output(Some(1), b"", b"dbus error"),
            LinuxClearOutcome::Error
        );
        assert_eq!(
            classify_linux_clear_output(Some(2), b"", b""),
            LinuxClearOutcome::Error
        );
        assert_eq!(
            classify_linux_clear_output(None, b"", b""),
            LinuxClearOutcome::Error
        );
    }

    #[test]
    fn macos_lookup_and_remove_handle_item_not_found_44() {
        assert_eq!(parse_macos_lookup_output(Some(44), b"").unwrap(), None);
        assert_eq!(
            parse_macos_lookup_output(Some(0), b"sk-test\n").unwrap(),
            Some("sk-test".to_owned())
        );
        assert_eq!(parse_macos_lookup_output(Some(0), b"\r\n").unwrap(), None);
        assert!(parse_macos_lookup_output(Some(36), b"").is_err());
        let oversized = vec![b'a'; MAX_SECRET_BYTES + 1];
        assert!(parse_macos_lookup_output(Some(0), &oversized).is_err());

        assert!(parse_macos_remove_status(Some(0)).is_ok());
        assert!(parse_macos_remove_status(Some(44)).is_ok());
        assert!(parse_macos_remove_status(Some(1)).is_err());
        assert!(parse_macos_remove_status(None).is_err());
    }

    #[test]
    fn macos_interactive_add_command_quotes_and_escapes_safely() {
        let cmd = format_macos_security_add_command(
            "agents-manager-openrouter",
            "acct-1",
            "OpenRouter API key",
            r#"sk-"quote"\slash $HOME; rm -rf /"#,
        )
        .expect("valid interactive args");
        assert_eq!(
            cmd,
            "add-generic-password -U -s \"agents-manager-openrouter\" -a \"acct-1\" -l \"OpenRouter API key\" -w \"sk-\\\"quote\\\"\\\\slash $HOME; rm -rf /\"\n"
        );
    }

    #[test]
    fn macos_interactive_add_command_rejects_control_characters() {
        assert!(format_macos_security_add_command("app", "acct", "label", "line1\nline2").is_err());
        assert!(format_macos_security_add_command("app", "acct", "label", "line1\rline2").is_err());
        assert!(format_macos_security_add_command("app", "acct", "label", "part1\0part2").is_err());
        assert!(format_macos_security_add_command("app\n", "acct", "label", "secret").is_err());
        assert!(format_macos_security_add_command("app", "acct\0", "label", "secret").is_err());
        assert!(format_macos_security_add_command("app", "acct", "bad\rlabel", "secret").is_err());
    }
}
