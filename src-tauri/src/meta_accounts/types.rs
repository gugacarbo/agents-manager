//! Accounts, credentials and snapshots of the Meta provider.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum MetaCredentialInput {
    Environment { variable_name: Option<String> },
    Pasted { credential: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MetaCredentialSource {
    Environment,
    SecretService,
    OAuth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum MetaAccountStatus {
    Ready,
    LoginRequired,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MetaQuotaWindow {
    pub used_percent: Option<f64>,
    pub window_duration_mins: Option<f64>,
    pub reset_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MetaUsageSnapshot {
    pub fetched_at: String,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub subscription_active: bool,
    pub billing_kind: String,
    pub five_hour: Option<MetaQuotaWindow>,
    pub weekly: Option<MetaQuotaWindow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MetaAccount {
    pub id: String,
    pub name: String,
    pub credential_source: MetaCredentialSource,
    pub status: MetaAccountStatus,
    pub email: Option<String>,
    pub usage: Option<MetaUsageSnapshot>,
    pub stale: bool,
    pub error: Option<String>,
    #[serde(default)]
    pub quota_icon: QuotaIconPlan,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct MetaLoginAttempt {
    pub attempt_id: String,
    pub user_code: String,
    pub verification_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum MetaLoginCompletion {
    Pending,
    Completed { account: Box<MetaAccount> },
    Failed { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredAccount {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) credential_source: MetaCredentialSource,
    #[serde(default)]
    pub(super) environment_name: Option<String>,
    pub(super) email: Option<String>,
    pub(super) status: MetaAccountStatus,
    #[serde(default)]
    pub(super) oauth_expires_at: Option<String>,
}

impl From<StoredAccount> for MetaAccount {
    fn from(account: StoredAccount) -> Self {
        Self {
            id: account.id,
            name: account.name,
            credential_source: account.credential_source,
            status: account.status,
            email: account.email,
            usage: None,
            stale: true,
            error: None,
            quota_icon: QuotaIconPlan::offline(),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Registry {
    pub(super) accounts: Vec<StoredAccount>,
}

#[derive(Default)]
pub(super) struct SessionAccount {
    pub(super) usage: Option<MetaUsageSnapshot>,
    pub(super) stale: bool,
    pub(super) error: Option<String>,
}
