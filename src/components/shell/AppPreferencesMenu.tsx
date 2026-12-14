import { useAppHotkeys, useHotkey } from "@tanstack/react-hotkeys";
import { Keyboard, SlidersHorizontal } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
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
	LanguageSetting,
	QuotaDisplaySetting,
	SettingsHotkeyHint,
	SettingsNavigation,
	type SettingsSearchKey,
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
	const { t } = useTranslation();
	const { theme, toggleTheme } = useTheme();
	const isDark = theme === "dark";
	const [settingsOpen, setSettingsOpen] = useState(false);
	useHotkey(useAppHotkeys()["settings.open"], () => setSettingsOpen(true));
	const [settingsSearch, setSettingsSearch] = useState("");
	const [section, setSection] = useState<SettingsSection>("appearance-heading");
	const query = settingsSearch.trim().toLowerCase();
	const matches = (searchKeys: readonly SettingsSearchKey[]) =>
		!query || searchKeys.some((key) => t(key).toLowerCase().includes(query));
	const appearanceMatches = matches([
		"settings.search.appearance",
		"settings.search.appearanceEn",
	]);
	const languageMatches = matches([
		"settings.search.language",
		"settings.search.languageEn",
		"settings.language.heading",
		"settings.language.label",
	]);
	const environmentsMatches = matches([
		"settings.search.environments",
		"settings.search.environmentsEn",
	]);
	const quotaMatches = matches([
		"settings.search.quota",
		"settings.search.quotaEn",
	]);
	const shortcutsMatches = matches([
		"settings.search.shortcuts",
		"settings.search.shortcutsEn",
	]);
	const desktopMatches =
		showTrayOption &&
		matches(["settings.search.desktop", "settings.search.desktopEn"]);
	const updatesMatches =
		showTrayOption &&
		matches(["settings.search.updates", "settings.search.updatesEn"]);
	const helpMatches = matches([
		"settings.search.help",
		"settings.search.helpEn",
	]);
	const [shortcutDialogOpen, setShortcutDialogOpen] = useState(false);
	const { data, isPending, isError, refetch, mutation } = useTrayPreferences(
		showTrayOption,
		setShortcutDialogOpen,
	);
	const minimizeToTray = data?.minimizeToTray ?? true;
	const trayShortcut = data?.trayShortcut ?? null;
	const launchOnStartup = data?.launchOnStartup ?? true;
	// `null` (polling off) must survive: `?? 3` would resurrect the default.
	const quotaRefreshIntervalMins = data ? data.quotaRefreshIntervalMins : 3;
	return (
		<>
			<Button
				variant="ghost"
				className="w-full justify-start gap-2 px-4 group-data-[state=collapsed]/sidebar:md:justify-center group-data-[state=collapsed]/sidebar:md:px-0"
				aria-label={t("settings.title")}
				onClick={() => setSettingsOpen(true)}
			>
				<SlidersHorizontal className="size-4" aria-hidden="true" />
				<span className="group-data-[state=collapsed]/sidebar:md:hidden">
					{t("settings.title")}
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
							<DialogTitle className="mb-4 pr-8">
								{t("settings.title")}
							</DialogTitle>
							<Input
								type="search"
								aria-label={t("settings.searchLabel")}
								placeholder={t("settings.searchPlaceholder")}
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
							{languageMatches && (query || section === "language-heading") ? (
								<LanguageSetting />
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
														<p className="text-sm font-medium">
															{t("settings.shortcuts.trayShortcut")}
														</p>
														<p className="mt-1 text-sm text-muted-foreground">
															{t("settings.shortcuts.trayShortcutDescription")}
														</p>
													</div>
												</div>
												<Button
													variant="outline"
													size="sm"
													aria-label={t(
														"settings.shortcuts.trayShortcutValue",
														{
															value:
																trayShortcut ?? t("settings.shortcuts.notSet"),
														},
													)}
													disabled={mutation.isPending}
													onClick={() => setShortcutDialogOpen(true)}
												>
													{trayShortcut ?? t("settings.shortcuts.notSet")}
												</Button>
											</div>
										</div>
									) : null}
									<HotkeySettings
										trayShortcut={showTrayOption ? trayShortcut : null}
									/>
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
										quotaRefreshIntervalMins,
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
							!languageMatches &&
							!environmentsMatches &&
							!quotaMatches &&
							!shortcutsMatches &&
							!desktopMatches &&
							!updatesMatches &&
							!helpMatches ? (
								<p className="text-sm text-muted-foreground" role="status">
									{t("settings.notFound")}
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
								quotaRefreshIntervalMins,
							},
							reason: "tray-shortcut",
						})
					}
				/>
			) : null}
		</>
	);
}
