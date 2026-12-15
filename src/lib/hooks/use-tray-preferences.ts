import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { i18n } from "@/lib/i18n";
import {
	type AppPreferences,
	appPreferencesQueryKey,
	getAppPreferences,
	updateAppPreferences,
} from "@/lib/ipc/preferences";

type UpdateReason = "tray-behavior" | "tray-shortcut" | "launch-on-startup";

type TrayPreferenceMutationInput = {
	preferences: AppPreferences;
	reason: UpdateReason;
};

function applyPreferenceUpdate(
	current: AppPreferences,
	input: TrayPreferenceMutationInput,
): AppPreferences {
	switch (input.reason) {
		case "tray-shortcut":
			return { ...current, trayShortcut: input.preferences.trayShortcut };
		case "launch-on-startup":
			return {
				...current,
				launchOnStartup: input.preferences.launchOnStartup,
			};
		case "tray-behavior":
			return {
				...current,
				minimizeToTray: input.preferences.minimizeToTray,
			};
	}
}

export function useTrayPreferences(
	showTrayOption: boolean,
	setShortcutDialogOpen: (value: boolean) => void,
) {
	const queryClient = useQueryClient();
	const { data, isPending, isError, refetch } = useQuery({
		queryKey: appPreferencesQueryKey,
		queryFn: getAppPreferences,
		enabled: showTrayOption,
		staleTime: Number.POSITIVE_INFINITY,
		refetchOnWindowFocus: false,
	});
	const mutation = useMutation({
		mutationFn: async (input: TrayPreferenceMutationInput) => {
			// Merge only this reason's field onto the freshest persisted
			// preferences (serialized inside `updateAppPreferences`), so a
			// concurrent quota-interval write is never clobbered by the
			// snapshot this caller was rendered with.
			const saved = await updateAppPreferences((current) =>
				applyPreferenceUpdate(current, input),
			);
			return { saved, reason: input.reason };
		},
		onMutate: async (variables) => {
			await queryClient.cancelQueries({ queryKey: appPreferencesQueryKey });
			const previous = queryClient.getQueryData<AppPreferences>(
				appPreferencesQueryKey,
			);
			if (previous) {
				queryClient.setQueryData(
					appPreferencesQueryKey,
					applyPreferenceUpdate(previous, variables),
				);
			}
			return { previous };
		},
		onSuccess: ({ saved, reason }) => {
			queryClient.setQueryData(appPreferencesQueryKey, saved);
			if (reason === "tray-shortcut") {
				setShortcutDialogOpen(false);
				toast.success(
					saved.trayShortcut
						? i18n.t("shell.trayShortcutSet", {
								value: saved.trayShortcut,
							})
						: i18n.t("shell.trayShortcutCleared"),
				);
				return;
			}
			if (reason === "launch-on-startup") {
				toast.success(
					saved.launchOnStartup
						? i18n.t("shell.launchOnStartupEnabled")
						: i18n.t("shell.launchOnStartupDisabled"),
				);
				return;
			}
			toast.success(
				saved.minimizeToTray
					? i18n.t("shell.minimizeToTrayEnabled")
					: i18n.t("shell.minimizeToTrayDisabled"),
			);
		},
		onError: (_err, variables, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(appPreferencesQueryKey, context.previous);
			}
			toast.error(
				variables.reason === "tray-shortcut"
					? i18n.t("shell.trayShortcutUpdateFailed")
					: variables.reason === "launch-on-startup"
						? i18n.t("shell.launchOnStartupUpdateFailed")
						: i18n.t("shell.trayBehaviorUpdateFailed"),
			);
		},
		onSettled: () => {
			void queryClient.invalidateQueries({ queryKey: appPreferencesQueryKey });
		},
	});

	return { data, isPending, isError, refetch, mutation };
}
