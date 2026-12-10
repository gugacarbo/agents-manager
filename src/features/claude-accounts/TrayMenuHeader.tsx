import { ExternalLink, Layers, RefreshCw } from "lucide-react";
import { BrandMark } from "@/components/shell/BrandMark";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils/utils";

interface TrayMenuHeaderProps {
	isBusy: boolean;
	isRefreshing: boolean;
	extrasExpanded: boolean;
	showExtrasToggle: boolean;
	onOpenMainWindow: () => void;
	onToggleExtras: () => void;
	onRefresh: () => void;
}

/** Header bar of the system tray popover with app link, extra-icons toggle, and refresh action. */
export function TrayMenuHeader({
	isBusy,
	isRefreshing,
	extrasExpanded,
	showExtrasToggle,
	onOpenMainWindow,
	onToggleExtras,
	onRefresh,
}: TrayMenuHeaderProps) {
	return (
		<header
			data-tauri-drag-region=""
			className="flex items-center justify-between gap-2 border-b border-border px-2.5 py-1.25"
		>
			<Button
				type="button"
				variant="ghost"
				size="sm"
				aria-label="Open Agents Manager"
				title="Open Agents Manager"
				onClick={onOpenMainWindow}
				className="h-7 min-w-0 gap-2 px-1.5 py-1 font-semibold tracking-tight hover:bg-transparent hover:text-inherit group-data-[pointer-inside=true]/tray:hover:bg-accent group-data-[pointer-inside=true]/tray:hover:text-accent-foreground"
			>
				<BrandMark className="size-5 shrink-0" />
				<span className="truncate text-xs">Agents Manager</span>
				<ExternalLink
					className="size-3 shrink-0 text-muted-foreground"
					aria-hidden="true"
				/>
			</Button>
			<div className="flex shrink-0 items-center gap-0.5">
				{showExtrasToggle && (
					<Button
						type="button"
						variant="ghost"
						size="sm"
						aria-pressed={extrasExpanded}
						aria-label={
							extrasExpanded ? "Hide extra tray icons" : "Show extra tray icons"
						}
						title={
							extrasExpanded ? "Hide extra tray icons" : "Show extra tray icons"
						}
						onClick={onToggleExtras}
						className={cn(
							"size-7 shrink-0 p-0 hover:bg-transparent hover:text-inherit group-data-[pointer-inside=true]/tray:hover:bg-accent group-data-[pointer-inside=true]/tray:hover:text-accent-foreground",
							extrasExpanded &&
								"bg-primary/10 text-primary hover:bg-primary/10 hover:text-primary",
						)}
					>
						<Layers className="size-3.5" aria-hidden="true" />
					</Button>
				)}
				<Button
					type="button"
					variant="ghost"
					size="sm"
					disabled={isBusy}
					aria-label="Refresh quotas"
					title="Refresh quotas"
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
