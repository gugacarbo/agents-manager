#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod mocks;

use agents_manager_claude_accounts::STORE_NAME;
use agents_manager_claude_accounts::desktop::ClaudeDesktopDir;
use agents_manager_claude_accounts::problem::AccountProblem;
use agents_manager_claude_accounts::source::{
    AccountProfile, QuotaWindow, QuotaWindows, SourceError,
};
use agents_manager_claude_accounts::switcher::{ClaudeDesktopSwitcher, SwitcherError};
use mocks::*;
use std::fs::{self};
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn switcher_full_lifecycle_auto_discovery_switch_rollback_quotas_429_401_and_remove() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop_dir = tmp.path().join("Claude");
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());
    fs::create_dir_all(desktop.dir()).unwrap();

    let clock_ms = Arc::new(std::sync::atomic::AtomicU64::new(1_700_000_000_000));
    let clock = {
        let clock_ms = clock_ms.clone();
        Arc::new(move || UNIX_EPOCH + Duration::from_millis(clock_ms.load(Ordering::SeqCst)))
    };

    let proc_ctrl = Arc::new(MockProcess::new(true));
    let api = Arc::new(MockApi::default());
    let ssh = Arc::new(MockSsh::default());

    let tok_a = encrypt_v10_token_cache("acc-a", "tok-a", 1_800_000_000_000);
    let tok_b = encrypt_v10_token_cache("acc-b", "tok-b", 1_800_000_000_000);

    api.profiles.lock().unwrap().insert(
        "tok-a".into(),
        Ok(AccountProfile {
            uuid: "acc-a".into(),
            org_uuid: "org-a".into(),
            display_name: "Alice".into(),
            email: "alice@example.com".into(),
            plan: "Max".into(),
        }),
    );
    api.usages.lock().unwrap().insert(
        "tok-a".into(),
        Ok(QuotaWindows {
            five_hour: Some(QuotaWindow {
                utilization: Some(30.0),
                resets_at: Some("2026-12-01T18:00:00Z".into()),
            }),
            seven_day: Some(QuotaWindow {
                utilization: Some(45.0),
                resets_at: None,
            }),
        }),
    );
    api.profiles.lock().unwrap().insert(
        "tok-b".into(),
        Ok(AccountProfile {
            uuid: "acc-b".into(),
            org_uuid: "org-b".into(),
            display_name: "Bob".into(),
            email: "bob@example.com".into(),
            plan: "Pro".into(),
        }),
    );
    api.usages.lock().unwrap().insert(
        "tok-b".into(),
        Ok(QuotaWindows {
            five_hour: Some(QuotaWindow {
                utilization: Some(10.0),
                resets_at: None,
            }),
            seven_day: Some(QuotaWindow {
                utilization: Some(20.0),
                resets_at: None,
            }),
        }),
    );

    // Start with Desktop signed in as acc-a.
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(&desktop.cookie_files()[0], b"cookies-a");

    let switcher = ClaudeDesktopSwitcher::new(
        store.clone(),
        desktop.clone(),
        proc_ctrl.clone(),
        api.clone(),
        ssh.clone(),
    )
    .with_clock(clock);

    // 1. Auto-discovery in get_state() while Desktop is running.
    let state = switcher.get_state().unwrap();
    assert!(state.desktop_running);
    assert_eq!(state.active_account_id.as_deref(), Some("acc-a"));
    assert_eq!(state.accounts.len(), 1);
    assert_eq!(state.accounts[0].display_name, "Alice");
    assert_eq!(
        state.accounts[0].usage.as_ref().unwrap().session,
        Some(30.0)
    );
    assert!(store.join("accounts/acc-a/config.json").is_file());

    // 2. add_account() saves acc-a, clears sign-in, and restarts Desktop.
    let after_add = switcher.add_account().unwrap();
    assert_eq!(after_add.active_account_id, None);
    assert!(!desktop.cookie_files()[0].exists());

    // Simulate user signing in as acc-b in Desktop, then calling get_state().
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-b", &tok_b, 1.25).as_bytes(),
    );
    write_file(&desktop.cookie_files()[0], b"cookies-b");
    let state_b = switcher.get_state().unwrap();
    assert_eq!(state_b.active_account_id.as_deref(), Some("acc-b"));
    assert_eq!(state_b.accounts.len(), 2);

    // Advance clock > 35s so settle_sign_in does not wait during switch.
    clock_ms.fetch_add(40_000, Ordering::SeqCst);

    // 3. Seed a session in acc-b and SSH host, enable SSH import, and switch back to acc-a.
    write_file(
        &desktop.sessions_dir().join("acc-b/org-b/local_chat1.json"),
        br#"{"sessionId":"local_chat1","cliSessionId":"cli-1","lastActivityAt":500}"#,
    );
    write_file(
        &desktop.dir().join("ssh_configs.json"),
        br#"{"configs":[{"sshHost":"remote-1"}]}"#,
    );
    ssh.responses.lock().unwrap().insert(
        "remote-1".into(),
        Ok(
            br#"{"path":"/r/s1.jsonl","session":"ssh-1","first":"2023-11-14T22:00:00Z","last":"2023-11-14T22:10:00Z","cwd":"/srv/app","entrypoint":"claude-desktop","title":"Remote Chat"}"#
                .to_vec(),
        ),
    );
    let toggled = switcher.set_ssh_import(true).unwrap();
    assert!(toggled.ssh_import);

    let switched = switcher.switch_account("acc-a").unwrap();
    assert_eq!(switched.active_account_id.as_deref(), Some("acc-a"));
    assert!(switched.last_switch_at.is_some());
    assert_eq!(fs::read(&desktop.cookie_files()[0]).unwrap(), b"cookies-a");
    assert!(
        desktop
            .sessions_dir()
            .join("acc-a/org-a/local_chat1.json")
            .exists()
    );
    assert!(
        desktop
            .sessions_dir()
            .join("acc-a/org-a/local_ssh-1.json")
            .exists()
    );

    // 4. Refresh quotas while Desktop is running: checks both active (live config) and inactive (snapshot).
    api.usage_calls.lock().unwrap().clear();
    let refreshed = switcher.refresh_quotas(None).unwrap();
    assert!(refreshed.desktop_running);
    assert_eq!(api.usage_calls.lock().unwrap().len(), 2);

    // 5. 429 rate-limit backoff: preserves old usage, returns RateLimited, and skips API calls until backoff expires.
    api.usages.lock().unwrap().insert(
        "tok-b".into(),
        Err(SourceError::RateLimited {
            retry_after_secs: Some(60),
        }),
    );
    assert_eq!(
        switcher.refresh_quotas(Some("acc-b")).unwrap_err(),
        SwitcherError::RateLimited
    );
    let rate_limited_view = switcher.get_state().unwrap();
    let acc_b = rate_limited_view
        .accounts
        .iter()
        .find(|a| a.uuid == "acc-b")
        .unwrap();
    assert_eq!(acc_b.usage.as_ref().unwrap().session, Some(10.0));

    api.usage_calls.lock().unwrap().clear();
    assert_eq!(
        switcher.refresh_quotas(Some("acc-b")).unwrap_err(),
        SwitcherError::RateLimited
    );
    assert!(api.usage_calls.lock().unwrap().is_empty());

    // Advance clock past 60s and return 401 -> sets signed out problem.
    clock_ms.fetch_add(65_000, Ordering::SeqCst);
    api.usages
        .lock()
        .unwrap()
        .insert("tok-b".into(), Err(SourceError::Unauthenticated));
    let unauth_view = switcher.refresh_quotas(Some("acc-b")).unwrap();
    let acc_b = unauth_view
        .accounts
        .iter()
        .find(|a| a.uuid == "acc-b")
        .unwrap();
    assert_eq!(acc_b.problem, Some(AccountProblem::SignedOut));

    // 6. import_chats syncs new chats into active account.
    write_file(
        &desktop.sessions_dir().join("acc-b/org-b/local_chat2.json"),
        br#"{"sessionId":"local_chat2","cliSessionId":"cli-2","lastActivityAt":900}"#,
    );
    switcher.import_chats().unwrap();
    assert!(
        desktop
            .sessions_dir()
            .join("acc-a/org-a/local_chat2.json")
            .exists()
    );

    // 7. Rollback on switch failure: corrupt acc-b snapshot config.json -> desktop stays on acc-a!
    write_file(&store.join("accounts/acc-b/config.json"), b"not valid json");
    let switch_err = switcher.switch_account("acc-b").unwrap_err();
    assert_eq!(switch_err, SwitcherError::StorageUnavailable);
    assert_eq!(desktop.active_account().unwrap().as_deref(), Some("acc-a"));
    assert_eq!(fs::read(&desktop.cookie_files()[0]).unwrap(), b"cookies-a");

    // 8. remove_account rejects active account, allows removing inactive account.
    assert_eq!(
        switcher.remove_account("acc-a").unwrap_err(),
        SwitcherError::CannotRemoveActiveAccount
    );
    let after_remove = switcher.remove_account("acc-b").unwrap();
    assert_eq!(after_remove.accounts.len(), 1);
    assert!(!store.join("accounts/acc-b").exists());

    // 9. SwitcherError serialization leaks no secrets.
    let serialized_err = serde_json::to_string(&SwitcherError::Unauthenticated).unwrap();
    assert_eq!(serialized_err, r#""unauthenticated""#);
}

