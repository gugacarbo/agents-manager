use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::SystemMetricsSnapshot;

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
        storage.prune_expired(now_ms())?;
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
            match Self::open(db_path) {
                Ok(storage) => return storage,
                Err(err) => {
                    eprintln!("system monitor sqlite open failed ({err}); falling back to memory");
                }
            }
        }
        Self::open_in_memory().unwrap_or_else(|err| {
            eprintln!("system monitor in-memory fallback failed ({err})");
            Self {
                db_path: None,
                conn: Mutex::new(None),
            }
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

        let points = downsample_points(rows, clamped_max);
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
            prune_with_conn(conn, now_ms)?;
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
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")
                .map_err(|err| format!("failed to compact system monitor db: {err}"))?;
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

fn row_to_history_point(row: &rusqlite::Row<'_>) -> rusqlite::Result<SystemMetricsHistoryPoint> {
    let timestamp_ms: i64 = row.get(0)?;
    Ok(SystemMetricsHistoryPoint {
        timestamp_ms: timestamp_ms as f64,
        cpu_percent: row.get(1)?,
        ram_percent: row.get(2)?,
        ram_used_bytes: row.get(3)?,
        ram_total_bytes: row.get(4)?,
        swap_percent: row.get(5)?,
        swap_used_bytes: row.get(6)?,
        swap_total_bytes: row.get(7)?,
        gpu_percent: row.get(8)?,
        gpu_vram_used_bytes: row.get(9)?,
        gpu_vram_total_bytes: row.get(10)?,
        gpu_temp_celsius: row.get(11)?,
        net_rx_bytes_per_sec: row.get(12)?,
        net_tx_bytes_per_sec: row.get(13)?,
        storage_percent: row.get(14)?,
        storage_used_bytes: row.get(15)?,
        storage_total_bytes: row.get(16)?,
        storage_read_bytes_per_sec: row.get(17)?,
        storage_write_bytes_per_sec: row.get(18)?,
        power_watts: row.get(19)?,
    })
}

#[derive(Debug, Clone, Copy, Default)]
struct MetricAcc {
    sum: f64,
    count: u32,
}

impl MetricAcc {
    fn push(&mut self, value: Option<f64>) {
        if let Some(v) = value {
            self.sum += v;
            self.count += 1;
        }
    }

    fn avg(self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / f64::from(self.count))
    }
}

#[derive(Debug, Clone, Default)]
struct BucketAcc {
    ts_sum: f64,
    ts_count: u32,
    metrics: [MetricAcc; 19],
}

impl BucketAcc {
    fn push(&mut self, point: &SystemMetricsHistoryPoint) {
        self.ts_sum += point.timestamp_ms;
        self.ts_count += 1;
        let values = [
            point.cpu_percent,
            point.ram_percent,
            point.ram_used_bytes,
            point.ram_total_bytes,
            point.swap_percent,
            point.swap_used_bytes,
            point.swap_total_bytes,
            point.gpu_percent,
            point.gpu_vram_used_bytes,
            point.gpu_vram_total_bytes,
            point.gpu_temp_celsius,
            point.net_rx_bytes_per_sec,
            point.net_tx_bytes_per_sec,
            point.storage_percent,
            point.storage_used_bytes,
            point.storage_total_bytes,
            point.storage_read_bytes_per_sec,
            point.storage_write_bytes_per_sec,
            point.power_watts,
        ];
        for (acc, value) in self.metrics.iter_mut().zip(values) {
            acc.push(value);
        }
    }

    fn finish(self) -> Option<SystemMetricsHistoryPoint> {
        if self.ts_count == 0 {
            return None;
        }
        let avg = self.metrics.map(MetricAcc::avg);
        Some(SystemMetricsHistoryPoint {
            timestamp_ms: self.ts_sum / f64::from(self.ts_count),
            cpu_percent: avg[0],
            ram_percent: avg[1],
            ram_used_bytes: avg[2],
            ram_total_bytes: avg[3],
            swap_percent: avg[4],
            swap_used_bytes: avg[5],
            swap_total_bytes: avg[6],
            gpu_percent: avg[7],
            gpu_vram_used_bytes: avg[8],
            gpu_vram_total_bytes: avg[9],
            gpu_temp_celsius: avg[10],
            net_rx_bytes_per_sec: avg[11],
            net_tx_bytes_per_sec: avg[12],
            storage_percent: avg[13],
            storage_used_bytes: avg[14],
            storage_total_bytes: avg[15],
            storage_read_bytes_per_sec: avg[16],
            storage_write_bytes_per_sec: avg[17],
            power_watts: avg[18],
        })
    }
}

fn downsample_points(
    rows: Vec<SystemMetricsHistoryPoint>,
    max_points: usize,
) -> Vec<SystemMetricsHistoryPoint> {
    if rows.len() <= max_points {
        return rows;
    }
    let Some(first) = rows.first() else {
        return rows;
    };
    let Some(last) = rows.last() else {
        return rows;
    };
    let first_ts = first.timestamp_ms;
    let span = last.timestamp_ms - first_ts;
    let bucket_count = max_points.max(1);
    let mut buckets = vec![BucketAcc::default(); bucket_count];

    for row in &rows {
        let idx = if bucket_count == 1 || span <= 0.0 {
            0
        } else {
            let ratio = ((row.timestamp_ms - first_ts) / span).clamp(0.0, 1.0);
            ((ratio * (bucket_count as f64)).floor() as usize).min(bucket_count - 1)
        };
        buckets[idx].push(row);
    }

    buckets.into_iter().filter_map(BucketAcc::finish).collect()
}
