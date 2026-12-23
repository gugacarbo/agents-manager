#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod mocks;

use agents_manager_claude_accounts::sessions::{sync_archived_index, sync_sessions};
use agents_manager_claude_accounts::spaces::sync_spaces;
use agents_manager_claude_accounts::ssh_import::{
    SshChat, SshRunner, SystemSshRunner, fetch_ssh_chats, is_valid_ssh_host, keep_failed_hosts,
    load_ssh_cache, remove_superseded_ssh_chats, save_ssh_cache, ssh_hosts, tidy_chats,
    write_ssh_chats,
};
use chrono::{TimeZone, Utc};
use mocks::*;
use std::fs::{self, FileTimes};
use std::io;
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn sync_sessions_handles_deleted_cli_session_aliases_and_mtimes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("claude-code-sessions");

    let write_session = |acct: &str,
                         org: &str,
                         local: &str,
                         cli: &str,
                         act: i64,
                         mtime_sec: u64,
                         title: &str| {
        let p = root
            .join(acct)
            .join(org)
            .join(format!("local_{local}.json"));
        write_file(
            &p,
            format!(
                r#"{{"sessionId":"local_{local}","cliSessionId":"{cli}","lastActivityAt":{act},"title":"{title}","isArchived":false}}"#
            )
            .as_bytes(),
        );
        let t = UNIX_EPOCH + Duration::from_secs(mtime_sec);
        fs::OpenOptions::new()
            .write(true)
            .open(&p)
            .unwrap()
            .set_times(FileTimes::new().set_modified(t))
            .unwrap();
        p
    };

    write_session("a", "oa", "one", "cli-1", 100, 1000, "From A");
    write_session("a", "oa", "two", "cli-2", 300, 1200, "Newer Two");
    write_session("a", "oa", "alias_b", "cli-shared", 900, 1500, "Alias A");
    write_session("a", "oa", "gone", "cli-gone", 100, 1000, "Gone");
    write_file(&root.join("a").join("oa").join("deleted_gone"), b"1");
    write_session("a", "oa", "dead", "cli-dead", 100, 1000, "Dead");
    write_file(&root.join("b").join("ob").join("deleted_dead"), b"1");

    // Target B has older `two`, its own local alias `my_local` for `cli-shared`, and an archived entry.
    write_session("b", "ob", "two", "cli-2", 200, 1100, "Older Two");
    write_session(
        "b",
        "ob",
        "my_local",
        "cli-shared",
        100,
        1000,
        "Local B Title",
    );

    // Same lastActivityAt, newer mtime test.
    write_session("a", "oa", "tie", "cli-tie", 500, 2000, "Tie Newer Mtime");
    write_session("b", "ob", "tie", "cli-tie", 500, 1000, "Tie Older Mtime");

    let written = sync_sessions(&root, "b", "ob", &mut Vec::new()).unwrap();
    // Expect: one, two (newer activity), tie (newer mtime) = 3. `alias_b` skipped due to `cli-shared` identity!
    assert_eq!(written, 3);

    let target = root.join("b").join("ob");
    assert!(target.join("local_one.json").exists());
    assert!(!target.join("local_gone.json").exists());
    assert!(!target.join("local_dead.json").exists());
    assert!(!target.join("local_alias_b.json").exists());

    let local_b: serde_json::Value =
        serde_json::from_slice(&fs::read(target.join("local_my_local.json")).unwrap()).unwrap();
    assert_eq!(local_b["title"], "Local B Title");

    let tie_b: serde_json::Value =
        serde_json::from_slice(&fs::read(target.join("local_tie.json")).unwrap()).unwrap();
    assert_eq!(tie_b["title"], "Tie Newer Mtime");
    assert_eq!(
        fs::metadata(target.join("local_tie.json"))
            .unwrap()
            .modified()
            .unwrap(),
        UNIX_EPOCH + Duration::from_secs(2000)
    );

    // Second sync writes nothing.
    assert_eq!(sync_sessions(&root, "b", "ob", &mut Vec::new()).unwrap(), 0);

    // Archived index sync.
    write_file(
        &target.join("local_arch.json"),
        br#"{"sessionId":"local_arch","isArchived":true}"#,
    );
    write_file(
        &target.join("archived-sessions.idx"),
        br#"{"v":1,"archived":[]}"#,
    );
    sync_archived_index(&target).unwrap();
    let idx: serde_json::Value =
        serde_json::from_slice(&fs::read(target.join("archived-sessions.idx")).unwrap()).unwrap();
    assert_eq!(idx["archived"], serde_json::json!(["local_arch"]));
}

