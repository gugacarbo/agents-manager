import { useSyncExternalStore } from "react";

export type SystemMonitorMetricKey =
	| "cpu"
	| "ram"
	| "swap"
	| "gpu"
	| "network"
	| "storage"
	| "power";

export const SYSTEM_MONITOR_METRICS: readonly SystemMonitorMetricKey[] = [
	"cpu",
	"ram",
	"swap",
	"gpu",
	"network",
	"storage",
	"power",
];

export type SystemMonitorIntervalMs = 1000 | 2000 | 5000 | 10000;

export const SYSTEM_MONITOR_INTERVALS: readonly SystemMonitorIntervalMs[] = [
	1000, 2000, 5000, 10000,
];

export interface SystemMonitorPreferences {
	enabled: boolean;
	collapsed: boolean;
	intervalMs: SystemMonitorIntervalMs;
	metrics: Record<SystemMonitorMetricKey, boolean>;
}

export const DEFAULT_SYSTEM_MONITOR_PREFERENCES: SystemMonitorPreferences = {
	enabled: true,
	collapsed: false,
	intervalMs: 2000,
	metrics: {
		cpu: true,
		ram: true,
		swap: true,
		gpu: true,
		network: true,
		storage: true,
		power: true,
	},
};

const STORAGE_KEY = "agents-manager-system-monitor-preferences";
const EVENT_NAME = "system-monitor-preferences-change";

let cachedRaw: string | null | undefined;
let cachedSnapshot: SystemMonitorPreferences =
	DEFAULT_SYSTEM_MONITOR_PREFERENCES;

function isPlainRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isSystemMonitorIntervalMs(
	value: unknown,
): value is SystemMonitorIntervalMs {
	return (
		typeof value === "number" &&
		(SYSTEM_MONITOR_INTERVALS as readonly number[]).includes(value)
	);
}

function parsePreferences(raw: string | null): SystemMonitorPreferences {
	if (raw === null) {
		return DEFAULT_SYSTEM_MONITOR_PREFERENCES;
	}
	try {
		const parsed: unknown = JSON.parse(raw);
		if (!isPlainRecord(parsed)) {
			return DEFAULT_SYSTEM_MONITOR_PREFERENCES;
		}
		const rawMetrics = isPlainRecord(parsed.metrics) ? parsed.metrics : {};
		const metrics = {} as Record<SystemMonitorMetricKey, boolean>;
		for (const metric of SYSTEM_MONITOR_METRICS) {
			const candidate = rawMetrics[metric];
			metrics[metric] =
				typeof candidate === "boolean"
					? candidate
					: DEFAULT_SYSTEM_MONITOR_PREFERENCES.metrics[metric];
		}
		return {
			enabled:
				typeof parsed.enabled === "boolean"
					? parsed.enabled
					: DEFAULT_SYSTEM_MONITOR_PREFERENCES.enabled,
			collapsed:
				typeof parsed.collapsed === "boolean"
					? parsed.collapsed
					: DEFAULT_SYSTEM_MONITOR_PREFERENCES.collapsed,
			intervalMs: isSystemMonitorIntervalMs(parsed.intervalMs)
				? parsed.intervalMs
				: DEFAULT_SYSTEM_MONITOR_PREFERENCES.intervalMs,
			metrics,
		};
	} catch {
		return DEFAULT_SYSTEM_MONITOR_PREFERENCES;
	}
}

function readRawStorage(): string | null {
	try {
		return localStorage.getItem(STORAGE_KEY);
	} catch {
		return null;
	}
}

function getSnapshot(): SystemMonitorPreferences {
	const raw = readRawStorage();
	if (raw === cachedRaw) {
		return cachedSnapshot;
	}
	cachedRaw = raw;
	cachedSnapshot = parsePreferences(raw);
	return cachedSnapshot;
}

function writePreferences(next: SystemMonitorPreferences): void {
	const serialized = JSON.stringify(next);
	try {
		localStorage.setItem(STORAGE_KEY, serialized);
		cachedRaw = serialized;
		cachedSnapshot = next;
	} catch {
		/* Ignore storage failures in restricted or non-persistent environments. */
	}
	if (typeof window !== "undefined") {
		window.dispatchEvent(new Event(EVENT_NAME));
	}
}

function subscribe(callback: () => void): () => void {
	if (typeof window === "undefined") {
		return () => {};
	}
	const handleStorage = (event: StorageEvent) => {
		if (event.key === null || event.key === STORAGE_KEY) {
			callback();
		}
	};
	window.addEventListener(EVENT_NAME, callback);
	window.addEventListener("storage", handleStorage);
	return () => {
		window.removeEventListener(EVENT_NAME, callback);
		window.removeEventListener("storage", handleStorage);
	};
}

/** Subscribes to persisted system monitor preferences in localStorage. */
export function useSystemMonitorPreferences(): SystemMonitorPreferences {
	return useSyncExternalStore(
		subscribe,
		getSnapshot,
		() => DEFAULT_SYSTEM_MONITOR_PREFERENCES,
	);
}

/** Enables or disables the sidebar system monitor widget and polling. */
export function setSystemMonitorEnabled(enabled: boolean): void {
	const current = getSnapshot();
	writePreferences({
		...current,
		enabled,
	});
}

/** Collapses or expands the sidebar monitor block (icon-and-bar compact mode). */
export function setSystemMonitorCollapsed(collapsed: boolean): void {
	const current = getSnapshot();
	writePreferences({
		...current,
		collapsed,
	});
}

/** Toggles visibility of a single telemetry metric row. */
export function setSystemMonitorMetric(
	metric: SystemMonitorMetricKey,
	visible: boolean,
): void {
	const current = getSnapshot();
	writePreferences({
		...current,
		metrics: {
			...current.metrics,
			[metric]: visible,
		},
	});
}

/** Persists a validated polling interval in milliseconds. */
export function setSystemMonitorInterval(
	intervalMs: SystemMonitorIntervalMs,
): void {
	const current = getSnapshot();
	const normalized = isSystemMonitorIntervalMs(intervalMs)
		? intervalMs
		: DEFAULT_SYSTEM_MONITOR_PREFERENCES.intervalMs;
	writePreferences({
		...current,
		intervalMs: normalized,
	});
}

/** Returns true when at least one system monitor metric is enabled. */
export function hasAnyEnabledMetric(prefs: SystemMonitorPreferences): boolean {
	return SYSTEM_MONITOR_METRICS.some((metric) => prefs.metrics[metric]);
}
