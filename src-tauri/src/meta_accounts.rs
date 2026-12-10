//! Local Meta (Muse) coding plan credentials and normalized quota snapshots.
//!
//! Two credential kinds are supported: a pay-as-you-go API key (environment
//! variable or Secret Service) and an own device-code OAuth login whose token
//! reads the subscription windows from the key-minting endpoint. Secrets are
//! resolved only for the fixed HTTPS Meta hosts and never cross IPC or disk
//! in plaintext outside the Secret Service.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use agents_manager_core::host_command::HostCommandExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

const API_ORIGIN: &str = "https://api.meta.ai";
const AUTH_ORIGIN: &str = "https://auth.meta.com";
const DEVICE_AUTHORIZATION_PATH: &str = "/oidc/device/authorization/";
const DEVICE_TOKEN_PATH: &str = "/oidc/device/token/";
const KEY_PATH: &str = "/muse-code/key";
const MODELS_PATH: &str = "/v1/models";
const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;
const DEFAULT_ENVIRONMENT_NAME: &str = "META_API_KEY";
const SECRET_APPLICATION: &str = "agents-manager-meta";
const REGISTRY_FILE: &str = "accounts.json";
const CLIENT_ID: &str = "1031625952748946";
const DEVICE_CODE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const API_VERSION: &str = "1.0.0";
const MIN_KEY_CALL_INTERVAL: Duration = Duration::from_secs(300);
static REGISTRY_LOCK: Mutex<()> = Mutex::new(());
static ATTEMPTS_LOCK: Mutex<()> = Mutex::new(());

