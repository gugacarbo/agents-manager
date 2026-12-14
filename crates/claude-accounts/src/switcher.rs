use crate::desktop::{
    COOKIE_COMMIT_EVERY, COOKIE_SLACK, ClaudeDesktopDir, DesktopLaunch, DesktopProcessController,
    ProcessError, cookies_saved, create_private_dir_all, write_file_atomic,
};
use crate::quota_icon::{QuotaIconPlan, QuotaThresholds, resolve_weekly_bottleneck};
use crate::sessions::sync_sessions;
use crate::snapshots::{backup, clear_sign_in, restore_backup, restore_profile, save_profile};
use crate::source::{
    AccountProfile, QuotaApiClient, QuotaWindows, SourceError, access_token_from_config,
};
use crate::spaces::sync_spaces;
use crate::ssh_import::{
    SshRunner, fetch_ssh_chats, keep_failed_hosts, load_ssh_cache, save_ssh_cache, tidy_chats,
    write_ssh_chats,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::fmt;
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SIGNED_OUT_PROBLEM: &str = "signed out, add it again";
const BASE_BACKOFF: Duration = Duration::from_secs(120);
const MAX_BACKOFF: Duration = Duration::from_secs(1800);
const SSH_SWITCH_WAIT: Duration = Duration::from_secs(20);
const SSH_IMPORT_WAIT: Duration = Duration::from_secs(90);
/// Automatic refreshes reuse a usage snapshot checked within this window.
/// The tray loop and the automatic quota queries share one fetch per account
/// instead of duplicating upstream calls when both fire in the same minute.
const AUTO_REFRESH_FRESH_TTL: Duration = Duration::from_secs(60);
/// Rollback-quarantine buckets kept under `backups/rollback-quarantine/`.
/// Pruning drops older buckets even when they hold a user's quarantined
/// rescue file — that rescue is lost past this bound, deliberately kept
/// conservative (10) so quarantine cannot grow without limit.
const QUARANTINE_KEEP_BUCKETS: usize = 10;

#[derive(Clone, Debug, Deserialize, Serialize, Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsage {
    pub session: Option<f64>,
    pub session_reset: Option<String>,
    pub weekly: Option<f64>,
    pub weekly_reset: Option<String>,
    pub checked_at: String,
}

impl AccountUsage {
    fn from_windows(windows: QuotaWindows, now: SystemTime) -> Self {
        Self {
            session: windows.five_hour.as_ref().and_then(|w| w.utilization),
            session_reset: windows.five_hour.and_then(|w| w.resets_at),
            weekly: windows.seven_day.as_ref().and_then(|w| w.utilization),
            weekly_reset: windows.seven_day.and_then(|w| w.resets_at),
            checked_at: format_rfc3339(now),
        }
    }

    /// Zeroes out windows whose reset timestamp has already elapsed.
    pub fn current(&self, now: SystemTime) -> Self {
        let mut copy = self.clone();
        let now_dt: DateTime<Utc> = now.into();
        if let Some(ref reset) = copy.session_reset
            && let Ok(dt) = DateTime::parse_from_rfc3339(reset)
            && now_dt > dt.with_timezone(&Utc)
            && copy.session.is_some()
        {
            copy.session = Some(0.0);
        }
        if let Some(ref reset) = copy.weekly_reset
            && let Ok(dt) = DateTime::parse_from_rfc3339(reset)
            && now_dt > dt.with_timezone(&Utc)
            && copy.weekly.is_some()
        {
            copy.weekly = Some(0.0);
        }
        copy
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SwitcherAccount {
    pub uuid: String,
    pub org_uuid: String,
    pub display_name: String,
    pub email: String,
    pub plan: String,
    pub active: bool,
    pub usage: Option<AccountUsage>,
    pub problem: Option<String>,
    pub quota_icon: QuotaIconPlan,
}

#[derive(Clone, Debug, Deserialize, Serialize, Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SwitcherStateView {
    pub accounts: Vec<SwitcherAccount>,
    pub active_account_id: Option<String>,
    pub ssh_import: bool,
    pub last_switch_at: Option<String>,
    pub desktop_running: bool,
    pub persist_failed: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SwitcherError {
    StorageUnavailable,
    KeyringUnavailable,
    OperationInProgress,
    AccountNotFound,
    CannotRemoveActiveAccount,
    ProfileSnapshotMissing,
    Unauthenticated,
    RateLimited,
    ApiUnavailable,
    DesktopNotFound,
    DesktopQuitFailed,
    DesktopLaunchFailed,
    InvalidConfig,
    SshImportFailed,
    RollbackFailed,
}

impl fmt::Display for SwitcherError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StorageUnavailable => write!(f, "switcher storage is unavailable"),
            Self::KeyringUnavailable => write!(f, "desktop keyring is unavailable"),
            Self::OperationInProgress => write!(f, "an operation is already in progress"),
            Self::AccountNotFound => write!(f, "account not found"),
            Self::CannotRemoveActiveAccount => write!(f, "cannot remove the active account"),
            Self::ProfileSnapshotMissing => write!(f, "no saved sign-in snapshot for account"),
            Self::Unauthenticated => write!(f, "no valid sign-in found"),
            Self::RateLimited => write!(f, "rate limited by Anthropic API"),
            Self::ApiUnavailable => write!(f, "Anthropic API is unavailable"),
            Self::DesktopNotFound => write!(f, "could not find the Claude Desktop app"),
            Self::DesktopQuitFailed => write!(f, "Claude Desktop did not quit in time"),
            Self::DesktopLaunchFailed => write!(f, "could not launch Claude Desktop"),
            Self::InvalidConfig => write!(f, "Claude Desktop config is unreadable or invalid"),
            Self::SshImportFailed => write!(f, "SSH chat import failed"),
            Self::RollbackFailed => {
                write!(f, "could not roll back the previous sign-in state")
            }
        }
    }
}

impl std::error::Error for SwitcherError {}

impl From<ProcessError> for SwitcherError {
    fn from(err: ProcessError) -> Self {
        match err {
            ProcessError::NotFound => Self::DesktopNotFound,
            ProcessError::QuitTimeout => Self::DesktopQuitFailed,
            ProcessError::LaunchFailed => Self::DesktopLaunchFailed,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct PersistedAccount {
    uuid: String,
    org_uuid: String,
    display_name: String,
    email: String,
    plan: String,
    usage: Option<AccountUsage>,
    problem: Option<String>,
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

    fn spaces_seen_path(&self) -> PathBuf {
        self.store_dir.join("spaces-seen.json")
    }

    fn ssh_cache_path(&self) -> PathBuf {
        self.store_dir.join("ssh-chats.json")
    }

    fn superseded_dir(&self) -> PathBuf {
        self.store_dir.join("superseded-chats")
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
        self.try_operation_lock()?
            .ok_or(SwitcherError::OperationInProgress)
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
                    problem: acct.problem.clone(),
                    quota_icon,
                }
            })
            .collect();
        SwitcherStateView {
            accounts,
            active_account_id: active.map(ToOwned::to_owned),
            ssh_import: state.ssh_import,
            last_switch_at: state.last_switch_at.clone(),
            desktop_running: self.process.is_running(),
            persist_failed: false,
        }
    }

