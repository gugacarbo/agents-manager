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
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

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

mod add;
mod env;
mod login;
mod refresh;
use env::MetaEnv;

pub(crate) fn add_account(
    name: Option<String>,
    credential_input: MetaCredentialInput,
) -> Result<MetaAccount, String> {
    let api = HttpMetaApi::new()?;
    add::add_with(&MetaEnv::production(&api)?, name, credential_input)
}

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
    crate::open_url::open_external_url(url)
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
    #[serde(default)]
    oauth_expires_at: Option<String>,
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
    last_key_success: HashMap<String, Instant>,
    sign_in_generations: HashMap<String, u64>,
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
    let mut seconds = parse_number(value)?;
    // Values above the seconds ceiling (year 2100) are epoch milliseconds:
    // normalize instead of silently discarding the reset instant.
    if seconds > 4_102_444_800.0 {
        seconds /= 1000.0;
    }
    if seconds <= 0.0 || seconds > 4_102_444_800.0 {
        return None;
    }
    chrono::DateTime::from_timestamp(seconds as i64, 0).map(|dt| dt.to_rfc3339())
}

/// Minimum shape of a 2xx `GET /v1/models` body: a JSON object whose `data`
/// field is the model list. Anything else (proxy/error page parsed as JSON,
/// empty body) must not validate the key.
fn models_response_acceptable(value: &Value) -> bool {
    value.get("data").is_some_and(Value::is_array)
}

