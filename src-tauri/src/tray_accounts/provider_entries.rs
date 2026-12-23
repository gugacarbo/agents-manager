//! Tray entries built from the accounts of the non-Claude providers.

use super::*;
use crate::native_text::{Text, text};

fn format_duration_mins(minutes: Option<u64>, fallback: &str) -> String {
    match minutes {
        Some(m) if m >= 1 && m.is_multiple_of(1440) => format!("{}d", m / 1440),
        Some(m) if m >= 1 && m.is_multiple_of(60) => format!("{}h", m / 60),
        Some(m) if m >= 1 => format!("{m}m"),
        _ => fallback.to_owned(),
    }
}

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
                .unwrap_or(text(Text::CodexAccount))
                .to_owned();
            let mut windows: Vec<(String, f64, Option<u64>)> = Vec::new();
            if let Some(quota) = account.quota.as_ref() {
                for group in &quota.groups {
                    let fallback = group
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .unwrap_or(text(Text::Quota));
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
                .unwrap_or(text(Text::PlatonAccount))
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
                                text(Text::Named).to_owned()
                            } else {
                                format!("{} {dur}", text(Text::Named))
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
                                .unwrap_or(text(Text::Quota));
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
                        windows.push((text(Text::Budget).to_owned(), pct));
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
                    text(Text::MetaAccount).to_owned()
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
                    Some(reset) => format!("{} ({reset})", text(Text::Limit)),
                    None => text(Text::Limit).to_owned(),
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
