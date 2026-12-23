//! Parsing of Meta responses.

use super::*;

pub(super) fn parse_number(value: Option<&Value>) -> Option<f64> {
    value.and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|string| string.parse().ok()))
            .filter(|number: &f64| number.is_finite())
    })
}

pub(super) fn parse_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

pub(super) fn reset_at_rfc3339(value: Option<&Value>) -> Option<String> {
    let mut seconds = parse_number(value)?;
    // Values above the seconds ceiling (year 2100) are epoch milliseconds:
    // normalize instead of silently discarding the reset instant.
    if seconds > 4_102_444_800.0 {
        seconds /= 1000.0;
    }
    if seconds <= 0.0 || seconds > 4_102_444_800.0 {
        return None;
    }
    chrono::DateTime::from_timestamp(seconds as i64, 0).map(|dt| dt.to_rfc3339())
}

/// Minimum shape of a 2xx `GET /v1/models` body: a JSON object whose `data`
/// field is the model list. Anything else (proxy/error page parsed as JSON,
/// empty body) must not validate the key.
pub(super) fn models_response_acceptable(value: &Value) -> bool {
    value.get("data").is_some_and(Value::is_array)
}

pub(super) fn parse_quota_window(value: Option<&Value>) -> Option<MetaQuotaWindow> {
    let value = value?;
    let used_percent = parse_number(
        value
            .get("used_percent")
            .or_else(|| value.get("percentUsed")),
    )?;
    Some(MetaQuotaWindow {
        used_percent: Some(used_percent.clamp(0.0, 100.0)),
        window_duration_mins: parse_number(
            value
                .get("window_duration_mins")
                .or_else(|| value.get("window_minutes")),
        ),
        reset_at: reset_at_rfc3339(value.get("resets_at").or_else(|| value.get("resetsAt"))),
    })
}

pub(super) fn strip_plan_prefix(plan: &str) -> String {
    plan.strip_prefix("Muse Code ")
        .unwrap_or(plan)
        .trim()
        .to_owned()
}

pub(super) struct MintResponse {
    pub(super) email: Option<String>,
    pub(super) plan: Option<String>,
    pub(super) subscription_active: bool,
    pub(super) five_hour: Option<MetaQuotaWindow>,
    pub(super) weekly: Option<MetaQuotaWindow>,
}

pub(super) fn parse_mint_response(value: &Value) -> Result<MintResponse, String> {
    let looks_like_mint = value.is_object()
        && (value.get("api_key").is_some_and(Value::is_string)
            || value.get("subs_tier_name").is_some_and(Value::is_string)
            || value.get("is_subs_active").is_some_and(Value::is_boolean)
            || value.get("user_email").is_some_and(Value::is_string));
    if !looks_like_mint {
        return Err("Meta returned an incompatible account response.".into());
    }
    let subscription_active = value
        .get("is_subs_active")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let subs_usage = value.get("subs_usage").filter(|usage| usage.is_object());
    Ok(MintResponse {
        email: parse_text(value.get("user_email")),
        plan: parse_text(value.get("subs_tier_name")).map(|plan| strip_plan_prefix(&plan)),
        subscription_active,
        five_hour: subs_usage.and_then(|usage| parse_quota_window(usage.get("window"))),
        weekly: subs_usage.and_then(|usage| parse_quota_window(usage.get("weekly"))),
    })
}

pub(super) fn usage_from_mint(
    mint: &MintResponse,
    five_hour: Option<MetaQuotaWindow>,
    weekly: Option<MetaQuotaWindow>,
) -> MetaUsageSnapshot {
    MetaUsageSnapshot {
        fetched_at: now_rfc3339(),
        email: mint.email.clone(),
        plan: mint.plan.clone(),
        subscription_active: mint.subscription_active,
        billing_kind: if mint.subscription_active {
            "subscriptionWindow".to_owned()
        } else {
            "payAsYouGo".to_owned()
        },
        five_hour,
        weekly,
    }
}