#[test]
fn remove_account_persists_state_before_deleting_the_snapshot_dir() {
    // Root bypasses the 0o500 permission below, so the forced removal
    // failure this test needs never happens under euid 0 (CI containers).
    #[cfg(unix)]
    if nix::unistd::geteuid().is_root() {
        eprintln!("skipping: 0o500 dir is still writable for root");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop_dir = tmp.path().join("Claude");
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());
    fs::create_dir_all(desktop.dir()).unwrap();

    let proc_ctrl = Arc::new(MockProcess::new(false));
    let api = Arc::new(MockApi::default());
    let ssh = Arc::new(MockSsh::default());
    let tok_a = encrypt_v10_token_cache("acc-a", "tok-a", 1_900_000_000_000);
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(
        &store.join("accounts/acc-b/config.json"),
        make_desktop_config("acc-b", "tok-b", 1.0).as_bytes(),
    );
    write_file(
        &store.join("state.json"),
        br#"{"accounts":[{"uuid":"acc-a","orgUuid":"org-a","displayName":"Alice","email":"alice@example.com","plan":"Max"},{"uuid":"acc-b","orgUuid":"org-b","displayName":"Bob","email":"bob@example.com","plan":"Pro"}]}"#,
    );

    let switcher = ClaudeDesktopSwitcher::new(store.clone(), desktop, proc_ctrl, api, ssh);

    // Make the snapshot removal fail (accounts dir read-only) while state
    // saving still succeeds: state.json must already drop acc-b, proving
    // save_state runs before remove_dir_all. Symmetrically, a save failure
    // returns before any deletion, so nothing is removed.
    let accounts_dir = store.join("accounts");
    fs::set_permissions(&accounts_dir, fs::Permissions::from_mode(0o500)).unwrap();
    let removed = switcher.remove_account("acc-b");
    fs::set_permissions(&accounts_dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(removed.unwrap_err(), SwitcherError::StorageUnavailable);
    let persisted = fs::read_to_string(store.join("state.json")).unwrap();
    assert!(!persisted.contains("acc-b"));
    assert!(persisted.contains("acc-a"));
    assert!(store.join("accounts/acc-b").exists());
}

#[test]
fn invalid_or_traversal_org_uuid_never_writes_outside_sessions_or_spaces() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop_dir = tmp.path().join("Claude");
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());
    fs::create_dir_all(desktop.dir()).unwrap();

    let proc_ctrl = Arc::new(MockProcess::new(true));
    let api = Arc::new(MockApi::default());
    let ssh = Arc::new(MockSsh::default());

    let tok_a = encrypt_v10_token_cache("acc-a", "tok-a", 1_900_000_000_000);
    let tok_b = encrypt_v10_token_cache("acc-b", "tok-b", 1_900_000_000_000);

    // 1. auto_discover_active rejects invalid/traversal org_uuid.
    api.profiles.lock().unwrap().insert(
        "tok-a".into(),
        Ok(AccountProfile {
            uuid: "acc-a".into(),
            org_uuid: "../../escaped".into(),
            display_name: "Alice".into(),
            email: "alice@example.com".into(),
            plan: "Max".into(),
        }),
    );
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );

    let switcher = ClaudeDesktopSwitcher::new(
        store.clone(),
        desktop.clone(),
        proc_ctrl.clone(),
        api.clone(),
        ssh.clone(),
    );
    let state = switcher.get_state().unwrap();
    assert!(state.accounts.is_empty());
    assert!(!store.join("accounts/acc-a").exists());

    // 2. Tampered state.json with traversal org_uuid is rejected by import_chats and switch_account.
    let escaped_dir = desktop_dir.join("escaped");
    write_file(
        &desktop.sessions_dir().join("acc-b/org-b/local_chat1.json"),
        br#"{"sessionId":"local_chat1","cliSessionId":"cli-1","lastActivityAt":500}"#,
    );
    write_file(
        &desktop.spaces_dir().join("acc-b/org-b/spaces.json"),
        br#"{"spaces":[{"id":"sp-1","name":"Alpha","updatedAt":200}]}"#,
    );
    write_file(
        &store.join("accounts/acc-a/config.json"),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(
        &store.join("accounts/acc-b/config.json"),
        make_desktop_config("acc-b", &tok_b, 1.0).as_bytes(),
    );
    write_file(
        &store.join("state.json"),
        br#"{"accounts":[{"uuid":"acc-a","orgUuid":"../../escaped","displayName":"Alice","email":"alice@example.com","plan":"Max"},{"uuid":"acc-b","orgUuid":"org-b","displayName":"Bob","email":"bob@example.com","plan":"Pro"}]}"#,
    );

    let import_err = switcher.import_chats().unwrap_err();
    assert_eq!(import_err, SwitcherError::InvalidConfig);
    assert!(!escaped_dir.exists());

    // Switch active to acc-b and try switching to acc-a with traversal org_uuid.
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-b", &tok_b, 1.0).as_bytes(),
    );
    let switch_err = switcher.switch_account("acc-a").unwrap_err();
    assert_eq!(switch_err, SwitcherError::InvalidConfig);
    assert!(!escaped_dir.exists());
    assert_eq!(desktop.active_account().unwrap().as_deref(), Some("acc-b"));
}

