//! Accounts and usage snapshots of the OpenRouter provider.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum OpenRouterCredentialSource {
    ApiKey,
    #[serde(rename = "oauth")]
    OAuth,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterUsage {
    pub daily_usd: f64,
    pub weekly_usd: f64,
    pub monthly_usd: f64,
    pub limit_usd: Option<f64>,
    pub remaining_usd: Option<f64>,
    pub limit_reset: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterAccount {
    pub id: String,
    pub name: String,
    pub source: OpenRouterCredentialSource,
    pub usage: Option<OpenRouterUsage>,
    pub last_checked_at: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub quota_icon: QuotaIconPlan,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredAccount {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) source: OpenRouterCredentialSource,
    #[serde(default)]
    pub(super) usage: Option<OpenRouterUsage>,
    #[serde(default)]
    pub(super) last_checked_at: Option<String>,
    #[serde(default)]
    pub(super) last_error: Option<String>,
    #[serde(default)]
    pub(super) last_attempt_at: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Registry {
    pub(super) accounts: Vec<StoredAccount>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct SessionAccount {
    pub(super) usage: Option<OpenRouterUsage>,
    pub(super) last_checked_at: Option<String>,
    pub(super) error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct KeySnapshot {
    pub(super) label: Option<String>,
    pub(super) usage: OpenRouterUsage,
}
