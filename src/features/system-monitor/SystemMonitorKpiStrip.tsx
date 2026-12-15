import { useTranslation } from "react-i18next";
import { SectionCard } from "@/components/patterns";
import type { SystemMetricsHistoryPoint } from "@/lib/ipc/system-monitor-schema";
import {
	formatPercent,
	formatRate,
	formatWatts,
} from "@/lib/utils/system-monitor-format";
import { latestNumeric, maxNumeric } from "./system-monitor-charts";

export interface SystemMonitorKpiStripProps {
	points: readonly SystemMetricsHistoryPoint[];
	locale: string;
}

interface KpiDefinition {
	id: string;
	labelKey:
		| "systemMonitor.metricNames.cpu"
		| "systemMonitor.metricNames.ram"
		| "systemMonitor.metricNames.gpu"
		| "systemMonitor.charts.download"
		| "systemMonitor.metricNames.storage"
		| "systemMonitor.metricNames.power";
	dataKey: keyof SystemMetricsHistoryPoint;
	formatter: (value: number, locale: string) => string;
}

const KPI_DEFINITIONS: readonly KpiDefinition[] = [
	{
		id: "cpu",
		labelKey: "systemMonitor.metricNames.cpu",
		dataKey: "cpuPercent",
		formatter: formatPercent,
	},
	{
		id: "ram",
		labelKey: "systemMonitor.metricNames.ram",
		dataKey: "ramPercent",
		formatter: formatPercent,
	},
	{
		id: "gpu",
		labelKey: "systemMonitor.metricNames.gpu",
		dataKey: "gpuPercent",
		formatter: formatPercent,
	},
	{
		id: "download",
		labelKey: "systemMonitor.charts.download",
		dataKey: "netRxBytesPerSec",
		formatter: formatRate,
	},
	{
		id: "storage",
		labelKey: "systemMonitor.metricNames.storage",
		dataKey: "storagePercent",
		formatter: formatPercent,
	},
	{
		id: "power",
		labelKey: "systemMonitor.metricNames.power",
		dataKey: "powerWatts",
		formatter: formatWatts,
	},
];

/** Strip of current-value KPI cards summarized from the loaded history range. */
export function SystemMonitorKpiStrip({
	points,
	locale,
}: SystemMonitorKpiStripProps) {
	const { t } = useTranslation();

	return (
		<div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
			{KPI_DEFINITIONS.map((definition) => {
				const latest = latestNumeric(points, definition.dataKey);
				const max = maxNumeric(points, definition.dataKey);
				return (
					<SectionCard key={definition.id} title={t(definition.labelKey)}>
						<p className="text-2xl font-semibold tabular-nums">
							{definition.formatter(latest ?? Number.NaN, locale)}
						</p>
						<p className="mt-1 text-xs text-muted-foreground tabular-nums">
							{max !== null
								? t("systemMonitor.charts.maxInRange", {
										value: definition.formatter(max, locale),
									})
								: t("systemMonitor.page.sensorUnavailable")}
						</p>
					</SectionCard>
				);
			})}
		</div>
	);
}
