import { Settings2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import {
	SYSTEM_MONITOR_INTERVALS,
	SYSTEM_MONITOR_METRICS,
	type SystemMonitorIntervalMs,
	setSystemMonitorEnabled,
	setSystemMonitorInterval,
	setSystemMonitorMetric,
	useSystemMonitorPreferences,
} from "@/lib/hooks/system-monitor-preferences";

/** Quick settings popover for toggling telemetry visibility and sampling interval. */
export function SystemMonitorPopover() {
	const { t } = useTranslation();
	const preferences = useSystemMonitorPreferences();

	return (
		<Popover>
			<PopoverTrigger asChild>
				<Button
					variant="ghost"
					size="icon-xs"
					aria-label={t("systemMonitor.configure")}
					title={t("systemMonitor.configure")}
				>
					<Settings2
						className="size-3.5 text-muted-foreground"
						aria-hidden="true"
					/>
				</Button>
			</PopoverTrigger>
			<PopoverContent side="right" align="end" className="w-64 space-y-3 p-3">
				<div className="flex items-center justify-between gap-2">
					<span className="text-sm font-medium">
						{t("systemMonitor.title")}
					</span>
					<Switch
						size="sm"
						aria-label={t("systemMonitor.enabled")}
						checked={preferences.enabled}
						onCheckedChange={setSystemMonitorEnabled}
					/>
				</div>

				<div className="flex items-center justify-between gap-2 border-t border-border pt-2.5">
					<span className="text-xs text-muted-foreground">
						{t("systemMonitor.interval")}
					</span>
					<Select
						value={String(preferences.intervalMs)}
						onValueChange={(value) => {
							setSystemMonitorInterval(
								Number(value) as SystemMonitorIntervalMs,
							);
						}}
					>
						<SelectTrigger
							size="sm"
							aria-label={t("systemMonitor.interval")}
							className="h-7 w-24 text-xs"
						>
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{SYSTEM_MONITOR_INTERVALS.map((intervalMs) => (
								<SelectItem key={intervalMs} value={String(intervalMs)}>
									{t("systemMonitor.intervalSeconds", {
										seconds: intervalMs / 1000,
									})}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				</div>

				<div className="space-y-1.5 border-t border-border pt-2.5">
					<p className="text-xs font-medium text-muted-foreground">
						{t("systemMonitor.metricsHeading")}
					</p>
					<div className="space-y-1.5">
						{SYSTEM_MONITOR_METRICS.map((metric) => {
							const metricName = t(`systemMonitor.metricNames.${metric}`);
							return (
								<div
									key={metric}
									className="flex items-center justify-between gap-2"
								>
									<span className="text-xs text-foreground">{metricName}</span>
									<Switch
										size="sm"
										aria-label={metricName}
										checked={preferences.metrics[metric]}
										onCheckedChange={(checked) => {
											setSystemMonitorMetric(metric, checked);
										}}
									/>
								</div>
							);
						})}
					</div>
				</div>
			</PopoverContent>
		</Popover>
	);
}
