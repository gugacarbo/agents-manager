use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::SystemMetricsSnapshot;
use super::history::{row_to_history_point, to_chart_points};

const DEFAULT_RETENTION_DAYS: u32 = 7;
const SCHEMA_VERSION: &str = "1";
const MS_PER_DAY: i64 = 86_400_000;
const MAX_POINTS_LIMIT: u32 = 2000;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetricsHistoryPoint {
    pub timestamp_ms: f64,
    pub cpu_percent: Option<f64>,
    pub ram_percent: Option<f64>,
    pub ram_used_bytes: Option<f64>,
    pub ram_total_bytes: Option<f64>,
    pub swap_percent: Option<f64>,
    pub swap_used_bytes: Option<f64>,
    pub swap_total_bytes: Option<f64>,
    pub gpu_percent: Option<f64>,
    pub gpu_vram_used_bytes: Option<f64>,
    pub gpu_vram_total_bytes: Option<f64>,
    pub gpu_temp_celsius: Option<f64>,
    pub net_rx_bytes_per_sec: Option<f64>,
    pub net_tx_bytes_per_sec: Option<f64>,
    pub storage_percent: Option<f64>,
    pub storage_used_bytes: Option<f64>,
    pub storage_total_bytes: Option<f64>,
    pub storage_read_bytes_per_sec: Option<f64>,
    pub storage_write_bytes_per_sec: Option<f64>,
    pub power_watts: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetricsHistoryResponse {
    pub points: Vec<SystemMetricsHistoryPoint>,
    pub range_secs: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SystemMonitorStorageInfo {
    pub sample_count: u32,
    pub db_size_bytes: f64,
    pub retention_days: u32,
    pub oldest_timestamp_ms: Option<f64>,
}

#[derive(Debug)]
pub struct SystemMonitorStorage {
    db_path: Option<PathBuf>,
    conn: Mutex<Option<Connection>>,
}

impl SystemMonitorStorage {
    /// Opens or creates the SQLite telemetry database at `path` in WAL mode.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create system monitor db dir: {err}"))?;
        }
        let conn = Connection::open(path)
            .map_err(|err| format!("failed to open system monitor db: {err}"))?;
        init_connection(&conn)?;
        let storage = Self {
            db_path: Some(path.to_path_buf()),
            conn: Mutex::new(Some(conn)),
        };
        let clock_ms = storage.trusted_clock_ms(now_ms());
        storage.prune_expired(clock_ms)?;
        storage.record_current_clock_reference(clock_ms)?;
        Ok(storage)
    }

    /// Opens an in-memory SQLite telemetry database for tests or fallback.
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|err| format!("failed to open in-memory system monitor db: {err}"))?;
        init_connection(&conn)?;
        Ok(Self {
            db_path: None,
            conn: Mutex::new(Some(conn)),
        })
    }

    /// Opens the default XDG data directory database, falling back to in-memory storage.
    pub fn open_default() -> Self {
        let path = default_db_path();
        if let Some(ref db_path) = path {
            match super::recovery::open_or_recover(db_path) {
                Ok(storage) => return storage,
                Err(err) => {
                    eprintln!("system monitor sqlite open failed ({err}); falling back to memory");
                }
            }
        }
        Self::open_in_memory().unwrap_or_else(|err| {
            eprintln!("system monitor in-memory fallback failed ({err})");
            Self::unavailable()
        })
    }

    /// Storage without a database: every read and write fails. Used when no database can be opened.
    pub(crate) fn unavailable() -> Self {
        Self {
            db_path: None,
            conn: Mutex::new(None),
        }
    }

    /// The time to prune against: the saved clock reference advanced by the uptime since it was
    /// saved, never past the wall clock. See `clock.rs`.
    pub fn trusted_clock_ms(&self, wall_ms: i64) -> i64 {
        self.trusted_clock_at(
            wall_ms,
            super::clock::uptime_ms(),
            super::clock::boot_id().as_deref(),
        )
    }

    /// `trusted_clock_ms` with the uptime and boot id given, so tests can move time.
    pub(crate) fn trusted_clock_at(
        &self,
        wall_ms: i64,
        uptime_ms: Option<i64>,
        boot_id: Option<&str>,
    ) -> i64 {
        let reference = self.with_conn(read_clock_reference).ok().flatten();
        super::clock::trusted_clock_ms(reference.as_ref(), wall_ms, uptime_ms, boot_id)
    }

    /// Saves a clock reference, replacing the previous one.
    pub fn record_clock_reference(
        &self,
        reference: &super::clock::ClockReference,
    ) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('clock_reference', ?1)",
                params![reference.encode()],
            )
            .map(|_| ())
            .map_err(|err| format!("failed to save clock reference: {err}"))
        })
    }

    /// Saves `clock_ms` as the reference, read against the current uptime and boot id.
    fn record_current_clock_reference(&self, clock_ms: i64) -> Result<(), String> {
        let (Some(uptime_ms), Some(boot_id)) = (super::clock::uptime_ms(), super::clock::boot_id())
        else {
            return Ok(());
        };
        self.record_clock_reference(&super::clock::ClockReference {
            clock_ms,
            uptime_ms,
            boot_id,
        })
    }

    /// Returns the saved monitor switch, or `None` when it has never been saved.
    pub fn monitor_enabled(&self) -> Result<Option<bool>, String> {
        self.with_conn(read_monitor_enabled)
    }

    /// Saves the monitor switch, replacing any earlier value.
    pub fn set_monitor_enabled(&self, enabled: bool) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('monitor_enabled', ?1)",
                params![bool_meta_value(enabled)],
            )
            .map(|_| ())
            .map_err(|err| format!("failed to save monitor_enabled: {err}"))
        })
    }

    /// Saves `enabled` only when no switch value exists yet, and returns the value in effect.
    pub fn adopt_monitor_enabled(&self, enabled: bool) -> Result<bool, String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO meta (key, value) VALUES ('monitor_enabled', ?1)",
                params![bool_meta_value(enabled)],
            )
            .map_err(|err| format!("failed to adopt monitor_enabled: {err}"))?;
            Ok(read_monitor_enabled(conn)?.unwrap_or(enabled))
        })
    }

    /// Inserts a telemetry snapshot sample keyed by epoch milliseconds.
    pub fn insert_snapshot(
        &self,
        timestamp_ms: i64,
        snapshot: &SystemMetricsSnapshot,
    ) -> Result<(), String> {
        let power_sources_json = snapshot
            .power
            .as_ref()
            .and_then(|power| serde_json::to_string(&power.sources).ok());
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO samples (
                    timestamp_ms,
                    cpu_percent,
                    ram_percent,
                    ram_used_bytes,
                    ram_total_bytes,
                    swap_percent,
                    swap_used_bytes,
                    swap_total_bytes,
                    gpu_percent,
                    gpu_vram_used_bytes,
                    gpu_vram_total_bytes,
                    gpu_temp_celsius,
                    net_rx_bytes_per_sec,
                    net_tx_bytes_per_sec,
                    storage_percent,
                    storage_used_bytes,
                    storage_total_bytes,
                    storage_read_bytes_per_sec,
                    storage_write_bytes_per_sec,
                    power_watts,
                    power_sources_json
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
                    ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21
                )",
                params![
                    timestamp_ms,
                    snapshot.cpu.as_ref().and_then(|c| c.usage_percent),
                    snapshot.ram.as_ref().map(|m| m.usage_percent),
                    snapshot.ram.as_ref().map(|m| m.used_bytes),
                    snapshot.ram.as_ref().map(|m| m.total_bytes),
                    snapshot.swap.as_ref().map(|m| m.usage_percent),
                    snapshot.swap.as_ref().map(|m| m.used_bytes),
                    snapshot.swap.as_ref().map(|m| m.total_bytes),
                    snapshot.gpu.as_ref().and_then(|g| g.usage_percent),
                    snapshot.gpu.as_ref().and_then(|g| g.vram_used_bytes),
                    snapshot.gpu.as_ref().and_then(|g| g.vram_total_bytes),
                    snapshot.gpu.as_ref().and_then(|g| g.temperature_celsius),
                    snapshot.network.as_ref().and_then(|n| n.rx_bytes_per_sec),
                    snapshot.network.as_ref().and_then(|n| n.tx_bytes_per_sec),
                    snapshot.storage.as_ref().map(|s| s.usage_percent),
                    snapshot.storage.as_ref().map(|s| s.used_bytes),
                    snapshot.storage.as_ref().map(|s| s.total_bytes),
                    snapshot.storage.as_ref().and_then(|s| s.read_bytes_per_sec),
                    snapshot
                        .storage
                        .as_ref()
                        .and_then(|s| s.write_bytes_per_sec),
                    snapshot.power.as_ref().map(|p| p.total_watts),
                    power_sources_json,
                ],
            )
            .map(|_| ())
            .map_err(|err| format!("failed to insert system monitor sample: {err}"))
        })
    }

    /// Queries telemetry history within `[now_ms - range_secs * 1000, now_ms]`,
    /// downsampling into uniform time buckets when raw rows exceed `max_points`.
    pub fn query_history(
        &self,
        now_ms: i64,
        range_secs: u32,
        max_points: u32,
    ) -> Result<SystemMetricsHistoryResponse, String> {
        let clamped_max = max_points.clamp(1, MAX_POINTS_LIMIT) as usize;
        let start_ms = now_ms.saturating_sub(i64::from(range_secs).saturating_mul(1000));
        let rows = self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT
                        timestamp_ms,
                        cpu_percent,
                        ram_percent,
                        ram_used_bytes,
                        ram_total_bytes,
                        swap_percent,
                        swap_used_bytes,
                        swap_total_bytes,
                        gpu_percent,
                        gpu_vram_used_bytes,
                        gpu_vram_total_bytes,
                        gpu_temp_celsius,
                        net_rx_bytes_per_sec,
                        net_tx_bytes_per_sec,
                        storage_percent,
                        storage_used_bytes,
                        storage_total_bytes,
                        storage_read_bytes_per_sec,
                        storage_write_bytes_per_sec,
                        power_watts
                    FROM samples
                    WHERE timestamp_ms >= ?1 AND timestamp_ms <= ?2
                    ORDER BY timestamp_ms ASC",
                )
                .map_err(|err| format!("failed to prepare history query: {err}"))?;
            let mapped = stmt
                .query_map(params![start_ms, now_ms], row_to_history_point)
                .map_err(|err| format!("failed to query history: {err}"))?;
            let mut points = Vec::new();
            for item in mapped {
                points.push(item.map_err(|err| format!("failed to read history row: {err}"))?);
            }
            Ok(points)
        })?;

        let points = to_chart_points(rows, clamped_max);
        Ok(SystemMetricsHistoryResponse { points, range_secs })
    }

    /// Returns storage summary metrics for the telemetry SQLite database.
    pub fn storage_info(&self) -> Result<SystemMonitorStorageInfo, String> {
        self.with_conn(|conn| storage_info_with_conn(conn, self.db_path.as_deref()))
    }

    /// Updates retention days (1, 7, or 30), prunes expired samples, and returns info.
    pub fn set_retention_days(
        &self,
        retention_days: u32,
        now_ms: i64,
    ) -> Result<SystemMonitorStorageInfo, String> {
        if !matches!(retention_days, 1 | 7 | 30) {
            return Err(format!(
                "invalid retention days: {retention_days}; expected 1, 7, or 30"
            ));
        }
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('retention_days', ?1)",
                params![retention_days.to_string()],
            )
            .map_err(|err| format!("failed to save retention_days: {err}"))?;
            if prune_with_conn(conn, now_ms)? > 0 {
                compact_with_conn(conn)?;
            }
            storage_info_with_conn(conn, self.db_path.as_deref())
        })
    }

    /// Deletes samples older than the configured retention period.
    pub fn prune_expired(&self, now_ms: i64) -> Result<usize, String> {
        self.with_conn(|conn| prune_with_conn(conn, now_ms))
    }

    /// Clears all telemetry samples, compacts the database, and returns updated info.
    pub fn clear_history(&self) -> Result<SystemMonitorStorageInfo, String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM samples", [])
                .map_err(|err| format!("failed to clear system monitor samples: {err}"))?;
            compact_with_conn(conn)?;
            storage_info_with_conn(conn, self.db_path.as_deref())
        })
    }

    fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> Result<T, String>) -> Result<T, String> {
        let guard = self
            .conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(conn) = guard.as_ref() else {
            return Err("system monitor database is unavailable".to_string());
        };
        f(conn)
    }

    #[cfg(test)]
    pub(crate) fn query_pragma_string(&self, pragma: &str) -> Result<String, String> {
        self.with_conn(|conn| {
            conn.query_row(&format!("PRAGMA {pragma}"), [], |row| row.get(0))
                .map_err(|err| format!("failed to query PRAGMA {pragma}: {err}"))
        })
    }
}

