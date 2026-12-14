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

fn lookup_secret(account_id: &str) -> Result<String, String> {
    crate::secret_store::lookup(SECRET_APPLICATION, account_id)
}

fn store_secret(account_id: &str, secret: &str) -> Result<(), String> {
    crate::secret_store::store(SECRET_APPLICATION, account_id, "Meta API key", secret)
}

fn remove_secret(account_id: &str) -> Result<(), String> {
    crate::secret_store::remove(SECRET_APPLICATION, account_id)
}

fn discard_secret(account_id: &str) {
    let _ = remove_secret(account_id);
}

fn refresh_secret_key(account_id: &str) -> String {
    format!("{account_id}-refresh")
}

fn store_refresh_secret(account_id: &str, secret: &str) -> Result<(), String> {
    crate::secret_store::store(
        SECRET_APPLICATION,
        &refresh_secret_key(account_id),
        "Meta refresh token",
        secret,
    )
}

fn lookup_refresh_secret(account_id: &str) -> Option<String> {
    crate::secret_store::lookup_optional(SECRET_APPLICATION, &refresh_secret_key(account_id))
        .ok()
        .flatten()
}

/// Whether a refresh failure means the credential itself was rejected
/// (HTTP 401/403 from the mint/validate endpoints), as opposed to a
/// throttle, network or billing problem. Matched on the canonical
/// rejected-key messages those endpoints produce, not loose substrings:
/// the 429 mint message mentions "sign-in" but is not a login failure.
fn is_login_required_error(message: &str) -> bool {
    message.starts_with("Meta rejected")
}

/// Persists an account status so list/tray views agree after a refresh
/// failure (or success) instead of showing the stale stored status.
fn persist_status(account_id: &str, status: MetaAccountStatus) {
    let _guard = match lock_registry() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    let Ok(mut registry) = read_registry() else {
        return;
    };
    if let Some(stored) = registry
        .accounts
        .iter_mut()
        .find(|item| item.id == account_id)
    {
        stored.status = status;
        let _ = write_registry(&registry);
    }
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
            (
                MetaCredentialSource::SecretService,
                None,
                credential.trim().to_owned(),
            )
        }
    };
    let api = HttpMetaApi::new()?;
    api.validate_api_key(&credential)?;
    // Re-adding the same env var/key reuses the existing registration
    // instead of creating duplicates with independent caches.
    if let Some(existing) = registry.accounts.iter().find(|saved| {
        match (&saved.credential_source, &credential_source) {
            (MetaCredentialSource::Environment, MetaCredentialSource::Environment) => {
                saved.environment_name == environment_name
            }
            (MetaCredentialSource::SecretService, MetaCredentialSource::SecretService) => {
                lookup_secret(&saved.id).is_ok_and(|secret| secret.trim() == credential.trim())
            }
            _ => false,
        }
    }) {
        let existing = existing.clone();
        let existing_id = existing.id.clone();
        let session = session_cache()
            .lock()
            .map_err(|_| "Meta account data is unavailable.".to_owned())?;
        return Ok(view_account(existing, session.get(&existing_id)));
    }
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
        oauth_expires_at: None,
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
    refresh_account_inner(state, account_id, false)
}

/// Refreshes one account; `force` bypasses the automatic freshness window.
pub(crate) fn refresh_account_forced(
    state: &MetaAccountsState,
    account_id: &str,
) -> Result<MetaAccount, String> {
    refresh_account_inner(state, account_id, true)
}

