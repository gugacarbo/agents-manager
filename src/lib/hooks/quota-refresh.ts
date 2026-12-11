import { useSyncExternalStore } from "react";

const key = "agents-manager-quota-refresh-interval";
const eventName = "quota-refresh-interval-change";

export const QUOTA_REFRESH_DEFAULT_MINUTES = 3;
export const QUOTA_REFRESH_MIN_MINUTES = 1;
export const QUOTA_REFRESH_MAX_MINUTES = 120;

/** Minutes between automatic quota refreshes, or null when polling is disabled. */
export type QuotaRefreshIntervalMinutes = number | null;

function clampMinutes(value: number): number {
	return Math.min(
		QUOTA_REFRESH_MAX_MINUTES,
		Math.max(QUOTA_REFRESH_MIN_MINUTES, Math.round(value)),
	);
}

function parseStored(value: string | null): QuotaRefreshIntervalMinutes {
	if (value === null) return QUOTA_REFRESH_DEFAULT_MINUTES;
	if (value === "off") return null;
	const parsed = Number(value);
	return Number.isFinite(parsed)
		? clampMinutes(parsed)
		: QUOTA_REFRESH_DEFAULT_MINUTES;
}

function readQuotaRefreshInterval(): QuotaRefreshIntervalMinutes {
	try {
		return parseStored(localStorage.getItem(key));
	} catch {
		return QUOTA_REFRESH_DEFAULT_MINUTES;
	}
}

/** Persists the polling interval (minutes, or null for off) and notifies this window. */
export function setQuotaRefreshInterval(value: QuotaRefreshIntervalMinutes) {
	const normalized = value === null ? null : clampMinutes(value);
	localStorage.setItem(key, normalized === null ? "off" : String(normalized));
	window.dispatchEvent(new Event(eventName));
}

function subscribe(callback: () => void) {
	window.addEventListener(eventName, callback);
	window.addEventListener("storage", callback);
	return () => {
		window.removeEventListener(eventName, callback);
		window.removeEventListener("storage", callback);
	};
}

export function useQuotaRefreshInterval(): QuotaRefreshIntervalMinutes {
	return useSyncExternalStore(
		subscribe,
		readQuotaRefreshInterval,
		() => QUOTA_REFRESH_DEFAULT_MINUTES as QuotaRefreshIntervalMinutes,
	);
}

/** TanStack Query `refetchInterval` for the preference: ms, or false when off. */
export function quotaRefetchInterval(
	minutes: QuotaRefreshIntervalMinutes,
): number | false {
	return minutes === null ? false : minutes * 60_000;
}
