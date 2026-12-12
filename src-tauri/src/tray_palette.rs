//! Per-provider gauge palettes for tray icons: validated `#RRGGBB` tones,
//! normalization against the legacy defaults, and lookup by account key.

use std::collections::{HashMap, HashSet};

use crate::tray_accounts::PersistedTrayIconsConfig;

use serde::{Deserialize, Serialize};
use specta::Type;

/// Per-provider gauge palette (`#RRGGBB` per tone), mirroring the frontend
/// `ProviderGaugeColors` in `src/lib/hooks/quota-gauge-colors.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderGaugePalette {
    pub normal: String,
    pub warning: String,
    pub critical: String,
    pub offline: String,
}

impl ProviderGaugePalette {
    /// Legacy tray defaults (green ring / gold fill / orange / red).
    pub fn default_palette() -> Self {
        Self {
            normal: "#acdab5".to_owned(),
            warning: "#f97316".to_owned(),
            critical: "#ef4444".to_owned(),
            offline: "#eac17b".to_owned(),
        }
    }

    fn normalized_field(value: &str, fallback: &str) -> String {
        let v = value.trim();
        let valid =
            v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit());
        if valid {
            v.to_ascii_lowercase()
        } else {
            fallback.to_owned()
        }
    }

    /// Returns the palette with each field validated (`#RRGGBB`, else default).
    pub fn normalized(&self) -> Self {
        let d = Self::default_palette();
        Self {
            normal: Self::normalized_field(&self.normal, &d.normal),
            warning: Self::normalized_field(&self.warning, &d.warning),
            critical: Self::normalized_field(&self.critical, &d.critical),
            offline: Self::normalized_field(&self.offline, &d.offline),
        }
    }

    fn is_default(&self) -> bool {
        *self == Self::default_palette()
    }

    fn parse_hex(value: &str) -> (u8, u8, u8) {
        let v = value.trim();
        let parse = |i: usize| u8::from_str_radix(v.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
        (parse(1), parse(3), parse(5))
    }

    pub fn normal_rgb(&self) -> (u8, u8, u8) {
        Self::parse_hex(&self.normal)
    }
    pub fn warning_rgb(&self) -> (u8, u8, u8) {
        Self::parse_hex(&self.warning)
    }
    pub fn critical_rgb(&self) -> (u8, u8, u8) {
        Self::parse_hex(&self.critical)
    }
    pub fn offline_rgb(&self) -> (u8, u8, u8) {
        Self::parse_hex(&self.offline)
    }
}

const GAUGE_PROVIDER_IDS: &[&str] = &["claude", "codex", "platon", "meta", "openrouter"];

/// Normalizes synced gauge palettes: keeps known providers only, validates hex
/// fields, and drops entries equal to the defaults (legacy rendering applies).
pub fn normalize_gauge_palettes(
    palettes: HashMap<String, ProviderGaugePalette>,
) -> HashMap<String, ProviderGaugePalette> {
    let mut out = HashMap::new();
    for (provider, palette) in palettes {
        if !GAUGE_PROVIDER_IDS.contains(&provider.as_str()) {
            continue;
        }
        let normalized = palette.normalized();
        if !normalized.is_default() {
            out.insert(provider, normalized);
        }
    }
    out
}

/// Looks up the custom palette for an account key (`"<provider>:<id>"`).
pub fn palette_for_key<'a>(
    palettes: &'a HashMap<String, ProviderGaugePalette>,
    key: &str,
) -> Option<&'a ProviderGaugePalette> {
    let provider = key.split(':').next()?;
    palettes.get(provider)
}

/// Shared gauge thresholds synced from the frontend, mirroring
/// `QuotaGaugeThresholds` in `src/lib/hooks/quota-gauge-thresholds.ts`.
/// One set for every provider: the outer ring (short window) and the inner
/// fill (long window) each carry their own warning/critical levels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderGaugeThresholds {
    pub ring_warning_pct: f64,
    pub ring_critical_pct: f64,
    pub fill_warning_pct: f64,
    pub fill_critical_pct: f64,
}

