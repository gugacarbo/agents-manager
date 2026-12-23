#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use aes::Aes128;
use agents_manager_claude_accounts::desktop::{
    ClaudeDesktopDir, DesktopLaunch, DesktopProcessController, JsonObject, JsonValue, ProcessError,
    cookies_saved,
};
use agents_manager_claude_accounts::problem::AccountProblem;
use agents_manager_claude_accounts::sessions::{
    read_session_index, sync_archived_index, sync_sessions,
};
use agents_manager_claude_accounts::snapshots::{
    KEEP_BACKUPS, backup, clear_sign_in, restore_backup, restore_profile, save_profile,
};
use agents_manager_claude_accounts::source::{
    AccountProfile, QuotaApiClient, QuotaWindow, QuotaWindows, SourceError,
};
use agents_manager_claude_accounts::spaces::sync_spaces;
use agents_manager_claude_accounts::ssh_import::{
    SshChat, SshRunner, SystemSshRunner, fetch_ssh_chats, is_valid_ssh_host, keep_failed_hosts,
    load_ssh_cache, remove_superseded_ssh_chats, save_ssh_cache, ssh_hosts, tidy_chats,
    write_ssh_chats,
};
use agents_manager_claude_accounts::switcher::{ClaudeDesktopSwitcher, SwitcherError};
use agents_manager_claude_accounts::{STORE_NAME, is_private_path};
use base64::{Engine, engine::general_purpose::STANDARD};
use cbc::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
use chrono::{TimeZone, Utc};
use std::collections::HashMap;
use std::fs::{self, FileTimes};
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

fn write_file(path: &Path, data: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, data).unwrap();
}

fn encrypt_v10_token_cache(account: &str, token: &str, expires_at_ms: i64) -> String {
    let payload = serde_json::json!({
        format!("acct:{account}|client:org:aud:user:profile"): {
            "token": token,
            "expiresAt": expires_at_ms
        }
    });
    let plain = serde_json::to_vec(&payload).unwrap();
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(b"peanuts", b"saltysalt", 1, &mut key);
    let ciphertext = cbc::Encryptor::<Aes128>::new(&key.into(), &[b' '; 16].into())
        .encrypt_padded_vec_mut::<Pkcs7>(&plain);
    STANDARD.encode([b"v10".as_slice(), ciphertext.as_slice()].concat())
}

fn make_desktop_config(account: &str, token_cache: &str, zoom: f64) -> String {
    format!(
        "{{\n\t\"locale\": \"en-US\",\n\t\"oauth:tokenCache\": \"legacy\",\n\t\"nested\": {{\n\t\t\"z\": 1,\n\t\t\"a\": [\n\t\t\t1,\n\t\t\t2\n\t\t]\n\t}},\n\t\"lastKnownAccountUuid\": \"{account}\",\n\t\"oauth:tokenCacheV2\": \"{token_cache}\",\n\t\"zoom\": {zoom}\n}}"
    )
}

#[derive(Default)]
struct MockProcess {
    running: AtomicBool,
    launch: Mutex<DesktopLaunch>,
    quit_calls: AtomicUsize,
    start_calls: Mutex<Vec<(Option<PathBuf>, Vec<String>)>>,
    fail_quit: AtomicBool,
    fail_start: AtomicBool,
    sabotage_state_on_quit: AtomicBool,
    state_path: Mutex<Option<PathBuf>>,
}

impl MockProcess {
    fn new(running: bool) -> Self {
        Self {
            running: AtomicBool::new(running),
            launch: Mutex::new(DesktopLaunch {
                exe: Some(PathBuf::from("/usr/bin/claude-desktop")),
                args: vec!["--ozone-platform=wayland".into()],
            }),
            ..Self::default()
        }
    }
}

impl DesktopProcessController for MockProcess {
    fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    fn restart_launch(&self) -> DesktopLaunch {
        self.launch.lock().unwrap().clone()
    }

