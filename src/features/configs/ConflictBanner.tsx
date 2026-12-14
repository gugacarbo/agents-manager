import { useTranslation } from "react-i18next";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
export function ConflictBanner({
	busy,
	onReload,
}: {
	busy: boolean;
	onReload: (review: boolean) => void;
}) {
	const { t } = useTranslation();
	return (
		<Alert variant="destructive">
			<AlertTitle>{t("configs.filechangedondisk")}</AlertTitle>
			<AlertDescription className="w-full space-y-2">
				<p>{t("configs.filechangedondiskdescription")}</p>
				<div className="flex flex-wrap gap-2">
					<Button
						variant="outline"
						disabled={busy}
						onClick={() => onReload(false)}
					>
						{t("configs.reloadfromdisk")}
					</Button>
					<Button
						variant="outline"
						disabled={busy}
						onClick={() => onReload(true)}
					>
						{t("configs.overwritereviewdiff")}
					</Button>
				</div>
			</AlertDescription>
		</Alert>
	);
}
