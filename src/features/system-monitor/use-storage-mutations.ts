import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	type SystemMonitorStorageInfo,
	systemMonitorStorageQueryKey,
} from "@/lib/ipc/system-monitor-schema";

/** Retention and clear-history mutations with optimistic storage summary. */
export function useStorageMutations({
	updateRetention,
	clearHistory,
	onClearSettled,
}: {
	updateRetention: (days: number) => Promise<SystemMonitorStorageInfo>;
	clearHistory: () => Promise<SystemMonitorStorageInfo>;
	onClearSettled: () => void;
}) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();

	const prepareOptimisticStorage = async (
		updater: (previous: SystemMonitorStorageInfo) => SystemMonitorStorageInfo,
	) => {
		await queryClient.cancelQueries({
			queryKey: systemMonitorStorageQueryKey,
		});
		const previous = queryClient.getQueryData<SystemMonitorStorageInfo>(
			systemMonitorStorageQueryKey,
		);
		if (previous) {
			queryClient.setQueryData(systemMonitorStorageQueryKey, updater(previous));
		}
		return { previous };
	};

	const invalidateStorage = () => {
		void queryClient.invalidateQueries({
			queryKey: systemMonitorStorageQueryKey,
		});
		void queryClient.invalidateQueries({
			queryKey: ["system-metrics-history"],
		});
	};

	const handleStorageError = (
		err: unknown,
		previous?: SystemMonitorStorageInfo,
	) => {
		if (previous !== undefined) {
			queryClient.setQueryData(systemMonitorStorageQueryKey, previous);
		}
		toast.error(err instanceof Error ? err.message : String(err));
	};

	const retentionMutation = useMutation({
		mutationFn: (days: number) => updateRetention(days),
		onMutate: (retentionDays) =>
			prepareOptimisticStorage((previous) => ({ ...previous, retentionDays })),
		onSuccess: (nextInfo) => {
			queryClient.setQueryData(systemMonitorStorageQueryKey, nextInfo);
			toast.success(t("systemMonitor.storage.retentionUpdated"));
		},
		onError: (err, _days, context) =>
			handleStorageError(err, context?.previous),
		onSettled: invalidateStorage,
	});

	const clearMutation = useMutation({
		mutationFn: () => clearHistory(),
		onMutate: () =>
			prepareOptimisticStorage((previous) => ({ ...previous, sampleCount: 0 })),
		onSuccess: (nextInfo) => {
			onClearSettled();
			queryClient.setQueryData(systemMonitorStorageQueryKey, nextInfo);
			toast.success(t("systemMonitor.storage.clearSuccess"));
		},
		onError: (err, _variables, context) => {
			onClearSettled();
			handleStorageError(err, context?.previous);
		},
		onSettled: invalidateStorage,
	});

	return { retentionMutation, clearMutation };
}
