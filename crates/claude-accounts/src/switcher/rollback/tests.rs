#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
const QUARANTINE_KEEP_BUCKETS: usize = 10;

#[test]
fn mutation_snapshot_restore_undoes_new_and_overwritten_files() {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("acct/org");
    fs::create_dir_all(&dir).expect("dir");
    let existing = dir.join("local_a.json");
    fs::write(&existing, b"original").expect("seed");
    let seen = root.path().join("spaces-seen.json");

    let mut snapshot = MutationSnapshot::default();
    snapshot.dirs.push((
        dir.clone(),
        HashMap::from([(existing.clone(), b"original".to_vec())]),
    ));
    snapshot.files.insert(seen.clone(), None);

    // Simulate a failed switch: overwritten file, new session, new seen.
    fs::write(&existing, b"overwritten").expect("overwrite");
    fs::write(dir.join("local_b.json"), b"new").expect("new file");
    fs::write(&seen, b"{}").expect("seen");

    snapshot.restore().expect("restore");

    assert_eq!(fs::read(&existing).expect("read"), b"original");
    assert!(!dir.join("local_b.json").exists());
    assert!(!seen.exists());
}

#[test]
fn mutation_snapshot_quarantines_files_created_during_mutation() {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("acct/org");
    let subdir = dir.join("nested");
    fs::create_dir_all(&subdir).expect("dir");
    let existing = dir.join("local_a.json");
    let nested_existing = subdir.join("local_nested.json");
    fs::write(&existing, b"original").expect("seed");
    fs::write(&nested_existing, b"nested-original").expect("seed nested");
    let seen = root.path().join("spaces-seen.json");
    let spaces = root.path().join("spaces.json");
    let quarantine = root.path().join("quarantine-bucket");

    let snapshot = MutationSnapshot {
        meta: HashMap::new(),
        captured_at: SystemTime::now(),
        quarantine_dir: Some(quarantine.clone()),
        dirs: vec![(
            dir.clone(),
            HashMap::from([
                (existing.clone(), b"original".to_vec()),
                (nested_existing.clone(), b"nested-original".to_vec()),
            ]),
        )],
        files: HashMap::from([
            (seen.clone(), None),
            (spaces.clone(), Some(b"spaces-original".to_vec())),
        ]),
    };

    // During the mutation: an overwrite, a mutation-created session, a
    // file the user created concurrently, and a new spaces-seen file.
    fs::write(&existing, b"overwritten").expect("overwrite");
    fs::write(&spaces, b"spaces-overwritten").expect("overwrite spaces");
    fs::write(dir.join("local_b.json"), b"mutation-created").expect("mutation file");
    let user_file = dir.join("local_user.json");
    fs::write(&user_file, b"user-work").expect("user file");
    let nested_user = subdir.join("local_user_nested.json");
    fs::write(&nested_user, b"nested-user-work").expect("nested user file");
    fs::write(&seen, b"seen-during").expect("seen");

    snapshot.restore().expect("restore");

    // Captured content is restored in place.
    assert_eq!(fs::read(&existing).expect("read"), b"original");
    assert_eq!(
        fs::read(&nested_existing).expect("read nested"),
        b"nested-original"
    );
    assert_eq!(fs::read(&spaces).expect("read spaces"), b"spaces-original");
    // Same-path overwrites during the mutation survive in quarantine:
    // the current contents were copied aside before being rewritten.
    assert_eq!(
        fs::read(quarantine.join("0/.overwritten/local_a.json"))
            .expect("quarantined overwritten file"),
        b"overwritten"
    );
    let quarantined_spaces = quarantine
        .join("files/.overwritten")
        .read_dir()
        .expect("quarantine overwritten files dir")
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.to_string_lossy().ends_with("spaces.json"))
        .expect("quarantined overwritten spaces file");
    assert_eq!(
        fs::read(quarantined_spaces).expect("overwritten spaces bytes"),
        b"spaces-overwritten"
    );
    // Nothing created during the mutation survives in the live tree,
    // and nothing is deleted: user/mutation files are recoverable from
    // the quarantine bucket with their bytes intact.
    assert!(!dir.join("local_b.json").exists());
    assert!(!user_file.exists());
    assert!(!nested_user.exists());
    assert!(!seen.exists());
    assert_eq!(
        fs::read(quarantine.join("0/local_user.json")).expect("quarantined user file"),
        b"user-work"
    );
    assert_eq!(
        fs::read(quarantine.join("0/local_b.json")).expect("quarantined mutation file"),
        b"mutation-created"
    );
    assert_eq!(
        fs::read(quarantine.join("0/nested/local_user_nested.json"))
            .expect("quarantined nested user file"),
        b"nested-user-work"
    );
    let quarantined_seen = quarantine
        .join("files")
        .read_dir()
        .expect("quarantine files dir")
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.to_string_lossy().ends_with("spaces-seen.json"))
        .expect("quarantined seen file");
    assert_eq!(
        fs::read(quarantined_seen).expect("seen bytes"),
        b"seen-during"
    );
}

