use super::storage::SystemMonitorStorage;
use super::{
    CpuMetrics, GpuMetrics, MemoryMetrics, NetworkMetrics, PowerMetrics, PowerSensorReading,
    StorageMetrics, SystemMetricsSnapshot,
};

const MS_PER_DAY: i64 = 86_400_000;

fn sample_snapshot(cpu: f64, ram: f64, with_gpu: bool) -> SystemMetricsSnapshot {
    SystemMetricsSnapshot {
        cpu: Some(CpuMetrics {
            usage_percent: Some(cpu),
            core_count: 8,
            load_avg_1m: Some(1.0),
            load_avg_5m: Some(0.8),
            load_avg_15m: Some(0.5),
        }),
        ram: Some(MemoryMetrics {
            used_bytes: ram * 1_000_000.0,
            total_bytes: 16_000_000_000.0,
            usage_percent: ram,
        }),
        swap: None,
        gpu: if with_gpu {
            Some(GpuMetrics {
                name: Some("Test GPU".into()),
                usage_percent: Some(42.0),
                vram_used_bytes: Some(2_000_000_000.0),
                vram_total_bytes: Some(8_000_000_000.0),
                temperature_celsius: Some(61.0),
            })
        } else {
            None
        },
        network: Some(NetworkMetrics {
            rx_bytes_per_sec: Some(1024.0),
            tx_bytes_per_sec: Some(512.0),
        }),
        storage: Some(StorageMetrics {
            used_bytes: 100_000_000_000.0,
            total_bytes: 500_000_000_000.0,
            usage_percent: 20.0,
            read_bytes_per_sec: Some(4096.0),
            write_bytes_per_sec: Some(2048.0),
        }),
        power: Some(PowerMetrics {
            total_watts: 18.5,
            sources: vec![PowerSensorReading {
                label: "Package".into(),
                watts: 18.5,
            }],
        }),
    }
}

#[test]
fn opens_file_database_in_wal_mode_with_default_seven_day_retention() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("nested").join("system-monitor.db");
    let storage = SystemMonitorStorage::open(&db_path).unwrap();

    assert!(db_path.exists());
    let mode = storage.query_pragma_string("journal_mode").unwrap();
    assert_eq!(mode.to_ascii_lowercase(), "wal");

    let info = storage.storage_info().unwrap();
    assert_eq!(info.sample_count, 0);
    assert_eq!(info.retention_days, 7);
    assert_eq!(info.oldest_timestamp_ms, None);
    assert!(info.db_size_bytes > 0.0);
}

#[test]
fn inserts_and_queries_history_within_requested_range() {
    let storage = SystemMonitorStorage::open_in_memory().unwrap();
    let now_ms = 1_700_000_000_000;

    storage
        .insert_snapshot(now_ms - 1_200_000, &sample_snapshot(10.0, 30.0, false))
        .unwrap();
    storage
        .insert_snapshot(now_ms - 600_000, &sample_snapshot(25.0, 40.0, false))
        .unwrap();
    storage
        .insert_snapshot(now_ms - 60_000, &sample_snapshot(50.0, 55.0, true))
        .unwrap();

    // 15 minutes = 900s: excludes the 20m-old sample.
    let response = storage.query_history(now_ms, 900, 100).unwrap();
    assert_eq!(response.range_secs, 900);
    assert_eq!(response.points.len(), 2);
    assert_eq!(response.points[0].timestamp_ms, (now_ms - 600_000) as f64);
    assert_eq!(response.points[0].cpu_percent, Some(25.0));
    assert_eq!(response.points[0].swap_percent, None);
    assert_eq!(response.points[0].gpu_percent, None);
    assert_eq!(response.points[1].timestamp_ms, (now_ms - 60_000) as f64);
    assert_eq!(response.points[1].cpu_percent, Some(50.0));
    assert_eq!(response.points[1].gpu_percent, Some(42.0));
}

