//! Isolated Codex App Server profiles and quota snapshots.
//!
//! Only normalized account data crosses IPC. App Server stderr and protocol errors are
//! intentionally discarded because they may contain authentication details.

use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Write},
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

pub(crate) const PRIVATE_STORE_NAME: &str = "codex-accounts";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(600);

mod quota_icon;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CodexIdentity {
    pub email: Option<String>,
    pub plan: Option<String>,
    pub workspace_id: Option<String>,
}

mod identity;
mod login;
mod orphans;
use identity::{IdentityMatch, compare_identity};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuotaWindow {
    pub used_percent: i32,
    #[specta(type = Option<f64>)]
    pub window_duration_mins: Option<u64>,
    #[specta(type = Option<f64>)]
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuotaGroup {
    pub id: String,
    pub name: Option<String>,
    pub primary: Option<CodexQuotaWindow>,
    pub secondary: Option<CodexQuotaWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CodexQuotaSnapshot {
    pub fetched_at: String,
    pub groups: Vec<CodexQuotaGroup>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum CodexAccountStatus {
    Ready,
    LoginRequired,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CodexAccount {
    pub id: String,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub status: CodexAccountStatus,
    pub quota: Option<CodexQuotaSnapshot>,
    #[serde(default)]
    pub quota_icon: QuotaIconPlan,
    pub stale: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CodexLoginAttempt {
    pub attempt_id: String,
    pub auth_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum CodexLoginCompletion {
    Pending,
    Completed { account: CodexAccount },
    ConfirmationRequired { candidate: CodexIdentity },
    Failed { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredAccount {
    id: String,
    #[serde(default)]
    profile_id: String,
    identity: CodexIdentity,
    status: CodexAccountStatus,
    quota: Option<CodexQuotaSnapshot>,
    stale: bool,
    error: Option<String>,
    #[serde(default)]
    retry_after: Option<i64>,
}

#[derive(Default, Serialize, Deserialize)]
struct Registry {
    accounts: Vec<StoredAccount>,
}

struct RpcClient {
    child: Child,
    stdin: ChildStdin,
    receiver: mpsc::Receiver<Option<Value>>,
    next_id: u64,
}

impl RpcClient {
    fn spawn_with(profile: &Path, executable: &OsStr) -> Result<Self, String> {
        create_private_dir(profile)
            .map_err(|_| "Could not prepare a private Codex profile.".to_owned())?;
        let resolved = crate::shell_env::resolve_executable(executable);
        let mut command = Command::new(&resolved);
        command
            .host_env()
            .arg("app-server")
            .arg("--stdio")
            .current_dir(profile)
            .env("CODEX_HOME", profile)
            .env_remove("OPENAI_API_KEY")
            .env_remove("CODEX_API_KEY")
            .env_remove("CODEX_AUTH_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if !crate::shell_env::has_path_separator(executable)
            && let Some(path) = crate::shell_env::merged_path()
        {
            command.env("PATH", path);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|_| "Codex is unavailable. Install or update the Codex CLI.".to_owned())?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Could not start the Codex account service.".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Could not start the Codex account service.".to_owned())?;
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let message = serde_json::from_str(&line).ok();
                if sender.send(message).is_err() {
                    return;
                }
            }
            let _ = sender.send(None);
        });
        Ok(Self {
            child,
            stdin,
            receiver,
            next_id: 1,
        })
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.request_with_timeout(method, params, Duration::from_secs(30))
    }

    fn request_with_timeout(
        &mut self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        // One total deadline for the whole response: interleaved
        // notifications are discarded, never extend the budget.
        let deadline = Instant::now() + timeout;
        let id = self.next_id;
        self.next_id += 1;
        let request = json!({"id": id, "method": method, "params": params});
        serde_json::to_writer(&mut self.stdin, &request)
            .map_err(|_| "Could not communicate with the Codex account service.".to_owned())?;
        self.stdin
            .write_all(b"\n")
            .map_err(|_| "Could not communicate with the Codex account service.".to_owned())?;
        self.stdin
            .flush()
            .map_err(|_| "Could not communicate with the Codex account service.".to_owned())?;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|remaining| !remaining.is_zero())
                .ok_or_else(|| "The Codex account service did not respond.".to_owned())?;
            let message = self
                .receiver
                .recv_timeout(remaining)
                .map_err(|_| "The Codex account service did not respond.".to_owned())?
                .ok_or_else(|| "The Codex account service stopped unexpectedly.".to_owned())?;
            if message.get("id") == Some(&json!(id)) {
                if message.get("error").is_some() {
                    let detail = message
                        .pointer("/error/message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let code = message.pointer("/error/code").and_then(Value::as_i64);
                    // Authentication errors can mention "rateLimits" (the
                    // method name), so classify them before rate limiting.
                    if is_auth_required_error(&detail, code) {
                        return Err(
                            "This account needs a new login. Reconnect to continue.".to_owned()
                        );
                    }
                    if code == Some(429)
                        || detail.contains("rate limit")
                        || detail.contains("too many requests")
                    {
                        return Err("The Codex service is rate limiting this account.".to_owned());
                    }
                    return Err("The Codex account service rejected the request.".to_owned());
                }
                return message.get("result").cloned().ok_or_else(|| {
                    "The Codex account service returned an invalid response.".to_owned()
                });
            }
        }
    }

    fn initialize(&mut self) -> Result<(), String> {
        self.request(
            "initialize",
            json!({"clientInfo":{"name":"agents-manager","version":env!("CARGO_PKG_VERSION")}}),
        )?;
        self.notification("initialized", json!({}))
    }

    fn notification(&mut self, method: &str, params: Value) -> Result<(), String> {
        let message = json!({"method":method,"params":params});
        serde_json::to_writer(&mut self.stdin, &message)
            .map_err(|_| "Could not communicate with the Codex account service.".to_owned())?;
        self.stdin
            .write_all(b"\n")
            .and_then(|_| self.stdin.flush())
            .map_err(|_| "Could not communicate with the Codex account service.".to_owned())
    }

    fn wait_notification(&mut self, method: &str, login_id: &str) -> Result<bool, String> {
        // Drain until the poll budget expires: non-matching notifications
        // are discarded, but one queued ahead of the expected notification
        // must not make us report "not yet" and lose the match behind it.
        let deadline = Instant::now() + Duration::from_millis(250);
        loop {
            let remaining = match deadline.checked_duration_since(Instant::now()) {
                Some(remaining) if !remaining.is_zero() => remaining,
                _ => return Ok(false),
            };
            match self.receiver.recv_timeout(remaining) {
                Ok(Some(value)) => {
                    let matches = value.get("method").and_then(Value::as_str) == Some(method)
                        && value.pointer("/params/loginId").and_then(Value::as_str)
                            == Some(login_id);
                    if !matches {
                        continue;
                    }
                    if value.pointer("/params/success").and_then(Value::as_bool) == Some(false) {
                        return Err(
                            "Sign-in was canceled or could not be completed. Start again to retry."
                                .to_owned(),
                        );
                    }
                    return Ok(true);
                }
                Ok(None) => {
                    return Err("The Codex login process stopped. Start again to retry.".to_owned());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => return Ok(false),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("The Codex login process stopped. Start again to retry.".to_owned());
                }
            }
        }
    }
}

impl RpcClient {
    fn stop(&mut self) {
        if self.child.try_wait().is_ok_and(|status| status.is_some()) {
            return;
        }
        #[cfg(unix)]
        if let Ok(pid) = i32::try_from(self.child.id()) {
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(pid),
                nix::sys::signal::Signal::SIGKILL,
            );
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for RpcClient {
    fn drop(&mut self) {
        self.stop();
    }
}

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
}

pub struct CodexAccountsState {
    inner: Arc<Mutex<StateInner>>,
    refresh_done: Condvar,
    registry_lock: Mutex<()>,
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
            registry_lock: Mutex::new(()),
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
            registry_lock: Mutex::new(()),
            swept: std::sync::Once::new(),
            data_root: Some(root),
            executable,
            launch_browser,
        }
    }

    /// Runs before the first list or sign-in of this instance; `Once` keeps a
    /// concurrent sign-in from creating a profile while it runs.
    fn sweep_orphans_once(&self, root: &Path) {
        self.swept.call_once(|| orphans::sweep(root, LOGIN_TIMEOUT));
    }

    fn update_registry<R>(
        &self,
        root: &Path,
        change: impl FnOnce(&mut Registry) -> Result<R, String>,
    ) -> Result<R, String> {
        crate::account_store::AccountStore {
            lock: &self.registry_lock,
            load: &|| load_registry(root),
            save: &|registry| save_registry(root, registry),
        }
        .update(change)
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
                if let Some(inner) = inner.upgrade()
                    && let Ok(mut state) = inner.lock()
                {
                    state.attempts.remove(&attempt_id);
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

fn cooldown_until(message: &str) -> Option<i64> {
    message
        .contains("rate limiting")
        .then(|| chrono::Utc::now().timestamp() + 60)
}

fn store_root() -> Result<PathBuf, String> {
    directories::ProjectDirs::from("", "", "agents-manager")
        .map(|dirs| dirs.data_dir().join(PRIVATE_STORE_NAME))
        .ok_or_else(|| "Application data directory is unavailable.".to_owned())
}

fn safe_account_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

#[cfg(target_os = "macos")]
fn is_macos_system_root_symlink(path: &Path) -> bool {
    matches!(path.to_str(), Some("/var" | "/tmp" | "/etc"))
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                #[cfg(target_os = "macos")]
                if is_macos_system_root_symlink(&current) {
                    continue;
                }
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "private profile path contains a symbolic link",
                ));
            }
            Ok(metadata) if !metadata.is_dir() => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotADirectory,
                    "private profile path is not a directory",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&current)?;
            }
            Err(error) => return Err(error),
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    create_private_dir(parent)?;
    let temporary = path.with_extension(format!("tmp-{}", make_id()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

fn load_registry(root: &Path) -> Result<Registry, String> {
    let path = root.join("accounts.json");
    if fs::symlink_metadata(root).is_ok_and(|metadata| metadata.file_type().is_symlink())
        || fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_symlink())
    {
        return Err("Codex account data could not be read.".to_owned());
    }
    match fs::read(path) {
        Ok(bytes) => {
            let mut registry: Registry = serde_json::from_slice(&bytes)
                .map_err(|_| "Codex account data could not be read.".to_owned())?;
            for account in &mut registry.accounts {
                if account.profile_id.is_empty() {
                    account.profile_id.clone_from(&account.id);
                }
                if !safe_account_id(&account.id) || !safe_account_id(&account.profile_id) {
                    return Err("Codex account data could not be read.".to_owned());
                }
            }
            Ok(registry)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(_) => Err("Codex account data could not be read.".to_owned()),
    }
}

fn save_registry(root: &Path, registry: &Registry) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(registry)
        .map_err(|_| "Codex account data could not be saved.".to_owned())?;
    write_private(&root.join("accounts.json"), &bytes)
        .map_err(|_| "Codex account data could not be saved.".to_owned())
}

fn retire_profile(root: &Path, profile_id: &str, executable: &OsStr) {
    if !safe_account_id(profile_id) {
        return;
    }
    let profile = root.join("profiles").join(profile_id);
    if !fs::symlink_metadata(&profile)
        .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink())
    {
        return;
    }
    let _ = RpcClient::spawn_with(&profile, executable).and_then(|mut client| {
        client.initialize()?;
        client.request("account/logout", Value::Null).map(|_| ())
    });
    let _ = fs::remove_dir_all(profile);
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

fn read_chatgpt_account(client: &mut RpcClient) -> Result<Value, String> {
    let response = client.request("account/read", json!({"refreshToken":false}))?;
    // requiresOpenaiAuth describes the provider, including for signed-in accounts.
    if response.pointer("/account/type").and_then(Value::as_str) != Some("chatgpt") {
        return Err("This account needs a new login. Reconnect to continue.".to_owned());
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

fn quota_snapshot(client: &mut RpcClient) -> Result<(CodexQuotaSnapshot, CodexIdentity), String> {
    let account = read_chatgpt_account(client)?;
    let response = client.request(
        "account/rateLimits/read",
        json!({"excludeResetCreditDetails":true}),
    )?;
    let identity = identity_from(&account, &response);
    let buckets = response
        .get("rateLimitsByLimitId")
        .and_then(Value::as_object)
        .filter(|map| !map.is_empty())
        .cloned()
        .unwrap_or_else(|| {
            let mut map = serde_json::Map::new();
            if let Some(single) = response.get("rateLimits") {
                map.insert("default".to_owned(), single.clone());
            }
            map
        });
    let groups = buckets
        .into_iter()
        .map(|(id, bucket)| CodexQuotaGroup {
            name: bucket
                .get("limitName")
                .and_then(Value::as_str)
                .map(str::to_owned),
            id,
            primary: parse_window(bucket.get("primary")),
            secondary: parse_window(bucket.get("secondary")),
        })
        .collect();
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
        Ok(load_registry(&root)?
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
            let registry = load_registry(&root)?;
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
            Ok((client, auth_url, login_id))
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
        inner.attempts.remove(attempt_id);
        if let Some(cancelled) = inner.completing.get_mut(attempt_id) {
            *cancelled = true;
        }
        Ok(())
    }

    pub fn refresh_one(&self, account_id: &str) -> Result<CodexAccount, String> {
        self.refresh_one_inner(account_id, false)
    }

    /// Refreshes one account; `force` bypasses the automatic freshness window.
    /// The `refreshing` set already coalesces concurrent refreshes; this only
    /// reuses a snapshot fetched within the TTL by an automatic caller.
    pub fn refresh_one_forced(&self, account_id: &str) -> Result<CodexAccount, String> {
        self.refresh_one_inner(account_id, true)
    }

    fn refresh_one_inner(&self, account_id: &str, force: bool) -> Result<CodexAccount, String> {
        if !force {
            return self.refresh_one_inner_fresh(account_id);
        }
        self.refresh_one_fetch(account_id)
    }

    fn refresh_one_inner_fresh(&self, account_id: &str) -> Result<CodexAccount, String> {
        let key = format!("codex:{account_id}");
        if !crate::quota_freshness::claim_automatic(&key) {
            return self
                .list()?
                .into_iter()
                .find(|item| item.id == account_id)
                .ok_or_else(|| "The selected Codex account no longer exists.".to_owned());
        }
        let account = self.refresh_one_fetch(account_id)?;
        crate::quota_freshness::record_success(&key);
        Ok(account)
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
        let registry = load_registry(&root)?;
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
        inner.refreshing.insert(account_id.to_owned());
        drop(inner);
        let profile = root.join("profiles").join(&profile_id);
        let result = RpcClient::spawn_with(&profile, &self.executable).and_then(|mut client| {
            client.initialize()?;
            quota_snapshot(&mut client)
        });
        let updated = self.update_registry(&root, |registry| {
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
                Err(message) => {
                    account.stale = account.quota.is_some();
                    account.status = if message.contains("needs a new login") {
                        CodexAccountStatus::LoginRequired
                    } else {
                        CodexAccountStatus::Unavailable
                    };
                    account.retry_after = cooldown_until(&message);
                    account.error = Some(message);
                }
            }
            Ok(account_view(account))
        });
        if let Ok(mut inner) = self.inner.lock() {
            inner.refreshing.remove(account_id);
            self.refresh_done.notify_all();
        }
        updated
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
