use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod linux_sensors;
pub mod storage;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod storage_tests;

#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

#[allow(unused_imports)]
pub use storage::{
    SystemMetricsHistoryPoint, SystemMetricsHistoryResponse, SystemMonitorStorage,
    SystemMonitorStorageInfo,
};

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CpuMetrics {
    pub usage_percent: Option<f64>,
    pub core_count: u32,
    pub load_avg_1m: Option<f64>,
    pub load_avg_5m: Option<f64>,
    pub load_avg_15m: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryMetrics {
    pub used_bytes: f64,
    pub total_bytes: f64,
    pub usage_percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GpuMetrics {
    pub name: Option<String>,
    pub usage_percent: Option<f64>,
    pub vram_used_bytes: Option<f64>,
    pub vram_total_bytes: Option<f64>,
    pub temperature_celsius: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetworkMetrics {
    pub rx_bytes_per_sec: Option<f64>,
    pub tx_bytes_per_sec: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StorageMetrics {
    pub used_bytes: f64,
    pub total_bytes: f64,
    pub usage_percent: f64,
    pub read_bytes_per_sec: Option<f64>,
    pub write_bytes_per_sec: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PowerSensorReading {
    pub label: String,
    pub watts: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PowerMetrics {
    pub total_watts: f64,
    pub sources: Vec<PowerSensorReading>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetricsSnapshot {
    pub cpu: Option<CpuMetrics>,
    pub ram: Option<MemoryMetrics>,
    pub swap: Option<MemoryMetrics>,
    pub gpu: Option<GpuMetrics>,
    pub network: Option<NetworkMetrics>,
    pub storage: Option<StorageMetrics>,
    pub power: Option<PowerMetrics>,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CpuTicksSample {
    pub(crate) total: u64,
    pub(crate) idle: u64,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct NetworkSample {
    pub(crate) rx_bytes: u64,
    pub(crate) tx_bytes: u64,
    pub(crate) at: std::time::Instant,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct DiskSample {
    pub(crate) read_sectors: u64,
    pub(crate) write_sectors: u64,
    pub(crate) at: std::time::Instant,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct RaplSample {
    pub(crate) energy_uj: u64,
    pub(crate) at: std::time::Instant,
}

#[derive(Debug, Default)]
pub(crate) struct SampleHistory {
    #[cfg(target_os = "linux")]
    pub(crate) cpu: Option<CpuTicksSample>,
    #[cfg(target_os = "linux")]
    pub(crate) network: Option<NetworkSample>,
    #[cfg(target_os = "linux")]
    pub(crate) disk: Option<DiskSample>,
    #[cfg(target_os = "linux")]
    pub(crate) rapl: std::collections::BTreeMap<String, RaplSample>,
}

#[derive(Debug, Default)]
pub struct SystemMonitorState {
    history: Mutex<SampleHistory>,
}

impl SystemMonitorState {
    /// Collects a point-in-time system telemetry snapshot, updating delta history.
    pub fn snapshot(&self) -> SystemMetricsSnapshot {
        #[cfg(target_os = "linux")]
        {
            let mut history = self
                .history
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            linux::collect_snapshot(&mut history, std::time::Instant::now())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = &self.history;
            SystemMetricsSnapshot::default()
        }
    }
}
