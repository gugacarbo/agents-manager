import { ArrowLeft, CircleHelp } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";

export function SettingsHelpControl({
	isHelp,
	onBack,
	onOpenHelp,
}: {
	isHelp: boolean;
	onBack: () => void;
	onOpenHelp: () => void;
}) {
	const { t } = useTranslation();
	return (
		<div className="mb-4 flex justify-end">
			{isHelp ? (
				<Button
					variant="link"
					size="sm"
					className="h-auto gap-1.5 px-0 text-muted-foreground hover:text-foreground"
					onClick={onBack}
				>
					<ArrowLeft aria-hidden="true" />
					{t("settings.backToSettings")}
				</Button>
			) : (
				<Button
					variant="link"
					size="sm"
					className="h-auto gap-1.5 px-0 text-muted-foreground hover:text-foreground"
					onClick={onOpenHelp}
				>
					<CircleHelp aria-hidden="true" />
					{t("settings.help.heading")}
				</Button>
			)}
		</div>
	);
}
