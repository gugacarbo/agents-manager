//! Multi-provider account aggregation, primary selection, and config persistence for tray icons.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use specta::Type;

#[cfg(unix)]
use agents_manager_claude_accounts::switcher::{SwitcherAccount, SwitcherStateView};

#[cfg(unix)]
use crate::{
    codex_accounts::{CodexAccount, CodexAccountStatus},
    meta_accounts::{MetaAccount, MetaAccountStatus},
    openrouter_accounts::OpenRouterAccount,
    platon_accounts::{PlatonAccount, PlatonAccountStatus},
    tray_icon::{TrayUsageSnapshot, format_tray_tooltip},
};

const TRAY_ICONS_CONFIG_FILE: &str = "tray-icons.json";

pub use crate::tray_palette::{
    ProviderGaugePalette, ProviderGaugeThresholds, gauge_thresholds_for, normalize_gauge_palettes,
    normalize_weekly_bottleneck_providers, palette_for_key, weekly_bottleneck_enabled,
};

/// Public tray icon configuration and runtime state exposed to the frontend via IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TrayIconState {
    /// User-pinned primary account key (e.g. `"codex:abc"`), or `None` for automatic active Claude.
    pub primary_account_key: Option<String>,
    /// Effective account key currently displayed in the primary tray icon.
    pub effective_primary_account_key: Option<String>,
    /// Whether extra tray icons are currently expanded in the system tray.
    pub extras_expanded: bool,
    /// Whether this platform can expand extra tray icons and has at least one extra account.
    pub can_expand_extras: bool,
    /// Whether system-monitor sensor icons are currently shown in the Linux tray.
    pub monitor_icons_expanded: bool,
    /// Whether the selected system-monitor metrics can be shown as native tray icons.
    pub can_expand_monitor_icons: bool,
}

/// Persisted tray icon preferences stored under `data_dir()/tray-icons.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedTrayIconsConfig {
    #[serde(default)]
    pub primary_account_key: Option<String>,
    #[serde(default)]
    pub favorite_account_keys: Vec<String>,
    #[serde(default)]
    pub extras_expanded: bool,
    /// Whether selected system-monitor sensors are shown as native tray icons on Linux.
    #[serde(default)]
    pub monitor_icons_expanded: bool,
    /// Enabled system-monitor metric keys shown when monitor tray icons are expanded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub monitor_metric_keys: Vec<String>,
    /// Custom per-provider gauge palettes synced from the frontend (`provider -> palette`).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub gauge_palettes: HashMap<String, ProviderGaugePalette>,
    /// Providers with weekly-bottleneck mode enabled, synced from the frontend.
    /// `None` (field absent) means the legacy default set applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly_bottleneck_providers: Option<Vec<String>>,
    /// Shared gauge thresholds (ring/fill × warning/critical) synced from the
    /// frontend. `None` (field absent) means the legacy defaults apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge_thresholds: Option<ProviderGaugeThresholds>,
}

/// Returns the on-disk path for persisted tray icon preferences.
pub(crate) fn tray_icons_config_path() -> Option<PathBuf> {
    crate::commands::data_dir()
        .ok()
        .map(|dir| dir.join(TRAY_ICONS_CONFIG_FILE))
}

/// Loads persisted tray icon preferences from `path`, returning defaults when absent or invalid.
pub(crate) fn load_tray_icons_config_from(path: &Path) -> PersistedTrayIconsConfig {
    let Ok(bytes) = std::fs::read(path) else {
        return PersistedTrayIconsConfig::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Atomically persists tray icon preferences to `path`.
pub(crate) fn save_tray_icons_config_to(
    path: &Path,
    config: &PersistedTrayIconsConfig,
) -> std::io::Result<()> {
    use std::io::Write;

    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("tray icons config path has no parent: {}", path.display()),
        )
    })?;
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let payload = serde_json::to_vec_pretty(config).map_err(std::io::Error::other)?;
    temp.write_all(&payload)?;
    temp.persist(path).map_err(|err| err.error)?;
    Ok(())
}

