#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Failure points of the account operations, with fake Desktop and API.

mod support;

use agents_manager_claude_accounts::source::SourceError;
use agents_manager_claude_accounts::switcher::SwitcherError;
use std::os::unix::fs::symlink;
use support::{Env, TOKEN_A};

#[test]
fn live_singleton_lock_blocks_changes_and_a_stale_one_does_not() {
    let env = Env::new(&["acc-a", "acc-b"]);
    let lock = env.desktop.dir().join("SingletonLock");
    let mut owner = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    symlink(format!("host-{}", owner.id()), &lock).unwrap();

    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::DesktopUnrecognized
    );
    assert_eq!(
        env.switcher.add_account().unwrap_err(),
        SwitcherError::DesktopUnrecognized
    );
    assert_eq!(env.active().as_deref(), Some("acc-a"));
    assert!(env.switcher.get_state().unwrap().desktop_running);

    owner.kill().unwrap();
    owner.wait().unwrap();
    env.switcher.switch_account("acc-b").unwrap();
    assert_eq!(env.active().as_deref(), Some("acc-b"));
}

#[test]
fn add_and_switch_abort_before_quit_when_active_account_cannot_be_registered() {
    let env = Env::new(&["acc-b"]);
    env.api
        .profiles
        .lock()
        .unwrap()
        .insert(TOKEN_A.into(), Err(SourceError::Unavailable));

    assert_eq!(
        env.switcher.add_account().unwrap_err(),
        SwitcherError::ApiUnavailable
    );
    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::ApiUnavailable
    );
    assert_eq!(env.process.quits(), 0);
    assert_eq!(env.active().as_deref(), Some("acc-a"));
}
