import { useAppHotkeys, useHotkey } from "@tanstack/react-hotkeys";
import { Keyboard, SlidersHorizontal } from "lucide-react";
import { useState } from "react";
import { useTheme } from "@/components/shell/ThemeProvider";
import { TrayShortcutDialog } from "@/components/shell/TrayShortcutDialog";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import {
	AppearanceSetting,
	DesktopSetting,
	HelpSetting,
	HotkeySettings,
	QuotaDisplaySetting,
	SettingsHotkeyHint,
	SettingsNavigation,
	type SettingsSection,
	UpdatesSetting,
} from "@/features/app-settings";
import { EnvironmentSwitcher } from "@/features/environments";
import { useTrayPreferences } from "@/lib/hooks/use-tray-preferences";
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
	const [section, setSection] = useState<SettingsSection>("appearance-heading");
	const query = settingsSearch.trim().toLowerCase();
	const matches = (text: string) => !query || text.includes(query);
	const appearanceMatches = matches(
		"appearance theme dark light choose your preferred appearance",
	);
	const environmentsMatches = matches(
		"environments environment ssh remote local connection",
	);
	const quotaMatches = matches(
		"quota display show quota as usage services service default used remaining",
	);
	const shortcutsMatches = matches(
		"keyboard shortcuts hotkeys command palette sidebar toggle open tray shortcut menu anywhere",
	);
	const desktopMatches =
		showTrayOption &&
		matches(
			"desktop run in background system tray closed start automatically startup login sign in launch on startup",
		);
	const updatesMatches =
		showTrayOption &&
		matches("updates update version check for updates release install");
	const helpMatches = matches(
		"help tray indicator icon quota hexagon ring 5h 7d bottleneck offline reading guide",
	);
	const [shortcutDialogOpen, setShortcutDialogOpen] = useState(false);
	const { data, isPending, isError, refetch, mutation } = useTrayPreferences(
		showTrayOption,
		setShortcutDialogOpen,
	);
	const minimizeToTray = data?.minimizeToTray ?? true;
	const trayShortcut = data?.trayShortcut ?? null;
	const launchOnStartup = data?.launchOnStartup ?? true;
	return (
		<>
			<Button
				variant="ghost"
				className="w-full justify-start gap-2 px-4 group-data-[state=collapsed]/sidebar:md:justify-center group-data-[state=collapsed]/sidebar:md:px-0"
				aria-label="Settings"
				onClick={() => setSettingsOpen(true)}
			>
				<SlidersHorizontal className="size-4" aria-hidden="true" />
				<span className="group-data-[state=collapsed]/sidebar:md:hidden">
					Settings
				</span>
				<span className="ml-auto group-data-[state=collapsed]/sidebar:md:hidden">
					<SettingsHotkeyHint />
				</span>
			</Button>
			<Dialog open={settingsOpen} onOpenChange={setSettingsOpen}>
				<DialogContent
					aria-describedby={undefined}
					className="settings-dialog h-200 max-h-dvh gap-0 overflow-hidden p-0 sm:max-w-4xl motion-safe:data-[state=open]:animate-[settings-dialog-open_160ms_ease-out]"
				>
					<div className="flex min-h-0 flex-col sm:h-full sm:flex-row">
						<aside className="flex shrink-0 flex-col bg-sidebar p-3 sm:h-full sm:w-56">
							<DialogTitle className="mb-4 pr-8">Settings</DialogTitle>
							<Input
								type="search"
								aria-label="Search settings"
								placeholder="Search settings…"
								value={settingsSearch}
								onChange={(event) => setSettingsSearch(event.target.value)}
							/>
							<SettingsNavigation
								showTrayOption={showTrayOption}
								selected={query ? null : section}
								onNavigate={(next) => {
									setSection(next);
									setSettingsSearch("");
								}}
							/>
						</aside>
						<div className="min-h-0 min-w-0 flex-1 space-y-6 overflow-y-auto p-6 sm:p-8">
							{appearanceMatches &&
							(query || section === "appearance-heading") ? (
								<AppearanceSetting isDark={isDark} toggleTheme={toggleTheme} />
							) : null}
							{environmentsMatches &&
							(query || section === "environments-heading") ? (
								<section aria-labelledby="environments-heading">
									<EnvironmentSwitcher>{null}</EnvironmentSwitcher>
								</section>
							) : null}
							{quotaMatches && (query || section === "quota-heading") ? (
								<QuotaDisplaySetting />
							) : null}
							{shortcutsMatches &&
							(query || section === "shortcuts-heading") ? (
								<>
									{showTrayOption && !isPending && !isError ? (
										<div className="rounded-lg border border-border bg-card">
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
									) : null}
									<HotkeySettings />
								</>
							) : null}
							{desktopMatches && (query || section === "desktop-heading") ? (
								<DesktopSetting
									isError={isError}
									isPending={isPending}
									refetch={refetch}
									preferences={{
										minimizeToTray,
										trayShortcut,
										launchOnStartup,
									}}
									mutation={mutation}
								/>
							) : null}
							{updatesMatches && (query || section === "updates-heading") ? (
								<UpdatesSetting />
							) : null}
							{helpMatches && (query || section === "help-heading") ? (
								<HelpSetting />
							) : null}
							{!appearanceMatches &&
							!environmentsMatches &&
							!quotaMatches &&
							!shortcutsMatches &&
							!desktopMatches &&
							!updatesMatches &&
							!helpMatches ? (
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
							preferences: {
								minimizeToTray,
								trayShortcut: nextShortcut,
								launchOnStartup,
							},
							reason: "tray-shortcut",
						})
					}
				/>
			) : null}
		</>
	);
}
