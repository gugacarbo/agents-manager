import { useSyncExternalStore } from "react";
import { readStoredValue, writeStoredValue } from "@/lib/hooks/stored-value";
import { isTauriRuntime } from "@/lib/ipc/agents";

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
	return parseStored(readStoredValue(key));
}

/** Cache writer registered by the settings UI to update TanStack state on success. */
export type QuotaRefreshCacheWriter = (
	preferences: import("@/lib/ipc/preferences").AppPreferences,
) => void;

let writeGeneration = 0;
let writeChain: Promise<void> = Promise.resolve();

function writeStored(value: QuotaRefreshIntervalMinutes) {
	writeStoredValue(key, value === null ? "off" : String(value));
	window.dispatchEvent(new Event(eventName));
}

/**
 * Persists the polling interval (minutes, or null for off) and notifies this window.
 *
 * On Tauri this also writes through to `AppPreferences.quotaRefreshIntervalMins`
 * so the Rust tray sync loop sleeps on the same configured interval. Writes
 * are serialized on a chain (rapid clicks cannot land out of order), merge
 * onto the freshest persisted preferences via `updateAppPreferences`, and
 * update the TanStack cache on success when a cache writer is supplied.
 * On failure the `localStorage` mirror is rolled back (unless a newer write
 * already superseded it) and the returned promise rejects so callers toast.
 */
export function setQuotaRefreshInterval(
	value: QuotaRefreshIntervalMinutes,
	onPersisted?: QuotaRefreshCacheWriter,
): Promise<void> {
	const normalized = value === null ? null : clampMinutes(value);
	const previous = readQuotaRefreshInterval();
	const generation = ++writeGeneration;
	writeStored(normalized);
	const run = writeChain.then(async () => {
		const { updateAppPreferences } = await import("@/lib/ipc/preferences");
		const saved = await updateAppPreferences((current) => ({
			...current,
			quotaRefreshIntervalMins: normalized,
		}));
		onPersisted?.(saved);
	});
	writeChain = run.then(
		() => undefined,
		() => undefined,
	);
	return run.catch((error: unknown) => {
		if (generation === writeGeneration) {
			writeStored(previous);
		}
		throw error;
	});
}

/**
 * Boot-time reconciliation: the Rust tray loop polls on `preferences.json`, so
 * that value wins over this window's `localStorage` mirror.
 */
export async function syncQuotaRefreshIntervalFromPreferences(): Promise<void> {
	if (!isTauriRuntime()) return;
	const generation = writeGeneration;
	const { getAppPreferences } = await import("@/lib/ipc/preferences");
	const stored = (await getAppPreferences()).quotaRefreshIntervalMins;
	// A change made while reading is newer than what was read.
	if (generation !== writeGeneration) return;
	writeStored(stored === null ? null : clampMinutes(stored));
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
