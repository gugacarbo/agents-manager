import { useTranslation } from "react-i18next";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	setSystemMonitorEnabled,
	useSystemMonitorPreferences,
} from "@/lib/hooks/system-monitor-preferences";

/** Explains that nothing is recorded while the monitor is off, with a button to turn it on. */
export function SystemMonitorOffNotice() {
	const { t } = useTranslation();
	const { enabled } = useSystemMonitorPreferences();
	if (enabled) {
		return null;
	}
	return (
		<Alert>
			<AlertTitle>{t("systemMonitor.off.title")}</AlertTitle>
			<AlertDescription className="flex flex-wrap items-center justify-between gap-3">
				<span>{t("systemMonitor.off.description")}</span>
				<Button
					size="sm"
					variant="outline"
					onClick={() => {
						setSystemMonitorEnabled(true);
					}}
				>
					{t("systemMonitor.off.turnOn")}
				</Button>
			</AlertDescription>
		</Alert>
	);
}
