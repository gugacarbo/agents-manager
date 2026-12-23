use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use agents_manager_core::host_command::HostCommandExt;

use super::{GpuMetrics, PowerMetrics, PowerSensorReading, RaplSample};

pub(crate) fn collect_gpu(drm_root: &Path) -> Option<GpuMetrics> {
    let drm = read_drm_gpu(drm_root);
    if drm.as_ref().is_some_and(|g| g.usage_percent.is_some()) {
        return drm;
    }
    if let Some(nvidia) = query_nvidia_smi() {
        return Some(nvidia);
    }
    drm
}

pub(crate) fn read_drm_gpu(drm_root: &Path) -> Option<GpuMetrics> {
    let mut fallback: Option<GpuMetrics> = None;

    for (entry_name, card_path) in sorted_dir_entries(drm_root) {
        if !entry_name.starts_with("card") || entry_name.contains('-') {
            continue;
        }
        let device_dir = card_path.join("device");
        if !device_dir.is_dir() {
            continue;
        }

        let usage_percent =
            read_trimmed_f64(&device_dir.join("gpu_busy_percent")).map(|v| v.clamp(0.0, 100.0));
        let vram_used_bytes = read_trimmed_f64(&device_dir.join("mem_info_vram_used"));
        let vram_total_bytes = read_trimmed_f64(&device_dir.join("mem_info_vram_total"));
        let (name, temperature_celsius) = read_gpu_hwmon(&device_dir.join("hwmon"));

        if usage_percent.is_none()
            && vram_used_bytes.is_none()
            && vram_total_bytes.is_none()
            && temperature_celsius.is_none()
        {
            continue;
        }

        let metrics = GpuMetrics {
            name,
            usage_percent,
            vram_used_bytes,
            vram_total_bytes,
            temperature_celsius,
        };

        if metrics.usage_percent.is_some() {
            return Some(metrics);
        }
        if fallback.is_none() {
            fallback = Some(metrics);
        }
    }

    fallback
}

fn read_gpu_hwmon(hwmon_root: &Path) -> (Option<String>, Option<f64>) {
    for (entry_name, hwmon_path) in sorted_dir_entries(hwmon_root) {
        if !entry_name.starts_with("hwmon") {
            continue;
        }
        let name = read_trimmed_string(&hwmon_path.join("name"));
        let temperature_celsius =
            read_trimmed_f64(&hwmon_path.join("temp1_input")).map(|mc| mc / 1000.0);
        if name.is_some() || temperature_celsius.is_some() {
            return (name, temperature_celsius);
        }
    }
    (None, None)
}

/// A wedged driver can leave `nvidia-smi` hanging forever.
const NVIDIA_SMI_TIMEOUT: Duration = Duration::from_secs(2);

/// Pause after a timeout before `nvidia-smi` is tried again.
const NVIDIA_SMI_RETRY_AFTER: Duration = Duration::from_secs(30);

static NVIDIA_SMI_PROBE: Probe = Probe::new();

/// Runs one external sensor command at a time. A command that hangs is not started again until
/// the killed process is gone and a pause has passed, so readings cannot pile up processes.
pub(crate) struct Probe(Mutex<ProbeState>);

struct ProbeState {
    reaper: Option<JoinHandle<()>>,
    retry_at: Option<Instant>,
}

impl Probe {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(ProbeState {
            reaper: None,
            retry_at: None,
        }))
    }

    /// Stdout of a successful run. Callers that overlap wait for each other.
    pub(crate) fn output(
        &self,
        command: Command,
        timeout: Duration,
        retry_after: Duration,
    ) -> Option<Vec<u8>> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let stuck = state.reaper.as_ref().is_some_and(|r| !r.is_finished());
        if stuck || state.retry_at.is_some_and(|at| Instant::now() < at) {
            return None;
        }
        match output_within(command, timeout) {
            Ok(output) => output,
            Err(reaper) => {
                state.reaper = Some(reaper);
                state.retry_at = Some(Instant::now() + retry_after);
                None
            }
        }
    }
}

