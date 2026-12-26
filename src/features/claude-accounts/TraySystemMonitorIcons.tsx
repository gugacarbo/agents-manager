import { useQuery } from "@tanstack/react-query";
import {
	ArrowLeftRight,
	Cpu,
	Gpu,
	HardDrive,
	type LucideIcon,
	MemoryStick,
	Network,
	RefreshCw,
	TriangleAlert,
	Zap,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { ErrorBoundary } from "@/components/shell/ErrorBoundary";
import { Button } from "@/components/ui/button";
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
import { cn } from "@/lib/utils/utils";
import { useRovingFocus } from "./use-roving-focus";

const METRIC_ICONS: Record<SystemMonitorMetricKey, LucideIcon> = {
	cpu: Cpu,
	ram: MemoryStick,
	swap: ArrowLeftRight,
	gpu: Gpu,
	network: Network,
	storage: HardDrive,
	power: Zap,
};

/** Compact labeled cells with current readings for the enabled system monitor metrics. */
function TraySystemMonitorIcons() {
	const { t, i18n } = useTranslation();
	const preferences = useSystemMonitorPreferences();
	const { data, isError, isFetching, refetch } = useQuery({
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
	const rovingFocus = useRovingFocus(rows.length);
	const showRows = rows.length > 0 && (!isError || data !== undefined);

	return (
		<section
			aria-label={t("accounts.claude.trayHeader.monitorIcons")}
			aria-busy={isFetching}
			className="mt-2 grid gap-1.5"
		>
			{isError && (
				<div
					role="alert"
					className="flex items-center gap-2 px-0.5 text-xs text-muted-foreground"
				>
					<TriangleAlert
						className="size-3.5 shrink-0 text-destructive"
						aria-hidden="true"
					/>
					<span className="min-w-0 flex-1">{t("systemMonitor.error")}</span>
					<Button
						type="button"
						variant="outline"
						size="sm"
						disabled={isFetching}
						onClick={() => void refetch()}
						className="gap-1.5 px-2"
					>
						<RefreshCw
							className={cn("size-3.5", isFetching && "animate-spin")}
							aria-hidden="true"
						/>
						{t("accounts.common.retry")}
					</Button>
				</div>
			)}
			{!isError && rows.length === 0 ? (
				<p className="px-0.5 text-xs text-muted-foreground">
					{t("accounts.claude.trayHeader.noMonitorIcons")}
				</p>
			) : null}
			{showRows ? (
				<div className="grid grid-cols-3 gap-1.5">
					{rows.map((row, index) => {
						const Icon = METRIC_ICONS[row.metric];
						const value = row.unavailable ? "—" : row.valueText;
						const percent =
							row.percent === null
								? null
								: Math.max(0, Math.min(100, row.percent));
						const isOrphanCell =
							index === rows.length - 1 && rows.length % 3 === 1;
						return (
							// Readings, not actions: focus/hover only reveals the detail.
							<Tooltip key={row.metric}>
								<TooltipTrigger asChild>
									{/* biome-ignore lint/a11y/useSemanticElements: A fieldset is for form controls; this is a reading. */}
									<div
										role="group"
										{...rovingFocus(index)}
										aria-label={t("accounts.claude.trayHeader.sensorReading", {
											sensor: t(
												`systemMonitor.metricAbbreviations.${row.metric}`,
											),
											value,
										})}
										className={cn(
											"flex min-w-0 flex-col gap-0.5 rounded-md border border-border bg-card px-1.5 py-1 text-xs hover:bg-accent",
											isOrphanCell && "col-start-2",
										)}
									>
										<span className="flex min-w-0 items-center gap-1">
											<Icon
												className="size-3.5 shrink-0 text-muted-foreground"
												strokeWidth={2.25}
												aria-hidden="true"
											/>
											<span className="truncate text-xs font-medium text-muted-foreground">
												{t(`systemMonitor.metricAbbreviations.${row.metric}`)}
											</span>
										</span>
										<span
											className={cn(
												"min-w-0 font-mono text-xs leading-4 tabular-nums wrap-anywhere",
												row.unavailable
													? "text-muted-foreground"
													: "text-foreground",
											)}
										>
											{value}
										</span>
										{percent !== null && !row.unavailable ? (
											<Progress
												value={percent}
												className="h-1.5 w-full bg-foreground/15 *:data-[slot=progress-indicator]:bg-muted-foreground"
												aria-hidden="true"
											/>
										) : null}
									</div>
								</TooltipTrigger>
								<TooltipContent side="top" className="space-y-0.5 text-xs">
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
			) : null}
		</section>
	);
}

/** Keeps a failing sensor readout from taking down the rest of the tray. */
export function ProtectedTraySystemMonitorIcons() {
	const { t } = useTranslation();
	return (
		<ErrorBoundary
			fallback={() => (
				<p
					role="alert"
					className="mt-2 rounded-lg border border-border px-3 py-1.5 text-xs text-muted-foreground"
				>
					{t("systemMonitor.error")}
				</p>
			)}
		>
			<TraySystemMonitorIcons />
		</ErrorBoundary>
	);
}
