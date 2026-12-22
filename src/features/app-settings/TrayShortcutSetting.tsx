import { Keyboard } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";

export function TrayShortcutSetting({
	shortcut,
	disabled,
	onConfigure,
}: {
	shortcut: string | null;
	disabled: boolean;
	onConfigure: () => void;
}) {
	const { t } = useTranslation();
	return (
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
					aria-label={t("settings.shortcuts.trayShortcutValue", {
						value: shortcut ?? t("settings.shortcuts.notSet"),
					})}
					disabled={disabled}
					onClick={onConfigure}
				>
					{shortcut ?? t("settings.shortcuts.notSet")}
				</Button>
			</div>
		</div>
	);
}
