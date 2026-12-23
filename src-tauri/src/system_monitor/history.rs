//! History rows → chart points: row mapping, time-bucket downsampling and gap markers.

use super::storage::SystemMetricsHistoryPoint;

pub(super) fn row_to_history_point(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<SystemMetricsHistoryPoint> {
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

/// Turns history rows into chart points, downsampling into uniform time buckets when rows
/// exceed `max_points`.
pub(super) fn to_chart_points(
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
