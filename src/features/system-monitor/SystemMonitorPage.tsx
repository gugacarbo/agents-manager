import { useQuery } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
	ConfirmDialog,
	EmptyState,
	ErrorState,
	LoadingState,
	PageShell,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import {
	clearSystemMonitorHistory,
	getSystemMetricsHistory,
	getSystemMonitorStorageInfo,
	setSystemMonitorRetention,
} from "@/lib/ipc/system-monitor";
import {
	type SystemMetricsHistoryResponse,
	type SystemMonitorStorageInfo,
	systemMetricsHistoryQueryKey,
	systemMonitorStorageQueryKey,
} from "@/lib/ipc/system-monitor-schema";
import { SystemMonitorChartCard } from "./SystemMonitorChartCard";
import { SystemMonitorKpiStrip } from "./SystemMonitorKpiStrip";
import { SystemMonitorNotices } from "./SystemMonitorNotices";
import { SystemMonitorToolbar } from "./SystemMonitorToolbar";
import {
	buildSystemMonitorCharts,
	DEFAULT_RANGE_SECS,
	isRangeAvailable,
	MAX_CHART_POINTS,
	WEEK_RANGE_SECS,
} from "./system-monitor-charts";
import { useStorageMutations } from "./use-storage-mutations";

export interface SystemMonitorPageProps {
	fetchHistory?: (
		rangeSecs: number,
		maxPoints: number,
	) => Promise<SystemMetricsHistoryResponse>;
	fetchStorageInfo?: () => Promise<SystemMonitorStorageInfo>;
	updateRetention?: (
		retentionDays: number,
	) => Promise<SystemMonitorStorageInfo>;
	clearHistory?: () => Promise<SystemMonitorStorageInfo>;
}

/** Dedicated time-series charts and retention management page for `/system-monitor`. */
export function SystemMonitorPage({
	fetchHistory = getSystemMetricsHistory,
	fetchStorageInfo = getSystemMonitorStorageInfo,
	updateRetention = setSystemMonitorRetention,
	clearHistory = clearSystemMonitorHistory,
}: SystemMonitorPageProps) {
	const { t, i18n } = useTranslation();
	const locale = i18n.resolvedLanguage ?? "en";
	const [selectedRangeSecs, setRangeSecs] = useState(DEFAULT_RANGE_SECS);
	const [confirmClearOpen, setConfirmClearOpen] = useState(false);

	const storageQuery = useQuery({
		queryKey: systemMonitorStorageQueryKey,
		queryFn: () => fetchStorageInfo(),
	});
	// A shorter retention can remove the selected range.
	const rangeSecs = isRangeAvailable(
		selectedRangeSecs,
		storageQuery.data?.retentionDays,
	)
		? selectedRangeSecs
		: WEEK_RANGE_SECS;

	const historyQuery = useQuery({
		queryKey: systemMetricsHistoryQueryKey(rangeSecs),
		queryFn: () => fetchHistory(rangeSecs, MAX_CHART_POINTS),
		refetchInterval: 5000,
		refetchIntervalInBackground: false,
		refetchOnWindowFocus: false,
	});

	const { retentionMutation, clearMutation } = useStorageMutations({
		updateRetention,
		clearHistory,
		onClearSettled: () => setConfirmClearOpen(false),
	});

	function handleRefresh() {
		void historyQuery.refetch({ cancelRefetch: false });
		void storageQuery.refetch({ cancelRefetch: false });
	}

	const isMutating = retentionMutation.isPending || clearMutation.isPending;
	const points = historyQuery.data?.points ?? [];
	const storageInfo = storageQuery.data;
	const charts = buildSystemMonitorCharts(points, locale, t);

	return (
		<PageShell
			width="wide"
			compact
			title={t("systemMonitor.page.title")}
			actions={
				<Button disabled={historyQuery.isFetching} onClick={handleRefresh}>
					{historyQuery.data && historyQuery.isFetching ? (
						<Spinner aria-hidden="true" />
					) : (
						<RefreshCw className="size-4" aria-hidden="true" />
					)}
					{t("systemMonitor.page.refresh")}
				</Button>
			}
			toolbar={
				<SystemMonitorToolbar
					rangeSecs={rangeSecs}
					onRangeChange={setRangeSecs}
					storageInfo={storageInfo}
					locale={locale}
					retentionPending={isMutating}
					clearPending={isMutating}
					onRetentionChange={(days) => {
						if (!isMutating) retentionMutation.mutate(days);
					}}
					onClearClick={() => setConfirmClearOpen(true)}
				/>
			}
		>
			{historyQuery.isPending && !historyQuery.data ? (
				<LoadingState message={t("systemMonitor.page.loading")} />
			) : null}

			{historyQuery.isError ? (
				<ErrorState
					title={t("systemMonitor.page.errorTitle")}
					message={
						historyQuery.error instanceof Error
							? historyQuery.error.message
							: String(historyQuery.error)
					}
					action={
						<Button
							variant="outline"
							size="sm"
							onClick={handleRefresh}
							disabled={historyQuery.isFetching}
						>
							{t("systemMonitor.page.refresh")}
						</Button>
					}
				/>
			) : null}

			{!historyQuery.isError && historyQuery.data && points.length === 0 ? (
				<EmptyState
					title={t("systemMonitor.page.emptyTitle")}
					description={t("systemMonitor.page.emptyDescription")}
				/>
			) : null}

			<SystemMonitorNotices persistent={storageInfo?.persistent} />

			{points.length > 0 ? (
				<SystemMonitorKpiStrip points={points} locale={locale} />
			) : null}

			{points.length > 0 ? (
				<div className="grid gap-4 lg:grid-cols-2">
					{charts.map((chart) => (
						<SystemMonitorChartCard
							key={chart.id}
							title={chart.title}
							points={points}
							series={chart.series}
							valueFormatter={chart.valueFormatter}
							yDomain={chart.yDomain}
							locale={locale}
							rangeSecs={rangeSecs}
							meta={chart.meta}
						/>
					))}
				</div>
			) : null}

			<ConfirmDialog
				open={confirmClearOpen}
				onOpenChange={setConfirmClearOpen}
				title={t("systemMonitor.storage.clearTitle")}
				description={t("systemMonitor.storage.clearDescription")}
				confirmLabel={t("systemMonitor.storage.clearConfirm")}
				cancelLabel={t("accounts.common.cancel")}
				variant="destructive"
				pending={isMutating}
				onConfirm={() => {
					if (!isMutating) clearMutation.mutate();
				}}
			/>
		</PageShell>
	);
}
