use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use agents_manager_adapters::manifest::global_manifest_json;
use agents_manager_core::{
    domain::{SshEnvironmentDraft, SshErrorKind},
    error::CoreError,
};
use serde::Deserialize;

use super::{INCOMPLETE_SKILL, MAX_OUTPUT, SCRIPT, encode_base64, err};
use crate::ssh::{self, SshTransport};

/// The script with the path table it works from bound ahead of it. A JSON string literal is
/// also a Python string literal.
fn script() -> String {
    let manifest = serde_json::Value::String(global_manifest_json());
    format!("MANIFEST_JSON = {manifest}\n{SCRIPT}")
}

#[derive(Deserialize)]
pub(super) struct Hello {
    pub(super) host: String,
    pub(super) user: String,
    pub(super) home: String,
}

pub(super) struct Session {
    pub(super) child: Child,
    /// Lent to a writer thread while a request is uploaded.
    pub(super) input: Option<ChildStdin>,
    pub(super) output: Receiver<Vec<u8>>,
    pub(super) deadline: Instant,
    pub(super) timeout: std::time::Duration,
    pub(super) hello: Hello,
}

impl Drop for Session {
    fn drop(&mut self) {
        ssh::terminate(&mut self.child);
    }
}

/// How long a failed start waits for the captured stderr before giving up on it.
/// A descendant that inherited the pipe can keep it open after the kill.
const STDERR_GRACE: Duration = Duration::from_millis(500);

/// Stops a session that never came up and explains why: the captured stderr
/// (auth failure, unknown host key, missing python3) wins over `fallback`.
pub(super) fn fail_session_start(
    child: &mut std::process::Child,
    stderr_reader: thread::JoinHandle<String>,
    fallback: &str,
) -> CoreError {
    ssh::terminate(child);
    let deadline = Instant::now() + STDERR_GRACE;
    while !stderr_reader.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let captured = if stderr_reader.is_finished() {
        stderr_reader.join().unwrap_or_default()
    } else {
        String::new()
    }
    .to_ascii_lowercase();
    ssh::classify_session_failure(&captured).unwrap_or_else(|| err(fallback))
}

