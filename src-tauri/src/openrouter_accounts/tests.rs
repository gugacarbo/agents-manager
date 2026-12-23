use super::*;
use std::sync::Mutex;

struct MockApi {
    snapshot: Mutex<Option<Result<KeySnapshot, String>>>,
    exchange: Mutex<Option<Result<String, String>>>,
}

impl MockApi {
    fn ok(usage: OpenRouterUsage) -> Self {
        Self {
            snapshot: Mutex::new(Some(Ok(KeySnapshot {
                label: Some("sk-or-v1-abcd".to_owned()),
                usage,
            }))),
            exchange: Mutex::new(Some(Ok("sk-or-v1-minted".to_owned()))),
        }
    }

    fn failing(message: &str) -> Self {
        Self {
            snapshot: Mutex::new(Some(Err(message.to_owned()))),
            exchange: Mutex::new(Some(Err(message.to_owned()))),
        }
    }
}

impl OpenRouterApi for MockApi {
    fn fetch_key(&self, _credential: &str) -> Result<KeySnapshot, String> {
        self.snapshot
            .lock()
            .map_err(|_| "lock poisoned".to_owned())?
            .take()
            .expect("fetch_key stub configured")
    }

    fn exchange_code(&self, _code: &str, _verifier: &str) -> Result<String, String> {
        self.exchange
            .lock()
            .map_err(|_| "lock poisoned".to_owned())?
            .take()
            .expect("exchange_code stub configured")
    }
}

#[derive(Default)]
struct MemorySecrets(Mutex<std::collections::HashMap<String, String>>);

impl SecretIo for MemorySecrets {
    fn store(&self, account_id: &str, secret: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "lock poisoned".to_owned())?
            .insert(account_id.to_owned(), secret.to_owned());
        Ok(())
    }

    fn lookup(&self, account_id: &str) -> Result<String, String> {
        self.0
            .lock()
            .map_err(|_| "lock poisoned".to_owned())?
            .get(account_id)
            .cloned()
            .ok_or_else(|| "missing secret".to_owned())
    }

    fn lookup_optional(&self, account_id: &str) -> Result<Option<String>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|_| "lock poisoned".to_owned())?
            .get(account_id)
            .cloned())
    }

    fn remove(&self, account_id: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "lock poisoned".to_owned())?
            .remove(account_id);
        Ok(())
    }
}

/// Serializes tests that drive the process-global connect gate
/// (`wait_for_code_*`, `late_cancel_*`): parallel runs otherwise race
/// on `begin()`/`cancel()` and flake.
fn connect_gate_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn sample_usage() -> OpenRouterUsage {
    OpenRouterUsage {
        daily_usd: 0.0,
        weekly_usd: 0.0,
        monthly_usd: 0.0,
        limit_usd: Some(25.0),
        remaining_usd: Some(18.4),
        limit_reset: Some("monthly".to_owned()),
        expires_at: Some("2027-01-01T00:00:00Z".to_owned()),
    }
}

#[test]
fn key_response_maps_usage_limit_and_expiry() {
    let value = json!({
        "data": {
            "hash": "abcd1234",
            "label": "sk-or-v1-abcd",
            "usage": 6.6,
            "usage_daily": 0.25,
            "usage_weekly": 1.5,
            "usage_monthly": 3.75,
            "limit": 25,
            "limit_remaining": 18.4,
            "limit_reset": "monthly",
            "is_free_tier": false,
            "expiration": "2027-01-01T00:00:00Z",
            "rate_limit": {"requests": 20, "interval": "10s"}
        }
    });
    let snapshot = parse_key_response(reqwest::StatusCode::OK, &value).expect("valid key response");
    assert_eq!(snapshot.label.as_deref(), Some("sk-or-v1-abcd"));
    let usage = &snapshot.usage;
    assert_eq!(usage.limit_usd, Some(25.0));
    assert_eq!(usage.remaining_usd, Some(18.4));
    assert_eq!(usage.limit_reset.as_deref(), Some("monthly"));
    assert_eq!(usage.expires_at.as_deref(), Some("2027-01-01T00:00:00Z"));
    assert_eq!(usage.daily_usd, 0.25);
    assert_eq!(usage.weekly_usd, 1.5);
    assert_eq!(usage.monthly_usd, 3.75);
}

#[test]
fn key_response_accepts_unlimited_and_expiring_free_keys() {
    let snapshot = parse_key_response(
        reqwest::StatusCode::OK,
        &json!({"data": {"hash": "free", "usage": 0, "usage_daily": 0, "usage_weekly": 0, "usage_monthly": 0, "limit": null, "limit_remaining": null,
            "is_free_tier": true, "rate_limit": {"requests": 50, "interval": "10s"}}}),
    )
    .expect("unlimited key response");
    assert_eq!(snapshot.usage.limit_usd, None);
    assert_eq!(snapshot.usage.remaining_usd, None);
    assert_eq!(snapshot.usage.limit_reset, None);
    assert_eq!(snapshot.usage.expires_at, None);
}

#[test]
fn key_response_rejects_non_key_bodies_and_rejections() {
    assert!(parse_key_response(reqwest::StatusCode::OK, &json!({})).is_err());
    assert!(
        parse_key_response(
            reqwest::StatusCode::OK,
            &json!({"data": {"usage": "not-a-number"}})
        )
        .is_err()
    );
    assert!(parse_key_response(reqwest::StatusCode::UNAUTHORIZED, &json!({})).is_err());
    assert!(parse_key_response(reqwest::StatusCode::BAD_GATEWAY, &json!({})).is_err());
}

#[test]
fn exchange_response_extracts_the_minted_key() {
    let expected = "test-exchange-placeholder";
    let key = parse_exchange_response(reqwest::StatusCode::OK, &json!({"key": expected}))
        .expect("valid exchange response");
    assert_eq!(key, expected);
    assert!(parse_exchange_response(reqwest::StatusCode::OK, &json!({})).is_err());
    assert!(
        parse_exchange_response(reqwest::StatusCode::BAD_REQUEST, &json!({"error": "x"})).is_err()
    );
}

#[test]
fn pkce_challenge_matches_the_rfc7636_vector() {
    // RFC 7636 appendix B: verifier "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"
    // maps to challenge "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM".
    assert_eq!(
        pkce_code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

mod flows;

fn add_with_store(
    name: Option<&str>,
    credential: &str,
    source: OpenRouterCredentialSource,
    store: &Path,
    secrets: &dyn SecretIo,
    api: &dyn OpenRouterApi,
) -> Result<OpenRouterAccount, String> {
    let snapshot = api.fetch_key(credential)?;
    register_key(
        name.map(str::to_owned),
        credential,
        source,
        snapshot,
        store,
        secrets,
        None,
    )
}

fn list_with_store(store: &Path) -> Result<Vec<OpenRouterAccount>, String> {
    let _guard = lock_registry()?;
    let registry = read_registry_at(store)?;
    let cache = session_cache()
        .lock()
        .map_err(|_| "OpenRouter account data is unavailable.".to_owned())?;
    Ok(registry
        .accounts
        .iter()
        .map(|account| view_account(account, cache.get(&account.id)))
        .collect())
}
