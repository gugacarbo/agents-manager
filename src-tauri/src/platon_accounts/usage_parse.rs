//! Parsing helpers for Platon usage snapshots (budget windows and pools).

use super::*;

pub(super) fn parse_number(value: Option<&Value>) -> Option<f64> {
    value.and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .filter(|n: &f64| n.is_finite())
    })
}

/// Money/credit amounts: negative values are invalid and dropped.
pub(super) fn parse_non_negative(value: Option<&Value>) -> Option<f64> {
    parse_number(value).filter(|number| *number >= 0.0)
}

/// Percentages are clamped into the 0-100 range.
pub(super) fn parse_percent(value: Option<&Value>) -> Option<f64> {
    parse_number(value).map(|number| (number.clamp(0.0, 100.0) * 10.0).round() / 10.0)
}

pub(super) fn parse_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

pub(super) fn parse_bool(value: Option<&Value>) -> Option<bool> {
    value.and_then(Value::as_bool)
}

pub(super) fn parse_window(value: &Value) -> PlatonBudgetWindow {
    PlatonBudgetWindow {
        duration: parse_text(value.get("duration")),
        max_budget: parse_non_negative(value.get("max_budget")),
        spent: parse_non_negative(value.get("spent")),
        pct: parse_percent(value.get("pct")),
        reset_at: parse_text(value.get("reset_at")),
    }
}

pub(super) fn parse_pool_entry(value: &Value) -> PlatonPoolEntry {
    PlatonPoolEntry {
        duration: parse_text(value.get("duration")),
        max_budget: parse_non_negative(value.get("max_budget")),
        spent: parse_non_negative(value.get("spent")),
        pct: parse_percent(value.get("pct")),
        reset_at: parse_text(value.get("reset_at")),
        esgotado: parse_bool(value.get("esgotado")),
    }
}

pub(super) fn parse_usage_snapshot(value: Value) -> Result<PlatonUsageSnapshot, String> {
    let looks_like_usage = value.is_object()
        && (value.get("key_alias").is_some_and(Value::is_string)
            || value.get("blocked").is_some_and(Value::is_boolean)
            || value.get("total_spend").is_some_and(Value::is_number)
            || value.get("credits_per_usd").is_some_and(Value::is_number)
            || value.get("currency").is_some_and(Value::is_string)
            || value.get("regime").is_some_and(Value::is_string)
            || value.get("windows").is_some_and(Value::is_array)
            || value.get("pools").is_some_and(Value::is_object)
            || value.get("saldo").is_some_and(Value::is_object));
    if !looks_like_usage {
        return Err("Platon returned an incompatible usage response.".into());
    }
    let windows = value
        .get("windows")
        .and_then(Value::as_array)
        .map(|values| values.iter().map(parse_window).collect())
        .unwrap_or_default();
    let pools = value
        .get("pools")
        .filter(|pools| pools.is_object())
        .map(|pools| PlatonPools {
            modo: parse_text(pools.get("modo")).unwrap_or_else(|| "pools".to_owned()),
            auto: pools
                .get("auto")
                .and_then(Value::as_array)
                .map(|entries| entries.iter().map(parse_pool_entry).collect())
                .unwrap_or_default(),
            nomeados: pools
                .get("nomeados")
                .and_then(Value::as_array)
                .map(|entries| entries.iter().map(parse_pool_entry).collect())
                .unwrap_or_default(),
        })
        // An empty pools object must not shadow valid budget windows.
        .filter(|pools| !pools.auto.is_empty() || !pools.nomeados.is_empty());
    let payg = value
        .get("saldo")
        .filter(|balance| balance.is_object())
        .map(|balance| PlatonPaygBalance {
            max_budget: parse_non_negative(balance.get("max_budget")),
            spent: parse_non_negative(balance.get("spent")),
            restante: parse_non_negative(balance.get("restante")),
            esgotado: parse_bool(balance.get("esgotado")),
        });
    Ok(PlatonUsageSnapshot {
        fetched_at: now_rfc3339(),
        key_alias: parse_text(value.get("key_alias")),
        blocked: parse_bool(value.get("blocked")),
        total_spend: parse_non_negative(value.get("total_spend")),
        credits_per_usd: parse_non_negative(value.get("credits_per_usd")),
        currency: parse_text(value.get("currency")),
        regime: parse_text(value.get("regime")),
        windows,
        pools,
        payg,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::parse_percent;

    #[test]
    fn percent_is_rounded_to_one_decimal_and_clamped() {
        assert_eq!(parse_percent(Some(&json!(33.333_333))), Some(33.3));
        assert_eq!(parse_percent(Some(&json!(66.66))), Some(66.7));
        assert_eq!(parse_percent(Some(&json!(-4.2))), Some(0.0));
        assert_eq!(parse_percent(Some(&json!(104.0))), Some(100.0));
        assert_eq!(parse_percent(None), None);
    }
}
