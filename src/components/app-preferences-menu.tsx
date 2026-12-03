import {
	Keyboard,
	Moon,
	PanelBottomClose,
	SlidersHorizontal,
	Sun,
} from "lucide-react";
import { useState } from "react";
import { useTheme } from "@/components/theme-provider";
import { TrayShortcutDialog } from "@/components/tray-shortcut-dialog";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuLabel,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Switch } from "@/components/ui/switch";
import { QuotaDisplaySetting } from "@/features/app-settings";
import { useTrayPreferences } from "@/lib/use-tray-preferences";

interface AppPreferencesMenuProps {
	showTrayOption: boolean;
}

export function AppPreferencesMenu({
	showTrayOption,
}: AppPreferencesMenuProps) {
	const { theme, toggleTheme } = useTheme();
	const isDark = theme === "dark";
	const [settingsOpen, setSettingsOpen] = useState(false);
	const [shortcutDialogOpen, setShortcutDialogOpen] = useState(false);

	const { data, isPending, isError, refetch, mutation } = useTrayPreferences(
		showTrayOption,
		setShortcutDialogOpen,
	);

	const minimizeToTray = data?.minimizeToTray ?? true;
	const trayShortcut = data?.trayShortcut ?? null;

	return (
		<>
			<DropdownMenu>
				<DropdownMenuTrigger asChild>
					<Button
						variant="ghost"
						className="h-12 w-full justify-start gap-2 px-4"
						aria-label="App preferences"
					>
						<SlidersHorizontal className="size-4" aria-hidden="true" />
						<span className="group-data-[state=collapsed]/sidebar:md:hidden">
							{showTrayOption ? "Local desktop" : "Browser preview"}
						</span>
					</Button>
				</DropdownMenuTrigger>
				<DropdownMenuContent
					side="top"
					align="start"
					className="w-64"
					aria-label="App preferences"
				>
					<DropdownMenuLabel>Preferences</DropdownMenuLabel>
					<DropdownMenuSeparator />
					<DropdownMenuItem
						onSelect={(event) => {
							event.preventDefault();
							toggleTheme();
						}}
					>
						Theme <span className="ml-auto">{isDark ? "Dark" : "Light"}</span>
					</DropdownMenuItem>
					<DropdownMenuSeparator />
					<DropdownMenuItem onSelect={() => setSettingsOpen(true)}>
						Settings
					</DropdownMenuItem>
				</DropdownMenuContent>
			</DropdownMenu>
			<Dialog open={settingsOpen} onOpenChange={setSettingsOpen}>
				<DialogContent className="max-h-dvh overflow-y-auto sm:max-w-xl">
					<DialogHeader>
						<DialogTitle>Settings</DialogTitle>
						<DialogDescription>Make the app feel like yours.</DialogDescription>
					</DialogHeader>
					<div className="space-y-6 pt-2">
						<section aria-labelledby="appearance-heading">
							<h2
								id="appearance-heading"
								className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
							>
								Appearance
							</h2>
							<div className="mt-3 flex items-center justify-between gap-4 rounded-lg border bg-card p-4">
								<div className="flex items-start gap-3">
									<div className="rounded-md bg-muted p-2 text-muted-foreground">
										{isDark ? (
											<Moon className="size-4" aria-hidden="true" />
										) : (
											<Sun className="size-4" aria-hidden="true" />
										)}
									</div>
									<div>
										<p className="text-sm font-medium">Theme</p>
										<p className="mt-1 text-sm text-muted-foreground">
											Choose your preferred appearance.
										</p>
									</div>
								</div>
								<Button
									variant="outline"
									size="sm"
									onClick={toggleTheme}
									aria-label={`Theme: ${isDark ? "Dark" : "Light"}`}
								>
									{isDark ? "Dark" : "Light"}
								</Button>
							</div>
						</section>
						<QuotaDisplaySetting />
						{showTrayOption ? (
							<section aria-labelledby="desktop-heading">
								<h2
									id="desktop-heading"
									className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
								>
									Desktop
								</h2>
								{isError ? (
									<div
										role="alert"
										className="mt-3 rounded-lg border p-4 text-sm"
									>
										<p>Could not load desktop preferences.</p>
										<Button
											variant="outline"
											size="sm"
											className="mt-3"
											onClick={() => void refetch()}
										>
											Retry
										</Button>
									</div>
								) : isPending ? (
									<p className="mt-3 text-sm text-muted-foreground">
										Loading preferences…
									</p>
								) : (
									<div className="mt-3 divide-y rounded-lg border bg-card">
										<div className="flex items-center justify-between gap-4 p-4">
											<div className="flex items-start gap-3">
												<div className="rounded-md bg-muted p-2 text-muted-foreground">
													<PanelBottomClose
														className="size-4"
														aria-hidden="true"
													/>
												</div>
												<div>
													<p className="text-sm font-medium">
														Run in background
													</p>
													<p className="mt-1 text-sm text-muted-foreground">
														Keep the app in the system tray when closed.
													</p>
												</div>
											</div>
											<Switch
												aria-label="Run in background"
												checked={minimizeToTray}
												disabled={mutation.isPending}
												onCheckedChange={(checked) =>
													mutation.mutate({
														preferences: {
															minimizeToTray: checked,
															trayShortcut,
														},
														reason: "tray-behavior",
													})
												}
											/>
										</div>
										<div className="flex items-center justify-between gap-4 p-4">
											<div className="flex items-start gap-3">
												<div className="rounded-md bg-muted p-2 text-muted-foreground">
													<Keyboard className="size-4" aria-hidden="true" />
												</div>
												<div>
													<p className="text-sm font-medium">Tray shortcut</p>
													<p className="mt-1 text-sm text-muted-foreground">
														Open the tray menu from anywhere.
													</p>
												</div>
											</div>
											<Button
												variant="outline"
												size="sm"
												aria-label={`Tray shortcut: ${trayShortcut ?? "Not set"}`}
												disabled={mutation.isPending}
												onClick={() => setShortcutDialogOpen(true)}
											>
												{trayShortcut ?? "Not set"}
											</Button>
										</div>
									</div>
								)}
							</section>
						) : null}
					</div>
				</DialogContent>
			</Dialog>
			{showTrayOption ? (
				<TrayShortcutDialog
					open={shortcutDialogOpen}
					onOpenChange={setShortcutDialogOpen}
					currentShortcut={trayShortcut}
					isPending={mutation.isPending}
					onSave={(nextShortcut) =>
						mutation.mutate({
							preferences: { minimizeToTray, trayShortcut: nextShortcut },
							reason: "tray-shortcut",
						})
					}
				/>
			) : null}
		</>
	);
}
