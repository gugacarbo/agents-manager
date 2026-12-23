import { useTranslation } from "react-i18next";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { SystemMonitorOffNotice } from "./SystemMonitorOffNotice";

/** Page notices: the monitor is off, or history is kept in memory only. */
export function SystemMonitorNotices({ persistent }: { persistent?: boolean }) {
	const { t } = useTranslation();
	return (
		<>
			<SystemMonitorOffNotice />
			{persistent === false ? (
				<Alert>
					<AlertTitle>{t("systemMonitor.unsaved.title")}</AlertTitle>
					<AlertDescription>
						{t("systemMonitor.unsaved.description")}
					</AlertDescription>
				</Alert>
			) : null}
		</>
	);
}