    fn is_rate_limited(&self, state: &PersistedState, uuid: &str, now_ms: i64) -> bool {
        state
            .backoff_until_ms
            .get(uuid)
            .is_some_and(|&until_ms| now_ms < until_ms)
    }

    fn record_rate_limit(
        &self,
        state: &mut PersistedState,
        uuid: &str,
        retry_after_secs: Option<u64>,
        now_ms: i64,
    ) {
        let strikes = state.strikes.entry(uuid.to_owned()).or_insert(0);
        *strikes = strikes.saturating_add(1);
        let wait = match retry_after_secs {
            Some(secs) if secs > 0 => Duration::from_secs(secs),
            _ => {
                let shift = (*strikes - 1).min(10);
                let factor = 1u32.checked_shl(shift).unwrap_or(u32::MAX);
                BASE_BACKOFF
                    .checked_mul(factor)
                    .unwrap_or(MAX_BACKOFF)
                    .min(MAX_BACKOFF)
            }
        };
        let wait_ms = i64::try_from(wait.as_millis()).unwrap_or(i64::MAX);
        state
            .backoff_until_ms
            .insert(uuid.to_owned(), now_ms.saturating_add(wait_ms));
    }

    fn clear_rate_limit(&self, state: &mut PersistedState, uuid: &str) {
        state.strikes.remove(uuid);
        state.backoff_until_ms.remove(uuid);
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

    fn auto_discover_active(
        &self,
        state: &mut PersistedState,
        active_uuid: &str,
    ) -> Result<bool, SwitcherError> {
        if !is_valid_account_id(active_uuid) || state.accounts.iter().any(|a| a.uuid == active_uuid)
        {
            return Ok(false);
        }
        let now_ms = self.now_ms()?;
        if self.is_rate_limited(state, active_uuid, now_ms) {
            return Ok(false);
        }
        let Ok(token) = self.token_for(active_uuid, Some(active_uuid)) else {
            return Ok(false);
        };
        let profile = match self.api.fetch_profile(&token) {
            Ok(profile) => profile,
            Err(SourceError::RateLimited { retry_after_secs }) => {
                self.record_rate_limit(state, active_uuid, retry_after_secs, now_ms);
                return Ok(true);
            }
            Err(_) => return Ok(false),
        };
        if profile.uuid != active_uuid || !is_valid_account_id(&profile.org_uuid) {
            return Ok(false);
        }

        let mut usage = None;
        let mut problem = None;
        match self.api.fetch_usage(&token) {
            Ok(windows) => {
                usage = Some(AccountUsage::from_windows(windows, self.now()));
                self.clear_rate_limit(state, active_uuid);
            }
            Err(SourceError::RateLimited { retry_after_secs }) => {
                self.record_rate_limit(state, active_uuid, retry_after_secs, now_ms);
            }
            Err(SourceError::Unauthenticated) => {
                problem = Some(SIGNED_OUT_PROBLEM.to_owned());
            }
            Err(_) => {}
        }

        // Copying cookies while Desktop is still flushing a fresh sign-in
        // can capture a torn snapshot; wait for the commit like switches do.
        self.settle_sign_in();
        if save_profile(&self.desktop, &self.profile_dir(active_uuid)).is_err() {
            return Err(SwitcherError::StorageUnavailable);
        }

        state
            .accounts
            .push(account_from_profile(profile, usage, problem));
        Ok(true)
    }

    /// Reads current switcher state and active Desktop account; auto-discovers any newly
    /// signed-in account via `/api/oauth/profile`, saves its initial snapshot, and fetches usage.
    pub fn get_state(&self) -> Result<SwitcherStateView, SwitcherError> {
        let active = self.read_active_account()?;
        let now = self.now();
        self.notice_sign_in(active.as_deref(), now);

        let mut state = self.load_state()?;
        if let Some(ref uuid) = active
            && !state.accounts.iter().any(|a| a.uuid == *uuid)
            && let Some(_lock) = self.try_operation_lock()?
        {
            state = self.load_state()?;
            if self.auto_discover_active(&mut state, uuid)? {
                self.save_state(&state)?;
            }
        }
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

    fn run_ssh_fetch(&self, timeout: Duration) {
        let (fresh, failed) = fetch_ssh_chats(
            &*self.ssh,
            self.desktop.dir(),
            &self.desktop.sessions_dir(),
            timeout,
        );
        let merged = if failed.is_empty() {
            fresh
        } else {
            let cached = load_ssh_cache(&self.ssh_cache_path()).unwrap_or_default();
            keep_failed_hosts(fresh, &cached, &failed)
        };
        let _ = save_ssh_cache(&self.ssh_cache_path(), &merged);
    }

    fn sync_target_chats(&self, account: &PersistedAccount) -> Result<(), SwitcherError> {
        if !is_valid_account_id(&account.uuid) || !is_valid_account_id(&account.org_uuid) {
            return Err(SwitcherError::InvalidConfig);
        }
        sync_sessions(
            &self.desktop.sessions_dir(),
            &account.uuid,
            &account.org_uuid,
        )
        .map_err(|_| SwitcherError::StorageUnavailable)?;
        sync_spaces(
            &self.desktop.spaces_dir(),
            &account.uuid,
            &account.org_uuid,
            &self.spaces_seen_path(),
        )
        .map_err(|_| SwitcherError::StorageUnavailable)?;
        Ok(())
    }

    fn import_ssh_and_tidy(
        &self,
        ssh_import: bool,
        account: &PersistedAccount,
    ) -> Result<(), SwitcherError> {
        if !is_valid_account_id(&account.uuid) || !is_valid_account_id(&account.org_uuid) {
            return Err(SwitcherError::InvalidConfig);
        }
        let chats = if ssh_import {
            load_ssh_cache(&self.ssh_cache_path()).unwrap_or_default()
        } else {
            Vec::new()
        };
        if !chats.is_empty() {
            let now_dt: DateTime<Utc> = self.now().into();
            write_ssh_chats(
                &self.desktop.sessions_dir(),
                &account.uuid,
                &account.org_uuid,
                &chats,
                now_dt,
            )
            .map_err(|_| SwitcherError::StorageUnavailable)?;
        }
        tidy_chats(
            &self.desktop.sessions_dir(),
            &self.superseded_dir(),
            &account.uuid,
            &account.org_uuid,
            &chats,
        )
        .map_err(|_| SwitcherError::StorageUnavailable)?;
        Ok(())
    }

    /// Re-checks Desktop is really closed right before mutating files; if it
    /// was reopened externally between quit() and the mutation, quit again
    /// (or fail, which triggers rollback) instead of racing Electron.
    fn ensure_desktop_quit(&self) -> Result<(), SwitcherError> {
        if self.process.is_running() {
            self.process.quit()?;
        }
        Ok(())
    }

    /// Captures the session/space files a switch or import may overwrite, so
    /// a failed mutation can undo those side effects along with the backup.
    fn snapshot_mutation_side_effects(
        &self,
        account: &PersistedAccount,
    ) -> Result<MutationSnapshot, SwitcherError> {
        // Stamp the capture before reading anything: files that appear after
        // this instant were not captured and must never be deleted on
        // rollback (they are quarantined instead, see MutationSnapshot).
        let captured_at = SystemTime::now();
        let captured_ms = captured_at
            .duration_since(UNIX_EPOCH)
            .map(|age| age.as_millis())
            .unwrap_or_default();
        let quarantine_root = self.backups_dir().join("rollback-quarantine");
        // Bound quarantine growth at capture time (best effort: a prune
        // failure must not abort the mutation before it even starts).
        let _ = prune_quarantine_buckets(&quarantine_root, QUARANTINE_KEEP_BUCKETS);
        let mut snapshot = MutationSnapshot {
            captured_at,
            quarantine_dir: Some(
                quarantine_root.join(format!("{captured_ms}-{}", std::process::id())),
            ),
            ..MutationSnapshot::default()
        };
        if !is_valid_account_id(&account.uuid) || !is_valid_account_id(&account.org_uuid) {
            // Never resolve (or later recreate) paths from untrusted ids.
            return Ok(snapshot);
        }
        for root in [self.desktop.sessions_dir(), self.desktop.spaces_dir()] {
            let dir = root.join(&account.uuid).join(&account.org_uuid);
            let mut files = HashMap::new();
            collect_snapshot_files(&dir, &mut files);
            snapshot.dirs.push((dir, files));
        }
        let seen = self.spaces_seen_path();
        snapshot.files.insert(seen.clone(), fs::read(&seen).ok());
        Ok(snapshot)
    }

    /// Restores the sign-in backup and any captured session/space files,
    /// then relaunches Desktop. A restore failure is reported distinctly
    /// ([`SwitcherError::RollbackFailed`]) instead of being swallowed.
    fn rollback_mutation(
        &self,
        backup_dir: &Path,
        launch: &DesktopLaunch,
        fallback_exe: Option<&Path>,
        snapshot: Option<&MutationSnapshot>,
    ) -> Result<(), SwitcherError> {
        let restored = restore_backup(&self.desktop, backup_dir);
        let side_restored = match snapshot {
            Some(snapshot) => snapshot.restore(),
            None => Ok(()),
        };
        // Relaunch even when the restore failed so Desktop is not stranded.
        let _ = self.restart_desktop(launch, fallback_exe);
        if restored.is_err() || side_restored.is_err() {
            return Err(SwitcherError::RollbackFailed);
        }
        Ok(())
    }

    /// Saves the currently signed-in account snapshot, clears Desktop sign-in, and relaunches Desktop.
    pub fn add_account(&self) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        let mut state = self.load_state()?;

        if let Some(uuid) = self.read_active_account()?
            && !state.accounts.iter().any(|a| a.uuid == uuid)
            && self.auto_discover_active(&mut state, &uuid)?
        {
            self.save_state(&state)?;
        }

        self.settle_sign_in();
        let launch = self.process.restart_launch();
        if let Some(ref exe) = launch.exe {
            state.app_exe = Some(exe.clone());
            self.save_state(&state)?;
        }

        self.process.quit()?;
        self.clear_signed_in_at();

        let bk = backup(&self.desktop, &self.backups_dir())
            .map_err(|_| SwitcherError::StorageUnavailable)?;

        let mutation = (|| -> Result<(), SwitcherError> {
            self.ensure_desktop_quit()?;
            let active = self.read_active_account()?;
            if let Some(ref uuid) = active {
                if !is_valid_account_id(uuid) {
                    return Err(SwitcherError::InvalidConfig);
                }
                save_profile(&self.desktop, &self.profile_dir(uuid))
                    .map_err(|_| SwitcherError::StorageUnavailable)?;
            }
            clear_sign_in(&self.desktop).map_err(|_| SwitcherError::StorageUnavailable)?;
            Ok(())
        })();

        if let Err(err) = mutation {
            return match self.rollback_mutation(&bk, &launch, state.app_exe.as_deref(), None) {
                Ok(()) => Err(err),
                Err(rollback_err) => Err(rollback_err),
            };
        }

        // The mutation is already effective; a relaunch failure leaves
        // Desktop closed but must not be reported as a failed switch.
        let _ = self.restart_desktop(&launch, state.app_exe.as_deref());
        let active = self.read_active_account()?;
        self.record_active_without_sign_in(active.as_deref());
        Ok(self.build_view(&state, active.as_deref()))
    }

    /// Switches Claude Desktop to `account_id`, backing up and rolling back on error.
    pub fn switch_account(&self, account_id: &str) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        if !is_valid_account_id(account_id) {
            return Err(SwitcherError::AccountNotFound);
        }
        let mut state = self.load_state()?;
        let target = state
            .accounts
            .iter()
            .find(|a| a.uuid == account_id)
            .cloned()
            .ok_or(SwitcherError::AccountNotFound)?;

        let current_active = self.read_active_account()?;
        if current_active.as_deref() == Some(account_id) {
            return Ok(self.build_view(&state, current_active.as_deref()));
        }
        if !self.profile_dir(account_id).join("config.json").is_file() {
            return Err(SwitcherError::ProfileSnapshotMissing);
        }

        self.settle_sign_in();
        if state.ssh_import {
            self.run_ssh_fetch(SSH_SWITCH_WAIT);
        }

        let launch = self.process.restart_launch();
        if let Some(ref exe) = launch.exe {
            state.app_exe = Some(exe.clone());
            self.save_state(&state)?;
        }

        self.process.quit()?;
        self.clear_signed_in_at();

        let bk = backup(&self.desktop, &self.backups_dir())
            .map_err(|_| SwitcherError::StorageUnavailable)?;
        let snapshot = self.snapshot_mutation_side_effects(&target)?;

        let mutation = (|| -> Result<(), SwitcherError> {
            self.ensure_desktop_quit()?;
            let active = self.read_active_account()?;
            if active.as_deref() != Some(account_id) {
                if let Some(ref prev) = active {
                    if !is_valid_account_id(prev) {
                        return Err(SwitcherError::InvalidConfig);
                    }
                    save_profile(&self.desktop, &self.profile_dir(prev))
                        .map_err(|_| SwitcherError::StorageUnavailable)?;
                }
                restore_profile(&self.desktop, &self.profile_dir(account_id))
                    .map_err(|_| SwitcherError::StorageUnavailable)?;
                self.sync_target_chats(&target)?;
                self.import_ssh_and_tidy(state.ssh_import, &target)?;
            }
            Ok(())
        })();

        if let Err(err) = mutation {
            return match self.rollback_mutation(
                &bk,
                &launch,
                state.app_exe.as_deref(),
                Some(&snapshot),
            ) {
                Ok(()) => Err(err),
                Err(rollback_err) => Err(rollback_err),
            };
        }

        state.last_switch_at = Some(format_rfc3339(self.now()));
        let persist_result = self.save_state(&state);

        // The switch is already effective in the Desktop directory. A
        // relaunch failure leaves Desktop closed but is not a failed
        // switch; a persist failure is retried after relaunching via the
        // persisted executable and only then reported.
        let restart_result = self.restart_desktop(&launch, state.app_exe.as_deref());
        if persist_result.is_err() {
            // Desktop was relaunched with the new account: the switch is
            // effective even if persisting state keeps failing. Report the
            // consistent view (desktop_running republished by build_view)
            // instead of an error for a completed switch. One retry was
            // already attempted implicitly by the save below after refresh.
            let _ = self.save_state(&state);
        }
        let _ = restart_result;
        let _ = self.refresh_account_in_state(&mut state, account_id, Some(account_id), false);
        // The post-relaunch persist outcome: only this failed save (after
        // the relaunch retry above) marks the returned view.
        let persist_failed = self.save_state(&state).is_err();

        let active = self.read_active_account()?;
        self.record_active_without_sign_in(active.as_deref());
        let mut view = self.build_view(&state, active.as_deref());
        view.persist_failed = persist_failed;
        Ok(view)
    }

