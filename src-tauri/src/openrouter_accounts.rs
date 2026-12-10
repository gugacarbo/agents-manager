//! Local OpenRouter account credentials and normalized usage snapshots.
//!
//! Both supported flows end in the same single API key: a pasted key or the
//! official OAuth PKCE flow that mints a key on the user's own account.
//! Secrets are resolved only for the fixed HTTPS OpenRouter hosts and never
//! cross IPC or disk in plaintext outside the Secret Service. Disconnecting is
//! local-only and never revokes the key remotely.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use agents_manager_core::host_command::HostCommandExt;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use specta::Type;
use uuid::Uuid;

const API_ORIGIN: &str = "https://openrouter.ai";
const KEY_PATH: &str = "/api/v1/key";
const EXCHANGE_PATH: &str = "/api/v1/auth/keys";
const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;
const MAX_CALLBACK_BYTES: usize = 16 * 1024;
const CALLBACK_PATH: &str = "/callback";
const CONNECT_DEADLINE: Duration = Duration::from_secs(600);
const ACCEPT_POLL_INTERVAL: Duration = Duration::from_millis(150);
const SECRET_APPLICATION: &str = "agents-manager-openrouter";
const REGISTRY_FILE: &str = "accounts.json";
static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OpenRouterCredentialSource {
    ApiKey,
    #[serde(rename = "oauth")]
    OAuth,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterUsage {
    pub daily_usd: f64,
    pub weekly_usd: f64,
    pub monthly_usd: f64,
    pub limit_usd: Option<f64>,
    pub remaining_usd: Option<f64>,
    pub limit_reset: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterAccount {
    pub id: String,
    pub name: String,
    pub source: OpenRouterCredentialSource,
    pub usage: Option<OpenRouterUsage>,
    pub last_checked_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAccount {
    id: String,
    name: String,
    source: OpenRouterCredentialSource,
    #[serde(default)]
    usage: Option<OpenRouterUsage>,
    #[serde(default)]
    last_checked_at: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    accounts: Vec<StoredAccount>,
}

#[derive(Debug, Clone, Default)]
struct SessionAccount {
    usage: Option<OpenRouterUsage>,
    last_checked_at: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct KeySnapshot {
    label: Option<String>,
    usage: OpenRouterUsage,
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn parse_number(value: Option<&Value>) -> Option<f64> {
    value.and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|string| string.parse().ok()))
            .filter(|number: &f64| number.is_finite())
    })
}

fn parse_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn sanitize_label(label: Option<String>, credential: &str) -> Option<String> {
    label.map(|label| label.trim().to_owned()).filter(|label| {
        !label.is_empty() && !label.contains(credential) && label.chars().count() <= 120
    })
}

fn parse_key_response(status: reqwest::StatusCode, value: &Value) -> Result<KeySnapshot, String> {
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err("OpenRouter rejected this key. Check the key and try again.".into());
    }
    if !status.is_success() {
        return Err("OpenRouter could not verify this key. Try again later.".into());
    }
    let data = value
        .get("data")
        .filter(|data| data.is_object())
        .ok_or_else(|| "OpenRouter returned an incompatible key response.".to_owned())?;
    let _usage_total = parse_number(data.get("usage"))
        .ok_or_else(|| "OpenRouter returned an incompatible key response.".to_owned())?;
    let window = |key| {
        parse_number(data.get(key))
            .ok_or_else(|| "OpenRouter returned an incompatible key response.".to_owned())
    };
    let daily_usd = window("usage_daily")?;
    let weekly_usd = window("usage_weekly")?;
    let monthly_usd = window("usage_monthly")?;
    let usage = OpenRouterUsage {
        daily_usd,
        weekly_usd,
        monthly_usd,
        limit_usd: parse_number(data.get("limit")),
        remaining_usd: parse_number(data.get("limit_remaining")),
        limit_reset: parse_text(data.get("limit_reset")),
        expires_at: parse_text(data.get("expiration")).or(parse_text(data.get("expires_at"))),
    };
    Ok(KeySnapshot {
        label: parse_text(data.get("label")),
        usage,
    })
}

fn parse_exchange_response(status: reqwest::StatusCode, value: &Value) -> Result<String, String> {
    if status == reqwest::StatusCode::BAD_REQUEST {
        return Err("OpenRouter did not accept this sign-in. Start again.".into());
    }
    if !status.is_success() {
        return Err("OpenRouter could not complete sign-in. Try again later.".into());
    }
    parse_text(value.get("key"))
        .ok_or_else(|| "OpenRouter did not return a key for this account.".to_owned())
}

