#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Chat and project sync is best effort; only the sign-in is mandatory.

mod support;

use agents_manager_claude_accounts::switcher::{
    SwitcherError, SwitcherStateView, SyncIssue, SyncIssueCode,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use support::{Env, write_file};

const BROKEN: &[u8] = b"{ not json";

fn chat(env: &Env, account: &str, name: &str) -> PathBuf {
    env.desktop
        .sessions_dir()
        .join(format!("{account}/org-{account}/{name}"))
}

fn projects(env: &Env, account: &str) -> PathBuf {
    env.desktop
        .spaces_dir()
        .join(format!("{account}/org-{account}/spaces.json"))
}

/// A chat to copy from `acc-a` and an SSH import in `acc-a` that another chat replaced.
fn seed_chats(env: &Env) {
    write_file(
        &chat(env, "acc-a", "local_new.json"),
        br#"{"cliSessionId":"new","priorCliSessionIds":["old"]}"#,
    );
    write_file(
        &chat(env, "acc-a", "local_old.json"),
        br#"{"cliSessionId":"old","sshConfig":{"sshHost":"h"}}"#,
    );
}

fn has(view: &SwitcherStateView, code: SyncIssueCode, path: &Path) -> bool {
    view.sync_issues.contains(&SyncIssue {
        code,
        path: path.to_string_lossy().into_owned(),
    })
}

fn assert_untouched(paths: &[&Path]) {
    for path in paths {
        assert_eq!(fs::read(path).unwrap(), BROKEN, "{}", path.display());
    }
}

#[test]
fn corrupt_auxiliary_files_still_switch_and_are_named_and_kept() {
    let env = Env::new(&["acc-a", "acc-b"]);
    env.switcher.set_ssh_import(true).unwrap();
    seed_chats(&env);
    let target_projects = projects(&env, "acc-b");
    let source_projects = projects(&env, "acc-a");
    let index = chat(&env, "acc-b", "archived-sessions.idx");
    let cache = env.store.join("ssh-chats.json");
    for path in [&target_projects, &source_projects, &index, &cache] {
        write_file(path, BROKEN);
    }

    let view = env.switcher.switch_account("acc-b").unwrap();

    assert_eq!(env.active().as_deref(), Some("acc-b"));
    assert_eq!(env.cookies(), "cookies-acc-b");
    assert!(view.last_switch_at.is_some());
    assert!(has(&view, SyncIssueCode::Projects, &target_projects));
    assert!(has(&view, SyncIssueCode::Projects, &source_projects));
    assert!(has(&view, SyncIssueCode::ArchivedIndex, &index));
    assert!(has(&view, SyncIssueCode::SshChats, &cache));
    assert_untouched(&[&target_projects, &source_projects, &index, &cache]);
    assert!(chat(&env, "acc-b", "local_new.json").is_file());
    assert!(!env.store.join("pending-switch.json").exists());
}

#[test]
fn corrupt_deletion_record_is_kept_and_projects_are_not_merged() {
    let env = Env::new(&["acc-a", "acc-b"]);
    write_file(&projects(&env, "acc-a"), br#"{"spaces":[{"id":"p"}]}"#);
    let seen = env.store.join("spaces-seen.json");
    write_file(&seen, BROKEN);

    let view = env.switcher.switch_account("acc-b").unwrap();

    assert!(has(&view, SyncIssueCode::Projects, &seen));
    assert_untouched(&[&seen]);
    assert!(!projects(&env, "acc-b").exists());
}

#[test]
fn failed_sign_in_restore_rolls_back_and_moves_no_chat() {
    let env = Env::new(&["acc-a", "acc-b"]);
    seed_chats(&env);
    write_file(&env.store.join("accounts/acc-b/config.json"), BROKEN);

    assert_eq!(
        env.switcher.switch_account("acc-b").unwrap_err(),
        SwitcherError::StorageUnavailable
    );
    assert_eq!(env.active().as_deref(), Some("acc-a"));
    assert_eq!(env.cookies(), "cookies-acc-a");
    assert!(chat(&env, "acc-a", "local_old.json").is_file());
    assert!(!chat(&env, "acc-b", "local_new.json").exists());
    assert!(!env.store.join("superseded-chats").exists());
}

#[test]
fn chat_that_cannot_be_moved_stays_and_is_reported() {
    let env = Env::new(&["acc-a", "acc-b"]);
    seed_chats(&env);
    // A file where the folder should be makes every move fail.
    write_file(&env.store.join("superseded-chats"), b"");

    let view = env.switcher.switch_account("acc-b").unwrap();

    let old = chat(&env, "acc-a", "local_old.json");
    assert!(old.is_file());
    assert!(has(&view, SyncIssueCode::ChatCleanup, &old));
}

#[test]
fn import_reports_the_corrupt_file_and_syncs_the_rest() {
    let env = Env::new(&["acc-a", "acc-b"]);
    write_file(
        &chat(&env, "acc-b", "local_x.json"),
        br#"{"cliSessionId":"x"}"#,
    );
    let broken = chat(&env, "acc-b", "local_bad.json");
    write_file(&broken, BROKEN);
    let target = projects(&env, "acc-a");
    write_file(&target, BROKEN);

    let view = env.switcher.import_chats().unwrap();

    assert!(has(&view, SyncIssueCode::Chats, &broken));
    assert!(has(&view, SyncIssueCode::Projects, &target));
    assert_untouched(&[&broken, &target]);
    assert!(chat(&env, "acc-a", "local_x.json").is_file());
}

#[test]
fn failed_relaunch_is_reported_by_every_action_that_closes_desktop() {
    let env = Env::new(&["acc-a", "acc-b"]);
    env.process.fail_start.store(true, Ordering::SeqCst);

    assert!(env.switcher.import_chats().unwrap().relaunch_failed);
    let switched = env.switcher.switch_account("acc-b").unwrap();
    assert!(switched.relaunch_failed);
    assert_eq!(env.active().as_deref(), Some("acc-b"));
    assert!(env.switcher.add_account().unwrap().relaunch_failed);
}
