import { Activity, AppWindow, Layers, RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { BrandMark } from "@/components/shell/BrandMark";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils/utils";

interface TrayMenuHeaderProps {
	isBusy: boolean;
	isRefreshing: boolean;
	extrasExpanded: boolean;
	monitorIconsExpanded: boolean;
	onOpenMainWindow: () => void;
	onToggleExtras: () => void;
	onToggleMonitorIcons: () => void;
	onRefresh: () => void;
}

/** Header bar of the system tray popover with app link, labeled toggles, and refresh action. */
export function TrayMenuHeader({
	isBusy,
	isRefreshing,
	extrasExpanded,
	monitorIconsExpanded,
	onOpenMainWindow,
	onToggleExtras,
	onToggleMonitorIcons,
	onRefresh,
}: TrayMenuHeaderProps) {
	const { t } = useTranslation();
	const extrasLabel = extrasExpanded
		? t("accounts.claude.trayHeader.hideExtraIcons")
		: t("accounts.claude.trayHeader.showExtraIcons");
	const monitorLabel = monitorIconsExpanded
		? t("accounts.claude.trayHeader.hideMonitorIcons")
		: t("accounts.claude.trayHeader.showMonitorIcons");
	// No data-tauri-drag-region here (round-2 R3): the tray popover is not a
	// draggable main window, and granting allow-start-dragging to tray-menu
	// would widen its capability for no user-facing gain.
	return (
		<header className="flex items-center justify-between gap-1.5 border-b border-border px-2.5 py-1.5">
			<Button
				type="button"
				variant="ghost"
				size="sm"
				aria-label={t("accounts.claude.trayHeader.openApp")}
				title={t("accounts.claude.trayHeader.openApp")}
				onClick={onOpenMainWindow}
				className="min-w-0 shrink gap-1.5 px-1.5 font-semibold tracking-tight"
			>
				<BrandMark className="size-5 shrink-0" />
				<span className="truncate text-xs">{t("app.name")}</span>
				<AppWindow
					className="size-3.5 shrink-0 text-muted-foreground"
					aria-hidden="true"
				/>
			</Button>
			<div className="flex shrink-0 items-center gap-1">
				<Button
					type="button"
					variant="ghost"
					size="sm"
					aria-pressed={monitorIconsExpanded}
					aria-label={monitorLabel}
					title={monitorLabel}
					onClick={onToggleMonitorIcons}
					className={cn(
						"gap-1 px-2 font-medium",
						monitorIconsExpanded &&
							"bg-primary/10 text-primary hover:bg-primary/10 hover:text-primary",
					)}
				>
					<Activity className="size-3.5" aria-hidden="true" />
					<span>{t("accounts.claude.trayHeader.monitorToggle")}</span>
				</Button>
				<Button
					type="button"
					variant="ghost"
					size="sm"
					aria-pressed={extrasExpanded}
					aria-label={extrasLabel}
					title={extrasLabel}
					onClick={onToggleExtras}
					className={cn(
						"gap-1 px-2 font-medium",
						extrasExpanded &&
							"bg-primary/10 text-primary hover:bg-primary/10 hover:text-primary",
					)}
				>
					<Layers className="size-3.5" aria-hidden="true" />
					<span>{t("accounts.claude.trayHeader.extrasToggle")}</span>
				</Button>
				<Button
					type="button"
					variant="ghost"
					size="icon-sm"
					disabled={isBusy}
					aria-label={t("accounts.claude.trayHeader.refreshQuotas")}
					title={t("accounts.claude.trayHeader.refreshQuotas")}
					aria-busy={isRefreshing}
					onClick={onRefresh}
				>
					<RefreshCw
						className={cn("size-3.5", isRefreshing && "animate-spin")}
						aria-hidden="true"
					/>
				</Button>
			</div>
		</header>
	);
}
