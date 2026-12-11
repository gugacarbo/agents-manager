import { Download, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { formatDownloadPercent } from "@/lib/hooks/use-app-updater";
import type { UpdateDownloadProgress } from "@/lib/ipc/updater";

export function AppUpdateBanner({
	version,
	isInstalling,
	downloadProgress,
	onInstall,
	onDismiss,
}: {
	version: string;
	isInstalling: boolean;
	downloadProgress: UpdateDownloadProgress | null;
	onInstall: () => void;
	onDismiss: () => void;
}) {
	const { t } = useTranslation();
	const percent = formatDownloadPercent(downloadProgress);
	const statusText = isInstalling
		? percent !== null
			? `Downloading v${version} (${percent}%)…`
			: `Installing v${version}…`
		: `Version v${version} is ready to install.`;

	return (
		<output
			aria-live="polite"
			className="flex flex-wrap items-center justify-between gap-3 border-b border-border bg-card px-4 py-2 text-sm sm:px-6"
		>
			<div className="flex min-w-0 items-center gap-2.5">
				<Download
					className="size-4 shrink-0 text-muted-foreground"
					aria-hidden="true"
				/>
				<span className="truncate font-medium text-foreground">
					{t("shell.updateavailable")}
				</span>
				<span className="truncate text-muted-foreground">{statusText}</span>
			</div>
			<div className="flex shrink-0 items-center gap-2">
				<Button
					type="button"
					variant="secondary"
					size="sm"
					disabled={isInstalling}
					onClick={onInstall}
				>
					{isInstalling ? "Updating…" : "Update & restart"}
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