fn query_nvidia_smi() -> Option<GpuMetrics> {
    let bin = find_executable_in_path("nvidia-smi")?;
    let mut command = Command::new(bin);
    command.host_env().args([
        "--query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu",
        "--format=csv,noheader,nounits",
    ]);
    let output = NVIDIA_SMI_PROBE.output(command, NVIDIA_SMI_TIMEOUT, NVIDIA_SMI_RETRY_AFTER)?;
    parse_nvidia_smi_output(&String::from_utf8_lossy(&output))
}

/// Stdout of a successful run, or `None` if it fails. A command that exceeds `timeout` is killed
/// and the error carries the thread that reaps it.
fn output_within(
    mut command: Command,
    timeout: Duration,
) -> Result<Option<Vec<u8>>, JoinHandle<()>> {
    let Ok(mut child) = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Ok(None);
    };
    let Some(mut stdout) = child.stdout.take() else {
        return Ok(None);
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Ok(None),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                // Reap in the background: a process stuck in the driver ignores the signal.
                return Err(std::thread::spawn(move || {
                    let _ = child.wait();
                }));
            }
        }
    }
    Ok(rx
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok())
}

fn find_executable_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if let Ok(meta) = fs::metadata(&candidate)
            && meta.is_file()
            && (meta.permissions().mode() & 0o111 != 0)
        {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn parse_nvidia_smi_output(output: &str) -> Option<GpuMetrics> {
    let line = output.lines().find(|l| !l.trim().is_empty())?;
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() < 5 {
        return None;
    }

    let parse_opt_f64 =
        |raw: &str| -> Option<f64> { raw.parse::<f64>().ok().filter(|v| v.is_finite()) };

    let name = (!parts[0].is_empty()
        && !parts[0].eq_ignore_ascii_case("[N/A]")
        && !parts[0].eq_ignore_ascii_case("[Not Supported]"))
    .then(|| parts[0].to_string());

    let usage_percent = parse_opt_f64(parts[1]).map(|v| v.clamp(0.0, 100.0));
    let mib_to_bytes = 1024.0 * 1024.0;
    let vram_used_bytes = parse_opt_f64(parts[2]).map(|v| v * mib_to_bytes);
    let vram_total_bytes = parse_opt_f64(parts[3]).map(|v| v * mib_to_bytes);
    let temperature_celsius = parse_opt_f64(parts[4]);

    if usage_percent.is_none()
        && vram_used_bytes.is_none()
        && vram_total_bytes.is_none()
        && temperature_celsius.is_none()
    {
        return None;
    }

    Some(GpuMetrics {
        name,
        usage_percent,
        vram_used_bytes,
        vram_total_bytes,
        temperature_celsius,
    })
}

#[derive(Clone, Copy)]
pub(crate) struct PowerRoots<'a> {
    pub(crate) power_supply: &'a Path,
    pub(crate) powercap: &'a Path,
    pub(crate) hwmon: &'a Path,
}

pub(crate) fn collect_power(
    roots: PowerRoots<'_>,
    rapl_history: &mut BTreeMap<String, RaplSample>,
    now: Instant,
) -> Option<PowerMetrics> {
    let battery_sources = read_battery_power_sources(roots.power_supply);
    if !battery_sources.is_empty() {
        let total_watts = battery_sources.iter().map(|s| s.watts).sum();
        return Some(PowerMetrics {
            total_watts,
            sources: battery_sources,
        });
    }

    let mut sources = read_rapl_power_sources(roots.powercap, rapl_history, now);
    sources.extend(read_hwmon_power_sources(roots.hwmon));

    if sources.is_empty() {
        return None;
    }

    let total_watts = sources.iter().map(|s| s.watts).sum();
    Some(PowerMetrics {
        total_watts,
        sources,
    })
}

fn read_battery_power_sources(power_supply_root: &Path) -> Vec<PowerSensorReading> {
    let mut sources = Vec::new();
    for (entry_name, bat_path) in sorted_dir_entries(power_supply_root) {
        if !entry_name.starts_with("BAT") {
            continue;
        }
        let status = read_trimmed_string(&bat_path.join("status"));
        if status.as_deref() == Some("Charging") {
            continue;
        }
        let watts = read_trimmed_f64(&bat_path.join("power_now"))
            .map(|uw| uw.abs() / 1_000_000.0)
            .or_else(|| {
                let current_ua = read_trimmed_f64(&bat_path.join("current_now"))?;
                let voltage_uv = read_trimmed_f64(&bat_path.join("voltage_now"))?;
                Some((current_ua.abs() * voltage_uv.abs()) / 1_000_000_000_000.0)
            });

        if let Some(watts) = watts
            && watts.is_finite()
            && watts > 0.0
        {
            sources.push(PowerSensorReading {
                label: entry_name,
                watts,
            });
        }
    }
    sources
}

