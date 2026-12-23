import type { TFunction } from "i18next";
import type {
	SystemMetricsHistoryPeaks,
	SystemMetricsHistoryPoint,
} from "@/lib/ipc/system-monitor-schema";
import {
	formatPercent,
	formatRate,
	formatTemperature,
	formatWatts,
} from "@/lib/utils/system-monitor-format";
import type { ChartSeriesConfig } from "./SystemMonitorChartCard";

export const TIME_RANGES = [
	{ key: "15m", secs: 900, labelKey: "systemMonitor.page.ranges.15m" },
	{ key: "1h", secs: 3600, labelKey: "systemMonitor.page.ranges.1h" },
	{ key: "6h", secs: 21_600, labelKey: "systemMonitor.page.ranges.6h" },
	{ key: "24h", secs: 86_400, labelKey: "systemMonitor.page.ranges.24h" },
	{ key: "7d", secs: 604_800, labelKey: "systemMonitor.page.ranges.7d" },
	{ key: "30d", secs: 2_592_000, labelKey: "systemMonitor.page.ranges.30d" },
] as const;

export const DEFAULT_RANGE_SECS = 900;
export const MAX_CHART_POINTS = 180;
export const RETENTION_OPTIONS = [1, 7, 30] as const;

export const WEEK_RANGE_SECS = 604_800;

/** Ranges longer than a week are offered only when the retention covers them. */
export function isRangeAvailable(
	rangeSecs: number,
	retentionDays: number | undefined,
): boolean {
	return (
		rangeSecs <= WEEK_RANGE_SECS || rangeSecs <= (retentionDays ?? 0) * 86_400
	);
}

/** Highest reading behind a point, or `null` when the point is a single sample. */
export function peakOf(
	point: SystemMetricsHistoryPoint,
	key: keyof SystemMetricsHistoryPoint,
): number | null {
	return point.peaks?.[key as keyof SystemMetricsHistoryPeaks] ?? null;
}

export interface SystemMonitorChartDefinition {
	id: string;
	title: string;
	series: readonly ChartSeriesConfig[];
	valueFormatter: (value: number) => string;
	yDomain?: [number, number | "auto"];
	meta?: string;
}

export function latestNumeric(
	points: readonly SystemMetricsHistoryPoint[],
	key: keyof SystemMetricsHistoryPoint,
): number | null {
	for (let i = points.length - 1; i >= 0; i--) {
		const value = points[i]?.[key];
		if (typeof value === "number" && Number.isFinite(value)) {
			return value;
		}
	}
	return null;
}

export function maxNumeric(
	points: readonly SystemMetricsHistoryPoint[],
	key: keyof SystemMetricsHistoryPoint,
): number | null {
	let max: number | null = null;
	for (const point of points) {
		const value = peakOf(point, key) ?? point[key];
		if (
			typeof value === "number" &&
			Number.isFinite(value) &&
			(max === null || value > max)
		) {
			max = value;
		}
	}
	return max;
}

/**
 * Inserts an empty point where sampling stopped (app closed), so the chart
 * breaks its line instead of drawing readings that never existed.
 */
export function insertGapPoints(
	points: readonly SystemMetricsHistoryPoint[],
): SystemMetricsHistoryPoint[] {
	const deltas = points
		.slice(1)
		.map((point, i) => point.timestampMs - (points[i]?.timestampMs ?? 0))
		.sort((a, b) => a - b);
	const typical = deltas[Math.floor(deltas.length / 2)] ?? 0;
	return points.flatMap((point, i) => {
		const previous = points[i - 1];
		if (!previous || point.timestampMs - previous.timestampMs <= typical * 3)
			return [point];
		const empty = Object.fromEntries(
			Object.keys(point).map((key) => [key, null]),
		) as unknown as SystemMetricsHistoryPoint;
		return [{ ...empty, timestampMs: previous.timestampMs + typical }, point];
	});
}