fn validate_verification_url(url: &str) -> Result<(), String> {
    let parsed =
        url::Url::parse(url).map_err(|_| "Meta returned an invalid sign-in address.".to_owned())?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("auth.meta.com")
        || parsed.port_or_known_default() != Some(443)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Meta returned an invalid sign-in address.".into());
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

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum MetaCredentialInput {
    Environment { variable_name: Option<String> },
    Pasted { credential: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MetaCredentialSource {
    Environment,
    SecretService,
    OAuth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MetaAccountStatus {
    Ready,
    LoginRequired,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MetaQuotaWindow {
    pub used_percent: Option<f64>,
    pub window_duration_mins: Option<f64>,
    pub reset_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MetaUsageSnapshot {
    pub fetched_at: String,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub subscription_active: bool,
    pub billing_kind: String,
    pub five_hour: Option<MetaQuotaWindow>,
    pub weekly: Option<MetaQuotaWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MetaAccount {
    pub id: String,
    pub name: String,
    pub credential_source: MetaCredentialSource,
    pub status: MetaAccountStatus,
    pub email: Option<String>,
    pub usage: Option<MetaUsageSnapshot>,
    pub stale: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MetaLoginAttempt {
    pub attempt_id: String,
    pub user_code: String,
    pub verification_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum MetaLoginCompletion {
    Pending,
    Completed { account: Box<MetaAccount> },
    Failed { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAccount {
    id: String,
    name: String,
    credential_source: MetaCredentialSource,
    #[serde(default)]
    environment_name: Option<String>,
    email: Option<String>,
    status: MetaAccountStatus,
}

impl From<StoredAccount> for MetaAccount {
    fn from(account: StoredAccount) -> Self {
        Self {
            id: account.id,
            name: account.name,
            credential_source: account.credential_source,
            status: account.status,
            email: account.email,
            usage: None,
            stale: true,
            error: None,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Registry {
    accounts: Vec<StoredAccount>,
}

#[derive(Default)]
struct SessionAccount {
    usage: Option<MetaUsageSnapshot>,
    stale: bool,
    error: Option<String>,
}

struct DeviceAttempt {
    device_code: String,
    interval_secs: u64,
    deadline: Instant,
    next_poll: Instant,
}

#[derive(Default)]
struct MetaStateInner {
    attempts: HashMap<String, DeviceAttempt>,
    last_key_call: HashMap<String, Instant>,
    last_key_error: HashMap<String, String>,
}

pub struct MetaAccountsState {
    inner: std::sync::Arc<Mutex<MetaStateInner>>,
}

impl Default for MetaAccountsState {
    fn default() -> Self {
        Self {
            inner: std::sync::Arc::new(Mutex::new(MetaStateInner::default())),
        }
    }
}

fn session_cache() -> &'static Mutex<HashMap<String, SessionAccount>> {
    static CACHE: OnceLock<Mutex<HashMap<String, SessionAccount>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn validate_environment_name(name: &str) -> Result<(), String> {
    let valid = ["META_", "MODEL_"].iter().any(|prefix| {
        name.strip_prefix(prefix).is_some_and(|suffix| {
            !suffix.is_empty()
                && suffix
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        })
    });
    if valid {
        Ok(())
    } else {
        Err("Use a Meta environment variable name such as META_API_KEY.".into())
    }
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

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn reset_at_rfc3339(value: Option<&Value>) -> Option<String> {
    let seconds = parse_number(value)?;
    if seconds <= 0.0 || seconds > 4_102_444_800.0 {
        return None;
    }
    chrono::DateTime::from_timestamp(seconds as i64, 0).map(|dt| dt.to_rfc3339())
}

fn parse_quota_window(value: Option<&Value>) -> Option<MetaQuotaWindow> {
    let value = value?;
    let used_percent = parse_number(
        value
            .get("used_percent")
            .or_else(|| value.get("percentUsed")),
    )?;
    Some(MetaQuotaWindow {
        used_percent: Some(used_percent),
        window_duration_mins: parse_number(
            value
                .get("window_duration_mins")
                .or_else(|| value.get("window_minutes")),
        ),
        reset_at: reset_at_rfc3339(value.get("resets_at").or_else(|| value.get("resetsAt"))),
    })
}

fn strip_plan_prefix(plan: &str) -> String {
    plan.strip_prefix("Muse Code ")
        .unwrap_or(plan)
        .trim()
        .to_owned()
}

struct MintResponse {
    email: Option<String>,
    plan: Option<String>,
    subscription_active: bool,
    five_hour: Option<MetaQuotaWindow>,
    weekly: Option<MetaQuotaWindow>,
}

fn parse_mint_response(value: &Value) -> Result<MintResponse, String> {
    let looks_like_mint = value.is_object()
        && (value.get("api_key").is_some_and(Value::is_string)
            || value.get("subs_tier_name").is_some_and(Value::is_string)
            || value.get("is_subs_active").is_some_and(Value::is_boolean)
            || value.get("user_email").is_some_and(Value::is_string));
    if !looks_like_mint {
        return Err("Meta returned an incompatible account response.".into());
    }
    let subscription_active = value
        .get("is_subs_active")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let subs_usage = value.get("subs_usage").filter(|usage| usage.is_object());
    Ok(MintResponse {
        email: parse_text(value.get("user_email")),
        plan: parse_text(value.get("subs_tier_name")).map(|plan| strip_plan_prefix(&plan)),
        subscription_active,
        five_hour: subs_usage.and_then(|usage| parse_quota_window(usage.get("window"))),
        weekly: subs_usage.and_then(|usage| parse_quota_window(usage.get("weekly"))),
    })
}

fn usage_from_mint(
    mint: &MintResponse,
    five_hour: Option<MetaQuotaWindow>,
    weekly: Option<MetaQuotaWindow>,
) -> MetaUsageSnapshot {
    MetaUsageSnapshot {
        fetched_at: now_rfc3339(),
        email: mint.email.clone(),
        plan: mint.plan.clone(),
        subscription_active: mint.subscription_active,
        billing_kind: if mint.subscription_active {
            "subscriptionWindow".to_owned()
        } else {
            "payAsYouGo".to_owned()
        },
        five_hour,
        weekly,
    }
}

trait MetaApi: Send + Sync {
    fn validate_api_key(&self, credential: &str) -> Result<(), String>;
    fn start_device_flow(&self) -> Result<(String, String, String, u64, u64), String>;
    fn poll_device_token(&self, device_code: &str) -> Result<DevicePoll, String>;
    fn mint_key(&self, access_token: &str) -> Result<(String, MetaUsageSnapshot), String>;
}

enum DevicePoll {
    Pending { slow_down: bool },
    Approved { access_token: String },
    Failed { message: String },
}

struct HttpMetaApi {
    client: reqwest::blocking::Client,
}

impl HttpMetaApi {
    fn new() -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(25))
            .connect_timeout(Duration::from_secs(5))
            .no_proxy()
            .user_agent("muse-code/1.0.2")
            .build()
            .map_err(|_| "Could not prepare the Meta connection.".to_owned())?;
        Ok(Self { client })
    }

    fn get_json(
        &self,
        url: &str,
        credential: &str,
    ) -> Result<(reqwest::StatusCode, Value), String> {
        let response = self
            .client
            .get(url)
            .bearer_auth(credential)
            .header("x-api-version", API_VERSION)
            .send()
            .map_err(|_| "Could not reach Meta. Check the connection and try again.".to_owned())?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Meta returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("Meta returned a response that was too large.".into());
        }
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }

    fn post_form(
        &self,
        url: &str,
        form: &[(&str, &str)],
    ) -> Result<(reqwest::StatusCode, Value), String> {
        let response = self
            .client
            .post(url)
            .header("x-api-version", API_VERSION)
            .form(form)
            .send()
            .map_err(|_| "Could not reach Meta. Check the connection and try again.".to_owned())?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Meta returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("Meta returned a response that was too large.".into());
        }
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }

    fn post_json(
        &self,
        url: &str,
        bearer: &str,
        body: &Value,
    ) -> Result<(reqwest::StatusCode, Value), String> {
        let response = self
            .client
            .post(url)
            .bearer_auth(bearer)
            .header("x-api-version", API_VERSION)
            .json(body)
            .send()
            .map_err(|_| "Could not reach Meta. Check the connection and try again.".to_owned())?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Meta returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("Meta returned a response that was too large.".into());
        }
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, value))
    }
}

impl MetaApi for HttpMetaApi {
    fn validate_api_key(&self, credential: &str) -> Result<(), String> {
        let (status, _) = self.get_json(&format!("{API_ORIGIN}{MODELS_PATH}"), credential)?;
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err("Meta rejected this key. Check the key and try again.".into());
        }
        if status == reqwest::StatusCode::PAYMENT_REQUIRED {
            return Err("Meta billing needs attention for this key.".into());
        }
        if !status.is_success() {
            return Err("Meta could not verify this key. Try again later.".into());
        }
        Ok(())
    }

    fn start_device_flow(&self) -> Result<(String, String, String, u64, u64), String> {
        let (status, value) = self.post_form(
            &format!("{AUTH_ORIGIN}{DEVICE_AUTHORIZATION_PATH}"),
            &[("client_id", CLIENT_ID)],
        )?;
        if !status.is_success() {
            return Err("Meta could not start sign-in. Try again later.".into());
        }
        let device_code = parse_text(value.get("device_code"))
            .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
        let user_code = parse_text(value.get("user_code"))
            .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
        let verification_url = parse_text(value.get("verification_uri_complete"))
            .or_else(|| parse_text(value.get("verification_uri")))
            .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
        validate_verification_url(&verification_url)?;
        let interval = parse_number(value.get("interval")).unwrap_or(5.0).max(1.0) as u64;
        let expires_in = parse_number(value.get("expires_in"))
            .unwrap_or(600.0)
            .max(60.0) as u64;
        Ok((
            device_code,
            user_code,
            verification_url,
            interval,
            expires_in,
        ))
    }

    fn poll_device_token(&self, device_code: &str) -> Result<DevicePoll, String> {
        let (_status, value) = self.post_form(
            &format!("{AUTH_ORIGIN}{DEVICE_TOKEN_PATH}"),
            &[
                ("grant_type", DEVICE_CODE_GRANT),
                ("client_id", CLIENT_ID),
                ("device_code", device_code),
            ],
        )?;
        let error = parse_text(value.get("error"));
        match error.as_deref() {
            None => {
                let access_token = parse_text(value.get("access_token"))
                    .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
                Ok(DevicePoll::Approved { access_token })
            }
            Some("authorization_pending") => Ok(DevicePoll::Pending { slow_down: false }),
            Some("slow_down") => Ok(DevicePoll::Pending { slow_down: true }),
            Some("access_denied") => Ok(DevicePoll::Failed {
                message: "Sign-in was denied. Start again to retry.".into(),
            }),
            Some("expired_token") => Ok(DevicePoll::Failed {
                message: "Sign-in expired. Start again to retry.".into(),
            }),
            Some(_) => Ok(DevicePoll::Failed {
                message: "Sign-in could not be completed. Start again to retry.".into(),
            }),
        }
    }

    fn mint_key(&self, access_token: &str) -> Result<(String, MetaUsageSnapshot), String> {
        let (status, value) = self.post_json(
            &format!("{API_ORIGIN}{KEY_PATH}"),
            access_token,
            &json!({"onboard": true, "dca_token": access_token}),
        )?;
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err("Meta rejected this sign-in. Start sign-in again.".into());
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err("Meta is rate limiting sign-in checks. Try again later.".into());
        }
        if !status.is_success() {
            return Err("Meta could not read this account. Try again later.".into());
        }
        let mint = parse_mint_response(&value)?;
        if !mint.subscription_active {
            return Err("This Meta account has no active Muse Code subscription.".into());
        }
        let api_key = parse_text(value.get("api_key"))
            .ok_or_else(|| "Meta did not return a subscription key for this account.".to_owned())?;
        let five_hour = mint.five_hour.clone();
        let weekly = mint.weekly.clone();
        Ok((api_key, usage_from_mint(&mint, five_hour, weekly)))
    }
}

fn private_store() -> Result<PathBuf, String> {
    crate::commands::data_dir()
        .map(|path| path.join("meta-accounts"))
        .map_err(|_| "Could not locate the Meta account store.".to_owned())
}

fn set_private_permissions(path: &Path, directory: bool) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            path,
            fs::Permissions::from_mode(if directory { 0o700 } else { 0o600 }),
        )
        .map_err(|_| "Could not secure the Meta account store.".to_owned())?;
    }
    #[cfg(not(unix))]
    let _ = (path, directory);
    Ok(())
}

fn read_registry() -> Result<Registry, String> {
    let store = private_store()?;
    fs::create_dir_all(&store).map_err(|_| "Could not open the Meta account store.".to_owned())?;
    set_private_permissions(&store, true)?;
    let path = store.join(REGISTRY_FILE);
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "The Meta account store is unreadable.".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(_) => Err("Could not open the Meta account store.".to_owned()),
    }
}

fn write_registry(registry: &Registry) -> Result<(), String> {
    let store = private_store()?;
    fs::create_dir_all(&store).map_err(|_| "Could not save Meta accounts.".to_owned())?;
    set_private_permissions(&store, true)?;
    let path = store.join(REGISTRY_FILE);
    let temporary = store.join(format!("accounts-{}.tmp", uuid::Uuid::new_v4()));
    let bytes =
        serde_json::to_vec(registry).map_err(|_| "Could not save Meta accounts.".to_owned())?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|_| "Could not save Meta accounts.".to_owned())?;
    if file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(&temporary);
        return Err("Could not save Meta accounts.".to_owned());
    }
    set_private_permissions(&temporary, false)?;
    fs::rename(&temporary, &path).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "Could not save Meta accounts.".to_owned()
    })?;
    Ok(())
}

