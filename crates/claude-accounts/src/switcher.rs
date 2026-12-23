use crate::desktop::{
    COOKIE_COMMIT_EVERY, COOKIE_SLACK, ClaudeDesktopDir, DesktopLaunch, DesktopProcessController,
    cookies_saved, create_private_dir_all, write_file_atomic,
};
use crate::problem::AccountProblem;
use crate::quota_icon::{QuotaIconPlan, QuotaThresholds, resolve_weekly_bottleneck};
use crate::source::{AccountProfile, QuotaApiClient, SourceError, access_token_from_config};
use crate::ssh_import::SshRunner;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
mod closed;
mod discovery;
mod journal;
mod quotas;
mod removal;
mod signin;
mod sync;
mod types;

pub use sync::{SyncIssue, SyncIssueCode};
pub use types::{AccountUsage, SwitcherAccount, SwitcherError, SwitcherStateView};

use std::collections::{HashMap, HashSet};
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BASE_BACKOFF: Duration = Duration::from_secs(120);
const MAX_BACKOFF: Duration = Duration::from_secs(1800);
/// Long enough to sit out a state merge, short enough to report a real switch.
const ACTION_LOCK_WAIT: Duration = Duration::from_secs(2);
const SSH_SWITCH_WAIT: Duration = Duration::from_secs(20);
const SSH_IMPORT_WAIT: Duration = Duration::from_secs(90);
/// Automatic refreshes reuse a usage snapshot checked within this window.
/// The tray loop and the automatic quota queries share one fetch per account
/// instead of duplicating upstream calls when both fire in the same minute.
const AUTO_REFRESH_FRESH_TTL: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct PersistedAccount {
    uuid: String,
    org_uuid: String,
    display_name: String,
    email: String,
    plan: String,
    usage: Option<AccountUsage>,
    #[serde(default, deserialize_with = "crate::problem::lenient")]
    problem: Option<AccountProblem>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct PersistedState {
    accounts: Vec<PersistedAccount>,
    ssh_import: bool,
    last_switch_at: Option<String>,
    app_exe: Option<PathBuf>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    backoff_until_ms: HashMap<String, i64>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    strikes: HashMap<String, u32>,
}

#[derive(Default)]
struct RuntimeTracking {
    looked: bool,
    last_seen_active: Option<String>,
    signed_in_at: Option<SystemTime>,
}

/// Manages Claude Desktop credential snapshots, quota polling, and session/SSH sync.
pub struct ClaudeDesktopSwitcher {
    store_dir: PathBuf,
    desktop: ClaudeDesktopDir,
    process: Arc<dyn DesktopProcessController>,
    api: Arc<dyn QuotaApiClient>,
    ssh: Arc<dyn SshRunner>,
    clock: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    tracking: Mutex<RuntimeTracking>,
    /// Accounts whose usage is being fetched right now.
    in_flight: Mutex<HashSet<String>>,
    weekly_bottleneck_enabled: std::sync::atomic::AtomicBool,
    gauge_thresholds: std::sync::Mutex<QuotaThresholds>,
}

impl ClaudeDesktopSwitcher {
    pub fn new(
        store_dir: PathBuf,
        desktop: ClaudeDesktopDir,
        process: Arc<dyn DesktopProcessController>,
        api: Arc<dyn QuotaApiClient>,
        ssh: Arc<dyn SshRunner>,
    ) -> Self {
        Self {
            store_dir,
            desktop,
            process,
            api,
            ssh,
            clock: Arc::new(SystemTime::now),
            tracking: Mutex::new(RuntimeTracking::default()),
            in_flight: Mutex::new(HashSet::new()),
            weekly_bottleneck_enabled: std::sync::atomic::AtomicBool::new(true),
            gauge_thresholds: Mutex::new(QuotaThresholds::default()),
        }
    }

    /// Sets whether the weekly-bottleneck gauge mode applies to Claude plans.
    pub fn set_weekly_bottleneck_enabled(&self, enabled: bool) {
        self.weekly_bottleneck_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    /// Sets the shared gauge thresholds (ring/fill × warning/critical) used
    /// when building account quota icons.
    pub fn set_gauge_thresholds(&self, thresholds: QuotaThresholds) {
        if let Ok(mut current) = self.gauge_thresholds.lock() {
            *current = thresholds.sanitized();
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Fn() -> SystemTime + Send + Sync>) -> Self {
        self.clock = clock;
        self
    }

    #[cfg(unix)]
    pub fn system(store_dir: PathBuf) -> Result<Self, SwitcherError> {
        let desktop =
            ClaudeDesktopDir::default_for_os().ok_or(SwitcherError::StorageUnavailable)?;
        let api =
            crate::source::HttpQuotaApiClient::new().map_err(|_| SwitcherError::ApiUnavailable)?;
        Ok(Self::new(
            store_dir,
            desktop,
            crate::process::default_process_controller(),
            Arc::new(api),
            Arc::new(crate::ssh_import::SystemSshRunner),
        ))
    }

    fn state_path(&self) -> PathBuf {
        self.store_dir.join("state.json")
    }

    fn lock_path(&self) -> PathBuf {
        self.store_dir.join("operation.lock")
    }

    fn profile_dir(&self, uuid: &str) -> PathBuf {
        self.store_dir.join("accounts").join(uuid)
    }

    fn backups_dir(&self) -> PathBuf {
        self.store_dir.join("backups")
    }

    fn now(&self) -> SystemTime {
        (self.clock)()
    }

    fn now_ms(&self) -> Result<i64, SwitcherError> {
        let ms = self
            .now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| SwitcherError::StorageUnavailable)?
            .as_millis();
        i64::try_from(ms).map_err(|_| SwitcherError::StorageUnavailable)
    }

    fn try_operation_lock(&self) -> Result<Option<File>, SwitcherError> {
        create_private_dir_all(&self.store_dir).map_err(|_| SwitcherError::StorageUnavailable)?;
        let mut opts = fs::OpenOptions::new();
        opts.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let file = opts
            .open(self.lock_path())
            .map_err(|_| SwitcherError::StorageUnavailable)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(_)) => Err(SwitcherError::StorageUnavailable),
        }
    }

    fn acquire_operation_lock(&self) -> Result<File, SwitcherError> {
        self.lock_within(ACTION_LOCK_WAIT)
    }

    fn lock_within(&self, wait: Duration) -> Result<File, SwitcherError> {
        let start = Instant::now();
        loop {
            if let Some(file) = self.try_operation_lock()? {
                return Ok(file);
            }
            if start.elapsed() >= wait {
                return Err(SwitcherError::OperationInProgress);
            }
            thread::sleep(Duration::from_millis(25));
        }
    }

    fn load_state(&self) -> Result<PersistedState, SwitcherError> {
        match fs::read(self.state_path()) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|_| SwitcherError::StorageUnavailable)
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(PersistedState::default()),
            Err(_) => Err(SwitcherError::StorageUnavailable),
        }
    }

    fn save_state(&self, state: &PersistedState) -> Result<(), SwitcherError> {
        let data =
            serde_json::to_vec_pretty(state).map_err(|_| SwitcherError::StorageUnavailable)?;
        write_file_atomic(&self.state_path(), &data).map_err(|_| SwitcherError::StorageUnavailable)
    }

    fn read_active_account(&self) -> Result<Option<String>, SwitcherError> {
        match self.desktop.active_account() {
            Ok(id) => Ok(id),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(SwitcherError::InvalidConfig),
        }
    }

    fn notice_sign_in(&self, active: Option<&str>, now: SystemTime) {
        // On the first look, a recently-written cookie file is evidence of a
        // sign-in the process never observed; seed signed_in_at from its
        // mtime so settle_sign_in waits for the Chromium commit flush.
        let recent_cookie_at = if active.is_some() {
            self.desktop
                .cookie_files()
                .iter()
                .filter_map(|path| fs::metadata(path).and_then(|m| m.modified()).ok())
                .max()
                .filter(|mtime| {
                    now.duration_since(*mtime)
                        .is_ok_and(|age| age < COOKIE_COMMIT_EVERY + COOKIE_SLACK)
                })
        } else {
            None
        };
        if let Ok(mut tracking) = self.tracking.lock() {
            if tracking.looked
                && let Some(id) = active
                && tracking.last_seen_active.as_deref() != Some(id)
            {
                tracking.signed_in_at = Some(now);
            } else if !tracking.looked
                && tracking.signed_in_at.is_none()
                && let Some(mtime) = recent_cookie_at
            {
                tracking.signed_in_at = Some(mtime);
            }
            tracking.last_seen_active = active.map(ToOwned::to_owned);
            tracking.looked = true;
        }
    }

    fn record_active_without_sign_in(&self, active: Option<&str>) {
        if let Ok(mut tracking) = self.tracking.lock() {
            tracking.last_seen_active = active.map(ToOwned::to_owned);
            tracking.looked = true;
        }
    }

    fn clear_signed_in_at(&self) {
        if let Ok(mut tracking) = self.tracking.lock() {
            tracking.signed_in_at = None;
        }
    }

    fn settle_sign_in(&self) {
        let since = self
            .tracking
            .lock()
            .ok()
            .and_then(|tracking| tracking.signed_in_at);
        let Some(since) = since else {
            return;
        };
        if !self.process.is_running() {
            return;
        }
        let max_wait = COOKIE_COMMIT_EVERY + COOKIE_SLACK;
        let real_start = Instant::now();
        while self.process.is_running()
            && !cookies_saved(&self.desktop, since, self.now())
            && real_start.elapsed() < max_wait
        {
            thread::sleep(Duration::from_millis(500));
        }
    }

    fn build_view(&self, state: &PersistedState, active: Option<&str>) -> SwitcherStateView {
        let now = self.now();
        let accounts = state
            .accounts
            .iter()
            .map(|acct| {
                let usage = acct.usage.as_ref().map(|u| u.current(now));
                let five_hour = usage.as_ref().and_then(|u| u.session);
                let seven_day = usage.as_ref().and_then(|u| u.weekly);
                let bottleneck = self
                    .weekly_bottleneck_enabled
                    .load(std::sync::atomic::Ordering::Relaxed)
                    && resolve_weekly_bottleneck(five_hour, seven_day, false);
                let thresholds = self.gauge_thresholds.lock().map(|t| *t).unwrap_or_default();
                let quota_icon = QuotaIconPlan::from_usage_with_thresholds(
                    five_hour, seven_day, bottleneck, thresholds,
                );
                SwitcherAccount {
                    uuid: acct.uuid.clone(),
                    org_uuid: acct.org_uuid.clone(),
                    display_name: acct.display_name.clone(),
                    email: acct.email.clone(),
                    plan: acct.plan.clone(),
                    active: active == Some(acct.uuid.as_str()),
                    usage,
                    problem: acct.problem,
                    quota_icon,
                }
            })
            .collect();
        SwitcherStateView {
            accounts,
            active_account_id: active.map(ToOwned::to_owned),
            ssh_import: state.ssh_import,
            last_switch_at: state.last_switch_at.clone(),
            desktop_running: self.desktop_running(),
            persist_failed: false,
            relaunch_failed: false,
            sync_issues: Vec::new(),
        }
    }

    fn token_for(&self, uuid: &str, active: Option<&str>) -> Result<String, SourceError> {
        let config_path = if active == Some(uuid) {
            self.desktop.config_path()
        } else {
            self.profile_dir(uuid).join("config.json")
        };
        let now_ms = self.now_ms().map_err(|_| SourceError::Unavailable)?;
        access_token_from_config(&config_path, uuid, now_ms)
    }

    /// Reads current switcher state and active Desktop account; auto-discovers any newly
    /// signed-in account via `/api/oauth/profile`, saves its initial snapshot, and fetches usage.
    pub fn get_state(&self) -> Result<SwitcherStateView, SwitcherError> {
        let active = self.read_active_account()?;
        let now = self.now();
        self.notice_sign_in(active.as_deref(), now);

        if self.has_pending_journal()
            && let Some(_lock) = self.try_operation_lock()?
            // Under the lock: an operation may just have reopened Desktop.
            && !self.desktop_running()
        {
            // Operations retry and report a failed recovery.
            let _ = self.recover_interrupted();
        }
        let active = self.read_active_account()?;

        if let Some(ref uuid) = active {
            self.register_active(uuid, Duration::ZERO)?;
        }
        let state = self.load_state()?;
        Ok(self.build_view(&state, active.as_deref()))
    }

    fn restart_desktop(
        &self,
        launch: &DesktopLaunch,
        fallback_exe: Option<&Path>,
    ) -> Result<(), SwitcherError> {
        let exe = launch.exe.as_deref().or(fallback_exe);
        self.process.start(exe, &launch.args).map_err(Into::into)
    }

    /// Enables or disables automatic SSH chat discovery during switches and imports.
    pub fn set_ssh_import(&self, enabled: bool) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        let active = self.read_active_account()?;
        let mut state = self.load_state()?;
        state.ssh_import = enabled;
        self.save_state(&state)?;
        Ok(self.build_view(&state, active.as_deref()))
    }
}