fn pkce_code_challenge(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

fn new_code_verifier() -> String {
    // Two random UUIDv4 values provide 244 random bits and 64 URL-safe chars.
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn new_state_value() -> String {
    Uuid::new_v4().simple().to_string()
}

fn build_auth_url(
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

fn validate_verification_url(url: &str) -> Result<(), String> {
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

fn open_browser(url: &str) -> Result<(), String> {
    validate_verification_url(url)?;
    let mut opener = Command::new("xdg-open")
        .host_env()
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not open the sign-in page in a browser.".to_owned())?;
    thread::sleep(Duration::from_millis(100));
    if opener
        .try_wait()
        .is_ok_and(|status| status.is_some_and(|status| !status.success()))
    {
        return Err("Could not open the sign-in page in a browser.".into());
    }
    Ok(())
}

fn extract_callback_code(request_target: &str, expected_state: &str) -> Result<String, String> {
    let parsed = url::Url::parse(&format!("http://localhost{request_target}"))
        .map_err(|_| "OpenRouter returned an invalid sign-in response.".to_owned())?;
    if parsed.path() != CALLBACK_PATH {
        return Err("OpenRouter returned an invalid sign-in response.".into());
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
    if denied {
        return Err("Sign-in was denied. Start again to retry.".into());
    }
    if state.as_deref() != Some(expected_state) {
        return Err("Sign-in response did not match this request. Start again.".into());
    }
    code.ok_or_else(|| "Sign-in did not return an authorization code. Start again.".to_owned())
}

fn respond_page(mut stream: TcpStream, status_line: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn read_request_target(stream: &mut TcpStream) -> Option<String> {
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

// One accepted connection per attempt: the listener never serves a second
// request, and every response is a terminal page, never a redirect.
fn handle_callback_connection(
    mut stream: TcpStream,
    expected_state: &str,
) -> Result<String, String> {
    let outcome = read_request_target(&mut stream)
        .ok_or_else(|| "OpenRouter returned an invalid sign-in response.".to_owned())
        .and_then(|target| extract_callback_code(&target, expected_state));
    match &outcome {
        Ok(_) => respond_page(
            stream,
            "200 OK",
            "<html><body><h3>OpenRouter authorization received.</h3><p>You can close this tab and return to agents-manager.</p></body></html>",
        ),
        Err(_) => respond_page(
            stream,
            "400 Bad Request",
            "<html><body><h3>OpenRouter sign-in failed.</h3><p>Return to agents-manager and start again.</p></body></html>",
        ),
    }
    outcome
}

#[derive(Default)]
struct ConnectInner {
    generation: u64,
    active: bool,
    cancel_requested: bool,
}

pub struct OpenRouterConnectState {
    inner: Mutex<ConnectInner>,
}

impl Default for OpenRouterConnectState {
    fn default() -> Self {
        Self {
            inner: Mutex::new(ConnectInner::default()),
        }
    }
}

impl OpenRouterConnectState {
    fn begin(&self) -> Result<u64, String> {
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

    fn cancel(&self) {
        if let Ok(mut inner) = self.inner.lock()
            && inner.active
        {
            inner.cancel_requested = true;
        }
    }

    fn check(&self, generation: u64) -> Result<(), String> {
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

    fn finish(&self, generation: u64) {
        if let Ok(mut inner) = self.inner.lock()
            && inner.generation == generation
        {
            inner.active = false;
            inner.cancel_requested = false;
        }
    }
}

fn connect_gate() -> &'static OpenRouterConnectState {
    static GATE: OnceLock<OpenRouterConnectState> = OnceLock::new();
    GATE.get_or_init(OpenRouterConnectState::default)
}

pub(crate) fn cancel_connection() {
    connect_gate().cancel();
}

fn wait_for_code(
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
            Ok((stream, _)) => return handle_callback_connection(stream, expected_state),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL_INTERVAL);
            }
            Err(_) => {
                return Err("Could not receive the OpenRouter sign-in response.".into());
            }
        }
    }
}

trait OpenRouterApi: Send + Sync {
    fn fetch_key(&self, credential: &str) -> Result<KeySnapshot, String>;
    fn exchange_code(&self, code: &str, verifier: &str) -> Result<String, String>;
}

struct HttpOpenRouterApi {
    client: reqwest::blocking::Client,
}

impl HttpOpenRouterApi {
    fn new() -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(5))
            .no_proxy()
            .build()
            .map_err(|_| "Could not prepare the OpenRouter connection.".to_owned())?;
        Ok(Self { client })
    }

    fn read_json(
        &self,
        request: reqwest::blocking::RequestBuilder,
    ) -> Result<(reqwest::StatusCode, Value), String> {
        let response = request.send().map_err(|_| {
            "Could not reach OpenRouter. Check the connection and try again.".to_owned()
        })?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "OpenRouter returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("OpenRouter returned a response that was too large.".into());
        }
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }
}

impl OpenRouterApi for HttpOpenRouterApi {
    // Key validation only: this endpoint never runs inference.
    fn fetch_key(&self, credential: &str) -> Result<KeySnapshot, String> {
        let (status, value) = self.read_json(
            self.client
                .get(format!("{API_ORIGIN}{KEY_PATH}"))
                .bearer_auth(credential),
        )?;
        parse_key_response(status, &value)
    }

    fn exchange_code(&self, code: &str, verifier: &str) -> Result<String, String> {
        let (status, value) = self.read_json(
            self.client
                .post(format!("{API_ORIGIN}{EXCHANGE_PATH}"))
                .json(&json!({
                    "code": code,
                    "code_verifier": verifier,
                    "code_challenge_method": "S256",
                })),
        )?;
        parse_exchange_response(status, &value)
    }
}

// Secrets live only in the Secret Service; the registry on disk holds metadata.
trait SecretIo: Send + Sync {
    fn store(&self, account_id: &str, secret: &str) -> Result<(), String>;
    fn lookup(&self, account_id: &str) -> Result<String, String>;
    fn lookup_optional(&self, account_id: &str) -> Result<Option<String>, String>;
    fn remove(&self, account_id: &str) -> Result<(), String>;
}

struct SecretServiceStore;

impl SecretIo for SecretServiceStore {
    fn store(&self, account_id: &str, secret: &str) -> Result<(), String> {
        store_secret(account_id, secret)
    }

    fn lookup(&self, account_id: &str) -> Result<String, String> {
        lookup_secret(account_id)
    }

    fn lookup_optional(&self, account_id: &str) -> Result<Option<String>, String> {
        lookup_secret_optional(account_id)
    }

    fn remove(&self, account_id: &str) -> Result<(), String> {
        remove_secret(account_id)
    }
}

fn private_store() -> Result<PathBuf, String> {
    crate::commands::data_dir()
        .map(|path| path.join("openrouter-accounts"))
        .map_err(|_| "Could not locate the OpenRouter account store.".to_owned())
}

fn set_private_permissions(path: &Path, directory: bool) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            path,
            fs::Permissions::from_mode(if directory { 0o700 } else { 0o600 }),
        )
        .map_err(|_| "Could not secure the OpenRouter account store.".to_owned())?;
    }
    #[cfg(not(unix))]
    let _ = (path, directory);
    Ok(())
}

