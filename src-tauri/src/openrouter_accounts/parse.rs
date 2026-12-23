//! Parsing of OpenRouter key and exchange responses into normalized values.

use serde_json::Value;

use super::{KeySnapshot, OpenRouterUsage};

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

pub(super) fn sanitize_label(label: Option<String>, credential: &str) -> Option<String> {
    label.map(|label| label.trim().to_owned()).filter(|label| {
        !label.is_empty() && !label.contains(credential) && label.chars().count() <= 120
    })
}

pub(super) fn parse_key_response(
    status: reqwest::StatusCode,
    value: &Value,
) -> Result<KeySnapshot, String> {
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err("OpenRouter rejected this key. Check the key and try again.".into());
    }
    if !status.is_success() {
        return Err("OpenRouter could not verify this key. Try again later.".into());
    }
    let data = value
        .get("data")
        .filter(|data| data.is_object())
        .ok_or_else(|| "OpenRouter returned an incompatible key response.".to_owned())?;
    let _usage_total = parse_number(data.get("usage"))
        .ok_or_else(|| "OpenRouter returned an incompatible key response.".to_owned())?;
    let window = |key| {
        parse_number(data.get(key))
            .ok_or_else(|| "OpenRouter returned an incompatible key response.".to_owned())
    };
    let daily_usd = window("usage_daily")?;
    let weekly_usd = window("usage_weekly")?;
    let monthly_usd = window("usage_monthly")?;
    let usage = OpenRouterUsage {
        daily_usd,
        weekly_usd,
        monthly_usd,
        limit_usd: parse_number(data.get("limit")),
        remaining_usd: parse_number(data.get("limit_remaining")),
        limit_reset: parse_text(data.get("limit_reset")),
        expires_at: parse_text(data.get("expiration")).or(parse_text(data.get("expires_at"))),
    };
    Ok(KeySnapshot {
        label: parse_text(data.get("label")),
        usage,
    })
}

pub(super) fn parse_exchange_response(
    status: reqwest::StatusCode,
    value: &Value,
) -> Result<String, String> {
    if status == reqwest::StatusCode::BAD_REQUEST {
        return Err("OpenRouter did not accept this sign-in. Start again.".into());
    }
    if !status.is_success() {
        return Err("OpenRouter could not complete sign-in. Try again later.".into());
    }
    parse_text(value.get("key"))
        .ok_or_else(|| "OpenRouter did not return a key for this account.".to_owned())
}