fn account_from_profile(
    profile: AccountProfile,
    usage: Option<AccountUsage>,
    problem: Option<AccountProblem>,
) -> PersistedAccount {
    PersistedAccount {
        uuid: profile.uuid,
        org_uuid: profile.org_uuid,
        display_name: profile.display_name,
        email: profile.email,
        plan: profile.plan,
        usage,
        problem,
    }
}

fn is_registered(state: &PersistedState, uuid: &str) -> bool {
    state.accounts.iter().any(|a| a.uuid == uuid)
}

fn is_valid_account_id(id: &str) -> bool {
    !id.is_empty()
        && id != "."
        && id != ".."
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether the account's cached usage was checked within the automatic TTL.
fn usage_is_fresh(state: &PersistedState, uuid: &str, now: SystemTime) -> bool {
    let Some(account) = state.accounts.iter().find(|a| a.uuid == uuid) else {
        return false;
    };
    let Some(usage) = account.usage.as_ref() else {
        return false;
    };
    let Ok(checked_at) = DateTime::parse_from_rfc3339(&usage.checked_at) else {
        return false;
    };
    let now_dt: DateTime<Utc> = now.into();
    let checked_dt = checked_at.with_timezone(&Utc);
    now_dt
        .signed_duration_since(checked_dt)
        .to_std()
        .is_ok_and(|age| age < AUTO_REFRESH_FRESH_TTL)
}

fn format_rfc3339(time: SystemTime) -> String {
    let dt: DateTime<Utc> = time.into();
    dt.to_rfc3339()
}

#[cfg(test)]
mod tests;