fn lock_registry() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    REGISTRY_LOCK
        .lock()
        .map_err(|_| "Meta account store is unavailable.".to_owned())
}

fn lookup_secret_optional(account_id: &str) -> Result<Option<String>, String> {
    let output = Command::new("timeout")
        .host_env()
        .args([
            "10s",
            "secret-tool",
            "lookup",
            "application",
            SECRET_APPLICATION,
            "account-id",
            account_id,
        ])
        .output()
        .map_err(|_| {
            "Linux Secret Service is unavailable. Unlock the keyring and try again.".to_owned()
        })?;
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
            "--label=Meta API key",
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
        return Err("Could not store the Meta key in Linux Secret Service.".to_owned());
    };
    if stdin
        .write_all(secret.as_bytes())
        .and_then(|_| stdin.write_all(b"\n"))
        .is_err()
    {
        let _ = child.kill();
        return Err("Could not store the Meta key in Linux Secret Service.".to_owned());
    }
    drop(stdin);
    let status = child
        .wait()
        .map_err(|_| "Could not store the Meta key in Linux Secret Service.".to_owned())?;
    if !status.success() {
        return Err(
            "Linux Secret Service could not store this key. Unlock the keyring and try again."
                .to_owned(),
        );
    }
    Ok(())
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

fn discard_secret(account_id: &str) {
    let _ = remove_secret(account_id);
}

