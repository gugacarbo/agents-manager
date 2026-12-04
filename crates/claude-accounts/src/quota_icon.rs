//! Shared visual state plan for the concentric double-hexagon quota indicator
//! used by both the native system tray icon and the sidebar UI.

use serde::{Deserialize, Serialize};
use specta::Type;

/// Minimum usage percentage before any progress arc/fill is shown.
pub const MIN_VISIBLE_PCT: f64 = 2.0;

/// Usage percentage at which the outer 5h ring stops growing and starts draining
/// over the remaining budget.
pub const OUTER_DRAIN_THRESHOLD_PCT: f64 = 75.0;

/// Usage percentage at which the inner 7d hexagon stops growing and starts
/// draining vertically over the final 10%.
pub const INNER_DRAIN_THRESHOLD_PCT: f64 = 90.0;

/// Rate ratio between 5h and 7d usage: each 5% of 5h consumes ~1% of 7d.
const WEEKLY_TO_FIVE_HOUR_RATIO: f64 = 5.0;
/// Remaining 7d budget below which weekly-first bottleneck mode can activate.
pub const WEEKLY_BOTTLENECK_REMAINING_PCT: f64 = 15.0;
/// Extra 5h margin required to exit weekly-bottleneck mode once active, preventing
/// oscillation from 1% weekly integer rounding steps (~5% in 5h).
const WEEKLY_BOTTLENECK_EXIT_MARGIN_5H: f64 = 10.0;

/// Semantic foreground tone for an active or offline quota ring/fill.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum QuotaTone {
    Normal,
    Warning,
    Critical,
    Offline,
}

/// Semantic track tone behind the outer ring or inside the inner hexagon.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Type, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum QuotaTrackTone {
    Neutral,
    Warning,
    Critical,
    Bottleneck,
    Offline,
}

/// Pure, renderer-agnostic visual plan for the concentric double-hexagon quota icon.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Type, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct QuotaIconPlan {
    pub outer_pct: f64,
    pub outer_tone: QuotaTone,
    pub outer_track_tone: QuotaTrackTone,
    pub inner_pct: f64,
    pub inner_tone: QuotaTone,
    pub inner_track_tone: QuotaTrackTone,
    pub show_exclamation: bool,
    pub offline: bool,
}

impl QuotaIconPlan {
    /// Plan for an unreachable or unauthenticated account with no usage data.
    #[must_use]
    pub const fn offline() -> Self {
        Self {
            outer_pct: 0.0,
            outer_tone: QuotaTone::Offline,
            outer_track_tone: QuotaTrackTone::Offline,
            inner_pct: 0.0,
            inner_tone: QuotaTone::Offline,
            inner_track_tone: QuotaTrackTone::Offline,
            show_exclamation: false,
            offline: true,
        }
    }

    /// Computes the quota icon plan from optional `5h` and `7d` utilization percentages.
    #[must_use]
    pub fn from_usage(
        five_hour: Option<f64>,
        seven_day: Option<f64>,
        weekly_bottleneck: bool,
    ) -> Self {
        let p5 = sanitize_pct(five_hour);
        let p7 = sanitize_pct(seven_day);

        if p5.is_none() && p7.is_none() {
            return Self::offline();
        }

        if weekly_bottleneck {
            let rem7 = (100.0 - p7.unwrap_or(100.0)).clamp(0.0, WEEKLY_BOTTLENECK_REMAINING_PCT);
            let outer_pct = (rem7 / WEEKLY_BOTTLENECK_REMAINING_PCT) * 100.0;
            return Self {
                outer_pct,
                outer_tone: QuotaTone::Critical,
                outer_track_tone: QuotaTrackTone::Bottleneck,
                inner_pct: 0.0,
                inner_tone: QuotaTone::Critical,
                inner_track_tone: QuotaTrackTone::Bottleneck,
                show_exclamation: true,
                offline: false,
            };
        }

        let (outer_pct, outer_tone, outer_track_tone) = match p5 {
            Some(pct) if pct >= OUTER_DRAIN_THRESHOLD_PCT => {
                let remaining = (100.0 - pct) / (100.0 - OUTER_DRAIN_THRESHOLD_PCT) * 100.0;
                (
                    remaining.clamp(0.0, 100.0),
                    QuotaTone::Critical,
                    QuotaTrackTone::Critical,
                )
            }
            Some(pct) if pct > MIN_VISIBLE_PCT => (
                outer_grow_pct(pct),
                QuotaTone::Normal,
                QuotaTrackTone::Neutral,
            ),
            _ => (0.0, QuotaTone::Normal, QuotaTrackTone::Neutral),
        };

        let (inner_pct, inner_tone, inner_track_tone) = match p7 {
            Some(pct) if pct >= INNER_DRAIN_THRESHOLD_PCT => {
                let level = (100.0 - pct) / (100.0 - INNER_DRAIN_THRESHOLD_PCT) * 100.0;
                (
                    level.clamp(0.0, 100.0),
                    QuotaTone::Critical,
                    QuotaTrackTone::Critical,
                )
            }
            Some(pct) if pct > MIN_VISIBLE_PCT => (
                (pct / INNER_DRAIN_THRESHOLD_PCT * 100.0).clamp(0.0, 100.0),
                tone_for_pct(pct),
                QuotaTrackTone::Neutral,
            ),
            _ => (0.0, QuotaTone::Normal, QuotaTrackTone::Neutral),
        };

        Self {
            outer_pct,
            outer_tone,
            outer_track_tone,
            inner_pct,
            inner_tone,
            inner_track_tone,
            show_exclamation: false,
            offline: false,
        }
    }
}

