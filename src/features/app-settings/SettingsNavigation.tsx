import { ChartPie, Keyboard, Monitor, Sun } from "lucide-react";
import { Button } from "@/components/ui/button";

export function SettingsNavigation({
	showTrayOption,
	onNavigate,
}: {
	showTrayOption: boolean;
	onNavigate: () => void;
}) {
	return (
		<nav
			aria-label="Settings sections"
			className="mt-4 flex gap-1 overflow-x-auto sm:flex-col sm:overflow-visible"
		>
			{[
				{ id: "appearance-heading", label: "Appearance", icon: Sun },
				{ id: "quota-heading", label: "Quota display", icon: ChartPie },
				{ id: "shortcuts-heading", label: "Shortcuts", icon: Keyboard },
				...(showTrayOption
					? [{ id: "desktop-heading", label: "Desktop", icon: Monitor }]
					: []),
			].map(({ id, label, icon: Icon }) => (
				<Button
					key={id}
					type="button"
					variant="ghost"
					size="sm"
					className="shrink-0 justify-start text-muted-foreground hover:text-foreground sm:w-full"
					onClick={() => {
						onNavigate();
						requestAnimationFrame(() =>
							document.getElementById(id)?.scrollIntoView({ block: "start" }),
						);
					}}
				>
					<Icon aria-hidden="true" />
					{label}
				</Button>
			))}
		</nav>
	);
}
