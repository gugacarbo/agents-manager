import { useSyncExternalStore } from "react";
import { isTauriRuntime } from "@/lib/ipc/agents";
import {
	DEFAULT_QUOTA_THRESHOLDS,
	type QuotaThresholds,
	sanitizeThresholdPair,
} from "@/lib/ipc/quota-icon-plan-from-usage";

const key = "agents-manager-quota-gauge-thresholds";
const eventName = "quota-gauge-thresholds-change";

/** Shared gauge thresholds (ring × fill, warning × critical) from the Rust `QuotaThresholds`. */
export type GaugeThresholds = QuotaThresholds;

/**
 * Defaults mirror the legacy fixed tiers of `QuotaIconPlan`
 * (`crates/claude-accounts/src/quota_icon.rs`): the ring warns/drains at
 * 75% used, the fill warns at 75% and drains at 90%.
 */
const DEFAULT_GAUGE_THRESHOLDS: GaugeThresholds = {
	...DEFAULT_QUOTA_THRESHOLDS,
};

function cloneThresholds(thresholds: GaugeThresholds): GaugeThresholds {
	return { ...thresholds };
}

function normalizePair(
	value: unknown,
	defaultWarning: number,
	defaultCritical: number,
): { warningPct: number; criticalPct: number } {
	const source =
		value !== null && typeof value === "object"
			? (value as Partial<Record<"warningPct" | "criticalPct", unknown>>)
			: {};
	const num = (raw: unknown): number | undefined =>
		typeof raw === "number" ? raw : undefined;
	return sanitizeThresholdPair(
		num(source.warningPct),
		num(source.criticalPct),
		defaultWarning,
		defaultCritical,
	);
}

/**
 * Normalizes the shared thresholds: each window's pair is integer percents
 * in 1..=99 with warning at or below critical. Missing/non-finite fields
 * fall back to the defaults.
 */
export function normalizeGaugeThresholds(value: unknown): GaugeThresholds {
	const source =
		value !== null && typeof value === "object"
			? (value as Partial<Record<keyof GaugeThresholds, unknown>>)
			: {};
	const ring = normalizePair(
		{
			warningPct: source.ringWarningPct,
			criticalPct: source.ringCriticalPct,
		},
		DEFAULT_GAUGE_THRESHOLDS.ringWarningPct,
		DEFAULT_GAUGE_THRESHOLDS.ringCriticalPct,
	);
	const fill = normalizePair(
		{
			warningPct: source.fillWarningPct,
			criticalPct: source.fillCriticalPct,
		},
		DEFAULT_GAUGE_THRESHOLDS.fillWarningPct,
		DEFAULT_GAUGE_THRESHOLDS.fillCriticalPct,
	);
	return {
		ringWarningPct: ring.warningPct,
		ringCriticalPct: ring.criticalPct,
		fillWarningPct: fill.warningPct,
		fillCriticalPct: fill.criticalPct,
	};
}

function parseQuotaGaugeThresholds(value: string | null): GaugeThresholds {
	if (value === null) return cloneThresholds(DEFAULT_GAUGE_THRESHOLDS);
	try {
		return normalizeGaugeThresholds(JSON.parse(value) as unknown);
	} catch {
		return cloneThresholds(DEFAULT_GAUGE_THRESHOLDS);
	}
}

let cacheRaw: string | null | undefined;
let cacheValue: GaugeThresholds = DEFAULT_GAUGE_THRESHOLDS;

/** Returns the current thresholds (defaults filled in) without subscribing. */
export function getQuotaGaugeThresholds(): GaugeThresholds {
	return readQuotaGaugeThresholds();
}

/** Whether the given thresholds differ from the defaults (i.e. the user customized them). */
export function isCustomGaugeThresholds(thresholds: GaugeThresholds): boolean {
	const d = DEFAULT_GAUGE_THRESHOLDS;
	return (
		thresholds.ringWarningPct !== d.ringWarningPct ||
		thresholds.ringCriticalPct !== d.ringCriticalPct ||
		thresholds.fillWarningPct !== d.fillWarningPct ||
		thresholds.fillCriticalPct !== d.fillCriticalPct
	);
}

function readQuotaGaugeThresholds(): GaugeThresholds {
	let raw: string | null;
	try {
		raw = localStorage.getItem(key);
	} catch {
		raw = null;
	}
	if (raw !== cacheRaw) {
		cacheRaw = raw;
		cacheValue = parseQuotaGaugeThresholds(raw);
	}
	return cacheValue;
}

/** Returns the shared gauge thresholds, reactive to changes in this tab and across tabs. */
export function useQuotaGaugeThresholds(): GaugeThresholds {
	return useSyncExternalStore(
		subscribe,
		readQuotaGaugeThresholds,
		() => DEFAULT_GAUGE_THRESHOLDS,
	);
}

function subscribe(callback: () => void) {
	window.addEventListener(eventName, callback);
	window.addEventListener("storage", callback);
	return () => {
		window.removeEventListener(eventName, callback);
		window.removeEventListener("storage", callback);
	};
}

function persist(thresholds: GaugeThresholds) {
	try {
		localStorage.setItem(key, JSON.stringify(thresholds));
	} catch {
		/* Storage unavailable (private mode, quota) — keep in-memory state only. */
	}
	window.dispatchEvent(new Event(eventName));
}

function syncTrayThresholds(thresholds: GaugeThresholds) {
	void syncTrayGaugeThresholdsImpl(thresholds)?.catch(() => {
		/* Ignore IPC sync failures in non-desktop or test environments. */
	});
}

/** Persists the shared gauge thresholds, merging over the current values. */
export function setGaugeThresholds(thresholds: Partial<GaugeThresholds>): void {
	const current = readQuotaGaugeThresholds();
	const next = normalizeGaugeThresholds({ ...current, ...thresholds });
	persist(next);
	syncTrayThresholds(next);
}

/** Restores the shared gauge thresholds to the defaults. */
export function resetGaugeThresholds(): void {
	const next = cloneThresholds(DEFAULT_GAUGE_THRESHOLDS);
	persist(next);
	syncTrayThresholds(next);
}

let traySync: ((thresholds: GaugeThresholds) => Promise<void>) | null = null;

function syncTrayGaugeThresholdsImpl(
	thresholds: GaugeThresholds,
): Promise<void> | null {
	if (!isTauriRuntime()) return null;
	if (!traySync) return null;
	return traySync(thresholds);
}

/** Registers the tray IPC sync used after every threshold change (set once at boot). */
export function registerTrayGaugeThresholdSync(
	sync: (thresholds: GaugeThresholds) => Promise<void>,
): void {
	traySync = sync;
}
