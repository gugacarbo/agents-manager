#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod mocks;

use agents_manager_claude_accounts::STORE_NAME;
use agents_manager_claude_accounts::desktop::ClaudeDesktopDir;
use agents_manager_claude_accounts::problem::AccountProblem;
use agents_manager_claude_accounts::snapshots::clear_sign_in;
use agents_manager_claude_accounts::source::{
    AccountProfile, QuotaWindow, QuotaWindows, SourceError,
};
use agents_manager_claude_accounts::switcher::{ClaudeDesktopSwitcher, SwitcherError};
use mocks::*;
use std::fs::{self};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn refresh_quotas_none_does_not_duplicate_fetch_usage_on_auto_discover() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop_dir = tmp.path().join("Claude");
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());
    fs::create_dir_all(desktop.dir()).unwrap();

    let proc_ctrl = Arc::new(MockProcess::new(false));
    let api = Arc::new(MockApi::default());
    let ssh = Arc::new(MockSsh::default());

    let tok_a = encrypt_v10_token_cache("acc-a", "tok-a", 1_900_000_000_000);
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
                utilization: Some(25.0),
                resets_at: None,
            }),
            seven_day: None,
        }),
    );
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );

    let switcher = ClaudeDesktopSwitcher::new(store, desktop, proc_ctrl, api.clone(), ssh);
    let state = switcher.refresh_quotas(None).unwrap();
    assert_eq!(state.accounts.len(), 1);
    assert_eq!(api.usage_calls.lock().unwrap().as_slice(), ["tok-a"]);

    // Explicit refresh for Some("acc-a") still fetches once.
    api.usage_calls.lock().unwrap().clear();
    switcher.refresh_quotas(Some("acc-a")).unwrap();
    assert_eq!(api.usage_calls.lock().unwrap().as_slice(), ["tok-a"]);
}

#[test]
fn refresh_quotas_single_account_propagates_errors_and_batch_continues() {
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

    let proc_ctrl = Arc::new(MockProcess::new(false));
    let api = Arc::new(MockApi::default());
    let ssh = Arc::new(MockSsh::default());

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
        br#"{"accounts":[{"uuid":"acc-a","orgUuid":"org-a","displayName":"Alice","email":"alice@example.com","plan":"Max","usage":{"session":15.0,"weekly":20.0,"checkedAt":"2023-11-14T22:13:20Z"}},{"uuid":"acc-b","orgUuid":"org-b","displayName":"Bob","email":"bob@example.com","plan":"Pro","usage":{"session":25.0,"weekly":30.0,"checkedAt":"2023-11-14T22:13:20Z"}}]}"#,
    );

    let switcher = ClaudeDesktopSwitcher::new(store.clone(), desktop, proc_ctrl, api.clone(), ssh)
        .with_clock(clock);

    // 1. Single-account error propagation: Unavailable -> ApiUnavailable, Incompatible -> InvalidConfig.
    api.usages
        .lock()
        .unwrap()
        .insert("tok-b".into(), Err(SourceError::Unavailable));
    assert_eq!(
        switcher.refresh_quotas(Some("acc-b")).unwrap_err(),
        SwitcherError::ApiUnavailable
    );

    api.usages
        .lock()
        .unwrap()
        .insert("tok-b".into(), Err(SourceError::Incompatible));
    assert_eq!(
        switcher.refresh_quotas(Some("acc-b")).unwrap_err(),
        SwitcherError::InvalidConfig
    );

    // 2. Single-account RateLimited records backoff and returns RateLimited on both 429 and backoff hit.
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

    api.usage_calls.lock().unwrap().clear();
    api.usages.lock().unwrap().insert(
        "tok-b".into(),
        Ok(QuotaWindows {
            five_hour: Some(QuotaWindow {
                utilization: Some(99.0),
                resets_at: None,
            }),
            seven_day: None,
        }),
    );
    assert_eq!(
        switcher.refresh_quotas(Some("acc-b")).unwrap_err(),
        SwitcherError::RateLimited
    );
    assert!(api.usage_calls.lock().unwrap().is_empty());

    // 3. Single-account KeyringUnavailable saves state and returns Err(KeyringUnavailable).
    clock_ms.fetch_add(65_000, Ordering::SeqCst);
    api.usages
        .lock()
        .unwrap()
        .insert("tok-b".into(), Err(SourceError::KeyringUnavailable));
    assert_eq!(
        switcher.refresh_quotas(Some("acc-b")).unwrap_err(),
        SwitcherError::KeyringUnavailable
    );

    // 4. Single-account Unauthenticated sets problem and returns Ok(view).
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

    // 5. Batch refresh_quotas(None) keeps cached usage / records backoff on per-account errors and continues remaining accounts.
    api.usages.lock().unwrap().insert(
        "tok-a".into(),
        Err(SourceError::RateLimited {
            retry_after_secs: Some(60),
        }),
    );
    api.usages.lock().unwrap().insert(
        "tok-b".into(),
        Ok(QuotaWindows {
            five_hour: Some(QuotaWindow {
                utilization: Some(55.0),
                resets_at: None,
            }),
            seven_day: None,
        }),
    );
    let batch_view = switcher.refresh_quotas(None).unwrap();
    let acc_a = batch_view
        .accounts
        .iter()
        .find(|a| a.uuid == "acc-a")
        .unwrap();
    let acc_b = batch_view
        .accounts
        .iter()
        .find(|a| a.uuid == "acc-b")
        .unwrap();
    assert_eq!(acc_a.usage.as_ref().unwrap().session, Some(15.0));
    assert_eq!(acc_b.usage.as_ref().unwrap().session, Some(55.0));
    assert_eq!(acc_b.problem, None);

    // 6. Batch refresh_quotas(None) aborts on systemic KeyringUnavailable while saving earlier account updates.
    clock_ms.fetch_add(65_000, Ordering::SeqCst);
    api.usages.lock().unwrap().insert(
        "tok-a".into(),
        Ok(QuotaWindows {
            five_hour: Some(QuotaWindow {
                utilization: Some(77.0),
                resets_at: None,
            }),
            seven_day: None,
        }),
    );
    api.usages
        .lock()
        .unwrap()
        .insert("tok-b".into(), Err(SourceError::KeyringUnavailable));
    assert_eq!(
        switcher.refresh_quotas(None).unwrap_err(),
        SwitcherError::KeyringUnavailable
    );
    let saved_after_keyring_err = switcher.get_state().unwrap();
    let acc_a = saved_after_keyring_err
        .accounts
        .iter()
        .find(|a| a.uuid == "acc-a")
        .unwrap();
    assert_eq!(acc_a.usage.as_ref().unwrap().session, Some(77.0));
}

