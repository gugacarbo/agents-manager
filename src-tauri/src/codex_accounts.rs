//! Isolated Codex App Server profiles and quota snapshots.
//!
//! Only normalized account data crosses IPC. App Server stderr and protocol errors are
//! intentionally discarded because they may contain authentication details.

use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    fs::{self},
    io::{BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Condvar, Mutex, Weak, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use agents_manager_claude_accounts::quota_icon::QuotaIconPlan;
use agents_manager_core::host_command::HostCommandExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;

use crate::account_store::{AccountStore, StoreLocks};
use crate::provider_failure::{FailureKind, ProviderFailure};

pub(crate) const PRIVATE_STORE_NAME: &str = "codex-accounts";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(600);

mod quota_icon;

mod identity;
mod login;
mod orphans;
mod quota;
mod refresh;
mod removal;
mod rpc;
mod stdout;
mod storage;
mod types;
use identity::{IdentityMatch, compare_identity};
use removal::retire_profile;
use rpc::RpcClient;
use stdout::forward_json_lines;
pub(crate) use storage::store_root;
use storage::*;
pub use types::{
    CodexAccount, CodexAccountStatus, CodexIdentity, CodexLoginAttempt, CodexLoginCompletion,
    CodexQuotaGroup, CodexQuotaSnapshot, CodexQuotaWindow,
};
use types::{Registry, StoredAccount};

struct LoginState {
    client: RpcClient,
    profile: PathBuf,
    profile_id: String,
    reconnect_id: Option<String>,
    login_id: String,
    deadline: SystemTime,
    candidate: Option<CodexIdentity>,
    profile_committed: bool,
}

impl Drop for LoginState {
    fn drop(&mut self) {
        if !self.profile_committed {
            self.client.stop();
            let _ = fs::remove_dir_all(&self.profile);
        }
    }
}

#[derive(Default)]
struct StateInner {
    attempts: HashMap<String, LoginState>,
    refreshing: HashSet<String>,
    /// Attempts taken out of `attempts` while completing; `true` once cancelled.
    completing: HashMap<String, bool>,
    /// Account targeted by a reconnect whose attempt is completing.
    completing_reconnects: HashMap<String, String>,
}

pub struct CodexAccountsState {
    inner: Arc<Mutex<StateInner>>,
    refresh_done: Condvar,
    registry_locks: StoreLocks,
    swept: std::sync::Once,
    data_root: Option<PathBuf>,
    executable: OsString,
    launch_browser: bool,
}

impl Default for CodexAccountsState {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(StateInner::default())),
            refresh_done: Condvar::new(),
            registry_locks: StoreLocks::new(),
            swept: std::sync::Once::new(),
            data_root: store_root().ok(),
            executable: OsString::from("codex"),
            launch_browser: true,
        }
    }
}

impl Drop for CodexAccountsState {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.attempts.clear();
        }
    }
}

impl CodexAccountsState {
    #[cfg(test)]
    fn with_runtime(root: PathBuf, executable: OsString, launch_browser: bool) -> Self {
        Self {
            inner: Arc::new(Mutex::new(StateInner::default())),
            refresh_done: Condvar::new(),
            registry_locks: StoreLocks::new(),
            swept: std::sync::Once::new(),
            data_root: Some(root),
            executable,
            launch_browser,
        }
    }

    /// Runs before the first list or sign-in of this instance; `Once` keeps a
    /// concurrent sign-in from creating a profile while it runs.
    fn sweep_orphans_once(&self, root: &Path) {
        self.swept.call_once(|| {
            orphans::sweep(root, self.registry(root).read(), LOGIN_TIMEOUT);
        });
    }

    fn registry(&self, root: &Path) -> AccountStore<'_, Registry> {
        AccountStore::new(root.to_path_buf(), &self.registry_locks)
    }

    fn update_registry<R>(
        &self,
        root: &Path,
        change: impl FnOnce(&mut Registry) -> Result<R, String>,
    ) -> Result<R, String> {
        self.registry(root).update(change)
    }

    fn root(&self) -> Result<PathBuf, String> {
        self.data_root
            .clone()
            .ok_or_else(|| "Application data directory is unavailable.".to_owned())
    }
}

