import type { QuotaIconPlan } from "@/lib/ipc/claude-accounts";

/**
 * Illustrative quota plans for the help examples. Values mirror the Rust
 * `QuotaIconPlan::from_usage` thresholds (outer drain at 75% used, inner
 * drain at 90% used, weekly bottleneck below 15% remaining on the 7d window)
 * so the examples read exactly like the real tray indicator.
 */
export const NORMAL_PLAN: QuotaIconPlan = {
	outerPct: 50,
	innerPct: 33,
	outerTone: "normal",
	outerTrackTone: "neutral",
	innerTone: "normal",
	innerTrackTone: "neutral",
	showExclamation: false,
	offline: false,
};

export const NEAR_LIMIT_PLAN: QuotaIconPlan = {
	// 5h at 85% used: ring drains over the remaining budget and turns red.
	outerPct: 60,
	// 7d at 80% used: fill turns orange (warning from 75%).
	innerPct: 89,
	outerTone: "critical",
	outerTrackTone: "critical",
	innerTone: "warning",
	innerTrackTone: "neutral",
	showExclamation: false,
	offline: false,
};

export const BOTTLENECK_PLAN: QuotaIconPlan = {
	// Weekly bottleneck: outer ring shows the remaining 7d budget (8 of 15).
	outerPct: 53,
	innerPct: 0,
	outerTone: "critical",
	outerTrackTone: "bottleneck",
	innerTone: "critical",
	innerTrackTone: "bottleneck",
	showExclamation: true,
	offline: false,
};

export const OFFLINE_PLAN: QuotaIconPlan = {
	outerPct: 0,
	innerPct: 0,
	outerTone: "offline",
	outerTrackTone: "offline",
	innerTone: "offline",
	innerTrackTone: "offline",
	showExclamation: false,
	offline: true,
};