fn credential_for(account: &StoredAccount) -> Result<String, String> {
    match account.credential_source {
        MetaCredentialSource::Environment => {
            let name = account
                .environment_name
                .as_deref()
                .unwrap_or(DEFAULT_ENVIRONMENT_NAME);
            validate_environment_name(name)?;
            crate::shell_env::var(name).ok_or_else(|| {
                format!(
                    "Environment variable {name} is unavailable. Set it and refresh this account."
                )
            })
        }
        MetaCredentialSource::SecretService => lookup_secret(&account.id),
        MetaCredentialSource::OAuth => lookup_secret(&account.id),
    }
}

fn get_account(registry: &Registry, account_id: &str) -> Result<StoredAccount, String> {
    registry
        .accounts
        .iter()
        .find(|account| account.id == account_id)
        .cloned()
        .ok_or_else(|| "Meta account was not found.".to_owned())
}

fn view_account(account: StoredAccount, session: Option<&SessionAccount>) -> MetaAccount {
    let mut result = MetaAccount::from(account);
    if let Some(session) = session {
        result.usage = session.usage.clone();
        result.stale = session.stale;
        result.error = session.error.clone();
        if let Some(usage) = &result.usage {
            result.email = usage.email.clone().or(result.email);
        }
    }
    result
}

