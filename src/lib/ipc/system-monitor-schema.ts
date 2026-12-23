import { z } from "zod";

const cpuMetricsSchema = z.object({
	usagePercent: z.number().nullable(),
	coreCount: z.number().int(),
	loadAvg1m: z.number().nullable(),
	loadAvg5m: z.number().nullable(),
	loadAvg15m: z.number().nullable(),
});

const memoryMetricsSchema = z.object({
	usedBytes: z.number(),
	totalBytes: z.number(),
	usagePercent: z.number(),
});

const gpuMetricsSchema = z.object({
	name: z.string().nullable(),
	usagePercent: z.number().nullable(),
	vramUsedBytes: z.number().nullable(),
	vramTotalBytes: z.number().nullable(),
	temperatureCelsius: z.number().nullable(),
});

const networkMetricsSchema = z.object({
	rxBytesPerSec: z.number().nullable(),
	txBytesPerSec: z.number().nullable(),
});

const storageMetricsSchema = z.object({
	usedBytes: z.number(),
	totalBytes: z.number(),
	usagePercent: z.number(),
	readBytesPerSec: z.number().nullable(),
	writeBytesPerSec: z.number().nullable(),
});

const powerSensorReadingSchema = z.object({
	label: z.string(),
	watts: z.number(),
});

const powerMetricsSchema = z.object({
	totalWatts: z.number(),
	sources: z.array(powerSensorReadingSchema),
});

export const systemMetricsSnapshotSchema = z.object({
	cpu: cpuMetricsSchema.nullable(),
	ram: memoryMetricsSchema.nullable(),
	swap: memoryMetricsSchema.nullable(),
	gpu: gpuMetricsSchema.nullable(),
	network: networkMetricsSchema.nullable(),
	storage: storageMetricsSchema.nullable(),
	power: powerMetricsSchema.nullable(),
});

const systemMetricsHistoryPeaksSchema = z.object({
	cpuPercent: z.number().nullable(),
	ramPercent: z.number().nullable(),
	swapPercent: z.number().nullable(),
	gpuPercent: z.number().nullable(),
	gpuTempCelsius: z.number().nullable(),
	netRxBytesPerSec: z.number().nullable(),
	netTxBytesPerSec: z.number().nullable(),
	storagePercent: z.number().nullable(),
	storageReadBytesPerSec: z.number().nullable(),
	storageWriteBytesPerSec: z.number().nullable(),
	powerWatts: z.number().nullable(),
});

const systemMetricsHistoryPointSchema = z.object({
	timestampMs: z.number(),
	cpuPercent: z.number().nullable(),
	ramPercent: z.number().nullable(),
	ramUsedBytes: z.number().nullable(),
	ramTotalBytes: z.number().nullable(),
	swapPercent: z.number().nullable(),
	swapUsedBytes: z.number().nullable(),
	swapTotalBytes: z.number().nullable(),
	gpuPercent: z.number().nullable(),
	gpuVramUsedBytes: z.number().nullable(),
	gpuVramTotalBytes: z.number().nullable(),
	gpuTempCelsius: z.number().nullable(),
	netRxBytesPerSec: z.number().nullable(),
	netTxBytesPerSec: z.number().nullable(),
	storagePercent: z.number().nullable(),
	storageUsedBytes: z.number().nullable(),
	storageTotalBytes: z.number().nullable(),
	storageReadBytesPerSec: z.number().nullable(),
	storageWriteBytesPerSec: z.number().nullable(),
	powerWatts: z.number().nullable(),
	/** Present when the point stands for more than one sample. */
	peaks: systemMetricsHistoryPeaksSchema.nullable().optional(),
});

export const systemMetricsHistoryResponseSchema = z.object({
	points: z.array(systemMetricsHistoryPointSchema),
	rangeSecs: z.number().int(),
});

export const systemMonitorStorageInfoSchema = z.object({
	sampleCount: z.number().int(),
	dbSizeBytes: z.number(),
	retentionDays: z.number().int(),
	oldestTimestampMs: z.number().nullable(),
	persistent: z.boolean(),
});

export const systemMonitorEnabledSchema = z.boolean();

export type MemoryMetrics = z.infer<typeof memoryMetricsSchema>;
export type SystemMetricsSnapshot = z.infer<typeof systemMetricsSnapshotSchema>;
export type SystemMetricsHistoryPoint = z.infer<
	typeof systemMetricsHistoryPointSchema
>;
export type SystemMetricsHistoryPeaks = z.infer<
	typeof systemMetricsHistoryPeaksSchema
>;
export type SystemMetricsHistoryResponse = z.infer<
	typeof systemMetricsHistoryResponseSchema
>;
export type SystemMonitorStorageInfo = z.infer<
	typeof systemMonitorStorageInfoSchema
>;

export const systemMetricsQueryKey = ["system-metrics"] as const;
export const systemMetricsHistoryQueryKey = (rangeSecs: number) =>
	["system-metrics-history", rangeSecs] as const;
export const systemMonitorStorageQueryKey = ["system-monitor-storage"] as const;
