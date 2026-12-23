use super::*;

#[test]
fn auth_url_carries_pkce_state_and_callback() {
    let url = build_auth_url(
        "http://127.0.0.1:51234/callback",
        "challenge-value",
        "state-value",
        Some("agents manager"),
    )
    .expect("valid auth url");
    assert!(url.starts_with("https://openrouter.ai/auth?"));
    assert!(url.contains("code_challenge_method=S256"));
    assert!(url.contains("code_challenge=challenge-value"));
    assert!(url.contains("state=state-value"));
    assert!(url.contains("callback_url=http%3A%2F%2F127.0.0.1%3A51234%2Fcallback"));
    assert!(url.contains("key_label=agents+manager"));
}

#[test]
fn callback_codes_are_only_accepted_with_the_expected_state() {
    assert_eq!(
        classify_callback("/callback?code=abc123&state=known", "known"),
        CallbackOutcome::Code("abc123".to_owned())
    );
    assert_eq!(
        classify_callback("/callback?code=abc123&state=other", "known"),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        classify_callback("/callback?state=known", "known"),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        classify_callback("/callback?code=abc123", "known"),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        classify_callback("/other?code=abc123&state=known", "known"),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        classify_callback("not-a-target", "known"),
        CallbackOutcome::Ignored
    );
}

#[test]
fn callback_classification_requires_matching_state_to_end_the_flow() {
    assert_eq!(
        classify_callback("/callback?code=abc&state=known", "known"),
        CallbackOutcome::Code("abc".to_owned())
    );
    assert_eq!(
        classify_callback("/callback?error=access_denied&state=known", "known"),
        CallbackOutcome::Denied
    );
    // Denial/success without our state must not terminate the flow.
    assert_eq!(
        classify_callback("/callback?error=access_denied&state=other", "known"),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        classify_callback("/callback?code=abc&state=other", "known"),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        classify_callback("/favicon.ico", "known"),
        CallbackOutcome::Ignored
    );
    assert_eq!(
        classify_callback("/callback?state=known", "known"),
        CallbackOutcome::Ignored
    );
}

#[test]
fn wait_for_code_keeps_listening_after_invalid_connections() {
    let _gate = connect_gate_test_lock();
    use std::io::{Read, Write};

    let generation = connect_gate().begin().expect("begin connect");
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind callback listener");
    let port = listener.local_addr().expect("listener addr").port();
    let waiter = thread::spawn(move || {
        let outcome = wait_for_code(
            &listener,
            "state-xyz",
            Instant::now() + Duration::from_secs(10),
            generation,
        );
        connect_gate().finish(generation);
        outcome
    });

    let probe = |target: &str| -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to listener");
        stream
            .write_all(format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_bytes())
            .expect("write request");
        let mut response = Vec::new();
        let mut buf = [0u8; 1024];
        loop {
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => response.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                // A reset after the response bytes arrived is fine:
                // the status line is already in hand.
                Err(_) if !response.is_empty() => break,
                Err(e) => panic!("read response: {e}"),
            }
        }
        String::from_utf8_lossy(&response).into_owned()
    };

    // Stray scan and wrong-state forgery: 400, flow stays alive.
    assert!(probe("/favicon.ico").contains("400"));
    assert!(probe("/callback?code=forged&state=wrong").contains("400"));
    assert!(probe("/callback?error=access_denied&state=wrong").contains("400"));
    // The real redirect ends the wait with its code.
    assert!(probe("/callback?code=real-code&state=state-xyz").contains("200"));
    assert_eq!(
        waiter.join().expect("waiter thread"),
        Ok("real-code".to_owned())
    );
}

#[test]
fn callback_denials_fail_without_exposing_the_query() {
    assert_eq!(
        classify_callback("/callback?error=access_denied&state=known", "known"),
        CallbackOutcome::Denied
    );
}

