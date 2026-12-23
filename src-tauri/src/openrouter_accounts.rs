//! Local OpenRouter account credentials and normalized usage snapshots.
//!
//! Both supported flows end in the same single API key: a pasted key or the
//! official OAuth PKCE flow that mints a key on the user's own account.
//! Secrets are resolved only for the fixed HTTPS OpenRouter hosts and never
//! cross IPC or disk in plaintext outside the Secret Service. Disconnecting is
//! local-only and never revokes the key remotely.

use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use agents_manager_claude_accounts::quota_icon::QuotaIconPlan;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use specta::Type;

use crate::account_store::{AccountStore, StoreLocks};
use crate::secret_store::{Keyring, SecretIo, for_user};
use uuid::Uuid;

const API_ORIGIN: &str = "https://openrouter.ai";
const KEY_PATH: &str = "/api/v1/key";
const EXCHANGE_PATH: &str = "/api/v1/auth/keys";
const MAX_CALLBACK_BYTES: usize = 16 * 1024;
const CALLBACK_PATH: &str = "/callback";
const CONNECT_DEADLINE: Duration = Duration::from_secs(600);
const ACCEPT_POLL_INTERVAL: Duration = Duration::from_millis(150);
const SECRET_APPLICATION: &str = "agents-manager-openrouter";
const KEY_LABEL: &str = "OpenRouter API key";
static REGISTRY_LOCKS: StoreLocks = StoreLocks::new();
/// One removal at a time: a second one must not take the key while the first
/// is still deciding whether to restore it.
static REMOVAL_LOCK: Mutex<()> = Mutex::new(());
/// Held across a registry write and the session cache update that mirrors it.
static SESSION_COMMIT_LOCK: Mutex<()> = Mutex::new(());

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

// Every response is a page, never a redirect. Only a matching-state
// success or denial is terminal; invalid connections get a 400 and the
// listener keeps waiting (see `wait_for_code`).

// Secrets live only in the Secret Service; the registry on disk holds metadata.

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

fn commit_guard() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    SESSION_COMMIT_LOCK
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())
}

