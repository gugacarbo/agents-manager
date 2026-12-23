//! Views, usage snapshots and errors the switcher hands to its callers.

use super::{SyncIssue, format_rfc3339};
use crate::desktop::ProcessError;
use crate::problem::AccountProblem;
use crate::quota_icon::QuotaIconPlan;
use crate::source::QuotaWindows;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::fmt;
use std::time::SystemTime;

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
    pub(super) fn from_windows(windows: QuotaWindows, now: SystemTime) -> Self {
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
    pub problem: Option<AccountProblem>,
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
    /// The action took effect but the app could not save its own state.
    pub persist_failed: bool,
    /// The action took effect but Claude Desktop could not be reopened.
    pub relaunch_failed: bool,
    /// Chats or projects the last switch or import could not synchronise.
    pub sync_issues: Vec<SyncIssue>,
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
    DesktopUnrecognized,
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
            Self::DesktopUnrecognized => {
                write!(
                    f,
                    "Claude Desktop seems to be open but cannot be controlled"
                )
            }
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
            ProcessError::ScanFailed => Self::DesktopUnrecognized,
        }
    }
}
