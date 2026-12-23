use super::*;
use serde_json::json;

#[test]
fn usage_snapshot_keeps_server_mode_budgets_and_payg_balance() {
    let value = json!({
        "key_alias": "••••abcd",
        "blocked": false,
        "total_spend": 3.5,
        "credits_per_usd": 1000,
        "currency": "USD",
        "regime": "plano",
        "windows": [{"duration":"5h", "max_budget":10, "spent":2.5, "pct":25, "reset_at":"2026-12-04T12:00:00Z"}],
        "pools": {"modo":"pools", "auto":[{"duration":"7d", "max_budget":10, "spent":2.5, "pct":25, "reset_at":"2026-12-04T12:00:00Z", "esgotado":false}], "nomeados":[]}
    });

    let usage = parse_usage_snapshot(value).expect("valid usage response");

    assert_eq!(usage.key_alias.as_deref(), Some("••••abcd"));
    assert_eq!(usage.total_spend, Some(3.5));
    assert_eq!(usage.windows.len(), 1);
    assert_eq!(usage.windows[0].duration.as_deref(), Some("5h"));
    assert_eq!(
        usage.windows[0].reset_at.as_deref(),
        Some("2026-12-04T12:00:00Z")
    );
    assert_eq!(
        usage.pools.as_ref().map(|pools| pools.modo.as_str()),
        Some("pools")
    );
    let pool = &usage.pools.as_ref().expect("pool budgets").auto[0];
    assert_eq!(pool.duration.as_deref(), Some("7d"));
    assert_eq!(pool.esgotado, Some(false));
    assert_eq!(pool.reset_at.as_deref(), Some("2026-12-04T12:00:00Z"));
    assert_eq!(usage.payg, None);
}

#[test]
fn usage_snapshot_normalizes_payg_balance_and_non_renewing_saldo_window() {
    let usage = parse_usage_snapshot(json!({
        "regime":"payg", "currency":"USD",
        "windows":[{"duration":"saldo", "max_budget":20, "spent":7.75, "pct":38.75, "reset_at":null}],
        "saldo":{"max_budget":20, "spent":7.75, "restante":12.25, "esgotado":false}
    }))
    .expect("valid pay as you go response");

    assert_eq!(usage.windows.len(), 1);
    assert_eq!(usage.windows[0].duration.as_deref(), Some("saldo"));
    assert_eq!(usage.windows[0].reset_at, None);
    assert_eq!(
        usage.payg.as_ref().and_then(|payg| payg.restante),
        Some(12.25)
    );
    assert_eq!(
        usage.payg.as_ref().and_then(|payg| payg.esgotado),
        Some(false)
    );
    assert_eq!(usage.pools, None);
}

#[test]
fn empty_pools_do_not_shadow_windows_and_modo_is_free_text() {
    let usage = parse_usage_snapshot(json!({
        "key_alias": "k",
        "blocked": false,
        "windows": [{"duration":"5h", "max_budget":10, "spent":1, "pct":10, "reset_at":null}],
        "pools": {"modo": "custom-mode", "auto": [], "nomeados": []}
    }))
    .expect("valid usage");
    assert_eq!(usage.pools, None);
    assert_eq!(usage.windows.len(), 1);

    let with_pools = parse_usage_snapshot(json!({
        "blocked": false,
        "pools": {"modo": "custom-mode", "auto": [{"duration":"7d", "max_budget":10, "spent":1, "pct":10, "reset_at":null, "esgotado":false}], "nomeados": []}
    }))
    .expect("valid usage");
    assert_eq!(
        with_pools.pools.as_ref().map(|pools| pools.modo.as_str()),
        Some("custom-mode")
    );
}

#[test]
fn usage_snapshot_clamps_percent_and_drops_negative_money() {
    let usage = parse_usage_snapshot(json!({
        "blocked": false,
        "total_spend": -3,
        "credits_per_usd": -1,
        "windows": [{"duration":"5h", "max_budget":-10, "spent":-2.5, "pct":150, "reset_at":null}],
        "pools": {"modo":"pools", "auto":[{"duration":"7d", "max_budget":10, "spent":1, "pct":-20, "reset_at":null, "esgotado":false}], "nomeados":[]},
        "saldo": {"max_budget": -1, "spent": -1, "restante": -1, "esgotado": false}
    }))
    .expect("valid usage with out-of-range numbers");

    assert_eq!(usage.total_spend, None);
    assert_eq!(usage.credits_per_usd, None);
    assert_eq!(usage.windows[0].pct, Some(100.0));
    assert_eq!(usage.windows[0].max_budget, None);
    assert_eq!(usage.windows[0].spent, None);
    let pool = &usage.pools.expect("pools").auto[0];
    assert_eq!(pool.pct, Some(0.0));
    let payg = usage.payg.expect("payg");
    assert_eq!(payg.max_budget, None);
    assert_eq!(payg.spent, None);
    assert_eq!(payg.restante, None);
}

#[test]
fn usage_snapshot_rejects_empty_or_non_usage_success_bodies() {
    assert!(parse_usage_snapshot(json!({})).is_err());
    assert!(parse_usage_snapshot(json!({"error":"not authenticated"})).is_err());
}

