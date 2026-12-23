//! Recovery for the telemetry database. A file SQLite reports as damaged is set aside, so the app
//! starts with a fresh history instead of keeping history in memory forever. Only damage is a
//! reason to move a file: a locked, busy or full disk leaves the file where it is.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode};

use super::storage::{SystemMonitorStorage, now_ms};

/// Opens `path`. Only when the open fails is the file checked: a damaged file is set aside and a
/// new history starts. A healthy database therefore starts without a full `quick_check`, which
/// costs over a second on a cold cache at the longest retention. Damage that shows up later is
/// handled by the first read or write that fails (see `SystemMonitorStorage::with_conn`).
pub(super) fn open_or_recover(path: &Path) -> Result<SystemMonitorStorage, String> {
    match SystemMonitorStorage::open(path) {
        Ok(storage) => Ok(storage),
        Err(_) if path.exists() && file_is_damaged(path) => {
            let aside = move_aside(path)?;
            eprintln!(
                "system monitor database was damaged; moved it to {aside} and started a new history"
            );
            SystemMonitorStorage::open(path)
        }
        Err(err) => Err(err),
    }
}

/// Number of set-aside damaged copies kept. Older ones are deleted, so repeated damage cannot
/// fill the disk with copies of a history that is up to 30 days long.
pub(super) const KEEP_DAMAGED_COPIES: usize = 3;

/// Moves the database and its WAL and shared-memory sidecars to `<name>.corrupt-<ms>`, returning
/// that name. Callers must have closed their connections first.
pub(super) fn move_aside(path: &Path) -> Result<String, String> {
    let aside = format!("{}.corrupt-{}", path.display(), now_ms());
    for suffix in ["", "-wal", "-shm"] {
        let from = PathBuf::from(format!("{}{suffix}", path.display()));
        if from.exists() {
            std::fs::rename(&from, format!("{aside}{suffix}"))
                .map_err(|err| format!("failed to move damaged system monitor db aside: {err}"))?;
        }
    }
    remove_old_copies(path, KEEP_DAMAGED_COPIES);
    Ok(aside)
}

/// Deletes the oldest set-aside copies of `path` so that at most `keep` remain. Copies are
/// ordered by the millisecond stamp in their name. A failed delete is reported, not ignored.
fn remove_old_copies(path: &Path, keep: usize) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let prefix = format!("{}.corrupt-", name.to_string_lossy());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut stamps: Vec<i64> = entries
        .filter_map(|entry| {
            let file = entry.ok()?.file_name().to_string_lossy().into_owned();
            let rest = file.strip_prefix(&prefix)?;
            rest.split('-').next()?.parse().ok()
        })
        .collect();
    stamps.sort_unstable();
    stamps.dedup();
    let excess = stamps.len().saturating_sub(keep);
    for stamp in &stamps[..excess] {
        for suffix in ["", "-wal", "-shm"] {
            let old = dir.join(format!("{prefix}{stamp}{suffix}"));
            if let Err(err) = std::fs::remove_file(&old)
                && err.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!("failed to delete old damaged system monitor copy: {err}");
            }
        }
    }
}

/// True only when SQLite reports the file as damaged. A file that cannot be opened or read right
/// now (locked, busy, no permission) is not damaged.
fn file_is_damaged(path: &Path) -> bool {
    Connection::open(path).is_ok_and(|conn| connection_is_damaged(&conn))
}

/// Runs `quick_check` on an open connection. Busy or I/O errors do not count as damage.
pub(super) fn connection_is_damaged(conn: &Connection) -> bool {
    match conn.query_row("PRAGMA quick_check(1)", [], |row| row.get::<_, String>(0)) {
        Ok(verdict) => verdict != "ok",
        Err(err) => is_corruption(&err),
    }
}

/// Whether an error means the database file is damaged, as opposed to busy, locked or full.
pub(super) fn is_corruption(err: &rusqlite::Error) -> bool {
    matches!(
        err.sqlite_error_code(),
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn corrupt_siblings(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .map(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
                    .unwrap_or(false)
            })
            .count()
    }

    #[test]
    fn unreadable_file_is_moved_aside_and_a_fresh_history_starts() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("system-monitor.db");
        std::fs::write(&path, vec![b'x'; 4096]).unwrap();

        let storage = open_or_recover(&path).expect("recovers into a new database");

        assert_eq!(storage.storage_info().unwrap().sample_count, 0);
        assert!(storage.storage_info().unwrap().persistent);
        assert_eq!(corrupt_siblings(temp.path()), 1);
    }

    #[test]
    fn page_level_damage_with_a_valid_header_is_moved_aside() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("system-monitor.db");
        {
            let storage = SystemMonitorStorage::open(&path).unwrap();
            for i in 0..3000 {
                storage
                    .insert_snapshot(
                        i * 5_000,
                        &crate::system_monitor::SystemMetricsSnapshot::default(),
                    )
                    .unwrap();
            }
            drop(storage);
            Connection::open(&path)
                .unwrap()
                .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .unwrap();
        }
        // Keep the 100-byte header, damage the data pages after it.
        let mut bytes = std::fs::read(&path).unwrap();
        for byte in bytes.iter_mut().skip(4096).take(8192) {
            *byte = 0xff;
        }
        std::fs::write(&path, bytes).unwrap();

        let storage = open_or_recover(&path).expect("recovers into a new database");

        assert_eq!(storage.storage_info().unwrap().sample_count, 0);
        assert_eq!(corrupt_siblings(temp.path()), 1);
    }

    #[test]
    fn repeated_damage_keeps_only_the_newest_copies() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("system-monitor.db");
        for _ in 0..6 {
            std::fs::write(&path, vec![b'x'; 4096]).unwrap();
            let storage = open_or_recover(&path).expect("recovers into a new database");
            assert_eq!(storage.storage_info().unwrap().sample_count, 0);
            drop(storage);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        assert_eq!(corrupt_siblings(temp.path()), KEEP_DAMAGED_COPIES);
    }

    #[test]
    fn a_locked_database_is_not_moved_aside() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("system-monitor.db");
        drop(SystemMonitorStorage::open(&path).unwrap());
        let holder = Connection::open(&path).unwrap();
        holder.execute_batch("BEGIN EXCLUSIVE;").unwrap();

        let result = open_or_recover(&path);

        assert!(result.is_err());
        assert!(path.exists());
        assert_eq!(corrupt_siblings(temp.path()), 0);
    }

    #[test]
    fn readable_database_is_kept_across_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("system-monitor.db");
        {
            let storage = open_or_recover(&path).unwrap();
            storage.clear_history().unwrap();
        }
        let reopened = open_or_recover(&path).unwrap();
        assert_eq!(reopened.storage_info().unwrap().sample_count, 0);
        assert_eq!(corrupt_siblings(temp.path()), 0);
    }
}
