//! Accounts, credentials and snapshots of the Platon provider.

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "kind"
)]
pub enum PlatonCredentialInput {
    Environment { variable_name: Option<String> },
    Pasted { credential: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PlatonCredentialSource {
    Environment,
    SecretService,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PlatonAccountStatus {
    Ready,
    Unavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonBudgetWindow {
    pub duration: Option<String>,
    pub max_budget: Option<f64>,
    pub spent: Option<f64>,
    pub pct: Option<f64>,
    pub reset_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonPoolEntry {
    pub duration: Option<String>,
    pub max_budget: Option<f64>,
    pub spent: Option<f64>,
    pub pct: Option<f64>,
    pub reset_at: Option<String>,
    pub esgotado: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonPools {
    pub modo: String,
    pub auto: Vec<PlatonPoolEntry>,
    pub nomeados: Vec<PlatonPoolEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonPaygBalance {
    pub max_budget: Option<f64>,
    pub spent: Option<f64>,
    pub restante: Option<f64>,
    pub esgotado: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonUsageSnapshot {
    pub fetched_at: String,
    pub key_alias: Option<String>,
    pub blocked: Option<bool>,
    pub total_spend: Option<f64>,
    pub credits_per_usd: Option<f64>,
    pub currency: Option<String>,
    pub regime: Option<String>,
    pub windows: Vec<PlatonBudgetWindow>,
    pub pools: Option<PlatonPools>,
    pub payg: Option<PlatonPaygBalance>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonRateLimitValues {
    pub requests_limit: Option<f64>,
    pub requests_remaining: Option<f64>,
    pub tokens_limit: Option<f64>,
    pub tokens_remaining: Option<f64>,
    pub max_parallel_requests_limit: Option<f64>,
    pub max_parallel_requests_remaining: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonRateLimitSnapshot {
    pub sampled_at: String,
    pub models_available: bool,
    pub public_free_models_available: bool,
    pub inference_attempted: bool,
    pub inference_succeeded: bool,
    pub limits: PlatonRateLimitValues,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatonAccount {
    pub id: String,
    pub name: String,
    pub credential_source: PlatonCredentialSource,
    pub key_alias: Option<String>,
    pub status: PlatonAccountStatus,
    pub usage: Option<PlatonUsageSnapshot>,
    #[serde(default)]
    pub quota_icon: QuotaIconPlan,
    pub rate_limits: Option<PlatonRateLimitSnapshot>,
    pub stale: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredAccount {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) credential_source: PlatonCredentialSource,
    #[serde(default)]
    pub(super) environment_name: Option<String>,
    pub(super) key_alias: Option<String>,
    pub(super) status: PlatonAccountStatus,
}

impl From<StoredAccount> for PlatonAccount {
    fn from(account: StoredAccount) -> Self {
        Self {
            id: account.id,
            name: account.name,
            credential_source: account.credential_source,
            key_alias: account.key_alias,
            status: account.status,
            usage: None,
            quota_icon: QuotaIconPlan::offline(),
            rate_limits: None,
            stale: true,
            error: None,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Registry {
    pub(super) accounts: Vec<StoredAccount>,
}

#[derive(Default)]
pub(super) struct SessionAccount {
    pub(super) usage: Option<PlatonUsageSnapshot>,
    pub(super) rate_limits: Option<PlatonRateLimitSnapshot>,
    pub(super) stale: bool,
    pub(super) error: Option<String>,
}