#[test]
fn credential_input_rejects_empty_or_multiline_keys() {
    assert!(normalize_credential("sk-or-v1-abc").is_ok());
    assert!(normalize_credential("").is_err());
    assert!(normalize_credential("   ").is_err());
    // Surrounding whitespace is trimmed away...
    assert_eq!(
        normalize_credential("  sk-or-v1-abc\n").expect("trimmed key"),
        "sk-or-v1-abc"
    );
    // ...but internal whitespace/control chars are invalid format.
    assert!(normalize_credential("sk-or-v1-abc\r\nsecond").is_err());
    assert!(normalize_credential("sk-or v1-abc").is_err());
    assert!(normalize_credential("sk-or\tv1-abc").is_err());
    assert!(normalize_credential("sk-or\u{7f}abc").is_err());
}

#[test]
fn late_cancel_before_secret_store_adds_no_account() {
    let _gate = connect_gate_test_lock();
    let store = tempfile::tempdir().expect("temporary store");
    let store_path = store.path().to_path_buf();
    let secrets = MemorySecrets::default();
    let generation = connect_gate().begin().expect("begin connect");
    connect_gate().cancel();
    let snapshot = KeySnapshot {
        label: None,
        usage: sample_usage(),
    };
    let result = register_key(
        None,
        "sk-or-v1-minted",
        OpenRouterCredentialSource::OAuth,
        snapshot,
        &store_path,
        &secrets,
        Some(generation),
    );
    connect_gate().finish(generation);
    assert!(result.is_err());
    assert!(list_with_store(&store_path).expect("list").is_empty());
    assert_eq!(secrets.0.lock().expect("secrets").len(), 0);
}

/// Secret store that cancels the connect gate right after writing, to
/// exercise the post-store/under-lock recheck compensation path.
#[derive(Default)]
struct CancelOnStoreSecrets {
    inner: MemorySecrets,
}

impl SecretIo for CancelOnStoreSecrets {
    fn store(&self, account_id: &str, label: &str, secret: &str) -> Result<(), String> {
        self.inner.store(account_id, label, secret)?;
        connect_gate().cancel();
        Ok(())
    }

    fn lookup(&self, account_id: &str) -> Result<String, String> {
        self.inner.lookup(account_id)
    }

    fn lookup_optional(&self, account_id: &str) -> Result<Option<String>, String> {
        self.inner.lookup_optional(account_id)
    }

    fn remove(&self, account_id: &str) -> Result<(), String> {
        self.inner.remove(account_id)
    }
}

#[test]
fn cancel_during_secret_store_is_compensated_without_account() {
    let _gate = connect_gate_test_lock();
    let store = tempfile::tempdir().expect("temporary store");
    let store_path = store.path().to_path_buf();
    let secrets = CancelOnStoreSecrets::default();
    let generation = connect_gate().begin().expect("begin connect");
    let snapshot = KeySnapshot {
        label: None,
        usage: sample_usage(),
    };
    let result = register_key(
        None,
        "sk-or-v1-minted",
        OpenRouterCredentialSource::OAuth,
        snapshot,
        &store_path,
        &secrets,
        Some(generation),
    );
    connect_gate().finish(generation);
    assert!(result.is_err());
    assert!(list_with_store(&store_path).expect("list").is_empty());
    assert_eq!(secrets.inner.0.lock().expect("secrets").len(), 0);
}

#[test]
fn labels_never_echo_the_credential() {
    assert_eq!(
        sanitize_label(Some("sk-or-v1-abc".to_owned()), "sk-or-v1-abc"),
        None
    );
    assert_eq!(
        sanitize_label(Some("My key".to_owned()), "sk-or-v1-abc"),
        Some("My key".to_owned())
    );
}

