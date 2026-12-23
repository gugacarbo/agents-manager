//! Startup recovery for the telemetry database: a file SQLite cannot read is set aside so the
//! app starts with a fresh history instead of silently keeping history in memory forever.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode};

use super::storage::{SystemMonitorStorage, now_ms};

/// Opens `path`; when it exists but is not a readable SQLite database, moves it and its WAL
/// and shared-memory sidecars aside (`<name>.corrupt-<ms>`) before creating a new one.
pub(super) fn open_or_recover(path: &Path) -> Result<SystemMonitorStorage, String> {
    if path.exists() && !is_readable_database(path) {
        let aside = format!("{}.corrupt-{}", path.display(), now_ms());
        for suffix in ["", "-wal", "-shm"] {
            let from = PathBuf::from(format!("{}{suffix}", path.display()));
            if from.exists() {
                std::fs::rename(&from, format!("{aside}{suffix}")).map_err(|err| {
                    format!("failed to move corrupt system monitor db aside: {err}")
                })?;
            }
        }
        eprintln!(
            "system monitor database was unreadable; moved it to {aside} and started a new history"
        );
    }
    SystemMonitorStorage::open(path)
}

fn is_readable_database(path: &Path) -> bool {
    let probe = Connection::open(path).and_then(|conn| {
        conn.query_row("SELECT COUNT(*) FROM sqlite_master", [], |row| {
            row.get::<_, i64>(0)
        })
    });
    match probe {
        Ok(_) => true,
        Err(err) => !matches!(
            err.sqlite_error_code(),
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
        ),
    }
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
        assert_eq!(corrupt_siblings(temp.path()), 1);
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
