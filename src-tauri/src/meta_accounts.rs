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

use agents_manager_claude_accounts::quota_icon::QuotaIconPlan;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

use crate::account_store::StoreLocks;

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
static REGISTRY_LOCKS: StoreLocks = StoreLocks::new();
static ATTEMPTS_LOCK: Mutex<()> = Mutex::new(());

mod add;
mod api;
mod browser;
mod env;
mod login;
mod parse;
mod quota_icon;
mod refresh;
mod remove;
mod storage;
mod types;
#[cfg(test)]
use api::parse_device_poll;
use api::{DevicePoll, HttpMetaApi, MetaApi};
use browser::{open_browser, validate_verification_url};
use env::MetaEnv;
use parse::*;
use remove::remove_with;
pub(crate) use storage::private_store;
use storage::{read_registry_at, write_registry_at};
pub use types::{
    MetaAccount, MetaAccountStatus, MetaCredentialInput, MetaCredentialSource, MetaLoginAttempt,
    MetaLoginCompletion, MetaQuotaWindow, MetaUsageSnapshot,
};
use types::{Registry, SessionAccount, StoredAccount};

pub(crate) fn add_account(
    name: Option<String>,
    credential_input: MetaCredentialInput,
) -> Result<MetaAccount, String> {
    let api = HttpMetaApi::new()?;
    add::add_with(&MetaEnv::production(&api)?, name, credential_input)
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

fn sanitize_label(label: Option<String>, credential: &str) -> Option<String> {
    label.map(|label| label.trim().to_owned()).filter(|label| {
        !label.is_empty() && !label.contains(credential) && label.chars().count() <= 120
    })
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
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
    result.quota_icon = quota_icon::view_plan(result.usage.as_ref());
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
    remove_with(&env, account_id)?;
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