pub(crate) fn list_accounts() -> Result<Vec<MetaAccount>, String> {
    let _guard = lock_registry()?;
    let registry = read_registry()?;
    let cache = session_cache()
        .lock()
        .map_err(|_| "Meta account data is unavailable.".to_owned())?;
    Ok(registry
        .accounts
        .into_iter()
        .map(|account| view_account(account.clone(), cache.get(&account.id)))
        .collect())
}

fn save_session(id: &str, session: SessionAccount) -> Result<(), String> {
    session_cache()
        .lock()
        .map_err(|_| "Meta account data is unavailable.".to_owned())?
        .insert(id.to_owned(), session);
    Ok(())
}

fn previous_session(account_id: &str) -> SessionAccount {
    session_cache()
        .lock()
        .ok()
        .and_then(|cache| {
            cache.get(account_id).map(|session| SessionAccount {
                usage: session.usage.clone(),
                stale: session.stale,
                error: session.error.clone(),
            })
        })
        .unwrap_or_default()
}

fn payg_usage() -> MetaUsageSnapshot {
    MetaUsageSnapshot {
        fetched_at: now_rfc3339(),
        email: None,
        plan: None,
        subscription_active: false,
        billing_kind: "payAsYouGo".to_owned(),
        five_hour: None,
        weekly: None,
    }
}

pub(crate) fn add_account(
    name: Option<String>,
    credential_input: MetaCredentialInput,
) -> Result<MetaAccount, String> {
    let _guard = lock_registry()?;
    let mut registry = read_registry()?;
    let id = uuid::Uuid::new_v4().to_string();
    let (credential_source, environment_name, credential) = match credential_input {
        MetaCredentialInput::Environment { variable_name } => {
            let variable_name =
                variable_name.unwrap_or_else(|| DEFAULT_ENVIRONMENT_NAME.to_owned());
            validate_environment_name(&variable_name)?;
            let credential = crate::shell_env::var(&variable_name)
                .ok_or_else(|| format!("Environment variable {variable_name} is unavailable."))?;
            (
                MetaCredentialSource::Environment,
                Some(variable_name),
                credential,
            )
        }
        MetaCredentialInput::Pasted { credential } => {
            if credential.trim().is_empty() || credential.contains(['\r', '\n']) {
                return Err("Enter a valid Meta key.".into());
            }
            (MetaCredentialSource::SecretService, None, credential)
        }
    };
    let api = HttpMetaApi::new()?;
    api.validate_api_key(&credential)?;
    let safe_name = sanitize_label(name, &credential);
    let name = safe_name
        .or_else(|| environment_name.clone())
        .unwrap_or_else(|| "Meta".to_owned());
    let account = StoredAccount {
        id: id.clone(),
        name,
        credential_source,
        environment_name,
        email: None,
        status: MetaAccountStatus::Ready,
    };
    let mut secret_stored = false;
    if account.credential_source == MetaCredentialSource::SecretService {
        store_secret(&id, &credential)?;
        secret_stored = true;
    }
    registry.accounts.push(account.clone());
    if let Err(error) = write_registry(&registry) {
        if secret_stored {
            discard_secret(&id);
        }
        return Err(error);
    }
    save_session(
        &id,
        SessionAccount {
            usage: Some(payg_usage()),
            stale: false,
            ..SessionAccount::default()
        },
    )?;
    let session = session_cache()
        .lock()
        .map_err(|_| "Meta account data is unavailable.".to_owned())?;
    Ok(view_account(account, session.get(&id)))
}

