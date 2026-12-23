use rusqlite::Connection;

use super::storage::{SystemMetricsHistoryPoint, SystemMonitorStorage, now_ms};
use super::{CpuMetrics, GpuMetrics, NetworkMetrics, SystemMetricsSnapshot};

const DAY_MS: i64 = 86_400_000;
/// A minute boundary far enough in the past for `open` not to matter in in-memory tests.
const BASE: i64 = 20_000 * DAY_MS;

fn snapshot(cpu: f64, rx: Option<f64>, gpu: Option<f64>) -> SystemMetricsSnapshot {
    SystemMetricsSnapshot {
        cpu: Some(CpuMetrics {
            usage_percent: Some(cpu),
            core_count: 8,
            load_avg_1m: None,
            load_avg_5m: None,
            load_avg_15m: None,
        }),
        gpu: gpu.map(|usage| GpuMetrics {
            name: None,
            usage_percent: Some(usage),
            vram_used_bytes: None,
            vram_total_bytes: None,
            temperature_celsius: None,
        }),
        network: Some(NetworkMetrics {
            rx_bytes_per_sec: rx,
            tx_bytes_per_sec: None,
        }),
        ..SystemMetricsSnapshot::default()
    }
}

fn insert(storage: &SystemMonitorStorage, at: i64, cpu: f64) {
    storage
        .insert_snapshot(at, &snapshot(cpu, None, None))
        .unwrap();
}

/// Everything after the summaries are due: `BASE` rows are then older than a day.
const CLOCK: i64 = BASE + 2 * DAY_MS;

fn points(storage: &SystemMonitorStorage) -> Vec<SystemMetricsHistoryPoint> {
    storage
        .query_history(CLOCK, 2_592_000, 2000)
        .unwrap()
        .points
}

fn count(storage: &SystemMonitorStorage, table: &str) -> i64 {
    storage
        .with_conn(|conn| {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .map_err(|e| e.to_string())
        })
        .unwrap()
}

/// Edge case 21: average and peak per metric; rates average over readings, missing stays missing.
#[test]
fn a_summarized_minute_keeps_average_and_peak_and_never_turns_missing_into_zero() {
    let storage = SystemMonitorStorage::open_in_memory().unwrap();
    storage
        .insert_snapshot(BASE, &snapshot(10.0, Some(100.0), None))
        .unwrap();
    storage
        .insert_snapshot(BASE + 5_000, &snapshot(90.0, None, None))
        .unwrap();
    storage
        .insert_snapshot(BASE + 10_000, &snapshot(20.0, Some(300.0), None))
        .unwrap();

    assert_eq!(storage.summarize_old_samples(CLOCK).unwrap(), 3);

    assert_eq!(count(&storage, "samples"), 0);
    let point = points(&storage).remove(0);
    assert_eq!(point.cpu_percent, Some(40.0));
    assert_eq!(point.net_rx_bytes_per_sec, Some(200.0));
    assert_eq!(point.net_tx_bytes_per_sec, None);
    assert_eq!(point.gpu_percent, None);
    let peaks = point.peaks.unwrap();
    assert_eq!(peaks.cpu_percent, Some(90.0));
    assert_eq!(peaks.net_rx_bytes_per_sec, Some(300.0));
    assert_eq!(peaks.gpu_percent, None);
    let info = storage.storage_info().unwrap();
    assert_eq!(info.sample_count, 3);
    assert_eq!(info.oldest_timestamp_ms, Some(BASE as f64));
}

/// Edge case 22: the last 24 h of the retention clock stay at full rate.
#[test]
fn only_whole_minutes_older_than_a_day_are_summarized() {
    let storage = SystemMonitorStorage::open_in_memory().unwrap();
    let cutoff = CLOCK - DAY_MS;
    insert(&storage, cutoff - 60_000, 1.0);
    insert(&storage, cutoff, 2.0);
    insert(&storage, cutoff + 5_000, 3.0);

    // The cutoff falls inside the last minute, which therefore waits.
    assert_eq!(storage.summarize_old_samples(CLOCK + 30_000).unwrap(), 1);
    assert_eq!(count(&storage, "samples"), 2);
}

/// Edge case 23: a second run, an interrupted run and late rows give the same result.
#[test]
fn running_again_after_an_interruption_or_with_late_rows_gives_the_same_summaries() {
    let fill = |storage: &SystemMonitorStorage| {
        for i in 0..3_000 {
            insert(storage, BASE + i * 5_000, (i % 100) as f64);
        }
    };
    let whole = SystemMonitorStorage::open_in_memory().unwrap();
    fill(&whole);
    whole.summarize_old_samples(CLOCK).unwrap();
    assert_eq!(whole.summarize_old_samples(CLOCK).unwrap(), 0);

    let interrupted = SystemMonitorStorage::open_in_memory().unwrap();
    fill(&interrupted);
    assert_eq!(interrupted.summarize_batch(CLOCK).unwrap(), 720);
    interrupted.summarize_old_samples(CLOCK).unwrap();
    assert_eq!(points(&interrupted), points(&whole));

    let late = SystemMonitorStorage::open_in_memory().unwrap();
    for i in (0..3_000).filter(|i| i % 2 == 0) {
        insert(&late, BASE + i * 5_000, (i % 100) as f64);
    }
    late.summarize_old_samples(CLOCK).unwrap();
    for i in (0..3_000).filter(|i| i % 2 == 1) {
        insert(&late, BASE + i * 5_000, (i % 100) as f64);
    }
    late.summarize_old_samples(CLOCK).unwrap();
    assert_eq!(points(&late), points(&whole));
}

