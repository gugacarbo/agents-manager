//! Maps an `account/rateLimits/read` response to Codex quota groups.

use super::*;

/// Grouped limits win; the single `rateLimits` bucket is the fallback.
pub(super) fn quota_groups(response: &Value) -> Vec<CodexQuotaGroup> {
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
    buckets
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
        .collect()
}