fn read_rapl_power_sources(
    powercap_root: &Path,
    rapl_history: &mut BTreeMap<String, RaplSample>,
    now: Instant,
) -> Vec<PowerSensorReading> {
    let mut sources = Vec::new();
    for (entry_name, zone_path) in sorted_dir_entries(powercap_root) {
        if !entry_name.starts_with("intel-rapl:") || entry_name.matches(':').count() != 1 {
            continue;
        }
        let Some(energy_uj) = read_trimmed_u64(&zone_path.join("energy_uj")) else {
            continue;
        };
        let max_range_uj = read_trimmed_u64(&zone_path.join("max_energy_range_uj"));
        let label =
            read_trimmed_string(&zone_path.join("name")).unwrap_or_else(|| entry_name.clone());

        if let Some(prev) = rapl_history.get(&entry_name).copied() {
            let elapsed = now
                .checked_duration_since(prev.at)
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0);
            if elapsed > 0.0 {
                let delta_uj = if energy_uj >= prev.energy_uj {
                    energy_uj - prev.energy_uj
                } else if let Some(max_uj) = max_range_uj {
                    max_uj
                        .saturating_sub(prev.energy_uj)
                        .saturating_add(energy_uj)
                } else {
                    0
                };
                let watts = (delta_uj as f64) / elapsed / 1_000_000.0;
                if watts.is_finite() && watts > 0.0 {
                    sources.push(PowerSensorReading { label, watts });
                }
            }
        }

        rapl_history.insert(entry_name, RaplSample { energy_uj, at: now });
    }
    sources
}

fn read_hwmon_power_sources(hwmon_root: &Path) -> Vec<PowerSensorReading> {
    let mut sources = Vec::new();
    for (entry_name, hwmon_path) in sorted_dir_entries(hwmon_root) {
        if !entry_name.starts_with("hwmon") {
            continue;
        }
        let hwmon_name =
            read_trimmed_string(&hwmon_path.join("name")).unwrap_or_else(|| entry_name.clone());

        let mut indices = BTreeSet::new();
        for (file_name, _) in sorted_dir_entries(&hwmon_path) {
            if let Some(rest) = file_name.strip_prefix("power")
                && let Some((idx_str, kind)) = rest.split_once('_')
                && (kind == "average" || kind == "input")
                && let Ok(idx) = idx_str.parse::<u32>()
            {
                indices.insert(idx);
            }
        }

        let multi = indices.len() > 1;
        for idx in indices {
            let watts = read_trimmed_f64(&hwmon_path.join(format!("power{idx}_average")))
                .or_else(|| read_trimmed_f64(&hwmon_path.join(format!("power{idx}_input"))))
                .map(|uw| uw / 1_000_000.0);

            if let Some(watts) = watts
                && watts.is_finite()
                && watts > 0.0
            {
                let sensor_label =
                    read_trimmed_string(&hwmon_path.join(format!("power{idx}_label")));
                let label = match sensor_label {
                    Some(sensor) => format!("{hwmon_name} ({sensor})"),
                    None if multi || idx != 1 => format!("{hwmon_name} power{idx}"),
                    None => hwmon_name.clone(),
                };
                sources.push(PowerSensorReading { label, watts });
            }
        }
    }
    sources
}

fn sorted_dir_entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<(String, PathBuf)> = read_dir
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some((name, entry.path()))
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries
}

fn read_trimmed_string(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn read_trimmed_f64(path: &Path) -> Option<f64> {
    read_trimmed_string(path)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

fn read_trimmed_u64(path: &Path) -> Option<u64> {
    read_trimmed_string(path)?.parse::<u64>().ok()
}
