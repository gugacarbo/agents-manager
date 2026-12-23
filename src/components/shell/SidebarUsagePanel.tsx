import { ChevronDown } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
	setSystemMonitorCollapsed,
	useSystemMonitorPreferences,
} from "@/lib/hooks/system-monitor-preferences";
import { cn } from "@/lib/utils/utils";
import {
	SidebarSystemMonitor,
	type SidebarSystemMonitorProps,
} from "./SidebarSystemMonitor";
import { SystemMonitorPopover } from "./SystemMonitorPopover";

export interface SidebarUsagePanelProps {
	/** Account sections; each provider must render its own `<section>`. */
	accounts?: (compact: boolean) => ReactNode;
	monitor?: SidebarSystemMonitorProps;
}

/**
 * Sidebar footer panel listing account quotas and host telemetry together.
 * Stays hidden until at least one account section or the monitor renders.
 */
export function SidebarUsagePanel({
	accounts,
	monitor,
}: SidebarUsagePanelProps) {
	const { t } = useTranslation();
	const { collapsed } = useSystemMonitorPreferences();

	return (
		<div
			data-testid="sidebar-usage"
			data-compact={collapsed}
			className="group/usage hidden min-h-0 shrink overflow-y-auto border-t border-border px-2 pt-1 pb-2 md:min-h-24 has-data-[usage=metrics]:block md:has-[section]:block"
		>
			<div className="flex h-7 items-center justify-between pl-2 group-data-[state=collapsed]/sidebar:md:hidden">
				<span className="text-xs font-medium text-muted-foreground">
					{t("shell.usage.title")}
				</span>
				<span className="flex items-center">
					{collapsed ? null : <SystemMonitorPopover />}
					<Button
						variant="ghost"
						size="icon-xs"
						aria-label={
							collapsed ? t("shell.usage.expand") : t("shell.usage.collapse")
						}
						aria-expanded={!collapsed}
						onClick={() => setSystemMonitorCollapsed(!collapsed)}
					>
						<ChevronDown
							className={cn(
								"size-3.5 text-muted-foreground transition-transform",
								collapsed && "-rotate-90",
							)}
							aria-hidden="true"
						/>
					</Button>
				</span>
			</div>
			<div
				className={cn(
					"hidden max-h-44 overflow-y-auto border-border md:block md:group-has-data-[usage=metrics]/usage:has-[section]:mb-1.5 md:group-has-data-[usage=metrics]/usage:has-[section]:border-b md:group-has-data-[usage=metrics]/usage:has-[section]:pb-1.5",
					collapsed && "md:flex md:flex-wrap md:gap-0.5",
				)}
			>
				{accounts?.(collapsed)}
			</div>
			<SidebarSystemMonitor {...monitor} />
		</div>
	);
}
