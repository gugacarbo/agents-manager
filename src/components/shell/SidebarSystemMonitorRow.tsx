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
import { type UsageTone, usageTone } from "@/lib/utils/usage-tone";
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

const VALUE_TONE_CLASS: Record<UsageTone, string> = {
	normal: "text-foreground",
	warning: "font-semibold text-primary",
	critical: "font-semibold text-destructive",
};

const BAR_TONE_CLASS: Record<UsageTone, string> = {
	normal: "*:data-[slot=progress-indicator]:bg-muted-foreground",
	warning: "*:data-[slot=progress-indicator]:bg-primary",
	critical: "*:data-[slot=progress-indicator]:bg-destructive",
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

/** Metric row of the sidebar usage panel: icon, label, value and load bar. */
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
	const tone = usageTone(clampedPercent);
	const showBar = !unavailable && clampedPercent !== null;

	return (
		<Tooltip>
			<TooltipTrigger asChild>
				<Button
					variant="ghost"
					size="xs"
					aria-label={`${fullName}: ${accessibleValue}`}
					className={cn(
						"h-auto min-h-6 w-full justify-start gap-2 rounded-md px-2 py-0.5 font-normal hover:bg-accent",
						compact &&
							"flex-col justify-start gap-1 whitespace-normal px-1 py-1",
						// Network carries two rates; give its value two grid columns.
						compact && metric === "network" && "col-span-2",
					)}
					onClick={onClick}
				>
					<span className="flex w-5 shrink-0 justify-center">
						<Icon
							className={cn(
								"size-3.5",
								unavailable
									? "text-muted-foreground/50"
									: "text-muted-foreground",
							)}
							aria-hidden="true"
						/>
					</span>
					<span
						className={cn(
							compact ? "flex w-full justify-center" : "min-w-0 flex-1",
						)}
					>
						{compact && showBar ? null : (
							<span className="flex items-center justify-between gap-2">
								{compact ? null : (
									<span className="shrink-0 text-xs font-medium text-muted-foreground">
										{shortLabel}
									</span>
								)}
								<span
									className={cn(
										"flex min-w-0 flex-wrap gap-x-1.5 font-mono text-2xs tabular-nums",
										compact ? "justify-center leading-tight" : "justify-end",
										unavailable
											? "text-muted-foreground"
											: VALUE_TONE_CLASS[tone],
									)}
								>
									{/* Fast network rates wrap between down and up, never mid-value. */}
									{displayValue.split(/ (?=↑)/).map((part) => (
										<span key={part} className="whitespace-nowrap">
											{part}
										</span>
									))}
								</span>
							</span>
						)}
						{showBar ? (
							<Progress
								value={clampedPercent}
								className={cn(
									"h-0.5 bg-muted-foreground/20",
									compact && "mt-1.5 h-1 w-8",
									BAR_TONE_CLASS[tone],
								)}
								aria-hidden="true"
							/>
						) : null}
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
