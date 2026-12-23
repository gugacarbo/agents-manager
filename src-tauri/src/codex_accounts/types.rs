//! Accounts, quotas and sign-in results of the Codex provider.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CodexIdentity {
    pub email: Option<String>,
    pub plan: Option<String>,
    pub workspace_id: Option<String>,
}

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
pub(super) struct StoredAccount {
    pub(super) id: String,
    #[serde(default)]
    pub(super) profile_id: String,
    pub(super) identity: CodexIdentity,
    pub(super) status: CodexAccountStatus,
    pub(super) quota: Option<CodexQuotaSnapshot>,
    pub(super) stale: bool,
    pub(super) error: Option<String>,
    #[serde(default)]
    pub(super) retry_after: Option<i64>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Registry {
    pub(super) accounts: Vec<StoredAccount>,
}
