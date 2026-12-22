import { Activity, ExternalLink, Layers, RefreshCw } from "lucide-react";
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

/** Header bar of the system tray popover with app link, extra-icons toggle, and refresh action. */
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
		<header className="flex items-center justify-between gap-2 border-b border-border px-2.5 py-1.25">
			<Button
				type="button"
				variant="ghost"
				size="sm"
				aria-label={t("accounts.claude.trayHeader.openApp")}
				title={t("accounts.claude.trayHeader.openApp")}
				onClick={onOpenMainWindow}
				className="h-7 min-w-0 gap-2 px-1.5 py-1 font-semibold tracking-tight hover:bg-transparent hover:text-inherit group-data-[pointer-inside=true]/tray:hover:bg-accent group-data-[pointer-inside=true]/tray:hover:text-accent-foreground"
			>
				<BrandMark className="size-5 shrink-0" />
				<span className="truncate text-xs">{t("app.name")}</span>
				<ExternalLink
					className="size-3 shrink-0 text-muted-foreground"
					aria-hidden="true"
				/>
			</Button>
			<div className="flex shrink-0 items-center gap-0.5">
				<Button
					type="button"
					variant="ghost"
					size="sm"
					aria-pressed={monitorIconsExpanded}
					aria-label={monitorLabel}
					title={monitorLabel}
					onClick={onToggleMonitorIcons}
					className={cn(
						"size-7 shrink-0 p-0 hover:bg-transparent hover:text-inherit group-data-[pointer-inside=true]/tray:hover:bg-accent group-data-[pointer-inside=true]/tray:hover:text-accent-foreground",
						monitorIconsExpanded &&
							"bg-primary/10 text-primary hover:bg-primary/10 hover:text-primary",
					)}
				>
					<Activity className="size-3.5" aria-hidden="true" />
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
						"size-7 shrink-0 p-0 hover:bg-transparent hover:text-inherit group-data-[pointer-inside=true]/tray:hover:bg-accent group-data-[pointer-inside=true]/tray:hover:text-accent-foreground",
						extrasExpanded &&
							"bg-primary/10 text-primary hover:bg-primary/10 hover:text-primary",
					)}
				>
					<Layers className="size-3.5" aria-hidden="true" />
				</Button>
				<Button
					type="button"
					variant="ghost"
					size="sm"
					disabled={isBusy}
					aria-label={t("accounts.claude.trayHeader.refreshQuotas")}
					title={t("accounts.claude.trayHeader.refreshQuotas")}
					onClick={onRefresh}
					className="size-7 shrink-0 p-0 hover:bg-transparent hover:text-inherit group-data-[pointer-inside=true]/tray:hover:bg-accent group-data-[pointer-inside=true]/tray:hover:text-accent-foreground"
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
