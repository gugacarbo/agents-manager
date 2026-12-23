#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Sign-in changes and crash recovery around a Desktop that reopens, and broken
//! journals, backups and snapshots.

mod support;

use agents_manager_claude_accounts::desktop::{
    DesktopLaunch, DesktopProcessController, ProcessError,
};
use agents_manager_claude_accounts::snapshots::restore_backup;
use agents_manager_claude_accounts::switcher::{ClaudeDesktopSwitcher, SwitcherError};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use support::{Env, NoSsh, config_of, write_file};

fn switcher_with(env: &Env, process: Arc<dyn DesktopProcessController>) -> ClaudeDesktopSwitcher {
    ClaudeDesktopSwitcher::new(
        env.store.clone(),
        env.desktop.clone(),
        process,
        env.api.clone(),
        Arc::new(NoSsh),
    )
}

/// Makes restoring `acc-b`'s snapshot fail partway through a switch.
fn break_snapshot_of_b(env: &Env) {
    let cookies = env.store.join("accounts/acc-b/Cookies");
    fs::remove_file(&cookies).unwrap();
    fs::create_dir(cookies).unwrap();
}

/// Reopens right after the first quit and saves new cookies when quit again.
struct ReopensOnce {
    quits: AtomicUsize,
    cookies: PathBuf,
}

impl DesktopProcessController for ReopensOnce {
    fn is_running(&self) -> bool {
        self.quits.load(Ordering::SeqCst) == 1
    }
    fn restart_launch(&self) -> DesktopLaunch {
        DesktopLaunch::default()
    }
    fn quit(&self) -> Result<(), ProcessError> {
        if self.quits.fetch_add(1, Ordering::SeqCst) == 1 {
            fs::write(&self.cookies, b"rotated").unwrap();
        }
        Ok(())
    }
    fn start(&self, _: Option<&Path>, _: &[String]) -> Result<(), ProcessError> {
        Ok(())
    }
}

#[test]
fn rollback_keeps_what_a_reopened_desktop_saved_before_the_backup() {
    let env = Env::new(&["acc-a", "acc-b"]);
    break_snapshot_of_b(&env);
    let switcher = switcher_with(
        &env,
        Arc::new(ReopensOnce {
            quits: AtomicUsize::new(0),
            cookies: env.desktop.cookie_files()[0].clone(),
        }),
    );

    assert_eq!(
        switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::StorageUnavailable
    );
    assert_eq!(env.cookies(), "rotated");
}

/// Seen open once, right after the first backup is taken.
struct ReopensDuringBackup {
    backups: PathBuf,
    seen: AtomicUsize,
}

impl DesktopProcessController for ReopensDuringBackup {
    fn is_running(&self) -> bool {
        let copied = fs::read_dir(&self.backups).is_ok_and(|mut dir| dir.next().is_some());
        copied && self.seen.fetch_add(1, Ordering::SeqCst) == 0
    }
    fn restart_launch(&self) -> DesktopLaunch {
        DesktopLaunch::default()
    }
    fn quit(&self) -> Result<(), ProcessError> {
        Ok(())
    }
    fn start(&self, _: Option<&Path>, _: &[String]) -> Result<(), ProcessError> {
        Ok(())
    }
}

#[test]
fn a_backup_taken_while_desktop_reopened_is_taken_again() {
    let env = Env::new(&["acc-a", "acc-b"]);
    let backups = env.store.join("backups");
    let process = Arc::new(ReopensDuringBackup {
        backups: backups.clone(),
        seen: AtomicUsize::new(0),
    });
    let switcher = switcher_with(&env, process.clone());

    switcher.switch_account("acc-b").unwrap();

    assert!(process.seen.load(Ordering::SeqCst) > 1);
    assert_eq!(fs::read_dir(backups).unwrap().count(), 1);
}

/// Turns the armed journal into a folder, which `remove_file` cannot delete.
struct JamsJournal(PathBuf);

impl DesktopProcessController for JamsJournal {
    fn is_running(&self) -> bool {
        if self.0.is_file() {
            fs::remove_file(&self.0).unwrap();
            write_file(&self.0.join("stuck"), b"");
        }
        false
    }
    fn restart_launch(&self) -> DesktopLaunch {
        DesktopLaunch::default()
    }
    fn quit(&self) -> Result<(), ProcessError> {
        Ok(())
    }
    fn start(&self, _: Option<&Path>, _: &[String]) -> Result<(), ProcessError> {
        Ok(())
    }
}

