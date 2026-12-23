use super::*;

#[test]
fn parses_optional_windows_and_prefers_grouped_limits() {
    let response = json!({
        "rateLimits":{"primary":{"usedPercent":12}},
        "rateLimitsByLimitId":{"codex":{"limitName":"Codex","primary":{"usedPercent":77,"windowDurationMins":300,"resetsAt":1234},"secondary":null}}
    });
    let grouped = response
        .get("rateLimitsByLimitId")
        .and_then(Value::as_object)
        .unwrap();
    let (id, bucket) = grouped.iter().next().unwrap();
    let group = CodexQuotaGroup {
        id: id.clone(),
        name: bucket
            .get("limitName")
            .and_then(Value::as_str)
            .map(str::to_owned),
        primary: parse_window(bucket.get("primary")),
        secondary: parse_window(bucket.get("secondary")),
    };
    assert_eq!(group.id, "codex");
    assert_eq!(group.name.as_deref(), Some("Codex"));
    assert_eq!(
        group.primary.as_ref().map(|window| window.used_percent),
        Some(77)
    );
    assert!(group.secondary.is_none());
}

#[test]
fn auth_required_is_classified_before_rate_limit_substrings() {
    // Real app-server wording: the auth error mentions "rate limits".
    assert!(is_auth_required_error(
        "codex account authentication required to read rate limits",
        Some(-32600)
    ));
    assert!(is_auth_required_error("", Some(401)));
    assert!(!is_auth_required_error(
        "rate limit exceeded, retry later",
        Some(429)
    ));
    assert!(!is_auth_required_error("too many requests", None));
    // And it must not arm the rate-limit cooldown.
    assert_eq!(
        cooldown_until("This account needs a new login. Reconnect to continue."),
        None
    );
}

#[test]
fn private_store_files_have_restricted_permissions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("private/accounts.json");
    write_private(&path, b"{} ").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn reconnect_identity_requires_confirmation_when_stable_fields_are_missing() {
    let saved = CodexIdentity {
        email: Some("Person@example.com".to_owned()),
        plan: Some("plus".to_owned()),
        workspace_id: Some("workspace-1".to_owned()),
    };
    let same = CodexIdentity {
        email: Some("person@example.com".to_owned()),
        plan: None,
        workspace_id: Some("workspace-1".to_owned()),
    };
    let other_workspace = CodexIdentity {
        workspace_id: Some("workspace-2".to_owned()),
        ..same.clone()
    };
    let unknown = CodexIdentity {
        email: None,
        plan: None,
        workspace_id: None,
    };
    assert_eq!(compare_identity(&saved, &same), IdentityMatch::Match);
    assert_eq!(
        compare_identity(&saved, &other_workspace),
        IdentityMatch::Mismatch
    );
    assert_eq!(compare_identity(&saved, &unknown), IdentityMatch::Unknown);
    let missing_workspace = CodexIdentity {
        workspace_id: None,
        ..same
    };
    assert_eq!(
        compare_identity(&saved, &missing_workspace),
        IdentityMatch::Unknown
    );
}

#[test]
fn unavailable_codex_leaves_no_pending_profile() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("store");
    let service = CodexAccountsState::with_runtime(
        root.clone(),
        directory.path().join("missing-codex").into_os_string(),
        false,
    );
    assert!(service.start_login(None).is_err());
    assert!(service.list().unwrap().is_empty());
    assert_eq!(fs::read_dir(root.join("profiles")).unwrap().count(), 0);
}

#[test]
fn parse_window_accepts_fractional_used_percent_with_clamp() {
    let fractional = parse_window(Some(&json!({"usedPercent": 12.5}))).expect("window");
    assert_eq!(fractional.used_percent, 13);
    let fractional_down = parse_window(Some(&json!({"usedPercent": 12.4}))).expect("window");
    assert_eq!(fractional_down.used_percent, 12);
    let over = parse_window(Some(&json!({"usedPercent": 150.7}))).expect("window");
    assert_eq!(over.used_percent, 100);
    let under = parse_window(Some(&json!({"usedPercent": -3.2}))).expect("window");
    assert_eq!(under.used_percent, 0);
    let integer = parse_window(Some(&json!({"usedPercent": 25}))).expect("window");
    assert_eq!(integer.used_percent, 25);
    assert!(parse_window(Some(&json!({"usedPercent": "12.5"}))).is_none());
    assert!(parse_window(None).is_none());
}