    fn map_source_error(
        &self,
        state: &mut PersistedState,
        uuid: &str,
        now_ms: i64,
        err: SourceError,
    ) -> Result<Option<SwitcherError>, SwitcherError> {
        match err {
            SourceError::Unauthenticated => {
                if let Some(acct) = state.accounts.iter_mut().find(|a| a.uuid == uuid) {
                    acct.problem = Some(SIGNED_OUT_PROBLEM.to_owned());
                }
                Ok(None)
            }
            SourceError::KeyringUnavailable => Err(SwitcherError::KeyringUnavailable),
            SourceError::RateLimited { retry_after_secs } => {
                self.record_rate_limit(state, uuid, retry_after_secs, now_ms);
                Ok(Some(SwitcherError::RateLimited))
            }
            SourceError::Unavailable => Ok(Some(SwitcherError::ApiUnavailable)),
            SourceError::Incompatible => Ok(Some(SwitcherError::InvalidConfig)),
        }
    }

    fn refresh_account_in_state(
        &self,
        state: &mut PersistedState,
        uuid: &str,
        active: Option<&str>,
        force: bool,
    ) -> Result<Option<SwitcherError>, SwitcherError> {
        let now_ms = self.now_ms()?;
        if self.is_rate_limited(state, uuid, now_ms) {
            return Ok(Some(SwitcherError::RateLimited));
        }
        if !force && usage_is_fresh(state, uuid, self.now()) {
            return Ok(None);
        }
        let token = match self.token_for(uuid, active) {
            Ok(token) => token,
            Err(err) => return self.map_source_error(state, uuid, now_ms, err),
        };

        match self.api.fetch_usage(&token) {
            Ok(windows) => {
                self.clear_rate_limit(state, uuid);
                let usage = AccountUsage::from_windows(windows, self.now());
                // Keep the switch's trailing refresh from refetching a just-fetched snapshot.
                if let Some(acct) = state.accounts.iter_mut().find(|a| a.uuid == uuid) {
                    acct.usage = Some(usage);
                    acct.problem = None;
                }
                Ok(None)
            }
            Err(err) => self.map_source_error(state, uuid, now_ms, err),
        }
    }

