//! The read-only connection used by history queries. In WAL mode it reads while the recorder or
//! the summarizer writes.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use super::storage::SystemMonitorStorage;

/// `None` sends reads to the writer connection.
pub(super) fn open(path: &Path) -> Option<Connection> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()
}

impl SystemMonitorStorage {
    /// Runs a read on the read-only connection. Without one (in-memory history), or when it
    /// fails, the writer runs it, which also handles a damaged file.
    pub(super) fn with_reader<T>(
        &self,
        mut f: impl FnMut(&Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let read = self
            .reader
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(&mut f);
        match read {
            Some(Ok(value)) => Ok(value),
            _ => self.with_conn(f),
        }
    }
}
