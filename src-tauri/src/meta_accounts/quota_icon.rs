//! Hexagonal quota gauge plan for Meta accounts, from the 5h and 7d windows.

use agents_manager_claude_accounts::quota_icon::{
    QuotaBottleneck, QuotaIconPlan, QuotaThresholds, QuotaWindow, WEEKLY_BOTTLENECK_REMAINING_PCT,
    resolve_weekly_bottleneck,
};

use super::MetaUsageSnapshot;

/// Plan for a stored usage snapshot, with the user's tray gauge settings.
pub(super) fn view_plan(usage: Option<&MetaUsageSnapshot>) -> QuotaIconPlan {
    let config = crate::tray_accounts::tray_icons_config_path()
        .map(|path| crate::tray_accounts::load_tray_icons_config_from(&path));
    from_usage(
        usage,
        crate::tray_accounts::weekly_bottleneck_enabled(config.as_ref(), "meta"),
        crate::tray_accounts::gauge_thresholds_for(config.as_ref(), "meta"),
    )
}

pub(super) fn from_usage(
    usage: Option<&MetaUsageSnapshot>,
    weekly_bottleneck_enabled: bool,
    thresholds: QuotaThresholds,
) -> QuotaIconPlan {
    let Some(usage) = usage else {
        return QuotaIconPlan::offline();
    };
    let primary = usage
        .five_hour
        .as_ref()
        .and_then(|window| window.used_percent);
    let secondary = usage.weekly.as_ref().and_then(|window| window.used_percent);
    let bottleneck =
        if weekly_bottleneck_enabled && resolve_weekly_bottleneck(primary, secondary, false) {
            QuotaBottleneck::SecondaryCeiling {
                remaining_pct: WEEKLY_BOTTLENECK_REMAINING_PCT,
            }
        } else {
            QuotaBottleneck::None
        };
    QuotaIconPlan::from_windows_with_thresholds(
        &[
            QuotaWindow::primary(primary),
            QuotaWindow::secondary(secondary),
        ],
        bottleneck,
        thresholds,
    )
}
