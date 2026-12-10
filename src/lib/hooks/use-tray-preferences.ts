import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
	type AppPreferences,
	appPreferencesQueryKey,
	getAppPreferences,
	setAppPreferences,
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
		}) => ({
			saved: await setAppPreferences(input.preferences),
			reason: input.reason,
		}),
		onSuccess: ({ saved, reason }) => {
			queryClient.setQueryData(appPreferencesQueryKey, saved);
			if (reason === "tray-shortcut") {
				setShortcutDialogOpen(false);
				toast.success(
					saved.trayShortcut
						? `Tray shortcut set to ${saved.trayShortcut}.`
						: "Tray shortcut cleared.",
				);
				return;
			}
			if (reason === "launch-on-startup") {
				toast.success(
					saved.launchOnStartup
						? "The app will now start when you sign in."
						: "The app will no longer start automatically.",
				);
				return;
			}
			toast.success(
				saved.minimizeToTray
					? "Closing the window now keeps the app in the system tray."
					: "Closing the window will now quit the app.",
			);
		},
		onError: (_err, variables) => {
			toast.error(
				variables.reason === "tray-shortcut"
					? "Could not update tray shortcut. Try again."
					: variables.reason === "launch-on-startup"
						? "Could not update the startup setting. Try again."
						: "Could not update tray behavior. Try again.",
			);
		},
	});

	return { data, isPending, isError, refetch, mutation };
}