fn read_registry_at(store: &Path) -> Result<Registry, String> {
    fs::create_dir_all(store)
        .map_err(|_| "Could not open the OpenRouter account store.".to_owned())?;
    set_private_permissions(store, true)?;
    let path = store.join(REGISTRY_FILE);
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "The OpenRouter account store is unreadable.".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(_) => Err("Could not open the OpenRouter account store.".to_owned()),
    }
}

fn write_registry_at(store: &Path, registry: &Registry) -> Result<(), String> {
    fs::create_dir_all(store).map_err(|_| "Could not save OpenRouter accounts.".to_owned())?;
    set_private_permissions(store, true)?;
    let path = store.join(REGISTRY_FILE);
    let temporary = store.join(format!("accounts-{}.tmp", Uuid::new_v4()));
    let bytes = serde_json::to_vec(registry)
        .map_err(|_| "Could not save OpenRouter accounts.".to_owned())?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|_| "Could not save OpenRouter accounts.".to_owned())?;
    if file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(&temporary);
        return Err("Could not save OpenRouter accounts.".to_owned());
    }
    set_private_permissions(&temporary, false)?;
    fs::rename(&temporary, &path).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "Could not save OpenRouter accounts.".to_owned()
    })?;
    Ok(())
}

fn lock_registry() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    REGISTRY_LOCK
        .lock()
        .map_err(|_| "OpenRouter account store is unavailable.".to_owned())
}

fn run_secret_tool(args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("timeout")
        .host_env()
        .args(["10s", "secret-tool"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|_| {
            "Linux Secret Service is unavailable. Unlock the keyring and try again.".to_owned()
        })
}

fn lookup_secret_optional(account_id: &str) -> Result<Option<String>, String> {
    let output = run_secret_tool(&[
        "lookup",
        "application",
        SECRET_APPLICATION,
        "account-id",
        account_id,
    ])?;
    if output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
        return Ok(None);
    }
    if !output.status.success() || output.stdout.len() > 16 * 1024 {
        return Err(
            "Linux Secret Service could not read this key. Unlock the keyring and try again."
                .to_owned(),
        );
    }
    let secret = String::from_utf8(output.stdout)
        .map_err(|_| "Linux Secret Service returned an invalid key.".to_owned())?;
    let secret = secret.trim_end_matches(['\r', '\n']).to_owned();
    Ok((!secret.is_empty()).then_some(secret))
}

