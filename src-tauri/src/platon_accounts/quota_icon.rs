//! Hexagonal quota gauge plan for Platon accounts, derived from the first
//! named-pool entry as secondary and the first auto-pool entry as primary
//! (falling back to the first two budget windows).

use agents_manager_claude_accounts::quota_icon::{
    QuotaBottleneck, QuotaIconPlan, QuotaThresholds, QuotaWindow,
};

use super::PlatonUsageSnapshot;

pub(super) fn from_usage(
    usage: Option<&PlatonUsageSnapshot>,
    thresholds: QuotaThresholds,
) -> QuotaIconPlan {
    let Some(usage) = usage else {
        return QuotaIconPlan::offline();
    };
    let (primary, secondary) = if let Some(pools) = usage.pools.as_ref() {
        (
            pools.auto.first().and_then(|entry| entry.pct),
            pools.nomeados.first().and_then(|entry| entry.pct),
        )
    } else {
        (
            usage.windows.first().and_then(|window| window.pct),
            usage.windows.get(1).and_then(|window| window.pct),
        )
    };
    QuotaIconPlan::from_windows_with_thresholds(
        &[
            QuotaWindow::primary(primary),
            QuotaWindow::secondary(secondary),
        ],
        QuotaBottleneck::None,
        thresholds,
    )
}

#[cfg(test)]
mod tests {
    use agents_manager_claude_accounts::quota_icon::{QuotaIconPlan, QuotaThresholds};

    use super::from_usage;
    use crate::platon_accounts::{
        PlatonBudgetWindow, PlatonPoolEntry, PlatonPools, PlatonUsageSnapshot,
    };

    fn entry(pct: f64) -> PlatonPoolEntry {
        PlatonPoolEntry {
            duration: None,
            max_budget: None,
            spent: None,
            pct: Some(pct),
            reset_at: None,
            esgotado: None,
        }
    }

    fn window(pct: f64) -> PlatonBudgetWindow {
        PlatonBudgetWindow {
            duration: None,
            max_budget: None,
            spent: None,
            pct: Some(pct),
            reset_at: None,
        }
    }

    fn usage(pools: Option<PlatonPools>, windows: Vec<PlatonBudgetWindow>) -> PlatonUsageSnapshot {
        PlatonUsageSnapshot {
            fetched_at: "2026-12-10T12:00:00Z".to_owned(),
            key_alias: None,
            blocked: None,
            total_spend: None,
            credits_per_usd: None,
            currency: None,
            regime: None,
            windows,
            pools,
            payg: None,
        }
    }

    #[test]
    fn quota_icon_prefers_pools_auto_and_named() {
        let usage = usage(
            Some(PlatonPools {
                modo: "pools".to_owned(),
                auto: vec![entry(40.0)],
                nomeados: vec![entry(70.0)],
            }),
            vec![window(10.0)],
        );
        let expected = QuotaIconPlan::from_usage(Some(40.0), Some(70.0), false);
        let plan = from_usage(Some(&usage), QuotaThresholds::default());
        assert_eq!(plan, expected);
        assert!(!plan.offline);
    }

    #[test]
    fn quota_icon_falls_back_to_windows_without_pools() {
        let usage = usage(None, vec![window(30.0), window(60.0)]);
        let expected = QuotaIconPlan::from_usage(Some(30.0), Some(60.0), false);
        assert_eq!(
            from_usage(Some(&usage), QuotaThresholds::default()),
            expected
        );
    }

    #[test]
    fn quota_icon_is_offline_without_usage() {
        assert_eq!(
            from_usage(None, QuotaThresholds::default()),
            QuotaIconPlan::offline()
        );
    }
}
