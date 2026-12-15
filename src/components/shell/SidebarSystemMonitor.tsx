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
	setSystemMonitorCollapsed,
	useSystemMonitorPreferences,
} from "@/lib/hooks/system-monitor-preferences";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { getSystemMetrics } from "@/lib/ipc/system-monitor";
import {
	type SystemMetricsSnapshot,
	systemMetricsQueryKey,
} from "@/lib/ipc/system-monitor-schema";
import { buildSystemMonitorRow } from "@/lib/utils/system-monitor-rows";
import { SidebarSystemMonitorRow } from "./SidebarSystemMonitorRow";
import { SystemMonitorPopover } from "./SystemMonitorPopover";

export interface SidebarSystemMonitorProps {
	enabled?: boolean;
	fetchMetrics?: () => Promise<SystemMetricsSnapshot>;
	initialData?: SystemMetricsSnapshot;
	onOpenHistory?: () => void;
}

/** Configurable sidebar footer widget displaying live host resource telemetry. */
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
		<section aria-label={t("systemMonitor.title")} className="shrink-0">
			<Button
				variant="ghost"
				size="sm"
				aria-label={
					preferences.collapsed
						? t("systemMonitor.expand")
						: t("systemMonitor.collapse")
				}
				aria-expanded={!preferences.collapsed}
				className="h-3 w-full rounded-none border-t border-border p-0"
				onClick={() => setSystemMonitorCollapsed(!preferences.collapsed)}
			/>
			<div className="space-y-0.5 px-2 pt-1 pb-1 group-data-[state=collapsed]/sidebar:md:hidden">
				{!preferences.collapsed ? (
					<div className="flex items-center justify-between gap-2">
						<span className="flex h-5 items-center px-1.5 text-2xs font-semibold uppercase tracking-wider text-muted-foreground">
							{t("systemMonitor.title")}
						</span>
						<SystemMonitorPopover />
					</div>
				) : null}
				{isError && !data && !preferences.collapsed ? (
					<p className="px-1.5 py-1 text-xs text-muted-foreground">
						{t("systemMonitor.error")}
					</p>
				) : (
					<div
						className={
							preferences.collapsed
								? "grid grid-cols-4 gap-x-1 gap-y-2.5"
								: "space-y-0.5"
						}
					>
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

			<div className="hidden items-center justify-center py-2 group-data-[state=collapsed]/sidebar:md:flex">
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