    /// Refreshes usage quotas for `account_id` (or all saved accounts when `None`) without
    /// requiring Claude Desktop to be closed. Automatic callers should use
    /// [`Self::refresh_quotas_automatic`]; `force` bypasses the freshness window.
    pub fn refresh_quotas(
        &self,
        account_id: Option<&str>,
    ) -> Result<SwitcherStateView, SwitcherError> {
        self.refresh_quotas_inner(account_id, false)
    }

    /// Refreshes quotas honoring the automatic freshness window: accounts
    /// checked within [`AUTO_REFRESH_FRESH_TTL`] keep their cached snapshot
    /// instead of fetching upstream again.
    pub fn refresh_quotas_automatic(
        &self,
        account_id: Option<&str>,
    ) -> Result<SwitcherStateView, SwitcherError> {
        self.refresh_quotas_inner(account_id, true)
    }

    fn refresh_quotas_inner(
        &self,
        account_id: Option<&str>,
        automatic: bool,
    ) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        let active = self.read_active_account()?;
        self.notice_sign_in(active.as_deref(), self.now());
        let mut state = self.load_state()?;

        let mut discovered_uuid: Option<String> = None;
        if let Some(ref uuid) = active
            && self.auto_discover_active(&mut state, uuid)?
        {
            discovered_uuid = Some(uuid.clone());
        }

        let target_ids: Vec<String> = match account_id {
            Some(id) => {
                if !state.accounts.iter().any(|a| a.uuid == id) {
                    if discovered_uuid.is_some() {
                        self.save_state(&state)?;
                    }
                    return Err(SwitcherError::AccountNotFound);
                }
                vec![id.to_owned()]
            }
            None => state
                .accounts
                .iter()
                .filter(|a| discovered_uuid.as_deref() != Some(a.uuid.as_str()))
                .map(|a| a.uuid.clone())
                .collect(),
        };