#[test]
fn remove_account_deletes_backups_holding_its_sign_in() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop = ClaudeDesktopDir::new(tmp.path().join("Claude"));
    fs::create_dir_all(desktop.dir()).unwrap();
    let tok_a = encrypt_v10_token_cache("acc-a", "tok-a", 1_900_000_000_000);
    let tok_b = encrypt_v10_token_cache("acc-b", "tok-b", 1_900_000_000_000);
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(
        &store.join("accounts/acc-a/config.json"),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(
        &store.join("accounts/acc-b/config.json"),
        make_desktop_config("acc-b", &tok_b, 1.0).as_bytes(),
    );
    write_file(
        &store.join("state.json"),
        br#"{"accounts":[{"uuid":"acc-a","orgUuid":"org-a","displayName":"Alice","email":"alice@example.com","plan":"Max"},{"uuid":"acc-b","orgUuid":"org-b","displayName":"Bob","email":"bob@example.com","plan":"Pro"}]}"#,
    );
    write_file(
        &store.join("backups/20200101-000000-000000000/config.json"),
        make_desktop_config("acc-b", &tok_b, 1.0).as_bytes(),
    );
    write_file(
        &store.join("backups/20200102-000000-000000000/config.json"),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );

    let switcher = ClaudeDesktopSwitcher::new(
        store.clone(),
        desktop.clone(),
        Arc::new(MockProcess::new(false)),
        Arc::new(MockApi::default()),
        Arc::new(MockSsh::default()),
    );
    switcher.remove_account("acc-b").expect("remove");
    assert!(!store.join("backups/20200101-000000-000000000").exists());
    assert!(store.join("backups/20200102-000000-000000000").exists());
}
