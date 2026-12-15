import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Database } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/patterns/ConfirmDialog";
import { Button } from "@/components/ui/button";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import {
	clearSystemMonitorHistory,
	getSystemMonitorStorageInfo,
	setSystemMonitorRetention,
} from "@/lib/ipc/system-monitor";
import { systemMonitorStorageQueryKey } from "@/lib/ipc/system-monitor-schema";
import { formatBytes, formatDecimal } from "@/lib/utils/system-monitor-format";

const RETENTION_DAYS_OPTIONS = [1, 7, 30] as const;

type StorageInfo = Awaited<ReturnType<typeof getSystemMonitorStorageInfo>>;

/** SQLite telemetry history retention and clear-history controls for desktop settings. */
export function SystemMonitorStorageCard({ enabled }: { enabled: boolean }) {
	const { t, i18n } = useTranslation();
	const locale = i18n.resolvedLanguage ?? i18n.language;
	const queryClient = useQueryClient();
	const [confirmClearOpen, setConfirmClearOpen] = useState(false);

	const { data: storageInfo } = useQuery({
		queryKey: systemMonitorStorageQueryKey,
		queryFn: getSystemMonitorStorageInfo,
		enabled,
	});

	const invalidateStorage = () => {
		void queryClient.invalidateQueries({
			queryKey: systemMonitorStorageQueryKey,
		});
		void queryClient.invalidateQueries({
			queryKey: ["system-metrics-history"],
		});
	};

	const prepareOptimisticStorage = async (
		updater: (previous: StorageInfo) => StorageInfo,
	) => {
		await queryClient.cancelQueries({
			queryKey: systemMonitorStorageQueryKey,
		});
		const previous = queryClient.getQueryData<StorageInfo>(
			systemMonitorStorageQueryKey,
		);
		if (previous) {
			queryClient.setQueryData(systemMonitorStorageQueryKey, updater(previous));
		}
		return { previous };
	};

	const handleStorageSuccess = (next: StorageInfo, message: string) => {
		queryClient.setQueryData(systemMonitorStorageQueryKey, next);
		toast.success(message);
	};

	const handleStorageError = (error: unknown, previous?: StorageInfo) => {
		if (previous !== undefined) {
			queryClient.setQueryData(systemMonitorStorageQueryKey, previous);
		}
		toast.error(
			error instanceof Error ? error.message : t("systemMonitor.error"),
		);
	};

	const retentionMutation = useMutation({
		mutationFn: setSystemMonitorRetention,
		onMutate: (retentionDays) =>
			prepareOptimisticStorage((previous) => ({ ...previous, retentionDays })),
		onSuccess: (next) =>
			handleStorageSuccess(next, t("systemMonitor.storage.retentionUpdated")),
		onError: (error, _days, context) =>
			handleStorageError(error, context?.previous),
		onSettled: invalidateStorage,
	});

	const clearMutation = useMutation({
		mutationFn: clearSystemMonitorHistory,
		onMutate: () =>
			prepareOptimisticStorage((previous) => ({ ...previous, sampleCount: 0 })),
		onSuccess: (next) => {
			setConfirmClearOpen(false);
			handleStorageSuccess(next, t("systemMonitor.storage.clearSuccess"));
		},
		onError: (error, _variables, context) =>
			handleStorageError(error, context?.previous),
		onSettled: invalidateStorage,
	});

	const isMutating = retentionMutation.isPending || clearMutation.isPending;

	return (
		<>
			<div className="rounded-lg border border-border bg-card">
				<div className="flex flex-wrap items-center justify-between gap-4 p-4">
					<div className="flex items-start gap-3">
						<div className="rounded-md bg-muted p-2 text-muted-foreground">
							<Database className="size-4" aria-hidden="true" />
						</div>
						<div>
							<p className="text-sm font-medium">
								{t("systemMonitor.storage.retentionLabel")}
							</p>
							<p className="mt-1 text-sm text-muted-foreground">
								{t("systemMonitor.storage.retentionDescription")}
							</p>
							{storageInfo ? (
								<p className="mt-1 text-xs text-muted-foreground tabular-nums">
									{t("systemMonitor.storage.summary", {
										samples: formatDecimal(storageInfo.sampleCount, locale, 0),
										size: formatBytes(storageInfo.dbSizeBytes, locale),
									})}
								</p>
							) : null}
						</div>
					</div>
					<div className="flex items-center gap-2">
						<Select
							value={
								storageInfo ? String(storageInfo.retentionDays) : undefined
							}
							disabled={!storageInfo || isMutating}
							onValueChange={(value) => {
								const days = Number(value);
								if (
									!Number.isFinite(days) ||
									days === storageInfo?.retentionDays
								) {
									return;
								}
								retentionMutation.mutate(days);
							}}
						>
							<SelectTrigger
								aria-label={t("systemMonitor.storage.retentionLabel")}
								className="w-28"
							>
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								{RETENTION_DAYS_OPTIONS.map((days) => (
									<SelectItem key={days} value={String(days)}>
										{t("systemMonitor.storage.days", { count: days })}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
						<Button
							type="button"
							variant="outline"
							size="sm"
							disabled={isMutating}
							onClick={() => setConfirmClearOpen(true)}
						>
							{t("systemMonitor.storage.clearButton")}
						</Button>
					</div>
				</div>
			</div>

			<ConfirmDialog
				open={confirmClearOpen}
				onOpenChange={setConfirmClearOpen}
				title={t("systemMonitor.storage.clearTitle")}
				description={t("systemMonitor.storage.clearDescription")}
				confirmLabel={t("systemMonitor.storage.clearConfirm")}
				cancelLabel={t("accounts.common.cancel")}
				variant="destructive"
				pending={clearMutation.isPending}
				onConfirm={() => {
					clearMutation.mutate();
				}}
			/>
		</>
	);
}