    fn quit(&self) -> Result<(), ProcessError> {
        self.quit_calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_quit.load(Ordering::SeqCst) {
            return Err(ProcessError::QuitTimeout);
        }
        self.running.store(false, Ordering::SeqCst);
        if self.sabotage_state_on_quit.swap(false, Ordering::SeqCst)
            && let Some(path) = self.state_path.lock().unwrap().clone()
        {
            // Replace state.json with a directory so every later persist
            // fails, simulating a storage failure after the mutation.
            let _ = fs::remove_file(&path);
            let _ = fs::create_dir_all(&path);
        }
        Ok(())
    }

    fn start(&self, exe: Option<&Path>, args: &[String]) -> Result<(), ProcessError> {
        self.start_calls
            .lock()
            .unwrap()
            .push((exe.map(ToOwned::to_owned), args.to_vec()));
        if self.fail_start.load(Ordering::SeqCst) {
            return Err(ProcessError::LaunchFailed);
        }
        self.running.store(true, Ordering::SeqCst);
        Ok(())
    }
}

#[derive(Default)]
struct MockApi {
    profiles: Mutex<HashMap<String, Result<AccountProfile, SourceError>>>,
    usages: Mutex<HashMap<String, Result<QuotaWindows, SourceError>>>,
    usage_calls: Mutex<Vec<String>>,
}

impl QuotaApiClient for MockApi {
    fn fetch_profile(&self, token: &str) -> Result<AccountProfile, SourceError> {
        self.profiles
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .unwrap_or(Err(SourceError::Unauthenticated))
    }

    fn fetch_usage(&self, token: &str) -> Result<QuotaWindows, SourceError> {
        self.usage_calls.lock().unwrap().push(token.to_owned());
        self.usages
            .lock()
            .unwrap()
            .get(token)
            .cloned()
            .unwrap_or(Err(SourceError::Unauthenticated))
    }
}

#[derive(Default)]
struct MockSsh {
    responses: Mutex<HashMap<String, io::Result<Vec<u8>>>>,
    calls: Mutex<Vec<String>>,
    stdins: Mutex<HashMap<String, String>>,
}

impl SshRunner for MockSsh {
    fn run_python(&self, host: &str, stdin: &str, _timeout: Duration) -> io::Result<Vec<u8>> {
        self.calls.lock().unwrap().push(host.to_owned());
        self.stdins
            .lock()
            .unwrap()
            .insert(host.to_owned(), stdin.to_owned());
        match self.responses.lock().unwrap().get(host) {
            Some(Ok(bytes)) => Ok(bytes.clone()),
            Some(Err(err)) => Err(io::Error::new(err.kind(), err.to_string())),
            None => Err(io::Error::new(io::ErrorKind::TimedOut, "unreachable")),
        }
    }
}

#[test]
fn is_private_path_protects_store_and_symlinks() {
    assert_eq!(STORE_NAME, "claude-desktop-switcher");
    let tmp = tempfile::tempdir().unwrap();
    let store = tmp.path().join(STORE_NAME);
    let inside = store.join("accounts").join("acc-a");
    fs::create_dir_all(&inside).unwrap();
    write_file(&inside.join("config.json"), b"{}");

    let outside = tmp.path().join("outside.json");
    write_file(&outside, b"{}");

    let alias_file = tmp.path().join("alias-config");
    symlink(inside.join("config.json"), &alias_file).unwrap();

    let alias_dir = tmp.path().join("alias-dir");
    symlink(&inside, &alias_dir).unwrap();

    assert!(is_private_path(&store, &store));
    assert!(is_private_path(&store, &inside.join("config.json")));
    assert!(is_private_path(&store, &alias_file));
    assert!(is_private_path(&store, &alias_dir.join("future.json")));
    assert!(!is_private_path(&store, &outside));
}

