//! The OAuth PKCE sign-in: browser URL, loopback callback and cancellation.

use super::*;

pub(super) fn pkce_code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

pub(super) fn new_code_verifier() -> String {
    // Two random UUIDv4 values provide 244 random bits and 64 URL-safe chars.
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub(super) fn new_state_value() -> String {
    Uuid::new_v4().simple().to_string()
}

pub(super) fn build_auth_url(
    callback_url: &str,
    code_challenge: &str,
    state: &str,
    key_label: Option<&str>,
) -> Result<String, String> {
    let mut url = url::Url::parse("https://openrouter.ai/auth")
        .map_err(|_| "Could not prepare the OpenRouter sign-in.".to_owned())?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("callback_url", callback_url);
        pairs.append_pair("code_challenge", code_challenge);
        pairs.append_pair("code_challenge_method", "S256");
        pairs.append_pair("state", state);
        if let Some(label) = key_label {
            pairs.append_pair("key_label", label);
        }
    }
    Ok(url.into())
}

pub(super) fn validate_verification_url(url: &str) -> Result<(), String> {
    let parsed =
        url::Url::parse(url).map_err(|_| "Could not prepare the OpenRouter sign-in.".to_owned())?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("openrouter.ai")
        || parsed.port_or_known_default() != Some(443)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Could not prepare the OpenRouter sign-in.".into());
    }
    Ok(())
}

pub(super) fn open_browser(url: &str) -> Result<(), String> {
    validate_verification_url(url)?;
    crate::open_url::open_external_url(url)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CallbackOutcome {
    Code(String),
    Denied,
    /// No valid state: answer 400 and keep listening until the deadline.
    Ignored,
}

pub(super) fn classify_callback(request_target: &str, expected_state: &str) -> CallbackOutcome {
    let Ok(parsed) = url::Url::parse(&format!("http://localhost{request_target}")) else {
        return CallbackOutcome::Ignored;
    };
    if parsed.path() != CALLBACK_PATH {
        return CallbackOutcome::Ignored;
    }
    let mut code = None;
    let mut state = None;
    let mut denied = false;
    for (key, value) in parsed.query_pairs() {
        match key.as_ref() {
            "code" => {
                if code.is_none() && !value.is_empty() {
                    code = Some(value.into_owned());
                }
            }
            "state" => {
                if state.is_none() {
                    state = Some(value.into_owned());
                }
            }
            "error" => denied = true,
            _ => {}
        }
    }
    // Only a response carrying our state may end the flow — success or
    // denial alike. Anything else (port scans, stray tabs, forged
    // callbacks) is ignored so the real redirect can still arrive.
    if state.as_deref() != Some(expected_state) {
        return CallbackOutcome::Ignored;
    }
    if denied {
        return CallbackOutcome::Denied;
    }
    code.map_or(CallbackOutcome::Ignored, CallbackOutcome::Code)
}

pub(super) fn respond_page(mut stream: TcpStream, status_line: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
    // Half-close and briefly drain: dropping the socket with unread
    // client bytes (or unacknowledged response data) makes macOS send
    // RST, which can discard the response before the browser reads it.
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let mut drain = [0u8; 1024];
    loop {
        match stream.read(&mut drain) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

pub(super) fn read_request_target(stream: &mut TcpStream) -> Option<String> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut request = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                request.extend_from_slice(&buffer[..read]);
                if request.len() > MAX_CALLBACK_BYTES
                    || request.windows(4).any(|window| window == b"\r\n\r\n")
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let head = String::from_utf8_lossy(&request);
    let request_line = head.lines().next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    (method == "GET").then(|| target.to_owned())
}

pub(super) fn handle_callback_connection(
    mut stream: TcpStream,
    expected_state: &str,
) -> CallbackOutcome {
    let outcome = read_request_target(&mut stream).map_or(CallbackOutcome::Ignored, |target| {
        classify_callback(&target, expected_state)
    });
    match &outcome {
        CallbackOutcome::Code(_) => respond_page(
            stream,
            "200 OK",
            "<html><body><h3>OpenRouter authorization received.</h3><p>You can close this tab and return to agents-manager.</p></body></html>",
        ),
        CallbackOutcome::Denied | CallbackOutcome::Ignored => respond_page(
            stream,
            "400 Bad Request",
            "<html><body><h3>OpenRouter sign-in failed.</h3><p>Return to agents-manager and start again.</p></body></html>",
        ),
    }
    outcome
}

#[derive(Default)]
pub(super) struct ConnectInner {
    pub(super) generation: u64,
    pub(super) active: bool,
    pub(super) cancel_requested: bool,
}

pub struct OpenRouterConnectState {
    pub(super) inner: Mutex<ConnectInner>,
}

impl Default for OpenRouterConnectState {
    fn default() -> Self {
        Self {
            inner: Mutex::new(ConnectInner::default()),
        }
    }
}

impl OpenRouterConnectState {
    pub(super) fn begin(&self) -> Result<u64, String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| "OpenRouter sign-in state is unavailable.".to_owned())?;
        if inner.active {
            return Err(
                "An OpenRouter sign-in is already in progress. Cancel it or wait for it to finish."
                    .into(),
            );
        }
        inner.generation += 1;
        inner.active = true;
        inner.cancel_requested = false;
        Ok(inner.generation)
    }

    pub(super) fn cancel(&self) {
        if let Ok(mut inner) = self.inner.lock()
            && inner.active
        {
            inner.cancel_requested = true;
        }
    }

    pub(super) fn check(&self, generation: u64) -> Result<(), String> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| "OpenRouter sign-in state is unavailable.".to_owned())?;
        if !inner.active || inner.generation != generation {
            return Err("The OpenRouter sign-in attempt ended.".into());
        }
        if inner.cancel_requested {
            return Err("Sign-in was cancelled.".into());
        }
        Ok(())
    }

    pub(super) fn finish(&self, generation: u64) {
        if let Ok(mut inner) = self.inner.lock()
            && inner.generation == generation
        {
            inner.active = false;
            inner.cancel_requested = false;
        }
    }
}

pub(super) fn connect_gate() -> &'static OpenRouterConnectState {
    static GATE: OnceLock<OpenRouterConnectState> = OnceLock::new();
    GATE.get_or_init(OpenRouterConnectState::default)
}

pub(crate) fn cancel_connection() {
    connect_gate().cancel();
}

pub(super) fn wait_for_code(
    listener: &TcpListener,
    expected_state: &str,
    deadline: Instant,
    generation: u64,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|_| "Could not prepare the OpenRouter sign-in callback.".to_owned())?;
    loop {
        connect_gate().check(generation)?;
        if Instant::now() >= deadline {
            return Err("Sign-in timed out. Start again to retry.".into());
        }
        match listener.accept() {
            Ok((stream, _)) => match handle_callback_connection(stream, expected_state) {
                CallbackOutcome::Code(code) => return Ok(code),
                CallbackOutcome::Denied => {
                    return Err("Sign-in was denied. Start again to retry.".into());
                }
                // Invalid connection without a valid state: the 400 was
                // already answered; keep listening until the deadline.
                CallbackOutcome::Ignored => {}
            },
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL_INTERVAL);
            }
            Err(_) => {
                return Err("Could not receive the OpenRouter sign-in response.".into());
            }
        }
    }
}
