//! Unit tests for the library module, kept out of library.rs to hold its size ceiling.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use std::sync::mpsc;
use std::time::Duration;
use tempfile::tempdir;

#[test]
fn quarantine_preserves_file_rewritten_since_the_failed_parse() {
    let tmp = tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    // Another instance replaced the corrupt bytes with a valid state
    // between the failed parse and the quarantine rename.
    let valid = b"[]".to_vec();
    fs::write(state.join("sync-state.json"), &valid).unwrap();
    let result =
        quarantine_corrupt_json(&state, "sync-state.json", "corrupt", b"{not valid json").unwrap();
    assert!(result.is_none(), "changed bytes must not be quarantined");
    assert_eq!(fs::read(state.join("sync-state.json")).unwrap(), valid);
    let names: Vec<String> = fs::read_dir(&state)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !names.iter().any(|name| name.contains("quarantine")),
        "no quarantine file may be created for the preserved state: {names:?}"
    );
    // And the preserved contents are what links() returns.
    assert!(links(&state).unwrap().is_empty());
}

#[test]
fn quarantine_moves_file_still_holding_the_failed_bytes() {
    let tmp = tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let corrupt = b"{not valid json".to_vec();
    fs::write(state.join("sync-state.json"), &corrupt).unwrap();
    let quarantined =
        quarantine_corrupt_json(&state, "sync-state.json", "corrupt", &corrupt).unwrap();
    let quarantined = quarantined.expect("unchanged corrupt bytes are quarantined");
    assert_eq!(fs::read(&quarantined).unwrap(), corrupt);
    assert!(!state.join("sync-state.json").exists());
}

#[test]
fn two_library_state_lock_handles_contend_until_the_holder_releases() {
    // Two independent handles on the same on-disk lock file model two
    // processes: while the first holds sync-state.json.lock, the
    // second must block; once released, it acquires. (The lock is an
    // O_EXCL file protocol, so handle contention is the interprocess
    // contention surface.)
    let tmp = tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let holder = acquire_library_locks(None, &state).unwrap();
    assert!(state.join("sync-state.json.lock").exists());
    let contender_state = state.clone();
    let (tx, rx) = mpsc::channel::<bool>();
    let contender = std::thread::spawn(move || {
        let acquired = acquire_library_locks(None, &contender_state).is_ok();
        let _ = tx.send(acquired);
    });
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "second handle must wait while the first holder owns the lock"
    );
    drop(holder);
    assert!(
        rx.recv_timeout(Duration::from_secs(10)).unwrap(),
        "second handle must acquire after the holder releases"
    );
    contender.join().unwrap();
}

#[test]
fn quarantine_waits_for_the_writer_holding_the_state_lock() {
    let tmp = tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("sync-state.json"), b"{not valid json").unwrap();
    let holder = acquire_library_locks(None, &state).unwrap();
    let reader_state = state.clone();
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let _ = tx.send(links(&reader_state).unwrap().len());
    });
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    // The writer replaces the corrupt file before releasing: it must survive.
    fs::write(state.join("sync-state.json"), b"[]").unwrap();
    drop(holder);
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), 0);
    reader.join().unwrap();
    assert_eq!(fs::read(state.join("sync-state.json")).unwrap(), b"[]");
}

#[test]
fn a_lock_holder_can_quarantine_without_waiting_for_itself() {
    let tmp = tempdir().unwrap();
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("sync-state.json"), b"{not valid json").unwrap();
    let _locks = acquire_library_locks(None, &state).unwrap();
    assert!(links(&state).unwrap().is_empty());
}
