import { useAppHotkeys, useHotkey } from "@tanstack/react-hotkeys";
import {
	Keyboard,
	Moon,
	PanelBottomClose,
	Settings2,
	SlidersHorizontal,
	Sun,
} from "lucide-react";
import { useState } from "react";
import { useTheme } from "@/components/theme-provider";
import { TrayShortcutDialog } from "@/components/tray-shortcut-dialog";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuLabel,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import {
	AppearanceSetting,
	HotkeySettings,
	QuotaDisplaySetting,
	SettingsHotkeyHint,
	SettingsNavigation,
} from "@/features/app-settings";
import { useTrayPreferences } from "@/lib/use-tray-preferences";
export function AppPreferencesMenu({
	showTrayOption,
}: {
	showTrayOption: boolean;
}) {
	const { theme, toggleTheme } = useTheme();
	const isDark = theme === "dark";
	const [settingsOpen, setSettingsOpen] = useState(false);
	useHotkey(useAppHotkeys()["settings.open"], () => setSettingsOpen(true));
	const [settingsSearch, setSettingsSearch] = useState("");
	const query = settingsSearch.trim().toLowerCase();
	const matches = (text: string) => !query || text.includes(query);
	const appearanceMatches = matches(
		"appearance theme dark light choose your preferred appearance",
	);
	const quotaMatches = matches(
		"quota display show quota as usage services service default used remaining",
	);
	const shortcutsMatches = matches(
		"keyboard shortcuts hotkeys command palette sidebar toggle open",
	);
	const desktopMatches =
		showTrayOption &&
		matches(
			"desktop run in background system tray closed shortcut open menu anywhere",
		);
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
						className="h-12 w-full justify-start gap-2 px-4 group-data-[state=collapsed]/sidebar:md:justify-center group-data-[state=collapsed]/sidebar:md:px-0"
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
					className="w-52"
					aria-label="App preferences"
				>
					<DropdownMenuLabel className="text-xs font-medium text-muted-foreground">
						Preferences
					</DropdownMenuLabel>
					<DropdownMenuSeparator />
					<DropdownMenuItem
						onSelect={(event) => {
							event.preventDefault();
							toggleTheme();
						}}
					>
						{isDark ? <Moon aria-hidden="true" /> : <Sun aria-hidden="true" />}
						Theme{" "}
						<span className="ml-auto text-muted-foreground">
							{isDark ? "Dark" : "Light"}
						</span>
					</DropdownMenuItem>
					<DropdownMenuItem onSelect={() => setSettingsOpen(true)}>
						<Settings2 aria-hidden="true" />
						Settings <SettingsHotkeyHint />
					</DropdownMenuItem>
				</DropdownMenuContent>
			</DropdownMenu>
			<Dialog open={settingsOpen} onOpenChange={setSettingsOpen}>
				<DialogContent
					aria-describedby={undefined}
					className="h-160 max-h-dvh gap-0 overflow-hidden p-0 sm:max-w-5xl"
				>
					<div className="flex min-h-0 flex-col sm:flex-row">
						<aside className="shrink-0 bg-sidebar p-5 sm:w-56">
							<DialogTitle className="mb-5 pr-8">Settings</DialogTitle>
							<Input
								type="search"
								aria-label="Search settings"
								placeholder="Search settings…"
								value={settingsSearch}
								onChange={(event) => setSettingsSearch(event.target.value)}
							/>
							<SettingsNavigation
								showTrayOption={showTrayOption}
								onNavigate={() => setSettingsSearch("")}
							/>
						</aside>
						<div className="min-h-0 min-w-0 flex-1 space-y-6 overflow-y-auto p-6 sm:p-8">
							{appearanceMatches ? (
								<AppearanceSetting isDark={isDark} toggleTheme={toggleTheme} />
							) : null}
							{quotaMatches ? <QuotaDisplaySetting /> : null}
							{shortcutsMatches ? <HotkeySettings /> : null}
							{desktopMatches ? (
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
											className="mt-3 rounded-lg border border-border p-4 text-sm"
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
										<div className="mt-3 divide-y divide-border rounded-lg border border-border bg-card">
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
							{!appearanceMatches &&
							!quotaMatches &&
							!shortcutsMatches &&
							!desktopMatches ? (
								<p className="text-sm text-muted-foreground" role="status">
									No settings found.
								</p>
							) : null}
						</div>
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
