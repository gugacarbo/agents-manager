use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, Instant};

use tempfile::tempdir;

use super::linux::{
    compute_cpu_usage, compute_disk_rates, compute_network_rates, parse_loadavg, parse_meminfo,
    parse_proc_diskstats, parse_proc_net_dev, parse_proc_stat,
};
use super::linux_sensors::{PowerRoots, collect_power, parse_nvidia_smi_output, read_drm_gpu};
use super::{DiskSample, NetworkSample, SystemMonitorState};

fn approx_eq(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

#[test]
fn proc_stat_first_sample_is_none_and_delta_computes_clamped_usage() {
    let first_raw = "\
cpu  1000 100 300 8000 500 50 50 0 0 0
cpu0 500 50 150 4000 250 25 25 0 0 0
cpu1 500 50 150 4000 250 25 25 0 0 0
intr 12345
";
    let (s1, cores) = parse_proc_stat(first_raw).expect("parse first /proc/stat");
    assert_eq!(cores, Some(2));
    assert_eq!(s1.total, 10_000);
    assert_eq!(s1.idle, 8_500);
    assert_eq!(compute_cpu_usage(None, s1), None);

    let second_raw = "\
cpu  1250 100 350 8200 550 50 50 0 0 0
cpu0 625 50 175 4100 275 25 25 0 0 0
cpu1 625 50 175 4100 275 25 25 0 0 0
";
    let (s2, _) = parse_proc_stat(second_raw).expect("parse second /proc/stat");
    // delta_total = 10_550 - 10_000 = 550; delta_idle = 8_750 - 8_500 = 250; busy = 300
    let usage = compute_cpu_usage(Some(s1), s2).expect("delta usage");
    assert!(approx_eq(usage, (300.0 / 550.0) * 100.0, 1e-6));

    // Identical sample produces None (no division by zero)
    assert_eq!(compute_cpu_usage(Some(s2), s2), None);
}

#[test]
fn loadavg_parses_three_floats() {
    let (l1, l5, l15) = parse_loadavg("0.42 1.15 2.03 2/512 9876\n");
    assert_eq!(l1, Some(0.42));
    assert_eq!(l5, Some(1.15));
    assert_eq!(l15, Some(2.03));

    assert_eq!(parse_loadavg("bad"), (None, None, None));
}

#[test]
fn meminfo_parses_ram_and_handles_zero_and_nonzero_swap() {
    let with_swap = "\
MemTotal:       16000000 kB
MemFree:         2000000 kB
MemAvailable:    6000000 kB
SwapTotal:       4000000 kB
SwapFree:        3000000 kB
";
    let (ram, swap) = parse_meminfo(with_swap);
    let ram = ram.expect("ram metrics");
    assert_eq!(ram.total_bytes, 16_000_000.0 * 1024.0);
    assert_eq!(ram.used_bytes, 10_000_000.0 * 1024.0);
    assert!(approx_eq(ram.usage_percent, 62.5, 1e-6));

    let swap = swap.expect("swap metrics");
    assert_eq!(swap.total_bytes, 4_000_000.0 * 1024.0);
    assert_eq!(swap.used_bytes, 1_000_000.0 * 1024.0);
    assert!(approx_eq(swap.usage_percent, 25.0, 1e-6));

    let without_swap = "\
MemTotal:       16000000 kB
MemAvailable:    8000000 kB
SwapTotal:             0 kB
SwapFree:              0 kB
";
    let (ram2, swap2) = parse_meminfo(without_swap);
    assert!(ram2.is_some());
    assert_eq!(swap2, None);
}

#[test]
fn proc_net_dev_excludes_loopback_and_computes_delta_rates() {
    let sample1 = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 9999999   1000    0    0    0     0          0         0  9999999   1000    0    0    0     0       0          0
  eth0: 1000000   1000    0    0    0     0          0         0   500000    500    0    0    0     0       0          0
 wlan0:2000000    2000    0    0    0     0          0         0   250000    250    0    0    0     0       0          0
";
    let (rx1, tx1) = parse_proc_net_dev(sample1).expect("net parse 1");
    assert_eq!(rx1, 3_000_000);
    assert_eq!(tx1, 750_000);

    let t0 = Instant::now();
    let first = compute_network_rates(None, rx1, tx1, t0);
    assert_eq!(first.rx_bytes_per_sec, None);
    assert_eq!(first.tx_bytes_per_sec, None);

    let t1 = t0 + Duration::from_secs(2);
    let second = compute_network_rates(
        Some(NetworkSample {
            rx_bytes: rx1,
            tx_bytes: tx1,
            at: t0,
        }),
        rx1 + 4_000,
        tx1 + 1_000,
        t1,
    );
    assert_eq!(second.rx_bytes_per_sec, Some(2_000.0));
    assert_eq!(second.tx_bytes_per_sec, Some(500.0));

    let only_lo = "\
Inter-|   Receive | Transmit
    lo: 100 1 0 0 0 0 0 0 100 1 0 0 0 0 0 0
";
    assert_eq!(parse_proc_net_dev(only_lo), None);
}

#[test]
fn proc_diskstats_filters_partitions_and_virtual_devices_and_computes_delta() {
    let diskstats = "\
   7       0 loop0 10 0 1000 0 0 0 0 0 0 0 0
   1       0 ram0 10 0 1000 0 0 0 0 0 0 0 0
 253       0 dm-0 10 0 1000 0 10 0 1000 0 0 0 0
   8       0 sda 100 0 2000 10 50 0 1000 5 0 10 15
   8       1 sda1 100 0 2000 10 50 0 1000 5 0 10 15
 259       0 nvme0n1 200 0 4000 20 100 0 3000 10 0 20 30
 259       1 nvme0n1p1 200 0 4000 20 100 0 3000 10 0 20 30
 179       0 mmcblk0 10 0 500 1 5 0 250 1 0 2 2
 179       1 mmcblk0p1 10 0 500 1 5 0 250 1 0 2 2
";
    let (read_sec, write_sec) = parse_proc_diskstats(diskstats, None).expect("diskstats parse");
    // Only sda (2000, 1000) + nvme0n1 (4000, 3000) + mmcblk0 (500, 250)
    assert_eq!(read_sec, 6_500);
    assert_eq!(write_sec, 4_250);

    let t0 = Instant::now();
    assert_eq!(
        compute_disk_rates(None, read_sec, write_sec, t0),
        (None, None)
    );

    let t1 = t0 + Duration::from_secs(2);
    let (r_bps, w_bps) = compute_disk_rates(
        Some(DiskSample {
            read_sectors: read_sec,
            write_sectors: write_sec,
            at: t0,
        }),
        read_sec + 100,
        write_sec + 50,
        t1,
    );
    // 100 * 512 / 2 = 25_600; 50 * 512 / 2 = 12_800
    assert_eq!(r_bps, Some(25_600.0));
    assert_eq!(w_bps, Some(12_800.0));
}

#[test]
fn power_reads_hwmon_and_rapl_when_no_discharging_battery_exists() {
    let dir = tempdir().expect("tempdir");
    let power_supply = dir.path().join("power_supply");
    let powercap = dir.path().join("powercap");
    let hwmon = dir.path().join("hwmon");
    fs::create_dir_all(&power_supply).unwrap();
    fs::create_dir_all(powercap.join("intel-rapl:0")).unwrap();
    fs::create_dir_all(powercap.join("intel-rapl:0:0")).unwrap();
    fs::create_dir_all(hwmon.join("hwmon2")).unwrap();

    // Charging battery should not suppress hwmon/rapl
    fs::create_dir_all(power_supply.join("BAT0")).unwrap();
    fs::write(power_supply.join("BAT0/status"), "Charging\n").unwrap();
    fs::write(power_supply.join("BAT0/power_now"), "25000000\n").unwrap();

    // RAPL package-0 + subdomain (subdomain must be ignored)
    fs::write(powercap.join("intel-rapl:0/name"), "package-0\n").unwrap();
    fs::write(powercap.join("intel-rapl:0/energy_uj"), "100000000\n").unwrap();
    fs::write(
        powercap.join("intel-rapl:0/max_energy_range_uj"),
        "262143328850\n",
    )
    .unwrap();
    fs::write(powercap.join("intel-rapl:0:0/name"), "core\n").unwrap();
    fs::write(powercap.join("intel-rapl:0:0/energy_uj"), "50000000\n").unwrap();

    // hwmon2: amdgpu with both power1_average and power1_input (average wins, no double count)
    fs::write(hwmon.join("hwmon2/name"), "amdgpu\n").unwrap();
    fs::write(hwmon.join("hwmon2/power1_label"), "PPT\n").unwrap();
    fs::write(hwmon.join("hwmon2/power1_average"), "18500000\n").unwrap();
    fs::write(hwmon.join("hwmon2/power1_input"), "20000000\n").unwrap();

    let roots = PowerRoots {
        power_supply: &power_supply,
        powercap: &powercap,
        hwmon: &hwmon,
    };
    let mut rapl_history = BTreeMap::new();
    let t0 = Instant::now();

    // First sample: RAPL has no delta yet, only hwmon reports
    let p1 = collect_power(roots, &mut rapl_history, t0).expect("first power");
    assert_eq!(p1.sources.len(), 1);
    assert_eq!(p1.sources[0].label, "amdgpu (PPT)");
    assert!(approx_eq(p1.total_watts, 18.5, 1e-6));

    // Second sample after 2s: +30_000_000 uJ => 15.0 W from package-0
    fs::write(powercap.join("intel-rapl:0/energy_uj"), "130000000\n").unwrap();
    let p2 =
        collect_power(roots, &mut rapl_history, t0 + Duration::from_secs(2)).expect("second power");
    assert_eq!(p2.sources.len(), 2);
    assert_eq!(p2.sources[0].label, "package-0");
    assert!(approx_eq(p2.sources[0].watts, 15.0, 1e-6));
    assert_eq!(p2.sources[1].label, "amdgpu (PPT)");
    assert!(approx_eq(p2.total_watts, 33.5, 1e-6));
}

#[test]
fn power_uses_discharging_battery_without_double_counting_hwmon() {
    let dir = tempdir().expect("tempdir");
    let power_supply = dir.path().join("power_supply");
    let powercap = dir.path().join("powercap");
    let hwmon = dir.path().join("hwmon");
    fs::create_dir_all(power_supply.join("BAT0")).unwrap();
    fs::create_dir_all(&powercap).unwrap();
    fs::create_dir_all(hwmon.join("hwmon0")).unwrap();

    fs::write(power_supply.join("BAT0/status"), "Discharging\n").unwrap();
    fs::write(power_supply.join("BAT0/current_now"), "1500000\n").unwrap();
    fs::write(power_supply.join("BAT0/voltage_now"), "12000000\n").unwrap();

    fs::write(hwmon.join("hwmon0/name"), "amdgpu\n").unwrap();
    fs::write(hwmon.join("hwmon0/power1_input"), "8000000\n").unwrap();

    let roots = PowerRoots {
        power_supply: &power_supply,
        powercap: &powercap,
        hwmon: &hwmon,
    };
    let mut rapl_history = BTreeMap::new();
    let power = collect_power(roots, &mut rapl_history, Instant::now()).expect("battery power");
    assert_eq!(power.sources.len(), 1);
    assert_eq!(power.sources[0].label, "BAT0");
    assert!(approx_eq(power.total_watts, 18.0, 1e-6));
}

#[test]
fn power_returns_none_when_no_sensors_exist() {
    let dir = tempdir().expect("tempdir");
    let roots = PowerRoots {
        power_supply: &dir.path().join("missing_ps"),
        powercap: &dir.path().join("missing_pc"),
        hwmon: &dir.path().join("missing_hw"),
    };
    let mut rapl_history = BTreeMap::new();
    assert_eq!(
        collect_power(roots, &mut rapl_history, Instant::now()),
        None
    );
}

#[test]
fn drm_gpu_and_nvidia_smi_parsing() {
    let dir = tempdir().expect("tempdir");
    let drm = dir.path().join("drm");
    fs::create_dir_all(drm.join("card1-DP-1/device")).unwrap();
    fs::create_dir_all(drm.join("card1/device/hwmon/hwmon2")).unwrap();
    fs::write(drm.join("card1/device/gpu_busy_percent"), "47\n").unwrap();
    fs::write(drm.join("card1/device/mem_info_vram_used"), "2147483648\n").unwrap();
    fs::write(drm.join("card1/device/mem_info_vram_total"), "8589934592\n").unwrap();
    fs::write(drm.join("card1/device/hwmon/hwmon2/name"), "amdgpu\n").unwrap();
    fs::write(drm.join("card1/device/hwmon/hwmon2/temp1_input"), "54300\n").unwrap();

    let gpu = read_drm_gpu(&drm).expect("drm gpu");
    assert_eq!(gpu.name.as_deref(), Some("amdgpu"));
    assert_eq!(gpu.usage_percent, Some(47.0));
    assert_eq!(gpu.vram_used_bytes, Some(2_147_483_648.0));
    assert_eq!(gpu.vram_total_bytes, Some(8_589_934_592.0));
    assert_eq!(gpu.temperature_celsius, Some(54.3));

    assert_eq!(read_drm_gpu(&dir.path().join("missing_drm")), None);

    let nv = parse_nvidia_smi_output("NVIDIA GeForce RTX 4090, 35, 2048, 24576, 51\n")
        .expect("nvidia smi");
    assert_eq!(nv.name.as_deref(), Some("NVIDIA GeForce RTX 4090"));
    assert_eq!(nv.usage_percent, Some(35.0));
    assert_eq!(nv.vram_used_bytes, Some(2048.0 * 1024.0 * 1024.0));
    assert_eq!(nv.vram_total_bytes, Some(24576.0 * 1024.0 * 1024.0));
    assert_eq!(nv.temperature_celsius, Some(51.0));
}

#[test]
fn live_state_snapshot_collects_without_panicking() {
    let state = SystemMonitorState::default();
    let first = state.snapshot();
    assert!(first.cpu.is_some());
    assert_eq!(first.cpu.as_ref().and_then(|c| c.usage_percent), None);
    assert!(first.ram.is_some());
    assert!(first.storage.is_some());

    let second = state.snapshot();
    assert!(second.cpu.is_some());
}
