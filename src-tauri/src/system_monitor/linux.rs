use std::fs;
use std::path::Path;
use std::time::Instant;

use super::linux_sensors::{PowerRoots, collect_gpu, collect_power};
use super::{
    CpuMetrics, CpuTicksSample, DiskSample, MemoryMetrics, NetworkMetrics, NetworkSample,
    SampleHistory, StorageMetrics, SystemMetricsSnapshot,
};

pub(crate) fn collect_snapshot(history: &mut SampleHistory, now: Instant) -> SystemMetricsSnapshot {
    let cpu = collect_cpu(&mut history.cpu);
    let (ram, swap) = fs::read_to_string("/proc/meminfo")
        .map(|content| parse_meminfo(&content))
        .unwrap_or((None, None));
    let gpu = collect_gpu(Path::new("/sys/class/drm"));
    let network = collect_network(&mut history.network, now);
    let storage = collect_storage(&mut history.disk, now);
    let power = collect_power(
        PowerRoots {
            power_supply: Path::new("/sys/class/power_supply"),
            powercap: Path::new("/sys/class/powercap"),
            hwmon: Path::new("/sys/class/hwmon"),
        },
        &mut history.rapl,
        now,
    );

    SystemMetricsSnapshot {
        cpu,
        ram,
        swap,
        gpu,
        network,
        storage,
        power,
    }
}

fn collect_cpu(prev_sample: &mut Option<CpuTicksSample>) -> Option<CpuMetrics> {
    let stat_content = fs::read_to_string("/proc/stat").ok()?;
    let (curr, parsed_cores) = parse_proc_stat(&stat_content)?;
    let usage_percent = compute_cpu_usage(*prev_sample, curr);
    *prev_sample = Some(curr);

    let core_count = parsed_cores.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| u32::try_from(n.get()).unwrap_or(u32::MAX))
            .unwrap_or(1)
    });

    let (load_avg_1m, load_avg_5m, load_avg_15m) = fs::read_to_string("/proc/loadavg")
        .map(|content| parse_loadavg(&content))
        .unwrap_or((None, None, None));

    Some(CpuMetrics {
        usage_percent,
        core_count,
        load_avg_1m,
        load_avg_5m,
        load_avg_15m,
    })
}

pub(crate) fn parse_proc_stat(content: &str) -> Option<(CpuTicksSample, Option<u32>)> {
    let mut aggregate: Option<CpuTicksSample> = None;
    let mut core_count = 0_u32;

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(label) = parts.next() else {
            continue;
        };

        if label == "cpu" && aggregate.is_none() {
            let mut cols = [0_u64; 8];
            let mut count = 0_usize;
            for (slot, raw) in cols.iter_mut().zip(parts) {
                let Ok(val) = raw.parse::<u64>() else {
                    break;
                };
                *slot = val;
                count += 1;
            }
            if count >= 4 {
                let total = cols.iter().take(count).copied().sum();
                let idle = cols[3].saturating_add(cols[4]);
                aggregate = Some(CpuTicksSample { total, idle });
            }
        } else if let Some(suffix) = label.strip_prefix("cpu")
            && !suffix.is_empty()
            && suffix.bytes().all(|b| b.is_ascii_digit())
        {
            core_count = core_count.saturating_add(1);
        }
    }

    aggregate.map(|sample| (sample, (core_count > 0).then_some(core_count)))
}

pub(crate) fn compute_cpu_usage(prev: Option<CpuTicksSample>, curr: CpuTicksSample) -> Option<f64> {
    let prev = prev?;
    let delta_total = curr.total.saturating_sub(prev.total);
    if delta_total == 0 {
        return None;
    }
    let delta_idle = curr.idle.saturating_sub(prev.idle);
    let busy = delta_total.saturating_sub(delta_idle);
    let pct = (busy as f64 / delta_total as f64) * 100.0;
    Some(pct.clamp(0.0, 100.0))
}

pub(crate) fn parse_loadavg(content: &str) -> (Option<f64>, Option<f64>, Option<f64>) {
    let mut parts = content.split_whitespace();
    let parse_next = |iter: &mut std::str::SplitWhitespace<'_>| -> Option<f64> {
        iter.next()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    (
        parse_next(&mut parts),
        parse_next(&mut parts),
        parse_next(&mut parts),
    )
}