fn refresh_account_inner(
    state: &MetaAccountsState,
    account_id: &str,
    force: bool,
) -> Result<MetaAccount, String> {
    let freshness_key = format!("meta:{account_id}");
    if !force && !crate::quota_freshness::claim_automatic(&freshness_key) {
        return list_accounts()?
            .into_iter()
            .find(|item| item.id == account_id)
            .ok_or_else(|| "Meta account was not found.".to_owned());
    }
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
        if is_login_required_error(&message) {
            account.status = MetaAccountStatus::LoginRequired;
            persist_status(account_id, MetaAccountStatus::LoginRequired);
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
                    // A cache hit after a successful call is not an error:
                    // return the current snapshot. Only a recorded failure
                    // is replayed as one.
                    let last_error = inner.last_key_error.get(account_id).cloned();
                    let last_success_fresh = inner
                        .last_key_success
                        .get(account_id)
                        .is_some_and(|at| at.elapsed() < MIN_KEY_CALL_INTERVAL);
                    drop(inner);
                    if last_success_fresh && last_error.is_none() {
                        return list_accounts()?
                            .into_iter()
                            .find(|item| item.id == account_id)
                            .ok_or_else(|| "Meta account was not found.".to_owned());
                    }
                    return fail(
                        last_error
                            .unwrap_or_else(|| "Meta usage was refreshed recently.".to_owned()),
                    );
                }
                inner
                    .last_key_call
                    .insert(account_id.to_owned(), Instant::now());
            }
            // Expired access token with a stored refresh token: renew it
            // first; on any failure fall back to the stored access token
            // so the mint surfaces the real error (e.g. loginRequired).
            let credential = if oauth_token_expired(&account)
                && let Some(refresh_token) = lookup_refresh_secret(account_id)
            {
                match api.refresh_access_token(&refresh_token) {
                    Ok(DevicePoll::Approved {
                        access_token,
                        refresh_token: new_refresh,
                        expires_in,
                    }) => {
                        let _ = store_secret(account_id, &access_token);
                        if let Some(new_refresh) = &new_refresh {
                            let _ = store_refresh_secret(account_id, new_refresh);
                        }
                        if let Ok(_guard) = lock_registry()
                            && let Ok(mut registry) = read_registry()
                            && let Some(stored) = registry
                                .accounts
                                .iter_mut()
                                .find(|item| item.id == account_id)
                        {
                            stored.oauth_expires_at = oauth_expiry(expires_in);
                            let _ = write_registry(&registry);
                        }
                        access_token
                    }
                    _ => credential.clone(),
                }
            } else {
                credential.clone()
            };
            match fetch_oauth_usage(&api, &credential) {
                Ok(usage) => {
                    if let Ok(mut inner) = state.inner.lock() {
                        inner.last_key_error.remove(account_id);
                        inner
                            .last_key_success
                            .insert(account_id.to_owned(), Instant::now());
                    }
                    let email = usage.email.clone();
                    let _ = save_session(
                        account_id,
                        SessionAccount {
                            usage: Some(usage),
                            stale: false,
                            ..SessionAccount::default()
                        },
                    );
                    crate::quota_freshness::record_success(&freshness_key);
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
                        inner.last_key_success.remove(account_id);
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
                    if let Ok(mut inner) = state.inner.lock() {
                        inner.last_key_error.remove(account_id);
                        inner
                            .last_key_success
                            .insert(account_id.to_owned(), Instant::now());
                    }
                    persist_status(account_id, MetaAccountStatus::Ready);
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
                    crate::quota_freshness::record_success(&freshness_key);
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
    // Registry first, secret second (inverse of registration): if writing
    // the registry fails, the secret is still stored and the account intact.
    registry.accounts.remove(position);
    write_registry(&registry)?;
    if account.credential_source != MetaCredentialSource::Environment {
        remove_secret(account_id)?;
    }
    let _ = crate::secret_store::remove(SECRET_APPLICATION, &refresh_secret_key(account_id));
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
            } => {
                // Keep the attempt registered across the mint: a cancel
                // landing during mint_key removes it, and the claim below
                // (remove-under-inner-lock, while holding the registry lock)
                // then fails, so a cancelled sign-in never creates an account.
                // Residual window: the remove below is the commit point — a
                // cancel landing after it (before store_secret/write_registry)
                // finds no attempt to drop, still answers Ok, and the account
                // is created anyway; cancel only reliably blocks pre-claim.
                let (_minted_key, usage) = match api.mint_key(&access_token) {
                    Ok(pair) => pair,
                    Err(message) => {
                        self.drop_attempt(attempt_id);
                        return Ok(MetaLoginCompletion::Failed { message });
                    }
                };
                let email = usage.email.clone();
                let oauth_expires_at = oauth_expiry(expires_in);
                let id = uuid::Uuid::new_v4().to_string();
                let secret = access_token.clone();
                let _guard = lock_registry()?;
                let mut registry = read_registry()?;
                {
                    let mut inner = self
                        .inner
                        .lock()
                        .map_err(|_| "Meta sign-in service is unavailable.".to_owned())?;
                    if inner.attempts.remove(attempt_id).is_none() {
                        return Ok(MetaLoginCompletion::Failed {
                            message: "Sign-in was cancelled. Start again to retry.".into(),
                        });
                    }
                }
                // Signing in again with the same Meta account reuses its
                // registration (refreshing secret/expiry/status) instead of
                // creating a duplicate.
                let existing_position = registry.accounts.iter().position(|saved| {
                    saved.credential_source == MetaCredentialSource::OAuth
                        && email.is_some()
                        && saved.email.as_deref().is_some_and(|saved_email| {
                            saved_email.eq_ignore_ascii_case(email.as_deref().unwrap_or(""))
                        })
                });
                if let Some(position) = existing_position {
                    let existing_id = registry.accounts[position].id.clone();
                    store_secret(&existing_id, &secret)?;
                    if let Some(refresh) = refresh_token.as_deref() {
                        store_refresh_secret(&existing_id, refresh)?;
                    }
                    let existing = &mut registry.accounts[position];
                    existing.status = MetaAccountStatus::Ready;
                    existing.oauth_expires_at = oauth_expires_at.clone();
                    let account = existing.clone();
                    write_registry(&registry)?;
                    save_session(
                        &existing_id,
                        SessionAccount {
                            usage: Some(usage),
                            stale: false,
                            ..SessionAccount::default()
                        },
                    )?;
                    let session = session_cache()
                        .lock()
                        .map_err(|_| "Meta account data is unavailable.".to_owned())?;
                    return Ok(MetaLoginCompletion::Completed {
                        account: Box::new(view_account(account, session.get(&existing_id))),
                    });
                }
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
                    oauth_expires_at: oauth_expires_at.clone(),
                };
                store_secret(&id, &secret)?;
                if let Some(refresh) = refresh_token.as_deref() {
                    store_refresh_secret(&id, refresh)?;
                }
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
    fn quota_window_percent_is_clamped_to_0_100() {
        let over = parse_quota_window(Some(&json!({"used_percent": 150}))).expect("window");
        assert_eq!(over.used_percent, Some(100.0));
        let under = parse_quota_window(Some(&json!({"percentUsed": -5}))).expect("window");
        assert_eq!(under.used_percent, Some(0.0));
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
    fn login_required_classification_ignores_rate_limit_sign_in_messages() {
        assert!(is_login_required_error(
            "Meta rejected this key. Check the key and try again."
        ));
        assert!(is_login_required_error(
            "Meta rejected this sign-in. Start sign-in again."
        ));
        assert!(!is_login_required_error(
            "Meta is rate limiting sign-in checks. Try again later."
        ));
        assert!(!is_login_required_error(
            "Meta is rate limiting this key. Try again later."
        ));
    }

    #[test]
    fn device_poll_treats_throttle_and_5xx_as_pending_and_captures_refresh() {
        let throttled = parse_device_poll(
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            &json!({"error": "slow_down"}),
        )
        .expect("poll parses");
        assert!(matches!(throttled, DevicePoll::Pending { slow_down: true }));

        let approved = parse_device_poll(
            reqwest::StatusCode::OK,
            &json!({"access_token": "tok", "refresh_token": "ref", "expires_in": 3600}),
        )
        .expect("poll parses");
        match approved {
            DevicePoll::Approved {
                refresh_token,
                expires_in,
                ..
            } => {
                assert_eq!(refresh_token.as_deref(), Some("ref"));
                assert_eq!(expires_in, Some(3600));
            }
            _ => panic!("expected Approved"),
        }
    }

    #[test]
    fn resets_at_in_milliseconds_is_normalized_instead_of_dropped() {
        let window = parse_quota_window(Some(&json!({
            "used_percent": 10,
            "resets_at": 1_788_431_188_000u64
        })))
        .expect("window");
        assert_eq!(
            window.reset_at.as_deref(),
            Some("2026-09-03T10:26:28+00:00")
        );
        // Seconds keep working, and absurd values still become None.
        let seconds = parse_quota_window(Some(&json!({
            "used_percent": 10,
            "resets_at": 1_788_431_188u64
        })))
        .expect("window");
        assert_eq!(seconds.reset_at, window.reset_at);
        let absurd = parse_quota_window(Some(&json!({
            "used_percent": 10,
            "resets_at": 9_999_999_999_999_999u64
        })))
        .expect("window");
        assert_eq!(absurd.reset_at, None);
    }

    #[test]
    fn models_response_requires_a_data_array_shape() {
        assert!(models_response_acceptable(
            &json!({"object": "list", "data": [{"id": "muse"}]})
        ));
        assert!(!models_response_acceptable(&json!({"object": "list"})));
        assert!(!models_response_acceptable(&json!({"data": "muse"})));
        assert!(!models_response_acceptable(&Value::Null));
    }

    #[test]
    fn mint_response_rejects_incompatible_payload() {
        assert!(parse_mint_response(&json!({"unexpected": true})).is_err());
    }
}