#[test]
fn request_deadline_is_total_across_interleaved_notifications() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("fake-codex-slow");
    let script = r##"#!/usr/bin/python3
import json, sys, time
for line in sys.stdin:
    request = json.loads(line)
    method = request.get("method")
    request_id = request.get("id")
    if request_id is None:
        continue
    if method == "slow":
        for _ in range(20):
            print(json.dumps({"method": "account/updated", "params": {}}), flush=True)
            time.sleep(0.1)
        print(json.dumps({"id": request_id, "result": {}}), flush=True)
    else:
        print(json.dumps({"id": request_id, "result": {}}), flush=True)
"##;
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();

    let profile = directory.path().join("private-profile");
    let mut client = RpcClient::spawn_with(&profile, executable.as_os_str()).unwrap();
    client.initialize().unwrap();
    // Notifications arrive every 100ms, but the 400ms total deadline
    // must expire long before the response at ~2s: the old per-message
    // timeout would have waited for the result.
    let started = Instant::now();
    let error = client
        .request_with_timeout("slow", json!({}), Duration::from_millis(400))
        .expect_err("total deadline expires despite notifications");
    assert!(error.contains("did not respond"));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn login_url_is_limited_to_official_auth_origin() {
    assert!(validate_auth_url("https://auth.openai.com/codex/authorize").is_ok());
    assert!(validate_auth_url("https://evil.example/auth.openai.com").is_err());
    assert!(validate_auth_url("https://auth.openai.com.evil.example/").is_err());
}

#[test]
fn app_server_json_rpc_login_and_quota_flow_uses_isolated_profile() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("fake-codex");
    let script = r##"#!/usr/bin/python3
import json, sys
for line in sys.stdin:
    request = json.loads(line)
    method = request.get("method")
    request_id = request.get("id")
    if request_id is None:
        continue
    if method == "account/login/start":
        print(json.dumps({"method": "account/updated", "params": {"loginId": "login-1"}}), flush=True)
        print(json.dumps({"id": request_id, "result": {"type": "chatgpt", "authUrl": "https://auth.openai.com/authorize", "loginId": "login-1"}}), flush=True)
        print(json.dumps({"method": "account/rateLimits/updated", "params": {"loginId": "login-1"}}), flush=True)
        print(json.dumps({"method": "account/login/completed", "params": {"loginId": "other-login", "success": True}}), flush=True)
        print(json.dumps({"method": "account/login/completed", "params": {"loginId": "login-1", "success": True}}), flush=True)
    elif method == "account/read":
        print(json.dumps({"id": request_id, "result": {"requiresOpenaiAuth": True, "account": {"type": "chatgpt", "email": "person@example.com", "planType": "plus"}}}), flush=True)
    elif method == "account/rateLimits/read":
        print(json.dumps({"id": request_id, "result": {"accountId": "workspace-1", "rateLimitsByLimitId": {"codex": {"limitName": "Codex", "primary": {"usedPercent": 25, "windowDurationMins": 300, "resetsAt": 1900000000}, "secondary": None}}}}), flush=True)
    else:
        print(json.dumps({"id": request_id, "result": {}}), flush=True)
"##;
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();

    let profile = directory.path().join("private-profile");
    let mut client = RpcClient::spawn_with(&profile, executable.as_os_str()).unwrap();
    client.initialize().unwrap();
    let login = client
        .request(
            "account/login/start",
            json!({"type":"chatgpt","codexStreamlinedLogin":true}),
        )
        .unwrap();
    assert_eq!(login["loginId"], "login-1");
    assert!(
        client
            .wait_notification("account/login/completed", "login-1")
            .unwrap()
    );
    let identity = read_identity(&mut client).unwrap();
    assert_eq!(identity.email.as_deref(), Some("person@example.com"));
    assert_eq!(identity.workspace_id.as_deref(), Some("workspace-1"));
    let (quota, _) = quota_snapshot(&mut client).unwrap();
    assert_eq!(quota.groups.len(), 1);
    assert_eq!(quota.groups[0].id, "codex");
    assert_eq!(quota.groups[0].primary.as_ref().unwrap().used_percent, 25);
    assert!(profile.is_dir());
}

