import { Download, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { formatDownloadPercent } from "@/lib/hooks/use-app-updater";
import {
	needsElevationWarning,
	type UpdateBundleFormat,
	type UpdateDownloadProgress,
} from "@/lib/ipc/updater";

export function AppUpdateBanner({
	version,
	bundleFormat,
	isInstalling,
	downloadProgress,
	onInstall,
	onDismiss,
}: {
	version: string;
	bundleFormat?: UpdateBundleFormat;
	isInstalling: boolean;
	downloadProgress: UpdateDownloadProgress | null;
	onInstall: () => void;
	onDismiss: () => void;
}) {
	const { t } = useTranslation();
	const percent = formatDownloadPercent(downloadProgress);
	const statusText = isInstalling
		? percent !== null
			? t("shell.downloadingversion", { version, percent })
			: t("shell.installingversion", { version })
		: t("shell.versionreadytoinstall", { version });

	// Announce progress to assistive tech only at coarse steps (every 25%),
	// not on every downloaded chunk / integer percent.
	const [liveText, setLiveText] = useState("");
	const lastAnnouncedStep = useRef<number | null>(null);
	useEffect(() => {
		if (!isInstalling) {
			lastAnnouncedStep.current = null;
			setLiveText("");
			return;
		}
		const step =
			percent === null ? null : Math.min(100, Math.round(percent / 25) * 25);
		if (step !== lastAnnouncedStep.current) {
			lastAnnouncedStep.current = step;
			setLiveText(
				step === null
					? t("shell.installingversion", { version })
					: t("shell.downloadingversion", { version, percent: step }),
			);
		}
	}, [isInstalling, percent, t, version]);

	return (
		<output className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-card px-4 py-2 text-sm sm:px-6">
			<span className="sr-only" role="status" aria-live="polite">
				{liveText}
			</span>
			<div className="flex min-w-0 flex-wrap items-center gap-2.5">
				<Download
					className="size-4 shrink-0 text-muted-foreground"
					aria-hidden="true"
				/>
				<span className="truncate font-medium text-foreground">
					{t("shell.updateavailable")}
				</span>
				<span className="truncate text-muted-foreground">{statusText}</span>
				{needsElevationWarning(bundleFormat) ? (
					<span className="basis-full text-xs text-muted-foreground">
						{t("settings.updates.elevationwarning")}
					</span>
				) : null}
			</div>
			<div className="flex shrink-0 items-center gap-2">
				<Button
					type="button"
					variant="secondary"
					size="sm"
					disabled={isInstalling}
					onClick={onInstall}
				>
					{isInstalling ? t("shell.updating") : t("shell.updateandrestart")}
				</Button>
				<Button
					type="button"
					variant="ghost"
					size="sm"
					aria-label={t("shell.dismissupdatenotification")}
					disabled={isInstalling}
					onClick={onDismiss}
				>
					<X className="size-4" aria-hidden="true" />
				</Button>
			</div>
		</output>
	);
}
