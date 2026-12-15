import { Activity, SlidersHorizontal, Timer } from "lucide-react";
import { useTranslation } from "react-i18next";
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
import { isTauriRuntime } from "@/lib/ipc/agents";
import { SystemMonitorHistoryPreview } from "./SystemMonitorHistoryPreview";
import { SystemMonitorStorageCard } from "./SystemMonitorStorageCard";

export function SystemMonitorSetting() {
	const { t } = useTranslation();
	const preferences = useSystemMonitorPreferences();
	const desktop = isTauriRuntime();

	return (
		<section aria-labelledby="system-monitor-heading" className="space-y-3">
			<div>
				<h2
					id="system-monitor-heading"
					className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
				>
					{t("settings.systemMonitor.heading")}
				</h2>
				<p className="mt-1 text-sm text-muted-foreground">
					{t("settings.systemMonitor.description")}
				</p>
			</div>

			<div className="divide-y divide-border rounded-lg border border-border bg-card">
				<div className="flex items-center justify-between gap-4 p-4">
					<div className="flex items-start gap-3">
						<div className="rounded-md bg-muted p-2 text-muted-foreground">
							<Activity className="size-4" aria-hidden="true" />
						</div>
						<div>
							<p className="text-sm font-medium">
								{t("settings.systemMonitor.enabledLabel")}
							</p>
							<p className="mt-1 text-sm text-muted-foreground">
								{t("settings.systemMonitor.enabledDescription")}
							</p>
						</div>
					</div>
					<Switch
						aria-label={t("settings.systemMonitor.enabledLabel")}
						checked={preferences.enabled}
						onCheckedChange={setSystemMonitorEnabled}
					/>
				</div>

				<div className="flex items-center justify-between gap-4 p-4">
					<div className="flex items-start gap-3">
						<div className="rounded-md bg-muted p-2 text-muted-foreground">
							<Timer className="size-4" aria-hidden="true" />
						</div>
						<div>
							<p className="text-sm font-medium">
								{t("settings.systemMonitor.intervalLabel")}
							</p>
							<p className="mt-1 text-sm text-muted-foreground">
								{t("settings.systemMonitor.intervalDescription")}
							</p>
						</div>
					</div>
					<Select
						value={String(preferences.intervalMs)}
						onValueChange={(value) => {
							setSystemMonitorInterval(
								Number(value) as SystemMonitorIntervalMs,
							);
						}}
					>
						<SelectTrigger
							aria-label={t("settings.systemMonitor.intervalLabel")}
							className="w-28"
						>
							<SelectValue />
						</SelectTrigger>
						<SelectContent>
							{SYSTEM_MONITOR_INTERVALS.map((ms) => (
								<SelectItem key={ms} value={String(ms)}>
									{t("systemMonitor.intervalSeconds", {
										seconds: ms / 1000,
									})}
								</SelectItem>
							))}
						</SelectContent>
					</Select>
				</div>
			</div>

			<div className="rounded-lg border border-border bg-card">
				<div className="flex items-start gap-3 border-b border-border p-4">
					<div className="rounded-md bg-muted p-2 text-muted-foreground">
						<SlidersHorizontal className="size-4" aria-hidden="true" />
					</div>
					<div>
						<p className="text-sm font-medium">
							{t("settings.systemMonitor.metricsLabel")}
						</p>
						<p className="mt-1 text-sm text-muted-foreground">
							{t("settings.systemMonitor.metricsDescription")}
						</p>
					</div>
				</div>
				<div className="divide-y divide-border">
					{SYSTEM_MONITOR_METRICS.map((metric) => (
						<div
							key={metric}
							className="flex items-center justify-between gap-4 px-4 py-3"
						>
							<span className="text-sm font-medium">
								{t(`systemMonitor.metricNames.${metric}`)}
							</span>
							<Switch
								aria-label={t(`systemMonitor.metricNames.${metric}`)}
								checked={preferences.metrics[metric]}
								onCheckedChange={(checked) => {
									setSystemMonitorMetric(metric, checked);
								}}
							/>
						</div>
					))}
				</div>
			</div>

			{desktop ? (
				<>
					<SystemMonitorStorageCard enabled={desktop} />
					<SystemMonitorHistoryPreview enabled={desktop} />
				</>
			) : null}
		</section>
	);
}
