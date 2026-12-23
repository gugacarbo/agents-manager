//! What the tray icon shows for an account, and its tooltip.

use agents_manager_claude_accounts::quota_icon::{
    resolve_weekly_bottleneck as resolve_quota_bottleneck, sanitize_pct,
};

/// Snapshot of current account usage state displayed by the system tray icon and tooltip.
#[derive(Debug, Clone, PartialEq)]
pub enum TrayUsageSnapshot {
    /// No active or reachable account state.
    Offline,
    /// Active account with optional outer-ring and inner-fill utilization percentages (`0.0..=100.0`).
    Active {
        /// Optional provider prefix shown in the tooltip (omitted for Claude).
        provider_label: Option<String>,
        /// Display label for the active account (falls back to `"Claude"` when blank).
        account_label: String,
        /// Label for the outer-ring quota window (e.g. `"5h"`, `"Auto 7d"`, `"Limit"`).
        primary_label: String,
        /// Optional label for the inner-hexagon quota window (e.g. `"7d"`, `"Named 7d"`).
        secondary_label: Option<String>,
        /// Outer-ring window utilization percentage.
        five_hour: Option<f64>,
        /// Inner-hexagon window utilization percentage.
        seven_day: Option<f64>,
        /// Whether the 5:1 weekly-bottleneck heuristic applies to this pair of windows.
        apply_weekly_bottleneck: bool,
    },
}

impl TrayUsageSnapshot {
    /// Returns `true` when this snapshot carries at least one populated usage window.
    pub fn has_usage_data(&self) -> bool {
        matches!(
            self,
            Self::Active {
                five_hour: Some(_),
                ..
            } | Self::Active {
                seven_day: Some(_),
                ..
            }
        )
    }

    /// Builds an active snapshot for a Claude account (`5h` + `7d` with weekly bottleneck).
    #[cfg(test)]
    pub fn claude(
        account_label: impl Into<String>,
        five_hour: Option<f64>,
        seven_day: Option<f64>,
    ) -> Self {
        Self::claude_with_bottleneck(account_label, five_hour, seven_day, true)
    }

    /// Builds a Claude snapshot with an explicit weekly-bottleneck preference.
    pub fn claude_with_bottleneck(
        account_label: impl Into<String>,
        five_hour: Option<f64>,
        seven_day: Option<f64>,
        apply_weekly_bottleneck: bool,
    ) -> Self {
        Self::Active {
            provider_label: None,
            account_label: account_label.into(),
            primary_label: "5h".to_owned(),
            secondary_label: Some("7d".to_owned()),
            five_hour,
            seven_day,
            apply_weekly_bottleneck,
        }
    }

    /// Builds an active snapshot for a non-Claude provider account.
    pub fn provider(
        provider_label: impl Into<String>,
        account_label: impl Into<String>,
        primary_label: impl Into<String>,
        primary_pct: Option<f64>,
        secondary_label: Option<String>,
        secondary_pct: Option<f64>,
        apply_weekly_bottleneck: bool,
    ) -> Self {
        Self::Active {
            provider_label: Some(provider_label.into()),
            account_label: account_label.into(),
            primary_label: primary_label.into(),
            secondary_label,
            five_hour: primary_pct,
            seven_day: secondary_pct,
            apply_weekly_bottleneck,
        }
    }
}

/// Formats the system tray tooltip text for the given usage snapshot.
pub fn format_tray_tooltip(snapshot: &TrayUsageSnapshot) -> String {
    match snapshot {
        TrayUsageSnapshot::Offline => "Agents Manager".to_string(),
        TrayUsageSnapshot::Active {
            provider_label,
            account_label,
            primary_label,
            secondary_label,
            five_hour,
            seven_day,
            ..
        } => {
            let trimmed_provider = provider_label
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty());
            let trimmed_account = account_label.trim();
            let subject = match (trimmed_provider, trimmed_account.is_empty()) {
                (Some(provider), false) => format!("{provider} · {trimmed_account}"),
                (Some(provider), true) => provider.to_owned(),
                (None, false) => trimmed_account.to_owned(),
                (None, true) => "Claude".to_owned(),
            };
            let p5 = format_pct(*five_hour);
            if let Some(sec_label) = secondary_label
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let p7 = format_pct(*seven_day);
                format!("Agents Manager — {subject} ({primary_label}: {p5} · {sec_label}: {p7})")
            } else {
                format!("Agents Manager — {subject} ({primary_label}: {p5})")
            }
        }
    }
}

/// Resolves whether weekly-bottleneck mode should be active, applying hysteresis
/// when `was_active` is `true` so 1% weekly rounding steps (~5% in 5h) do not
/// cause oscillation around the 5:1 boundary.
pub fn resolve_weekly_bottleneck(snapshot: &TrayUsageSnapshot, was_active: bool) -> bool {
    let TrayUsageSnapshot::Active {
        five_hour,
        seven_day,
        apply_weekly_bottleneck,
        ..
    } = snapshot
    else {
        return false;
    };
    if !*apply_weekly_bottleneck {
        return false;
    }
    resolve_quota_bottleneck(*five_hour, *seven_day, was_active)
}

pub(super) fn format_pct(value: Option<f64>) -> String {
    match sanitize_pct(value) {
        Some(pct) => format!("{}%", pct.round() as u32),
        None => "--".to_string(),
    }
}