fn fetch_oauth_usage(api: &HttpMetaApi, access_token: &str) -> Result<MetaUsageSnapshot, String> {
    let (_key, usage) = api.mint_key(access_token)?;
    Ok(usage)
}

pub(crate) fn refresh_account(
    state: &MetaAccountsState,
    account_id: &str,
) -> Result<MetaAccount, String> {
    let (account, previous) = {
        let _guard = lock_registry()?;
        let registry = read_registry()?;
        (
            get_account(&registry, account_id)?,
            previous_session(account_id),
        )
    };
    let fail = |message: String| -> Result<MetaAccount, String> {
        let stale = previous.usage.is_some();
        let _ = save_session(
            account_id,
            SessionAccount {
                usage: previous.usage.clone(),
                stale,
                error: Some(message.clone()),
            },
        );
        let mut account = account.clone();
        if message.contains("rejected") || message.contains("sign-in") {
            account.status = MetaAccountStatus::LoginRequired;
        }
        Ok(MetaAccount {
            id: account.id,
            name: account.name,
            credential_source: account.credential_source,
            status: account.status,
            email: account.email,
            usage: previous.usage.clone(),
            stale,
            error: Some(message),
        })
    };

    let credential = match credential_for(&account) {
        Ok(credential) => credential,
        Err(message) => return fail(message),
    };
    let api = match HttpMetaApi::new() {
        Ok(api) => api,
        Err(message) => return fail(message),
    };

    match account.credential_source {
        MetaCredentialSource::OAuth => {
            {
                let mut inner = match state.inner.lock() {
                    Ok(inner) => inner,
                    Err(_) => return fail("Meta account data is unavailable.".into()),
                };
                if let Some(last) = inner.last_key_call.get(account_id)
                    && last.elapsed() < MIN_KEY_CALL_INTERVAL
                {
                    let message = inner
                        .last_key_error
                        .get(account_id)
                        .cloned()
                        .unwrap_or_else(|| "Meta usage was refreshed recently.".to_owned());
                    drop(inner);
                    return fail(message);
                }
                inner
                    .last_key_call
                    .insert(account_id.to_owned(), Instant::now());
            }
            match fetch_oauth_usage(&api, &credential) {
                Ok(usage) => {
                    let email = usage.email.clone();
                    let _ = save_session(
                        account_id,
                        SessionAccount {
                            usage: Some(usage),
                            stale: false,
                            ..SessionAccount::default()
                        },
                    );
                    let _guard = lock_registry()?;
                    let mut registry = read_registry()?;
                    if let Some(stored) = registry
                        .accounts
                        .iter_mut()
                        .find(|item| item.id == account_id)
                    {
                        stored.email = email;
                        stored.status = MetaAccountStatus::Ready;
                        let _ = write_registry(&registry);
                    }
                    list_accounts()?
                        .into_iter()
                        .find(|item| item.id == account_id)
                        .ok_or_else(|| "Meta account was not found.".to_owned())
                }
                Err(message) => {
                    {
                        let mut inner = match state.inner.lock() {
                            Ok(inner) => inner,
                            Err(_) => return fail(message),
                        };
                        inner
                            .last_key_error
                            .insert(account_id.to_owned(), message.clone());
                    }
                    fail(message)
                }
            }
        }
        MetaCredentialSource::Environment | MetaCredentialSource::SecretService => {
            match api.validate_api_key(&credential) {
                Ok(()) => {
                    let usage = previous
                        .usage
                        .clone()
                        .filter(|usage| usage.billing_kind == "payAsYouGo")
                        .unwrap_or_else(payg_usage);
                    let _ = save_session(
                        account_id,
                        SessionAccount {
                            usage: Some(usage),
                            stale: false,
                            ..SessionAccount::default()
                        },
                    );
                    list_accounts()?
                        .into_iter()
                        .find(|item| item.id == account_id)
                        .ok_or_else(|| "Meta account was not found.".to_owned())
                }
                Err(message) => fail(message),
            }
        }
    }
}