fn parse_quota_window(value: Option<&Value>) -> Option<MetaQuotaWindow> {
    let value = value?;
    let used_percent = parse_number(
        value
            .get("used_percent")
            .or_else(|| value.get("percentUsed")),
    )?;
    Some(MetaQuotaWindow {
        used_percent: Some(used_percent.clamp(0.0, 100.0)),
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
    fn refresh_access_token(&self, refresh_token: &str) -> Result<DevicePoll, String>;
    fn mint_key(&self, access_token: &str) -> Result<(String, MetaUsageSnapshot), String>;
}

enum DevicePoll {
    Pending {
        slow_down: bool,
    },
    Approved {
        access_token: String,
        refresh_token: Option<String>,
        expires_in: Option<u64>,
    },
    Failed {
        message: String,
    },
}

fn parse_device_poll(status: reqwest::StatusCode, value: &Value) -> Result<DevicePoll, String> {
    // Transient server/throttle responses are not terminal sign-in failures.
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        return Ok(DevicePoll::Pending { slow_down: true });
    }
    let error = parse_text(value.get("error"));
    match error.as_deref() {
        None => {
            let access_token = parse_text(value.get("access_token"))
                .ok_or_else(|| "Meta returned an incompatible sign-in response.".to_owned())?;
            Ok(DevicePoll::Approved {
                access_token,
                refresh_token: parse_text(value.get("refresh_token")),
                expires_in: parse_number(value.get("expires_in"))
                    .filter(|secs| *secs > 0.0)
                    .map(|secs| secs as u64),
            })
        }
        Some("authorization_pending") => Ok(DevicePoll::Pending { slow_down: false }),
        Some("slow_down") => Ok(DevicePoll::Pending { slow_down: true }),
        Some("access_denied") => Ok(DevicePoll::Failed {
            message: "Sign-in was denied. Start again to retry.".into(),
        }),
        Some("expired_token") => Ok(DevicePoll::Failed {
            message: "Sign-in expired. Start again to retry.".into(),
        }),
        Some("invalid_grant") => Ok(DevicePoll::Failed {
            message: "Meta rejected this sign-in. Start sign-in again.".into(),
        }),
        Some(_) => Ok(DevicePoll::Failed {
            message: "Sign-in could not be completed. Start again to retry.".into(),
        }),
    }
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
        let (status, body) = self.get_json(&format!("{API_ORIGIN}{MODELS_PATH}"), credential)?;
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err("Meta rejected this key. Check the key and try again.".into());
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err("Meta is rate limiting this key. Try again later.".into());
        }
        if status == reqwest::StatusCode::PAYMENT_REQUIRED {
            return Err("Meta billing needs attention for this key.".into());
        }
        if !status.is_success() {
            return Err("Meta could not verify this key. Try again later.".into());
        }
        if !models_response_acceptable(&body) {
            return Err("Meta returned an incompatible response for this key.".into());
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
        let (status, value) = self.post_form(
            &format!("{AUTH_ORIGIN}{DEVICE_TOKEN_PATH}"),
            &[
                ("grant_type", DEVICE_CODE_GRANT),
                ("client_id", CLIENT_ID),
                ("device_code", device_code),
            ],
        )?;
        parse_device_poll(status, &value)
    }

    fn refresh_access_token(&self, refresh_token: &str) -> Result<DevicePoll, String> {
        let (status, value) = self.post_form(
            &format!("{AUTH_ORIGIN}{DEVICE_TOKEN_PATH}"),
            &[
                ("grant_type", "refresh_token"),
                ("client_id", CLIENT_ID),
                ("refresh_token", refresh_token),
            ],
        )?;
        parse_device_poll(status, &value)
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

fn read_registry_at(store: &Path) -> Result<Registry, String> {
    fs::create_dir_all(store).map_err(|_| "Could not open the Meta account store.".to_owned())?;
    set_private_permissions(store, true)?;
    let path = store.join(REGISTRY_FILE);
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "The Meta account store is unreadable.".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(_) => Err("Could not open the Meta account store.".to_owned()),
    }
}

fn write_registry_at(store: &Path, registry: &Registry) -> Result<(), String> {
    fs::create_dir_all(store).map_err(|_| "Could not save Meta accounts.".to_owned())?;
    set_private_permissions(store, true)?;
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

fn refresh_secret_key(account_id: &str) -> String {
    format!("{account_id}-refresh")
}

/// Whether a refresh failure means the credential itself was rejected
/// (HTTP 401/403 from the mint/validate endpoints), as opposed to a
/// throttle, network or billing problem. Matched on the canonical
/// rejected-key messages those endpoints produce, not loose substrings:
/// the 429 mint message mentions "sign-in" but is not a login failure.
fn is_login_required_error(message: &str) -> bool {
    message.starts_with("Meta rejected")
}

fn oauth_expiry(expires_in: Option<u64>) -> Option<String> {
    expires_in.map(|secs| {
        (chrono::Utc::now()
            + chrono::Duration::from_std(Duration::from_secs(secs)).unwrap_or_default())
        .to_rfc3339()
    })
}

fn oauth_token_expired(account: &StoredAccount) -> bool {
    let Some(expiry) = account.oauth_expires_at.as_deref() else {
        return false;
    };
    let Ok(expiry) = chrono::DateTime::parse_from_rfc3339(expiry) else {
        return false;
    };
    chrono::Utc::now() >= expiry.with_timezone(&chrono::Utc)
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
    let api = HttpMetaApi::new()?;
    MetaEnv::production(&api)?.list()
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

pub(crate) fn refresh_account(
    state: &MetaAccountsState,
    account_id: &str,
) -> Result<MetaAccount, String> {
    refresh::refresh_account_inner(state, account_id, false)
}

/// Refreshes one account; `force` bypasses the automatic freshness window.
pub(crate) fn refresh_account_forced(
    state: &MetaAccountsState,
    account_id: &str,
) -> Result<MetaAccount, String> {
    refresh::refresh_account_inner(state, account_id, true)
}

pub(crate) fn remove_account(account_id: &str) -> Result<(), String> {
    let api = HttpMetaApi::new()?;
    let env = MetaEnv::production(&api)?;
    // Registry first, secret second (inverse of registration): if writing
    // the registry fails, the secret is still stored and the account intact.
    let account = env.update(|registry| {
        let position = registry
            .accounts
            .iter()
            .position(|account| account.id == account_id)
            .ok_or_else(|| "Meta account was not found.".to_owned())?;
        Ok(registry.accounts.remove(position))
    })?;
    if account.credential_source != MetaCredentialSource::Environment {
        env.secrets.remove(account_id)?;
    }
    let _ = env.secrets.remove(&refresh_secret_key(account_id));
    if let Ok(mut cache) = session_cache().lock() {
        cache.remove(account_id);
    }
    crate::quota_freshness::invalidate(&format!("meta:{account_id}"));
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
        let env = MetaEnv::production(&api)?;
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
            DevicePoll::Approved {
                access_token,
                refresh_token,
                expires_in,
            } => self.commit_login(&env, attempt_id, access_token, refresh_token, expires_in),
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
mod tests;
