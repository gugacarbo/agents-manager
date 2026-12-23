#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod mocks;

use agents_manager_claude_accounts::STORE_NAME;
use agents_manager_claude_accounts::desktop::{ClaudeDesktopDir, DesktopProcessController};
use agents_manager_claude_accounts::source::AccountProfile;
use agents_manager_claude_accounts::switcher::{ClaudeDesktopSwitcher, SwitcherError};
use mocks::*;
use std::fs::{self, FileTimes};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

#[test]
fn back_to_back_switch_account_does_not_block_on_cookies_settle() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop_dir = tmp.path().join("Claude");
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());
    fs::create_dir_all(desktop.dir()).unwrap();

    // Fixed clock: cookies mtime will never advance past signed_in_at if wrongly recorded.
    let clock = Arc::new(|| UNIX_EPOCH + Duration::from_secs(1_700_000_000));
    let proc_ctrl = Arc::new(MockProcess::new(true));
    let api = Arc::new(MockApi::default());
    let ssh = Arc::new(MockSsh::default());

    let tok_a = encrypt_v10_token_cache("acc-a", "tok-a", 1_900_000_000_000);
    let tok_b = encrypt_v10_token_cache("acc-b", "tok-b", 1_900_000_000_000);

    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(&desktop.cookie_files()[0], b"cookies-a");
    write_file(
        &store.join("accounts/acc-a/config.json"),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(&store.join("accounts/acc-a/Cookies"), b"cookies-a");
    write_file(
        &store.join("accounts/acc-b/config.json"),
        make_desktop_config("acc-b", &tok_b, 1.0).as_bytes(),
    );
    write_file(&store.join("accounts/acc-b/Cookies"), b"cookies-b");
    write_file(
        &store.join("state.json"),
        br#"{"accounts":[{"uuid":"acc-a","orgUuid":"org-a","displayName":"Alice","email":"alice@example.com","plan":"Max"},{"uuid":"acc-b","orgUuid":"org-b","displayName":"Bob","email":"bob@example.com","plan":"Pro"}]}"#,
    );

    let switcher =
        ClaudeDesktopSwitcher::new(store, desktop, proc_ctrl, api, ssh).with_clock(clock);

    // First get_state sets tracking.looked = true, last_seen_active = Some("acc-a").
    let initial = switcher.get_state().unwrap();
    assert_eq!(initial.active_account_id.as_deref(), Some("acc-a"));

    // Back-to-back switches while Desktop is running must not trigger 35s settle_sign_in.
    let start = Instant::now();
    let s1 = switcher.switch_account("acc-b").unwrap();
    assert_eq!(s1.active_account_id.as_deref(), Some("acc-b"));
    let s2 = switcher.switch_account("acc-a").unwrap();
    assert_eq!(s2.active_account_id.as_deref(), Some("acc-a"));
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "back-to-back switch_account took {:?} (expected no 35s settle stall)",
        start.elapsed()
    );
}

#[test]
fn switch_account_persists_app_exe_before_quit_and_last_switch_at_before_restart() {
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

    let switcher =
        ClaudeDesktopSwitcher::new(store.clone(), desktop.clone(), proc_ctrl.clone(), api, ssh);

    // 1. Failing quit still leaves appExe persisted.
    proc_ctrl.fail_quit.store(true, Ordering::SeqCst);
    assert_eq!(
        switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::DesktopQuitFailed
    );
    let state_after_quit_err: serde_json::Value =
        serde_json::from_slice(&fs::read(store.join("state.json")).unwrap()).unwrap();
    assert_eq!(state_after_quit_err["appExe"], "/usr/bin/claude-desktop");

    // 2. Failing restart after mutation: the switch is already effective
    // and persisted, so it reports success with Desktop left closed
    // instead of a total failure.
    proc_ctrl.fail_quit.store(false, Ordering::SeqCst);
    proc_ctrl.fail_start.store(true, Ordering::SeqCst);
    let view = switcher.switch_account("acc-b").expect("switch persisted");
    assert_eq!(view.active_account_id.as_deref(), Some("acc-b"));
    assert!(!view.desktop_running);
    let state_after_start_err: serde_json::Value =
        serde_json::from_slice(&fs::read(store.join("state.json")).unwrap()).unwrap();
    assert!(state_after_start_err["lastSwitchAt"].is_string());
    assert_eq!(desktop.active_account().unwrap().as_deref(), Some("acc-b"));
}