        let mut single_error: Option<SwitcherError> = None;
        for uuid in target_ids {
            match self.refresh_account_in_state(&mut state, &uuid, active.as_deref(), !automatic) {
                Ok(None) => {}
                Ok(Some(err)) => {
                    if account_id.is_some() && single_error.is_none() {
                        single_error = Some(err);
                    }
                }
                Err(err) => {
                    self.save_state(&state)?;
                    return Err(err);
                }
            }
        }
        self.save_state(&state)?;
        if let Some(err) = single_error {
            return Err(err);
        }
        Ok(self.build_view(&state, active.as_deref()))
    }

    /// Syncs sessions, spaces, and optional SSH chats into the currently signed-in account.
    pub fn import_chats(&self) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        let mut state = self.load_state()?;

        self.settle_sign_in();
        if state.ssh_import {
            self.run_ssh_fetch(SSH_IMPORT_WAIT);
        }

        let launch = self.process.restart_launch();
        if let Some(ref exe) = launch.exe {
            state.app_exe = Some(exe.clone());
            self.save_state(&state)?;
        }

        self.process.quit()?;
        self.clear_signed_in_at();

        let bk = backup(&self.desktop, &self.backups_dir())
            .map_err(|_| SwitcherError::StorageUnavailable)?;
        let snapshot = self
            .read_active_account()
            .ok()
            .flatten()
            .and_then(|active| {
                state
                    .accounts
                    .iter()
                    .find(|account| account.uuid == active)
                    .cloned()
            })
            .and_then(|acct| self.snapshot_mutation_side_effects(&acct).ok());

        let mutation = (|| -> Result<(), SwitcherError> {
            self.ensure_desktop_quit()?;
            let active = self
                .read_active_account()?
                .ok_or(SwitcherError::Unauthenticated)?;
            if !is_valid_account_id(&active) {
                return Err(SwitcherError::InvalidConfig);
            }
            let acct = state
                .accounts
                .iter()
                .find(|a| a.uuid == active)
                .cloned()
                .ok_or(SwitcherError::AccountNotFound)?;
            if !is_valid_account_id(&acct.uuid) || !is_valid_account_id(&acct.org_uuid) {
                return Err(SwitcherError::InvalidConfig);
            }
            save_profile(&self.desktop, &self.profile_dir(&active))
                .map_err(|_| SwitcherError::StorageUnavailable)?;
            self.sync_target_chats(&acct)?;
            self.import_ssh_and_tidy(state.ssh_import, &acct)?;
            Ok(())
        })();

        if let Err(err) = mutation {
            return match self.rollback_mutation(
                &bk,
                &launch,
                state.app_exe.as_deref(),
                snapshot.as_ref(),
            ) {
                Ok(()) => Err(err),
                Err(rollback_err) => Err(rollback_err),
            };
        }

        // Import is already effective; a relaunch failure is not a failure.
        let _ = self.restart_desktop(&launch, state.app_exe.as_deref());
        let active = self.read_active_account()?;
        Ok(self.build_view(&state, active.as_deref()))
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

    /// Deletes a saved account snapshot and removes it from `state.json`.
    /// Rejects removing the currently active account.
    pub fn remove_account(&self, account_id: &str) -> Result<SwitcherStateView, SwitcherError> {
        let _lock = self.acquire_operation_lock()?;
        if !is_valid_account_id(account_id) {
            return Err(SwitcherError::AccountNotFound);
        }
        let active = self.read_active_account()?;
        if active.as_deref() == Some(account_id) {
            return Err(SwitcherError::CannotRemoveActiveAccount);
        }
        let mut state = self.load_state()?;
        let prev_len = state.accounts.len();
        state.accounts.retain(|a| a.uuid != account_id);
        if state.accounts.len() == prev_len {
            return Err(SwitcherError::AccountNotFound);
        }
        self.clear_rate_limit(&mut state, account_id);

        // Persist state before deleting the snapshot: if saving fails,
        // nothing is removed and state.json never points at a missing dir.
        self.save_state(&state)?;
        let dir = self.profile_dir(account_id);
        match fs::remove_dir_all(&dir) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(SwitcherError::StorageUnavailable),
        }
        Ok(self.build_view(&state, active.as_deref()))
    }
}

/// Pre-mutation contents of the session/space files a switch may touch.
///
/// Rollback never deletes files that were not captured: a file created by
/// the mutation (or by the user) while the mutation ran is moved to a
/// dated quarantine bucket under the store backups dir, so its bytes stay
/// recoverable instead of being silently lost.
struct MutationSnapshot {
    dirs: Vec<(PathBuf, HashMap<PathBuf, Vec<u8>>)>,
    files: HashMap<PathBuf, Option<Vec<u8>>>,
    captured_at: SystemTime,
    quarantine_dir: Option<PathBuf>,
}

impl Default for MutationSnapshot {
    fn default() -> Self {
        Self {
            dirs: Vec::new(),
            files: HashMap::new(),
            captured_at: UNIX_EPOCH,
            quarantine_dir: None,
        }
    }
}

impl MutationSnapshot {
    fn quarantine_root(&self) -> PathBuf {
        if let Some(dir) = &self.quarantine_dir {
            return dir.clone();
        }
        // Manually built snapshots (unit tests) have no store dir; quarantine
        // next to the captured tree instead of deleting anything.
        let captured_ms = self
            .captured_at
            .duration_since(UNIX_EPOCH)
            .map(|age| age.as_millis())
            .unwrap_or_default();
        let stamp = format!("rollback-quarantine-{captured_ms}-{}", std::process::id());
        if let Some((dir, _)) = self.dirs.first()
            && let Some(root) = dir.parent().and_then(Path::parent)
        {
            return root.join(stamp);
        }
        if let Some(path) = self.files.keys().next()
            && let Some(parent) = path.parent()
        {
            return parent.join(stamp);
        }
        PathBuf::from(stamp)
    }

    fn quarantine_file(&self, dest: &Path, source: &Path) -> io::Result<()> {
        if let Some(parent) = dest.parent() {
            create_private_dir_all(parent)?;
        }
        match fs::rename(source, dest) {
            Ok(()) => Ok(()),
            Err(err) if is_cross_device(&err) => self.quarantine_copy_fallback(dest, source),
            Err(err) => Err(err),
        }
    }

