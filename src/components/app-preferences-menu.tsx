import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
	Keyboard,
	Moon,
	PanelBottomClose,
	SlidersHorizontal,
	Sun,
} from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { useTheme } from "@/components/theme-provider";
import { TrayShortcutDialog } from "@/components/tray-shortcut-dialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	DropdownMenu,
	DropdownMenuCheckboxItem,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuLabel,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
	type AppPreferences,
	appPreferencesQueryKey,
	getAppPreferences,
	setAppPreferences,
} from "@/lib/preferences";

interface AppPreferencesMenuProps {
	showTrayOption: boolean;
}

type UpdateReason = "tray-behavior" | "tray-shortcut";

export function AppPreferencesMenu({
	showTrayOption,
}: AppPreferencesMenuProps) {
	const { theme, toggleTheme } = useTheme();
	const isDark = theme === "dark";
	const [shortcutDialogOpen, setShortcutDialogOpen] = useState(false);

	const queryClient = useQueryClient();
	const { data } = useQuery({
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

	const minimizeToTray = data?.minimizeToTray ?? true;
	const trayShortcut = data?.trayShortcut ?? null;

	return (
		<>
			<DropdownMenu>
				<DropdownMenuTrigger asChild>
					<Button
						variant="ghost"
						size="icon-sm"
						aria-label="App preferences"
						title="App preferences"
					>
						<SlidersHorizontal className="size-4" aria-hidden="true" />
					</Button>
				</DropdownMenuTrigger>
				<DropdownMenuContent
					align="end"
					aria-label="App preferences"
					className="w-64"
				>
					<DropdownMenuLabel>Preferences</DropdownMenuLabel>
					<DropdownMenuSeparator />
					<DropdownMenuItem
						className="justify-between"
						onSelect={(event) => {
							event.preventDefault();
							toggleTheme();
						}}
					>
						<span className="flex items-center gap-2">
							{isDark ? (
								<Sun className="size-4" aria-hidden="true" />
							) : (
								<Moon className="size-4" aria-hidden="true" />
							)}
							<span>Theme</span>
						</span>
						<Badge variant="muted" className="rounded px-1.5 py-0.5">
							{isDark ? "Dark" : "Light"}
						</Badge>
					</DropdownMenuItem>
					{showTrayOption ? (
						<>
							<DropdownMenuCheckboxItem
								checked={minimizeToTray}
								disabled={mutation.isPending}
								onSelect={(event) => {
									event.preventDefault();
								}}
								onCheckedChange={(checked) => {
									mutation.mutate({
										preferences: {
											minimizeToTray: Boolean(checked),
											trayShortcut,
										},
										reason: "tray-behavior",
									});
								}}
							>
								<PanelBottomClose className="size-4" aria-hidden="true" />
								<span>Run in background</span>
							</DropdownMenuCheckboxItem>
							<DropdownMenuItem
								className="justify-between gap-2"
								onSelect={() => {
									setShortcutDialogOpen(true);
								}}
							>
								<span className="flex items-center gap-2">
									<Keyboard className="size-4" aria-hidden="true" />
									<span>Tray shortcut</span>
								</span>
								<Badge
									variant="muted"
									className="max-w-28 truncate rounded px-1.5 py-0.5"
								>
									{trayShortcut ?? "Not set"}
								</Badge>
							</DropdownMenuItem>
						</>
					) : null}
				</DropdownMenuContent>
			</DropdownMenu>
			{showTrayOption ? (
				<TrayShortcutDialog
					open={shortcutDialogOpen}
					onOpenChange={setShortcutDialogOpen}
					currentShortcut={trayShortcut}
					isPending={mutation.isPending}
					onSave={(nextShortcut) => {
						mutation.mutate({
							preferences: {
								minimizeToTray,
								trayShortcut: nextShortcut,
							},
							reason: "tray-shortcut",
						});
					}}
				/>
			) : null}
		</>
	);
}
