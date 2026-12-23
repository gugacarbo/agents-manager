#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Failure points of the account operations, with fake Desktop and API.

mod support;

use agents_manager_claude_accounts::desktop::{
    DesktopLaunch, DesktopProcessController, ProcessError, write_file_atomic,
};
use agents_manager_claude_accounts::snapshots::{
    backup, restore_backup, save_profile_for, snapshot_account,
};
use agents_manager_claude_accounts::source::SourceError;
use agents_manager_claude_accounts::switcher::{ClaudeDesktopSwitcher, SwitcherError};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use support::{Env, TOKEN_A, config_of, write_file};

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

/// State left by a power loss between restoring B's cookies and B's config.
fn interrupted_switch(env: &Env) {
    let previous = env.store.join("backups/crash");
    write_file(&previous.join("config.json"), config_of("acc-a").as_bytes());
    write_file(&previous.join("Cookies"), b"cookies-acc-a");
    write_file(&env.desktop.cookie_files()[0], b"cookies-acc-b");
    write_file(
        &env.store.join("pending-switch.json"),
        br#"{"backup":"crash","target":"acc-b"}"#,
    );
}

#[test]
fn interrupted_switch_is_undone_on_the_next_state_read() {
    let env = Env::new(&["acc-a", "acc-b"]);
    interrupted_switch(&env);

    env.switcher.get_state().unwrap();

    assert_eq!(env.cookies(), "cookies-acc-a");
    assert!(!env.store.join("pending-switch.json").exists());
}

#[test]
fn interrupted_switch_is_undone_before_the_next_snapshot_is_saved() {
    let env = Env::new(&["acc-a", "acc-b"]);
    interrupted_switch(&env);
    env.process.running.store(true, Ordering::SeqCst);

    env.switcher.switch_account("acc-b").unwrap();

    let saved = fs::read_to_string(env.store.join("accounts/acc-a/Cookies")).unwrap();
    assert_eq!(saved, "cookies-acc-a");
    assert!(!env.store.join("pending-switch.json").exists());
}

#[test]
fn recovery_keeps_a_sign_in_made_after_the_interruption() {
    let env = Env::new(&["acc-a", "acc-b"]);
    interrupted_switch(&env);
    write_file(&env.desktop.config_path(), config_of("acc-c").as_bytes());

    env.switcher.get_state().unwrap();

    assert_eq!(env.active().as_deref(), Some("acc-c"));
    assert!(!env.store.join("pending-switch.json").exists());
}

#[test]
fn unusable_journal_refuses_one_operation_and_is_set_aside() {
    let env = Env::new(&["acc-a", "acc-b"]);
    write_file(&env.store.join("pending-switch.json"), b"garbage");

    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::RollbackFailed
    );
    assert!(env.store.join("pending-switch.failed.json").exists());
    env.switcher.switch_account("acc-b").unwrap();
}

#[test]
fn snapshot_of_another_account_is_never_restored() {
    let env = Env::new(&["acc-a", "acc-b"]);
    write_file(
        &env.store.join("accounts/acc-b/config.json"),
        config_of("acc-c").as_bytes(),
    );

    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::ProfileSnapshotMissing
    );
    assert_eq!(env.active().as_deref(), Some("acc-a"));
    assert_eq!(env.process.quits(), 0);
}

#[test]
fn snapshot_is_not_overwritten_with_another_accounts_sign_in() {
    let env = Env::new(&["acc-a"]);
    let dir = env.store.join("accounts/acc-b");
    write_file(&dir.join("config.json"), config_of("acc-b").as_bytes());

    assert!(save_profile_for(&env.desktop, &dir, "acc-b").is_err());
    assert_eq!(snapshot_account(&dir).unwrap().as_deref(), Some("acc-b"));
}

#[test]
fn a_slow_quota_refresh_does_not_block_a_switch_or_undo_a_removal() {
    let env = Env::new(&["acc-a", "acc-b", "acc-c"]);
    let outcome = Arc::new(Mutex::new(None));
    let (switcher, seen) = (env.switcher.clone(), outcome.clone());
    *env.api.during_usage.lock().unwrap() = Some(Box::new(move || {
        let removed = switcher.remove_account("acc-c").map(|_| ());
        let switched = switcher.switch_account("acc-b").map(|_| ());
        *seen.lock().unwrap() = Some((removed, switched));
    }));

    let view = env.switcher.refresh_quotas(None).unwrap();

    assert_eq!(*outcome.lock().unwrap(), Some((Ok(()), Ok(()))));
    assert_eq!(view.active_account_id.as_deref(), Some("acc-b"));
    assert!(view.accounts.iter().all(|a| a.uuid != "acc-c"));
}