#[test]
fn added_accounts_persist_and_refresh_round_trip() {
    let store = tempfile::tempdir().expect("temporary store");
    let store_path = store.path().to_path_buf();
    let secrets = MemorySecrets::default();
    let account = add_with_store(
        Some("Personal"),
        "sk-or-v1-abc",
        OpenRouterCredentialSource::ApiKey,
        &store_path,
        &secrets,
        &MockApi::ok(sample_usage()),
    )
    .expect("account added");
    assert_eq!(account.name, "Personal");
    assert_eq!(account.source, OpenRouterCredentialSource::ApiKey);
    assert_eq!(account.usage, Some(sample_usage()));
    assert!(account.last_checked_at.is_some());
    assert_eq!(account.error, None);
    assert_eq!(
        secrets.lookup(&account.id).expect("secret stored"),
        "sk-or-v1-abc"
    );

    let listed = list_with_store(&store_path).expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].usage, Some(sample_usage()));

    let refreshed = refresh_with(
        &store_path,
        &secrets,
        &MockApi::ok(OpenRouterUsage {
            daily_usd: 1.0,
            weekly_usd: 2.0,
            monthly_usd: 3.0,
            limit_usd: None,
            remaining_usd: None,
            limit_reset: None,
            expires_at: None,
        }),
        &account.id,
    )
    .expect("refresh");
    assert_eq!(refreshed.usage.map(|usage| usage.monthly_usd), Some(3.0));
    assert_eq!(refreshed.error, None);

    remove_with(&store_path, &secrets, &account.id).expect("removed");
    assert!(
        list_with_store(&store_path)
            .expect("list after remove")
            .is_empty()
    );
    assert!(
        secrets
            .lookup_optional(&account.id)
            .expect("secret lookup")
            .is_none()
    );
}

#[test]
fn refresh_failures_keep_the_cached_snapshot_and_record_the_error() {
    let store = tempfile::tempdir().expect("temporary store");
    let store_path = store.path().to_path_buf();
    let secrets = MemorySecrets::default();
    let account = add_with_store(
        None,
        "sk-or-v1-abc",
        OpenRouterCredentialSource::OAuth,
        &store_path,
        &secrets,
        &MockApi::ok(sample_usage()),
    )
    .expect("account added");

    let refreshed = refresh_with(
        &store_path,
        &secrets,
        &MockApi::failing("OpenRouter rejected this key. Check the key and try again."),
        &account.id,
    )
    .expect("refresh returns the cached view");
    assert_eq!(refreshed.usage, Some(sample_usage()));
    assert_eq!(
        refreshed.error.as_deref(),
        Some("OpenRouter rejected this key. Check the key and try again.")
    );

    // A missing secret also surfaces as a sanitized error, not a panic.
    secrets.0.lock().expect("secrets mutex").clear();
    let refreshed = refresh_with(
        &store_path,
        &secrets,
        &MockApi::ok(sample_usage()),
        &account.id,
    )
    .expect("refresh returns the cached view");
    assert_eq!(refreshed.usage, Some(sample_usage()));
    assert!(refreshed.error.is_some());
}

#[test]
fn refresh_error_persists_across_restart_without_session() {
    let store = tempfile::tempdir().expect("temporary store");
    let store_path = store.path().to_path_buf();
    let secrets = MemorySecrets::default();
    let account = add_with_store(
        None,
        "sk-or-v1-abc",
        OpenRouterCredentialSource::ApiKey,
        &store_path,
        &secrets,
        &MockApi::ok(sample_usage()),
    )
    .expect("account added");

    let _refreshed = refresh_with(
        &store_path,
        &secrets,
        &MockApi::failing("OpenRouter rejected this key. Check the key and try again."),
        &account.id,
    )
    .expect("refresh returns the cached view");

    // Simulate a restart: drop the in-memory session entirely.
    session_cache()
        .lock()
        .expect("session cache")
        .remove(&account.id);
    let listed = list_with_store(&store_path).expect("list after restart");
    assert_eq!(
        listed[0].error.as_deref(),
        Some("OpenRouter rejected this key. Check the key and try again.")
    );
    assert_eq!(listed[0].usage, Some(sample_usage()));

    // A later success clears the persisted error.
    let _recovered = refresh_with(
        &store_path,
        &secrets,
        &MockApi::ok(sample_usage()),
        &account.id,
    )
    .expect("refresh succeeds");
    session_cache()
        .lock()
        .expect("session cache")
        .remove(&account.id);
    let listed = list_with_store(&store_path).expect("list after recovery");
    assert_eq!(listed[0].error, None);
}

