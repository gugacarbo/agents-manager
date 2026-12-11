import { PanelBottomClose, Rocket } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import type { AppPreferences } from "@/lib/ipc/preferences";

type DesktopPreferenceMutation = {
	isPending: boolean;
	mutate: (input: {
		preferences: AppPreferences;
		reason: "tray-behavior" | "launch-on-startup";
	}) => void;
};

export function DesktopSetting({
	isError,
	isPending,
	refetch,
	preferences,
	mutation,
}: {
	isError: boolean;
	isPending: boolean;
	refetch: () => void;
	preferences: AppPreferences;
	mutation: DesktopPreferenceMutation;
}) {
	const { t } = useTranslation();
	const {
		minimizeToTray,
		trayShortcut,
		launchOnStartup,
		quotaRefreshIntervalMins,
	} = preferences;
	return (
		<section aria-labelledby="desktop-heading">
			<h2
				id="desktop-heading"
				className="text-xs font-semibold uppercase tracking-wider text-muted-foreground"
			>
				{t("settings.desktop.heading")}
			</h2>
			{isError ? (
				<div
					role="alert"
					className="mt-3 rounded-lg border border-border p-4 text-sm"
				>
					<p>{t("settings.couldnotloaddesktoppreferences")}</p>
					<Button
						variant="outline"
						size="sm"
						className="mt-3"
						onClick={() => void refetch()}
					>
						{t("accounts.common.retry")}
					</Button>
				</div>
			) : isPending ? (
				<p className="mt-3 text-sm text-muted-foreground">
					{t("settings.loadingpreferences")}
				</p>
			) : (
				<div className="mt-3 divide-y divide-border rounded-lg border border-border bg-card">
					<div className="flex items-center justify-between gap-4 p-4">
						<div className="flex items-start gap-3">
							<div className="rounded-md bg-muted p-2 text-muted-foreground">
								<PanelBottomClose className="size-4" aria-hidden="true" />
							</div>
							<div>
								<p className="text-sm font-medium">
									{t("settings.runinbackground")}
								</p>
								<p className="mt-1 text-sm text-muted-foreground">
									{t("settings.keeptheappinthe")}
								</p>
							</div>
						</div>
						<Switch
							aria-label={t("settings.runinbackground")}
							checked={minimizeToTray}
							disabled={mutation.isPending}
							onCheckedChange={(checked) =>
								mutation.mutate({
									preferences: {
										minimizeToTray: checked,
										trayShortcut,
										launchOnStartup,
										quotaRefreshIntervalMins,
									},
									reason: "tray-behavior",
								})
							}
						/>
					</div>
					<div className="flex items-center justify-between gap-4 p-4">
						<div className="flex items-start gap-3">
							<div className="rounded-md bg-muted p-2 text-muted-foreground">
								<Rocket className="size-4" aria-hidden="true" />
							</div>
							<div>
								<p className="text-sm font-medium">
									{t("settings.startwhenyousignin")}
								</p>
								<p className="mt-1 text-sm text-muted-foreground">
									{t("settings.opentheappautomaticallywhen")}
								</p>
							</div>
						</div>
						<Switch
							aria-label={t("settings.startwhenyousignin")}
							checked={launchOnStartup}
							disabled={mutation.isPending}
							onCheckedChange={(checked) =>
								mutation.mutate({
									preferences: {
										minimizeToTray,
										trayShortcut,
										launchOnStartup: checked,
										quotaRefreshIntervalMins,
									},
									reason: "launch-on-startup",
								})
							}
						/>
					</div>
				</div>
			)}
		</section>
	);
}
