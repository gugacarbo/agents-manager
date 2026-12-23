#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod mocks;

use agents_manager_claude_accounts::desktop::{
    ClaudeDesktopDir, JsonObject, JsonValue, cookies_saved,
};
use agents_manager_claude_accounts::sessions::read_session_index;
use agents_manager_claude_accounts::snapshots::{
    KEEP_BACKUPS, backup, clear_sign_in, restore_backup, restore_profile, save_profile,
};
use agents_manager_claude_accounts::{STORE_NAME, is_private_path};
use mocks::*;
use std::fs::{self, FileTimes};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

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