fn view_account(account: &StoredAccount, session: Option<&SessionAccount>) -> OpenRouterAccount {
    let usage = session
        .and_then(|session| session.usage.clone())
        .or_else(|| account.usage.clone());
    OpenRouterAccount {
        quota_icon: quota_icon::view_plan(usage.as_ref()),
        usage,
        id: account.id.clone(),
        name: account.name.clone(),
        source: account.source,
        last_checked_at: session
            .and_then(|session| session.last_checked_at.clone())
            .or_else(|| account.last_checked_at.clone()),
        error: session
            .and_then(|session| session.error.clone())
            .or_else(|| account.last_error.clone()),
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

/// Trims surrounding whitespace and rejects internal whitespace/control
/// characters, which can never appear in a valid bearer credential.
fn normalize_credential(credential: &str) -> Result<String, String> {
    let trimmed = credential.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err("Enter a valid OpenRouter key.".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn register_key(
    name: Option<String>,
    credential: &str,
    source: OpenRouterCredentialSource,
    snapshot: KeySnapshot,
    store: &Path,
    secrets: &dyn SecretIo,
    connect_generation: Option<u64>,
) -> Result<OpenRouterAccount, String> {
    let normalized = normalize_credential(credential)?;
    let credential = normalized.as_str();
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
        last_error: None,
        last_attempt_at: Some(now_rfc3339()),
    };
    // Secret Service write happens before the registry lock so list/remove
    // are not blocked behind it; the registry write compensates on failure.
    // A cancel landing after the last check in run_connect is rechecked
    // here, immediately before the secret is stored — and again right
    // after, discarding the just-stored secret if it raced in during the
    // write, so a late cancel never leaves an account (or orphan key).
    if let Some(generation) = connect_generation {
        connect_gate().check(generation)?;
    }
    secrets.store(&id, KEY_LABEL, credential)?;
    if let Some(generation) = connect_generation
        && let Err(error) = connect_gate().check(generation)
    {
        let _ = secrets.remove(&id);
        return Err(error);
    }
    // Final generation recheck under the registry lock, immediately before
    // the push: a cancel landing while waiting for the lock (after the
    // post-store check above) fails here, and the Err branch below
    // compensates with `secrets.remove(&id)`.
    let _commit = commit_guard()?;
    let write_result = store_at(store).update(|registry| {
        if let Some(generation) = connect_generation {
            connect_gate().check(generation)?;
        }
        registry.accounts.push(account.clone());
        Ok(())
    });
    if let Err(error) = write_result {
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
    let key = normalize_credential(key)?;
    let api = HttpOpenRouterApi::new()?;
    let snapshot = api.fetch_key(&key)?;
    register_key(
        name,
        &key,
        OpenRouterCredentialSource::ApiKey,
        snapshot,
        &private_store()?,
        &Keyring(SECRET_APPLICATION),
        None,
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
    let minted = api.exchange_code(&code, &verifier)?;
    connect_gate().check(generation)?;
    // The minted key is only used/stored after this check; a late cancel
    // discards it here instead of leaving an orphaned credential.
    let key = normalize_credential(&minted)?;
    let snapshot = api.fetch_key(&key)?;
    connect_gate().check(generation)?;
    register_key(
        name,
        &key,
        OpenRouterCredentialSource::OAuth,
        snapshot,
        &private_store()?,
        &Keyring(SECRET_APPLICATION),
        Some(generation),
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
    let registry = store_at(&private_store()?).read()?;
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
    refresh_with_forced(account_id, false)
}

/// Refreshes one account; `force` bypasses the automatic freshness window.
pub(crate) fn refresh_account_forced(account_id: &str) -> Result<OpenRouterAccount, String> {
    for_user(|| refresh_with_forced(account_id, true))
}

fn refresh_with_forced(account_id: &str, force: bool) -> Result<OpenRouterAccount, String> {
    refresh_with_inner(
        &private_store()?,
        &Keyring(SECRET_APPLICATION),
        &HttpOpenRouterApi::new()?,
        account_id,
        force,
    )
}

#[cfg(test)]
fn refresh_with(
    store: &Path,
    secrets: &dyn SecretIo,
    api: &dyn OpenRouterApi,
    account_id: &str,
) -> Result<OpenRouterAccount, String> {
    refresh_with_inner(store, secrets, api, account_id, true)
}

fn refresh_with_inner(
    store: &Path,
    secrets: &dyn SecretIo,
    api: &dyn OpenRouterApi,
    account_id: &str,
    force: bool,
) -> Result<OpenRouterAccount, String> {
    crate::quota_freshness::refresh(
        &format!("openrouter:{account_id}:{store:?}"),
        force,
        || {
            let registry = store_at(store).read()?;
            let account = get_account(&registry, account_id)?;
            let cache = session_cache()
                .lock()
                .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?;
            Ok(view_account(&account, cache.get(account_id)))
        },
        || fetch_account(store, secrets, api, account_id),
        |account| account.error.is_none(),
    )
}

fn fetch_account(
    store: &Path,
    secrets: &dyn SecretIo,
    api: &dyn OpenRouterApi,
    account_id: &str,
) -> Result<OpenRouterAccount, String> {
    // Short lock: resolve the account, then release it for the Secret
    // Service lookup and network fetch so other accounts stay responsive.
    let account = get_account(&store_at(store).read()?, account_id)?;
    let outcome = secrets
        .lookup(&account.id)
        .and_then(|credential| api.fetch_key(&credential));
    let attempt_at = now_rfc3339();
    // Lock again only to persist, revalidating the account still exists. The
    // cache follows under the same guard, so neither a removal nor another
    // refresh can land between the two.
    let _commit = commit_guard()?;
    // Read now, not before the fetch: a newer success may have landed since.
    let account = get_account(&store_at(store).read()?, account_id)?;
    let previous = previous_session(account_id);
    let previous_usage = previous.usage.or_else(|| account.usage.clone());
    let previous_checked = previous
        .last_checked_at
        .or_else(|| account.last_checked_at.clone());
    store_at(store).update(|registry| {
        let Some(saved) = registry
            .accounts
            .iter_mut()
            .find(|item| item.id == account_id)
        else {
            return Err("OpenRouter account was not found.".to_owned());
        };
        match &outcome {
            Ok(snapshot) => {
                saved.usage = Some(snapshot.usage.clone());
                saved.last_checked_at = Some(attempt_at.clone());
                saved.last_error = None;
                saved.last_attempt_at = Some(attempt_at.clone());
            }
            Err(error) => {
                saved.last_error = Some(error.clone());
                saved.last_attempt_at = Some(attempt_at.clone());
            }
        }
        Ok(())
    })?;
    match outcome {
        Ok(snapshot) => {
            save_session(
                account_id,
                SessionAccount {
                    usage: Some(snapshot.usage),
                    last_checked_at: Some(attempt_at),
                    error: None,
                },
            )?;
        }
        Err(error) => {
            // The last successful snapshot stays cached next to the new
            // error, and the error is persisted so it survives a restart.
            save_session(
                account_id,
                SessionAccount {
                    usage: previous_usage,
                    last_checked_at: previous_checked,
                    error: Some(error),
                },
            )?;
        }
    }
    let account = get_account(&store_at(store).read()?, account_id)?;
    let cache = session_cache()
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?;
    Ok(view_account(&account, cache.get(account_id)))
}

pub(crate) fn remove_account(account_id: &str) -> Result<(), String> {
    let store = private_store()?;
    for_user(|| remove_with(&store, &Keyring(SECRET_APPLICATION), account_id))
}

fn remove_with(store: &Path, secrets: &dyn SecretIo, account_id: &str) -> Result<(), String> {
    let _removal = REMOVAL_LOCK
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?;
    {
        let registry = store_at(store).read()?;
        get_account(&registry, account_id)?;
    }
    // Secret Service work happens outside the registry lock; the removal
    // write below revalidates existence and restores the secret on failure.
    // Removing is local-only: the key stays valid on OpenRouter.
    let secret = secrets.lookup_optional(account_id)?;
    secrets.remove(account_id)?;
    let _commit = commit_guard()?;
    let write_result = store_at(store).update(|registry| {
        get_account(registry, account_id)?;
        registry.accounts.retain(|saved| saved.id != account_id);
        Ok(())
    });
    if let Err(error) = write_result {
        if let Some(secret) = secret
            && secrets.store(account_id, KEY_LABEL, &secret).is_err()
        {
            return Err("Could not save the account removal, and its key could not be restored. Remove this account and add the key again.".to_owned());
        }
        return Err(error);
    }
    session_cache()
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?
        .remove(account_id);
    crate::quota_freshness::invalidate(&format!("openrouter:{account_id}:{store:?}"));
    Ok(())
}

mod api;
mod oauth;
mod storage;
mod types;
use api::{HttpOpenRouterApi, OpenRouterApi};
pub(crate) use oauth::cancel_connection;
use oauth::*;
pub(crate) use storage::private_store;
use storage::store_at;
use types::{KeySnapshot, Registry, SessionAccount, StoredAccount};
pub use types::{OpenRouterAccount, OpenRouterCredentialSource, OpenRouterUsage};
mod parse;
mod quota_icon;
use parse::{parse_exchange_response, parse_key_response, sanitize_label};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