/// Edge case 24: retention and clearing cover both tiers.
#[test]
fn retention_and_clear_remove_summaries_too() {
    let storage = SystemMonitorStorage::open_in_memory().unwrap();
    insert(&storage, BASE - 5 * DAY_MS, 1.0);
    insert(&storage, BASE, 2.0);
    storage.summarize_old_samples(CLOCK).unwrap();

    let info = storage.set_retention_days(7, BASE + 3 * DAY_MS).unwrap();
    assert_eq!(info.sample_count, 1);

    assert_eq!(storage.clear_history().unwrap().sample_count, 0);
    assert_eq!(count(&storage, "summaries"), 0);
}

/// Edge case 25: minute spacing next to 5 s spacing must not look like a gap, and a real gap
/// stays one.
#[test]
fn a_range_with_both_tiers_is_evenly_spaced() {
    let storage = SystemMonitorStorage::open_in_memory().unwrap();
    for i in 0..120 {
        insert(&storage, BASE + i * 5_000, 1.0);
    }
    for i in 0..60 {
        insert(&storage, BASE + DAY_MS + 600_000 + i * 5_000, 1.0);
    }
    storage
        .summarize_old_samples(BASE + DAY_MS + 600_000)
        .unwrap();

    let got = points(&storage);
    let gaps = got
        .windows(2)
        .map(|w| w[1].timestamp_ms - w[0].timestamp_ms)
        .filter(|delta| *delta > 180_000.0)
        .count();
    assert!(got.len() <= 2000);
    assert_eq!(gaps, 1, "only the day without samples");
}

/// A database as written by the previous version: the `samples` and `meta` tables only.
fn previous_version_database(path: &std::path::Path, rows: i64, start: i64) {
    let storage = SystemMonitorStorage::open(path).unwrap();
    drop(storage);
    let conn = Connection::open(path).unwrap();
    conn.execute_batch(
        "DROP TABLE summaries; UPDATE meta SET value = '1' WHERE key = 'schema_version';",
    )
    .unwrap();
    conn.execute_batch(&format!(
        "WITH RECURSIVE i(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM i WHERE n + 1 < {rows})
         INSERT INTO samples (timestamp_ms, cpu_percent, ram_percent)
         SELECT {start} + n * 5000, n % 100, 50.5 FROM i;"
    ))
    .unwrap();
}

/// Edge case 26: an existing database is opened without converting it, converted by the
/// background run, and the file shrinks.
#[test]
fn an_existing_database_is_converted_after_opening_and_the_file_shrinks() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("system-monitor.db");
    let now = now_ms();
    previous_version_database(&path, 51_840, now - 3 * DAY_MS);

    let storage = SystemMonitorStorage::open(&path).unwrap();
    assert_eq!(count(&storage, "summaries"), 0, "opening does not convert");
    let before = storage.storage_info().unwrap();

    storage.summarize_old_samples(now).unwrap();

    let after = storage.storage_info().unwrap();
    assert_eq!(after.sample_count, before.sample_count);
    assert!(after.db_size_bytes < before.db_size_bytes * 0.8);
    assert!(count(&storage, "samples") <= 17_292);
}

/// Edge case 27: history queries do not wait for a write in progress.
#[test]
fn history_is_readable_while_the_writer_is_busy() {
    let temp = tempfile::tempdir().unwrap();
    let storage = SystemMonitorStorage::open(&temp.path().join("system-monitor.db")).unwrap();
    let now = now_ms();
    insert(&storage, now - 1_000, 5.0);

    storage
        .with_conn(|conn| {
            conn.execute_batch("BEGIN IMMEDIATE; DELETE FROM samples;")
                .map_err(|e| e.to_string())?;
            // Would deadlock on the writer lock without the separate connection.
            let points = storage.query_history(now, 900, 10)?.points;
            conn.execute_batch("ROLLBACK;").map_err(|e| e.to_string())?;
            assert_eq!(points.len(), 1);
            Ok(())
        })
        .unwrap();
}

/// Edge case 24: a clear that fails halfway removes nothing and leaves no transaction open, or
/// every later sample would stay uncommitted and be lost on exit.
#[test]
fn a_failed_clear_is_rolled_back_and_later_samples_are_committed() {
    let storage = SystemMonitorStorage::open_in_memory().unwrap();
    insert(&storage, BASE, 1.0);
    storage.summarize_old_samples(CLOCK).unwrap();
    insert(&storage, CLOCK, 2.0);
    storage
        .with_conn(|conn| {
            conn.execute_batch(
                "CREATE TRIGGER refuse BEFORE DELETE ON summaries
                 BEGIN SELECT RAISE(FAIL, 'refused'); END;",
            )
            .map_err(|e| e.to_string())
        })
        .unwrap();

    assert!(storage.clear_history().is_err());

    let autocommit = storage.with_conn(|conn| Ok(conn.is_autocommit())).unwrap();
    assert!(autocommit, "the failed clear left a transaction open");
    assert_eq!(storage.storage_info().unwrap().sample_count, 2);
}
