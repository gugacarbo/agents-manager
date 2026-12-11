//! Hexagonal quota gauge plan for Codex accounts, derived from the first
//! quota group's primary/secondary windows.

use agents_manager_claude_accounts::quota_icon::{QuotaBottleneck, QuotaIconPlan, QuotaWindow};

use super::CodexQuotaSnapshot;

pub(super) fn from_snapshot(quota: Option<&CodexQuotaSnapshot>) -> QuotaIconPlan {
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
    QuotaIconPlan::from_windows(
        &[
            QuotaWindow::primary(primary),
            QuotaWindow::secondary(secondary),
        ],
        QuotaBottleneck::None,
    )
}

#[cfg(test)]
mod tests {
    use agents_manager_claude_accounts::quota_icon::QuotaIconPlan;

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
        let plan = from_snapshot(Some(&quota));
        assert_eq!(plan, expected);
        assert!(!plan.offline);
    }

    #[test]
    fn quota_icon_is_offline_without_snapshot() {
        assert_eq!(from_snapshot(None), QuotaIconPlan::offline());
    }
}
