import { useQuery } from "@tanstack/react-query";
import { Activity } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import {
	hasAnyEnabledMetric,
	SYSTEM_MONITOR_METRICS,
	useSystemMonitorPreferences,
} from "@/lib/hooks/system-monitor-preferences";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { getSystemMetrics } from "@/lib/ipc/system-monitor";
import {
	type SystemMetricsSnapshot,
	systemMetricsQueryKey,
} from "@/lib/ipc/system-monitor-schema";
import { buildSystemMonitorRow } from "@/lib/utils/system-monitor-rows";
import { cn } from "@/lib/utils/utils";
import { SidebarSystemMonitorRow } from "./SidebarSystemMonitorRow";

export interface SidebarSystemMonitorProps {
	enabled?: boolean;
	fetchMetrics?: () => Promise<SystemMetricsSnapshot>;
	initialData?: SystemMetricsSnapshot;
	onOpenHistory?: () => void;
}

/** Host telemetry rows of the sidebar usage panel. */
export function SidebarSystemMonitor({
	enabled,
	fetchMetrics,
	initialData,
	onOpenHistory,
}: SidebarSystemMonitorProps) {
	const { t, i18n } = useTranslation();
	const preferences = useSystemMonitorPreferences();
	const runtimeEnabled = enabled ?? isTauriRuntime();
	const active =
		runtimeEnabled && preferences.enabled && hasAnyEnabledMetric(preferences);
	const { data, isError } = useQuery({
		queryKey: systemMetricsQueryKey,
		queryFn: fetchMetrics ?? getSystemMetrics,
		enabled: active,
		initialData,
		refetchInterval: preferences.intervalMs,
		refetchIntervalInBackground: false,
		refetchOnWindowFocus: false,
		retry: false,
	});
	if (!active) return null;

	const locale = i18n.resolvedLanguage ?? i18n.language;
	const rows = SYSTEM_MONITOR_METRICS.filter((m) => preferences.metrics[m]).map(
		(m) => buildSystemMonitorRow(m, data, locale, t),
	);

	return (
		<section
			aria-label={t("systemMonitor.title")}
			data-usage="metrics"
			className="shrink-0"
		>
			<div className="group-data-[state=collapsed]/sidebar:md:hidden">
				{isError && !data ? (
					<p className="px-2 py-1 text-xs text-muted-foreground">
						{t("systemMonitor.error")}
					</p>
				) : (
					<div className={cn(preferences.collapsed && "grid grid-cols-4")}>
						{rows.map((row) => (
							<SidebarSystemMonitorRow
								key={row.metric}
								{...row}
								compact={preferences.collapsed}
								onClick={onOpenHistory}
							/>
						))}
					</div>
				)}
			</div>

			<div className="hidden items-center justify-center py-1 group-data-[state=collapsed]/sidebar:md:flex">
				<Tooltip>
					<TooltipTrigger asChild>
						<Button
							variant="ghost"
							size="icon-sm"
							aria-label={t("systemMonitor.title")}
							onClick={onOpenHistory}
						>
							<Activity className="size-4" aria-hidden="true" />
						</Button>
					</TooltipTrigger>
					<TooltipContent side="right" className="space-y-1">
						<p className="font-medium">{t("systemMonitor.title")}</p>
						{isError && !data ? (
							<p>{t("systemMonitor.error")}</p>
						) : (
							rows.map((row) => (
								<div
									key={row.metric}
									className="flex items-center justify-between gap-3 tabular-nums"
								>
									<span>{t(`systemMonitor.metrics.${row.metric}`)}</span>
									<span>{row.unavailable ? "—" : row.valueText}</span>
								</div>
							))
						)}
					</TooltipContent>
				</Tooltip>
			</div>
		</section>
	);
}