fn lookup_secret(account_id: &str) -> Result<String, String> {
    lookup_secret_optional(account_id)?.ok_or_else(|| {
        "Linux Secret Service does not contain this key. Add the account again.".to_owned()
    })
}

fn store_secret(account_id: &str, secret: &str) -> Result<(), String> {
    let mut child = Command::new("timeout")
        .host_env()
        .args([
            "10s",
            "secret-tool",
            "store",
            "--label=OpenRouter API key",
            "application",
            SECRET_APPLICATION,
            "account-id",
            account_id,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| {
            "Linux Secret Service is unavailable. Unlock the keyring and try again.".to_owned()
        })?;
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        return Err("Could not store the OpenRouter key in Linux Secret Service.".to_owned());
    };
    if stdin
        .write_all(secret.as_bytes())
        .and_then(|_| stdin.write_all(b"\n"))
        .is_err()
    {
        let _ = child.kill();
        return Err("Could not store the OpenRouter key in Linux Secret Service.".to_owned());
    }
    drop(stdin);
    let status = child
        .wait()
        .map_err(|_| "Could not store the OpenRouter key in Linux Secret Service.".to_owned())?;
    if !status.success() {
        return Err(
            "Could not store the OpenRouter key in Linux Secret Service. Unlock the keyring and try again."
                .to_owned(),
        );
    }
    Ok(())
}

fn remove_secret(account_id: &str) -> Result<(), String> {
    let cleared = run_secret_tool(&[
        "clear",
        "application",
        SECRET_APPLICATION,
        "account-id",
        account_id,
    ])?;
    if cleared.status.success() {
        return Ok(());
    }
    if cleared.status.code() != Some(1) || !cleared.stdout.is_empty() || !cleared.stderr.is_empty()
    {
        return Err(
            "Linux Secret Service could not remove this key. Unlock the keyring and try again."
                .to_owned(),
        );
    }
    // secret-tool clear returns exit code 1 for an absent item; verify that the empty result is
    // absence rather than a locked or unavailable Secret Service before dropping metadata.
    let lookup = run_secret_tool(&[
        "lookup",
        "application",
        SECRET_APPLICATION,
        "account-id",
        account_id,
    ])?;
    if lookup.status.code() == Some(1) && lookup.stdout.is_empty() && lookup.stderr.is_empty() {
        return Ok(());
    }
    Err(
        "Linux Secret Service could not confirm key removal. Unlock the keyring and try again."
            .to_owned(),
    )
}

fn session_cache() -> &'static Mutex<HashMap<String, SessionAccount>> {
    static CACHE: OnceLock<Mutex<HashMap<String, SessionAccount>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn save_session(id: &str, session: SessionAccount) -> Result<(), String> {
    session_cache()
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?
        .insert(id.to_owned(), session);
    Ok(())
}

fn view_account(account: &StoredAccount, session: Option<&SessionAccount>) -> OpenRouterAccount {
    OpenRouterAccount {
        id: account.id.clone(),
        name: account.name.clone(),
        source: account.source,
        usage: session
            .and_then(|session| session.usage.clone())
            .or_else(|| account.usage.clone()),
        last_checked_at: session
            .and_then(|session| session.last_checked_at.clone())
            .or_else(|| account.last_checked_at.clone()),
        error: session.and_then(|session| session.error.clone()),
    }
}

fn get_account(registry: &Registry, account_id: &str) -> Result<StoredAccount, String> {
    registry
        .accounts
        .iter()
        .find(|account| account.id == account_id)
        .cloned()
        .ok_or_else(|| "OpenRouter account was not found.".to_owned())
}

fn validate_credential(credential: &str) -> Result<(), String> {
    if credential.trim().is_empty() || credential.contains(['\r', '\n']) {
        return Err("Enter a valid OpenRouter key.".to_owned());
    }
    Ok(())
}

