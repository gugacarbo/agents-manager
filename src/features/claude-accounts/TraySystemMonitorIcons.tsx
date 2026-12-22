import { useQuery } from "@tanstack/react-query";
import {
	ArrowLeftRight,
	Cpu,
	Gpu,
	HardDrive,
	type LucideIcon,
	MemoryStick,
	Network,
	Zap,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { Progress } from "@/components/ui/progress";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import {
	SYSTEM_MONITOR_METRICS,
	type SystemMonitorMetricKey,
	useSystemMonitorPreferences,
} from "@/lib/hooks/system-monitor-preferences";
import { getSystemMetrics } from "@/lib/ipc/system-monitor";
import { systemMetricsQueryKey } from "@/lib/ipc/system-monitor-schema";
import { buildSystemMonitorRow } from "@/lib/utils/system-monitor-rows";

const METRIC_ICONS: Record<SystemMonitorMetricKey, LucideIcon> = {
	cpu: Cpu,
	ram: MemoryStick,
	swap: ArrowLeftRight,
	gpu: Gpu,
	network: Network,
	storage: HardDrive,
	power: Zap,
};

/** Compact icons and current readings for the system monitor metrics enabled by the user. */
export function TraySystemMonitorIcons() {
	const { t, i18n } = useTranslation();
	const preferences = useSystemMonitorPreferences();
	const { data, isError } = useQuery({
		queryKey: systemMetricsQueryKey,
		queryFn: getSystemMetrics,
		enabled: preferences.enabled,
		refetchInterval: preferences.intervalMs,
		refetchIntervalInBackground: false,
		refetchOnWindowFocus: false,
		retry: false,
	});
	const rows = SYSTEM_MONITOR_METRICS.filter(
		(metric) => preferences.enabled && preferences.metrics[metric],
	).map((metric) =>
		buildSystemMonitorRow(
			metric,
			data,
			i18n.resolvedLanguage ?? i18n.language,
			t,
		),
	);

	return (
		<section
			aria-label={t("accounts.claude.trayHeader.monitorIcons")}
			className="border-b border-border px-2 py-1.5"
		>
			{isError ? (
				<p className="px-1 text-2xs text-muted-foreground">
					{t("systemMonitor.error")}
				</p>
			) : rows.length === 0 ? (
				<p className="px-1 text-2xs text-muted-foreground">
					{t("accounts.claude.trayHeader.noMonitorIcons")}
				</p>
			) : (
				<div className="grid grid-cols-4 gap-x-1 gap-y-1">
					{rows.map((row) => {
						const Icon = METRIC_ICONS[row.metric];
						const value = row.unavailable ? "—" : row.valueText;
						return (
							<Tooltip key={row.metric}>
								<TooltipTrigger asChild>
									<div
										role="img"
										aria-label={t("accounts.claude.trayHeader.sensorReading", {
											sensor: t(`systemMonitor.metricNames.${row.metric}`),
											value,
										})}
										className="flex min-h-16 flex-col items-center justify-center gap-1 rounded-md bg-muted/30 px-1 py-1.5"
									>
										<Icon
											className="size-4 text-muted-foreground"
											aria-hidden="true"
										/>
										<span className="max-w-full truncate text-2xs font-mono tabular-nums text-foreground">
											{value}
										</span>
										{row.percent !== null ? (
											<Progress
												value={row.percent}
												className="h-1 w-8"
												aria-hidden="true"
											/>
										) : null}
									</div>
								</TooltipTrigger>
								<TooltipContent side="right" className="space-y-0.5">
									<p className="font-medium">
										{t(`systemMonitor.metricNames.${row.metric}`)}
									</p>
									{row.tooltipLines.map((line) => (
										<p key={line}>{line}</p>
									))}
								</TooltipContent>
							</Tooltip>
						);
					})}
				</div>
			)}
		</section>
	);
}
