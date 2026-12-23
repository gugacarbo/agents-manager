//! Stable codes for why an account needs attention. The UI translates each code.

use serde::{Deserialize, Deserializer, Serialize};
use specta::Type;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AccountProblem {
    /// The server rejected the saved sign-in (401/403): add the account again.
    SignedOut,
    /// The saved access token expired. Switching still works and Claude Desktop can renew it.
    QuotaTokenExpired,
}

/// Loads a persisted problem, dropping codes this build does not know (such as the
/// free-text values older versions stored) so that `state.json` keeps loading.
pub fn lenient<'de, D: Deserializer<'de>>(de: D) -> Result<Option<AccountProblem>, D::Error> {
    Ok(Option::<serde_json::Value>::deserialize(de)?.and_then(|v| serde_json::from_value(v).ok()))
}