#[test]
fn state_persists_isolated_accounts_stales_failures_and_rejects_mismatched_reconnect() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("codex-store");
    let profiles = root.join("profiles");
    create_private_dir(&profiles).unwrap();
    let executable = directory.path().join("fake-codex");
    let script = r##"#!/usr/bin/python3
import json, os, sys
from pathlib import Path
profile = Path(os.environ["CODEX_HOME"])
for line in sys.stdin:
    request = json.loads(line)
    method = request.get("method")
    request_id = request.get("id")
    if request_id is None:
        continue
    if method == "account/login/start":
        print(json.dumps({"id": request_id, "result": {"type": "chatgpt", "authUrl": "https://auth.openai.com/authorize", "loginId": "login-1"}}), flush=True)
        print(json.dumps({"method": "account/login/completed", "params": {"loginId": "login-1", "success": True}}), flush=True)
    elif method == "account/read":
        account = None
        if not (profile / "logged-out").exists():
            identity = json.loads((profile / "identity.json").read_text())
            account = {"type": "chatgpt", "email": identity["email"], "planType": "plus"}
        print(json.dumps({"id": request_id, "result": {"requiresOpenaiAuth": True, "account": account}}), flush=True)
    elif method == "account/rateLimits/read":
        count_path = profile / "quota-reads"
        count = int(count_path.read_text()) if count_path.exists() else 0
        count_path.write_text(str(count + 1))
        if (profile / "fail-rate").exists():
            print(json.dumps({"id": request_id, "error": {"code": 429, "message": "rate limit; secret token omitted"}}), flush=True)
        else:
            identity = json.loads((profile / "identity.json").read_text())
            print(json.dumps({"id": request_id, "result": {"accountId": identity["workspaceId"], "rateLimitsByLimitId": {"codex": {"limitName": "Codex", "primary": {"usedPercent": 25, "windowDurationMins": 300, "resetsAt": 1900000000}, "secondary": None}}}}), flush=True)
    elif method == "account/logout":
        print(json.dumps({"id": request_id, "result": {}}), flush=True)
    else:
        print(json.dumps({"id": request_id, "result": {}}), flush=True)
