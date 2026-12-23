//! History queries: rows from both tiers (full rate and one-minute summaries) become chart points,
//! downsampled into uniform time buckets with the average and the peak of each metric.

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::storage::{
    SystemMetricsHistoryPoint, SystemMetricsHistoryResponse, SystemMonitorStorage,
};
use super::summary::{BUCKET_MS, METRICS};

const MAX_POINTS_LIMIT: u32 = 2000;
const METRIC_COUNT: usize = METRICS.len();

/// Highest reading inside a point that stands for more than one sample.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetricsHistoryPeaks {
    pub cpu_percent: Option<f64>,
    pub ram_percent: Option<f64>,
    pub swap_percent: Option<f64>,
    pub gpu_percent: Option<f64>,
    pub gpu_temp_celsius: Option<f64>,
    pub net_rx_bytes_per_sec: Option<f64>,
    pub net_tx_bytes_per_sec: Option<f64>,
    pub storage_percent: Option<f64>,
    pub storage_read_bytes_per_sec: Option<f64>,
    pub storage_write_bytes_per_sec: Option<f64>,
    pub power_watts: Option<f64>,
}

/// One or more samples: per metric the sum, the number of readings and the highest one, so that
/// merging keeps averages weighted and a missing reading never counts as zero.
#[derive(Debug, Clone, Copy, Default)]
struct Aggregate {
    ts_sum: f64,
    samples: f64,
    sum: [f64; METRIC_COUNT],
    n: [f64; METRIC_COUNT],
    max: [f64; METRIC_COUNT],
}

impl Aggregate {
    /// A row of `timestamp_ms` followed by the metric columns.
    fn from_sample(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let timestamp_ms: i64 = row.get(0)?;
        let mut out = Self {
            ts_sum: timestamp_ms as f64,
            samples: 1.0,
            ..Self::default()
        };
        for i in 0..METRIC_COUNT {
            if let Some(value) = row.get::<_, Option<f64>>(i + 1)? {
                out.sum[i] = value;
                out.n[i] = 1.0;
                out.max[i] = value;
            }
        }
        Ok(out)
    }

    /// A row of `bucket_ms`, `sample_count` and `sum, n, max` per metric.
    fn from_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let bucket_ms: i64 = row.get(0)?;
        let samples: f64 = row.get(1)?;
        let mut out = Self {
            ts_sum: (bucket_ms + BUCKET_MS / 2) as f64 * samples,
            samples,
            ..Self::default()
        };
        for i in 0..METRIC_COUNT {
            out.sum[i] = row.get(2 + i * 3)?;
            out.n[i] = row.get(3 + i * 3)?;
            out.max[i] = row.get::<_, Option<f64>>(4 + i * 3)?.unwrap_or_default();
        }
        Ok(out)
    }

    fn timestamp_ms(&self) -> f64 {
        self.ts_sum / self.samples
    }

    fn merge(&mut self, other: &Self) {
        self.ts_sum += other.ts_sum;
        self.samples += other.samples;
        for i in 0..METRIC_COUNT {
            if other.n[i] > 0.0 {
                self.max[i] = if self.n[i] > 0.0 {
                    self.max[i].max(other.max[i])
                } else {
                    other.max[i]
                };
                self.sum[i] += other.sum[i];
                self.n[i] += other.n[i];
            }
        }
    }

    /// Metric indexes follow `summary::METRICS`.
    fn point(&self) -> SystemMetricsHistoryPoint {
        let avg = |i: usize| (self.n[i] > 0.0).then(|| self.sum[i] / self.n[i]);
        let max = |i: usize| (self.n[i] > 0.0).then(|| self.max[i]);
        SystemMetricsHistoryPoint {
            timestamp_ms: self.timestamp_ms(),
            cpu_percent: avg(0),
            ram_percent: avg(1),
            ram_used_bytes: avg(2),
            ram_total_bytes: avg(3),
            swap_percent: avg(4),
            swap_used_bytes: avg(5),
            swap_total_bytes: avg(6),
            gpu_percent: avg(7),
            gpu_vram_used_bytes: avg(8),
            gpu_vram_total_bytes: avg(9),
            gpu_temp_celsius: avg(10),
            net_rx_bytes_per_sec: avg(11),
            net_tx_bytes_per_sec: avg(12),
            storage_percent: avg(13),
            storage_used_bytes: avg(14),
            storage_total_bytes: avg(15),
            storage_read_bytes_per_sec: avg(16),
            storage_write_bytes_per_sec: avg(17),
            power_watts: avg(18),
            peaks: (self.samples > 1.0).then(|| SystemMetricsHistoryPeaks {
                cpu_percent: max(0),
                ram_percent: max(1),
                swap_percent: max(4),
                gpu_percent: max(7),
                gpu_temp_celsius: max(10),
                net_rx_bytes_per_sec: max(11),
                net_tx_bytes_per_sec: max(12),
                storage_percent: max(13),
                storage_read_bytes_per_sec: max(16),
                storage_write_bytes_per_sec: max(17),
                power_watts: max(18),
            }),
        }
    }
}

/// What a range holds, known before reading it so that rows can be merged as they arrive.
struct Extent {
    rows: usize,
    first_ms: f64,
    last_ms: f64,
    summarized: bool,
}

