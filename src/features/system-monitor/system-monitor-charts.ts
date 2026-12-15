import type { TFunction } from "i18next";
import type { SystemMetricsHistoryPoint } from "@/lib/ipc/system-monitor-schema";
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
] as const;

export const DEFAULT_RANGE_SECS = 900;
export const MAX_CHART_POINTS = 180;
export const RETENTION_OPTIONS = [1, 7, 30] as const;

export interface SystemMonitorChartDefinition {
	id: string;
	title: string;
	series: readonly ChartSeriesConfig[];
	valueFormatter: (value: number) => string;
	yDomain?: [number, number | "auto"];
	meta?: string;
}

function latestNumeric(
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

	return [
		{
			id: "cpu",
			title: t("systemMonitor.charts.cpuTitle"),
			series: [
				{
					dataKey: "cpuPercent",
					label: t("systemMonitor.metricNames.cpu"),
					strokeClassName: "stroke-primary fill-primary/15",
					dotClassName: "bg-primary",
				},
			],
			valueFormatter: percentFormatter,
			yDomain: [0, 100],
		},
		{
			id: "memory",
			title: t("systemMonitor.charts.memoryTitle"),
			series: [
				{
					dataKey: "ramPercent",
					label: t("systemMonitor.metricNames.ram"),
					strokeClassName: "stroke-primary fill-primary/15",
					dotClassName: "bg-primary",
				},
				{
					dataKey: "swapPercent",
					label: t("systemMonitor.metricNames.swap"),
					strokeClassName:
						"stroke-success-foreground fill-success-foreground/15",
					dotClassName: "bg-success-foreground",
				},
			],
			valueFormatter: percentFormatter,
			yDomain: [0, 100],
		},
		{
			id: "gpu",
			title: t("systemMonitor.charts.gpuTitle"),
			series: [
				{
					dataKey: "gpuPercent",
					label: t("systemMonitor.metricNames.gpu"),
					strokeClassName: "stroke-primary fill-primary/15",
					dotClassName: "bg-primary",
				},
			],
			valueFormatter: percentFormatter,
			yDomain: [0, 100],
			meta:
				latestGpuTemp !== null
					? t("systemMonitor.tooltip.temperature", {
							temp: formatTemperature(latestGpuTemp, locale),
						})
					: undefined,
		},
		{
			id: "network",
			title: t("systemMonitor.charts.networkTitle"),
			series: [
				{
					dataKey: "netRxBytesPerSec",
					label: t("systemMonitor.charts.download"),
					strokeClassName: "stroke-primary fill-primary/15",
					dotClassName: "bg-primary",
				},
				{
					dataKey: "netTxBytesPerSec",
					label: t("systemMonitor.charts.upload"),
					strokeClassName:
						"stroke-success-foreground fill-success-foreground/15",
					dotClassName: "bg-success-foreground",
				},
			],
			valueFormatter: rateFormatter,
		},
		{
			id: "storage",
			title: t("systemMonitor.charts.storageTitle"),
			series: [
				{
					dataKey: "storagePercent",
					label: t("systemMonitor.metricNames.storage"),
					strokeClassName: "stroke-primary fill-primary/15",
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
					strokeClassName: "stroke-primary fill-primary/15",
					dotClassName: "bg-primary",
				},
			],
			valueFormatter: wattsFormatter,
		},
	];
}