#[test]
fn downsamples_into_uniform_time_buckets_when_rows_exceed_max_points() {
    let storage = SystemMonitorStorage::open_in_memory().unwrap();
    let now_ms = 1_700_000_000_000;
    let total_samples = 120_i64;

    for i in 0..total_samples {
        let ts = now_ms - ((total_samples - 1 - i) * 5_000);
        let cpu = i as f64;
        let with_gpu = i % 2 == 0;
        storage
            .insert_snapshot(ts, &sample_snapshot(cpu, 50.0, with_gpu))
            .unwrap();
    }

    let response = storage.query_history(now_ms, 3_600, 12).unwrap();
    assert!(!response.points.is_empty());
    assert!(response.points.len() <= 12);

    for pair in response.points.windows(2) {
        assert!(
            pair[0].timestamp_ms < pair[1].timestamp_ms,
            "buckets must remain strictly ascending"
        );
    }

    // Nullable metrics must average only present samples rather than fabricating zeros.
    for point in &response.points {
        assert_eq!(point.swap_percent, None);
        assert_eq!(point.gpu_percent, Some(42.0));
    }
}

#[test]
fn updates_retention_prunes_older_samples_and_rejects_invalid_values() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("system-monitor.db");
    let storage = SystemMonitorStorage::open(&db_path).unwrap();
    let now_ms = 1_700_000_000_000;

    // 3 days old (kept under 7d, pruned under 1d)
    storage
        .insert_snapshot(now_ms - 3 * MS_PER_DAY, &sample_snapshot(15.0, 20.0, false))
        .unwrap();
    // 12 hours old (kept under both 7d and 1d)
    let recent_ts = now_ms - (MS_PER_DAY / 2);
    storage
        .insert_snapshot(recent_ts, &sample_snapshot(35.0, 45.0, false))
        .unwrap();

    for invalid in [0, 2, 14, 99] {
        assert!(storage.set_retention_days(invalid, now_ms).is_err());
    }

    let info_before = storage.storage_info().unwrap();
    assert_eq!(info_before.sample_count, 2);
    assert_eq!(info_before.retention_days, 7);

    let info_after = storage.set_retention_days(1, now_ms).unwrap();
    assert_eq!(info_after.retention_days, 1);
    assert_eq!(info_after.sample_count, 1);
    assert_eq!(info_after.oldest_timestamp_ms, Some(recent_ts as f64));
}

#[test]
fn clears_history_and_resets_sample_count() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("system-monitor.db");
    let storage = SystemMonitorStorage::open(&db_path).unwrap();
    let now_ms = 1_700_000_000_000;

    storage
        .set_retention_days(30, now_ms)
        .expect("30-day retention");
    for offset in [10_000, 5_000, 1_000] {
        storage
            .insert_snapshot(now_ms - offset, &sample_snapshot(20.0, 40.0, false))
            .unwrap();
    }
    assert_eq!(storage.storage_info().unwrap().sample_count, 3);

    let cleared = storage.clear_history().unwrap();
    assert_eq!(cleared.sample_count, 0);
    assert_eq!(cleared.oldest_timestamp_ms, None);
    assert_eq!(cleared.retention_days, 30);

    let history = storage.query_history(now_ms, 900, 100).unwrap();
    assert!(history.points.is_empty());
}

#[test]
fn clearing_history_shrinks_the_database_file() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("system-monitor.db");
    let storage = SystemMonitorStorage::open(&db_path).unwrap();
    let now_ms = 1_700_000_000_000;
    storage
        .set_retention_days(30, now_ms)
        .expect("30-day retention");
    for offset in 0..3_000_i64 {
        storage
            .insert_snapshot(now_ms - offset * 5_000, &sample_snapshot(20.0, 40.0, true))
            .unwrap();
    }
    let before = std::fs::metadata(&db_path).unwrap().len();

    let cleared = storage.clear_history().unwrap();

    let after = std::fs::metadata(&db_path).unwrap().len();
    assert_eq!(cleared.sample_count, 0);
    assert!(
        after < before / 2,
        "expected the file to shrink after clearing: before={before} after={after}"
    );
}

