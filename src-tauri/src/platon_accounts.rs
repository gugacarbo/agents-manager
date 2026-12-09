//! Local Platon coding plan credentials and normalized quota/rate-limit snapshots.
//! Secrets are resolved only for the fixed HTTPS API host and never cross IPC or disk.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
    time::Duration,
};

use agents_manager_core::host_command::HostCommandExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

const API_ORIGIN: &str = "https://inference.platoncloud.com";
const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;
const DEFAULT_ENVIRONMENT_NAME: &str = "PLATON_LLM_KEY";
const SECRET_APPLICATION: &str = "agents-manager-platon";
const REGISTRY_FILE: &str = "accounts.json";
static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum PlatonCredentialInput {
    Environment { variable_name: Option<String> },
    Pasted { credential: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PlatonCredentialSource {
    Environment,
    SecretService,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PlatonAccountStatus {
    Ready,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonBudgetWindow {
    pub duration: Option<String>,
    pub max_budget: Option<f64>,
    pub spent: Option<f64>,
    pub pct: Option<f64>,
    pub reset_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonPoolEntry {
    pub duration: Option<String>,
    pub max_budget: Option<f64>,
    pub spent: Option<f64>,
    pub pct: Option<f64>,
    pub reset_at: Option<String>,
    pub esgotado: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonPools {
    pub modo: String,
    pub auto: Vec<PlatonPoolEntry>,
    pub nomeados: Vec<PlatonPoolEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonPaygBalance {
    pub max_budget: Option<f64>,
    pub spent: Option<f64>,
    pub restante: Option<f64>,
    pub esgotado: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonUsageSnapshot {
    pub fetched_at: String,
    pub key_alias: Option<String>,
    pub blocked: Option<bool>,
    pub total_spend: Option<f64>,
    pub credits_per_usd: Option<f64>,
    pub currency: Option<String>,
    pub regime: Option<String>,
    pub windows: Vec<PlatonBudgetWindow>,
    pub pools: Option<PlatonPools>,
    pub payg: Option<PlatonPaygBalance>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonRateLimitValues {
    pub requests_limit: Option<f64>,
    pub requests_remaining: Option<f64>,
    pub tokens_limit: Option<f64>,
    pub tokens_remaining: Option<f64>,
    pub max_parallel_requests_limit: Option<f64>,
    pub max_parallel_requests_remaining: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonRateLimitSnapshot {
    pub sampled_at: String,
    pub models_available: bool,
    pub public_free_models_available: bool,
    pub inference_attempted: bool,
    pub inference_succeeded: bool,
    pub limits: PlatonRateLimitValues,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonAccount {
    pub id: String,
    pub name: String,
    pub credential_source: PlatonCredentialSource,
    pub key_alias: Option<String>,
    pub status: PlatonAccountStatus,
    pub usage: Option<PlatonUsageSnapshot>,
    pub rate_limits: Option<PlatonRateLimitSnapshot>,
    pub stale: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAccount {
    id: String,
    name: String,
    credential_source: PlatonCredentialSource,
    #[serde(default)]
    environment_name: Option<String>,
    key_alias: Option<String>,
    status: PlatonAccountStatus,
}

impl From<StoredAccount> for PlatonAccount {
    fn from(account: StoredAccount) -> Self {
        Self {
            id: account.id,
            name: account.name,
            credential_source: account.credential_source,
            key_alias: account.key_alias,
            status: account.status,
            usage: None,
            rate_limits: None,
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
    usage: Option<PlatonUsageSnapshot>,
    rate_limits: Option<PlatonRateLimitSnapshot>,
    stale: bool,
    error: Option<String>,
}

fn session_cache() -> &'static Mutex<HashMap<String, SessionAccount>> {
    static CACHE: OnceLock<Mutex<HashMap<String, SessionAccount>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn validate_environment_name(name: &str) -> Result<(), String> {
    let suffix = name
        .strip_prefix("PLATON_")
        .ok_or("Invalid environment variable name.")?;
    if suffix.is_empty()
        || !suffix
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err("Use a Platon environment variable name such as PLATON_LLM_KEY.".into());
    }
    Ok(())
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

fn parse_bool(value: Option<&Value>) -> Option<bool> {
    value.and_then(Value::as_bool)
}

fn parse_window(value: &Value) -> PlatonBudgetWindow {
    PlatonBudgetWindow {
        duration: parse_text(value.get("duration")),
        max_budget: parse_number(value.get("max_budget")),
        spent: parse_number(value.get("spent")),
        pct: parse_number(value.get("pct")),
        reset_at: parse_text(value.get("reset_at")),
    }
}

fn parse_pool_entry(value: &Value) -> PlatonPoolEntry {
    PlatonPoolEntry {
        duration: parse_text(value.get("duration")),
        max_budget: parse_number(value.get("max_budget")),
        spent: parse_number(value.get("spent")),
        pct: parse_number(value.get("pct")),
        reset_at: parse_text(value.get("reset_at")),
        esgotado: parse_bool(value.get("esgotado")),
    }
}

fn parse_usage_snapshot(value: Value) -> Result<PlatonUsageSnapshot, String> {
    let looks_like_usage = value.is_object()
        && (value.get("key_alias").is_some_and(Value::is_string)
            || value.get("blocked").is_some_and(Value::is_boolean)
            || value.get("total_spend").is_some_and(Value::is_number)
            || value.get("credits_per_usd").is_some_and(Value::is_number)
            || value.get("currency").is_some_and(Value::is_string)
            || value.get("regime").is_some_and(Value::is_string)
            || value.get("windows").is_some_and(Value::is_array)
            || value.get("pools").is_some_and(Value::is_object)
            || value.get("saldo").is_some_and(Value::is_object));
    if !looks_like_usage {
        return Err("Platon returned an incompatible usage response.".into());
    }
    let windows = value
        .get("windows")
        .and_then(Value::as_array)
        .map(|values| values.iter().map(parse_window).collect())
        .unwrap_or_default();
    let pools = value
        .get("pools")
        .filter(|pools| pools.is_object())
        .map(|pools| PlatonPools {
            modo: parse_text(pools.get("modo")).unwrap_or_else(|| "pools".to_owned()),
            auto: pools
                .get("auto")
                .and_then(Value::as_array)
                .map(|entries| entries.iter().map(parse_pool_entry).collect())
                .unwrap_or_default(),
            nomeados: pools
                .get("nomeados")
                .and_then(Value::as_array)
                .map(|entries| entries.iter().map(parse_pool_entry).collect())
                .unwrap_or_default(),
        });
    let payg = value
        .get("saldo")
        .filter(|balance| balance.is_object())
        .map(|balance| PlatonPaygBalance {
            max_budget: parse_number(balance.get("max_budget")),
            spent: parse_number(balance.get("spent")),
            restante: parse_number(balance.get("restante")),
            esgotado: parse_bool(balance.get("esgotado")),
        });
    Ok(PlatonUsageSnapshot {
        fetched_at: now_rfc3339(),
        key_alias: parse_text(value.get("key_alias")),
        blocked: parse_bool(value.get("blocked")),
        total_spend: parse_number(value.get("total_spend")),
        credits_per_usd: parse_number(value.get("credits_per_usd")),
        currency: parse_text(value.get("currency")),
        regime: parse_text(value.get("regime")),
        windows,
        pools,
        payg,
    })
}

fn header_number(headers: &reqwest::header::HeaderMap, name: &str) -> Option<f64> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .filter(|number: &f64| number.is_finite())
}

fn parse_rate_limit_headers(headers: &reqwest::header::HeaderMap) -> PlatonRateLimitValues {
    PlatonRateLimitValues {
        requests_limit: header_number(headers, "x-ratelimit-api_key-limit-requests"),
        requests_remaining: header_number(headers, "x-ratelimit-api_key-remaining-requests"),
        tokens_limit: header_number(headers, "x-ratelimit-api_key-limit-tokens"),
        tokens_remaining: header_number(headers, "x-ratelimit-api_key-remaining-tokens"),
        max_parallel_requests_limit: header_number(
            headers,
            "x-ratelimit-api_key-limit-max_parallel_requests",
        ),
        max_parallel_requests_remaining: header_number(
            headers,
            "x-ratelimit-api_key-remaining-max_parallel_requests",
        ),
    }
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

trait PlatonApi: Send + Sync {
    fn fetch_usage(&self, credential: &str) -> Result<PlatonUsageSnapshot, String>;
}

trait RateLimitProbe {
    fn authenticated_models_available(&self, credential: &str) -> bool;
    fn public_free_model_available(&self) -> bool;
    fn infer_once(&self, credential: &str) -> (bool, PlatonRateLimitValues);
}

struct HttpPlatonApi {
    client: reqwest::blocking::Client,
}

impl HttpPlatonApi {
    fn new() -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .no_proxy()
            .user_agent(concat!("AgentsManager/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| "Could not prepare the Platon connection.".to_owned())?;
        Ok(Self { client })
    }

    fn get(
        &self,
        path: &str,
        credential: Option<&str>,
    ) -> Result<(reqwest::StatusCode, reqwest::header::HeaderMap, Vec<u8>), String> {
        let mut request = self.client.get(format!("{API_ORIGIN}{path}"));
        if let Some(credential) = credential {
            request = request.bearer_auth(credential);
        }
        let response = request.send().map_err(|_| {
            "Could not reach the Platon service. Check the connection and try again.".to_owned()
        })?;
        let status = response.status();
        let headers = response.headers().clone();
        let mut bytes = Vec::new();
        response
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Platon returned an unreadable response.".to_owned())?;
        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err("Platon returned a response that was too large.".to_owned());
        }
        Ok((status, headers, bytes))
    }

    fn authenticated_models_available(&self, credential: &str) -> bool {
        self.get("/v1/models", Some(credential))
            .ok()
            .filter(|(status, _, _)| status.is_success())
            .and_then(|(_, _, bytes)| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|value| has_auto_free_model(&value))
    }

    fn public_free_model_available(&self) -> bool {
        self.get("/api/public/models", None)
            .ok()
            .filter(|(status, _, _)| status.is_success())
            .and_then(|(_, _, bytes)| serde_json::from_slice::<Value>(&bytes).ok())
            .is_some_and(|value| public_auto_free_model_confirmed(&value))
    }
}

impl PlatonApi for HttpPlatonApi {
    fn fetch_usage(&self, credential: &str) -> Result<PlatonUsageSnapshot, String> {
        let (status, _, bytes) = self.get("/usage/api/usage", Some(credential))?;
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err("Platon rejected this key. Check the key and try again.".to_owned());
        }
        if !status.is_success() {
            return Err("Platon could not return usage for this key. Try again later.".to_owned());
        }
        let value = serde_json::from_slice(&bytes)
            .map_err(|_| "Platon returned an incompatible usage response.".to_owned())?;
        let mut usage = parse_usage_snapshot(value)?;
        usage.key_alias = sanitize_label(usage.key_alias, credential);
        Ok(usage)
    }
}

impl RateLimitProbe for HttpPlatonApi {
    fn authenticated_models_available(&self, credential: &str) -> bool {
        HttpPlatonApi::authenticated_models_available(self, credential)
    }

    fn public_free_model_available(&self) -> bool {
        HttpPlatonApi::public_free_model_available(self)
    }

    fn infer_once(&self, credential: &str) -> (bool, PlatonRateLimitValues) {
        let response = self
            .client
            .post(format!("{API_ORIGIN}/v1/chat/completions"))
            .bearer_auth(credential)
            .json(&json!({
                "model":"auto-free",
                "messages":[{"role":"user","content":"Reply OK"}],
                "max_tokens":1,
                "stream":false
            }))
            .send();
        match response {
            Ok(response) => (
                response.status().is_success(),
                parse_rate_limit_headers(response.headers()),
            ),
            Err(_) => (false, PlatonRateLimitValues::default()),
        }
    }
}

fn sample_rate_limits_with(
    probe: &impl RateLimitProbe,
    credential: &str,
) -> PlatonRateLimitSnapshot {
    let models_available = probe.authenticated_models_available(credential);
    let public_free_models_available = probe.public_free_model_available();
    let mut snapshot = PlatonRateLimitSnapshot {
        sampled_at: now_rfc3339(),
        models_available,
        public_free_models_available,
        inference_attempted: false,
        inference_succeeded: false,
        limits: PlatonRateLimitValues::default(),
    };
    if models_available && public_free_models_available {
        snapshot.inference_attempted = true;
        (snapshot.inference_succeeded, snapshot.limits) = probe.infer_once(credential);
        snapshot.sampled_at = now_rfc3339();
    }
    snapshot
}

fn has_auto_free_model(value: &Value) -> bool {
    find_model_entries(value).any(|entry| model_name(entry) == Some("auto-free"))
}

fn public_auto_free_model_confirmed(value: &Value) -> bool {
    if value.get("stale").and_then(Value::as_bool) != Some(false) {
        return false;
    }
    find_model_entries(value).any(|entry| {
        if model_name(entry) != Some("auto-free")
            || entry.get("status").and_then(Value::as_str) != Some("available")
        {
            return false;
        }
        let Some(pricing) = entry.get("pricing").and_then(Value::as_object) else {
            return false;
        };
        if pricing.get("free").and_then(Value::as_bool) != Some(true)
            || !["input", "output", "cache_read"]
                .iter()
                .all(|key| parse_number(pricing.get(*key)) == Some(0.0))
            || pricing.get("divergent").and_then(Value::as_bool) == Some(true)
        {
            return false;
        }
        pricing.iter().all(|(name, value)| {
            ["free", "unit", "divergent"].contains(&name.as_str())
                || value.as_f64().is_none_or(|amount| amount == 0.0)
        })
    })
}

fn model_name(entry: &Value) -> Option<&str> {
    entry
        .get("id")
        .or_else(|| entry.get("model"))
        .or_else(|| entry.get("name"))
        .and_then(Value::as_str)
}

fn sanitize_label(label: Option<String>, credential: &str) -> Option<String> {
    label.map(|label| label.trim().to_owned()).filter(|label| {
        !label.is_empty() && !label.contains(credential) && label.chars().count() <= 120
    })
}

fn find_model_entries(value: &Value) -> impl Iterator<Item = &Value> {
    value
        .get("data")
        .or_else(|| value.get("models"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
}

fn private_store() -> Result<PathBuf, String> {
    crate::commands::data_dir()
        .map(|path| path.join("platon-accounts"))
        .map_err(|_| "Could not locate the Platon account store.".to_owned())
}

fn set_private_permissions(path: &Path, directory: bool) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            path,
            fs::Permissions::from_mode(if directory { 0o700 } else { 0o600 }),
        )
        .map_err(|_| "Could not secure the Platon account store.".to_owned())?;
    }
    #[cfg(not(unix))]
    let _ = (path, directory);
    Ok(())
}

fn read_registry() -> Result<Registry, String> {
    let store = private_store()?;
    fs::create_dir_all(&store)
        .map_err(|_| "Could not open the Platon account store.".to_owned())?;
    set_private_permissions(&store, true)?;
    let path = store.join(REGISTRY_FILE);
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| "The Platon account store is unreadable.".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(_) => Err("Could not open the Platon account store.".to_owned()),
    }
}

fn write_registry(registry: &Registry) -> Result<(), String> {
    let store = private_store()?;
    fs::create_dir_all(&store).map_err(|_| "Could not save Platon accounts.".to_owned())?;
    set_private_permissions(&store, true)?;
    let path = store.join(REGISTRY_FILE);
    let temporary = store.join(format!("accounts-{}.tmp", uuid::Uuid::new_v4()));
    let bytes =
        serde_json::to_vec(registry).map_err(|_| "Could not save Platon accounts.".to_owned())?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|_| "Could not save Platon accounts.".to_owned())?;
    if file
        .write_all(&bytes)
        .and_then(|_| file.sync_all())
        .is_err()
    {
        let _ = fs::remove_file(&temporary);
        return Err("Could not save Platon accounts.".to_owned());
    }
    set_private_permissions(&temporary, false)?;
    fs::rename(&temporary, &path).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "Could not save Platon accounts.".to_owned()
    })?;
    Ok(())
}

fn lock_registry() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    REGISTRY_LOCK
        .lock()
        .map_err(|_| "Platon account store is unavailable.".to_owned())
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
            "--label=Platon API key",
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
        return Err("Could not store the Platon key in Linux Secret Service.".to_owned());
    };
    if stdin
        .write_all(secret.as_bytes())
        .and_then(|_| stdin.write_all(b"\n"))
        .is_err()
    {
        let _ = child.kill();
        return Err("Could not store the Platon key in Linux Secret Service.".to_owned());
    }
    drop(stdin);
    let status = child
        .wait()
        .map_err(|_| "Could not store the Platon key in Linux Secret Service.".to_owned())?;
    if !status.success() {
        return Err("Could not store the Platon key in Linux Secret Service. Unlock the keyring and try again.".to_owned());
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

fn discard_secret(account_id: &str) {
    let _ = remove_secret(account_id);
}

fn credential_for(account: &StoredAccount) -> Result<String, String> {
    match account.credential_source {
        PlatonCredentialSource::Environment => {
            let name = account
                .environment_name
                .as_deref()
                .unwrap_or(DEFAULT_ENVIRONMENT_NAME);
            validate_environment_name(name)?;
            std::env::var(name).ok().filter(|value| !value.is_empty()).ok_or_else(|| {
                format!("Environment variable {name} is unavailable. Set it and refresh this account.")
            })
        }
        PlatonCredentialSource::SecretService => lookup_secret(&account.id),
    }
}

fn get_account(registry: &Registry, account_id: &str) -> Result<StoredAccount, String> {
    registry
        .accounts
        .iter()
        .find(|account| account.id == account_id)
        .cloned()
        .ok_or_else(|| "Platon account was not found.".to_owned())
}

fn view_account(account: StoredAccount, session: Option<&SessionAccount>) -> PlatonAccount {
    let mut result = PlatonAccount::from(account);
    if let Some(session) = session {
        result.usage = session.usage.clone();
        result.rate_limits = session.rate_limits.clone();
        result.stale = session.stale;
        result.error = session.error.clone();
    }
    result
}

pub(crate) fn list_accounts() -> Result<Vec<PlatonAccount>, String> {
    let _guard = lock_registry()?;
    let registry = read_registry()?;
    let cache = session_cache()
        .lock()
        .map_err(|_| "Platon account data is unavailable.".to_owned())?;
    Ok(registry
        .accounts
        .into_iter()
        .map(|account| view_account(account.clone(), cache.get(&account.id)))
        .collect())
}

fn save_session(id: &str, session: SessionAccount) -> Result<(), String> {
    session_cache()
        .lock()
        .map_err(|_| "Platon account data is unavailable.".to_owned())?
        .insert(id.to_owned(), session);
    Ok(())
}

pub(crate) fn add_account(
    name: Option<String>,
    credential_input: PlatonCredentialInput,
) -> Result<PlatonAccount, String> {
    let _guard = lock_registry()?;
    let mut registry = read_registry()?;
    let id = uuid::Uuid::new_v4().to_string();
    let (credential_source, environment_name, credential) = match credential_input {
        PlatonCredentialInput::Environment { variable_name } => {
            let variable_name =
                variable_name.unwrap_or_else(|| DEFAULT_ENVIRONMENT_NAME.to_owned());
            validate_environment_name(&variable_name)?;
            let credential = std::env::var(&variable_name)
                .ok()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| format!("Environment variable {variable_name} is unavailable."))?;
            (
                PlatonCredentialSource::Environment,
                Some(variable_name),
                credential,
            )
        }
        PlatonCredentialInput::Pasted { credential } => {
            if credential.trim().is_empty() || credential.contains(['\r', '\n']) {
                return Err("Enter a valid Platon key.".to_owned());
            }
            (PlatonCredentialSource::SecretService, None, credential)
        }
    };
    let api = HttpPlatonApi::new()?;
    let usage = api.fetch_usage(&credential)?;
    let alias = usage.key_alias.clone();
    let safe_name = sanitize_label(name, &credential);
    let name = safe_name
        .or_else(|| environment_name.clone())
        .or(alias.clone())
        .unwrap_or_else(|| "Platon".to_owned());
    let account = StoredAccount {
        id: id.clone(),
        name,
        credential_source,
        environment_name,
        key_alias: alias,
        status: PlatonAccountStatus::Ready,
    };
    let mut secret_stored = false;
    if account.credential_source == PlatonCredentialSource::SecretService {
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
            usage: Some(usage),
            stale: false,
            ..SessionAccount::default()
        },
    )?;
    let session = session_cache()
        .lock()
        .map_err(|_| "Platon account data is unavailable.".to_owned())?;
    Ok(view_account(account, session.get(&id)))
}

pub(crate) fn refresh_account(account_id: &str) -> Result<PlatonAccount, String> {
    let _guard = lock_registry()?;
    let mut registry = read_registry()?;
    let mut account = get_account(&registry, account_id)?;
    let previous = session_cache()
        .lock()
        .map_err(|_| "Platon account data is unavailable.".to_owned())?
        .get(account_id)
        .map(|session| SessionAccount {
            usage: session.usage.clone(),
            rate_limits: session.rate_limits.clone(),
            stale: session.stale,
            error: session.error.clone(),
        })
        .unwrap_or_default();
    match credential_for(&account)
        .and_then(|credential| HttpPlatonApi::new()?.fetch_usage(&credential))
    {
        Ok(usage) => {
            account.key_alias = usage.key_alias.clone().or(account.key_alias);
            account.status = PlatonAccountStatus::Ready;
            if let Some(saved) = registry
                .accounts
                .iter_mut()
                .find(|saved| saved.id == account.id)
            {
                *saved = account.clone();
            }
            write_registry(&registry)?;
            save_session(
                account_id,
                SessionAccount {
                    usage: Some(usage),
                    rate_limits: previous.rate_limits,
                    stale: false,
                    error: None,
                },
            )?;
        }
        Err(error) => {
            account.status = PlatonAccountStatus::Unavailable;
            if let Some(saved) = registry
                .accounts
                .iter_mut()
                .find(|saved| saved.id == account.id)
            {
                saved.status = PlatonAccountStatus::Unavailable;
            }
            write_registry(&registry)?;
            save_session(
                account_id,
                SessionAccount {
                    stale: true,
                    error: Some(error),
                    ..previous
                },
            )?;
        }
    }
    let session = session_cache()
        .lock()
        .map_err(|_| "Platon account data is unavailable.".to_owned())?;
    Ok(view_account(account, session.get(account_id)))
}

pub(crate) fn test_account_rate_limits(
    account_id: &str,
) -> Result<PlatonRateLimitSnapshot, String> {
    let _guard = lock_registry()?;
    let registry = read_registry()?;
    let account = get_account(&registry, account_id)?;
    let credential = credential_for(&account)?;
    let api = HttpPlatonApi::new()?;
    let snapshot = sample_rate_limits_with(&api, &credential);
    let mut cache = session_cache()
        .lock()
        .map_err(|_| "Platon account data is unavailable.".to_owned())?;
    let session = cache.entry(account_id.to_owned()).or_default();
    session.rate_limits = Some(snapshot.clone());
    Ok(snapshot)
}

pub(crate) fn remove_account(account_id: &str) -> Result<(), String> {
    let _guard = lock_registry()?;
    let mut registry = read_registry()?;
    let account = get_account(&registry, account_id)?;
    let secret = if account.credential_source == PlatonCredentialSource::SecretService {
        let secret = lookup_secret_optional(account_id)?;
        remove_secret(account_id)?;
        secret
    } else {
        None
    };
    registry.accounts.retain(|saved| saved.id != account_id);
    if let Err(error) = write_registry(&registry) {
        if let Some(secret) = secret
            && store_secret(account_id, &secret).is_err()
        {
            return Err("Could not save the account removal, and its key could not be restored. Remove this account and add the key again.".to_owned());
        }
        return Err(error);
    }
    session_cache()
        .lock()
        .map_err(|_| "Platon account data is unavailable.".to_owned())?
        .remove(account_id);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn usage_snapshot_keeps_server_mode_budgets_and_payg_balance() {
        let value = json!({
            "key_alias": "••••abcd",
            "blocked": false,
            "total_spend": 3.5,
            "credits_per_usd": 1000,
            "currency": "USD",
            "regime": "plano",
            "windows": [{"duration":"5h", "max_budget":10, "spent":2.5, "pct":25, "reset_at":"2026-12-04T12:00:00Z"}],
            "pools": {"modo":"pools", "auto":[{"duration":"7d", "max_budget":10, "spent":2.5, "pct":25, "reset_at":"2026-12-04T12:00:00Z", "esgotado":false}], "nomeados":[]}
        });

        let usage = parse_usage_snapshot(value).expect("valid usage response");

        assert_eq!(usage.key_alias.as_deref(), Some("••••abcd"));
        assert_eq!(usage.total_spend, Some(3.5));
        assert_eq!(usage.windows.len(), 1);
        assert_eq!(usage.windows[0].duration.as_deref(), Some("5h"));
        assert_eq!(
            usage.windows[0].reset_at.as_deref(),
            Some("2026-12-04T12:00:00Z")
        );
        assert_eq!(
            usage.pools.as_ref().map(|pools| pools.modo.as_str()),
            Some("pools")
        );
        let pool = &usage.pools.as_ref().expect("pool budgets").auto[0];
        assert_eq!(pool.duration.as_deref(), Some("7d"));
        assert_eq!(pool.esgotado, Some(false));
        assert_eq!(pool.reset_at.as_deref(), Some("2026-12-04T12:00:00Z"));
        assert_eq!(usage.payg, None);
    }

    #[test]
    fn usage_snapshot_normalizes_payg_balance_and_non_renewing_saldo_window() {
        let usage = parse_usage_snapshot(json!({
            "regime":"payg", "currency":"USD",
            "windows":[{"duration":"saldo", "max_budget":20, "spent":7.75, "pct":38.75, "reset_at":null}],
            "saldo":{"max_budget":20, "spent":7.75, "restante":12.25, "esgotado":false}
        }))
        .expect("valid pay as you go response");

        assert_eq!(usage.windows.len(), 1);
        assert_eq!(usage.windows[0].duration.as_deref(), Some("saldo"));
        assert_eq!(usage.windows[0].reset_at, None);
        assert_eq!(
            usage.payg.as_ref().and_then(|payg| payg.restante),
            Some(12.25)
        );
        assert_eq!(
            usage.payg.as_ref().and_then(|payg| payg.esgotado),
            Some(false)
        );
        assert_eq!(usage.pools, None);
    }

    #[test]
    fn usage_snapshot_rejects_empty_or_non_usage_success_bodies() {
        assert!(parse_usage_snapshot(json!({})).is_err());
        assert!(parse_usage_snapshot(json!({"error":"not authenticated"})).is_err());
    }

    #[test]
    fn public_catalog_requires_available_fresh_zero_cost_auto_free() {
        let catalog = json!({
            "stale":false,
            "data":[{"id":"auto-free", "status":"available", "pricing":{
                "input":0, "output":0, "cache_read":0, "free":true,
                "unit":"per_1m_tokens", "divergent":false
            }}]
        });
        assert!(public_auto_free_model_confirmed(&catalog));
        assert!(!public_auto_free_model_confirmed(
            &json!({"stale":true,"data":[catalog["data"][0].clone()]})
        ));
        let mut unavailable = catalog.clone();
        unavailable["data"][0]["status"] = json!("unavailable");
        assert!(!public_auto_free_model_confirmed(&unavailable));
        let mut priced = catalog;
        priced["data"][0]["pricing"]["output"] = json!(0.01);
        assert!(!public_auto_free_model_confirmed(&priced));
    }

    #[test]
    fn rate_test_sends_no_inference_unless_both_access_and_free_price_are_confirmed() {
        use std::cell::Cell;

        struct Probe {
            models_available: bool,
            free_available: bool,
            inference_count: Cell<usize>,
        }
        impl RateLimitProbe for Probe {
            fn authenticated_models_available(&self, _credential: &str) -> bool {
                self.models_available
            }
            fn public_free_model_available(&self) -> bool {
                self.free_available
            }
            fn infer_once(&self, _credential: &str) -> (bool, PlatonRateLimitValues) {
                self.inference_count.set(self.inference_count.get() + 1);
                (true, PlatonRateLimitValues::default())
            }
        }

        for (models_available, free_available) in [(false, true), (true, false), (false, false)] {
            let probe = Probe {
                models_available,
                free_available,
                inference_count: Cell::new(0),
            };
            let snapshot = sample_rate_limits_with(&probe, "test-key");
            assert!(!snapshot.inference_attempted);
            assert_eq!(probe.inference_count.get(), 0);
        }
        let probe = Probe {
            models_available: true,
            free_available: true,
            inference_count: Cell::new(0),
        };
        let snapshot = sample_rate_limits_with(&probe, "test-key");
        assert!(snapshot.inference_attempted);
        assert_eq!(probe.inference_count.get(), 1);
    }

    #[test]
    fn credential_input_deserializes_camel_case_environment_reference() {
        let input: PlatonCredentialInput = serde_json::from_value(json!({
            "kind":"environment", "variableName":"PLATON_KEY_2"
        }))
        .expect("camelCase environment input");
        assert!(
            matches!(input, PlatonCredentialInput::Environment { variable_name: Some(name) } if name == "PLATON_KEY_2")
        );
    }

    #[test]
    fn server_labels_cannot_echo_the_credential() {
        assert_eq!(
            sanitize_label(Some("••••abcd".to_owned()), "secret"),
            Some("••••abcd".to_owned())
        );
        assert_eq!(sanitize_label(Some("secret".to_owned()), "secret"), None);
        assert_eq!(
            sanitize_label(Some("  label  ".to_owned()), "secret"),
            Some("label".to_owned())
        );
    }

    #[test]
    fn rate_limit_headers_keep_missing_values_unavailable() {
        let headers = reqwest::header::HeaderMap::new();
        let limits = parse_rate_limit_headers(&headers);
        assert_eq!(limits.requests_limit, None);
        assert_eq!(limits.requests_remaining, None);
        assert_eq!(limits.tokens_limit, None);
        assert_eq!(limits.tokens_remaining, None);
        assert_eq!(limits.max_parallel_requests_limit, None);
        assert_eq!(limits.max_parallel_requests_remaining, None);
    }

    #[test]
    fn environment_references_are_limited_to_platon_names() {
        assert!(validate_environment_name("PLATON_LLM_KEY").is_ok());
        assert!(validate_environment_name("PLATON_KEY_2").is_ok());
        assert!(validate_environment_name("OPENAI_API_KEY").is_err());
        assert!(validate_environment_name("PLATON_bad").is_err());
        assert!(validate_environment_name("PLATON_TOKEN;touch_file").is_err());
    }
}