/// Downsamples into uniform time buckets when rows exceed `max_points`. With summaries in the
/// range, buckets are never much narrower than a summary, so both tiers end up evenly spaced
/// and the chart does not read the one-minute spacing as a gap.
struct Buckets {
    buckets: Vec<Aggregate>,
    first_ms: f64,
    span_ms: f64,
}

impl Buckets {
    fn new(extent: &Extent, max_points: usize) -> Self {
        let span_ms = (extent.last_ms - extent.first_ms).max(0.0);
        let mut count = max_points.max(1);
        if extent.summarized {
            count = count.min((span_ms / BUCKET_MS as f64) as usize + 1);
        }
        Self {
            buckets: vec![Aggregate::default(); count],
            first_ms: extent.first_ms,
            span_ms,
        }
    }

    fn add(&mut self, row: &Aggregate) {
        let count = self.buckets.len();
        let idx = if self.span_ms <= 0.0 {
            0
        } else {
            let ratio = ((row.timestamp_ms() - self.first_ms) / self.span_ms).clamp(0.0, 1.0);
            ((ratio * count as f64).floor() as usize).min(count - 1)
        };
        self.buckets[idx].merge(row);
    }

    fn points(&self) -> Vec<SystemMetricsHistoryPoint> {
        self.buckets
            .iter()
            .filter(|bucket| bucket.samples > 0.0)
            .map(Aggregate::point)
            .collect()
    }
}

fn read_extent(conn: &Connection, start_ms: i64, end_ms: i64) -> rusqlite::Result<Extent> {
    let half = BUCKET_MS / 2;
    conn.query_row(
        "SELECT SUM(n), MIN(a), MAX(b), SUM(s) FROM (
             SELECT COUNT(*) AS n, MIN(timestamp_ms) AS a, MAX(timestamp_ms) AS b, 0 AS s
             FROM samples WHERE timestamp_ms >= ?1 AND timestamp_ms <= ?2
             UNION ALL
             SELECT COUNT(*), MIN(bucket_ms) + ?3, MAX(bucket_ms) + ?3, COUNT(*)
             FROM summaries WHERE bucket_ms >= ?1 - ?3 AND bucket_ms <= ?2 - ?3)",
        params![start_ms, end_ms, half],
        |row| {
            Ok(Extent {
                rows: usize::try_from(row.get::<_, i64>(0)?).unwrap_or_default(),
                first_ms: row.get::<_, Option<f64>>(1)?.unwrap_or_default(),
                last_ms: row.get::<_, Option<f64>>(2)?.unwrap_or_default(),
                summarized: row.get::<_, i64>(3)? > 0,
            })
        },
    )
}

/// Reads both tiers in one read transaction, so a batch summarized meanwhile is seen either
/// entirely as samples or entirely as a summary.
fn read_points(
    conn: &Connection,
    start_ms: i64,
    end_ms: i64,
    max_points: usize,
) -> Result<Vec<SystemMetricsHistoryPoint>, String> {
    let fail = |err: rusqlite::Error| format!("failed to query history: {err}");
    let tx = conn.unchecked_transaction().map_err(fail)?;
    let extent = read_extent(&tx, start_ms, end_ms).map_err(fail)?;
    let sample_sql = format!(
        "SELECT timestamp_ms, {} FROM samples
         WHERE timestamp_ms >= ?1 AND timestamp_ms <= ?2 ORDER BY timestamp_ms",
        METRICS.join(", ")
    );
    let mut stmt = tx.prepare(&sample_sql).map_err(fail)?;
    let samples = stmt
        .query_map(params![start_ms, end_ms], Aggregate::from_sample)
        .map_err(fail)?;
    if !extent.summarized && extent.rows <= max_points {
        return samples
            .map(|row| row.map(|row| row.point()).map_err(fail))
            .collect();
    }
    let mut buckets = Buckets::new(&extent, max_points);
    for row in samples {
        buckets.add(&row.map_err(fail)?);
    }
    if extent.summarized {
        let columns = METRICS
            .map(|m| format!("{m}_sum, {m}_n, {m}_max"))
            .join(", ");
        let mut stmt = tx
            .prepare(&format!(
                "SELECT bucket_ms, sample_count, {columns} FROM summaries
                 WHERE bucket_ms >= ?1 AND bucket_ms <= ?2"
            ))
            .map_err(fail)?;
        let half = BUCKET_MS / 2;
        let rows = stmt
            .query_map(
                params![start_ms.saturating_sub(half), end_ms.saturating_sub(half)],
                Aggregate::from_summary,
            )
            .map_err(fail)?;
        for row in rows {
            buckets.add(&row.map_err(fail)?);
        }
    }
    Ok(buckets.points())
}

impl SystemMonitorStorage {
    /// Queries telemetry history within `[now_ms - range_secs * 1000, now_ms]` on the read-only
    /// connection, returning at most `max_points` points.
    pub fn query_history(
        &self,
        now_ms: i64,
        range_secs: u32,
        max_points: u32,
    ) -> Result<SystemMetricsHistoryResponse, String> {
        let clamped_max = max_points.clamp(1, MAX_POINTS_LIMIT) as usize;
        let start_ms = now_ms.saturating_sub(i64::from(range_secs).saturating_mul(1000));
        let points = self.with_reader(|conn| read_points(conn, start_ms, now_ms, clamped_max))?;
        Ok(SystemMetricsHistoryResponse { points, range_secs })
    }
}