/// Clamps finite percentages to `0.0..=100.0` and rejects `NaN`/infinities.
#[must_use]
pub fn sanitize_pct(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 100.0))
}

/// Resolves whether weekly-bottleneck mode should be active, applying hysteresis
/// when `was_active` is `true` so 1% weekly rounding steps (~5% in 5h) do not
/// cause oscillation around the 5:1 boundary.
#[must_use]
pub fn resolve_weekly_bottleneck(
    five_hour: Option<f64>,
    seven_day: Option<f64>,
    was_active: bool,
) -> bool {
    let Some(p7) = sanitize_pct(seven_day) else {
        return false;
    };
    let rem7 = 100.0 - p7;
    if rem7 >= WEEKLY_BOTTLENECK_REMAINING_PCT {
        return false;
    }
    if rem7 <= 0.0 {
        return true;
    }
    let rem5 = 100.0 - sanitize_pct(five_hour).unwrap_or(0.0);
    let needed_5h = rem7 * WEEKLY_TO_FIVE_HOUR_RATIO;
    if was_active {
        rem5 + WEEKLY_BOTTLENECK_EXIT_MARGIN_5H >= needed_5h
    } else {
        needed_5h < rem5
    }
}

/// Maps `5h` consumption (`0..75%`) to outer hexagon perimeter percentage (`0..100%`):
/// - `0..=50%`: linear 1:1 up to 50% of the ring (first 3 sides)
/// - `50..=70%`: 10% consumption per side for sides 4 and 5 (`50%..83.33%`)
/// - `70..75%`: 5% consumption for the 6th side (`83.33%..100%`)
fn outer_grow_pct(pct: f64) -> f64 {
    const ONE_SIDE: f64 = 100.0 / 6.0;
    if pct <= 50.0 {
        pct
    } else if pct <= 70.0 {
        50.0 + ((pct - 50.0) / 10.0) * ONE_SIDE
    } else {
        (5.0 * ONE_SIDE) + ((pct - 70.0) / 5.0) * ONE_SIDE
    }
    .clamp(0.0, 100.0)
}

fn tone_for_pct(pct: f64) -> QuotaTone {
    if pct >= 90.0 {
        QuotaTone::Critical
    } else if pct >= 75.0 {
        QuotaTone::Warning
    } else {
        QuotaTone::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_plan_sets_offline_flag() {
        let plan = QuotaIconPlan::from_usage(None, None, false);
        assert!(plan.offline);
        assert_eq!(plan.outer_tone, QuotaTone::Offline);
        assert_eq!(plan.outer_track_tone, QuotaTrackTone::Offline);
    }

    #[test]
    fn outer_ring_follows_piecewise_growth_and_red_drain() {
        let p50 = QuotaIconPlan::from_usage(Some(50.0), Some(0.0), false);
        assert!((p50.outer_pct - 50.0).abs() < 1e-6);
        assert_eq!(p50.outer_tone, QuotaTone::Normal);

        let p60 = QuotaIconPlan::from_usage(Some(60.0), Some(0.0), false);
        assert!((p60.outer_pct - (400.0 / 6.0)).abs() < 1e-6);

        let p70 = QuotaIconPlan::from_usage(Some(70.0), Some(0.0), false);
        assert!((p70.outer_pct - (500.0 / 6.0)).abs() < 1e-6);

        let p75 = QuotaIconPlan::from_usage(Some(75.0), Some(0.0), false);
        assert!((p75.outer_pct - 100.0).abs() < 1e-6);
        assert_eq!(p75.outer_tone, QuotaTone::Critical);
        assert_eq!(p75.outer_track_tone, QuotaTrackTone::Critical);

        let p100 = QuotaIconPlan::from_usage(Some(100.0), Some(15.0), false);
        assert!(!p100.offline);
        assert_eq!(p100.outer_pct, 0.0);
        assert_eq!(p100.outer_tone, QuotaTone::Critical);
        assert_eq!(p100.outer_track_tone, QuotaTrackTone::Critical);
    }

    #[test]
    fn weekly_bottleneck_enables_exclamation_and_bottleneck_tracks() {
        assert!(resolve_weekly_bottleneck(Some(35.0), Some(92.0), false));
        let plan = QuotaIconPlan::from_usage(Some(35.0), Some(92.0), true);
        assert!(plan.show_exclamation);
        assert_eq!(plan.outer_track_tone, QuotaTrackTone::Bottleneck);
        assert_eq!(plan.inner_track_tone, QuotaTrackTone::Bottleneck);
        assert!((plan.outer_pct - (8.0 / 15.0 * 100.0)).abs() < 1e-6);
    }
}