/** Builds the 6 chart card specifications for the `/system-monitor` grid. */
export function buildSystemMonitorCharts(
	points: readonly SystemMetricsHistoryPoint[],
	locale: string,
	t: TFunction,
): readonly SystemMonitorChartDefinition[] {
	const percentFormatter = (v: number) => formatPercent(v, locale);
	const rateFormatter = (v: number) => formatRate(v, locale);
	const wattsFormatter = (v: number) => formatWatts(v, locale);

	const latestGpuTemp = latestNumeric(points, "gpuTempCelsius");
	const latestDiskRead = latestNumeric(points, "storageReadBytesPerSec");
	const latestDiskWrite = latestNumeric(points, "storageWriteBytesPerSec");
	const latestCpu = latestNumeric(points, "cpuPercent");
	const latestRam = latestNumeric(points, "ramPercent");
	const latestGpu = latestNumeric(points, "gpuPercent");
	const latestDownload = latestNumeric(points, "netRxBytesPerSec");
	const latestPower = latestNumeric(points, "powerWatts");

	const currentMeta = (
		label: string,
		value: number | null,
		formatter: (value: number) => string,
	): string | undefined =>
		value !== null
			? t("systemMonitor.charts.currentValue", {
					label,
					value: formatter(value),
				})
			: undefined;

	return [
		{
			id: "cpu",
			title: t("systemMonitor.charts.cpuTitle"),
			series: [
				{
					dataKey: "cpuPercent",
					label: t("systemMonitor.metricNames.cpu"),
					strokeClassName: "stroke-primary fill-primary/25",
					dotClassName: "bg-primary",
				},
			],
			valueFormatter: percentFormatter,
			yDomain: [0, 100],
			meta: currentMeta(
				t("systemMonitor.metricNames.cpu"),
				latestCpu,
				percentFormatter,
			),
		},
		{
			id: "memory",
			title: t("systemMonitor.charts.memoryTitle"),
			series: [
				{
					dataKey: "ramPercent",
					label: t("systemMonitor.metricNames.ram"),
					strokeClassName: "stroke-primary fill-primary/25",
					dotClassName: "bg-primary",
				},
				{
					dataKey: "swapPercent",
					label: t("systemMonitor.metricNames.swap"),
					strokeClassName:
						"stroke-success-foreground fill-success-foreground/20",
					dotClassName: "bg-success-foreground",
					strokeDasharray: "6 4",
				},
			],
			valueFormatter: percentFormatter,
			yDomain: [0, 100],
			meta: currentMeta(
				t("systemMonitor.metricNames.ram"),
				latestRam,
				percentFormatter,
			),
		},
		{
			id: "gpu",
			title: t("systemMonitor.charts.gpuTitle"),
			series: [
				{
					dataKey: "gpuPercent",
					label: t("systemMonitor.metricNames.gpu"),
					strokeClassName: "stroke-primary fill-primary/25",
					dotClassName: "bg-primary",
				},
			],
			valueFormatter: percentFormatter,
			yDomain: [0, 100],
			meta: [
				currentMeta(
					t("systemMonitor.metricNames.gpu"),
					latestGpu,
					percentFormatter,
				),
				latestGpuTemp !== null
					? t("systemMonitor.tooltip.temperature", {
							temp: formatTemperature(latestGpuTemp, locale),
						})
					: undefined,
			]
				.filter((entry): entry is string => Boolean(entry))
				.join(" · "),
		},
		{
			id: "network",
			title: t("systemMonitor.charts.networkTitle"),
			series: [
				{
					dataKey: "netRxBytesPerSec",
					label: t("systemMonitor.charts.download"),
					strokeClassName: "stroke-primary fill-primary/25",
					dotClassName: "bg-primary",
				},
				{
					dataKey: "netTxBytesPerSec",
					label: t("systemMonitor.charts.upload"),
					strokeClassName:
						"stroke-success-foreground fill-success-foreground/20",
					dotClassName: "bg-success-foreground",
					strokeDasharray: "6 4",
				},
			],
			valueFormatter: rateFormatter,
			meta: currentMeta(
				t("systemMonitor.charts.download"),
				latestDownload,
				rateFormatter,
			),
		},
		{
			id: "storage",
			title: t("systemMonitor.charts.storageTitle"),
			series: [
				{
					dataKey: "storagePercent",
					label: t("systemMonitor.metricNames.storage"),
					strokeClassName: "stroke-primary fill-primary/25",
					dotClassName: "bg-primary",
				},
			],
			valueFormatter: percentFormatter,
			yDomain: [0, 100],
			meta:
				latestDiskRead !== null && latestDiskWrite !== null
					? t("systemMonitor.tooltip.diskIo", {
							read: formatRate(latestDiskRead, locale),
							write: formatRate(latestDiskWrite, locale),
						})
					: undefined,
		},
		{
			id: "power",
			title: t("systemMonitor.charts.powerTitle"),
			series: [
				{
					dataKey: "powerWatts",
					label: t("systemMonitor.metricNames.power"),
					strokeClassName: "stroke-primary fill-primary/25",
					dotClassName: "bg-primary",
				},
			],
			valueFormatter: wattsFormatter,
			meta: currentMeta(
				t("systemMonitor.metricNames.power"),
				latestPower,
				wattsFormatter,
			),
		},
	];
}