impl Default for ProviderGaugeThresholds {
    fn default() -> Self {
        Self {
            ring_warning_pct: 75.0,
            ring_critical_pct: 75.0,
            fill_warning_pct: 75.0,
            fill_critical_pct: 90.0,
        }
    }
}

impl ProviderGaugeThresholds {
    /// Non-finite or out-of-order levels fall back per field to the defaults,
    /// then clamp to `1..=99` with warning at or below critical.
    pub fn normalized(&self) -> Self {
        let d = Self::default();
        let pair = |warning: f64, critical: f64, dw: f64, dc: f64| {
            let clamp = |value: f64, fallback: f64| {
                if value.is_finite() {
                    value.clamp(1.0, 99.0)
                } else {
                    fallback
                }
            };
            let critical = clamp(critical, dc);
            let warning = clamp(warning, dw).min(critical);
            (warning, critical)
        };
        let (ring_warning_pct, ring_critical_pct) = pair(
            self.ring_warning_pct,
            self.ring_critical_pct,
            d.ring_warning_pct,
            d.ring_critical_pct,
        );
        let (fill_warning_pct, fill_critical_pct) = pair(
            self.fill_warning_pct,
            self.fill_critical_pct,
            d.fill_warning_pct,
            d.fill_critical_pct,
        );
        Self {
            ring_warning_pct,
            ring_critical_pct,
            fill_warning_pct,
            fill_critical_pct,
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn to_quota_thresholds(
        self,
    ) -> agents_manager_claude_accounts::quota_icon::QuotaThresholds {
        let n = self.normalized();
        agents_manager_claude_accounts::quota_icon::QuotaThresholds {
            ring_warning_pct: n.ring_warning_pct,
            ring_critical_pct: n.ring_critical_pct,
            fill_warning_pct: n.fill_warning_pct,
            fill_critical_pct: n.fill_critical_pct,
        }
    }
}

/// Resolves the shared gauge thresholds for `provider` under a persisted
/// config (absent field = legacy defaults for every provider).
pub fn gauge_thresholds_for(
    config: Option<&PersistedTrayIconsConfig>,
    _provider: &str,
) -> agents_manager_claude_accounts::quota_icon::QuotaThresholds {
    match config.and_then(|c| c.gauge_thresholds.as_ref()) {
        Some(thresholds) => thresholds.to_quota_thresholds(),
        None => agents_manager_claude_accounts::quota_icon::QuotaThresholds::default(),
    }
}

/// Providers with a short+long (`5h` + `7d`) window pair that can opt into the
/// weekly-bottleneck gauge mode.
pub const WEEKLY_BOTTLENECK_PROVIDER_IDS: &[&str] = &["claude", "codex", "meta"];

/// Providers whose weekly-bottleneck mode is enabled when the user has not
/// customized the preference (matches the pre-toggle tray behavior).
pub fn default_weekly_bottleneck_providers() -> Vec<String> {
    WEEKLY_BOTTLENECK_PROVIDER_IDS
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Normalizes a synced weekly-bottleneck provider list: keeps known 5h+7d
/// providers only, preserving order without duplicates.
pub fn normalize_weekly_bottleneck_providers(providers: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for provider in providers {
        let trimmed = provider.trim();
        if WEEKLY_BOTTLENECK_PROVIDER_IDS.contains(&trimmed) && seen.insert(trimmed.to_owned()) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

/// Resolves whether weekly-bottleneck mode is enabled for `provider` under a
/// persisted config (absent field = defaults, mirroring the legacy behavior).
pub fn weekly_bottleneck_enabled(
    config: Option<&PersistedTrayIconsConfig>,
    provider: &str,
) -> bool {
    match config.map(|c| c.weekly_bottleneck_providers.as_deref()) {
        Some(Some(list)) => list.iter().any(|p| p == provider),
        _ => default_weekly_bottleneck_providers()
            .iter()
            .any(|p| p == provider),
    }
}