    /// Cross-filesystem fallback (store and `~/.config/claude` on distinct
    /// mounts): copy, verify size + FNV-1a hash, and only then remove the
    /// origin — a failed copy/verify never loses the only bytes.
    fn quarantine_copy_fallback(&self, dest: &Path, source: &Path) -> io::Result<()> {
        if let Some(parent) = dest.parent() {
            create_private_dir_all(parent)?;
        }
        let metadata = fs::symlink_metadata(source)?;
        if metadata.is_dir() {
            // Empty dir (swept as residue): recreating it is enough —
            // `fs::copy` on a dir would fail spuriously on EXDEV.
            fs::create_dir_all(dest)?;
            return fs::remove_dir(source);
        }
        if metadata.file_type().is_symlink() {
            let target = fs::read_link(source)?;
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&target, dest)?;
            }
            #[cfg(not(unix))]
            {
                let _ = target;
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "cross-device symlink quarantine requires unix",
                ));
            }
            // Verify the recreated link points where the origin did.
            if fs::read_link(dest)? != target {
                let _ = fs::remove_file(dest);
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "quarantine symlink verification failed",
                ));
            }
            return fs::remove_file(source);
        }
        fs::copy(source, dest)?;
        let (src_size, src_hash) = file_size_and_hash(source)?;
        let (dst_size, dst_hash) = file_size_and_hash(dest)?;
        if src_size != dst_size || src_hash != dst_hash {
            let _ = fs::remove_file(dest);
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "quarantine copy verification failed",
            ));
        }
        fs::remove_file(source)
    }

    /// Copy (never rename/remove) the current contents of a captured path
    /// to quarantine when they differ from the captured bytes: the path is
    /// about to be rewritten with the captured content, so without this
    /// copy whatever the user wrote during the mutation would be lost
    /// same-path. The origin stays in place for the atomic rewrite.
    fn preserve_current_if_different(
        &self,
        dest: &Path,
        source: &Path,
        captured: &[u8],
    ) -> io::Result<()> {
        let current = match fs::read(source) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err),
        };
        if current == captured {
            return Ok(());
        }
        if let Some(parent) = dest.parent() {
            create_private_dir_all(parent)?;
        }
        fs::copy(source, dest)?;
        let (src_size, src_hash) = file_size_and_hash(source)?;
        let (dst_size, dst_hash) = file_size_and_hash(dest)?;
        if src_size != dst_size || src_hash != dst_hash {
            let _ = fs::remove_file(dest);
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "quarantine copy verification failed",
            ));
        }
        Ok(())
    }

    /// Best-effort restore: captured content is written back first, then
    /// uncaptured entries created during the mutation are quarantined.
    /// Errors are accumulated (`Vec`) instead of aborting at the first one,
    /// so a single failing rename never hides the captured content already
    /// restored — and never loses sight of what remains. Any accumulated
    /// error is returned after all steps were attempted.
    fn restore(&self) -> io::Result<()> {
        let quarantine = self.quarantine_root();
        let mut errors: Vec<io::Error> = Vec::new();
        // 1. Captured content first. Before rewriting a captured path,
        // preserve its current (differing) contents in quarantine —
        // write_file_atomic would otherwise destroy them same-path.
        for (index, (dir, files)) in self.dirs.iter().enumerate() {
            if let Err(err) = create_private_dir_all(dir) {
                errors.push(err);
            }
            for (path, bytes) in files {
                let relative = path.strip_prefix(dir).unwrap_or_else(|_| {
                    path.file_name()
                        .map_or_else(|| Path::new("file"), Path::new)
                });
                let dest = quarantine
                    .join(index.to_string())
                    .join(".overwritten")
                    .join(relative);
                if let Err(err) = self.preserve_current_if_different(&dest, path, bytes) {
                    // Never overwrite the live path when preserving its
                    // diverged contents failed: rewriting it would destroy
                    // the only copy. Keep the error and move on.
                    errors.push(err);
                    continue;
                }
                if let Err(err) = write_file_atomic(path, bytes) {
                    errors.push(err);
                }
            }
        }
        for (index, (path, bytes)) in self.files.iter().enumerate() {
            if let Some(bytes) = bytes {
                let name = path.file_name().map_or_else(
                    || "file".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let dest = quarantine
                    .join("files")
                    .join(".overwritten")
                    .join(format!("{index}-{name}"));
                if let Err(err) = self.preserve_current_if_different(&dest, path, bytes) {
                    // Same guard as the dirs lane: do not overwrite the
                    // live path without a preserved copy of its contents.
                    errors.push(err);
                    continue;
                }
                if let Err(err) = write_file_atomic(path, bytes) {
                    errors.push(err);
                }
            }
        }
        // 2. Quarantine whatever was not captured (never delete it).
        for (index, (dir, files)) in self.dirs.iter().enumerate() {
            let mut current = HashMap::new();
            collect_snapshot_files(dir, &mut current);
            for path in current.keys() {
                if files.contains_key(path) {
                    continue;
                }
                let relative = path.strip_prefix(dir).unwrap_or_else(|_| {
                    path.file_name()
                        .map_or_else(|| Path::new("file"), Path::new)
                });
                let dest = quarantine.join(index.to_string()).join(relative);
                if let Err(err) = self.quarantine_file(&dest, path) {
                    errors.push(err);
                }
            }
            // Symlinks created during the mutation (mtime at/after capture,
            // so pre-existing links are left alone) are quarantined too:
            // the recursive file sweep above does not follow/register them.
            for path in collect_snapshot_symlinks(dir) {
                if modified_at_or_after_capture(&path, self.captured_at)
                    && let Err(err) = self.quarantine_file(
                        &quarantine
                            .join(index.to_string())
                            .join(".symlinks")
                            .join(path.strip_prefix(dir).unwrap_or(Path::new("link"))),
                        &path,
                    )
                {
                    errors.push(err);
                }
            }
            // Empty dirs created during the mutation: quarantine them
            // (deepest first) instead of leaving rollback residue behind.
            let mut subdirs = collect_snapshot_dirs(dir);
            subdirs.sort_by_key(|a| std::cmp::Reverse(a.components().count()));
            for path in subdirs {
                if modified_at_or_after_capture(&path, self.captured_at)
                    && fs::read_dir(&path).is_ok_and(|mut read| read.next().is_none())
                    && let Err(err) = self.quarantine_file(
                        &quarantine
                            .join(index.to_string())
                            .join(".dirs")
                            .join(path.strip_prefix(dir).unwrap_or(Path::new("dir"))),
                        &path,
                    )
                {
                    errors.push(err);
                }
            }
        }
        for (index, (path, bytes)) in self.files.iter().enumerate() {
            if bytes.is_none() && fs::symlink_metadata(path).is_ok() {
                // Absent at capture: created after the snapshot. Quarantine
                // instead of deleting it (symlink_metadata also sees broken
                // symlinks, unlike Path::exists).
                let name = path.file_name().map_or_else(
                    || "file".to_owned(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let dest = quarantine.join("files").join(format!("{index}-{name}"));
                if let Err(err) = self.quarantine_file(&dest, path) {
                    errors.push(err);
                }
            }
        }
        match errors.len() {
            0 => Ok(()),
            1 => Err(errors
                .into_iter()
                .next()
                .unwrap_or_else(|| io::Error::other("rollback restore failed"))),
            _ => {
                let detail = errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ");
                Err(io::Error::other(format!(
                    "rollback restore failed with {} errors: {detail}",
                    errors.len()
                )))
            }
        }
    }
}

/// Drops all but the `keep` most recently modified quarantine buckets
/// under `root` (bucket mtime, name as tie-break). Older buckets are
/// removed wholesale — including any user rescue file inside them.
fn prune_quarantine_buckets(root: &Path, keep: usize) -> io::Result<()> {
    let Ok(entries) = fs::read_dir(root) else {
        return Ok(());
    };
    let mut buckets: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            buckets.push((
                entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH),
                entry.path(),
            ));
        }
    }
    buckets.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut first_error: Option<io::Error> = None;
    for (_, path) in buckets.into_iter().skip(keep) {
        if let Err(err) = fs::remove_dir_all(&path)
            && first_error.is_none()
        {
            first_error = Some(err);
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

fn is_cross_device(err: &io::Error) -> bool {
    // EXDEV (18 on Linux/macOS) when source and quarantine live on
    // different filesystems; ErrorKind::CrossesDevices where available.
    err.kind() == io::ErrorKind::CrossesDevices || err.raw_os_error() == Some(18)
}

fn file_size_and_hash(path: &Path) -> io::Result<(u64, u64)> {
    use std::io::Read as _;
    let mut file = File::open(path)?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut size: u64 = 0;
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        size += read as u64;
        for byte in &buffer[..read] {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    Ok((size, hash))
}

/// Whether `path` was modified at/after capture, compared at second
/// granularity: some filesystems truncate mtimes, which would otherwise
/// hide entries created in the same second as the capture.
fn modified_at_or_after_capture(path: &Path, captured_at: SystemTime) -> bool {
    let modified_secs = path_modified_at(path)
        .duration_since(UNIX_EPOCH)
        .map(|age| age.as_secs())
        .unwrap_or_default();
    let captured_secs = captured_at
        .duration_since(UNIX_EPOCH)
        .map(|age| age.as_secs())
        .unwrap_or_default();
    modified_secs >= captured_secs
}

fn path_modified_at(path: &Path) -> SystemTime {
    fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(UNIX_EPOCH)
}

/// Recursively collects symlink paths under `dir` (never followed).
fn collect_snapshot_symlinks(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                out.push(entry.path());
            } else if file_type.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    out
}

/// Recursively collects real subdirectories under `dir` (root excluded,
/// symlinked dirs not followed).
fn collect_snapshot_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                out.push(entry.path());
                stack.push(entry.path());
            }
        }
    }
    out
}

