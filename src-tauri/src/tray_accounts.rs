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

#[cfg(unix)]
fn format_duration_mins(minutes: Option<u64>, fallback: &str) -> String {
    match minutes {
        Some(m) if m >= 1 && m.is_multiple_of(1440) => format!("{}d", m / 1440),
        Some(m) if m >= 1 && m.is_multiple_of(60) => format!("{}h", m / 60),
        Some(m) if m >= 1 => format!("{m}m"),
        _ => fallback.to_owned(),
    }
}

#[cfg(unix)]
pub(crate) fn codex_entries_from_accounts(
    accounts: &[CodexAccount],
    config: Option<&PersistedTrayIconsConfig>,
) -> Vec<TrayAccountEntry> {
    accounts
        .iter()
        .map(|account| {
            let label = account
                .email
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or("Codex account")
                .to_owned();
            let mut windows: Vec<(String, f64, Option<u64>)> = Vec::new();
            if let Some(quota) = account.quota.as_ref() {
                for group in &quota.groups {
                    let fallback = group
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .unwrap_or("Quota");
                    for win in [&group.primary, &group.secondary].into_iter().flatten() {
                        windows.push((
                            format_duration_mins(win.window_duration_mins, fallback),
                            f64::from(win.used_percent),
                            win.window_duration_mins,
                        ));
                    }
                }
            }
            let has_problem =
                account.status != CodexAccountStatus::Ready || account.error.is_some();
            let snapshot = if !has_problem
                && let Some((primary_label, primary_pct, primary_mins)) = windows.first().cloned()
            {
                let (secondary_label, secondary_pct, apply_bottleneck) =
                    if let Some((sec_label, sec_pct, sec_mins)) = windows.get(1).cloned() {
                        let is_short_and_long = match (primary_mins, sec_mins) {
                            (Some(short), Some(long)) => short < long,
                            _ => false,
                        };
                        (
                            Some(sec_label),
                            Some(sec_pct),
                            is_short_and_long && weekly_bottleneck_enabled(config, "codex"),
                        )
                    } else {
                        (None, None, false)
                    };
                TrayUsageSnapshot::provider(
                    "Codex",
                    label.clone(),
                    primary_label,
                    Some(primary_pct),
                    secondary_label,
                    secondary_pct,
                    apply_bottleneck,
                )
            } else {
                TrayUsageSnapshot::Offline
            };
            let tooltip = tooltip_for_entry(Some("Codex"), &label, &snapshot);
            TrayAccountEntry {
                key: format!("codex:{}", account.id),
                label: format!("Codex · {label}"),
                snapshot,
                tooltip,
            }
        })
        .collect()
}

#[cfg(unix)]
pub(crate) fn platon_entries_from_accounts(accounts: &[PlatonAccount]) -> Vec<TrayAccountEntry> {
    accounts
        .iter()
        .map(|account| {
            let label = account
                .key_alias
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .or_else(|| {
                    let trimmed = account.name.trim();
                    (!trimmed.is_empty()).then_some(trimmed)
                })
                .unwrap_or("Platon account")
                .to_owned();

            let mut windows: Vec<(String, f64)> = Vec::new();
            if let Some(usage) = account.usage.as_ref() {
                if let Some(pools) = usage.pools.as_ref() {
                    for entry in &pools.auto {
                        if let Some(pct) = entry.pct {
                            let dur = entry.duration.as_deref().unwrap_or("").trim();
                            let win_label = if dur.is_empty() {
                                "Auto".to_owned()
                            } else {
                                format!("Auto {dur}")
                            };
                            windows.push((win_label, pct));
                        }
                    }
                    for entry in &pools.nomeados {
                        if let Some(pct) = entry.pct {
                            let dur = entry.duration.as_deref().unwrap_or("").trim();
                            let win_label = if dur.is_empty() {
                                "Named".to_owned()
                            } else {
                                format!("Named {dur}")
                            };
                            windows.push((win_label, pct));
                        }
                    }
                } else if !usage.windows.is_empty() {
                    for win in &usage.windows {
                        if let Some(pct) = win.pct {
                            let dur = win
                                .duration
                                .as_deref()
                                .map(str::trim)
                                .filter(|v| !v.is_empty())
                                .unwrap_or("Quota");
                            windows.push((dur.to_owned(), pct));
                        }
                    }
                } else if let Some(payg) = usage.payg.as_ref()
                    && let Some(max_budget) = payg.max_budget
                    && max_budget > 0.0
                {
                    let spent = payg
                        .spent
                        .or_else(|| payg.restante.map(|rem| (max_budget - rem).max(0.0)));
                    if let Some(spent) = spent {
                        let pct = ((spent / max_budget) * 100.0).clamp(0.0, 100.0);
                        windows.push(("Budget".to_owned(), pct));
                    }
                }
            }

            let has_problem = account.status != PlatonAccountStatus::Ready
                || account.error.is_some()
                || account.usage.as_ref().and_then(|usage| usage.blocked) == Some(true);
            let snapshot = if !has_problem
                && let Some((primary_label, primary_pct)) = windows.first().cloned()
            {
                let (secondary_label, secondary_pct) =
                    if let Some((sec_label, sec_pct)) = windows.get(1).cloned() {
                        (Some(sec_label), Some(sec_pct))
                    } else {
                        (None, None)
                    };
                TrayUsageSnapshot::provider(
                    "Platon",
                    label.clone(),
                    primary_label,
                    Some(primary_pct),
                    secondary_label,
                    secondary_pct,
                    false,
                )
            } else {
                TrayUsageSnapshot::Offline
            };
            let tooltip = tooltip_for_entry(Some("Platon"), &label, &snapshot);
            TrayAccountEntry {
                key: format!("platon:{}", account.id),
                label: format!("Platon · {label}"),
                snapshot,
                tooltip,
            }
        })
        .collect()
}

