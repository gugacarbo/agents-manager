use super::*;

#[test]
fn verification_url_is_limited_to_meta_oauth_host() {
    assert!(validate_verification_url("https://auth.meta.com/device?code=ABCD-1234").is_ok());
    assert!(validate_verification_url("http://auth.meta.com/device").is_err());
    assert!(validate_verification_url("https://example.com/device").is_err());
    assert!(validate_verification_url("https://auth.meta.com.evil.com/device").is_err());
    assert!(validate_verification_url("https://user@auth.meta.com/device").is_err());
}

#[test]
fn environment_references_are_limited_to_meta_names() {
    assert!(validate_environment_name("META_API_KEY").is_ok());
    assert!(validate_environment_name("MODEL_API_KEY").is_ok());
    assert!(validate_environment_name("PLATON_LLM_KEY").is_err());
    assert!(validate_environment_name("META_").is_err());
    assert!(validate_environment_name("META_KEY-1").is_err());
}

#[test]
fn mint_response_parses_subscription_windows() {
    let value = json!({
        "api_key": "LLM|example",
        "user_email": "person@example.com",
        "subs_tier_name": "Muse Code Power Usage",
        "is_subs_active": true,
        "subs_usage": {
            "window": {"used_percent": 12, "resets_at": 1788431188, "window_duration_mins": 300},
            "weekly": {"used_percent": 34.5, "resets_at": 1788739200}
        }
    });
    let mint = parse_mint_response(&value).unwrap();
    assert_eq!(mint.email.as_deref(), Some("person@example.com"));
    assert_eq!(mint.plan.as_deref(), Some("Power Usage"));
    assert!(mint.subscription_active);
    let five_hour = mint.five_hour.expect("five hour window");
    assert_eq!(five_hour.used_percent, Some(12.0));
    assert_eq!(five_hour.window_duration_mins, Some(300.0));
    assert!(five_hour.reset_at.is_some());
    let weekly = mint.weekly.expect("weekly window");
    assert_eq!(weekly.used_percent, Some(34.5));
}

#[test]
fn quota_window_percent_is_clamped_to_0_100() {
    let over = parse_quota_window(Some(&json!({"used_percent": 150}))).expect("window");
    assert_eq!(over.used_percent, Some(100.0));
    let under = parse_quota_window(Some(&json!({"percentUsed": -5}))).expect("window");
    assert_eq!(under.used_percent, Some(0.0));
}

#[test]
fn mint_response_tolerates_missing_subscription_usage() {
    let value = json!({
        "api_key": "LLM|example",
        "user_email": "person@example.com",
        "subs_tier_name": "Muse Code Power Usage",
        "is_subs_active": true
    });
    let mint = parse_mint_response(&value).unwrap();
    assert!(mint.subscription_active);
    assert!(mint.five_hour.is_none());
    assert!(mint.weekly.is_none());
}

#[test]
fn only_auth_statuses_require_a_new_login() {
    let kind = |failure: Option<ProviderFailure>| failure.map(|failure| failure.kind);
    for status in [
        reqwest::StatusCode::UNAUTHORIZED,
        reqwest::StatusCode::FORBIDDEN,
    ] {
        assert_eq!(kind(mint_failure(status)), Some(FailureKind::AuthRejected));
        assert_eq!(
            kind(key_check_failure(status)),
            Some(FailureKind::AuthRejected)
        );
    }
    let throttled = reqwest::StatusCode::TOO_MANY_REQUESTS;
    assert_eq!(
        kind(mint_failure(throttled)),
        Some(FailureKind::RateLimited)
    );
    assert_eq!(
        kind(key_check_failure(throttled)),
        Some(FailureKind::RateLimited)
    );
    let billing = reqwest::StatusCode::PAYMENT_REQUIRED;
    assert_eq!(kind(key_check_failure(billing)), Some(FailureKind::Other));
    assert_eq!(kind(mint_failure(reqwest::StatusCode::OK)), None);
}

#[test]
fn device_poll_treats_throttle_and_5xx_as_pending_and_captures_refresh() {
    let throttled = parse_device_poll(
        reqwest::StatusCode::TOO_MANY_REQUESTS,
        &json!({"error": "slow_down"}),
    )
    .expect("poll parses");
    assert!(matches!(throttled, DevicePoll::Pending { slow_down: true }));

    let approved = parse_device_poll(
        reqwest::StatusCode::OK,
        &json!({"access_token": "tok", "refresh_token": "ref", "expires_in": 3600}),
    )
    .expect("poll parses");
    match approved {
        DevicePoll::Approved {
            refresh_token,
            expires_in,
            ..
        } => {
            assert_eq!(refresh_token.as_deref(), Some("ref"));
            assert_eq!(expires_in, Some(3600));
        }
        _ => panic!("expected Approved"),
    }
}

#[test]
fn resets_at_in_milliseconds_is_normalized_instead_of_dropped() {
    let window = parse_quota_window(Some(&json!({
        "used_percent": 10,
        "resets_at": 1_788_431_188_000u64
    })))
    .expect("window");
    assert_eq!(
        window.reset_at.as_deref(),
        Some("2026-09-03T10:26:28+00:00")
    );
    // Seconds keep working, and absurd values still become None.
    let seconds = parse_quota_window(Some(&json!({
        "used_percent": 10,
        "resets_at": 1_788_431_188u64
    })))
    .expect("window");
    assert_eq!(seconds.reset_at, window.reset_at);
    let absurd = parse_quota_window(Some(&json!({
        "used_percent": 10,
        "resets_at": 9_999_999_999_999_999u64
    })))
    .expect("window");
    assert_eq!(absurd.reset_at, None);
}

#[test]
fn models_response_requires_a_data_array_shape() {
    assert!(models_response_acceptable(
        &json!({"object": "list", "data": [{"id": "muse"}]})
    ));
    assert!(!models_response_acceptable(&json!({"object": "list"})));
    assert!(!models_response_acceptable(&json!({"data": "muse"})));
    assert!(!models_response_acceptable(&Value::Null));
}

#[test]
fn mint_response_rejects_incompatible_payload() {
    assert!(parse_mint_response(&json!({"unexpected": true})).is_err());
}

mod concurrency;
mod flows;

#[test]
fn quota_icon_follows_the_shared_gauge_rule_for_5h_and_7d() {
    let window = |used| {
        Some(MetaQuotaWindow {
            used_percent: Some(used),
            window_duration_mins: None,
            reset_at: None,
        })
    };
    let usage = MetaUsageSnapshot {
        fetched_at: "2026-12-10T12:00:00Z".to_owned(),
        email: None,
        plan: None,
        subscription_active: true,
        billing_kind: "subscription".to_owned(),
        five_hour: window(20.0),
        weekly: window(98.0),
    };
    let thresholds = agents_manager_claude_accounts::quota_icon::QuotaThresholds::default();
    assert_eq!(
        quota_icon::from_usage(Some(&usage), true, thresholds),
        QuotaIconPlan::from_usage(Some(20.0), Some(98.0), true)
    );
    assert_eq!(
        quota_icon::from_usage(Some(&usage), false, thresholds),
        QuotaIconPlan::from_usage(Some(20.0), Some(98.0), false)
    );
    assert_eq!(
        quota_icon::from_usage(None, true, thresholds),
        QuotaIconPlan::offline()
    );
}