#[test]
fn snapshots_preserve_key_order_cookies_mtime_and_backups() {
    let tmp = tempfile::tempdir().unwrap();
    let desktop_dir = tmp.path().join("Claude");
    let network_dir = desktop_dir.join("Network");
    fs::create_dir_all(&network_dir).unwrap();
    let desktop = ClaudeDesktopDir::new(desktop_dir.clone());

    let sample = "{\n\t\"locale\": \"en-US\",\n\t\"oauth:tokenCache\": \"old\",\n\t\"nested\": {\n\t\t\"z\": 1,\n\t\t\"a\": [\n\t\t\t1,\n\t\t\t2\n\t\t]\n\t},\n\t\"lastKnownAccountUuid\": \"acc-a\",\n\t\"oauth:tokenCacheV2\": \"v10-a\",\n\t\"zoom\": 1.5\n}";
    write_file(&desktop.config_path(), sample.as_bytes());
    let obj = JsonObject::read_from(&desktop.config_path()).unwrap();
    obj.write_to(&desktop.config_path()).unwrap();
    assert_eq!(fs::read_to_string(desktop.config_path()).unwrap(), sample);

    // Cookies in Network/ with custom mtime.
    let [cookies_path, journal_path] = desktop.cookie_files();
    assert!(cookies_path.starts_with(&network_dir));
    write_file(&cookies_path, b"cookies-a");
    let expected_mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    fs::OpenOptions::new()
        .write(true)
        .open(&cookies_path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(expected_mtime))
        .unwrap();

    let profiles_dir = tmp.path().join("profiles");
    save_profile(&desktop, &profiles_dir.join("acc-a")).unwrap();
    assert_eq!(
        fs::metadata(profiles_dir.join("acc-a"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(profiles_dir.join("acc-a").join("config.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );

    clear_sign_in(&desktop).unwrap();
    assert_eq!(desktop.active_account().unwrap(), None);
    assert!(!cookies_path.exists());

    // Account B signs in with a journal and updates a shared setting ("zoom").
    let mut cfg = JsonObject::read_from(&desktop.config_path()).unwrap();
    cfg.set("lastKnownAccountUuid", JsonValue::String("acc-b".into()));
    cfg.set("oauth:tokenCacheV2", JsonValue::String("v10-b".into()));
    cfg.set("zoom", JsonValue::Number(2.into()));
    cfg.write_to(&desktop.config_path()).unwrap();
    write_file(&cookies_path, b"cookies-b");
    write_file(&journal_path, b"journal-b");
    save_profile(&desktop, &profiles_dir.join("acc-b")).unwrap();

    // Restore A: preserves shared zoom=2, restores cookies-a with original mtime, removes journal-b.
    restore_profile(&desktop, &profiles_dir.join("acc-a")).unwrap();
    assert_eq!(desktop.active_account().unwrap().as_deref(), Some("acc-a"));
    assert_eq!(fs::read(&cookies_path).unwrap(), b"cookies-a");
    assert!(!journal_path.exists());
    assert_eq!(
        fs::metadata(&cookies_path).unwrap().modified().unwrap(),
        expected_mtime
    );
    let restored_cfg = JsonObject::read_from(&desktop.config_path()).unwrap();
    assert_eq!(restored_cfg.get("zoom"), Some(&JsonValue::Number(2.into())));

    // Also test root cookie_files fallback when Network/ is absent.
    let root_desktop = ClaudeDesktopDir::new(tmp.path().join("ClaudeRoot"));
    fs::create_dir_all(root_desktop.dir()).unwrap();
    assert_eq!(
        root_desktop.cookie_files()[0],
        root_desktop.dir().join("Cookies")
    );

    // Backup rotation keeps at most 10 backups and restore_backup restores state.
    let backups_root = tmp.path().join("backups");
    for _ in 0..12 {
        backup(&desktop, &backups_root).unwrap();
    }
    let backup_dirs: Vec<_> = fs::read_dir(&backups_root).unwrap().flatten().collect();
    assert_eq!(backup_dirs.len(), KEEP_BACKUPS);

    let last_backup = backup(&desktop, &backups_root).unwrap();
    write_file(&desktop.config_path(), b"{}");
    write_file(&cookies_path, b"corrupted");
    restore_backup(&desktop, &last_backup).unwrap();
    assert_eq!(desktop.active_account().unwrap().as_deref(), Some("acc-a"));
    assert_eq!(fs::read(&cookies_path).unwrap(), b"cookies-a");
}

#[cfg(target_os = "linux")]
#[test]
fn process_helpers_classify_flags_and_cookie_settle() {
    use agents_manager_claude_accounts::process::{
        DesktopProc, ProcKind, desktop_exe, desktop_restart_command, process_kind,
    };

    assert_eq!(
        desktop_exe("/usr/lib/claude-desktop/claude-desktop (deleted)"),
        (
            PathBuf::from("/usr/lib/claude-desktop/claude-desktop"),
            true
        )
    );
    assert_eq!(
        desktop_exe("/home/u/.local/bin/claude"),
        (PathBuf::from("/home/u/.local/bin/claude"), false)
    );
    assert_eq!(
        process_kind(&["claude-desktop".into(), "--no-sandbox".into()]),
        ProcKind::Main
    );
    assert_eq!(
        process_kind(&["claude-desktop".into(), "--type=renderer".into()]),
        ProcKind::Helper
    );

    let procs = vec![
        DesktopProc {
            pid: 10,
            exe: PathBuf::from("/helper"),
            kind: ProcKind::Helper,
            args: vec!["helper".into(), "--type=renderer".into()],
        },
        DesktopProc {
            pid: 11,
            exe: PathBuf::from("/usr/bin/claude-desktop"),
            kind: ProcKind::Main,
            args: vec![
                "claude-desktop".into(),
                "--no-sandbox".into(),
                "--ozone-platform".into(),
                "wayland".into(),
                "claude://deep-link".into(),
                "--unknown".into(),
                "val".into(),
                "--enable-features=WaylandWindowDecorations".into(),
                "--".into(),
                "--disable-gpu".into(),
            ],
        },
    ];
    let launch = desktop_restart_command(&procs);
    assert_eq!(launch.exe, Some(PathBuf::from("/usr/bin/claude-desktop")));
    assert_eq!(
        launch.args,
        vec![
            "--no-sandbox",
            "--ozone-platform",
            "wayland",
            "--enable-features=WaylandWindowDecorations",
        ]
    );

    let tmp = tempfile::tempdir().unwrap();
    let desktop = ClaudeDesktopDir::new(tmp.path().join("Claude"));
    fs::create_dir_all(desktop.dir()).unwrap();
    let since = UNIX_EPOCH + Duration::from_secs(1000);
    assert!(!cookies_saved(
        &desktop,
        since,
        since + Duration::from_secs(10)
    ));
    assert!(cookies_saved(
        &desktop,
        since,
        since + Duration::from_secs(35)
    ));

    write_file(&desktop.cookie_files()[0], b"saved");
    fs::OpenOptions::new()
        .write(true)
        .open(&desktop.cookie_files()[0])
        .unwrap()
        .set_times(FileTimes::new().set_modified(since + Duration::from_secs(2)))
        .unwrap();
    assert!(cookies_saved(
        &desktop,
        since,
        since + Duration::from_secs(3)
    ));
}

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

#[test]
fn backup_retention_does_not_count_rollback_quarantine() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("backups");
    let desktop = ClaudeDesktopDir::new(tmp.path().join("Claude"));
    fs::create_dir_all(desktop.dir()).unwrap();
    write_file(&desktop.config_path(), b"{}");
    fs::create_dir_all(root.join("rollback-quarantine/bucket-1")).unwrap();

    for _ in 0..KEEP_BACKUPS + 1 {
        backup(&desktop, &root).unwrap();
    }
    let kept = fs::read_dir(&root)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name() != "rollback-quarantine")
        .count();
    assert_eq!(kept, KEEP_BACKUPS);
    assert!(root.join("rollback-quarantine/bucket-1").exists());
}

#[test]
fn session_index_with_null_cli_id_or_fractional_activity_is_still_read() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("local_1.json");
    write_file(
        &file,
        br#"{"cliSessionId":null,"lastActivityAt":1700000000123.5,"v":1}"#,
    );
    let idx = read_session_index(&file).expect("index must parse");
    assert_eq!(idx.cli, "");
    assert_eq!(idx.activity, 1_700_000_000_123);
}

#[test]
fn write_file_atomic_keeps_a_symlinked_config_as_a_link() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("real-config.json");
    let link = tmp.path().join("config.json");
    write_file(&real, b"old");
    symlink(&real, &link).unwrap();

    agents_manager_claude_accounts::desktop::write_file_atomic(&link, b"new").unwrap();

    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&real).unwrap(), b"new");
}