#[test]
fn rollback_reports_a_journal_it_cannot_remove() {
    let env = Env::new(&["acc-a", "acc-b"]);
    break_snapshot_of_b(&env);
    let journal = env.store.join("pending-switch.json");
    let switcher = switcher_with(&env, Arc::new(JamsJournal(journal)));

    assert_eq!(
        switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::RollbackFailed
    );
}

/// Closed on the first look, open from then on.
#[derive(Default)]
struct OpensLater(AtomicUsize);

impl DesktopProcessController for OpensLater {
    fn is_running(&self) -> bool {
        self.0.fetch_add(1, Ordering::SeqCst) > 0
    }
    fn restart_launch(&self) -> DesktopLaunch {
        DesktopLaunch::default()
    }
    fn quit(&self) -> Result<(), ProcessError> {
        Ok(())
    }
    fn start(&self, _: Option<&Path>, _: &[String]) -> Result<(), ProcessError> {
        Ok(())
    }
}

/// A switch from A to B cut short with B's cookies already in place.
fn interrupted_switch(env: &Env) -> PathBuf {
    let previous = env.store.join("backups/crash");
    write_file(&previous.join("config.json"), config_of("acc-a").as_bytes());
    write_file(&previous.join("Cookies"), b"cookies-acc-a");
    write_file(&env.desktop.cookie_files()[0], b"cookies-acc-b");
    write_file(
        &env.store.join("pending-switch.json"),
        br#"{"backup":"crash","target":"acc-b"}"#,
    );
    previous
}

#[test]
fn recovery_does_not_restore_over_a_desktop_opened_meanwhile() {
    let env = Env::new(&["acc-a", "acc-b"]);
    interrupted_switch(&env);
    let switcher = switcher_with(&env, Arc::new(OpensLater::default()));

    switcher.get_state().unwrap();

    assert_eq!(env.cookies(), "cookies-acc-b");
    assert!(env.store.join("pending-switch.json").exists());
}

#[test]
fn a_backup_that_cannot_be_restored_whole_changes_nothing() {
    let env = Env::new(&["acc-a"]);
    let previous = env.store.join("backups/broken");
    write_file(&previous.join("config.json"), config_of("acc-b").as_bytes());
    fs::create_dir(previous.join("Cookies")).unwrap();

    assert!(restore_backup(&env.desktop, &previous).is_err());

    assert_eq!(env.active().as_deref(), Some("acc-a"));
    assert_eq!(env.cookies(), "cookies-acc-a");
}

#[test]
fn a_failed_first_sign_in_leaves_desktop_signed_out() {
    let env = Env::new(&["acc-b"]);
    break_snapshot_of_b(&env);
    // Desktop was never signed in: there is no config to back up.
    fs::remove_file(env.desktop.config_path()).unwrap();
    fs::remove_file(&env.desktop.cookie_files()[0]).unwrap();

    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::StorageUnavailable
    );
    assert!(!env.desktop.config_path().exists());
    assert!(!env.store.join("pending-switch.json").exists());
}

#[test]
fn a_journal_with_a_broken_backup_is_set_aside() {
    let env = Env::new(&["acc-a", "acc-b"]);
    let previous = interrupted_switch(&env);
    fs::remove_file(previous.join("Cookies")).unwrap();
    fs::create_dir(previous.join("Cookies")).unwrap();

    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::RollbackFailed
    );
    assert!(env.store.join("pending-switch.failed.json").is_file());
}

#[test]
fn a_second_broken_journal_does_not_overwrite_the_first() {
    let env = Env::new(&["acc-a", "acc-b"]);
    let journal = env.store.join("pending-switch.json");
    for content in [&b"first"[..], b"second"] {
        write_file(&journal, content);
        assert!(env.switcher.switch_account("acc-b").is_err());
    }

    let kept = |name: &str| fs::read(env.store.join(name)).unwrap();
    assert_eq!(kept("pending-switch.failed.json"), b"first");
    assert_eq!(kept("pending-switch.failed-1.json"), b"second");
}

#[test]
fn a_journal_that_cannot_be_read_is_kept() {
    let env = Env::new(&["acc-a", "acc-b"]);
    let journal = env.store.join("pending-switch.json");
    // A folder makes the read fail with something other than "not found".
    fs::create_dir(&journal).unwrap();

    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::RollbackFailed
    );
    assert!(journal.exists());
}

#[test]
fn an_unreadable_snapshot_is_refused_before_desktop_is_quit() {
    let env = Env::new(&["acc-a", "acc-b"]);
    write_file(&env.store.join("accounts/acc-b/config.json"), b"garbage");

    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::StorageUnavailable
    );
    assert_eq!(env.process.quits(), 0);
}