/// Desktop is reopened after the first quit, writes, and cannot be quit again.
#[derive(Default)]
struct Reopened {
    quits: std::sync::atomic::AtomicUsize,
    cookies: std::path::PathBuf,
}

impl DesktopProcessController for Reopened {
    fn is_running(&self) -> bool {
        true
    }
    fn restart_launch(&self) -> DesktopLaunch {
        DesktopLaunch::default()
    }
    fn quit(&self) -> Result<(), ProcessError> {
        if self.quits.fetch_add(1, Ordering::SeqCst) == 0 {
            return Ok(());
        }
        fs::write(&self.cookies, b"written-by-running-desktop").unwrap();
        Err(ProcessError::QuitTimeout)
    }
    fn start(&self, _: Option<&Path>, _: &[String]) -> Result<(), ProcessError> {
        Ok(())
    }
}

#[test]
fn nothing_is_restored_over_a_desktop_that_was_reopened() {
    let env = Env::new(&["acc-a", "acc-b"]);
    let switcher = ClaudeDesktopSwitcher::new(
        env.store.clone(),
        env.desktop.clone(),
        Arc::new(Reopened {
            cookies: env.desktop.cookie_files()[0].clone(),
            ..Reopened::default()
        }),
        env.api.clone(),
        Arc::new(support::NoSsh),
    );

    assert_eq!(
        switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::DesktopQuitFailed
    );
    assert_eq!(env.cookies(), "written-by-running-desktop");
}

/// Ten backups that sort after anything created now (clock set back).
fn newer_backups(root: &Path) {
    for n in 0..10 {
        write_file(&root.join(format!("2999010{n}/config.json")), b"{}");
    }
}

#[test]
fn a_new_backup_survives_retention_when_the_clock_went_back() {
    let env = Env::new(&["acc-a"]);
    let root = env.store.join("backups");
    newer_backups(&root);

    let dir = backup(&env.desktop, &root).unwrap();

    assert!(dir.join("config.json").is_file());
}

#[test]
fn failing_recovery_never_rotates_out_the_backup_it_needs() {
    let env = Env::new(&["acc-a", "acc-b"]);
    let root = env.store.join("backups");
    let previous = root.join("20000100");
    write_file(&previous.join("config.json"), config_of("acc-a").as_bytes());
    // Makes the restore fail every time.
    fs::create_dir(previous.join("Cookies")).unwrap();
    for n in 0..9 {
        write_file(&root.join(format!("2000020{n}/config.json")), b"{}");
    }
    write_file(
        &env.store.join("pending-switch.json"),
        br#"{"backup":"20000100","target":"acc-b"}"#,
    );

    for _ in 0..12 {
        env.switcher.get_state().unwrap();
    }

    assert!(previous.join("config.json").is_file());
    assert!(env.store.join("pending-switch.json").exists());
    assert!(
        root.join("20000200").exists(),
        "retries evicted good backups"
    );
}

#[test]
fn restoring_a_missing_backup_keeps_the_current_sign_in() {
    let env = Env::new(&["acc-a"]);

    assert!(restore_backup(&env.desktop, &env.store.join("backups/gone")).is_err());

    assert_eq!(env.active().as_deref(), Some("acc-a"));
    assert_eq!(env.cookies(), "cookies-acc-a");
}

#[test]
fn restore_and_write_go_through_a_symlinked_config_without_touching_its_folder() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new(&["acc-a"]);
    let dotfiles = env.store.parent().unwrap().join("dotfiles");
    let real = dotfiles.join("config.json");
    write_file(&real, config_of("acc-b").as_bytes());
    fs::set_permissions(&dotfiles, fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_file(env.desktop.config_path()).unwrap();
    symlink(&real, env.desktop.config_path()).unwrap();
    let previous = env.store.join("backups/previous");
    write_file(&previous.join("config.json"), config_of("acc-a").as_bytes());

    restore_backup(&env.desktop, &previous).unwrap();
    write_file_atomic(&env.desktop.config_path(), config_of("acc-a").as_bytes()).unwrap();

    let link = fs::symlink_metadata(env.desktop.config_path()).unwrap();
    assert!(link.file_type().is_symlink());
    assert_eq!(env.active().as_deref(), Some("acc-a"));
    let mode = fs::metadata(&dotfiles).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
}
