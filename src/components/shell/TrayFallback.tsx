import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { openMainWindow, quitApp } from "@/lib/ipc/tray";
import { ThemeProvider } from "./ThemeProvider";

/** Recovery screen for the tray popover, which has no other way out when it fails. */
export function TrayFallback({ onRetry }: { onRetry: () => void }) {
	const { t } = useTranslation();
	return (
		<ThemeProvider>
			<div
				role="alert"
				className="flex w-screen flex-col gap-2 rounded-lg border border-border bg-popover p-3 text-xs text-popover-foreground"
			>
				<p className="font-medium">{t("shell.unexpectederror")}</p>
				<Button size="sm" onClick={onRetry}>
					{t("shell.tryagain")}
				</Button>
				<Button
					variant="outline"
					size="sm"
					onClick={() => void openMainWindow()}
				>
					{t("accounts.claude.trayHeader.openApp")}
				</Button>
				<Button variant="ghost" size="sm" onClick={() => void quitApp()}>
					{t("accounts.claude.tray.quit")}
				</Button>
			</div>
		</ThemeProvider>
	);
}
