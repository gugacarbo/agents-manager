import type { QuotaThresholds } from "@/lib/ipc/quota-icon-plan-from-usage";

export type UsageTone = "normal" | "warning" | "critical";

/** Severity of a used percentage (0-100); null means there is no reading. */
export function usageTone(
	usedPercent: number | null,
	warningPct = 75,
	criticalPct = 90,
): UsageTone {
	if (usedPercent === null || usedPercent < Math.min(warningPct, criticalPct))
		return "normal";
	return usedPercent < criticalPct ? "warning" : "critical";
}

/**
 * Severity of a quota window using the user's gauge thresholds: sub-day
 * windows follow the QuotaHexGauge ring, longer ones follow its fill.
 */
export function quotaWindowTone(
	label: string,
	usedPercent: number | null,
	thresholds: QuotaThresholds,
): UsageTone {
	return /^\d+[hm]$/.test(shortWindowLabel(label))
		? usageTone(
				usedPercent,
				thresholds.ringWarningPct,
				thresholds.ringCriticalPct,
			)
		: usageTone(
				usedPercent,
				thresholds.fillWarningPct,
				thresholds.fillCriticalPct,
			);
}

/** Shortens `300m`, `Auto 5h` or `Limit (monthly)` to a column-sized label. */
export function shortWindowLabel(label: string): string {
	const duration = /(\d+)\s*([mhd])\b/.exec(label);
	if (!duration) return label.trim().split(/\s+/)[0] ?? label;
	const amount = Number(duration[1]);
	const unit = duration[2];
	const minutes = amount * (unit === "d" ? 1440 : unit === "h" ? 60 : 1);
	if (minutes > 0 && minutes % 1440 === 0) return `${minutes / 1440}d`;
	if (minutes > 0 && minutes % 60 === 0) return `${minutes / 60}h`;
	return `${minutes}m`;
}

/**
 * Reduces an account's windows to the two that fit the sidebar. Windows that
 * share a duration collapse into the most used one, so a pool close to its
 * limit is never hidden behind a quieter one.
 */
export function summarizeQuotaWindows(
	windows: readonly { label: string; value: number | null }[],
): { label: string; used: number | null }[] {
	const byLabel = new Map<string, number | null>();
	for (const window of windows) {
		const label = shortWindowLabel(window.label);
		const current = byLabel.get(label) ?? null;
		byLabel.set(
			label,
			window.value === null
				? current
				: Math.max(current ?? window.value, window.value),
		);
	}
	return [...byLabel].slice(0, 2).map(([label, used]) => ({ label, used }));
}