#[test]
fn unknown_accounts_are_rejected_sanitely() {
    let store = tempfile::tempdir().expect("temporary store");
    let secrets = MemorySecrets::default();
    assert!(
        refresh_with(
            store.path(),
            &secrets,
            &MockApi::ok(sample_usage()),
            "missing-id"
        )
        .is_err()
    );
    assert!(remove_with(store.path(), &secrets, "missing-id").is_err());
}

/// Holds each key read back until a second one happens (or a short timeout),
/// which is how two removals of one account used to interleave.
#[derive(Default)]
struct RendezvousSecrets {
    inner: MemorySecrets,
    reads: std::sync::Mutex<usize>,
    arrived: std::sync::Condvar,
}

impl SecretIo for RendezvousSecrets {
    fn store(&self, account_id: &str, label: &str, secret: &str) -> Result<(), String> {
        self.inner.store(account_id, label, secret)
    }

    fn lookup(&self, account_id: &str) -> Result<String, String> {
        self.inner.lookup(account_id)
    }

    fn lookup_optional(&self, account_id: &str) -> Result<Option<String>, String> {
        let secret = self.inner.lookup_optional(account_id);
        let mut reads = self.reads.lock().expect("reads");
        *reads += 1;
        self.arrived.notify_all();
        let _wait = self
            .arrived
            .wait_timeout_while(reads, Duration::from_millis(300), |reads| *reads < 2)
            .expect("reads");
        secret
    }

    fn remove(&self, account_id: &str) -> Result<(), String> {
        self.inner.remove(account_id)
    }
}

#[test]
fn concurrent_removals_leave_no_key_behind() {
    let store = tempfile::tempdir().expect("temporary store");
    let store_path = store.path().to_path_buf();
    let secrets = RendezvousSecrets::default();
    let account = add_with_store(
        None,
        "sk-or-v1-abc",
        OpenRouterCredentialSource::ApiKey,
        &store_path,
        &secrets,
        &MockApi::ok(sample_usage()),
    )
    .expect("account added");

    let removed = std::thread::scope(|scope| {
        let removals =
            [0, 1].map(|_| scope.spawn(|| remove_with(&store_path, &secrets, &account.id)));
        removals.map(|removal| removal.join().expect("removal"))
    });

    assert_eq!(removed.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(secrets.inner.0.lock().expect("secrets").len(), 0);
}

/// Fails only after another refresh of the same account has succeeded.
struct FailsAfterNewerSuccess<'a> {
    store: &'a Path,
    secrets: &'a MemorySecrets,
    account_id: &'a str,
    newer: OpenRouterUsage,
}

impl OpenRouterApi for FailsAfterNewerSuccess<'_> {
    fn fetch_key(&self, _credential: &str) -> Result<KeySnapshot, String> {
        refresh_with(
            self.store,
            self.secrets,
            &MockApi::ok(self.newer.clone()),
            self.account_id,
        )?;
        Err("offline".to_owned())
    }

    fn exchange_code(&self, _code: &str, _verifier: &str) -> Result<String, String> {
        Err("unused".to_owned())
    }
}

#[test]
fn a_late_failure_keeps_the_newer_snapshot() {
    let store = tempfile::tempdir().expect("temporary store");
    let store_path = store.path().to_path_buf();
    let secrets = MemorySecrets::default();
    let account = add_with_store(
        None,
        "sk-or-v1-abc",
        OpenRouterCredentialSource::ApiKey,
        &store_path,
        &secrets,
        &MockApi::ok(sample_usage()),
    )
    .expect("account added");
    let newer = OpenRouterUsage {
        monthly_usd: 9.0,
        ..sample_usage()
    };
    let api = FailsAfterNewerSuccess {
        store: &store_path,
        secrets: &secrets,
        account_id: &account.id,
        newer: newer.clone(),
    };

    let refreshed = refresh_with(&store_path, &secrets, &api, &account.id).expect("refresh");

    assert_eq!(refreshed.error.as_deref(), Some("offline"));
    assert_eq!(refreshed.usage, Some(newer));
}