fn spawn_expiry_cleanup(inner: Weak<Mutex<StateInner>>, attempt_id: String, deadline: SystemTime) {
    thread::spawn(move || {
        loop {
            if SystemTime::now() >= deadline {
                if let Some(inner) = inner.upgrade() {
                    // Dropped after the guard: stopping the process is slow.
                    let _expired = inner
                        .lock()
                        .ok()
                        .and_then(|mut state| state.attempts.remove(&attempt_id));
                }
                break;
            }
            if inner.strong_count() == 0 {
                break;
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn now_iso() -> String {
    // UTC timestamp formatted without a new runtime dependency.
    let now = chrono::Utc::now();
    now.to_rfc3339()
}

/// Whether an RPC error detail/code means the account must log in again.
/// Checked before rate-limit classification: the rate-limits endpoint's
/// auth error (-32600 "codex account authentication required to read rate
/// limits") contains the substring "rate limit".
fn is_auth_required_error(detail: &str, code: Option<i64>) -> bool {
    code == Some(401)
        || detail.contains("authentication required")
        || detail.contains("requires authentication")
        || detail.contains("not authenticated")
        || detail.contains("unauthorized")
        || detail.contains("needs a new login")
        || detail.contains("sign-in required")
        || detail.contains("login required")
}

fn cooldown_until(kind: FailureKind) -> Option<i64> {
    (kind == FailureKind::RateLimited).then(|| chrono::Utc::now().timestamp() + 60)
}

fn failed_status(kind: FailureKind) -> CodexAccountStatus {
    if kind == FailureKind::AuthRejected {
        CodexAccountStatus::LoginRequired
    } else {
        CodexAccountStatus::Unavailable
    }
}

/// Reads the persisted tray-icons config to resolve the Codex weekly-bottleneck
/// preference (defaults apply when the field is absent).
fn codex_weekly_bottleneck_enabled() -> bool {
    let config = crate::tray_accounts::tray_icons_config_path()
        .map(|path| crate::tray_accounts::load_tray_icons_config_from(&path));
    crate::tray_accounts::weekly_bottleneck_enabled(config.as_ref(), "codex")
}

/// Reads the persisted tray-icons config to resolve the shared gauge thresholds.
fn codex_gauge_thresholds() -> agents_manager_claude_accounts::quota_icon::QuotaThresholds {
    let config = crate::tray_accounts::tray_icons_config_path()
        .map(|path| crate::tray_accounts::load_tray_icons_config_from(&path));
    crate::tray_accounts::gauge_thresholds_for(config.as_ref(), "codex")
}

fn account_view(account: &StoredAccount) -> CodexAccount {
    CodexAccount {
        id: account.id.clone(),
        email: account.identity.email.clone(),
        plan: account.identity.plan.clone(),
        status: account.status,
        quota_icon: quota_icon::from_snapshot(
            account.quota.as_ref(),
            codex_weekly_bottleneck_enabled(),
            codex_gauge_thresholds(),
        ),
        quota: account.quota.clone(),
        stale: account.stale,
        error: account.error.clone(),
    }
}

fn make_id() -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!(
        "c{:x}{:x}",
        nanos,
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

fn identity_from(account: &Value, quota: &Value) -> CodexIdentity {
    CodexIdentity {
        email: account
            .pointer("/account/email")
            .and_then(Value::as_str)
            .map(str::to_owned),
        plan: account
            .pointer("/account/planType")
            .and_then(Value::as_str)
            .map(str::to_owned),
        workspace_id: quota
            .get("accountId")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}

fn read_chatgpt_account(client: &mut RpcClient) -> Result<Value, ProviderFailure> {
    let response = client.request("account/read", json!({"refreshToken":false}))?;
    // requiresOpenaiAuth describes the provider, including for signed-in accounts.
    if response.pointer("/account/type").and_then(Value::as_str) != Some("chatgpt") {
        return Err(rpc::needs_new_login());
    }
    Ok(response)
}

fn read_identity(client: &mut RpcClient) -> Result<CodexIdentity, String> {
    let response = read_chatgpt_account(client)?;
    let quota = client
        .request("account/rateLimits/read", Value::Null)
        .unwrap_or(Value::Null);
    Ok(identity_from(&response, &quota))
}

fn quota_snapshot(
    client: &mut RpcClient,
) -> Result<(CodexQuotaSnapshot, CodexIdentity), ProviderFailure> {
    let account = read_chatgpt_account(client)?;
    let response = client.request(
        "account/rateLimits/read",
        json!({"excludeResetCreditDetails":true}),
    )?;
    let identity = identity_from(&account, &response);
    let groups = quota::quota_groups(&response);
    Ok((
        CodexQuotaSnapshot {
            fetched_at: now_iso(),
            groups,
        },
        identity,
    ))
}

fn parse_window(value: Option<&Value>) -> Option<CodexQuotaWindow> {
    let value = value?;
    // usedPercent may arrive fractional (12.5): accept f64, round, clamp.
    let used = value.get("usedPercent")?.as_f64()?;
    if !used.is_finite() {
        return None;
    }
    Some(CodexQuotaWindow {
        used_percent: used.round().clamp(0.0, 100.0) as i32,
        window_duration_mins: value.get("windowDurationMins").and_then(Value::as_u64),
        resets_at: value.get("resetsAt").and_then(Value::as_i64),
    })
}

fn validate_auth_url(url: &str) -> Result<(), String> {
    let parsed =
        url::Url::parse(url).map_err(|_| "Codex returned an invalid sign-in URL.".to_owned())?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("auth.openai.com")
        || parsed.port_or_known_default() != Some(443)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Codex returned an invalid sign-in URL.".to_owned());
    }
    Ok(())
}

fn open_browser(url: &str) -> Result<(), String> {
    validate_auth_url(url)?;
    crate::open_url::open_external_url(url)
}

impl CodexAccountsState {
    pub fn list(&self) -> Result<Vec<CodexAccount>, String> {
        let root = self.root()?;
        create_private_dir(&root)
            .map_err(|_| "Codex account storage is unavailable.".to_owned())?;
        self.sweep_orphans_once(&root);
        Ok(self
            .registry(&root)
            .read()?
            .accounts
            .iter()
            .map(account_view)
            .collect())
    }

    pub fn start_login(&self, reconnect_id: Option<String>) -> Result<CodexLoginAttempt, String> {
        // The global lock is only taken to validate/insert; profile spawn,
        // RPCs and browser launch below run without holding it so refreshes
        // and other login attempts are not blocked behind the network.
        let root = self.root()?;
        create_private_dir(&root)
            .map_err(|_| "Codex account storage is unavailable.".to_owned())?;
        self.sweep_orphans_once(&root);
        if let Some(id) = &reconnect_id {
            let registry = self.registry(&root).read()?;
            if !registry.accounts.iter().any(|account| &account.id == id) {
                return Err("The selected Codex account no longer exists.".to_owned());
            }
        }
        let attempt_id = make_id();
        let profiles = root.join("profiles");
        create_private_dir(&profiles)
            .map_err(|_| "Codex account storage is unavailable.".to_owned())?;
        let profile = profiles.join(&attempt_id);
        let started = (|| {
            let mut client = RpcClient::spawn_with(&profile, &self.executable)?;
            client.initialize()?;
            let response = client.request(
                "account/login/start",
                json!({"type":"chatgpt","codexStreamlinedLogin":true,"useHostedLoginSuccessPage":true}),
            )?;
            let auth_url = response
                .get("authUrl")
                .and_then(Value::as_str)
                .ok_or_else(|| "Codex did not provide a sign-in page.".to_owned())?
                .to_owned();
            let login_id = response
                .get("loginId")
                .and_then(Value::as_str)
                .ok_or_else(|| "Codex did not start the sign-in flow.".to_owned())?
                .to_owned();
            if self.launch_browser {
                open_browser(&auth_url)?;
            } else {
                validate_auth_url(&auth_url)?;
            }
            Ok::<_, String>((client, auth_url, login_id))
        })();
        let (client, auth_url, login_id) = match started {
            Ok(values) => values,
            Err(error) => {
                let _ = fs::remove_dir_all(&profile);
                return Err(error);
            }
        };
        let deadline = SystemTime::now() + LOGIN_TIMEOUT;
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| "Codex account service is unavailable.".to_owned())?;
        inner.attempts.insert(
            attempt_id.clone(),
            LoginState {
                client,
                profile,
                profile_id: attempt_id.clone(),
                reconnect_id,
                login_id,
                deadline,
                candidate: None,
                profile_committed: false,
            },
        );
        spawn_expiry_cleanup(Arc::downgrade(&self.inner), attempt_id.clone(), deadline);
        Ok(CodexLoginAttempt {
            attempt_id,
            auth_url,
        })
    }

    pub fn cancel_login(&self, attempt_id: &str) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| "Codex account service is unavailable.".to_owned())?;
        let attempt = inner.attempts.remove(attempt_id);
        if let Some(cancelled) = inner.completing.get_mut(attempt_id) {
            *cancelled = true;
        }
        // Stopping the process takes up to `STOP_GRACE`: never under the lock.
        drop(inner);
        drop(attempt);
        Ok(())
    }

    pub fn refresh_one(&self, account_id: &str) -> Result<CodexAccount, String> {
        self.refresh_one_shared(account_id, false)
    }

    /// Refreshes one account; `force` bypasses the automatic freshness window.
    /// The `refreshing` set already coalesces concurrent refreshes; this only
    /// reuses a snapshot fetched within the TTL by an automatic caller.
    pub fn refresh_one_forced(&self, account_id: &str) -> Result<CodexAccount, String> {
        self.refresh_one_shared(account_id, true)
    }

    fn refresh_one_fetch(&self, account_id: &str) -> Result<CodexAccount, String> {
        let root = self.root()?;
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| "Codex account service is unavailable.".to_owned())?;
        let mut waited = false;
        while inner.refreshing.contains(account_id) {
            waited = true;
            inner = self
                .refresh_done
                .wait(inner)
                .map_err(|_| "Codex account service is unavailable.".to_owned())?;
        }
        let registry = self.registry(&root).read()?;
        let Some(account) = registry
            .accounts
            .iter()
            .find(|account| account.id == account_id)
        else {
            return Err("The selected Codex account no longer exists.".to_owned());
        };
        if waited {
            return Ok(account_view(account));
        }
        if account
            .retry_after
            .is_some_and(|timestamp| timestamp > chrono::Utc::now().timestamp())
        {
            return Ok(account_view(account));
        }
        let profile_id = account.profile_id.clone();
        if !safe_account_id(&profile_id) {
            return Err("Codex account data could not be read.".to_owned());
        }
        let _claim = refresh::AccountClaim::new(self, &mut inner, account_id);
        drop(inner);
        let profile = root.join("profiles").join(&profile_id);
        let result = RpcClient::spawn_with(&profile, &self.executable)
            .map_err(ProviderFailure::from)
            .and_then(|mut client| {
                client.initialize()?;
                quota_snapshot(&mut client)
            });
        self.update_registry(&root, |registry| {
            let Some(account) = registry
                .accounts
                .iter_mut()
                .find(|account| account.id == account_id)
            else {
                return Err("The selected Codex account no longer exists.".to_owned());
            };
            // A reconnect replaced the profile while this one was being read.
            if account.profile_id != profile_id {
                return Ok(account_view(account));
            }
            match result {
                Ok((quota, identity)) => {
                    account.identity.email = identity.email.or(account.identity.email.clone());
                    account.identity.plan = identity.plan.or(account.identity.plan.clone());
                    account.identity.workspace_id = identity
                        .workspace_id
                        .or(account.identity.workspace_id.clone());
                    account.status = CodexAccountStatus::Ready;
                    account.quota = Some(quota);
                    account.stale = false;
                    account.error = None;
                    account.retry_after = None;
                }
                Err(failure) => {
                    account.stale = account.quota.is_some();
                    account.status = failed_status(failure.kind);
                    account.retry_after = cooldown_until(failure.kind);
                    account.error = Some(failure.message);
                }
            }
            Ok(account_view(account))
        })
    }

    pub fn refresh_all(&self) -> Result<Vec<CodexAccount>, String> {
        self.refresh_all_inner(false)
    }

    /// Refreshes every account; `force` bypasses the automatic freshness window.
    pub fn refresh_all_forced(&self) -> Result<Vec<CodexAccount>, String> {
        self.refresh_all_inner(true)
    }

    fn refresh_all_inner(&self, force: bool) -> Result<Vec<CodexAccount>, String> {
        let ids = self
            .list()?
            .into_iter()
            .map(|account| account.id)
            .collect::<Vec<_>>();
        ids.iter()
            .map(|id| {
                if force {
                    self.refresh_one_forced(id)
                } else {
                    self.refresh_one(id)
                }
            })
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