#[test]
fn add_account_succeeds_without_config_json_and_discovers_unregistered_active_account() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop_dir = tmp.path().join("Claude");
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());
    fs::create_dir_all(desktop.dir()).unwrap();

    let proc_ctrl = Arc::new(MockProcess::new(false));
    let api = Arc::new(MockApi::default());
    let ssh = Arc::new(MockSsh::default());

    // 1. Fresh install: config.json is absent, stale Cookies file is present.
    write_file(&desktop.cookie_files()[0], b"stale-cookies");
    assert!(!desktop.config_path().exists());
    clear_sign_in(&desktop).unwrap();
    assert!(!desktop.config_path().exists());
    assert!(!desktop.cookie_files()[0].exists());

    write_file(&desktop.cookie_files()[0], b"stale-cookies-2");
    let switcher = ClaudeDesktopSwitcher::new(
        store.clone(),
        desktop.clone(),
        proc_ctrl.clone(),
        api.clone(),
        ssh,
    );
    let fresh_view = switcher.add_account().unwrap();
    assert_eq!(fresh_view.active_account_id, None);
    assert!(fresh_view.accounts.is_empty());
    assert!(!desktop.config_path().exists());
    assert!(!desktop.cookie_files()[0].exists());
    assert_eq!(proc_ctrl.quit_calls.load(Ordering::SeqCst), 1);
    assert_eq!(proc_ctrl.start_calls.lock().unwrap().len(), 1);

    // 2. Active account exists in config.json and has not been discovered yet (no prior get_state).
    let tok_a = encrypt_v10_token_cache("acc-a", "tok-a", 1_900_000_000_000);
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
                utilization: Some(42.0),
                resets_at: None,
            }),
            seven_day: None,
        }),
    );
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(&desktop.cookie_files()[0], b"cookies-a");

    let view = switcher.add_account().unwrap();
    assert_eq!(view.active_account_id, None);
    assert_eq!(view.accounts.len(), 1);
    assert_eq!(view.accounts[0].uuid, "acc-a");
    assert!(!view.accounts[0].active);
    assert_eq!(view.accounts[0].usage.as_ref().unwrap().session, Some(42.0));
    assert!(store.join("accounts/acc-a/config.json").is_file());
    assert_eq!(
        fs::read(store.join("accounts/acc-a/Cookies")).unwrap(),
        b"cookies-a"
    );
    assert_eq!(desktop.active_account().unwrap(), None);
}

#[test]
fn expired_access_token_reports_quota_token_expired_without_fetching_usage() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop = ClaudeDesktopDir::new(tmp.path().join("Claude"));
    fs::create_dir_all(desktop.dir()).unwrap();

    let proc_ctrl = Arc::new(MockProcess::new(false));
    let api = Arc::new(MockApi::default());
    let tok_a = encrypt_v10_token_cache("acc-a", "tok-a", 1_900_000_000_000);
    // Expired long ago: the sign-in exists but its access token is past expiresAt.
    let tok_b = encrypt_v10_token_cache("acc-b", "tok-b", 1_000);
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

    let switcher = ClaudeDesktopSwitcher::new(
        store.clone(),
        desktop.clone(),
        proc_ctrl,
        api.clone(),
        Arc::new(MockSsh::default()),
    );
    let view = switcher.refresh_quotas(Some("acc-b")).expect("refresh");
    let acc_b = view.accounts.iter().find(|a| a.uuid == "acc-b").unwrap();
    assert_eq!(acc_b.problem, Some(AccountProblem::QuotaTokenExpired));
    assert!(api.usage_calls.lock().unwrap().is_empty());
    // The switch itself does not need a refreshed token and stays allowed.
    assert!(view.accounts.iter().any(|a| a.uuid == "acc-b"));
}
