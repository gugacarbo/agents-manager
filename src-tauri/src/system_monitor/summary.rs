//! History older than a day is kept as one-minute summaries: per metric the sum, the number of
//! readings and the peak. Samples move from `samples` to `summaries` in one transaction per
//! batch, so running twice or stopping halfway never counts a sample twice or loses one. A
//! sample that arrives later for a summarized minute (the clock went back) is merged into it.
//!
//! `samples` keeps its original shape, so versions without summaries still open the database.

use std::sync::Arc;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use super::storage::SystemMonitorStorage;

/// Metric columns of `samples`, in the order history rows are read.
pub(super) const METRICS: [&str; 19] = [
    "cpu_percent",
    "ram_percent",
    "ram_used_bytes",
    "ram_total_bytes",
    "swap_percent",
    "swap_used_bytes",
    "swap_total_bytes",
    "gpu_percent",
    "gpu_vram_used_bytes",
    "gpu_vram_total_bytes",
    "gpu_temp_celsius",
    "net_rx_bytes_per_sec",
    "net_tx_bytes_per_sec",
    "storage_percent",
    "storage_used_bytes",
    "storage_total_bytes",
    "storage_read_bytes_per_sec",
    "storage_write_bytes_per_sec",
    "power_watts",
];

pub(super) const BUCKET_MS: i64 = 60_000;
/// Samples younger than this stay at the full sampling rate.
const FULL_RATE_MS: i64 = 86_400_000;
/// One hour of minutes per transaction (at most 720 rows), so the recorder waits milliseconds.
const BUCKETS_PER_BATCH: i64 = 60;
const BATCH_PAUSE: Duration = Duration::from_millis(20);
/// Gives the system time to correct a wrong clock before the first run.
const FIRST_RUN_DELAY: Duration = Duration::from_secs(120);
const RUN_INTERVAL: Duration = Duration::from_secs(300);
/// The file is rebuilt when at least this much, and a quarter of it, is free.
const RECLAIM_MIN_BYTES: i64 = 1024 * 1024;

pub(super) fn create_table(conn: &Connection) -> Result<(), String> {
    let columns = METRICS
        .map(|m| format!("{m}_sum REAL NOT NULL, {m}_n INTEGER NOT NULL, {m}_max REAL"))
        .join(", ");
    conn.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS summaries (
             bucket_ms INTEGER PRIMARY KEY,
             sample_count INTEGER NOT NULL,
             {columns}
         );"
    ))
    .map_err(|err| format!("failed to initialize system monitor summaries: {err}"))
}

fn upsert_sql() -> String {
    let columns = METRICS
        .map(|m| format!("{m}_sum, {m}_n, {m}_max"))
        .join(", ");
    let values = METRICS
        .map(|m| format!("TOTAL({m}), COUNT({m}), MAX({m})"))
        .join(", ");
    let merge = METRICS
        .map(|m| {
            format!(
                "{m}_sum = {m}_sum + excluded.{m}_sum, {m}_n = {m}_n + excluded.{m}_n, \
                 {m}_max = COALESCE(MAX({m}_max, excluded.{m}_max), {m}_max, excluded.{m}_max)"
            )
        })
        .join(", ");
    format!(
        "INSERT INTO summaries (bucket_ms, sample_count, {columns})
         SELECT timestamp_ms - timestamp_ms % {BUCKET_MS}, COUNT(*), {values}
         FROM samples WHERE timestamp_ms >= ?1 AND timestamp_ms < ?2 GROUP BY 1
         ON CONFLICT(bucket_ms) DO UPDATE SET
         sample_count = sample_count + excluded.sample_count, {merge}"
    )
}

/// Summarizes the oldest batch of whole minutes that end before `end_ms`. Returns the number of
/// samples moved.
fn summarize_batch(conn: &Connection, end_ms: i64) -> Result<usize, String> {
    let fail = |err: rusqlite::Error| format!("failed to summarize system monitor samples: {err}");
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate).map_err(fail)?;
    let oldest: Option<i64> = tx
        .query_row(
            "SELECT timestamp_ms FROM samples WHERE timestamp_ms < ?1
             ORDER BY timestamp_ms LIMIT 1",
            params![end_ms],
            |row| row.get(0),
        )
        .optional()
        .map_err(fail)?;
    let Some(oldest) = oldest else {
        return Ok(0);
    };
    let batch_end = (oldest - oldest % BUCKET_MS + BUCKETS_PER_BATCH * BUCKET_MS).min(end_ms);
    tx.execute(&upsert_sql(), params![oldest, batch_end])
        .map_err(fail)?;
    let moved = tx
        .execute(
            "DELETE FROM samples WHERE timestamp_ms >= ?1 AND timestamp_ms < ?2",
            params![oldest, batch_end],
        )
        .map_err(fail)?;
    tx.commit().map_err(fail)?;
    Ok(moved)
}

/// Returns free pages to the file system once they are worth a rebuild. Smaller amounts are
/// reused by new samples. After summarizing, little data is left, so the rebuild is short.
fn reclaim_space(conn: &Connection) -> Result<(), String> {
    let pragma = |name: &str| {
        conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get::<_, i64>(0))
            .map_err(|err| format!("failed to read PRAGMA {name}: {err}"))
    };
    let free = pragma("freelist_count")?;
    if free * pragma("page_size")? >= RECLAIM_MIN_BYTES && free * 4 >= pragma("page_count")? {
        super::storage::compact_with_conn(conn)?;
    }
    Ok(())
}

impl SystemMonitorStorage {
    /// Summarizes one batch of samples older than a day at `clock_ms`, which must come from the
    /// retention clock so that a wall clock running ahead does not summarize recent samples.
    pub(crate) fn summarize_batch(&self, clock_ms: i64) -> Result<usize, String> {
        let cutoff = clock_ms.saturating_sub(FULL_RATE_MS);
        let end_ms = cutoff - cutoff.rem_euclid(BUCKET_MS);
        self.with_conn(|conn| summarize_batch(conn, end_ms))
    }

    /// Summarizes everything due, releasing the database between batches, then gives the freed
    /// space back.
    pub(crate) fn summarize_old_samples(&self, clock_ms: i64) -> Result<usize, String> {
        let mut total = 0;
        loop {
            let moved = self.summarize_batch(clock_ms)?;
            if moved == 0 {
                break;
            }
            total += moved;
            std::thread::sleep(BATCH_PAUSE);
        }
        self.with_conn(reclaim_space)?;
        Ok(total)
    }
}

/// Starts the thread that summarizes old samples, also while the monitor is switched off.
pub(super) fn spawn(storage: Arc<SystemMonitorStorage>) {
    let _ = std::thread::Builder::new()
        .name("system-monitor-summary".into())
        .spawn(move || {
            let mut clock = super::recorder::RetentionClock::start(
                storage.trusted_clock_ms(super::storage::now_ms()),
            );
            std::thread::sleep(FIRST_RUN_DELAY);
            loop {
                clock.advance(super::storage::now_ms());
                if let Err(err) = storage.summarize_old_samples(clock.retention_ms) {
                    eprintln!("{err}");
                }
                std::thread::sleep(RUN_INTERVAL);
            }
        });
}
