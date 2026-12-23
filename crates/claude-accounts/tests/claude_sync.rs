#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Chat and project sync is best effort; only the sign-in is mandatory.

mod support;

use agents_manager_claude_accounts::sessions::sync_archived_index;
use agents_manager_claude_accounts::switcher::{
    SwitcherError, SwitcherStateView, SyncIssue, SyncIssueCode,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::SystemTime;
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
fn unreachable_ssh_host_is_named_in_the_issues() {
    let env = Env::new(&["acc-a", "acc-b"]);
    env.switcher.set_ssh_import(true).unwrap();
    seed_chats(&env);

    let view = env.switcher.switch_account("acc-b").unwrap();

    assert!(has(&view, SyncIssueCode::SshHost, Path::new("h")));
}

#[test]
fn desktop_reopened_during_the_sync_stops_it_before_the_next_write() {
    let env = Env::new(&["acc-a", "acc-b"]);
    seed_chats(&env);
    write_file(&projects(&env, "acc-a"), br#"{"spaces":[{"id":"p"}]}"#);
    let copied = chat(&env, "acc-b", "local_new.json");
    let process = env.process.clone();
    let switcher = env.switcher_with_clock(Arc::new(move || {
        // The clock is read between two sync steps.
        if copied.exists() {
            process.running.store(true, Ordering::SeqCst);
        }
        SystemTime::now()
    }));

    let view = switcher.switch_account("acc-b").unwrap();

    assert!(has(&view, SyncIssueCode::DesktopOpen, env.desktop.dir()));
    assert!(chat(&env, "acc-a", "local_old.json").is_file());
    assert!(!env.store.join("superseded-chats").exists());
}

#[test]
fn retiring_a_chat_keeps_the_copy_retired_before() {
    let env = Env::new(&["acc-a", "acc-b"]);
    seed_chats(&env);
    let retired = env.store.join("superseded-chats/acc-a/org-acc-a");
    write_file(&retired.join("local_old.json"), b"earlier");

    env.switcher.switch_account("acc-b").unwrap();

    assert_eq!(
        fs::read(retired.join("local_old.json")).unwrap(),
        b"earlier"
    );
    assert!(retired.join("local_old.json.1").is_file());
}

#[cfg(unix)]
#[test]
fn archived_index_of_an_unlistable_folder_is_not_emptied() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let index = dir.path().join("archived-sessions.idx");
    write_file(&index, br#"{"v":1,"archived":["local_a"]}"#);
    let mode = |mode| fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode)).unwrap();
    mode(0o300);
    let listable = fs::read_dir(dir.path()).is_ok();
    let result = sync_archived_index(dir.path());
    mode(0o700);

    // Permissions do not apply to root.
    if !listable {
        assert!(result.is_err());
        assert_eq!(
            fs::read(&index).unwrap(),
            br#"{"v":1,"archived":["local_a"]}"#
        );
    }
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
