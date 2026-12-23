//! JSON-RPC client over the Codex app-server stdio.

use super::*;

const STOP_GRACE: Duration = Duration::from_secs(2);

pub(super) struct RpcClient {
    child: Child,
    stdin: Option<ChildStdin>,
    receiver: mpsc::Receiver<Option<Value>>,
    next_id: u64,
}

impl RpcClient {
    pub(super) fn spawn_with(profile: &Path, executable: &OsStr) -> Result<Self, String> {
        create_private_dir(profile)
            .map_err(|_| "Could not prepare a private Codex profile.".to_owned())?;
        let resolved = crate::shell_env::resolve_executable(executable);
        let mut command = Command::new(&resolved);
        command
            .host_env()
            .arg("app-server")
            .arg("--stdio")
            .current_dir(profile)
            .env("CODEX_HOME", profile)
            .env_remove("OPENAI_API_KEY")
            .env_remove("CODEX_API_KEY")
            .env_remove("CODEX_AUTH_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if !crate::shell_env::has_path_separator(executable)
            && let Some(path) = crate::shell_env::merged_path()
        {
            command.env("PATH", path);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|_| "Codex is unavailable. Install or update the Codex CLI.".to_owned())?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Could not start the Codex account service.".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Could not start the Codex account service.".to_owned())?;
        let (sender, receiver) = mpsc::sync_channel(stdout::QUEUE_CAPACITY);
        thread::spawn(move || forward_json_lines(BufReader::new(stdout), &sender));
        Ok(Self {
            child,
            stdin: Some(stdin),
            receiver,
            next_id: 1,
        })
    }

    pub(super) fn request(
        &mut self,
        method: &str,
        params: Value,
    ) -> Result<Value, ProviderFailure> {
        self.request_with_timeout(method, params, Duration::from_secs(30))
    }

    pub(super) fn request_with_timeout(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, ProviderFailure> {
        // One total deadline for the whole response: interleaved
        // notifications are discarded, never extend the budget.
        let deadline = Instant::now() + timeout;
        let id = self.next_id;
        self.next_id += 1;
        let request = json!({"id": id, "method": method, "params": params});
        self.write_message(&request)?;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|remaining| !remaining.is_zero())
                .ok_or_else(|| "The Codex account service did not respond.".to_owned())?;
            let message = self
                .receiver
                .recv_timeout(remaining)
                .map_err(|_| "The Codex account service did not respond.".to_owned())?
                .ok_or_else(|| "The Codex account service stopped unexpectedly.".to_owned())?;
            if message.get("id") == Some(&json!(id)) {
                if message.get("error").is_some() {
                    let detail = message
                        .pointer("/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let code = message.pointer("/error/code").and_then(Value::as_i64);
                    // Authentication errors can mention "rateLimits" (the
                    // method name), so classify them before rate limiting.
                    if is_auth_required_error(&detail, code) {
                        return Err(needs_new_login());
                    }
                    if code == Some(429)
                        || detail.contains("rate limit")
                        || detail.contains("too many requests")
                    {
                        return Err(ProviderFailure::rate_limited(
                            "The Codex service is rate limiting this account.",
                        ));
                    }
                    return Err("The Codex account service rejected the request.".into());
                }
                return message.get("result").cloned().ok_or_else(|| {
                    "The Codex account service returned an invalid response.".into()
                });
            }
        }
    }

    pub(super) fn initialize(&mut self) -> Result<(), ProviderFailure> {
        self.request(
            "initialize",
            json!({"clientInfo":{"name":"agents-manager","version":env!("CARGO_PKG_VERSION")}}),
        )?;
        Ok(self.notification("initialized", json!({}))?)
    }

    pub(super) fn notification(&mut self, method: &str, params: Value) -> Result<(), String> {
        let message = json!({"method":method,"params":params});
        self.write_message(&message)
    }

    fn write_message(&mut self, message: &Value) -> Result<(), String> {
        const UNAVAILABLE: &str = "Could not communicate with the Codex account service.";
        let stdin = self.stdin.as_mut().ok_or_else(|| UNAVAILABLE.to_owned())?;
        serde_json::to_writer(&mut *stdin, message).map_err(|_| UNAVAILABLE.to_owned())?;
        stdin
            .write_all(b"\n")
            .and_then(|()| stdin.flush())
            .map_err(|_| UNAVAILABLE.to_owned())
    }

    pub(super) fn wait_notification(
        &mut self,
        method: &str,
        login_id: &str,
    ) -> Result<bool, String> {
        // Drain until the poll budget expires: non-matching notifications
        // are discarded, but one queued ahead of the expected notification
        // must not make us report "not yet" and lose the match behind it.
        let deadline = Instant::now() + Duration::from_millis(250);
        loop {
            let remaining = match deadline.checked_duration_since(Instant::now()) {
                Some(remaining) if !remaining.is_zero() => remaining,
                _ => return Ok(false),
            };
            match self.receiver.recv_timeout(remaining) {
                Ok(Some(value)) => {
                    let matches = value.get("method").and_then(Value::as_str) == Some(method)
                        && value.pointer("/params/loginId").and_then(Value::as_str)
                            == Some(login_id);
                    if !matches {
                        continue;
                    }
                    if value.pointer("/params/success").and_then(Value::as_bool) == Some(false) {
                        return Err(
                            "Sign-in was canceled or could not be completed. Start again to retry."
                                .to_owned(),
                        );
                    }
                    return Ok(true);
                }
                Ok(None) => {
                    return Err("The Codex login process stopped. Start again to retry.".to_owned());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => return Ok(false),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("The Codex login process stopped. Start again to retry.".to_owned());
                }
            }
        }
    }
}

impl RpcClient {
    pub(super) fn stop(&mut self) {
        if self.child.try_wait().is_ok_and(|status| status.is_some()) {
            return;
        }
        // Closing stdin lets the service exit by itself. Killing it at once can
        // interrupt a write of the stored token, so wait briefly first.
        self.stdin = None;
        let deadline = Instant::now() + STOP_GRACE;
        while Instant::now() < deadline {
            // A full queue would leave the service blocked writing to stdout.
            while self.receiver.try_recv().is_ok() {}
            if self.child.try_wait().is_ok_and(|status| status.is_some()) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        #[cfg(unix)]
        if let Ok(pid) = i32::try_from(self.child.id()) {
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(pid),
                nix::sys::signal::Signal::SIGKILL,
            );
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for RpcClient {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(super) fn needs_new_login() -> ProviderFailure {
    ProviderFailure::auth_rejected("This account needs a new login. Reconnect to continue.")
}
