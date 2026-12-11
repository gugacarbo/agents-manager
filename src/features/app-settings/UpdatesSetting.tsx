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
import { formatUpdateError } from "@/lib/ipc/updater";

export function UpdatesSetting() {
	const { t } = useTranslation();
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
	} = useAppUpdater(true);

	const percent = formatDownloadPercent(downloadProgress);
	const errorMessage = installError ?? checkError;

	async function handleCheckNow() {
		try {
			const next = await checkNow();
			if (next) {
				toast.success(`Update v${next.version} is available.`);
			} else {
				toast.success(i18n.t("settings.youareonthelatest"));
			}
		} catch (error) {
			toast.error(formatUpdateError(error));
		}
	}

	async function handleInstall() {
		try {
			await installUpdate();
		} catch (error) {
			toast.error(formatUpdateError(error));
		}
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
									? `Version v${update.version} available`
									: "Application version"}
							</p>
							<p className="mt-1 text-sm text-muted-foreground">
								{currentVersion
									? `Current version: v${currentVersion}.`
									: "Check GitHub Releases for newer desktop builds."}
							</p>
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
							{isChecking ? "Checking…" : "Check for updates"}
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
										? `Downloading ${percent}%…`
										: "Installing…"
									: "Update & restart"}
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
			{errorMessage ? (
				<Alert variant="destructive" className="mt-3">
					<AlertTitle>{t("settings.updatecheckfailed")}</AlertTitle>
					<AlertDescription>{errorMessage}</AlertDescription>
				</Alert>
			) : null}
		</section>
	);
}
