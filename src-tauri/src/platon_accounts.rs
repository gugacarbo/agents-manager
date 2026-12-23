//! Local Platon coding plan credentials and normalized quota/rate-limit snapshots.
//! Secrets are resolved only for the fixed HTTPS API host and never cross IPC or disk.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::Duration,
};

use agents_manager_claude_accounts::quota_icon::QuotaIconPlan;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

const API_ORIGIN: &str = "https://inference.platoncloud.com";
const MAX_RESPONSE_BYTES: u64 = 1024 * 1024;
const DEFAULT_ENVIRONMENT_NAME: &str = "PLATON_LLM_KEY";
const SECRET_APPLICATION: &str = "agents-manager-platon";
const REGISTRY_FILE: &str = "accounts.json";
static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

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

/// Trims a pasted credential and rejects internal whitespace/control chars.
fn normalize_credential(credential: &str) -> Result<String, String> {
    let trimmed = credential.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err("Enter a valid Platon key.".to_owned());
    }
    Ok(trimmed.to_owned())
}

/// Environment credentials follow the same rule, but an env var holding only
/// spaces counts as unavailable (handled by the caller), not a rejected key.
fn usable_env_credential(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn sanitize_label(label: Option<String>, credential: &str) -> Option<String> {
    label.map(|label| label.trim().to_owned()).filter(|label| {
        !label.is_empty() && !label.contains(credential) && label.chars().count() <= 120
    })
}

fn credential_for(account: &StoredAccount) -> Result<String, String> {
    match account.credential_source {
        PlatonCredentialSource::Environment => {
            let name = account
                .environment_name
                .as_deref()
                .unwrap_or(DEFAULT_ENVIRONMENT_NAME);
            validate_environment_name(name)?;
            crate::shell_env::var(name)
                .and_then(|value| usable_env_credential(&value))
                .ok_or_else(|| {
                    format!(
                        "Environment variable {name} is unavailable. Set it and refresh this account."
                    )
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

/// Reads the persisted tray-icons config to resolve the shared gauge thresholds.
fn platon_gauge_thresholds() -> agents_manager_claude_accounts::quota_icon::QuotaThresholds {
    let config = crate::tray_accounts::tray_icons_config_path()
        .map(|path| crate::tray_accounts::load_tray_icons_config_from(&path));
    crate::tray_accounts::gauge_thresholds_for(config.as_ref(), "platon")
}

mod api;
mod quota_icon;
mod storage;
mod types;
mod usage_parse;
use api::*;
pub(crate) use storage::private_store;
use storage::*;
pub use types::{
    PlatonAccount, PlatonAccountStatus, PlatonBudgetWindow, PlatonCredentialInput,
    PlatonCredentialSource, PlatonPaygBalance, PlatonPoolEntry, PlatonPools,
    PlatonRateLimitSnapshot, PlatonRateLimitValues, PlatonUsageSnapshot,
};
use types::{Registry, SessionAccount, StoredAccount};
#[cfg(test)]
use usage_parse::parse_usage_snapshot;

fn view_account(account: StoredAccount, session: Option<&SessionAccount>) -> PlatonAccount {
    let mut result = PlatonAccount::from(account);
    if let Some(session) = session {
        result.usage = session.usage.clone();
        result.quota_icon =
            quota_icon::from_usage(result.usage.as_ref(), platon_gauge_thresholds());
        result.rate_limits = session.rate_limits.clone();
        result.stale = session.stale;
        result.error = session.error.clone();
        if result.usage.as_ref().and_then(|usage| usage.blocked) == Some(true) {
            result.status = PlatonAccountStatus::Unavailable;
        }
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
    // Revalidate existence immediately before inserting, holding the
    // registry lock across the cache insert (same lock order as
    // list_accounts): an interleaved removal either lands first (and this
    // fails with not-found) or waits for the insert and then evicts the
    // cache entry itself — never an orphaned session.
    let _guard = lock_registry()?;
    let registry = read_registry()?;
    get_account(&registry, id)?;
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
    // Credential resolution and the usage fetch run without the registry
    // lock; it is only taken for the final secret-compensated write.
    let id = uuid::Uuid::new_v4().to_string();
    let (credential_source, environment_name, credential) = match credential_input {
        PlatonCredentialInput::Environment { variable_name } => {
            let variable_name =
                variable_name.unwrap_or_else(|| DEFAULT_ENVIRONMENT_NAME.to_owned());
            validate_environment_name(&variable_name)?;
            let credential = crate::shell_env::var(&variable_name)
                .and_then(|value| usable_env_credential(&value))
                .ok_or_else(|| format!("Environment variable {variable_name} is unavailable."))?;
            (
                PlatonCredentialSource::Environment,
                Some(variable_name),
                credential,
            )
        }
        PlatonCredentialInput::Pasted { credential } => {
            let credential = normalize_credential(&credential)?;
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
        status: if usage.blocked == Some(true) {
            PlatonAccountStatus::Unavailable
        } else {
            PlatonAccountStatus::Ready
        },
    };
    let mut secret_stored = false;
    if account.credential_source == PlatonCredentialSource::SecretService {
        store_secret(&id, &credential)?;
        secret_stored = true;
    }
    let write_result = {
        let _guard = lock_registry()?;
        let mut registry = read_registry()?;
        registry.accounts.push(account.clone());
        write_registry(&registry)
    };
    if let Err(error) = write_result {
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
    refresh_account_inner(account_id, false)
}

/// Refreshes one account; `force` bypasses the automatic freshness window.
pub(crate) fn refresh_account_forced(account_id: &str) -> Result<PlatonAccount, String> {
    refresh_account_inner(account_id, true)
}

fn refresh_account_inner(account_id: &str, force: bool) -> Result<PlatonAccount, String> {
    let freshness_key = format!("platon:{account_id}");
    if !force && !crate::quota_freshness::claim_automatic(&freshness_key) {
        return list_accounts()?
            .into_iter()
            .find(|item| item.id == account_id)
            .ok_or_else(|| "Platon account was not found.".to_owned());
    }
    // Short lock: resolve account + previous session, then release for the
    // credential lookup and network fetch.
    let (account, previous) = {
        let _guard = lock_registry()?;
        let registry = read_registry()?;
        let account = get_account(&registry, account_id)?;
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
        (account, previous)
    };
    let outcome = credential_for(&account)
        .and_then(|credential| HttpPlatonApi::new()?.fetch_usage(&credential));
    // Re-acquire only to persist, revalidating the account still exists.
    let guard = lock_registry()?;
    let mut registry = read_registry()?;
    let Some(saved) = registry
        .accounts
        .iter_mut()
        .find(|saved| saved.id == account_id)
    else {
        return Err("Platon account was not found.".to_owned());
    };
    let mut account = account;
    match &outcome {
        Ok(usage) => {
            saved.key_alias = usage.key_alias.clone().or_else(|| saved.key_alias.clone());
            saved.status = if usage.blocked == Some(true) {
                PlatonAccountStatus::Unavailable
            } else {
                PlatonAccountStatus::Ready
            };
            account.key_alias = saved.key_alias.clone();
            account.status = saved.status;
        }
        Err(_) => {
            saved.status = PlatonAccountStatus::Unavailable;
            account.status = PlatonAccountStatus::Unavailable;
        }
    }
    write_registry(&registry)?;
    drop(guard);
    match outcome {
        Ok(usage) => {
            save_session(
                account_id,
                SessionAccount {
                    usage: Some(usage),
                    rate_limits: previous.rate_limits,
                    stale: false,
                    error: None,
                },
            )?;
            crate::quota_freshness::record_success(&freshness_key);
        }
        Err(error) => {
            // The freshness claim was recorded before the fetch; releasing
            // it lets the next automatic refresh retry instead of silently
            // reusing this failed attempt for the rest of the window.
            crate::quota_freshness::invalidate(&freshness_key);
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
    // Resolve the credential under a short lock, then probe without it:
    // the rate-limit test performs up to three network calls.
    let account = {
        let _guard = lock_registry()?;
        let registry = read_registry()?;
        get_account(&registry, account_id)?
    };
    let credential = credential_for(&account)?;
    let api = HttpPlatonApi::new()?;
    let snapshot = sample_rate_limits_with(&api, &credential);
    // The account may have been removed while the probe ran; only record
    // the session if it still exists in the registry. The registry guard
    // stays held across the cache insert (same rule as save_session) so
    // an interleaved removal cannot slip between check and insert.
    let _guard = lock_registry()?;
    {
        let registry = read_registry()?;
        get_account(&registry, account_id)?;
    }
    let mut cache = session_cache()
        .lock()
        .map_err(|_| "Platon account data is unavailable.".to_owned())?;
    let session = cache.entry(account_id.to_owned()).or_default();
    session.rate_limits = Some(snapshot.clone());
    Ok(snapshot)
}

pub(crate) fn remove_account(account_id: &str) -> Result<(), String> {
    let account = {
        let _guard = lock_registry()?;
        let registry = read_registry()?;
        get_account(&registry, account_id)?
    };
    let secret = if account.credential_source == PlatonCredentialSource::SecretService {
        let secret = lookup_secret_optional(account_id)?;
        remove_secret(account_id)?;
        secret
    } else {
        None
    };
    let write_result = {
        let _guard = lock_registry()?;
        let mut registry = read_registry()?;
        match get_account(&registry, account_id) {
            Ok(_) => {
                registry.accounts.retain(|saved| saved.id != account_id);
                write_registry(&registry)
            }
            Err(error) => Err(error),
        }
    };
    if let Err(error) = write_result {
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
    crate::quota_freshness::invalidate(&format!("platon:{account_id}"));
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests;
