import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import type { SystemMonitorMetricKey } from "@/lib/hooks/system-monitor-preferences";
import { cn } from "@/lib/utils/utils";

export interface SidebarSystemMonitorRowProps {
	metric: SystemMonitorMetricKey;
	percent: number | null;
	valueText: string;
	tooltipLines: readonly string[];
	unavailable?: boolean;
	onClick?: () => void;
}

/** Single compact metric row inside the expanded sidebar system monitor. */
export function SidebarSystemMonitorRow({
	metric,
	percent,
	valueText,
	tooltipLines,
	unavailable = false,
	onClick,
}: SidebarSystemMonitorRowProps) {
	const { t } = useTranslation();
	const shortLabel = t(`systemMonitor.metrics.${metric}`);
	const fullName = t(`systemMonitor.metricNames.${metric}`);
	const displayValue = unavailable ? "—" : valueText;
	const accessibleValue = unavailable
		? t("systemMonitor.unavailable")
		: valueText;
	const clampedPercent =
		percent === null ? null : Math.min(100, Math.max(0, percent));

	return (
		<Tooltip>
			<TooltipTrigger asChild>
				<Button
					variant="ghost"
					size="xs"
					aria-label={`${fullName}: ${accessibleValue}`}
					className="h-5 w-full justify-start gap-2 rounded-sm px-1.5 font-normal hover:bg-accent"
					onClick={onClick}
				>
					<span className="w-9 shrink-0 text-left font-medium text-muted-foreground">
						{shortLabel}
					</span>
					{!unavailable && clampedPercent !== null ? (
						<Progress
							value={clampedPercent}
							className="h-1.5 min-w-6 flex-1"
							aria-hidden="true"
						/>
					) : (
						<span className="flex-1" aria-hidden="true" />
					)}
					<span
						className={cn(
							"min-w-0 shrink-0 truncate text-right font-mono text-2xs tabular-nums",
							unavailable ? "text-muted-foreground" : "text-foreground",
						)}
					>
						{displayValue}
					</span>
				</Button>
			</TooltipTrigger>
			<TooltipContent side="right" className="space-y-0.5">
				<p className="font-medium">{fullName}</p>
				{tooltipLines.length > 0 ? (
					tooltipLines.map((line) => <p key={line}>{line}</p>)
				) : unavailable ? (
					<p>{t("systemMonitor.unavailable")}</p>
				) : null}
			</TooltipContent>
		</Tooltip>
	);
}
