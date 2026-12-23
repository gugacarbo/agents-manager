import { useEffect, useSyncExternalStore } from "react";
import { toast } from "sonner";
import { i18n } from "@/lib/i18n";
import {
	getSystemMonitorEnabled,
	listenSystemMonitorEnabledChanged,
	migrateSystemMonitorEnabled,
	saveSystemMonitorEnabled,
} from "@/lib/ipc/system-monitor";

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

/**
 * The on/off switch lives in the backend, so the recorder knows it before any window opens.
 * `confirmedEnabled` is the last value the backend reported or accepted. While a save made in
 * this window is pending, `requestedEnabled` is shown instead.
 */
let confirmedEnabled = DEFAULT_SYSTEM_MONITOR_PREFERENCES.enabled;
let requestedEnabled = confirmedEnabled;
let pendingSaves = 0;
/** Grows with every newer value, so that an older backend answer can be told apart. */
let enabledRevision = 0;
let backendEnabled = confirmedEnabled;
let listening: Promise<unknown> | undefined;
let hydration: Promise<void> | undefined;
/** Saves run one after another, so the last switch made is the one the backend keeps. */
let enabledSaves: Promise<void> = Promise.resolve();

let cachedRaw: string | null | undefined;
let cachedEnabled = backendEnabled;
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

/** Reads the `enabled` flag kept in localStorage by earlier versions, if it is a valid one. */
function readLegacyEnabled(raw: string | null): boolean | undefined {
	if (raw === null) {
		return undefined;
	}
	try {
		const parsed: unknown = JSON.parse(raw);
		if (!isPlainRecord(parsed) || typeof parsed.enabled !== "boolean") {
			return undefined;
		}
		return parsed.enabled;
	} catch {
		return undefined;
	}
}

/** Removes the legacy `enabled` flag once it has been handed to the backend. */
function dropLegacyEnabled(raw: string): void {
	try {
		const parsed: unknown = JSON.parse(raw);
		if (!isPlainRecord(parsed)) {
			return;
		}
		const { enabled: _legacy, ...rest } = parsed;
		localStorage.setItem(STORAGE_KEY, JSON.stringify(rest));
	} catch {
		/* Leaving the old value in place is harmless: the backend value wins. */
	}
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
	if (raw === cachedRaw && backendEnabled === cachedEnabled) {
		return cachedSnapshot;
	}
	cachedRaw = raw;
	cachedEnabled = backendEnabled;
	cachedSnapshot = { ...parsePreferences(raw), enabled: backendEnabled };
	return cachedSnapshot;
}

function notifySubscribers(): void {
	if (typeof window !== "undefined") {
		window.dispatchEvent(new Event(EVENT_NAME));
	}
}

/** Stores the appearance preferences. The on/off switch is not stored here. */
function writePreferences(next: SystemMonitorPreferences): void {
	const { enabled: _enabled, ...stored } = next;
	const serialized = JSON.stringify(stored);
	try {
		localStorage.setItem(STORAGE_KEY, serialized);
		cachedRaw = serialized;
		cachedSnapshot = next;
	} catch {
		/* Ignore storage failures in restricted or non-persistent environments. */
	}
	notifySubscribers();
}

function publishEnabled(): void {
	const enabled = pendingSaves > 0 ? requestedEnabled : confirmedEnabled;
	if (backendEnabled === enabled) {
		return;
	}
	backendEnabled = enabled;
	notifySubscribers();
}

function confirmEnabled(enabled: boolean): void {
	confirmedEnabled = enabled;
	enabledRevision += 1;
	publishEnabled();
}

/** Follows the switch changes made by any window. Subscribes once for the life of the window. */
function followEnabledChanges(): Promise<unknown> {
	listening ??= listenSystemMonitorEnabledChanged(confirmEnabled).catch(() => {
		listening = undefined;
	});
	return listening;
}

async function loadBackendEnabled(): Promise<void> {
	// Subscribe before reading, so that no change falls between the two.
	await followEnabledChanges();
	const raw = readRawStorage();
	const legacy = readLegacyEnabled(raw);
	const revision = enabledRevision;
	const enabled =
		legacy === undefined
			? await getSystemMonitorEnabled()
			: await migrateSystemMonitorEnabled(legacy);
	// A switch made or announced while this was being read is newer than the answer.
	if (revision === enabledRevision) {
		confirmEnabled(enabled);
	}
	if (legacy !== undefined && raw !== null) {
		dropLegacyEnabled(raw);
	}
}

/**
 * Loads the on/off switch from the backend once. A value that earlier versions kept in
 * localStorage is handed to the backend first; a value saved there already is never overridden.
 */
export function hydrateSystemMonitorEnabled(): Promise<void> {
	if (!hydration) {
		hydration = loadBackendEnabled().catch((err: unknown) => {
			hydration = undefined;
			throw err;
		});
	}
	return hydration;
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
	useEffect(() => {
		hydrateSystemMonitorEnabled().catch(() => {
			/* The default stays in use until the backend can be read. */
		});
	}, []);
	return useSyncExternalStore(
		subscribe,
		getSnapshot,
		() => DEFAULT_SYSTEM_MONITOR_PREFERENCES,
	);
}

/**
 * Enables or disables background collection and the sidebar widget. The switch changes at once;
 * if saving it fails, it goes back to the backend's value and the error is shown.
 */
export function setSystemMonitorEnabled(enabled: boolean): void {
	requestedEnabled = enabled;
	pendingSaves += 1;
	publishEnabled();
	enabledSaves = enabledSaves.then(() => saveEnabled(enabled));
}

async function saveEnabled(enabled: boolean): Promise<void> {
	const revision = enabledRevision;
	try {
		await saveSystemMonitorEnabled(enabled);
		// An announcement received during the save already carries the newest value.
		if (revision === enabledRevision) {
			confirmEnabled(enabled);
		}
	} catch (err) {
		toast.error(i18n.t("systemMonitor.saveError"), {
			description: err instanceof Error ? err.message : String(err),
		});
	} finally {
		pendingSaves -= 1;
		publishEnabled();
	}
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