/// Returns the current UTC wall-clock timestamp in milliseconds.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn default_db_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "agents-manager")
        .map(|dirs| dirs.data_dir().join("system-monitor.db"))
}

fn init_connection(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS samples (
             timestamp_ms INTEGER PRIMARY KEY,
             cpu_percent REAL,
             ram_percent REAL,
             ram_used_bytes REAL,
             ram_total_bytes REAL,
             swap_percent REAL,
             swap_used_bytes REAL,
             swap_total_bytes REAL,
             gpu_percent REAL,
             gpu_vram_used_bytes REAL,
             gpu_vram_total_bytes REAL,
             gpu_temp_celsius REAL,
             net_rx_bytes_per_sec REAL,
             net_tx_bytes_per_sec REAL,
             storage_percent REAL,
             storage_used_bytes REAL,
             storage_total_bytes REAL,
             storage_read_bytes_per_sec REAL,
             storage_write_bytes_per_sec REAL,
             power_watts REAL,
             power_sources_json TEXT
         );
         CREATE TABLE IF NOT EXISTS meta (
             key TEXT PRIMARY KEY,
             value TEXT NOT NULL
         );",
    )
    .map_err(|err| format!("failed to initialize system monitor schema: {err}"))?;

    conn.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', ?1)",
        params![SCHEMA_VERSION],
    )
    .map_err(|err| format!("failed to initialize schema_version: {err}"))?;

    conn.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('retention_days', ?1)",
        params![DEFAULT_RETENTION_DAYS.to_string()],
    )
    .map_err(|err| format!("failed to initialize retention_days: {err}"))?;

    Ok(())
}