#[test]
fn prune_quarantine_keeps_ten_most_recent_buckets() {
    let root = tempfile::tempdir().expect("tempdir");
    let quarantine_root = root.path().join("rollback-quarantine");
    fs::create_dir_all(&quarantine_root).expect("quarantine root");
    for index in 0..12 {
        let bucket = quarantine_root.join(format!("bucket-{index:02}"));
        fs::create_dir_all(&bucket).expect("bucket");
        fs::write(bucket.join("rescue.txt"), b"rescue").expect("rescue");
        #[cfg(unix)]
        std::process::Command::new("touch")
            .args(["-d", &format!("@{}", 1_700_000_000 + index * 60)])
            .arg(&bucket)
            .status()
            .expect("touch bucket mtime");
    }

    prune_quarantine_buckets(&quarantine_root, QUARANTINE_KEEP_BUCKETS).expect("prune");

    let remaining: Vec<String> = quarantine_root
        .read_dir()
        .expect("read quarantine")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(remaining.len(), 10);
    assert!(!quarantine_root.join("bucket-00").exists());
    assert!(!quarantine_root.join("bucket-01").exists());
    assert!(quarantine_root.join("bucket-11").exists());
}

#[test]
#[cfg(unix)]
fn mutation_snapshot_quarantines_symlinks_and_empty_dirs_created_during_mutation() {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("acct/org");
    fs::create_dir_all(&dir).expect("dir");
    let existing = dir.join("local_a.json");
    fs::write(&existing, b"original").expect("seed");
    let quarantine = root.path().join("quarantine-bucket");
    let snapshot = MutationSnapshot {
        meta: HashMap::new(),
        captured_at: SystemTime::now(),
        quarantine_dir: Some(quarantine.clone()),
        dirs: vec![(
            dir.clone(),
            HashMap::from([(existing.clone(), b"original".to_vec())]),
        )],
        files: HashMap::new(),
    };
    std::os::unix::fs::symlink("local_a.json", dir.join("link-during")).expect("symlink");
    fs::create_dir_all(dir.join("empty-during")).expect("empty dir");

    snapshot.restore().expect("restore");

    assert_eq!(fs::read(&existing).expect("read"), b"original");
    assert!(fs::symlink_metadata(dir.join("link-during")).is_err());
    assert!(fs::symlink_metadata(quarantine.join("0/.symlinks/link-during")).is_ok());
    assert!(!dir.join("empty-during").exists());
}

#[test]
fn mutation_snapshot_restore_is_best_effort_when_one_quarantine_fails() {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("acct/org");
    fs::create_dir_all(&dir).expect("dir");
    let existing = dir.join("local_a.json");
    fs::write(&existing, b"original").expect("seed");
    let quarantine = root.path().join("quarantine-bucket");
    // Block one quarantine dest with a non-empty dir: rename onto it fails.
    fs::create_dir_all(quarantine.join("0/local_blocked.json/sub")).expect("blocking dir");
    let snapshot = MutationSnapshot {
        meta: HashMap::new(),
        captured_at: SystemTime::now(),
        quarantine_dir: Some(quarantine.clone()),
        dirs: vec![(
            dir.clone(),
            HashMap::from([(existing.clone(), b"original".to_vec())]),
        )],
        files: HashMap::new(),
    };
    fs::write(&existing, b"overwritten").expect("overwrite");
    fs::write(dir.join("local_blocked.json"), b"blocked").expect("blocked file");
    fs::write(dir.join("local_free.json"), b"free").expect("free file");

    let result = snapshot.restore();

    assert!(result.is_err());
    // Captured content was still written back first.
    assert_eq!(fs::read(&existing).expect("read"), b"original");
    // The blocked file stays visible in place (never deleted/lost),
    // while the free one was still quarantined.
    assert_eq!(
        fs::read(dir.join("local_blocked.json")).expect("blocked still there"),
        b"blocked"
    );
    assert_eq!(
        fs::read(quarantine.join("0/local_free.json")).expect("free quarantined"),
        b"free"
    );
}

