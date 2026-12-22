import type { ComponentProps } from "react";
import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import type { UsageTone } from "@/lib/utils/usage-tone";
import { cn } from "@/lib/utils/utils";

const TONE_CLASS: Record<UsageTone, string> = {
	normal: "text-foreground",
	warning: "font-semibold text-primary",
	critical: "font-semibold text-destructive",
};

interface SidebarAccountWindow {
	label: string;
	/** Percentage in the user's display preference; null when unavailable. */
	value: number | null;
	tone: UsageTone;
}

export interface SidebarAccountUsageProps {
	name: string;
	detail: string;
	windows: readonly SidebarAccountWindow[];
	gauge: Pick<
		ComponentProps<typeof QuotaHexGauge>,
		"plan" | "label" | "hasProblem" | "colors"
	>;
	status?: "active" | "problem";
	/** Gauge-only rendering used while the usage panel is collapsed. */
	compact?: boolean;
}

/** Account row content for the sidebar usage panel: gauge, name and windows. */
export function SidebarAccountUsage({
	name,
	detail,
	windows,
	gauge,
	status,
	compact = false,
}: SidebarAccountUsageProps) {
	const expandedOnly = compact
		? "hidden"
		: "group-data-[state=collapsed]/sidebar:md:hidden";
	return (
		<span className="flex items-center justify-center gap-2">
			<QuotaHexGauge {...gauge} className={compact ? "size-4.5" : "size-5"} />
			<span className={cn("min-w-0 flex-1", expandedOnly)}>
				<span className="flex items-center gap-1.5">
					<span className="min-w-0 truncate text-xs font-medium text-foreground">
						{name}
					</span>
					{status ? (
						<span
							aria-hidden="true"
							className={cn(
								"size-1.5 shrink-0 rounded-full",
								status === "problem"
									? "bg-destructive"
									: "bg-success-foreground",
							)}
						/>
					) : null}
				</span>
				<span className="block truncate text-2xs text-muted-foreground">
					{detail}
				</span>
			</span>
			<span className={cn("shrink-0 text-2xs", expandedOnly)}>
				{windows.map((window) => (
					<span key={window.label} className="flex justify-end gap-1.5">
						<span className="text-muted-foreground">{window.label}</span>
						<span
							className={cn(
								"min-w-8 text-right font-mono tabular-nums",
								window.value === null
									? "text-muted-foreground"
									: TONE_CLASS[window.tone],
							)}
						>
							{window.value === null ? "—" : `${Math.round(window.value)}%`}
						</span>
					</span>
				))}
			</span>
		</span>
	);
}