fn bool_meta_value(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn read_clock_reference(conn: &Connection) -> Result<Option<super::clock::ClockReference>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'clock_reference'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("failed to read clock reference: {err}"))?;
    Ok(raw.and_then(|value| super::clock::ClockReference::decode(&value)))
}

fn read_monitor_enabled(conn: &Connection) -> Result<Option<bool>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'monitor_enabled'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("failed to read monitor_enabled: {err}"))?;
    Ok(match raw.as_deref() {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    })
}

fn read_retention_days(conn: &Connection) -> Result<u32, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'retention_days'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("failed to read retention_days: {err}"))?;
    Ok(raw
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|days| matches!(days, 1 | 7 | 30))
        .unwrap_or(DEFAULT_RETENTION_DAYS))
}

/// Rebuilds the database file and then checkpoints the WAL into it. The order matters: a
/// checkpoint first would leave the freed pages in the WAL, and the file would not shrink.
fn compact_with_conn(conn: &Connection) -> Result<(), String> {
    conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
        .map_err(|err| format!("failed to compact system monitor db: {err}"))
}

fn prune_with_conn(conn: &Connection, now_ms: i64) -> Result<usize, String> {
    let retention_days = read_retention_days(conn)?;
    let cutoff_ms = now_ms.saturating_sub(i64::from(retention_days).saturating_mul(MS_PER_DAY));
    conn.execute(
        "DELETE FROM samples WHERE timestamp_ms < ?1",
        params![cutoff_ms],
    )
    .map_err(|err| format!("failed to prune expired system monitor samples: {err}"))
}