#[cfg(unix)]
pub(crate) fn meta_entries_from_accounts(
    accounts: &[MetaAccount],
    config: Option<&PersistedTrayIconsConfig>,
) -> Vec<TrayAccountEntry> {
    accounts
        .iter()
        .map(|account| {
            let label = {
                let trimmed = account.name.trim();
                if !trimmed.is_empty() {
                    trimmed.to_owned()
                } else if let Some(email) = account
                    .email
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    email.to_owned()
                } else {
                    "Meta account".to_owned()
                }
            };
            let five_hour = account
                .usage
                .as_ref()
                .and_then(|u| u.five_hour.as_ref())
                .and_then(|w| w.used_percent);
            let weekly = account
                .usage
                .as_ref()
                .and_then(|u| u.weekly.as_ref())
                .and_then(|w| w.used_percent);
            let has_problem = account.status != MetaAccountStatus::Ready
                || account.error.is_some()
                || account.stale;
            let snapshot = if !has_problem && (five_hour.is_some() || weekly.is_some()) {
                TrayUsageSnapshot::provider(
                    "Meta",
                    label.clone(),
                    "5h",
                    five_hour,
                    Some("7d".to_owned()),
                    weekly,
                    weekly_bottleneck_enabled(config, "meta"),
                )
            } else {
                TrayUsageSnapshot::Offline
            };
            let tooltip = tooltip_for_entry(Some("Meta"), &label, &snapshot);
            TrayAccountEntry {
                key: format!("meta:{}", account.id),
                label: format!("Meta · {label}"),
                snapshot,
                tooltip,
            }
        })
        .collect()
}