pub(crate) fn remove_account(account_id: &str) -> Result<(), String> {
    let _guard = lock_registry()?;
    let mut registry = read_registry()?;
    let Some(position) = registry
        .accounts
        .iter()
        .position(|account| account.id == account_id)
    else {
        return Err("Meta account was not found.".into());
    };
    let account = registry.accounts[position].clone();
    if account.credential_source != MetaCredentialSource::Environment {
        remove_secret(account_id)?;
    }
    registry.accounts.remove(position);
    write_registry(&registry)?;
    if let Ok(mut cache) = session_cache().lock() {
        cache.remove(account_id);
    }
    Ok(())
}

impl MetaAccountsState {
    pub fn start_login(&self) -> Result<MetaLoginAttempt, String> {
        let api = HttpMetaApi::new()?;
        let (device_code, user_code, verification_url, interval_secs, expires_in) =
            api.start_device_flow()?;
        if let Err(error) = open_browser(&verification_url) {
            let _ = error;
        }
        let attempt_id = uuid::Uuid::new_v4().to_string();
        let mut attempt = DeviceAttempt {
            device_code,
            interval_secs,
            deadline: Instant::now() + Duration::from_secs(expires_in),
            next_poll: Instant::now(),
        };
        {
            let _guard = ATTEMPTS_LOCK
                .lock()
                .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?;
            let mut inner = self
                .inner
                .lock()
                .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?;
            inner.attempts.insert(
                attempt_id.clone(),
                std::mem::replace(
                    &mut attempt,
                    DeviceAttempt {
                        device_code: String::new(),
                        interval_secs: 5,
                        deadline: Instant::now(),
                        next_poll: Instant::now(),
                    },
                ),
            );
        }
        Ok(MetaLoginAttempt {
            attempt_id,
            user_code,
            verification_url,
        })
    }

    pub fn complete_login(&self, attempt_id: &str) -> Result<MetaLoginCompletion, String> {
        let (device_code, _interval_secs, deadline, next_poll) = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?;
            let Some(attempt) = inner.attempts.get(attempt_id) else {
                return Ok(MetaLoginCompletion::Failed {
                    message: "This sign-in attempt has expired. Start again to retry.".into(),
                });
            };
            (
                attempt.device_code.clone(),
                attempt.interval_secs,
                attempt.deadline,
                attempt.next_poll,
            )
        };
        if Instant::now() > deadline {
            self.drop_attempt(attempt_id);
            return Ok(MetaLoginCompletion::Failed {
                message: "Sign-in expired. Start again to retry.".into(),
            });
        }
        if Instant::now() < next_poll {
            return Ok(MetaLoginCompletion::Pending);
        }