#[test]
fn sync_spaces_strips_org_bound_keys_and_tracks_deletions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("local-agent-mode-sessions");
    let seen = tmp.path().join("spaces-seen.json");

    write_file(
        &root.join("a").join("oa").join("spaces.json"),
        br#"{"spaces":[{"id":"sp-1","name":"Alpha","updatedAt":200,"projects":["p1"],"migration":{"done":true}},{"id":"sp-2","name":"Beta","updatedAt":100,"projects":["p2"]}]}"#,
    );
    write_file(
        &root.join("b").join("ob").join("spaces.json"),
        br#"{"spaces":[{"id":"sp-1","name":"Old Alpha","updatedAt":100,"projects":["b-proj"],"migration":{"b":1}}]}"#,
    );

    let written = sync_spaces(&root, "b", "ob", &seen, &mut Vec::new()).unwrap();
    assert_eq!(written, 2);

    let b_spaces: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("b").join("ob").join("spaces.json")).unwrap())
            .unwrap();
    let list = b_spaces["spaces"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    // sp-1 updated name to Alpha while keeping B's projects & migration.
    assert_eq!(list[0]["name"], "Alpha");
    assert_eq!(list[0]["projects"], serde_json::json!(["b-proj"]));
    assert_eq!(list[0]["migration"], serde_json::json!({"b": 1}));
    // sp-2 copied without projects & migration.
    assert_eq!(list[1]["name"], "Beta");
    assert!(list[1].get("projects").is_none());
    assert!(list[1].get("migration").is_none());

    // User deletes sp-2 from B's spaces.json; next sync must NOT bring sp-2 back!
    write_file(
        &root.join("b").join("ob").join("spaces.json"),
        br#"{"spaces":[{"id":"sp-1","name":"Alpha","updatedAt":200,"projects":["b-proj"]}]}"#,
    );
    let written_again = sync_spaces(&root, "b", "ob", &seen, &mut Vec::new()).unwrap();
    assert_eq!(written_again, 0);
    let b_after: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("b").join("ob").join("spaces.json")).unwrap())
            .unwrap();
    assert_eq!(b_after["spaces"].as_array().unwrap().len(), 1);
    // A third sync must still not bring the deleted sp-2 back.
    assert_eq!(
        sync_spaces(&root, "b", "ob", &seen, &mut Vec::new()).unwrap(),
        0
    );
}