fn storage_info_with_conn(
    conn: &Connection,
    db_path: Option<&Path>,
) -> Result<SystemMonitorStorageInfo, String> {
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM samples", [], |row| row.get(0))
        .map_err(|err| format!("failed to count system monitor samples: {err}"))?;
    let sample_count = u32::try_from(count.max(0)).unwrap_or(u32::MAX);
    let oldest_timestamp_ms: Option<i64> = conn
        .query_row("SELECT MIN(timestamp_ms) FROM samples", [], |row| {
            row.get(0)
        })
        .map_err(|err| format!("failed to query oldest timestamp: {err}"))?;
    let retention_days = read_retention_days(conn)?;
    let db_size_bytes = resolve_db_size_bytes(conn, db_path)?;
    Ok(SystemMonitorStorageInfo {
        sample_count,
        db_size_bytes,
        retention_days,
        oldest_timestamp_ms: oldest_timestamp_ms.map(|ts| ts as f64),
    })
}

fn resolve_db_size_bytes(conn: &Connection, db_path: Option<&Path>) -> Result<f64, String> {
    if let Some(path) = db_path
        && let Ok(meta) = std::fs::metadata(path)
    {
        let mut total = meta.len();
        let wal_path = PathBuf::from(format!("{}-wal", path.display()));
        if let Ok(wal_meta) = std::fs::metadata(wal_path) {
            total = total.saturating_add(wal_meta.len());
        }
        return Ok(total as f64);
    }
    let page_count: i64 = conn
        .query_row("PRAGMA page_count", [], |row| row.get(0))
        .map_err(|err| format!("failed to read PRAGMA page_count: {err}"))?;
    let page_size: i64 = conn
        .query_row("PRAGMA page_size", [], |row| row.get(0))
        .map_err(|err| format!("failed to read PRAGMA page_size: {err}"))?;
    Ok((page_count.max(0) as f64) * (page_size.max(0) as f64))
}
