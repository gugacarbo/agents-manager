#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Quota refresh against a locked keyring and against results that arrive late.

mod mocks;

use agents_manager_claude_accounts::STORE_NAME;
use agents_manager_claude_accounts::desktop::ClaudeDesktopDir;
use agents_manager_claude_accounts::source::{
    AccountProfile, QuotaApiClient, QuotaWindow, QuotaWindows, SourceError,
};
use agents_manager_claude_accounts::switcher::{ClaudeDesktopSwitcher, SwitcherError};
use base64::{Engine, engine::general_purpose::STANDARD};
use mocks::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

const EXPIRY: i64 = 1_900_000_000_000;
const KEYRING_CHILD: &str = "AGENTS_MANAGER_TEST_KEYRING_CALLS";

fn save_config(path: &Path, account: &str, cache: &str) {
    write_file(path, make_desktop_config(account, cache, 1.0).as_bytes());
}

fn state_of(accounts: &[&str]) -> Vec<u8> {
    let accounts: Vec<_> = accounts
        .iter()
        .map(|id| serde_json::json!({"uuid": id, "orgUuid": format!("org-{id}")}))
        .collect();
    serde_json::to_vec(&serde_json::json!({ "accounts": accounts })).unwrap()
}

/// Runs `test` again with a `secret-tool` that logs each call, hangs and fails.
fn run_with_locked_keyring(test: &str) {
    let bin = tempfile::tempdir().unwrap();
    let calls = bin.path().join("calls");
    let tool = bin.path().join("secret-tool");
    fs::write(
        &tool,
        "#!/bin/sh\necho call >> \"$AGENTS_MANAGER_TEST_KEYRING_CALLS\"\nsleep 4\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap()
    );
    let output = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .env("PATH", path)
        .env(KEYRING_CHILD, &calls)
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    // A name that matches nothing would also exit 0.
    assert!(
        output.status.success() && report.contains("1 passed"),
        "{report}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Refreshes while the keyring hangs and checks that other actions still get the lock.
fn assert_lock_stays_free_during_keyring_lookup(calls: &Path, saved: &[&str]) {
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let desktop = ClaudeDesktopDir::new(tmp.path().join("Claude"));
    let v11 = STANDARD.encode(b"v11-sixteen-bytes-x");
    save_config(&desktop.config_path(), "acc-a", &v11);
    for id in ["acc-a", "acc-b"] {
        save_config(&store.join(format!("accounts/{id}/config.json")), id, &v11);
    }
    write_file(&store.join("state.json"), &state_of(saved));

    let switcher = ClaudeDesktopSwitcher::new(
        store,
        desktop,
        Arc::new(MockProcess::new(false)),
        Arc::new(MockApi::default()),
        Arc::new(MockSsh::default()),
    );
    thread::scope(|scope| {
        let refresh = scope.spawn(|| switcher.refresh_quotas(None));
        let start = Instant::now();
        while !calls.exists() {
            assert!(start.elapsed() < Duration::from_secs(10), "no keyring call");
            thread::sleep(Duration::from_millis(10));
        }
        switcher.set_ssh_import(true).expect("lock is free");
        let result = refresh.join().unwrap();
        if saved.len() > 1 {
            assert_eq!(result.unwrap_err(), SwitcherError::KeyringUnavailable);
        }
    });
}

#[test]
fn locked_keyring_is_asked_once_and_outside_the_operation_lock() {
    let Some(calls) = std::env::var_os(KEYRING_CHILD) else {
        run_with_locked_keyring("locked_keyring_is_asked_once_and_outside_the_operation_lock");
        return;
    };
    let calls = Path::new(&calls);
    assert_lock_stays_free_during_keyring_lookup(calls, &["acc-a", "acc-b"]);
    assert_eq!(fs::read_to_string(calls).unwrap().lines().count(), 1);
}

#[test]
fn registering_the_active_account_asks_the_keyring_outside_the_operation_lock() {
    let Some(calls) = std::env::var_os(KEYRING_CHILD) else {
        run_with_locked_keyring(
            "registering_the_active_account_asks_the_keyring_outside_the_operation_lock",
        );
        return;
    };
    assert_lock_stays_free_during_keyring_lookup(Path::new(&calls), &[]);
}

type Hook = Box<dyn FnOnce() -> Result<QuotaWindows, SourceError> + Send>;

/// Answers the first usage request with whatever `hook` does while it is "in flight".
#[derive(Default)]
struct SlowApi {
    hook: Mutex<Option<Hook>>,
}

impl QuotaApiClient for SlowApi {
    fn fetch_profile(&self, _token: &str) -> Result<AccountProfile, SourceError> {
        Err(SourceError::Unavailable)
    }

    fn fetch_usage(&self, _token: &str) -> Result<QuotaWindows, SourceError> {
        let hook = self.hook.lock().unwrap().take();
        match hook {
            Some(hook) => hook(),
            None => Ok(windows(80.0)),
        }
    }
}

fn windows(used: f64) -> QuotaWindows {
    QuotaWindows {
        five_hour: Some(QuotaWindow {
            utilization: Some(used),
            resets_at: None,
        }),
        seven_day: None,
    }
}

struct Late {
    _tmp: tempfile::TempDir,
    desktop: ClaudeDesktopDir,
    switcher: Arc<ClaudeDesktopSwitcher>,
    api: Arc<SlowApi>,
    clock_ms: Arc<AtomicU64>,
}

impl Late {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join(STORE_NAME);
        let desktop = ClaudeDesktopDir::new(tmp.path().join("Claude"));
        let cache = encrypt_v10_token_cache("acc-a", "tok-a", EXPIRY);
        save_config(&desktop.config_path(), "acc-a", &cache);
        write_file(&store.join("state.json"), &state_of(&["acc-a"]));
        let api = Arc::new(SlowApi::default());
        let clock_ms = Arc::new(AtomicU64::new(1_700_000_000_000));
        let now = clock_ms.clone();
        let switcher = ClaudeDesktopSwitcher::new(
            store,
            desktop.clone(),
            Arc::new(MockProcess::new(false)),
            api.clone(),
            Arc::new(MockSsh::default()),
        )
        .with_clock(Arc::new(move || {
            UNIX_EPOCH + Duration::from_millis(now.load(Ordering::SeqCst))
        }));
        Self {
            _tmp: tmp,
            desktop,
            switcher: Arc::new(switcher),
            api,
            clock_ms,
        }
    }
}

#[test]
fn a_late_answer_does_not_replace_a_newer_reading() {
    for late in [Ok(windows(10.0)), Err(SourceError::Unauthenticated)] {
        let env = Late::new();
        let inner: Arc<OnceLock<()>> = Arc::default();
        let (switcher, clock, ran) = (env.switcher.clone(), env.clock_ms.clone(), inner.clone());
        *env.api.hook.lock().unwrap() = Some(Box::new(move || {
            clock.fetch_add(5_000, Ordering::SeqCst);
            switcher.refresh_quotas(Some("acc-a")).unwrap();
            clock.fetch_add(5_000, Ordering::SeqCst);
            ran.set(()).unwrap();
            late
        }));

        let view = env.switcher.refresh_quotas(Some("acc-a")).unwrap();

        assert!(inner.get().is_some());
        let account = &view.accounts[0];
        assert_eq!(account.usage.as_ref().unwrap().session, Some(80.0));
        assert_eq!(account.problem, None);
    }
}

#[test]
fn a_rejected_token_does_not_mark_an_account_that_signed_in_again() {
    let env = Late::new();
    let config = env.desktop.config_path();
    *env.api.hook.lock().unwrap() = Some(Box::new(move || {
        let renewed = encrypt_v10_token_cache("acc-a", "tok-new", EXPIRY);
        save_config(&config, "acc-a", &renewed);
        Err(SourceError::Unauthenticated)
    }));

    let view = env.switcher.refresh_quotas(Some("acc-a")).unwrap();

    assert_eq!(view.accounts[0].problem, None);
}

#[test]
fn a_clock_that_went_back_does_not_freeze_the_quotas() {
    let env = Late::new();
    env.switcher.refresh_quotas(Some("acc-a")).unwrap();
    env.clock_ms.fetch_sub(3_600_000, Ordering::SeqCst);
    *env.api.hook.lock().unwrap() = Some(Box::new(|| Ok(windows(10.0))));

    let view = env.switcher.refresh_quotas(Some("acc-a")).unwrap();

    assert_eq!(view.accounts[0].usage.as_ref().unwrap().session, Some(10.0));
}