#[test]
fn ssh_import_fetches_caches_failed_hosts_writes_and_tidies_superseded() {
    let tmp = tempfile::tempdir().unwrap();
    let user_data = tmp.path().join("Claude");
    let sessions = user_data.join("claude-code-sessions");
    let superseded_dir = tmp.path().join("superseded-chats");
    let cache_path = tmp.path().join("ssh-chats.json");

    write_file(
        &user_data.join("ssh_configs.json"),
        br#"{"configs":[{"sshHost":"devbox"},{"sshHost":"downbox"},{"sshHost":"-badhost"}]}"#,
    );

    let mock_ssh = MockSsh::default();
    mock_ssh.responses.lock().unwrap().insert(
        "devbox".into(),
        Ok(concat!(
            r#"{"path":"/home/u/.claude/projects/p/sess-old.jsonl","session":"sess-old","first":"2026-11-01T10:00:00Z","last":"2026-11-01T11:00:00Z","cwd":"/srv/repo","entrypoint":"claude-desktop","title":"Old"}"#,
            "\n",
            r#"{"path":"/home/u/.claude/projects/p/sess-new.jsonl","session":"sess-new","first":"2026-11-29T10:00:00Z","last":"2026-11-29T11:00:00Z","cwd":"/srv/repo/.claude/worktrees/feat-1","entrypoint":"claude-desktop","aiTitle":"New Worktree","branch":"feat-1","model":"claude-sonnet-4-5","ancestors":["sess-old"]}"#,
            "\n"
        )
        .as_bytes()
        .to_vec()),
    );

    let (fresh, failed) = fetch_ssh_chats(&mock_ssh, &user_data, &sessions, Duration::from_secs(5));
    assert!(failed.contains("downbox"));
    assert!(!failed.contains("devbox"));
    // sess-old is superseded by sess-new's ancestors!
    assert_eq!(fresh.len(), 1);
    assert_eq!(fresh[0].session, "sess-new");

    // Pre-existing cached chat for downbox survives when downbox fails.
    let cached = vec![SshChat {
        host: "downbox".into(),
        path: "/home/u/.claude/projects/p/sess-down.jsonl".into(),
        session: "sess-down".into(),
        first: "2026-11-28T10:00:00Z".into(),
        last: "2026-11-28T11:00:00Z".into(),
        cwd: "/srv/down".into(),
        entrypoint: "claude-desktop".into(),
        ..SshChat::default()
    }];
    let merged = keep_failed_hosts(fresh, &cached, &failed);
    assert_eq!(merged.len(), 2);
    save_ssh_cache(&cache_path, &merged).unwrap();
    assert_eq!(load_ssh_cache(&cache_path).unwrap().len(), 2);

    let now = Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap();
    let written = write_ssh_chats(&sessions, "acc-a", "org-a", &merged, now).unwrap();
    assert_eq!(written, 2);

    let new_entry_raw = fs::read_to_string(
        sessions
            .join("acc-a")
            .join("org-a")
            .join("local_sess-new.json"),
    )
    .unwrap();
    assert!(new_entry_raw.contains("\n\t\"sessionId\":"));
    let new_entry: serde_json::Value = serde_json::from_str(&new_entry_raw).unwrap();
    assert_eq!(new_entry["originCwd"], "/srv/repo");
    assert_eq!(new_entry["worktreeName"], "feat-1");
    assert_eq!(new_entry["isArchived"], false);

    // Now suppose Desktop creates a chat entry that lists sess-down as a priorCliSessionId.
    let target_dir = sessions.join("acc-a").join("org-a");
    write_file(
        &target_dir.join("local_adopted.json"),
        br#"{"sessionId":"local_adopted","cliSessionId":"sess-adopted","priorCliSessionIds":["sess-down"],"isArchived":false}"#,
    );
    write_file(
        &target_dir.join("archived-sessions.idx"),
        br#"{"v":1,"archived":["local_sess-down"]}"#,
    );
    let moved = remove_superseded_ssh_chats(&sessions, &superseded_dir, &[], &mut Vec::new());
    assert_eq!(moved, vec![target_dir.clone()]);
    assert!(!target_dir.join("local_sess-down.json").exists());
    assert!(
        superseded_dir
            .join("acc-a")
            .join("org-a")
            .join("local_sess-down.json")
            .exists()
    );

    tidy_chats(
        &sessions,
        &superseded_dir,
        "acc-a",
        "org-a",
        &[],
        &mut Vec::new(),
    );
    let idx: serde_json::Value =
        serde_json::from_slice(&fs::read(target_dir.join("archived-sessions.idx")).unwrap())
            .unwrap();
    assert_eq!(idx["archived"], serde_json::json!([]));
}

