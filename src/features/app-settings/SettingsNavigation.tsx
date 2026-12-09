import {
	ChartPie,
	Download,
	Keyboard,
	Monitor,
	Server,
	Sun,
} from "lucide-react";
import { Button } from "@/components/ui/button";

export type SettingsSection =
	| "appearance-heading"
	| "quota-heading"
	| "shortcuts-heading"
	| "desktop-heading"
	| "updates-heading"
	| "environments-heading";

export function SettingsNavigation({
	showTrayOption,
	selected,
	onNavigate,
}: {
	showTrayOption: boolean;
	selected: SettingsSection | null;
	onNavigate: (section: SettingsSection) => void;
}) {
	return (
		<nav
			aria-label="Settings sections"
			className="mt-4 flex gap-1 overflow-x-auto sm:flex-col sm:overflow-visible"
		>
			{(
				[
					{ id: "appearance-heading", label: "Appearance", icon: Sun },
					{ id: "quota-heading", label: "Quota display", icon: ChartPie },
					{ id: "environments-heading", label: "Environments", icon: Server },
					{ id: "shortcuts-heading", label: "Shortcuts", icon: Keyboard },
					...(showTrayOption
						? [
								{ id: "desktop-heading", label: "Desktop", icon: Monitor },
								{ id: "updates-heading", label: "Updates", icon: Download },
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
		</nav>
	);
}