#[cfg(unix)]
pub(crate) fn openrouter_entries_from_accounts(
    accounts: &[OpenRouterAccount],
) -> Vec<TrayAccountEntry> {
    accounts
        .iter()
        .map(|account| {
            let label = {
                let trimmed = account.name.trim();
                if !trimmed.is_empty() {
                    trimmed.to_owned()
                } else {
                    "OpenRouter".to_owned()
                }
            };
            let snapshot = if account.error.is_none()
                && let Some(usage) = account.usage.as_ref()
                && let Some(limit) = usage.limit_usd
                && limit.is_finite()
                && limit > 0.0
            {
                let used = usage
                    .remaining_usd
                    .filter(|v| v.is_finite())
                    .map_or(usage.monthly_usd, |rem| (limit - rem).max(0.0));
                let pct = ((used / limit) * 100.0).clamp(0.0, 100.0);
                let primary_label = match usage
                    .limit_reset
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                {
                    Some(reset) => format!("Limit ({reset})"),
                    None => "Limit".to_owned(),
                };
                TrayUsageSnapshot::provider(
                    "OpenRouter",
                    label.clone(),
                    primary_label,
                    Some(pct),
                    None,
                    None,
                    false,
                )
            } else {
                TrayUsageSnapshot::Offline
            };
            let tooltip = tooltip_for_entry(Some("OpenRouter"), &label, &snapshot);
            TrayAccountEntry {
                key: format!("openrouter:{}", account.id),
                label: format!("OpenRouter · {label}"),
                snapshot,
                tooltip,
            }
        })
        .collect()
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
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::{
        codex_accounts::{
            CodexAccountStatus, CodexQuotaGroup, CodexQuotaSnapshot, CodexQuotaWindow,
        },
        meta_accounts::{
            MetaAccountStatus, MetaCredentialSource, MetaQuotaWindow, MetaUsageSnapshot,
        },
        openrouter_accounts::{OpenRouterCredentialSource, OpenRouterUsage},
        platon_accounts::{
            PlatonAccountStatus, PlatonCredentialSource, PlatonPoolEntry, PlatonPools,
            PlatonUsageSnapshot,
        },
    };
    use agents_manager_claude_accounts::switcher::{AccountUsage, SwitcherAccount};

    fn sample_claude(uuid: &str, name: &str, active: bool) -> SwitcherAccount {
        SwitcherAccount {
            uuid: uuid.to_owned(),
            org_uuid: "org-1".to_owned(),
            display_name: name.to_owned(),
            email: format!("{uuid}@example.com"),
            plan: "pro".to_owned(),
            active,
            usage: Some(AccountUsage {
                session: Some(33.0),
                session_reset: None,
                weekly: Some(99.0),
                weekly_reset: None,
                checked_at: "2026-12-10T12:00:00Z".to_owned(),
            }),
            problem: None,
            quota_icon: agents_manager_claude_accounts::quota_icon::QuotaIconPlan::offline(),
        }
    }

    fn sample_codex(id: &str, email: &str) -> CodexAccount {
        CodexAccount {
            id: id.to_owned(),
            email: Some(email.to_owned()),
            plan: Some("plus".to_owned()),
            status: CodexAccountStatus::Ready,
            quota: Some(CodexQuotaSnapshot {
                fetched_at: "2026-12-10T12:00:00Z".to_owned(),
                groups: vec![CodexQuotaGroup {
                    id: "default".to_owned(),
                    name: Some("Codex".to_owned()),
                    primary: Some(CodexQuotaWindow {
                        used_percent: 25,
                        window_duration_mins: Some(300),
                        resets_at: None,
                    }),
                    secondary: Some(CodexQuotaWindow {
                        used_percent: 60,
                        window_duration_mins: Some(10080),
                        resets_at: None,
                    }),
                }],
            }),
            quota_icon: Default::default(),
            stale: false,
            error: None,
        }
    }
    fn sample_platon(id: &str, alias: &str) -> PlatonAccount {
        PlatonAccount {
            id: id.to_owned(),
            name: alias.to_owned(),
            status: PlatonAccountStatus::Ready,
            credential_source: PlatonCredentialSource::SecretService,
            key_alias: Some(alias.to_owned()),
            usage: Some(PlatonUsageSnapshot {
                fetched_at: "2026-12-10T12:00:00Z".to_owned(),
                key_alias: Some(alias.to_owned()),
                blocked: Some(false),
                total_spend: None,
                credits_per_usd: None,
                currency: None,
                regime: None,
                windows: Vec::new(),
                pools: Some(PlatonPools {
                    modo: "plan".to_owned(),
                    auto: vec![PlatonPoolEntry {
                        duration: Some("7d".to_owned()),
                        max_budget: Some(100.0),
                        spent: Some(12.6),
                        pct: Some(12.6),
                        reset_at: None,
                        esgotado: Some(false),
                    }],
                    nomeados: vec![PlatonPoolEntry {
                        duration: Some("7d".to_owned()),
                        max_budget: Some(100.0),
                        spent: Some(16.0),
                        pct: Some(16.0),
                        reset_at: None,
                        esgotado: Some(false),
                    }],
                }),
                payg: None,
            }),
            quota_icon: Default::default(),
            rate_limits: None,
            stale: false,
            error: None,
        }
    }

    fn sample_meta(id: &str, name: &str, with_usage: bool) -> MetaAccount {
        MetaAccount {
            id: id.to_owned(),
            name: name.to_owned(),
            status: MetaAccountStatus::Ready,
            credential_source: MetaCredentialSource::OAuth,
            email: Some("meta@example.com".to_owned()),
            usage: with_usage.then(|| MetaUsageSnapshot {
                fetched_at: "2026-12-10T12:00:00Z".to_owned(),
                email: Some("meta@example.com".to_owned()),
                plan: Some("pro".to_owned()),
                subscription_active: true,
                billing_kind: "subscription".to_owned(),
                five_hour: Some(MetaQuotaWindow {
                    used_percent: Some(40.0),
                    window_duration_mins: Some(300.0),
                    reset_at: None,
                }),
                weekly: Some(MetaQuotaWindow {
                    used_percent: Some(70.0),
                    window_duration_mins: Some(10080.0),
                    reset_at: None,
                }),
            }),
            stale: false,
            error: None,
        }
    }

    fn sample_openrouter(id: &str, name: &str, limit_usd: Option<f64>) -> OpenRouterAccount {
        OpenRouterAccount {
            id: id.to_owned(),
            name: name.to_owned(),
            source: OpenRouterCredentialSource::ApiKey,
            usage: Some(OpenRouterUsage {
                daily_usd: 1.0,
                weekly_usd: 3.0,
                monthly_usd: 12.0,
                limit_usd,
                remaining_usd: limit_usd.map(|l| (l - 12.0).max(0.0)),
                limit_reset: Some("monthly".to_owned()),
                expires_at: None,
            }),
            last_checked_at: Some("2026-12-10T12:00:00Z".to_owned()),
            error: None,
        }
    }

    #[test]
    fn resolves_pinned_provider_and_falls_back_to_active_claude() {
        let store = MultiProviderTrayStore {
            claude: Some(SwitcherStateView {
                desktop_running: false,
                active_account_id: Some("c1".to_owned()),
                accounts: vec![sample_claude("c1", "Gustavo", true)],
                ssh_import: false,
                last_switch_at: None,
                persist_failed: false,
            }),
            codex: vec![sample_codex("x1", "dev@openai.com")],
            platon: vec![sample_platon("p1", "gustavo-atplus")],
            meta: vec![sample_meta("m1", "Muse", true)],
            openrouter: vec![
                sample_openrouter("o1", "Router", Some(20.0)),
                sample_openrouter("o2", "Unlimited", None),
            ],
        };

        // Default (no pin) resolves to active Claude.
        let default_primary = store.resolve_primary(None, None).unwrap();
        assert_eq!(default_primary.key, "claude:c1");
        assert_eq!(
            default_primary.tooltip,
            "Agents Manager — Gustavo (5h: 33% · 7d: 99%)"
        );

        // Pinning Platon selects Platon with independent pool tooltip.
        let platon_primary = store.resolve_primary(Some("platon:p1"), None).unwrap();
        assert_eq!(platon_primary.key, "platon:p1");
        assert_eq!(
            platon_primary.tooltip,
            "Agents Manager — Platon · gustavo-atplus (Auto 7d: 13% · Named 7d: 16%)"
        );

        // Pinning Codex formats 5h + 7d durations.
        let codex_primary = store.resolve_primary(Some("codex:x1"), None).unwrap();
        assert_eq!(
            codex_primary.tooltip,
            "Agents Manager — Codex · dev@openai.com (5h: 25% · 7d: 60%)"
        );

        // Pinning Meta formats 5h + 7d.
        let meta_primary = store.resolve_primary(Some("meta:m1"), None).unwrap();
        assert_eq!(
            meta_primary.tooltip,
            "Agents Manager — Meta · Muse (5h: 40% · 7d: 70%)"
        );

        // Pinning OpenRouter with limit calculates 60% used.
        let or_primary = store.resolve_primary(Some("openrouter:o1"), None).unwrap();
        assert_eq!(
            or_primary.tooltip,
            "Agents Manager — OpenRouter · Router (Limit (monthly): 60%)"
        );

        // OpenRouter without limit renders Offline.
        let or_unlimited = store.resolve_primary(Some("openrouter:o2"), None).unwrap();
        assert_eq!(or_unlimited.snapshot, TrayUsageSnapshot::Offline);

        // Missing pinned account falls back to active Claude.
        let fallback = store.resolve_primary(Some("platon:removed"), None).unwrap();
        assert_eq!(fallback.key, "claude:c1");
    }

    #[test]
    fn accounts_with_problems_render_offline_in_tray() {
        let mut meta = sample_meta("m1", "Muse", true);
        meta.status = MetaAccountStatus::LoginRequired;
        let meta_entries = meta_entries_from_accounts(&[meta], None);
        assert_eq!(meta_entries[0].snapshot, TrayUsageSnapshot::Offline);

        let mut stale_meta = sample_meta("m2", "Muse", true);
        stale_meta.stale = true;
        let stale_entries = meta_entries_from_accounts(&[stale_meta], None);
        assert_eq!(stale_entries[0].snapshot, TrayUsageSnapshot::Offline);

        let mut openrouter = sample_openrouter("o1", "Router", Some(20.0));
        openrouter.error = Some("OpenRouter rejected this key.".to_owned());
        let or_entries = openrouter_entries_from_accounts(&[openrouter]);
        assert_eq!(or_entries[0].snapshot, TrayUsageSnapshot::Offline);

        let mut platon = sample_platon("p1", "gustavo-atplus");
        platon.usage.as_mut().expect("usage").blocked = Some(true);
        let platon_entries = platon_entries_from_accounts(&[platon]);
        assert_eq!(platon_entries[0].snapshot, TrayUsageSnapshot::Offline);
    }

    #[test]
    fn weekly_bottleneck_preference_gates_snapshots_and_normalizes() {
        // Absent config = legacy defaults (all 5h+7d providers enabled).
        assert!(weekly_bottleneck_enabled(None, "claude"));
        assert!(weekly_bottleneck_enabled(None, "codex"));
        assert!(weekly_bottleneck_enabled(None, "meta"));
        assert!(!weekly_bottleneck_enabled(None, "platon"));

        // Explicit empty list disables every provider.
        let disabled = PersistedTrayIconsConfig {
            weekly_bottleneck_providers: Some(Vec::new()),
            ..PersistedTrayIconsConfig::default()
        };
        assert!(!weekly_bottleneck_enabled(Some(&disabled), "claude"));

        // Normalization keeps known 5h+7d providers only, deduplicated.
        let normalized = normalize_weekly_bottleneck_providers(vec![
            "codex".to_owned(),
            "platon".to_owned(),
            " codex ".to_owned(),
            "meta".to_owned(),
        ]);
        assert_eq!(normalized, vec!["codex".to_owned(), "meta".to_owned()]);
    }

    #[test]
    fn resolves_extras_from_favorites_excluding_effective_primary() {
        let store = MultiProviderTrayStore {
            claude: Some(SwitcherStateView {
                desktop_running: false,
                active_account_id: Some("c1".to_owned()),
                accounts: vec![
                    sample_claude("c1", "Gustavo", true),
                    sample_claude("c2", "Work", false),
                ],
                ssh_import: false,
                last_switch_at: None,
                persist_failed: false,
            }),
            codex: vec![sample_codex("x1", "dev@openai.com")],
            platon: vec![sample_platon("p1", "gustavo-atplus")],
            meta: Vec::new(),
            openrouter: Vec::new(),
        };

        let favorites = vec![
            "claude:c1".to_owned(),
            "platon:p1".to_owned(),
            "codex:x1".to_owned(),
        ];
        let extras = store.resolve_extras(Some("platon:p1"), &favorites, None);
        let keys: Vec<&str> = extras.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(keys, vec!["claude:c1", "codex:x1"]);

        // Empty favorites falls back to other Claude accounts.
        let legacy_extras = store.resolve_extras(Some("claude:c1"), &[], None);
        let legacy_keys: Vec<&str> = legacy_extras.iter().map(|e| e.key.as_str()).collect();
        assert_eq!(legacy_keys, vec!["claude:c2"]);
    }

    #[test]
    fn persisted_tray_icons_config_round_trips() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tray-icons.json");
        assert_eq!(
            load_tray_icons_config_from(&path),
            PersistedTrayIconsConfig::default()
        );

        let config = PersistedTrayIconsConfig {
            gauge_palettes: Default::default(),
            primary_account_key: Some("platon:p1".to_owned()),
            favorite_account_keys: vec!["claude:c1".to_owned(), "platon:p1".to_owned()],
            extras_expanded: true,
            monitor_icons_expanded: true,
            monitor_metric_keys: vec!["cpu".to_owned(), "ram".to_owned()],
            weekly_bottleneck_providers: None,
            gauge_thresholds: None,
        };
        save_tray_icons_config_to(&path, &config).unwrap();
        assert_eq!(load_tray_icons_config_from(&path), config);
    }
}