pub(crate) fn parse_meminfo(content: &str) -> (Option<MemoryMetrics>, Option<MemoryMetrics>) {
    let mut mem_total = None;
    let mut mem_free = None;
    let mut mem_available = None;
    let mut buffers = None;
    let mut cached = None;
    let mut swap_total = None;
    let mut swap_free = None;

    for line in content.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let Some(raw_val) = parts.next() else {
            continue;
        };
        let Ok(val) = raw_val.parse::<u64>() else {
            continue;
        };
        let multiplier = match parts.next() {
            Some("B") => 1_u64,
            Some("mB") | Some("MB") => 1024_u64 * 1024,
            _ => 1024_u64,
        };
        let bytes = val.saturating_mul(multiplier);

        match key.trim() {
            "MemTotal" => mem_total = Some(bytes),
            "MemFree" => mem_free = Some(bytes),
            "MemAvailable" => mem_available = Some(bytes),
            "Buffers" => buffers = Some(bytes),
            "Cached" => cached = Some(bytes),
            "SwapTotal" => swap_total = Some(bytes),
            "SwapFree" => swap_free = Some(bytes),
            _ => {}
        }
    }

    let ram = mem_total.filter(|&t| t > 0).and_then(|total| {
        let available = mem_available.or_else(|| {
            mem_free.map(|free| {
                free.saturating_add(buffers.unwrap_or(0))
                    .saturating_add(cached.unwrap_or(0))
            })
        })?;
        Some(build_memory_metrics(
            total.saturating_sub(available.min(total)),
            total,
        ))
    });

    let swap = swap_total.filter(|&t| t > 0).map(|total| {
        let free = swap_free.unwrap_or(total).min(total);
        build_memory_metrics(total.saturating_sub(free), total)
    });

    (ram, swap)
}