/// Normalizes an optional account key, trimming whitespace and rejecting empty values.
pub(crate) fn normalize_account_key(key: Option<String>) -> Option<String> {
    key.map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Normalizes a list of favorite account keys, preserving order while dropping blanks/duplicates.
pub(crate) fn normalize_favorite_keys(keys: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for key in keys {
        let trimmed = key.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_owned()) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

/// Restricts synchronized monitor metrics to the supported sensor identifiers.
pub(crate) fn normalize_monitor_metric_keys(keys: Vec<String>) -> Vec<String> {
    let supported = ["cpu", "ram", "swap", "gpu", "network", "storage", "power"];
    let mut seen = HashSet::new();
    keys.into_iter()
        .map(|key| key.trim().to_ascii_lowercase())
        .filter(|key| supported.contains(&key.as_str()) && seen.insert(key.clone()))
        .collect()
}

#[cfg(unix)]
mod provider_entries;
#[cfg(unix)]
pub(crate) use provider_entries::{
    codex_entries_from_accounts, meta_entries_from_accounts, openrouter_entries_from_accounts,
    platon_entries_from_accounts,
};

/// One normalized account entry eligible to render in a system tray icon.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq)]
pub struct TrayAccountEntry {
    /// Canonical account key (`"<provider>:<id>"`).
    pub key: String,
    /// Human-readable display label for the tray item title.
    pub label: String,
    /// Usage snapshot rendered by `tray_icon`.
    pub snapshot: TrayUsageSnapshot,
    /// Tooltip string shown on hover.
    pub tooltip: String,
}

/// Aggregated latest snapshots across all supported providers.
#[cfg(unix)]
#[derive(Debug, Clone, Default)]
pub struct MultiProviderTrayStore {
    pub claude: Option<SwitcherStateView>,
    pub codex: Vec<CodexAccount>,
    pub platon: Vec<PlatonAccount>,
    pub meta: Vec<MetaAccount>,
    pub openrouter: Vec<OpenRouterAccount>,
}

#[cfg(unix)]
impl MultiProviderTrayStore {
    /// Builds all current tray entries across every provider plus the active Claude account key.
    pub fn all_entries(
        &self,
        config: Option<&PersistedTrayIconsConfig>,
    ) -> (Option<String>, Vec<TrayAccountEntry>) {
        let mut entries = Vec::new();
        let active_claude_key = if let Some(state) = self.claude.as_ref() {
            let (active, claude_entries) = claude_entries_from_state(state, config);
            entries.extend(claude_entries);
            active
        } else {
            None
        };
        entries.extend(codex_entries_from_accounts(&self.codex, config));
        entries.extend(platon_entries_from_accounts(&self.platon));
        entries.extend(meta_entries_from_accounts(&self.meta, config));
        entries.extend(openrouter_entries_from_accounts(&self.openrouter));
        (active_claude_key, entries)
    }

    /// Resolves the entry rendered in the primary tray icon.
    pub fn resolve_primary(
        &self,
        pinned_key: Option<&str>,
        config: Option<&PersistedTrayIconsConfig>,
    ) -> Option<TrayAccountEntry> {
        let (active_claude_key, entries) = self.all_entries(config);
        if let Some(pinned) = pinned_key
            && let Some(found) = entries.iter().find(|entry| entry.key == pinned)
        {
            return Some(found.clone());
        }
        let active_key = active_claude_key?;
        entries.into_iter().find(|entry| entry.key == active_key)
    }

    /// Resolves the extra tray entries to show alongside the primary tray icon.
    pub fn resolve_extras(
        &self,
        effective_primary_key: Option<&str>,
        favorite_keys: &[String],
        config: Option<&PersistedTrayIconsConfig>,
    ) -> Vec<TrayAccountEntry> {
        let (_, entries) = self.all_entries(config);
        if favorite_keys.is_empty() {
            return entries
                .into_iter()
                .filter(|entry| {
                    entry.key.starts_with("claude:")
                        && Some(entry.key.as_str()) != effective_primary_key
                })
                .collect();
        }
        let by_key: HashMap<&str, &TrayAccountEntry> = entries
            .iter()
            .map(|entry| (entry.key.as_str(), entry))
            .collect();
        let mut out = Vec::new();
        for key in favorite_keys {
            if Some(key.as_str()) == effective_primary_key {
                continue;
            }
            if let Some(entry) = by_key.get(key.as_str()) {
                out.push((*entry).clone());
            }
        }
        out
    }
}

#[cfg(unix)]
fn find_active_claude(state: &SwitcherStateView) -> Option<&SwitcherAccount> {
    state.accounts.iter().find(|a| a.active).or_else(|| {
        state
            .active_account_id
            .as_deref()
            .and_then(|id| state.accounts.iter().find(|a| a.uuid == id))
    })
}

#[cfg(unix)]
fn claude_base_label(account: &SwitcherAccount) -> String {
    let display_name = account.display_name.trim();
    let email = account.email.trim();
    if !display_name.is_empty() {
        display_name.to_owned()
    } else if !email.is_empty() {
        email.to_owned()
    } else {
        account.uuid.clone()
    }
}

#[cfg(unix)]
fn claude_disambiguated_label(
    account: &SwitcherAccount,
    counts: &HashMap<String, usize>,
) -> String {
    let base = claude_base_label(account);
    let email = account.email.trim();
    if counts.get(&base).copied().unwrap_or(0) > 1 && !email.is_empty() && email != base {
        format!("{base} ({email})")
    } else {
        base
    }
}

#[cfg(unix)]
fn tooltip_for_entry(
    provider_label: Option<&str>,
    account_label: &str,
    snapshot: &TrayUsageSnapshot,
) -> String {
    match snapshot {
        TrayUsageSnapshot::Offline => match provider_label {
            Some(provider) => format!("Agents Manager — {provider} · {account_label}"),
            None => format!("Agents Manager — {account_label}"),
        },
        TrayUsageSnapshot::Active { .. } => format_tray_tooltip(snapshot),
    }
}

#[cfg(unix)]
pub(crate) fn claude_entries_from_state(
    state: &SwitcherStateView,
    config: Option<&PersistedTrayIconsConfig>,
) -> (Option<String>, Vec<TrayAccountEntry>) {
    let active_key = find_active_claude(state).map(|account| format!("claude:{}", account.uuid));
    let mut counts = HashMap::new();
    for account in &state.accounts {
        *counts.entry(claude_base_label(account)).or_insert(0) += 1;
    }
    let entries = state
        .accounts
        .iter()
        .map(|account| {
            let label = claude_disambiguated_label(account, &counts);
            let snapshot = match account.usage.as_ref() {
                Some(usage)
                    if account.problem.is_none()
                        && (usage.session.is_some() || usage.weekly.is_some()) =>
                {
                    TrayUsageSnapshot::claude_with_bottleneck(
                        label.clone(),
                        usage.session,
                        usage.weekly,
                        weekly_bottleneck_enabled(config, "claude"),
                    )
                }
                _ => TrayUsageSnapshot::Offline,
            };
            let tooltip = tooltip_for_entry(None, &label, &snapshot);
            TrayAccountEntry {
                key: format!("claude:{}", account.uuid),
                label,
                snapshot,
                tooltip,
            }
        })
        .collect();
    (active_key, entries)
}

/// Sanitizes an account key into a valid D-Bus StatusNotifierItem ID suffix.
#[cfg(target_os = "linux")]
pub(crate) fn sni_id_for_account_key(key: &str) -> String {
    let sanitized: String = key
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
                ch
            } else {
                '.'
            }
        })
        .collect();
    format!("dev.agentsmanager.app.account.{sanitized}")
}

/// Builds a stable StatusNotifierItem ID for a system-monitor metric.
#[cfg(target_os = "linux")]
pub(crate) fn sni_id_for_monitor_metric(metric: &str) -> String {
    format!("dev.agentsmanager.app.monitor.{metric}")
}

#[cfg(all(test, unix))]
#[path = "tray_accounts/tests.rs"]
mod test_suites;
