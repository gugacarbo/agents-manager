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
export function useTrayPreferences(
	showTrayOption: boolean,
	setShortcutDialogOpen: (value: boolean) => void,
) {
	const queryClient = useQueryClient();
	const { data, isPending, isError, refetch } = useQuery({
		queryKey: appPreferencesQueryKey,
		queryFn: getAppPreferences,
		enabled: showTrayOption,
	});
	const mutation = useMutation({
		mutationFn: async (input: {
			preferences: AppPreferences;
			reason: UpdateReason;
		}) => {
			// Merge only this reason's field onto the freshest persisted
			// preferences (serialized inside `updateAppPreferences`), so a
			// concurrent quota-interval write is never clobbered by the
			// snapshot this caller was rendered with.
			const saved = await updateAppPreferences((current) => {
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
			});
			return { saved, reason: input.reason };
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
		onError: (_err, variables) => {
			// No cache write happened, so the displayed preferences already
			// reflect the last persisted state (rollback by construction).
			toast.error(
				variables.reason === "tray-shortcut"
					? i18n.t("shell.trayShortcutUpdateFailed")
					: variables.reason === "launch-on-startup"
						? i18n.t("shell.launchOnStartupUpdateFailed")
						: i18n.t("shell.trayBehaviorUpdateFailed"),
			);
		},
	});

	return { data, isPending, isError, refetch, mutation };
}
