import type {
	QuotaIconPlan,
	QuotaTone,
	QuotaTrackTone,
} from "@/lib/ipc/quota-icon-plan";

/**
 * TypeScript mirror of the Rust `QuotaIconPlan::from_windows` semantics
 * (crates/claude-accounts/src/quota_icon.rs), for previews only. The real
 * sidebar/tray gauges always receive their plan from Rust over IPC.
 */

const MIN_VISIBLE_PCT = 2;
const OUTER_DRAIN_THRESHOLD_PCT = 75;
const INNER_DRAIN_THRESHOLD_PCT = 90;
const WEEKLY_BOTTLENECK_REMAINING_PCT = 15;

type QuotaWindowRole = "primary" | "secondary" | "unassigned";

export interface PreviewQuotaWindow {
	usedPct: number | null;
	role: QuotaWindowRole;
}

export type PreviewBottleneck =
	| { kind: "none" }
	| { kind: "secondaryCeiling"; remainingPct: number };

export const NO_BOTTLENECK: PreviewBottleneck = { kind: "none" };

export function primaryWindow(usedPct: number | null): PreviewQuotaWindow {
	return { usedPct, role: "primary" };
}

export function secondaryWindow(usedPct: number | null): PreviewQuotaWindow {
	return { usedPct, role: "secondary" };
}

export function unassignedWindow(usedPct: number | null): PreviewQuotaWindow {
	return { usedPct, role: "unassigned" };
}

const OFFLINE_PLAN: QuotaIconPlan = {
	outerPct: 0,
	outerTone: "offline",
	outerTrackTone: "offline",
	innerPct: 0,
	innerTone: "offline",
	innerTrackTone: "offline",
	showExclamation: false,
	offline: true,
};

function sanitizePct(value: number | null): number | null {
	return value !== null && Number.isFinite(value)
		? Math.max(0, Math.min(100, value))
		: null;
}

/** Maps primary consumption (0..75) to outer perimeter pct, as in Rust. */
function outerGrowPct(pct: number): number {
	const ONE_SIDE = 100 / 6;
	if (pct <= 50) return pct;
	if (pct <= 70) return 50 + ((pct - 50) / 10) * ONE_SIDE;
	return 5 * ONE_SIDE + ((pct - 70) / 5) * ONE_SIDE;
}

function toneForPct(pct: number): QuotaTone {
	if (pct >= 90) return "critical";
	if (pct >= 75) return "warning";
	return "normal";
}

/** Computes a preview plan from 0..N typed windows, mirroring `from_windows`. */
export function quotaIconPlanFromWindows(
	windows: readonly PreviewQuotaWindow[],
	bottleneck: PreviewBottleneck,
): QuotaIconPlan {
	const firstWithRole = (role: QuotaWindowRole): number | null => {
		const found = windows.find((w) => w.role === role);
		return found ? sanitizePct(found.usedPct) : null;
	};
	const primary = firstWithRole("primary");
	const secondary = firstWithRole("secondary");

	if (primary === null && secondary === null) return { ...OFFLINE_PLAN };

	if (bottleneck.kind === "secondaryCeiling" && secondary !== null) {
		const rem = Math.max(0, Math.min(bottleneck.remainingPct, 100 - secondary));
		return {
			outerPct: (rem / bottleneck.remainingPct) * 100,
			outerTone: "critical",
			outerTrackTone: "bottleneck",
			innerPct: 0,
			innerTone: "critical",
			innerTrackTone: "bottleneck",
			showExclamation: true,
			offline: false,
		};
	}

	let outerPct = 0;
	let outerTone: QuotaTone = "normal";
	let outerTrackTone: QuotaTrackTone = "neutral";
	if (primary !== null && primary >= OUTER_DRAIN_THRESHOLD_PCT) {
		outerPct = Math.max(
			0,
			Math.min(
				100,
				((100 - primary) / (100 - OUTER_DRAIN_THRESHOLD_PCT)) * 100,
			),
		);
		outerTone = "critical";
		outerTrackTone = "critical";
	} else if (primary !== null && primary > MIN_VISIBLE_PCT) {
		outerPct = Math.max(0, Math.min(100, outerGrowPct(primary)));
	}

	let innerPct = 0;
	let innerTone: QuotaTone = "normal";
	let innerTrackTone: QuotaTrackTone = "neutral";
	if (secondary !== null && secondary >= INNER_DRAIN_THRESHOLD_PCT) {
		innerPct = Math.max(
			0,
			Math.min(
				100,
				((100 - secondary) / (100 - INNER_DRAIN_THRESHOLD_PCT)) * 100,
			),
		);
		innerTone = "critical";
		innerTrackTone = "critical";
	} else if (secondary !== null && secondary > MIN_VISIBLE_PCT) {
		innerPct = Math.max(
			0,
			Math.min(100, (secondary / INNER_DRAIN_THRESHOLD_PCT) * 100),
		);
		innerTone = toneForPct(secondary);
	}

	return {
		outerPct,
		outerTone,
		outerTrackTone,
		innerPct,
		innerTone,
		innerTrackTone,
		showExclamation: false,
		offline: false,
	};
}

/** Claude-shaped helper: primary + secondary + optional weekly bottleneck. */
export function quotaIconPlanFromUsage(
	primaryUsed: number | null,
	secondaryUsed: number | null,
	weeklyBottleneck: boolean,
): QuotaIconPlan {
	return quotaIconPlanFromWindows(
		[primaryWindow(primaryUsed), secondaryWindow(secondaryUsed)],
		weeklyBottleneck
			? {
					kind: "secondaryCeiling",
					remainingPct: WEEKLY_BOTTLENECK_REMAINING_PCT,
				}
			: NO_BOTTLENECK,
	);
}
