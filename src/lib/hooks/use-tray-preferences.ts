import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import {
	type AppPreferences,
	appPreferencesQueryKey,
	getAppPreferences,
	setAppPreferences,
} from "@/lib/ipc/preferences";

type UpdateReason = "tray-behavior" | "tray-shortcut";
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
					: "Could not update tray behavior. Try again.",
			);
		},
	});

	return { data, isPending, isError, refetch, mutation };
}