#[test]
fn ssh_import_skips_and_retires_chats_whose_remote_cwd_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let user_data = tmp.path().join("Claude");
    let sessions = user_data.join("claude-code-sessions");
    let superseded_dir = tmp.path().join("superseded-chats");
    let target_dir = sessions.join("acc-a").join("org-a");
    write_file(
        &user_data.join("ssh_configs.json"),
        br#"{"configs":[{"sshHost":"devbox"}]}"#,
    );
    // Imported earlier, its worktree has since been removed on the host.
    write_file(
        &target_dir.join("local_sess-gone.json"),
        br#"{"sessionId":"local_sess-gone","cliSessionId":"sess-gone","cwd":"/srv/repo/.claude/worktrees/gone-1","sshConfig":{"sshHost":"devbox"}}"#,
    );
    // A native chat with a missing cwd must never be touched.
    write_file(
        &target_dir.join("local_native.json"),
        br#"{"sessionId":"local_native","cliSessionId":"sess-native","cwd":"/srv/repo/.claude/worktrees/gone-2","sshConfig":{"sshHost":"devbox"}}"#,
    );

    let mock_ssh = MockSsh::default();
    mock_ssh.responses.lock().unwrap().insert(
        "devbox".into(),
        Ok(concat!(
            r#"{"path":"/p/sess-new.jsonl","session":"sess-new","first":"2026-11-29T10:00:00Z","last":"2026-11-29T11:00:00Z","cwd":"/srv/repo/.claude/worktrees/gone-3","entrypoint":"claude-desktop","title":"Gone","stale":true}"#,
            "\n",
            r#"{"session":"sess-gone","cwd":"/srv/repo/.claude/worktrees/gone-1","known":true,"stale":true}"#,
            "\n",
            r#"{"path":"/p/sess-ok.jsonl","session":"sess-ok","first":"2026-11-29T10:00:00Z","last":"2026-11-29T11:00:00Z","cwd":"/srv/repo","entrypoint":"claude-desktop","title":"Ok"}"#,
            "\n"
        )
        .as_bytes()
        .to_vec()),
    );

    let (chats, failed) = fetch_ssh_chats(&mock_ssh, &user_data, &sessions, Duration::from_secs(5));
    assert!(failed.is_empty());
    // The scan was asked to check only the imported chat's cwd.
    let stdin = mock_ssh
        .stdins
        .lock()
        .unwrap()
        .get("devbox")
        .cloned()
        .unwrap();
    assert!(stdin.contains(r#"CHECK = {"sess-gone":"/srv/repo/.claude/worktrees/gone-1"}"#));
    let stale: Vec<_> = chats
        .iter()
        .filter(|c| c.stale)
        .map(|c| c.session.as_str())
        .collect();
    assert_eq!(stale, vec!["sess-gone", "sess-new"]);

    let now = Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap();
    assert_eq!(
        write_ssh_chats(&sessions, "acc-a", "org-a", &chats, now).unwrap(),
        1
    );
    assert!(target_dir.join("local_sess-ok.json").exists());
    assert!(!target_dir.join("local_sess-new.json").exists());

    tidy_chats(
        &sessions,
        &superseded_dir,
        "acc-a",
        "org-a",
        &chats,
        &mut Vec::new(),
    );
    assert!(!target_dir.join("local_sess-gone.json").exists());
    assert!(
        superseded_dir
            .join("acc-a/org-a/local_sess-gone.json")
            .exists()
    );
    assert!(target_dir.join("local_native.json").exists());
    assert!(target_dir.join("local_sess-ok.json").exists());
}

#[test]
fn ssh_import_keeps_one_chat_per_remote_worktree() {
    let tmp = tempfile::tempdir().unwrap();
    let sessions = tmp.path().join("claude-code-sessions");
    let superseded_dir = tmp.path().join("superseded-chats");
    let dir_a = sessions.join("acc-a").join("org-a");
    let dir_b = sessions.join("acc-b").join("org-b");
    // Native Desktop chat owns worktree wt-native.
    write_file(
        &dir_a.join("local_native.json"),
        br#"{"sessionId":"local_native","cliSessionId":"cli-native-now","cwd":"/srv/r/.claude/worktrees/wt-native","worktreePath":"/srv/r/.claude/worktrees/wt-native","lastActivityAt":10,"sshConfig":{"sshHost":"devbox"}}"#,
    );
    // An older transcript of that same chat was imported (copied to another account too).
    let dup = br#"{"sessionId":"local_cli-native-old","cliSessionId":"cli-native-old","cwd":"/srv/r/.claude/worktrees/wt-native/sub","lastActivityAt":99,"sshConfig":{"sshHost":"devbox"}}"#;
    write_file(&dir_a.join("local_cli-native-old.json"), dup);
    write_file(&dir_b.join("local_cli-native-old.json"), dup);
    // Two imported transcripts of one worktree: only the most recent stays.
    write_file(
        &dir_a.join("local_imp-1.json"),
        br#"{"sessionId":"local_imp-1","cliSessionId":"imp-1","cwd":"/srv/r/.claude/worktrees/wt-imp","lastActivityAt":5,"sshConfig":{"sshHost":"devbox"}}"#,
    );
    write_file(
        &dir_a.join("local_imp-2.json"),
        br#"{"sessionId":"local_imp-2","cliSessionId":"imp-2","cwd":"/srv/r/.claude/worktrees/wt-imp","lastActivityAt":7,"sshConfig":{"sshHost":"devbox"}}"#,
    );
    // Same worktree path on another host is a different chat.
    write_file(
        &dir_a.join("local_other-host.json"),
        br#"{"sessionId":"local_other-host","cliSessionId":"other-host","cwd":"/srv/r/.claude/worktrees/wt-imp","lastActivityAt":1,"sshConfig":{"sshHost":"otherbox"}}"#,
    );

    let moved = remove_superseded_ssh_chats(&sessions, &superseded_dir, &[], &mut Vec::new());
    assert_eq!(moved, vec![dir_a.clone()]);
    assert!(dir_a.join("local_native.json").exists());
    assert!(!dir_a.join("local_cli-native-old.json").exists());
    // acc-b has no native owner of the worktree yet (sync brings it on the next switch).
    assert!(dir_b.join("local_cli-native-old.json").exists());
    assert!(!dir_a.join("local_imp-1.json").exists());
    assert!(dir_a.join("local_imp-2.json").exists());
    assert!(dir_a.join("local_other-host.json").exists());

    // A rescan must not import the retired transcripts again.
    let chats = vec![
        SshChat {
            host: "devbox".into(),
            session: "imp-1".into(),
            first: "2026-11-01T10:00:00Z".into(),
            last: "1970-01-01T00:00:00.005Z".into(),
            cwd: "/srv/r/.claude/worktrees/wt-imp".into(),
            entrypoint: "claude-desktop".into(),
            ..SshChat::default()
        },
        SshChat {
            host: "devbox".into(),
            session: "cli-native-old".into(),
            first: "2026-11-01T10:00:00Z".into(),
            last: "2026-11-01T10:00:00Z".into(),
            cwd: "/srv/r/.claude/worktrees/wt-native".into(),
            entrypoint: "claude-desktop".into(),
            ..SshChat::default()
        },
        SshChat {
            host: "devbox".into(),
            session: "imp-3-a".into(),
            first: "2026-11-01T10:00:00Z".into(),
            last: "2026-11-02T10:00:00Z".into(),
            cwd: "/srv/r/.claude/worktrees/wt-new".into(),
            entrypoint: "claude-desktop".into(),
            ..SshChat::default()
        },
        SshChat {
            host: "devbox".into(),
            session: "imp-3-b".into(),
            first: "2026-11-01T10:00:00Z".into(),
            last: "2026-11-03T10:00:00Z".into(),
            cwd: "/srv/r/.claude/worktrees/wt-new".into(),
            entrypoint: "claude-desktop".into(),
            ..SshChat::default()
        },
    ];
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap();
    assert_eq!(
        write_ssh_chats(&sessions, "acc-a", "org-a", &chats, now).unwrap(),
        1
    );
    assert!(dir_a.join("local_imp-3-b.json").exists());
    assert!(!dir_a.join("local_imp-3-a.json").exists());
    assert!(!dir_a.join("local_imp-1.json").exists());
    assert!(!dir_a.join("local_cli-native-old.json").exists());
}

#[test]
fn ssh_host_validation_rejects_options_spaces_and_newlines() {
    let tmp = tempfile::tempdir().unwrap();
    let user_data = tmp.path().join("Claude");
    let sessions = user_data.join("claude-code-sessions");
    write_file(
        &user_data.join("ssh_configs.json"),
        br#"{"configs":[{"sshHost":"devbox"},{"sshHost":"user@host.example.com"},{"sshHost":"[::1]:2222"},{"sshHost":"fe80::1%eth0"},{"sshHost":"-oProxyCommand=id"},{"sshHost":"bad host"},{"sshHost":"bad\nhost"}]}"#,
    );

    let hosts = ssh_hosts(&user_data, &sessions);
    assert_eq!(
        hosts,
        vec![
            "devbox",
            "user@host.example.com",
            "[::1]:2222",
            "fe80::1%eth0"
        ]
    );

    assert!(is_valid_ssh_host("devbox"));
    assert!(!is_valid_ssh_host("-oProxyCommand=id"));
    assert!(!is_valid_ssh_host("bad host"));
    assert!(!is_valid_ssh_host("bad\nhost"));

    let runner = SystemSshRunner;
    for invalid in ["-oProxyCommand=id", "bad host", "bad\nhost"] {
        let err = runner
            .run_python(invalid, "", Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    }
}