        let api = HttpMetaApi::new()?;
        match api.poll_device_token(&device_code)? {
            DevicePoll::Pending { slow_down } => {
                let mut inner = self
                    .inner
                    .lock()
                    .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?;
                if let Some(attempt) = inner.attempts.get_mut(attempt_id) {
                    let wait = if slow_down {
                        attempt.interval_secs += 5;
                        Duration::from_secs(attempt.interval_secs)
                    } else {
                        Duration::from_secs(attempt.interval_secs.max(1))
                    };
                    attempt.next_poll = Instant::now() + wait;
                }
                Ok(MetaLoginCompletion::Pending)
            }
            DevicePoll::Failed { message } => {
                self.drop_attempt(attempt_id);
                Ok(MetaLoginCompletion::Failed { message })
            }
            DevicePoll::Approved { access_token } => {
                self.drop_attempt(attempt_id);
                let (_minted_key, usage) = match api.mint_key(&access_token) {
                    Ok(pair) => pair,
                    Err(message) => {
                        return Ok(MetaLoginCompletion::Failed { message });
                    }
                };
                let email = usage.email.clone();
                let id = uuid::Uuid::new_v4().to_string();
                let secret = access_token.clone();
                let _guard = lock_registry()?;
                let mut registry = read_registry()?;
                let name = email
                    .clone()
                    .filter(|value| sanitize_label(Some(value.clone()), &access_token).is_some())
                    .unwrap_or_else(|| "Meta".to_owned());
                let account = StoredAccount {
                    id: id.clone(),
                    name,
                    credential_source: MetaCredentialSource::OAuth,
                    environment_name: None,
                    email: email.clone(),
                    status: MetaAccountStatus::Ready,
                };
                store_secret(&id, &secret)?;
                registry.accounts.push(account.clone());
                if let Err(error) = write_registry(&registry) {
                    discard_secret(&id);
                    return Err(error);
                }
                save_session(
                    &id,
                    SessionAccount {
                        usage: Some(usage),
                        stale: false,
                        ..SessionAccount::default()
                    },
                )?;
                let session = session_cache()
                    .lock()
                    .map_err(|_| "Meta account data is unavailable.".to_owned())?;
                Ok(MetaLoginCompletion::Completed {
                    account: Box::new(view_account(account, session.get(&id))),
                })
            }
        }
    }

    pub fn cancel_login(&self, attempt_id: &str) -> Result<(), String> {
        self.drop_attempt(attempt_id);
        Ok(())
    }

    fn drop_attempt(&self, attempt_id: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.attempts.remove(attempt_id);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn verification_url_is_limited_to_meta_oauth_host() {
        assert!(validate_verification_url("https://auth.meta.com/device?code=ABCD-1234").is_ok());
        assert!(validate_verification_url("http://auth.meta.com/device").is_err());
        assert!(validate_verification_url("https://example.com/device").is_err());
        assert!(validate_verification_url("https://auth.meta.com.evil.com/device").is_err());
        assert!(validate_verification_url("https://user@auth.meta.com/device").is_err());
    }

    #[test]
    fn environment_references_are_limited_to_meta_names() {
        assert!(validate_environment_name("META_API_KEY").is_ok());
        assert!(validate_environment_name("MODEL_API_KEY").is_ok());
        assert!(validate_environment_name("PLATON_LLM_KEY").is_err());
        assert!(validate_environment_name("META_").is_err());
        assert!(validate_environment_name("META_KEY-1").is_err());
    }

    #[test]
    fn mint_response_parses_subscription_windows() {
        let value = json!({
            "api_key": "LLM|example",
            "user_email": "person@example.com",
            "subs_tier_name": "Muse Code Power Usage",
            "is_subs_active": true,
            "subs_usage": {
                "window": {"used_percent": 12, "resets_at": 1788431188, "window_duration_mins": 300},
                "weekly": {"used_percent": 34.5, "resets_at": 1788739200}
            }
        });
        let mint = parse_mint_response(&value).unwrap();
        assert_eq!(mint.email.as_deref(), Some("person@example.com"));
        assert_eq!(mint.plan.as_deref(), Some("Power Usage"));
        assert!(mint.subscription_active);
        let five_hour = mint.five_hour.expect("five hour window");
        assert_eq!(five_hour.used_percent, Some(12.0));
        assert_eq!(five_hour.window_duration_mins, Some(300.0));
        assert!(five_hour.reset_at.is_some());
        let weekly = mint.weekly.expect("weekly window");
        assert_eq!(weekly.used_percent, Some(34.5));
    }

    #[test]
    fn mint_response_tolerates_missing_subscription_usage() {
        let value = json!({
            "api_key": "LLM|example",
            "user_email": "person@example.com",
            "subs_tier_name": "Muse Code Power Usage",
            "is_subs_active": true
        });
        let mint = parse_mint_response(&value).unwrap();
        assert!(mint.subscription_active);
        assert!(mint.five_hour.is_none());
        assert!(mint.weekly.is_none());
    }

    #[test]
    fn mint_response_rejects_incompatible_payload() {
        assert!(parse_mint_response(&json!({"unexpected": true})).is_err());
    }
}
