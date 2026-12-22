import {
	Activity,
	ChartPie,
	CircleHelp,
	Download,
	Keyboard,
	KeyRound,
	Languages,
	Monitor,
	Server,
	Sun,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";

export type SettingsSearchKey =
	| "aiModels.title"
	| "aiModels.source"
	| "aiModels.key"
	| "settings.search.appearance"
	| "settings.search.appearanceEn"
	| "settings.search.language"
	| "settings.search.languageEn"
	| "settings.language.heading"
	| "settings.language.label"
	| "settings.search.environments"
	| "settings.search.environmentsEn"
	| "settings.search.quota"
	| "settings.search.quotaEn"
	| "settings.search.shortcuts"
	| "settings.search.shortcutsEn"
	| "settings.search.desktop"
	| "settings.search.desktopEn"
	| "settings.search.systemMonitor"
	| "settings.search.systemMonitorEn"
	| "settings.search.updates"
	| "settings.search.updatesEn"
	| "settings.search.help"
	| "settings.search.helpEn";

export type SettingsSection =
	| "ai-models-heading"
	| "appearance-heading"
	| "language-heading"
	| "quota-heading"
	| "shortcuts-heading"
	| "desktop-heading"
	| "system-monitor-heading"
	| "updates-heading"
	| "environments-heading"
	| "help-heading";

export function SettingsNavigation({
	showTrayOption,
	selected,
	onNavigate,
}: {
	showTrayOption: boolean;
	selected: SettingsSection | null;
	onNavigate: (section: SettingsSection) => void;
}) {
	const { t } = useTranslation();
	return (
		<nav
			aria-label={t("settings.navLabel")}
			className="mt-4 flex flex-1 gap-1 overflow-x-auto sm:flex-col sm:overflow-visible"
		>
			{(
				[
					{
						id: "appearance-heading",
						label: t("settings.appearance.heading"),
						icon: Sun,
					},
					{
						id: "language-heading",
						label: t("settings.language.heading"),
						icon: Languages,
					},
					{
						id: "ai-models-heading",
						label: t("aiModels.title"),
						icon: KeyRound,
					},
					{
						id: "quota-heading",
						label: t("settings.quota.heading"),
						icon: ChartPie,
					},
					{
						id: "environments-heading",
						label: t("settings.environments.heading"),
						icon: Server,
					},
					{
						id: "shortcuts-heading",
						label: t("settings.shortcuts.heading"),
						icon: Keyboard,
					},
					...(showTrayOption
						? [
								{
									id: "desktop-heading",
									label: t("settings.desktop.heading"),
									icon: Monitor,
								},
								{
									id: "system-monitor-heading",
									label: t("settings.systemMonitor.heading"),
									icon: Activity,
								},
								{
									id: "updates-heading",
									label: t("settings.updates.heading"),
									icon: Download,
								},
							]
						: []),
				] as const
			).map(({ id, label, icon: Icon }) => (
				<Button
					key={id}
					type="button"
					variant="ghost"
					size="sm"
					aria-current={selected === id ? "page" : undefined}
					className={
						selected === id
							? "shrink-0 justify-start bg-accent text-accent-foreground sm:w-full"
							: "shrink-0 justify-start text-muted-foreground hover:text-foreground sm:w-full"
					}
					onClick={() => {
						onNavigate(id as SettingsSection);
					}}
				>
					<Icon aria-hidden="true" />
					{label}
				</Button>
			))}
			<Button
				type="button"
				variant="link"
				size="sm"
				aria-current={selected === "help-heading" ? "page" : undefined}
				className="mt-4 shrink-0 justify-start gap-1.5 p-0 text-xs text-muted-foreground hover:text-foreground sm:mt-auto sm:w-full"
				onClick={() => onNavigate("help-heading")}
			>
				<CircleHelp className="size-3.5" aria-hidden="true" />
				{t("settings.help.heading")}
			</Button>
		</nav>
	);
}
