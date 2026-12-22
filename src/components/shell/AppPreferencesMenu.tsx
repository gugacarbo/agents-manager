import { useAppHotkeys, useHotkey } from "@tanstack/react-hotkeys";
import { Keyboard, SlidersHorizontal } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTheme } from "@/components/shell/ThemeProvider";
import { TrayShortcutDialog } from "@/components/shell/TrayShortcutDialog";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import {
	AiModelsSetting,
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
	SystemMonitorSetting,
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
	useEffect(() => {
		const open = () => {
			setSection("ai-models-heading");
			setSettingsSearch("");
			setSettingsOpen(true);
		};
		window.addEventListener("open-ai-key-settings", open);
		return () => window.removeEventListener("open-ai-key-settings", open);
	}, []);
	const query = settingsSearch.trim().toLowerCase();
	const matches = (searchKeys: readonly SettingsSearchKey[]) =>
		!query || searchKeys.some((key) => t(key).toLowerCase().includes(query));
	const visible: Record<SettingsSection, boolean> = {
		"ai-models-heading": matches([
			"aiModels.title",
			"aiModels.source",
			"aiModels.key",
		]),
		"appearance-heading": matches([
			"settings.search.appearance",
			"settings.search.appearanceEn",
		]),
		"language-heading": matches([
			"settings.search.language",
			"settings.search.languageEn",
			"settings.language.heading",
			"settings.language.label",
		]),
		"environments-heading": matches([
			"settings.search.environments",
			"settings.search.environmentsEn",
		]),
		"quota-heading": matches([
			"settings.search.quota",
			"settings.search.quotaEn",
		]),
		"shortcuts-heading": matches([
			"settings.search.shortcuts",
			"settings.search.shortcutsEn",
		]),
		"desktop-heading":
			showTrayOption &&
			matches(["settings.search.desktop", "settings.search.desktopEn"]),
		"system-monitor-heading":
			showTrayOption &&
			matches([
				"settings.search.systemMonitor",
				"settings.search.systemMonitorEn",
			]),
		"updates-heading":
			showTrayOption &&
			matches(["settings.search.updates", "settings.search.updatesEn"]),
		"help-heading": matches(["settings.search.help", "settings.search.helpEn"]),
	};
	const show = (id: SettingsSection) =>
		visible[id] && (Boolean(query) || section === id);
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
	const desktopPreferences = {
		minimizeToTray,
		trayShortcut,
		launchOnStartup,
		quotaRefreshIntervalMins,
	};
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
							{show("appearance-heading") ? (
								<AppearanceSetting isDark={isDark} toggleTheme={toggleTheme} />
							) : null}
							{show("language-heading") ? <LanguageSetting /> : null}
							{show("ai-models-heading") ? <AiModelsSetting /> : null}
							{show("environments-heading") ? (
								<section aria-labelledby="environments-heading">
									<EnvironmentSwitcher>{null}</EnvironmentSwitcher>
								</section>
							) : null}
							{show("quota-heading") ? <QuotaDisplaySetting /> : null}
							{show("shortcuts-heading") ? (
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
							{show("desktop-heading") ? (
								<DesktopSetting
									isError={isError}
									isPending={isPending}
									refetch={refetch}
									preferences={desktopPreferences}
									mutation={mutation}
								/>
							) : null}
							{show("system-monitor-heading") ? <SystemMonitorSetting /> : null}
							{show("updates-heading") ? <UpdatesSetting /> : null}
							{show("help-heading") ? <HelpSetting /> : null}
							{!Object.values(visible).some(Boolean) ? (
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
								...desktopPreferences,
								trayShortcut: nextShortcut,
							},
							reason: "tray-shortcut",
						})
					}
				/>
			) : null}
		</>
	);
}
