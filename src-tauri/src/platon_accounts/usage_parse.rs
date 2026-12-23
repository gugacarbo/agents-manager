//! Parsing helpers for Platon usage snapshots (budget windows and pools).

use serde_json::Value;

use super::{PlatonBudgetWindow, PlatonPoolEntry};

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