#[test]
fn import_chats_settles_sign_in_before_quit_and_saves_cookies() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop_dir = tmp.path().join("Claude");
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());
    fs::create_dir_all(desktop.dir()).unwrap();

    let proc_ctrl = Arc::new(MockProcess::new(true));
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

    let arm_probe = Arc::new(AtomicBool::new(false));
    let probe_calls = Arc::new(AtomicUsize::new(0));
    let settled_before_quit = Arc::new(AtomicBool::new(false));

    let base_time = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let clock = {
        let arm_probe = arm_probe.clone();
        let probe_calls = probe_calls.clone();
        let settled_before_quit = settled_before_quit.clone();
        let proc_ctrl = proc_ctrl.clone();
        let cookies_path = desktop.cookie_files()[0].clone();
        Arc::new(move || {
            if arm_probe.load(Ordering::SeqCst) {
                let n = probe_calls.fetch_add(1, Ordering::SeqCst);
                if n == 1 && proc_ctrl.quit_calls.load(Ordering::SeqCst) == 0 {
                    // Simulate Chromium flushing new cookies during settle_sign_in before quit().
                    write_file(&cookies_path, b"settled-cookies-a");
                    fs::OpenOptions::new()
                        .write(true)
                        .open(&cookies_path)
                        .unwrap()
                        .set_times(
                            FileTimes::new().set_modified(base_time + Duration::from_secs(5)),
                        )
                        .unwrap();
                    settled_before_quit.store(true, Ordering::SeqCst);
                }
            }
            base_time
        })
    };

    let switcher =
        ClaudeDesktopSwitcher::new(store.clone(), desktop.clone(), proc_ctrl.clone(), api, ssh)
            .with_clock(clock);

    // 1. Initial get_state while signed out sets tracking.looked = true.
    assert_eq!(switcher.get_state().unwrap().active_account_id, None);

    // 2. Sign in as acc-a with stale cookies (mtime < signed_in_at) and discover via get_state.
    write_file(
        &desktop.config_path(),
        make_desktop_config("acc-a", &tok_a, 1.0).as_bytes(),
    );
    write_file(&desktop.cookie_files()[0], b"stale-cookies-a");
    fs::OpenOptions::new()
        .write(true)
        .open(&desktop.cookie_files()[0])
        .unwrap()
        .set_times(FileTimes::new().set_modified(base_time - Duration::from_secs(10)))
        .unwrap();

    let state = switcher.get_state().unwrap();
    assert_eq!(state.active_account_id.as_deref(), Some("acc-a"));

    // 3. import_chats must call settle_sign_in() before quit(), capturing the settled cookies.
    arm_probe.store(true, Ordering::SeqCst);
    switcher.import_chats().unwrap();

    assert!(settled_before_quit.load(Ordering::SeqCst));
    assert_eq!(proc_ctrl.quit_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        fs::read(store.join("accounts/acc-a/Cookies")).unwrap(),
        b"settled-cookies-a"
    );
}

#[test]
fn switch_account_returns_ok_view_when_persist_fails_after_relaunch() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop_dir = tmp.path().join("Claude");
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());
    fs::create_dir_all(desktop.dir()).unwrap();

    let proc_ctrl = Arc::new(MockProcess::new(true));
    *proc_ctrl.state_path.lock().unwrap() = Some(store.join("state.json"));
    proc_ctrl
        .sabotage_state_on_quit
        .store(true, Ordering::SeqCst);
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
        br#"{"accounts":[{"uuid":"acc-a","orgUuid":"org-a","displayName":"Alice","email":"alice@example.com","plan":"Max"},{"uuid":"acc-b","orgUuid":"org-b","displayName":"Bob","email":"bob@example.com","plan":"Pro"}]}"#,
    );

    let switcher = ClaudeDesktopSwitcher::new(store, desktop.clone(), proc_ctrl.clone(), api, ssh);

    // The mutation and relaunch succeed; every save_state after quit fails
    // because state.json was replaced by a directory. The switch is already
    // effective on disk, so the result must be Ok with the relaunched
    // Desktop republished — not an error for a completed switch.
    let view = switcher
        .switch_account("acc-b")
        .expect("persist failure after relaunch still reports the effective switch");
    assert_eq!(view.active_account_id.as_deref(), Some("acc-b"));
    assert!(view.persist_failed);
    assert!(view.desktop_running);
    assert_eq!(desktop.active_account().unwrap().as_deref(), Some("acc-b"));
}

#[test]
fn switch_relaunches_desktop_when_backup_fails_after_quit() {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop = ClaudeDesktopDir::new(tmp.path().join("Claude"));
    fs::create_dir_all(desktop.dir()).unwrap();

    let proc_ctrl = Arc::new(MockProcess::new(true));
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
    // A regular file where the backups directory must be makes the backup step fail
    // after Desktop has been quit.
    write_file(&store.join("backups"), b"not a directory");

    let switcher = ClaudeDesktopSwitcher::new(
        store.clone(),
        desktop.clone(),
        proc_ctrl.clone(),
        Arc::new(MockApi::default()),
        Arc::new(MockSsh::default()),
    );

    let err = switcher.switch_account("acc-b").unwrap_err();
    assert_eq!(err, SwitcherError::StorageUnavailable);
    assert!(proc_ctrl.quit_calls.load(Ordering::SeqCst) > 0);
    assert_eq!(
        proc_ctrl.start_calls.lock().unwrap().len(),
        1,
        "Desktop must be relaunched after the aborted switch"
    );
    assert!(proc_ctrl.is_running());
}