"##;
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();

    let first_profile = profiles.join("profile-one");
    let second_profile = profiles.join("profile-two");
    create_private_dir(&first_profile).unwrap();
    create_private_dir(&second_profile).unwrap();
    fs::write(
        first_profile.join("identity.json"),
        r#"{"email":"first@example.com","workspaceId":"workspace-one"}"#,
    )
    .unwrap();
    fs::write(
        second_profile.join("identity.json"),
        r#"{"email":"second@example.com","workspaceId":"workspace-two"}"#,
    )
    .unwrap();
    let quota = CodexQuotaSnapshot {
        fetched_at: now_iso(),
        groups: vec![CodexQuotaGroup {
            id: "codex".to_owned(),
            name: Some("Codex".to_owned()),
            primary: Some(CodexQuotaWindow {
                used_percent: 10,
                window_duration_mins: Some(300),
                resets_at: Some(1_900_000_000),
            }),
            secondary: None,
        }],
    };
    let registry = Registry {
        accounts: vec![
            StoredAccount {
                id: "account-one".to_owned(),
                profile_id: "profile-one".to_owned(),
                identity: CodexIdentity {
                    email: Some("first@example.com".to_owned()),
                    plan: Some("plus".to_owned()),
                    workspace_id: Some("workspace-one".to_owned()),
                },
                status: CodexAccountStatus::Ready,
                quota: Some(quota.clone()),
                stale: false,
                error: None,
                retry_after: None,
            },
            StoredAccount {
                id: "account-two".to_owned(),
                profile_id: "profile-two".to_owned(),
                identity: CodexIdentity {
                    email: Some("second@example.com".to_owned()),
                    plan: Some("plus".to_owned()),
                    workspace_id: Some("workspace-two".to_owned()),
                },
                status: CodexAccountStatus::Ready,
                quota: Some(quota),
                stale: false,
                error: None,
                retry_after: None,
            },
        ],
    };
    save_registry(&root, &registry).unwrap();

    let service =
        CodexAccountsState::with_runtime(root.clone(), executable.clone().into_os_string(), false);
    let refreshed = service.refresh_all().unwrap();
    assert_eq!(refreshed.len(), 2);
    assert_eq!(refreshed[0].email.as_deref(), Some("first@example.com"));
    assert_eq!(refreshed[1].email.as_deref(), Some("second@example.com"));
    assert!(refreshed.iter().all(|account| !account.stale));

    fs::write(first_profile.join("fail-rate"), "1").unwrap();
    let stale = service.refresh_one_forced("account-one").unwrap();
    assert!(stale.stale);
    assert!(stale.quota.is_some());
    assert_eq!(
        stale.error.as_deref(),
        Some("The Codex service is rate limiting this account.")
    );
    let count_before = fs::read_to_string(first_profile.join("quota-reads")).unwrap();
    let still_cooled = service.refresh_one("account-one").unwrap();
    assert_eq!(
        fs::read_to_string(first_profile.join("quota-reads")).unwrap(),
        count_before
    );
    assert_eq!(still_cooled.error, stale.error);
    assert_eq!(
        CodexAccountsState::with_runtime(root.clone(), executable.clone().into_os_string(), false)
            .list()
            .unwrap()
            .len(),
        2
    );

    let attempt = service.start_login(Some("account-one".to_owned())).unwrap();
    let attempt_profile = profiles.join(&attempt.attempt_id);
    fs::write(
        attempt_profile.join("identity.json"),
        r#"{"email":"other@example.com","workspaceId":"other-workspace"}"#,
    )
    .unwrap();
    let result = service.complete_login(&attempt.attempt_id, false).unwrap();
    assert!(matches!(result, CodexLoginCompletion::Failed { .. }));
    assert!(!attempt_profile.exists());
    let persisted = load_registry(&root).unwrap();
    let saved = persisted
        .accounts
        .iter()
        .find(|account| account.id == "account-one")
        .unwrap();
    assert_eq!(saved.profile_id, "profile-one");
    assert!(first_profile.is_dir());

    let reconnect = service.start_login(Some("account-one".to_owned())).unwrap();
    let replacement = profiles.join(&reconnect.attempt_id);
    fs::copy(
        first_profile.join("identity.json"),
        replacement.join("identity.json"),
    )
    .unwrap();
    assert!(matches!(
        service
            .complete_login(&reconnect.attempt_id, false)
            .unwrap(),
        CodexLoginCompletion::Completed { .. }
    ));
    assert_eq!(
        load_registry(&root).unwrap().accounts[0].profile_id,
        reconnect.attempt_id
    );
    assert!(!first_profile.exists());
    fs::write(replacement.join("logged-out"), "").unwrap();
    let disconnected = service.refresh_one_forced("account-one").unwrap();
    assert!(matches!(
        disconnected.status,
        CodexAccountStatus::LoginRequired
    ));
    assert!(disconnected.stale);
    assert!(disconnected.quota.is_some());

    let cancel = service.start_login(None).unwrap();
    let cancel_profile = profiles.join(&cancel.attempt_id);
    assert!(cancel_profile.is_dir());
    service.cancel_login(&cancel.attempt_id).unwrap();
    assert!(!cancel_profile.exists());

    let expired = service.start_login(None).unwrap();
    service
        .inner
        .lock()
        .unwrap()
        .attempts
        .get_mut(&expired.attempt_id)
        .unwrap()
        .deadline = SystemTime::UNIX_EPOCH;
    assert!(matches!(
        service.complete_login(&expired.attempt_id, false).unwrap(),
        CodexLoginCompletion::Failed { .. }
    ));
    assert!(!profiles.join(&expired.attempt_id).exists());
}

mod concurrency;
mod removal;

#[test]
fn stop_closes_stdin_so_the_service_can_finish_its_writes() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("fake-codex-stop");
    let marker = directory.path().join("stopped");
    let script = format!(
        "#!/usr/bin/python3\nimport sys\nsys.stdin.read()\nopen('{}', 'w').close()\n",
        marker.display()
    );
    fs::write(&executable, script).unwrap();
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();

    let profile = directory.path().join("private-profile");
    let mut client = RpcClient::spawn_with(&profile, executable.as_os_str()).unwrap();
    client.stop();

    assert!(
        marker.exists(),
        "the service was killed before it saw end of input"
    );
}
