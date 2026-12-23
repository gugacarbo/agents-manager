import { useIsMutating, useMutation, useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { isTauriRuntime } from "@/lib/ipc/agents";
import {
	type AvailableUpdate,
	checkForAppUpdate,
	formatUpdateError,
	getAppVersion,
	type UpdateDownloadProgress,
} from "@/lib/ipc/updater";

const UPDATE_CHECK_INTERVAL_MS = 6 * 60 * 60_000;
// Shorter after a failure, e.g. when the app starts before the network is up.
const UPDATE_RETRY_INTERVAL_MS = 10 * 60_000;

const appUpdateQueryKey = ["app-update"] as const;
const appVersionQueryKey = ["app-version"] as const;
const appUpdateInstallMutationKey = ["app-update-install"] as const;

export function formatDownloadPercent(
	progress: UpdateDownloadProgress | null,
): number | null {
	if (!progress?.total || progress.total <= 0) {
		return null;
	}
	return Math.min(
		100,
		Math.max(0, Math.round((progress.downloaded / progress.total) * 100)),
	);
}

export function useAppUpdater(enabled = isTauriRuntime()) {
	const [downloadProgress, setDownloadProgress] =
		useState<UpdateDownloadProgress | null>(null);

	const versionQuery = useQuery({
		queryKey: appVersionQueryKey,
		queryFn: getAppVersion,
		enabled,
		staleTime: Number.POSITIVE_INFINITY,
		retry: false,
		refetchOnWindowFocus: false,
	});

	// Shared across the banner and the settings panel so neither offers a second install.
	const installsInProgress = useIsMutating({
		mutationKey: appUpdateInstallMutationKey,
	});

	const updateQuery = useQuery({
		queryKey: appUpdateQueryKey,
		queryFn: checkForAppUpdate,
		enabled,
		staleTime: Number.POSITIVE_INFINITY,
		retry: false,
		refetchOnWindowFocus: false,
		// The app lives in the tray for days, so a single check is not enough.
		refetchInterval: (query) => {
			if (installsInProgress > 0) return false;
			return query.state.status === "error"
				? UPDATE_RETRY_INTERVAL_MS
				: UPDATE_CHECK_INTERVAL_MS;
		},
		refetchIntervalInBackground: true,
	});

	const installMutation = useMutation({
		mutationKey: appUpdateInstallMutationKey,
		mutationFn: async (update: AvailableUpdate) => {
			setDownloadProgress({ downloaded: 0, total: null });
			// Only propagate changes of the integer percent: raw chunks would
			// re-render the banner/settings (and its aria-live region) per chunk.
			let lastPercent: number | null = null;
			try {
				await update.installAndRelaunch((progress) => {
					const percent = formatDownloadPercent(progress);
					if (percent !== lastPercent) {
						lastPercent = percent;
						setDownloadProgress(progress);
					}
				});
			} finally {
				setDownloadProgress(null);
			}
		},
	});

	async function checkNow(): Promise<AvailableUpdate | null> {
		if (!enabled) {
			return null;
		}
		// A stale install failure must not survive into a fresh check cycle.
		installMutation.reset();
		const result = await updateQuery.refetch();
		if (result.error) {
			throw result.error;
		}
		return result.data ?? null;
	}

	async function installUpdate(): Promise<void> {
		const update = updateQuery.data;
		if (!update) {
			return;
		}
		installMutation.reset();
		await installMutation.mutateAsync(update);
	}

	return {
		isDesktop: enabled,
		currentVersion: versionQuery.data ?? null,
		update: updateQuery.data ?? null,
		isChecking: updateQuery.isFetching,
		checkError: updateQuery.error
			? formatUpdateError(updateQuery.error, "check")
			: null,
		isInstalling: installMutation.isPending || installsInProgress > 0,
		downloadProgress,
		installError: installMutation.error
			? formatUpdateError(installMutation.error, "install")
			: null,
		checkNow,
		installUpdate,
	};
}
