//! Hexagonal quota gauge plan for OpenRouter keys: spend as a share of the key limit.

use agents_manager_claude_accounts::quota_icon::{
    QuotaBottleneck, QuotaIconPlan, QuotaThresholds, QuotaWindow,
};

use super::OpenRouterUsage;

/// Plan for a stored usage snapshot, with the user's tray gauge settings.
pub(super) fn view_plan(usage: Option<&OpenRouterUsage>) -> QuotaIconPlan {
    let config = crate::tray_accounts::tray_icons_config_path()
        .map(|path| crate::tray_accounts::load_tray_icons_config_from(&path));
    from_usage(
        usage,
        crate::tray_accounts::gauge_thresholds_for(config.as_ref(), "openrouter"),
    )
}

pub(super) fn from_usage(
    usage: Option<&OpenRouterUsage>,
    thresholds: QuotaThresholds,
) -> QuotaIconPlan {
    let Some(usage) = usage else {
        return QuotaIconPlan::offline();
    };
    QuotaIconPlan::from_windows_with_thresholds(
        &[QuotaWindow::primary(used_pct(usage))],
        QuotaBottleneck::None,
        thresholds,
    )
}

/// Share of the key limit already spent, or `None` when the key has no positive limit.
pub(super) fn used_pct(usage: &OpenRouterUsage) -> Option<f64> {
    let limit = usage
        .limit_usd
        .filter(|limit| limit.is_finite() && *limit > 0.0)?;
    let spent = match usage.remaining_usd {
        Some(remaining) if remaining.is_finite() => (limit - remaining).max(0.0),
        _ => usage.monthly_usd,
    };
    Some((spent / limit * 100.0).clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use agents_manager_claude_accounts::quota_icon::{QuotaIconPlan, QuotaThresholds};

    use super::{from_usage, used_pct};
    use crate::openrouter_accounts::OpenRouterUsage;

    fn usage(limit: Option<f64>, remaining: Option<f64>, monthly: f64) -> OpenRouterUsage {
        OpenRouterUsage {
            daily_usd: 0.0,
            weekly_usd: 0.0,
            monthly_usd: monthly,
            limit_usd: limit,
            remaining_usd: remaining,
            limit_reset: None,
            expires_at: None,
        }
    }

    #[test]
    fn used_pct_prefers_limit_minus_remaining_and_clamps() {
        assert_eq!(used_pct(&usage(Some(10.0), Some(4.0), 9.0)), Some(60.0));
        assert_eq!(used_pct(&usage(Some(10.0), Some(12.0), 0.0)), Some(0.0));
        assert_eq!(used_pct(&usage(Some(10.0), None, 2.5)), Some(25.0));
        assert_eq!(used_pct(&usage(None, None, 2.5)), None);
        assert_eq!(used_pct(&usage(Some(0.0), None, 2.5)), None);
    }

    #[test]
    fn quota_icon_is_offline_without_usage() {
        assert_eq!(
            from_usage(None, QuotaThresholds::default()),
            QuotaIconPlan::offline()
        );
    }

    #[test]
    fn quota_icon_uses_the_shared_gauge_for_the_limit_share() {
        let plan = from_usage(
            Some(&usage(Some(10.0), Some(1.0), 9.0)),
            QuotaThresholds::default(),
        );
        assert_ne!(plan, QuotaIconPlan::offline());
        assert_eq!(plan, QuotaIconPlan::from_usage(Some(90.0), None, false));
    }
}
