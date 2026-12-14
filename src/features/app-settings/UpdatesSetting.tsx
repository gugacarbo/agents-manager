import { Download, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
	formatDownloadPercent,
	useAppUpdater,
} from "@/lib/hooks/use-app-updater";
import { i18n } from "@/lib/i18n";
import { isTauriRuntime } from "@/lib/ipc/agents";
import { formatUpdateError, needsElevationWarning } from "@/lib/ipc/updater";

export function UpdatesSetting() {
	const { t } = useTranslation();
	const desktop = isTauriRuntime();
	const {
		currentVersion,
		update,
		isChecking,
		checkError,
		isInstalling,
		downloadProgress,
		installError,
		checkNow,
		installUpdate,
	} = useAppUpdater(desktop);

	const percent = formatDownloadPercent(downloadProgress);
	// Errors are phase-specific: an install failure is not a check failure.
	// Elevation warning is fail-safe for unknown formats (see updater.ts).
	const showElevationWarning = update
		? needsElevationWarning(update.bundleFormat)
		: false;

	async function handleCheckNow() {
		try {
			const next = await checkNow();
			if (next) {
				toast.success(
					i18n.t("settings.updates.updateavailabletoast", {
						version: next.version,
					}),
				);
			} else {
				toast.success(i18n.t("settings.youareonthelatest"));
			}
		} catch (error) {
			toast.error(formatUpdateError(error, "check"));
		}
	}

	async function handleInstall() {
		try {
			await installUpdate();
		} catch (error) {
			toast.error(formatUpdateError(error, "install"));
		}
	}

	if (!desktop) {
		return (
			<section aria-labelledby="updates-heading">
				<h2
					id="updates-heading"
					className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
				>
					{t("settings.updates.heading")}
				</h2>
				<p className="mt-3 text-sm text-muted-foreground">
					{t("settings.updates.desktoponly")}
				</p>
			</section>
		);
	}

	return (
		<section aria-labelledby="updates-heading">
			<h2
				id="updates-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				{t("settings.updates.heading")}
			</h2>
			<div className="mt-3 divide-y divide-border rounded-lg border border-border bg-card">
				<div className="flex flex-wrap items-center justify-between gap-4 p-4">
					<div className="flex items-start gap-3">
						<div className="rounded-md bg-muted p-2 text-muted-foreground">
							<Download className="size-4" aria-hidden="true" />
						</div>
						<div>
							<p className="text-sm font-medium">
								{update
									? t("settings.updates.availableversion", {
											version: update.version,
										})
									: t("settings.updates.applicationversion")}
							</p>
							<p className="mt-1 text-sm text-muted-foreground">
								{currentVersion
									? t("settings.updates.currentversion", {
											version: currentVersion,
										})
									: t("settings.updates.webdescription")}
							</p>
							{showElevationWarning ? (
								<p className="mt-1 text-sm text-muted-foreground">
									{t("settings.updates.elevationwarning")}
								</p>
							) : null}
						</div>
					</div>
					<div className="flex items-center gap-2">
						<Button
							type="button"
							variant="outline"
							size="sm"
							disabled={isChecking || isInstalling}
							onClick={() => void handleCheckNow()}
						>
							<RefreshCw className="size-4" aria-hidden="true" />
							{isChecking
								? t("settings.updates.checking")
								: t("settings.updates.checkforupdates")}
						</Button>
						{update ? (
							<Button
								type="button"
								size="sm"
								disabled={isInstalling}
								onClick={() => void handleInstall()}
							>
								{isInstalling
									? percent !== null
										? t("settings.updates.downloadingpercent", { percent })
										: t("settings.updates.installing")
									: t("settings.updates.updateandrestart")}
							</Button>
						) : null}
					</div>
				</div>
				{update?.body ? (
					<div className="p-4">
						<p className="text-xs font-medium uppercase tracking-wider text-muted-foreground">
							{t("settings.releasenotes")}
						</p>
						<p className="mt-1.5 whitespace-pre-line text-sm text-muted-foreground">
							{update.body}
						</p>
					</div>
				) : null}
			</div>
			{installError ? (
				<Alert variant="destructive" className="mt-3">
					<AlertTitle>{t("settings.updates.installfailed")}</AlertTitle>
					<AlertDescription>{installError}</AlertDescription>
				</Alert>
			) : checkError ? (
				<Alert variant="destructive" className="mt-3">
					<AlertTitle>{t("settings.updatecheckfailed")}</AlertTitle>
					<AlertDescription>{checkError}</AlertDescription>
				</Alert>
			) : null}
		</section>
	);
}