fn register_key(
    name: Option<String>,
    credential: &str,
    source: OpenRouterCredentialSource,
    snapshot: KeySnapshot,
    store: &Path,
    secrets: &dyn SecretIo,
) -> Result<OpenRouterAccount, String> {
    let _guard = lock_registry()?;
    validate_credential(credential)?;
    let mut registry = read_registry_at(store)?;
    let id = Uuid::new_v4().to_string();
    let name = sanitize_label(name, credential)
        .or_else(|| sanitize_label(snapshot.label.clone(), credential))
        .unwrap_or_else(|| "OpenRouter".to_owned());
    let account = StoredAccount {
        id: id.clone(),
        name,
        source,
        usage: Some(snapshot.usage.clone()),
        last_checked_at: Some(now_rfc3339()),
    };
    secrets.store(&id, credential)?;
    registry.accounts.push(account.clone());
    if let Err(error) = write_registry_at(store, &registry) {
        let _ = secrets.remove(&id);
        return Err(error);
    }
    save_session(
        &id,
        SessionAccount {
            usage: Some(snapshot.usage),
            last_checked_at: account.last_checked_at.clone(),
            error: None,
        },
    )?;
    let cache = session_cache()
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?;
    Ok(view_account(&account, cache.get(&id)))
}

pub(crate) fn add_account(name: Option<String>, key: &str) -> Result<OpenRouterAccount, String> {
    validate_credential(key)?;
    let api = HttpOpenRouterApi::new()?;
    let snapshot = api.fetch_key(key)?;
    register_key(
        name,
        key,
        OpenRouterCredentialSource::ApiKey,
        snapshot,
        &private_store()?,
        &SecretServiceStore,
    )
}

pub(crate) fn connect_account(name: Option<String>) -> Result<OpenRouterAccount, String> {
    let generation = connect_gate().begin()?;
    let result = run_connect(name, generation);
    connect_gate().finish(generation);
    result
}

fn run_connect(name: Option<String>, generation: u64) -> Result<OpenRouterAccount, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|_| "Could not prepare the OpenRouter sign-in callback.".to_owned())?;
    let port = listener
        .local_addr()
        .map_err(|_| "Could not prepare the OpenRouter sign-in callback.".to_owned())?
        .port();
    let verifier = new_code_verifier();
    let state = new_state_value();
    let callback_url = format!("http://127.0.0.1:{port}{CALLBACK_PATH}");
    let key_label = name
        .as_deref()
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .map(|label| label.chars().take(80).collect::<String>());
    let auth_url = build_auth_url(
        &callback_url,
        &pkce_code_challenge(&verifier),
        &state,
        key_label.as_deref(),
    )?;
    open_browser(&auth_url)?;
    let code = wait_for_code(
        &listener,
        &state,
        Instant::now() + CONNECT_DEADLINE,
        generation,
    )?;
    drop(listener);
    connect_gate().check(generation)?;
    let api = HttpOpenRouterApi::new()?;
    let key = api.exchange_code(&code, &verifier)?;
    connect_gate().check(generation)?;
    let snapshot = api.fetch_key(&key)?;
    connect_gate().check(generation)?;
    register_key(
        name,
        &key,
        OpenRouterCredentialSource::OAuth,
        snapshot,
        &private_store()?,
        &SecretServiceStore,
    )
}