/// Recursively collects regular files under `dir` (symlinks are not followed).
fn collect_snapshot_files(dir: &Path, out: &mut HashMap<PathBuf, Vec<u8>>) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file()
                && let Ok(bytes) = fs::read(&path)
            {
                out.insert(path, bytes);
            }
        }
    }
}

fn account_from_profile(
    profile: AccountProfile,
    usage: Option<AccountUsage>,
    problem: Option<String>,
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
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn mutation_snapshot_restore_undoes_new_and_overwritten_files() {
        let root = tempfile::tempdir().expect("tempdir");
        let dir = root.path().join("acct/org");
        fs::create_dir_all(&dir).expect("dir");
        let existing = dir.join("local_a.json");
        fs::write(&existing, b"original").expect("seed");
        let seen = root.path().join("spaces-seen.json");

        let mut snapshot = MutationSnapshot::default();
        snapshot.dirs.push((
            dir.clone(),
            HashMap::from([(existing.clone(), b"original".to_vec())]),
        ));
        snapshot.files.insert(seen.clone(), None);

        // Simulate a failed switch: overwritten file, new session, new seen.
        fs::write(&existing, b"overwritten").expect("overwrite");
        fs::write(dir.join("local_b.json"), b"new").expect("new file");
        fs::write(&seen, b"{}").expect("seen");

        snapshot.restore().expect("restore");

        assert_eq!(fs::read(&existing).expect("read"), b"original");
        assert!(!dir.join("local_b.json").exists());
        assert!(!seen.exists());
    }

    #[test]
    fn mutation_snapshot_quarantines_files_created_during_mutation() {
        let root = tempfile::tempdir().expect("tempdir");
        let dir = root.path().join("acct/org");
        let subdir = dir.join("nested");
        fs::create_dir_all(&subdir).expect("dir");
        let existing = dir.join("local_a.json");
        let nested_existing = subdir.join("local_nested.json");
        fs::write(&existing, b"original").expect("seed");
        fs::write(&nested_existing, b"nested-original").expect("seed nested");
        let seen = root.path().join("spaces-seen.json");
        let spaces = root.path().join("spaces.json");
        let quarantine = root.path().join("quarantine-bucket");

        let snapshot = MutationSnapshot {
            captured_at: SystemTime::now(),
            quarantine_dir: Some(quarantine.clone()),
            dirs: vec![(
                dir.clone(),
                HashMap::from([
                    (existing.clone(), b"original".to_vec()),
                    (nested_existing.clone(), b"nested-original".to_vec()),
                ]),
            )],
            files: HashMap::from([
                (seen.clone(), None),
                (spaces.clone(), Some(b"spaces-original".to_vec())),
            ]),
        };

        // During the mutation: an overwrite, a mutation-created session, a
        // file the user created concurrently, and a new spaces-seen file.
        fs::write(&existing, b"overwritten").expect("overwrite");
        fs::write(&spaces, b"spaces-overwritten").expect("overwrite spaces");
        fs::write(dir.join("local_b.json"), b"mutation-created").expect("mutation file");
        let user_file = dir.join("local_user.json");
        fs::write(&user_file, b"user-work").expect("user file");
        let nested_user = subdir.join("local_user_nested.json");
        fs::write(&nested_user, b"nested-user-work").expect("nested user file");
        fs::write(&seen, b"seen-during").expect("seen");

        snapshot.restore().expect("restore");

        // Captured content is restored in place.
        assert_eq!(fs::read(&existing).expect("read"), b"original");
        assert_eq!(
            fs::read(&nested_existing).expect("read nested"),
            b"nested-original"
        );
        assert_eq!(fs::read(&spaces).expect("read spaces"), b"spaces-original");
        // Same-path overwrites during the mutation survive in quarantine:
        // the current contents were copied aside before being rewritten.
        assert_eq!(
            fs::read(quarantine.join("0/.overwritten/local_a.json"))
                .expect("quarantined overwritten file"),
            b"overwritten"
        );
        let quarantined_spaces = quarantine
            .join("files/.overwritten")
            .read_dir()
            .expect("quarantine overwritten files dir")
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.to_string_lossy().ends_with("spaces.json"))
            .expect("quarantined overwritten spaces file");
        assert_eq!(
            fs::read(quarantined_spaces).expect("overwritten spaces bytes"),
            b"spaces-overwritten"
        );
        // Nothing created during the mutation survives in the live tree,
        // and nothing is deleted: user/mutation files are recoverable from
        // the quarantine bucket with their bytes intact.
        assert!(!dir.join("local_b.json").exists());
        assert!(!user_file.exists());
        assert!(!nested_user.exists());
        assert!(!seen.exists());
        assert_eq!(
            fs::read(quarantine.join("0/local_user.json")).expect("quarantined user file"),
            b"user-work"
        );
        assert_eq!(
            fs::read(quarantine.join("0/local_b.json")).expect("quarantined mutation file"),
            b"mutation-created"
        );
        assert_eq!(
            fs::read(quarantine.join("0/nested/local_user_nested.json"))
                .expect("quarantined nested user file"),
            b"nested-user-work"
        );
        let quarantined_seen = quarantine
            .join("files")
            .read_dir()
            .expect("quarantine files dir")
            .flatten()
            .map(|entry| entry.path())
            .find(|path| path.to_string_lossy().ends_with("spaces-seen.json"))
            .expect("quarantined seen file");
        assert_eq!(
            fs::read(quarantined_seen).expect("seen bytes"),
            b"seen-during"
        );
    }

    #[test]
    fn prune_quarantine_keeps_ten_most_recent_buckets() {
        let root = tempfile::tempdir().expect("tempdir");
        let quarantine_root = root.path().join("rollback-quarantine");
        fs::create_dir_all(&quarantine_root).expect("quarantine root");
        for index in 0..12 {
            let bucket = quarantine_root.join(format!("bucket-{index:02}"));
            fs::create_dir_all(&bucket).expect("bucket");
            fs::write(bucket.join("rescue.txt"), b"rescue").expect("rescue");
            #[cfg(unix)]
            std::process::Command::new("touch")
                .args(["-d", &format!("@{}", 1_700_000_000 + index * 60)])
                .arg(&bucket)
                .status()
                .expect("touch bucket mtime");
        }

        prune_quarantine_buckets(&quarantine_root, QUARANTINE_KEEP_BUCKETS).expect("prune");

        let remaining: Vec<String> = quarantine_root
            .read_dir()
            .expect("read quarantine")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(remaining.len(), 10);
        assert!(!quarantine_root.join("bucket-00").exists());
        assert!(!quarantine_root.join("bucket-01").exists());
        assert!(quarantine_root.join("bucket-11").exists());
    }

    #[test]
    #[cfg(unix)]
    fn mutation_snapshot_quarantines_symlinks_and_empty_dirs_created_during_mutation() {
        let root = tempfile::tempdir().expect("tempdir");
        let dir = root.path().join("acct/org");
        fs::create_dir_all(&dir).expect("dir");
        let existing = dir.join("local_a.json");
        fs::write(&existing, b"original").expect("seed");
        let quarantine = root.path().join("quarantine-bucket");
        let snapshot = MutationSnapshot {
            captured_at: SystemTime::now(),
            quarantine_dir: Some(quarantine.clone()),
            dirs: vec![(
                dir.clone(),
                HashMap::from([(existing.clone(), b"original".to_vec())]),
            )],
            files: HashMap::new(),
        };
        std::os::unix::fs::symlink("local_a.json", dir.join("link-during")).expect("symlink");
        fs::create_dir_all(dir.join("empty-during")).expect("empty dir");

        snapshot.restore().expect("restore");

        assert_eq!(fs::read(&existing).expect("read"), b"original");
        assert!(fs::symlink_metadata(dir.join("link-during")).is_err());
        assert!(fs::symlink_metadata(quarantine.join("0/.symlinks/link-during")).is_ok());
        assert!(!dir.join("empty-during").exists());
    }

    #[test]
    fn mutation_snapshot_restore_is_best_effort_when_one_quarantine_fails() {
        let root = tempfile::tempdir().expect("tempdir");
        let dir = root.path().join("acct/org");
        fs::create_dir_all(&dir).expect("dir");
        let existing = dir.join("local_a.json");
        fs::write(&existing, b"original").expect("seed");
        let quarantine = root.path().join("quarantine-bucket");
        // Block one quarantine dest with a non-empty dir: rename onto it fails.
        fs::create_dir_all(quarantine.join("0/local_blocked.json/sub")).expect("blocking dir");
        let snapshot = MutationSnapshot {
            captured_at: SystemTime::now(),
            quarantine_dir: Some(quarantine.clone()),
            dirs: vec![(
                dir.clone(),
                HashMap::from([(existing.clone(), b"original".to_vec())]),
            )],
            files: HashMap::new(),
        };
        fs::write(&existing, b"overwritten").expect("overwrite");
        fs::write(dir.join("local_blocked.json"), b"blocked").expect("blocked file");
        fs::write(dir.join("local_free.json"), b"free").expect("free file");

        let result = snapshot.restore();

        assert!(result.is_err());
        // Captured content was still written back first.
        assert_eq!(fs::read(&existing).expect("read"), b"original");
        // The blocked file stays visible in place (never deleted/lost),
        // while the free one was still quarantined.
        assert_eq!(
            fs::read(dir.join("local_blocked.json")).expect("blocked still there"),
            b"blocked"
        );
        assert_eq!(
            fs::read(quarantine.join("0/local_free.json")).expect("free quarantined"),
            b"free"
        );
    }

    #[test]
    fn mutation_snapshot_restore_skips_overwrite_when_preserve_fails() {
        let root = tempfile::tempdir().expect("tempdir");
        let dir = root.path().join("acct/org");
        fs::create_dir_all(&dir).expect("dir");
        let existing = dir.join("local_a.json");
        let free_captured = dir.join("local_free.json");
        fs::write(&existing, b"original").expect("seed");
        fs::write(&free_captured, b"free-original").expect("seed free");
        let spaces = root.path().join("spaces.json");
        fs::write(&spaces, b"spaces-original").expect("seed spaces");
        let quarantine = root.path().join("quarantine-bucket");
        // Block both preserve destinations (dirs lane and files lane) with
        // a directory in place of the file: the quarantine copy fails.
        fs::create_dir_all(quarantine.join("0/.overwritten/local_a.json")).expect("blocking dir");
        fs::create_dir_all(quarantine.join("files/.overwritten/0-spaces.json"))
            .expect("blocking files dir");
        let snapshot = MutationSnapshot {
            captured_at: SystemTime::now(),
            quarantine_dir: Some(quarantine.clone()),
            dirs: vec![(
                dir.clone(),
                HashMap::from([
                    (existing.clone(), b"original".to_vec()),
                    (free_captured.clone(), b"free-original".to_vec()),
                ]),
            )],
            files: HashMap::from([(spaces.clone(), Some(b"spaces-original".to_vec()))]),
        };
        fs::write(&existing, b"overwritten").expect("overwrite");
        fs::write(&free_captured, b"free-overwritten").expect("overwrite free");
        fs::write(&spaces, b"spaces-overwritten").expect("overwrite spaces");

        let result = snapshot.restore();

        assert!(result.is_err());
        // Blocked preserves: live paths keep their diverged contents —
        // the captured bytes must not overwrite the only copy.
        assert_eq!(fs::read(&existing).expect("read"), b"overwritten");
        assert_eq!(
            fs::read(&spaces).expect("read spaces"),
            b"spaces-overwritten"
        );
        // Other captured paths are still restored despite the failures.
        assert_eq!(
            fs::read(&free_captured).expect("read free"),
            b"free-original"
        );
    }

    #[test]
    fn quarantine_copy_fallback_copies_verifies_and_removes_origin() {
        let root = tempfile::tempdir().expect("tempdir");
        let other = tempfile::tempdir().expect("other tempdir");
        let source = root.path().join("payload.bin");
        fs::write(&source, b"cross-device payload").expect("seed");
        let dest = other.path().join("nested/payload.bin");
        let snapshot = MutationSnapshot::default();

        snapshot
            .quarantine_copy_fallback(&dest, &source)
            .expect("copy fallback");

        assert!(!source.exists());
        assert_eq!(
            fs::read(&dest).expect("dest bytes"),
            b"cross-device payload"
        );
    }

    #[test]
    fn rollback_failed_error_is_distinct() {
        assert_eq!(
            SwitcherError::RollbackFailed.to_string(),
            "could not roll back the previous sign-in state"
        );
        let wire = serde_json::to_string(&SwitcherError::RollbackFailed).expect("serialize");
        assert_eq!(wire, "\"rollbackFailed\"");
    }
}