#[test]
fn mutation_snapshot_restore_skips_overwrite_when_preserve_fails() {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("acct/org");
    fs::create_dir_all(&dir).expect("dir");
    let existing = dir.join("local_a.json");
    let free_captured = dir.join("local_free.json");
    fs::write(&existing, b"original").expect("seed");
    fs::write(&free_captured, b"free-original").expect("seed free");
    let spaces = root.path().join("spaces.json");
    fs::write(&spaces, b"spaces-original").expect("seed spaces");
    let quarantine = root.path().join("quarantine-bucket");
    // Block both preserve destinations (dirs lane and files lane) with
    // a directory in place of the file: the quarantine copy fails.
    fs::create_dir_all(quarantine.join("0/.overwritten/local_a.json")).expect("blocking dir");
    fs::create_dir_all(quarantine.join("files/.overwritten/0-spaces.json"))
        .expect("blocking files dir");
    let snapshot = MutationSnapshot {
        meta: HashMap::new(),
        captured_at: SystemTime::now(),
        quarantine_dir: Some(quarantine.clone()),
        dirs: vec![(
            dir.clone(),
            HashMap::from([
                (existing.clone(), b"original".to_vec()),
                (free_captured.clone(), b"free-original".to_vec()),
            ]),
        )],
        files: HashMap::from([(spaces.clone(), Some(b"spaces-original".to_vec()))]),
    };
    fs::write(&existing, b"overwritten").expect("overwrite");
    fs::write(&free_captured, b"free-overwritten").expect("overwrite free");
    fs::write(&spaces, b"spaces-overwritten").expect("overwrite spaces");

    let result = snapshot.restore();

    assert!(result.is_err());
    // Blocked preserves: live paths keep their diverged contents —
    // the captured bytes must not overwrite the only copy.
    assert_eq!(fs::read(&existing).expect("read"), b"overwritten");
    assert_eq!(
        fs::read(&spaces).expect("read spaces"),
        b"spaces-overwritten"
    );
    // Other captured paths are still restored despite the failures.
    assert_eq!(
        fs::read(&free_captured).expect("read free"),
        b"free-original"
    );
}

#[test]
fn quarantine_copy_fallback_copies_verifies_and_removes_origin() {
    let root = tempfile::tempdir().expect("tempdir");
    let other = tempfile::tempdir().expect("other tempdir");
    let source = root.path().join("payload.bin");
    fs::write(&source, b"cross-device payload").expect("seed");
    let dest = other.path().join("nested/payload.bin");
    let snapshot = MutationSnapshot::default();

    snapshot
        .quarantine_copy_fallback(&dest, &source)
        .expect("copy fallback");

    assert!(!source.exists());
    assert_eq!(
        fs::read(&dest).expect("dest bytes"),
        b"cross-device payload"
    );
}

#[test]
fn capture_and_rollback_ignore_files_a_switch_never_writes() {
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("acct/org");
    let upload = dir.join("local_1/uploads/big.bin");
    fs::create_dir_all(upload.parent().expect("parent")).expect("dir");
    fs::write(&upload, b"upload").expect("seed");
    fs::write(dir.join("spaces.json"), b"{}").expect("seed");
    let mut snapshot = MutationSnapshot {
        quarantine_dir: Some(root.path().join("quarantine")),
        ..MutationSnapshot::default()
    };

    snapshot.capture_dir(dir.clone());
    assert_eq!(snapshot.dirs[0].1.len(), 1);
    fs::write(&upload, b"changed").expect("overwrite");
    snapshot.restore().expect("restore");

    assert_eq!(fs::read(&upload).expect("read"), b"changed");
}

#[test]
#[cfg(unix)]
fn rollback_keeps_mode_and_mtime_of_unchanged_and_changed_files() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().expect("tempdir");
    let dir = root.path().join("acct/org");
    fs::create_dir_all(&dir).expect("dir");
    let old = UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    let [same, changed] = ["local_same.json", "local_changed.json"].map(|name| {
        let path = dir.join(name);
        fs::write(&path, b"original").expect("seed");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("mode");
        let file = File::options().write(true).open(&path).expect("open");
        file.set_modified(old).expect("mtime");
        path
    });
    let mut snapshot = MutationSnapshot {
        quarantine_dir: Some(root.path().join("quarantine")),
        ..MutationSnapshot::default()
    };
    snapshot.capture_dir(dir.clone());
    fs::write(&changed, b"mutated").expect("mutate");

    snapshot.restore().expect("restore");

    for path in [same, changed] {
        let meta = fs::metadata(&path).expect("metadata");
        assert_eq!(meta.permissions().mode() & 0o777, 0o644, "{path:?}");
        assert_eq!(meta.modified().expect("mtime"), old, "{path:?}");
    }
}
