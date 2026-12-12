//! Hexagonal quota gauge plan for Codex accounts, derived from the first
//! quota group's primary/secondary windows.

use agents_manager_claude_accounts::quota_icon::{
    QuotaBottleneck, QuotaIconPlan, QuotaThresholds, QuotaWindow, WEEKLY_BOTTLENECK_REMAINING_PCT,
    resolve_weekly_bottleneck,
};

use super::CodexQuotaSnapshot;

pub(super) fn from_snapshot(
    quota: Option<&CodexQuotaSnapshot>,
    weekly_bottleneck_enabled: bool,
    thresholds: QuotaThresholds,
) -> QuotaIconPlan {
    let Some(quota) = quota else {
        return QuotaIconPlan::offline();
    };
    let first_group = quota.groups.first();
    let primary = first_group
        .and_then(|group| group.primary.as_ref())
        .map(|window| f64::from(window.used_percent));
    let secondary = first_group
        .and_then(|group| group.secondary.as_ref())
        .map(|window| f64::from(window.used_percent));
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

#[cfg(test)]
mod tests {
    use agents_manager_claude_accounts::quota_icon::{QuotaIconPlan, QuotaThresholds};

    use super::from_snapshot;
    use crate::codex_accounts::{CodexQuotaGroup, CodexQuotaSnapshot, CodexQuotaWindow};

    fn window(used_percent: i32) -> CodexQuotaWindow {
        CodexQuotaWindow {
            used_percent,
            window_duration_mins: None,
            resets_at: None,
        }
    }

    #[test]
    fn quota_icon_matches_first_group_primary_and_secondary() {
        let quota = CodexQuotaSnapshot {
            fetched_at: "2026-12-10T12:00:00Z".to_owned(),
            groups: vec![CodexQuotaGroup {
                id: "codex".to_owned(),
                name: None,
                primary: Some(window(50)),
                secondary: Some(window(80)),
            }],
        };
        let expected = QuotaIconPlan::from_usage(Some(50.0), Some(80.0), false);
        let plan = from_snapshot(Some(&quota), true, QuotaThresholds::default());
        assert_eq!(plan, expected);
        assert!(!plan.offline);
    }

    #[test]
    fn quota_icon_is_offline_without_snapshot() {
        assert_eq!(
            from_snapshot(None, true, QuotaThresholds::default()),
            QuotaIconPlan::offline()
        );
    }

    #[test]
    fn weekly_bottleneck_applies_only_when_enabled() {
        let quota = CodexQuotaSnapshot {
            fetched_at: "2026-12-10T12:00:00Z".to_owned(),
            groups: vec![CodexQuotaGroup {
                id: "codex".to_owned(),
                name: None,
                primary: Some(window(35)),
                secondary: Some(window(92)),
            }],
        };
        let enabled = from_snapshot(Some(&quota), true, QuotaThresholds::default());
        assert!(enabled.show_exclamation);
        let disabled = from_snapshot(Some(&quota), false, QuotaThresholds::default());
        assert!(!disabled.show_exclamation);
        assert_eq!(
            disabled,
            QuotaIconPlan::from_usage(Some(35.0), Some(92.0), false)
        );
    }
}