#[test]
fn startup_prune_keeps_history_when_the_wall_clock_jumped_forward_while_closed() {
    let temp = tempfile::tempdir().unwrap();
    let storage = SystemMonitorStorage::open(&temp.path().join("system-monitor.db")).unwrap();
    let saved_at = super::storage::now_ms();
    storage
        .record_clock_reference(&super::clock::ClockReference {
            clock_ms: saved_at,
            uptime_ms: 1_000_000,
            boot_id: "boot-a".into(),
        })
        .unwrap();
    storage
        .insert_snapshot(saved_at - 60_000, &sample_snapshot(10.0, 20.0, false))
        .unwrap();

    // The wall clock is 8 days ahead, but only an hour of uptime has passed.
    let clock = storage.trusted_clock_at(
        saved_at + 8 * MS_PER_DAY,
        Some(1_000_000 + 3_600_000),
        Some("boot-a"),
    );
    storage.prune_expired(clock).unwrap();

    assert_eq!(storage.storage_info().unwrap().sample_count, 1);
}

#[test]
fn startup_prune_still_expires_history_after_a_normal_two_week_absence() {
    let temp = tempfile::tempdir().unwrap();
    let storage = SystemMonitorStorage::open(&temp.path().join("system-monitor.db")).unwrap();
    let saved_at = super::storage::now_ms();
    storage
        .record_clock_reference(&super::clock::ClockReference {
            clock_ms: saved_at,
            uptime_ms: 1_000_000,
            boot_id: "boot-a".into(),
        })
        .unwrap();
    storage
        .insert_snapshot(saved_at - 60_000, &sample_snapshot(10.0, 20.0, false))
        .unwrap();

    let two_weeks = 14 * MS_PER_DAY;
    let clock = storage.trusted_clock_at(
        saved_at + two_weeks,
        Some(1_000_000 + two_weeks),
        Some("boot-a"),
    );
    storage.prune_expired(clock).unwrap();

    assert_eq!(storage.storage_info().unwrap().sample_count, 0);
}

#[test]
fn in_memory_history_reports_that_it_is_not_persistent() {
    let storage = SystemMonitorStorage::open_in_memory().unwrap();
    assert!(!storage.storage_info().unwrap().persistent);
}

#[test]
fn file_history_reports_that_it_is_persistent() {
    let temp = tempfile::tempdir().unwrap();
    let storage = SystemMonitorStorage::open(&temp.path().join("system-monitor.db")).unwrap();
    assert!(storage.storage_info().unwrap().persistent);
}

#[test]
fn a_damaged_database_is_replaced_in_place_and_the_damaged_file_is_kept_aside() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("system-monitor.db");
    let storage = SystemMonitorStorage::open(&path).unwrap();
    storage
        .insert_snapshot(super::storage::now_ms(), &SystemMetricsSnapshot::default())
        .unwrap();

    storage.reset_damaged_database().unwrap();

    let info = storage.storage_info().unwrap();
    assert_eq!(info.sample_count, 0);
    assert!(info.persistent);
    let kept_aside = std::fs::read_dir(temp.path())
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".corrupt-")
        })
        .count();
    assert_eq!(kept_aside, 1);
}

#[test]
fn a_failed_write_to_a_damaged_file_resets_the_history_and_the_write_lands() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("system-monitor.db");
    let storage = SystemMonitorStorage::open(&path).unwrap();
    for i in 0..3000 {
        storage
            .insert_snapshot(i * 5_000, &SystemMetricsSnapshot::default())
            .unwrap();
    }
    // Move the rows into the main file and drop the page cache, so the next statement must read
    // the damaged pages from disk instead of from memory.
    storage
        .with_conn(|conn| {
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA shrink_memory;")
                .map_err(|err| err.to_string())
        })
        .unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    for byte in bytes.iter_mut().skip(4096).take(8192) {
        *byte = 0xff;
    }
    std::fs::write(&path, bytes).unwrap();

    let now = super::storage::now_ms();
    storage
        .insert_snapshot(now, &SystemMetricsSnapshot::default())
        .expect("the write is retried on the fresh history");

    let info = storage.storage_info().unwrap();
    assert_eq!(info.sample_count, 1);
    assert!(info.persistent);
    let kept_aside = std::fs::read_dir(temp.path())
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains(".corrupt-")
        })
        .count();
    assert_eq!(kept_aside, 1);
}
