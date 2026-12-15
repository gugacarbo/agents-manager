import { commands } from "@/bindings/tauri";
import { isTauriRuntime } from "./agents";
import { formatCoreError } from "./ipc-errors";
import {
	type SystemMetricsHistoryResponse,
	type SystemMetricsSnapshot,
	type SystemMonitorStorageInfo,
	systemMetricsHistoryResponseSchema,
	systemMetricsSnapshotSchema,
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
