import {
	ArrowLeftRight,
	Cpu,
	Gpu,
	HardDrive,
	type LucideIcon,
	MemoryStick,
	Network,
	Zap,
} from "lucide-react";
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

const METRIC_ICONS: Record<SystemMonitorMetricKey, LucideIcon> = {
	cpu: Cpu,
	ram: MemoryStick,
	swap: ArrowLeftRight,
	gpu: Gpu,
	network: Network,
	storage: HardDrive,
	power: Zap,
};

export interface SidebarSystemMonitorRowProps {
	metric: SystemMonitorMetricKey;
	percent: number | null;
	valueText: string;
	tooltipLines: readonly string[];
	unavailable?: boolean;
	/** Side-by-side rendering used when the monitor block is collapsed: icon on
	 * top, a mini bar below it — or the current value when there is no bar. */
	compact?: boolean;
	onClick?: () => void;
}

/** Single compact metric row inside the expanded sidebar system monitor. */
export function SidebarSystemMonitorRow({
	metric,
	percent,
	valueText,
	tooltipLines,
	unavailable = false,
	compact = false,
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
	const Icon = METRIC_ICONS[metric];
	const showBar = !unavailable && clampedPercent !== null;

	return (
		<Tooltip>
			<TooltipTrigger asChild>
				<Button
					variant="ghost"
					size="xs"
					aria-label={`${fullName}: ${accessibleValue}`}
					className={cn(
						"h-5 w-full justify-start gap-2 rounded-sm px-1.5 font-normal hover:bg-accent",
						compact &&
							"h-auto w-full flex-col items-center justify-start gap-1 whitespace-normal px-1 py-1",
						// Network carries two rates; give its value two grid columns.
						compact && metric === "network" && "col-span-2",
					)}
					onClick={onClick}
				>
					{compact ? (
						<>
							<Icon
								className={cn(
									"size-4 shrink-0",
									unavailable
										? "text-muted-foreground/50"
										: "text-muted-foreground",
								)}
								aria-hidden="true"
							/>
							<span className="flex min-h-8 w-full items-center justify-center">
								{showBar ? (
									<Progress
										value={clampedPercent}
										className="h-1 w-8"
										aria-hidden="true"
									/>
								) : (
									<span
										className={cn(
											"text-center font-mono text-2xs leading-tight tabular-nums",
											metric === "network"
												? "break-words"
												: "whitespace-nowrap",
											unavailable ? "text-muted-foreground" : "text-foreground",
										)}
									>
										{displayValue}
									</span>
								)}
							</span>
						</>
					) : (
						<>
							<span className="w-9 shrink-0 text-left font-medium text-muted-foreground">
								{shortLabel}
							</span>
							{showBar ? (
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
						</>
					)}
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