impl Session {
    pub(super) fn start(
        transport: &SshTransport,
        draft: &SshEnvironmentDraft,
    ) -> Result<Self, CoreError> {
        let port = transport.resolved_port(draft)?;
        // The script travels base64-encoded and is decoded by the remote
        // `/bin/sh`, so the login shell (fish, csh, ...) never parses its
        // quoting. Tools are absolute: the session PATH may be minimal.
        let remote = format!(
            "/bin/sh -c '/usr/bin/python3 -u -c \"$(printf %s {} | /usr/bin/base64 -d)\"'",
            encode_base64(script().as_bytes())
        );
        let mut command = transport.remote_command(draft, &remote)?;
        let mut child = ssh::spawn_retrying_txtbusy(&mut command).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                CoreError::SshError {
                    kind: SshErrorKind::ClientUnavailable,
                    message: "OpenSSH client is unavailable.".into(),
                }
            } else {
                err("Could not start SSH.")
            }
        })?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| err("SSH input unavailable."))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| err("SSH output unavailable."))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| err("SSH identity output unavailable."))?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(std::io::Read::take(stdout, MAX_OUTPUT));
            loop {
                let mut line = Vec::new();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let (key_tx, key_rx) = mpsc::channel();
        let stderr_reader = thread::spawn(move || {
            let mut reader = BufReader::new(std::io::Read::take(stderr, MAX_OUTPUT));
            let mut connected_port = None;
            let mut captured = String::new();
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        captured.push_str(&line);
                        if line.contains("Connecting to ")
                            && let Some((_, suffix)) = line.rsplit_once(" port ")
                        {
                            connected_port =
                                suffix.trim().trim_end_matches('.').parse::<u16>().ok();
                        }
                        if line.contains("Server host key:")
                            && line.split_whitespace().any(|s| s.starts_with("SHA256:"))
                        {
                            let _ = key_tx.send(connected_port);
                        }
                    }
                }
            }
            captured
        });
        let deadline = Instant::now() + transport.operation_timeout();
        let connected_port =
            match key_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(connected_port) => connected_port,
                Err(_) => {
                    return Err(fail_session_start(
                        &mut child,
                        stderr_reader,
                        "Unable to verify authenticated SSH host identity.",
                    ));
                }
            };
        if connected_port != Some(port) {
            ssh::terminate(&mut child);
            return Err(CoreError::RemoteDestinationChanged);
        }
        let line = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => line,
            Err(_) => {
                return Err(fail_session_start(
                    &mut child,
                    stderr_reader,
                    "Remote SSH session did not start.",
                ));
            }
        };
        let hello: Hello = match serde_json::from_slice(&line) {
            Ok(hello) => hello,
            Err(_) => {
                ssh::terminate(&mut child);
                return Err(err("Invalid remote identity response."));
            }
        };
        if hello.user.is_empty() || hello.host.is_empty() || !Path::new(&hello.home).is_absolute() {
            ssh::terminate(&mut child);
            return Err(err("Invalid authenticated remote identity."));
        }
        Ok(Self {
            child,
            input: Some(input),
            output: rx,
            deadline,
            timeout: transport.operation_timeout(),
            hello,
        })
    }
    pub(super) fn request(
        &mut self,
        request: &serde_json::Value,
        write: bool,
    ) -> Result<serde_json::Value, CoreError> {
        if write {
            // The write path gets its own full deadline from the moment the
            // request is sent (after the caller's snapshot/revalidation), so
            // a slow session start + snapshot cannot make the SSH client be
            // killed mid-rename and report a spurious RemoteUnconfirmed.
            self.deadline = Instant::now() + self.timeout;
        }
        let mut bytes = serde_json::to_vec(request)?;
        bytes.push(b'\n');
        if !self.upload(bytes) {
            return Err(if write {
                CoreError::RemoteUnconfirmed
            } else {
                err("Remote SSH request failed.")
            });
        }
        let line = self
            .output
            .recv_timeout(self.deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| {
                if write {
                    CoreError::RemoteUnconfirmed
                } else {
                    err("Remote SSH response unavailable.")
                }
            })?;
        let value: serde_json::Value = serde_json::from_slice(&line).map_err(|_| {
            if write {
                CoreError::RemoteUnconfirmed
            } else {
                err("Invalid remote SSH response.")
            }
        })?;
        if let Some(code) = value.get("error").and_then(serde_json::Value::as_str) {
            return Err(match code {
                "missing" if write => CoreError::ExternalConflict,
                "missing" => CoreError::NotFound {
                    target: "Remote configuration".into(),
                },
                "permission" => CoreError::PermissionDenied {
                    message: "Remote configuration is not accessible.".into(),
                },
                "disallowed" => CoreError::PathNotAllowed {
                    path: "Remote configuration".into(),
                },
                "conflict" => CoreError::ExternalConflict,
                "unconfirmed" => CoreError::RemoteUnconfirmed,
                "incomplete" => CoreError::IoError {
                    message: INCOMPLETE_SKILL.into(),
                },
                "encoding" => CoreError::IoError {
                    message: "Remote configuration is not UTF-8.".into(),
                },
                _ => CoreError::IoError {
                    message: "Remote operation failed safely.".into(),
                },
            });
        }
        Ok(value)
    }
    /// A pipe write has no timeout of its own, so it runs on a thread; on
    /// expiry the client is killed, which also releases that thread.
    fn upload(&mut self, bytes: Vec<u8>) -> bool {
        let Some(mut input) = self.input.take() else {
            return false;
        };
        let (done, finished) = mpsc::channel();
        thread::spawn(move || {
            let written = input.write_all(&bytes).and_then(|()| input.flush());
            let _ = done.send((input, written));
        });
        match finished.recv_timeout(self.deadline.saturating_duration_since(Instant::now())) {
            Ok((input, Ok(()))) => {
                self.input = Some(input);
                true
            }
            _ => {
                ssh::terminate(&mut self.child);
                false
            }
        }
    }
}
