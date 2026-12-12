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
const WEEKLY_BOTTLENECK_REMAINING_PCT = 15;

/**
 * Tier thresholds driving tone and drain points, shared by every provider
 * (mirrors Rust `QuotaThresholds`): the outer ring (short window) and the
 * inner fill (long window) each carry their own warning/critical levels.
 */
export interface QuotaThresholds {
	ringWarningPct: number;
	ringCriticalPct: number;
	fillWarningPct: number;
	fillCriticalPct: number;
}

/** Legacy fixed tiers: ring warns/drains at 75%, fill warns at 75% and drains at 90%. */
export const DEFAULT_QUOTA_THRESHOLDS: QuotaThresholds = {
	ringWarningPct: 75,
	ringCriticalPct: 75,
	fillWarningPct: 75,
	fillCriticalPct: 90,
};

/** Normalizes one tier pair: integer percents in 1..=99 with warning at or below critical. */
export function sanitizeThresholdPair(
	warning: number | undefined,
	critical: number | undefined,
	defaultWarning: number,
	defaultCritical: number,
): { warningPct: number; criticalPct: number } {
	const clamp = (value: number | undefined, fallback: number): number =>
		value !== undefined && Number.isFinite(value)
			? Math.max(1, Math.min(99, Math.round(value)))
			: fallback;
	const safeCritical = clamp(critical, defaultCritical);
	const safeWarning = Math.min(clamp(warning, defaultWarning), safeCritical);
	return { warningPct: safeWarning, criticalPct: safeCritical };
}

function sanitizeThresholds(thresholds?: QuotaThresholds): QuotaThresholds {
	const ring = sanitizeThresholdPair(
		thresholds?.ringWarningPct,
		thresholds?.ringCriticalPct,
		DEFAULT_QUOTA_THRESHOLDS.ringWarningPct,
		DEFAULT_QUOTA_THRESHOLDS.ringCriticalPct,
	);
	const fill = sanitizeThresholdPair(
		thresholds?.fillWarningPct,
		thresholds?.fillCriticalPct,
		DEFAULT_QUOTA_THRESHOLDS.fillWarningPct,
		DEFAULT_QUOTA_THRESHOLDS.fillCriticalPct,
	);
	return {
		ringWarningPct: ring.warningPct,
		ringCriticalPct: ring.criticalPct,
		fillWarningPct: fill.warningPct,
		fillCriticalPct: fill.criticalPct,
	};
}

type QuotaWindowRole = "primary" | "secondary" | "unassigned";

export interface PreviewQuotaWindow {
	usedPct: number | null;
	role: QuotaWindowRole;
}

export type PreviewBottleneck =
	| { kind: "none" }
	| { kind: "secondaryCeiling"; remainingPct: number };

export const NO_BOTTLENECK: PreviewBottleneck = { kind: "none" };
export const WEEKLY_BOTTLENECK: PreviewBottleneck = {
	kind: "secondaryCeiling",
	remainingPct: WEEKLY_BOTTLENECK_REMAINING_PCT,
};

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

/** Mirrors the Rust weekly-bottleneck entry rule for live preview values. */
export function shouldShowWeeklyBottleneck(
	primaryUsed: number | null,
	weeklyUsed: number | null,
): boolean {
	const weekly = sanitizePct(weeklyUsed);
	if (weekly === null) return false;
	const weeklyRemaining = 100 - weekly;
	if (weeklyRemaining >= WEEKLY_BOTTLENECK_REMAINING_PCT) return false;
	if (weeklyRemaining === 0) return true;
	const primaryRemaining = 100 - (sanitizePct(primaryUsed) ?? 0);
	return weeklyRemaining * 5 < primaryRemaining;
}

/**
 * Maps primary consumption to outer perimeter pct, compressing the final
 * stretch near the drain threshold (as in Rust). At the default 75% this is
 * the legacy piecewise curve (0..50 linear, 50..70 two sides, 70..75 last side).
 */
function outerGrowPct(pct: number, outerDrainPct: number): number {
	const ONE_SIDE = 100 / 6;
	if (pct <= 50) return pct;
	const midPct = Math.max(51, Math.min(70, outerDrainPct - 5));
	if (pct <= midPct) {
		return 50 + ((pct - 50) / (midPct - 50)) * (2 * ONE_SIDE);
	}
	const span = Math.max(1, outerDrainPct - midPct);
	return 5 * ONE_SIDE + ((pct - midPct) / span) * ONE_SIDE;
}

function toneForPct(
	pct: number,
	warningPct: number,
	criticalPct: number,
): QuotaTone {
	if (pct >= criticalPct) return "critical";
	if (pct >= warningPct) return "warning";
	return "normal";
}

/** Computes a preview plan from 0..N typed windows, mirroring `from_windows`. */
export function quotaIconPlanFromWindows(
	windows: readonly PreviewQuotaWindow[],
	bottleneck: PreviewBottleneck,
	thresholds?: QuotaThresholds,
): QuotaIconPlan {
	const { ringWarningPct, ringCriticalPct, fillWarningPct, fillCriticalPct } =
		sanitizeThresholds(thresholds);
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
	if (primary !== null && primary >= ringCriticalPct) {
		outerPct = Math.max(
			0,
			Math.min(100, ((100 - primary) / (100 - ringCriticalPct)) * 100),
		);
		outerTone = "critical";
		outerTrackTone = "critical";
	} else if (primary !== null && primary > MIN_VISIBLE_PCT) {
		outerPct = Math.max(
			0,
			Math.min(100, outerGrowPct(primary, ringCriticalPct)),
		);
		outerTone = toneForPct(primary, ringWarningPct, ringCriticalPct);
	}

	let innerPct = 0;
	let innerTone: QuotaTone = "normal";
	let innerTrackTone: QuotaTrackTone = "neutral";
	if (secondary !== null && secondary >= fillCriticalPct) {
		innerPct = Math.max(
			0,
			Math.min(100, ((100 - secondary) / (100 - fillCriticalPct)) * 100),
		);
		innerTone = "critical";
		innerTrackTone = "critical";
	} else if (secondary !== null && secondary > MIN_VISIBLE_PCT) {
		innerPct = Math.max(0, Math.min(100, (secondary / fillCriticalPct) * 100));
		innerTone = toneForPct(secondary, fillWarningPct, fillCriticalPct);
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
	thresholds?: QuotaThresholds,
): QuotaIconPlan {
	return quotaIconPlanFromWindows(
		[primaryWindow(primaryUsed), secondaryWindow(secondaryUsed)],
		weeklyBottleneck
			? {
					kind: "secondaryCeiling",
					remainingPct: WEEKLY_BOTTLENECK_REMAINING_PCT,
				}
			: NO_BOTTLENECK,
		thresholds,
	);
}