fn previous_session(account_id: &str) -> SessionAccount {
    session_cache()
        .lock()
        .map(|cache| cache.get(account_id).cloned())
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub(crate) fn list_accounts() -> Result<Vec<OpenRouterAccount>, String> {
    let _guard = lock_registry()?;
    let registry = read_registry_at(&private_store()?)?;
    let cache = session_cache()
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?;
    Ok(registry
        .accounts
        .iter()
        .map(|account| view_account(account, cache.get(&account.id)))
        .collect())
}

pub(crate) fn refresh_account(account_id: &str) -> Result<OpenRouterAccount, String> {
    refresh_with(
        &private_store()?,
        &SecretServiceStore,
        &HttpOpenRouterApi::new()?,
        account_id,
    )
}

fn refresh_with(
    store: &Path,
    secrets: &dyn SecretIo,
    api: &dyn OpenRouterApi,
    account_id: &str,
) -> Result<OpenRouterAccount, String> {
    let _guard = lock_registry()?;
    let mut registry = read_registry_at(store)?;
    let mut account = get_account(&registry, account_id)?;
    let previous = previous_session(account_id);
    let outcome = secrets
        .lookup(&account.id)
        .and_then(|credential| api.fetch_key(&credential));
    match outcome {
        Ok(snapshot) => {
            account.usage = Some(snapshot.usage.clone());
            account.last_checked_at = Some(now_rfc3339());
            if let Some(saved) = registry
                .accounts
                .iter_mut()
                .find(|item| item.id == account_id)
            {
                *saved = account.clone();
            }
            write_registry_at(store, &registry)?;
            save_session(
                account_id,
                SessionAccount {
                    usage: Some(snapshot.usage),
                    last_checked_at: account.last_checked_at.clone(),
                    error: None,
                },
            )?;
        }
        Err(error) => {
            // The last successful snapshot stays cached next to the new error.
            save_session(
                account_id,
                SessionAccount {
                    usage: previous.usage,
                    last_checked_at: previous.last_checked_at,
                    error: Some(error),
                },
            )?;
        }
    }
    let cache = session_cache()
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?;
    Ok(view_account(&account, cache.get(account_id)))
}

pub(crate) fn remove_account(account_id: &str) -> Result<(), String> {
    remove_with(&private_store()?, &SecretServiceStore, account_id)
}

fn remove_with(store: &Path, secrets: &dyn SecretIo, account_id: &str) -> Result<(), String> {
    let _guard = lock_registry()?;
    let mut registry = read_registry_at(store)?;
    get_account(&registry, account_id)?;
    // Removing is local-only: the key stays valid on OpenRouter.
    let secret = secrets.lookup_optional(account_id)?;
    secrets.remove(account_id)?;
    registry.accounts.retain(|saved| saved.id != account_id);
    if let Err(error) = write_registry_at(store, &registry) {
        if let Some(secret) = secret
            && secrets.store(account_id, &secret).is_err()
        {
            return Err("Could not save the account removal, and its key could not be restored. Remove this account and add the key again.".to_owned());
        }
        return Err(error);
    }
    session_cache()
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?
        .remove(account_id);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct MockApi {
        snapshot: Mutex<Option<Result<KeySnapshot, String>>>,
        exchange: Mutex<Option<Result<String, String>>>,
    }

    impl MockApi {
        fn ok(usage: OpenRouterUsage) -> Self {
            Self {
                snapshot: Mutex::new(Some(Ok(KeySnapshot {
                    label: Some("sk-or-v1-abcd".to_owned()),
                    usage,
                }))),
                exchange: Mutex::new(Some(Ok("sk-or-v1-minted".to_owned()))),
            }
        }

        fn failing(message: &str) -> Self {
            Self {
                snapshot: Mutex::new(Some(Err(message.to_owned()))),
                exchange: Mutex::new(Some(Err(message.to_owned()))),
            }
        }
    }

    impl OpenRouterApi for MockApi {
        fn fetch_key(&self, _credential: &str) -> Result<KeySnapshot, String> {
            self.snapshot
                .lock()
                .map_err(|_| "lock poisoned".to_owned())?
                .take()
                .expect("fetch_key stub configured")
        }

        fn exchange_code(&self, _code: &str, _verifier: &str) -> Result<String, String> {
            self.exchange
                .lock()
                .map_err(|_| "lock poisoned".to_owned())?
                .take()
                .expect("exchange_code stub configured")
        }
    }

    #[derive(Default)]
    struct MemorySecrets(Mutex<std::collections::HashMap<String, String>>);

    impl SecretIo for MemorySecrets {
        fn store(&self, account_id: &str, secret: &str) -> Result<(), String> {
            self.0
                .lock()
                .map_err(|_| "lock poisoned".to_owned())?
                .insert(account_id.to_owned(), secret.to_owned());
            Ok(())
        }

        fn lookup(&self, account_id: &str) -> Result<String, String> {
            self.0
                .lock()
                .map_err(|_| "lock poisoned".to_owned())?
                .get(account_id)
                .cloned()
                .ok_or_else(|| "missing secret".to_owned())
        }

        fn lookup_optional(&self, account_id: &str) -> Result<Option<String>, String> {
            Ok(self
                .0
                .lock()
                .map_err(|_| "lock poisoned".to_owned())?
                .get(account_id)
                .cloned())
        }

        fn remove(&self, account_id: &str) -> Result<(), String> {
            self.0
                .lock()
                .map_err(|_| "lock poisoned".to_owned())?
                .remove(account_id);
            Ok(())
        }
    }

    fn sample_usage() -> OpenRouterUsage {
        OpenRouterUsage {
            daily_usd: 0.0,
            weekly_usd: 0.0,
            monthly_usd: 0.0,
            limit_usd: Some(25.0),
            remaining_usd: Some(18.4),
            limit_reset: Some("monthly".to_owned()),
            expires_at: Some("2027-01-01T00:00:00Z".to_owned()),
        }
    }

    #[test]
    fn key_response_maps_usage_limit_and_expiry() {
        let value = json!({
            "data": {
                "hash": "abcd1234",
                "label": "sk-or-v1-abcd",
                "usage": 6.6,
                "usage_daily": 0.25,
                "usage_weekly": 1.5,
                "usage_monthly": 3.75,
                "limit": 25,
                "limit_remaining": 18.4,
                "limit_reset": "monthly",
                "is_free_tier": false,
                "expiration": "2027-01-01T00:00:00Z",
                "rate_limit": {"requests": 20, "interval": "10s"}
            }
        });
        let snapshot =
            parse_key_response(reqwest::StatusCode::OK, &value).expect("valid key response");
        assert_eq!(snapshot.label.as_deref(), Some("sk-or-v1-abcd"));
        let usage = &snapshot.usage;
        assert_eq!(usage.limit_usd, Some(25.0));
        assert_eq!(usage.remaining_usd, Some(18.4));
        assert_eq!(usage.limit_reset.as_deref(), Some("monthly"));
        assert_eq!(usage.expires_at.as_deref(), Some("2027-01-01T00:00:00Z"));
        assert_eq!(usage.daily_usd, 0.25);
        assert_eq!(usage.weekly_usd, 1.5);
        assert_eq!(usage.monthly_usd, 3.75);
    }

    #[test]
    fn key_response_accepts_unlimited_and_expiring_free_keys() {
        let snapshot = parse_key_response(
            reqwest::StatusCode::OK,
            &json!({"data": {"hash": "free", "usage": 0, "usage_daily": 0, "usage_weekly": 0, "usage_monthly": 0, "limit": null, "limit_remaining": null,
                "is_free_tier": true, "rate_limit": {"requests": 50, "interval": "10s"}}}),
        )
        .expect("unlimited key response");
        assert_eq!(snapshot.usage.limit_usd, None);
        assert_eq!(snapshot.usage.remaining_usd, None);
        assert_eq!(snapshot.usage.limit_reset, None);
        assert_eq!(snapshot.usage.expires_at, None);
    }

    #[test]
    fn key_response_rejects_non_key_bodies_and_rejections() {
        assert!(parse_key_response(reqwest::StatusCode::OK, &json!({})).is_err());
        assert!(
            parse_key_response(
                reqwest::StatusCode::OK,
                &json!({"data": {"usage": "not-a-number"}})
            )
            .is_err()
        );
        assert!(parse_key_response(reqwest::StatusCode::UNAUTHORIZED, &json!({})).is_err());
        assert!(parse_key_response(reqwest::StatusCode::BAD_GATEWAY, &json!({})).is_err());
    }

    #[test]
    fn exchange_response_extracts_the_minted_key() {
        let expected = "test-exchange-placeholder";
        let key = parse_exchange_response(reqwest::StatusCode::OK, &json!({"key": expected}))
            .expect("valid exchange response");
        assert_eq!(key, expected);
        assert!(parse_exchange_response(reqwest::StatusCode::OK, &json!({})).is_err());
        assert!(
            parse_exchange_response(reqwest::StatusCode::BAD_REQUEST, &json!({"error": "x"}))
                .is_err()
        );
    }

    #[test]
    fn pkce_challenge_matches_the_rfc7636_vector() {
        // RFC 7636 appendix B: verifier "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
        // maps to challenge "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM".
        assert_eq!(
            pkce_code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn auth_url_carries_pkce_state_and_callback() {
        let url = build_auth_url(
            "http://127.0.0.1:51234/callback",
            "challenge-value",
            "state-value",
            Some("agents manager"),
        )
        .expect("valid auth url");
        assert!(url.starts_with("https://openrouter.ai/auth?"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("code_challenge=challenge-value"));
        assert!(url.contains("state=state-value"));
        assert!(url.contains("callback_url=http%3A%2F%2F127.0.0.1%3A51234%2Fcallback"));
        assert!(url.contains("key_label=agents+manager"));
    }

    #[test]
    fn callback_codes_are_only_accepted_with_the_expected_state() {
        assert_eq!(
            extract_callback_code("/callback?code=abc123&state=known", "known",)
                .expect("valid callback"),
            "abc123"
        );
        assert!(extract_callback_code("/callback?code=abc123&state=other", "known").is_err());
        assert!(extract_callback_code("/callback?state=known", "known").is_err());
        assert!(extract_callback_code("/callback?code=abc123", "known").is_err());
        assert!(extract_callback_code("/other?code=abc123&state=known", "known").is_err());
        assert!(extract_callback_code("not-a-target", "known").is_err());
    }

    #[test]
    fn callback_denials_fail_without_exposing_the_query() {
        let error = extract_callback_code("/callback?error=access_denied&state=known", "known")
            .expect_err("denied callback fails");
        assert!(!error.contains("access_denied"));
    }

    #[test]
    fn credential_input_rejects_empty_or_multiline_keys() {
        assert!(validate_credential("sk-or-v1-abc").is_ok());
        assert!(validate_credential("").is_err());
        assert!(validate_credential("   ").is_err());
        assert!(validate_credential("sk-or-v1-abc\n").is_err());
        assert!(validate_credential("sk-or-v1-abc\r\nsecond").is_err());
    }

    #[test]
    fn labels_never_echo_the_credential() {
        assert_eq!(
            sanitize_label(Some("sk-or-v1-abc".to_owned()), "sk-or-v1-abc"),
            None
        );
        assert_eq!(
            sanitize_label(Some("My key".to_owned()), "sk-or-v1-abc"),
            Some("My key".to_owned())
        );
    }

    #[test]
    fn added_accounts_persist_and_refresh_round_trip() {
        let store = tempfile::tempdir().expect("temporary store");
        let store_path = store.path().to_path_buf();
        let secrets = MemorySecrets::default();
        let account = add_with_store(
            Some("Personal"),
            "sk-or-v1-abc",
            OpenRouterCredentialSource::ApiKey,
            &store_path,
            &secrets,
            &MockApi::ok(sample_usage()),
        )
        .expect("account added");
        assert_eq!(account.name, "Personal");
        assert_eq!(account.source, OpenRouterCredentialSource::ApiKey);
        assert_eq!(account.usage, Some(sample_usage()));
        assert!(account.last_checked_at.is_some());
        assert_eq!(account.error, None);
        assert_eq!(
            secrets.lookup(&account.id).expect("secret stored"),
            "sk-or-v1-abc"
        );

        let listed = list_with_store(&store_path).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].usage, Some(sample_usage()));

        let refreshed = refresh_with(
            &store_path,
            &secrets,
            &MockApi::ok(OpenRouterUsage {
                daily_usd: 1.0,
                weekly_usd: 2.0,
                monthly_usd: 3.0,
                limit_usd: None,
                remaining_usd: None,
                limit_reset: None,
                expires_at: None,
            }),
            &account.id,
        )
        .expect("refresh");
        assert_eq!(refreshed.usage.map(|usage| usage.monthly_usd), Some(3.0));
        assert_eq!(refreshed.error, None);

        remove_with(&store_path, &secrets, &account.id).expect("removed");
        assert!(
            list_with_store(&store_path)
                .expect("list after remove")
                .is_empty()
        );
        assert!(
            secrets
                .lookup_optional(&account.id)
                .expect("secret lookup")
                .is_none()
        );
    }

    #[test]
    fn refresh_failures_keep_the_cached_snapshot_and_record_the_error() {
        let store = tempfile::tempdir().expect("temporary store");
        let store_path = store.path().to_path_buf();
        let secrets = MemorySecrets::default();
        let account = add_with_store(
            None,
            "sk-or-v1-abc",
            OpenRouterCredentialSource::OAuth,
            &store_path,
            &secrets,
            &MockApi::ok(sample_usage()),
        )
        .expect("account added");

        let refreshed = refresh_with(
            &store_path,
            &secrets,
            &MockApi::failing("OpenRouter rejected this key. Check the key and try again."),
            &account.id,
        )
        .expect("refresh returns the cached view");
        assert_eq!(refreshed.usage, Some(sample_usage()));
        assert_eq!(
            refreshed.error.as_deref(),
            Some("OpenRouter rejected this key. Check the key and try again.")
        );

        // A missing secret also surfaces as a sanitized error, not a panic.
        secrets.0.lock().expect("secrets mutex").clear();
        let refreshed = refresh_with(
            &store_path,
            &secrets,
            &MockApi::ok(sample_usage()),
            &account.id,
        )
        .expect("refresh returns the cached view");
        assert_eq!(refreshed.usage, Some(sample_usage()));
        assert!(refreshed.error.is_some());
    }

    #[test]
    fn unknown_accounts_are_rejected_sanitely() {
        let store = tempfile::tempdir().expect("temporary store");
        let secrets = MemorySecrets::default();
        assert!(
            refresh_with(
                store.path(),
                &secrets,
                &MockApi::ok(sample_usage()),
                "missing-id"
            )
            .is_err()
        );
        assert!(remove_with(store.path(), &secrets, "missing-id").is_err());
    }

    fn add_with_store(
        name: Option<&str>,
        credential: &str,
        source: OpenRouterCredentialSource,
        store: &Path,
        secrets: &dyn SecretIo,
        api: &dyn OpenRouterApi,
    ) -> Result<OpenRouterAccount, String> {
        let snapshot = api.fetch_key(credential)?;
        register_key(
            name.map(str::to_owned),
            credential,
            source,
            snapshot,
            store,
            secrets,
        )
    }

    fn list_with_store(store: &Path) -> Result<Vec<OpenRouterAccount>, String> {
        let _guard = lock_registry()?;
        let registry = read_registry_at(store)?;
        let cache = session_cache()
            .lock()
            .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?;
        Ok(registry
            .accounts
            .iter()
            .map(|account| view_account(account, cache.get(&account.id)))
            .collect())
    }
}
