import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect } from "react";
import {
	SYSTEM_MONITOR_METRICS,
	useSystemMonitorPreferences,
} from "@/lib/hooks/system-monitor-preferences";
import {
	getTrayIconState,
	listenTrayIconState,
	setPrimaryTrayAccount,
	syncTrayFavorites,
	syncTrayMonitorMetrics,
	type TrayIconState,
	toggleExtraTrayIcons,
	toggleMonitorTrayIcons,
	trayIconStateQueryKey,
} from "@/lib/ipc/tray";

const initialState: TrayIconState = {
	primaryAccountKey: null,
	effectivePrimaryAccountKey: null,
	extrasExpanded: false,
	canExpandExtras: false,
	monitorIconsExpanded: false,
	canExpandMonitorIcons: false,
};

function useTrayMutation<TArg>(
	mutationFn: (arg: TArg) => Promise<TrayIconState>,
	optimisticUpdate: (prev: TrayIconState, arg: TArg) => TrayIconState,
) {
	const queryClient = useQueryClient();
	const { mutate } = useMutation({
		mutationFn,
		onMutate: async (arg) => {
			await queryClient.cancelQueries({ queryKey: trayIconStateQueryKey });
			const previous = queryClient.getQueryData<TrayIconState>(
				trayIconStateQueryKey,
			);
			if (previous !== undefined) {
				queryClient.setQueryData<TrayIconState>(
					trayIconStateQueryKey,
					optimisticUpdate(previous, arg),
				);
			}
			return { previous };
		},
		onError: (_err, _arg, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData<TrayIconState>(
					trayIconStateQueryKey,
					context.previous,
				);
			} else {
				void queryClient.invalidateQueries({ queryKey: trayIconStateQueryKey });
			}
		},
		onSuccess: (next) => {
			queryClient.setQueryData<TrayIconState>(trayIconStateQueryKey, next);
		},
		onSettled: () => {
			void queryClient.invalidateQueries({ queryKey: trayIconStateQueryKey });
		},
	});
	return mutate;
}

/** Keeps the tray popover synchronized with backend primary-icon selection and extra-icon toggle state. */
export function useTrayIconState(favorites: string[]) {
	const queryClient = useQueryClient();
	const monitorPreferences = useSystemMonitorPreferences();
	const trayQuery = useQuery({
		queryKey: trayIconStateQueryKey,
		queryFn: getTrayIconState,
		staleTime: Number.POSITIVE_INFINITY,
		refetchOnWindowFocus: false,
	});
	const trayIconState = trayQuery.data ?? initialState;
	const favoritesSignature = favorites.join("\0");
	const monitorMetricsSignature = SYSTEM_MONITOR_METRICS.filter(
		(metric) =>
			monitorPreferences.enabled && monitorPreferences.metrics[metric],
	).join("\0");

	useEffect(() => {
		let cancelled = false;
		let unlisten: (() => void) | undefined;
		void listenTrayIconState((next) => {
			if (!cancelled) {
				queryClient.setQueryData<TrayIconState>(trayIconStateQueryKey, next);
			}
		})
			.then((dispose) => {
				if (cancelled) {
					dispose();
				} else {
					unlisten = dispose;
				}
			})
			.catch(() => {});

		return () => {
			cancelled = true;
			unlisten?.();
		};
	}, [queryClient]);

	const syncFavorites = useTrayMutation<string[]>(
		(keys) => syncTrayFavorites(keys),
		(prev, keys) =>
			keys.length > 1 ? prev : { ...prev, canExpandExtras: false },
	);

	const mutatePrimaryAccount = useTrayMutation<string | null>(
		(nextKey) => setPrimaryTrayAccount(nextKey),
		(prev, nextKey) => ({
			...prev,
			primaryAccountKey: nextKey,
			effectivePrimaryAccountKey: nextKey ?? prev.effectivePrimaryAccountKey,
		}),
	);

	const mutateToggleExtras = useTrayMutation<void>(
		() => toggleExtraTrayIcons(),
		(prev) => ({
			...prev,
			extrasExpanded: !prev.extrasExpanded,
		}),
	);
	const syncMonitorMetrics = useTrayMutation<string[]>(
		(metrics) => syncTrayMonitorMetrics(metrics),
		(prev, metrics) => ({
			...prev,
			canExpandMonitorIcons: metrics.length > 0,
		}),
	);
	const mutateToggleMonitorIcons = useTrayMutation<void>(
		() => toggleMonitorTrayIcons(),
		(prev) => ({
			...prev,
			monitorIconsExpanded: !prev.monitorIconsExpanded,
		}),
	);

	useEffect(() => {
		const keys = favoritesSignature ? favoritesSignature.split("\0") : [];
		syncFavorites(keys);
	}, [favoritesSignature, syncFavorites]);

	useEffect(() => {
		const metrics = monitorMetricsSignature
			? monitorMetricsSignature.split("\0")
			: [];
		syncMonitorMetrics(metrics);
	}, [monitorMetricsSignature, syncMonitorMetrics]);

	const selectPrimaryAccount = useCallback(
		(accountKey: string) => {
			const nextKey =
				trayIconState.primaryAccountKey === accountKey ? null : accountKey;
			mutatePrimaryAccount(nextKey);
		},
		[mutatePrimaryAccount, trayIconState.primaryAccountKey],
	);

	const toggleExtras = useCallback(() => {
		mutateToggleExtras(undefined);
	}, [mutateToggleExtras]);

	const toggleMonitorIcons = useCallback(() => {
		mutateToggleMonitorIcons(undefined);
	}, [mutateToggleMonitorIcons]);

	return {
		trayIconState,
		selectPrimaryAccount,
		toggleExtras,
		toggleMonitorIcons,
	};
}
