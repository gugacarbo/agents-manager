import { useTranslation } from "react-i18next";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

export function McpStaleDraft({ onDiscard }: { onDiscard: () => void }) {
	const { t } = useTranslation();
	return (
		<Alert>
			<AlertDescription>
				<p>{t("mcps.staledraft")}</p>
				<Button variant="outline" size="sm" onClick={onDiscard}>
					{t("mcps.loadfromdisk")}
				</Button>
			</AlertDescription>
		</Alert>
	);
}
