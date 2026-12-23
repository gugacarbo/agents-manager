import { listen } from "@tauri-apps/api/event";
import { commands } from "@/bindings/tauri";
import { isTauriRuntime } from "./agents";
import { formatCoreError } from "./ipc-errors";
import {
	type SystemMetricsHistoryResponse,
	type SystemMetricsSnapshot,
	type SystemMonitorStorageInfo,
	systemMetricsHistoryResponseSchema,
	systemMetricsSnapshotSchema,
	systemMonitorEnabledSchema,
	systemMonitorStorageInfoSchema,
} from "./system-monitor-schema";

const EMPTY_SNAPSHOT: SystemMetricsSnapshot = {
	cpu: null,
	ram: null,
	swap: null,
	gpu: null,
	network: null,
	storage: null,
	power: null,
};

const EMPTY_STORAGE_INFO: SystemMonitorStorageInfo = {
	sampleCount: 0,
	dbSizeBytes: 0,
	retentionDays: 7,
	oldestTimestampMs: null,
	persistent: true,
};

export async function getSystemMetrics(): Promise<SystemMetricsSnapshot> {
	if (!isTauriRuntime()) {
		return EMPTY_SNAPSHOT;
	}

	try {
		const raw = await commands.getSystemMetrics();
		return systemMetricsSnapshotSchema.parse(raw);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function getSystemMetricsHistory(
	rangeSecs: number,
	maxPoints = 180,
): Promise<SystemMetricsHistoryResponse> {
	if (!isTauriRuntime()) {
		return { points: [], rangeSecs };
	}

	try {
		const raw = await commands.getSystemMetricsHistory(rangeSecs, maxPoints);
		return systemMetricsHistoryResponseSchema.parse(raw);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function getSystemMonitorStorageInfo(): Promise<SystemMonitorStorageInfo> {
	if (!isTauriRuntime()) {
		return EMPTY_STORAGE_INFO;
	}

	try {
		const raw = await commands.getSystemMonitorStorageInfo();
		return systemMonitorStorageInfoSchema.parse(raw);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function setSystemMonitorRetention(
	retentionDays: number,
): Promise<SystemMonitorStorageInfo> {
	if (!isTauriRuntime()) {
		return { ...EMPTY_STORAGE_INFO, retentionDays };
	}

	try {
		const raw = await commands.setSystemMonitorRetention(retentionDays);
		return systemMonitorStorageInfoSchema.parse(raw);
	} catch (err) {
		throw formatCoreError(err);
	}
}

export async function clearSystemMonitorHistory(): Promise<SystemMonitorStorageInfo> {
	if (!isTauriRuntime()) {
		return EMPTY_STORAGE_INFO;
	}

	try {
		const raw = await commands.clearSystemMonitorHistory();
		return systemMonitorStorageInfoSchema.parse(raw);
	} catch (err) {
		throw formatCoreError(err);
	}
}

/** Returns whether background system monitor collection is switched on. */
export async function getSystemMonitorEnabled(): Promise<boolean> {
	if (!isTauriRuntime()) {
		return true;
	}

	try {
		return systemMonitorEnabledSchema.parse(
			await commands.getSystemMonitorEnabled(),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

/** Saves the on/off switch. Rejects, and leaves the backend unchanged, when the save fails. */
export async function saveSystemMonitorEnabled(
	enabled: boolean,
): Promise<boolean> {
	if (!isTauriRuntime()) {
		return enabled;
	}

	try {
		return systemMonitorEnabledSchema.parse(
			await commands.setSystemMonitorEnabled(enabled),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

/** Hands the switch kept by earlier versions to the backend. Returns the value in effect. */
export async function migrateSystemMonitorEnabled(
	enabled: boolean,
): Promise<boolean> {
	if (!isTauriRuntime()) {
		return enabled;
	}

	try {
		return systemMonitorEnabledSchema.parse(
			await commands.migrateSystemMonitorEnabled(enabled),
		);
	} catch (err) {
		throw formatCoreError(err);
	}
}

/** Backend notification, sent to every window, that the on/off switch was saved. */
export async function listenSystemMonitorEnabledChanged(
	onChange: (enabled: boolean) => void,
): Promise<() => void> {
	if (!isTauriRuntime()) return () => {};
	return listen("system-monitor-enabled-changed", (event) => {
		const parsed = systemMonitorEnabledSchema.safeParse(event.payload);
		if (parsed.success) onChange(parsed.data);
	});
}
