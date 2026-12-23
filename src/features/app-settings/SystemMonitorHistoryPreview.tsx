import { useQuery } from "@tanstack/react-query";
import { LineChart } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { EmptyState, ErrorState, LoadingState } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import {
	buildSystemMonitorCharts,
	DEFAULT_RANGE_SECS,
	SystemMonitorChartCard,
	TIME_RANGES,
} from "@/features/system-monitor";
import { getSystemMetricsHistory } from "@/lib/ipc/system-monitor";
import {
	type SystemMetricsHistoryResponse,
	systemMetricsHistoryQueryKey,
} from "@/lib/ipc/system-monitor-schema";

const PREVIEW_MAX_POINTS = 120;
const PREVIEW_REFETCH_INTERVAL_MS = 10_000;

export interface SystemMonitorHistoryPreviewProps {
	enabled: boolean;
	fetchHistory?: (
		rangeSecs: number,
		maxPoints: number,
	) => Promise<SystemMetricsHistoryResponse>;
}

/** Compact telemetry history chart preview and time-range selector for Settings. */
export function SystemMonitorHistoryPreview({
	enabled,
	fetchHistory = getSystemMetricsHistory,
}: SystemMonitorHistoryPreviewProps) {
	const { t, i18n } = useTranslation();
	const locale = i18n.resolvedLanguage ?? i18n.language ?? "en";
	const [rangeSecs, setRangeSecs] = useState<number>(DEFAULT_RANGE_SECS);

	const { data, error, isError, isFetching, isLoading, refetch } = useQuery({
		queryKey: systemMetricsHistoryQueryKey(rangeSecs),
		queryFn: () => fetchHistory(rangeSecs, PREVIEW_MAX_POINTS),
		enabled,
		refetchInterval: PREVIEW_REFETCH_INTERVAL_MS,
		refetchIntervalInBackground: false,
		retry: false,
	});

	const points = data?.points ?? [];
	const charts = buildSystemMonitorCharts(points, locale, t);

	return (
		<div className="rounded-lg border border-border bg-card">
			<div className="flex flex-wrap items-center justify-between gap-4 border-b border-border p-4">
				<div className="flex items-start gap-3">
					<div className="rounded-md bg-muted p-2 text-muted-foreground">
						<LineChart className="size-4" aria-hidden="true" />
					</div>
					<div>
						<p className="text-sm font-medium">
							{t("settings.systemMonitor.historyLabel")}
						</p>
						<p className="mt-1 text-sm text-muted-foreground">
							{t("settings.systemMonitor.historyDescription")}
						</p>
					</div>
				</div>
				<Select
					value={String(rangeSecs)}
					onValueChange={(value) => {
						const next = Number(value);
						if (Number.isFinite(next)) {
							setRangeSecs(next);
						}
					}}
				>
					<SelectTrigger
						aria-label={t("systemMonitor.page.rangeLabel")}
						className="w-24"
					>
						<SelectValue />
					</SelectTrigger>
					<SelectContent>
						{TIME_RANGES.map((range) => (
							<SelectItem key={range.key} value={String(range.secs)}>
								{t(range.labelKey)}
							</SelectItem>
						))}
					</SelectContent>
				</Select>
			</div>

			<div className="p-4">
				{isLoading && !data ? (
					<LoadingState message={t("systemMonitor.page.loading")} />
				) : isError && !data ? (
					<ErrorState
						title={t("systemMonitor.page.errorTitle")}
						message={error instanceof Error ? error.message : String(error)}
						action={
							<Button
								type="button"
								variant="outline"
								size="sm"
								disabled={isFetching}
								onClick={() => void refetch()}
							>
								{t("accounts.common.retry")}
							</Button>
						}
					/>
				) : points.length === 0 ? (
					<EmptyState
						title={t("systemMonitor.page.emptyTitle")}
						description={t("systemMonitor.page.emptyDescription")}
					/>
				) : (
					<div className="grid gap-3 md:grid-cols-2">
						{charts.map((chart) => (
							<SystemMonitorChartCard
								key={chart.id}
								{...chart}
								points={points}
								locale={locale}
								rangeSecs={rangeSecs}
								compact
							/>
						))}
					</div>
				)}
			</div>
		</div>
	);
}