#[test]
fn public_catalog_requires_available_fresh_zero_cost_auto_free() {
    let catalog = json!({
        "stale":false,
        "data":[{"id":"auto-free", "status":"available", "pricing":{
            "input":0, "output":0, "cache_read":0, "free":true,
            "unit":"per_1m_tokens", "divergent":false
        }}]
    });
    assert!(public_auto_free_model_confirmed(&catalog));
    assert!(!public_auto_free_model_confirmed(
        &json!({"stale":true,"data":[catalog["data"][0].clone()]})
    ));
    let mut unavailable = catalog.clone();
    unavailable["data"][0]["status"] = json!("unavailable");
    assert!(!public_auto_free_model_confirmed(&unavailable));
    let mut priced = catalog;
    priced["data"][0]["pricing"]["output"] = json!(0.01);
    assert!(!public_auto_free_model_confirmed(&priced));
}

#[test]
fn rate_test_sends_no_inference_unless_both_access_and_free_price_are_confirmed() {
    use std::cell::Cell;

    struct Probe {
        models_available: bool,
        free_available: bool,
        inference_count: Cell<usize>,
    }
    impl RateLimitProbe for Probe {
        fn authenticated_models_available(&self, _credential: &str) -> bool {
            self.models_available
        }
        fn public_free_model_available(&self) -> bool {
            self.free_available
        }
        fn infer_once(&self, _credential: &str) -> (bool, PlatonRateLimitValues) {
            self.inference_count.set(self.inference_count.get() + 1);
            (true, PlatonRateLimitValues::default())
        }
    }

    for (models_available, free_available) in [(false, true), (true, false), (false, false)] {
        let probe = Probe {
            models_available,
            free_available,
            inference_count: Cell::new(0),
        };
        let snapshot = sample_rate_limits_with(&probe, "test-key");
        assert!(!snapshot.inference_attempted);
        assert_eq!(probe.inference_count.get(), 0);
    }
    let probe = Probe {
        models_available: true,
        free_available: true,
        inference_count: Cell::new(0),
    };
    let snapshot = sample_rate_limits_with(&probe, "test-key");
    assert!(snapshot.inference_attempted);
    assert_eq!(probe.inference_count.get(), 1);
}

#[test]
fn credential_input_deserializes_camel_case_environment_reference() {
    let input: PlatonCredentialInput = serde_json::from_value(json!({
        "kind":"environment", "variableName":"PLATON_KEY_2"
    }))
    .expect("camelCase environment input");
    assert!(
        matches!(input, PlatonCredentialInput::Environment { variable_name: Some(name) } if name == "PLATON_KEY_2")
    );
}

#[test]
fn server_labels_cannot_echo_the_credential() {
    assert_eq!(
        sanitize_label(Some("••••abcd".to_owned()), "secret"),
        Some("••••abcd".to_owned())
    );
    assert_eq!(sanitize_label(Some("secret".to_owned()), "secret"), None);
    assert_eq!(
        sanitize_label(Some("  label  ".to_owned()), "secret"),
        Some("label".to_owned())
    );
}

#[test]
fn rate_limit_headers_keep_missing_values_unavailable() {
    let headers = reqwest::header::HeaderMap::new();
    let limits = parse_rate_limit_headers(&headers);
    assert_eq!(limits.requests_limit, None);
    assert_eq!(limits.requests_remaining, None);
    assert_eq!(limits.tokens_limit, None);
    assert_eq!(limits.tokens_remaining, None);
    assert_eq!(limits.max_parallel_requests_limit, None);
    assert_eq!(limits.max_parallel_requests_remaining, None);
}

#[test]
fn credentials_are_trimmed_and_internal_whitespace_is_rejected() {
    assert_eq!(
        normalize_credential("  platon-key  ").expect("trimmed key"),
        "platon-key"
    );
    assert!(normalize_credential("").is_err());
    assert!(normalize_credential("   ").is_err());
    assert!(normalize_credential("key with space").is_err());
    assert!(normalize_credential("key\twith-tab").is_err());
    assert!(normalize_credential("key\nsecond").is_err());
    assert!(normalize_credential("key\u{7f}control").is_err());
    // Env values: spaces-only is unavailable (None), never a usable key.
    assert_eq!(usable_env_credential("   "), None);
    assert_eq!(usable_env_credential(""), None);
    assert_eq!(
        usable_env_credential("  platon-key "),
        Some("platon-key".to_owned())
    );
    assert_eq!(usable_env_credential("key with space"), None);
}

#[test]
fn environment_references_are_limited_to_platon_names() {
    assert!(validate_environment_name("PLATON_LLM_KEY").is_ok());
    assert!(validate_environment_name("PLATON_KEY_2").is_ok());
    assert!(validate_environment_name("OPENAI_API_KEY").is_err());
    assert!(validate_environment_name("PLATON_bad").is_err());
    assert!(validate_environment_name("PLATON_TOKEN;touch_file").is_err());
}
