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
        max_budget: parse_number(value.get("max_budget")),
        spent: parse_number(value.get("spent")),
        pct: parse_number(value.get("pct")),
        reset_at: parse_text(value.get("reset_at")),
    }
}

pub(super) fn parse_pool_entry(value: &Value) -> PlatonPoolEntry {
    PlatonPoolEntry {
        duration: parse_text(value.get("duration")),
        max_budget: parse_number(value.get("max_budget")),
        spent: parse_number(value.get("spent")),
        pct: parse_number(value.get("pct")),
        reset_at: parse_text(value.get("reset_at")),
        esgotado: parse_bool(value.get("esgotado")),
    }
}