fn build_memory_metrics(used: u64, total: u64) -> MemoryMetrics {
    let used_bytes = used as f64;
    let total_bytes = total as f64;
    let usage_percent = if total_bytes > 0.0 {
        ((used_bytes / total_bytes) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    MemoryMetrics {
        used_bytes,
        total_bytes,
        usage_percent,
    }
}

fn collect_network(
    prev_sample: &mut Option<NetworkSample>,
    now: Instant,
) -> Option<NetworkMetrics> {
    let content = fs::read_to_string("/proc/net/dev").ok()?;
    let (rx_bytes, tx_bytes) = parse_proc_net_dev(&content)?;
    let metrics = compute_network_rates(*prev_sample, rx_bytes, tx_bytes, now);
    *prev_sample = Some(NetworkSample {
        rx_bytes,
        tx_bytes,
        at: now,
    });
    Some(metrics)
}

pub(crate) fn parse_proc_net_dev(content: &str) -> Option<(u64, u64)> {
    let mut total_rx = 0_u64;
    let mut total_tx = 0_u64;
    let mut iface_count = 0_u32;

    for line in content.lines() {
        let Some((iface, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface.trim();
        if iface.is_empty() || iface == "lo" {
            continue;
        }
        let mut fields = rest.split_whitespace();
        let Some(rx_raw) = fields.next() else {
            continue;
        };
        let Some(tx_raw) = fields.nth(7) else {
            continue;
        };
        let (Ok(rx), Ok(tx)) = (rx_raw.parse::<u64>(), tx_raw.parse::<u64>()) else {
            continue;
        };
        total_rx = total_rx.saturating_add(rx);
        total_tx = total_tx.saturating_add(tx);
        iface_count = iface_count.saturating_add(1);
    }

    (iface_count > 0).then_some((total_rx, total_tx))
}

pub(crate) fn compute_network_rates(
    prev: Option<NetworkSample>,
    rx_bytes: u64,
    tx_bytes: u64,
    now: Instant,
) -> NetworkMetrics {
    let Some(prev) = prev else {
        return NetworkMetrics {
            rx_bytes_per_sec: None,
            tx_bytes_per_sec: None,
        };
    };
    let elapsed = now
        .checked_duration_since(prev.at)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    if elapsed <= 0.0 {
        return NetworkMetrics {
            rx_bytes_per_sec: None,
            tx_bytes_per_sec: None,
        };
    }
    NetworkMetrics {
        rx_bytes_per_sec: Some(rx_bytes.saturating_sub(prev.rx_bytes) as f64 / elapsed),
        tx_bytes_per_sec: Some(tx_bytes.saturating_sub(prev.tx_bytes) as f64 / elapsed),
    }
}

fn collect_storage(prev_disk: &mut Option<DiskSample>, now: Instant) -> Option<StorageMetrics> {
    let stat = nix::sys::statvfs::statvfs("/").ok()?;
    let frsize = stat.fragment_size() as f64;
    let total_bytes = (stat.blocks() as f64) * frsize;
    let used_blocks = stat.blocks().saturating_sub(stat.blocks_free());
    let used_bytes = (used_blocks as f64) * frsize;
    let usage_percent = if total_bytes > 0.0 {
        ((used_bytes / total_bytes) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    let (read_bytes_per_sec, write_bytes_per_sec) = fs::read_to_string("/proc/diskstats")
        .ok()
        .and_then(|content| parse_proc_diskstats(&content, Some(Path::new("/sys/class/block"))))
        .map(|(read_sectors, write_sectors)| {
            let rates = compute_disk_rates(*prev_disk, read_sectors, write_sectors, now);
            *prev_disk = Some(DiskSample {
                read_sectors,
                write_sectors,
                at: now,
            });
            rates
        })
        .unwrap_or((None, None));

    Some(StorageMetrics {
        used_bytes,
        total_bytes,
        usage_percent,
        read_bytes_per_sec,
        write_bytes_per_sec,
    })
}

pub(crate) fn parse_proc_diskstats(
    content: &str,
    sys_block_root: Option<&Path>,
) -> Option<(u64, u64)> {
    let mut total_read_sectors = 0_u64;
    let mut total_write_sectors = 0_u64;
    let mut device_count = 0_u32;

    for line in content.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 {
            continue;
        }
        let dev = fields[2];
        if !is_whole_block_device(dev, sys_block_root) {
            continue;
        }
        let (Ok(read_sec), Ok(write_sec)) = (fields[5].parse::<u64>(), fields[9].parse::<u64>())
        else {
            continue;
        };
        total_read_sectors = total_read_sectors.saturating_add(read_sec);
        total_write_sectors = total_write_sectors.saturating_add(write_sec);
        device_count = device_count.saturating_add(1);
    }

    (device_count > 0).then_some((total_read_sectors, total_write_sectors))
}

fn is_whole_block_device(dev: &str, sys_block_root: Option<&Path>) -> bool {
    const EXCLUDED_PREFIXES: &[&str] = &["loop", "ram", "dm-", "zram", "sr", "fd", "md"];
    if dev.is_empty() || EXCLUDED_PREFIXES.iter().any(|p| dev.starts_with(p)) {
        return false;
    }

    if dev.starts_with("nvme") || dev.starts_with("mmcblk") || dev.starts_with("nbd") {
        if let Some((prefix, suffix)) = dev.rsplit_once('p')
            && !suffix.is_empty()
            && suffix.bytes().all(|b| b.is_ascii_digit())
            && prefix.as_bytes().last().is_some_and(u8::is_ascii_digit)
        {
            return false;
        }
        return true;
    }

    if dev.starts_with("sd")
        || dev.starts_with("vd")
        || dev.starts_with("xvd")
        || dev.starts_with("hd")
    {
        return !dev.as_bytes().last().is_some_and(u8::is_ascii_digit);
    }

    if let Some(root) = sys_block_root
        && root.join(dev).join("partition").exists()
    {
        return false;
    }

    true
}

pub(crate) fn compute_disk_rates(
    prev: Option<DiskSample>,
    read_sectors: u64,
    write_sectors: u64,
    now: Instant,
) -> (Option<f64>, Option<f64>) {
    let Some(prev) = prev else {
        return (None, None);
    };
    let elapsed = now
        .checked_duration_since(prev.at)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    if elapsed <= 0.0 {
        return (None, None);
    }
    let read_bps = (read_sectors.saturating_sub(prev.read_sectors) as f64 * 512.0) / elapsed;
    let write_bps = (write_sectors.saturating_sub(prev.write_sectors) as f64 * 512.0) / elapsed;
    (Some(read_bps), Some(write_bps))
}
