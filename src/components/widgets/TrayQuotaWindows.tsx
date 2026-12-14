import { Progress } from "@/components/ui/progress";
import {
	displayQuota,
	type QuotaDisplay,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";
import {
	formatHoverQuotaSegment,
	formatPercentText,
	formatTrayReset,
} from "@/lib/utils/quota-reset";
import { cn } from "@/lib/utils/utils";
import type { TrayQuotaWindow } from "./TrayAccountItem";

type TrayService = "claude" | "codex" | "platon" | "meta" | "openrouter";

function QuotaProgressBar({
	used,
	hasProblem,
	service,
}: {
	used: number | null;
	hasProblem: boolean;
	service: TrayService;
}) {
	const preference = useQuotaDisplay();
	// Unavailable quota (null) is not 0%: render no progressbar at all so
	// assistive tech never hears "0%" for a value that is unknown.
	if (used === null) {
		return <span aria-hidden="true" className="h-1.5 flex-1" />;
	}
	const pct = Math.max(
		0,
		Math.min(100, displayQuota(used, preference, service).value ?? 0),
	);
	return (
		<Progress
			role="progressbar"
			value={pct}
			className={cn(
				"h-1.5 flex-1 bg-foreground/15",
				(hasProblem || (used !== null && used >= 85)) &&
					"*:data-[slot=progress-indicator]:bg-destructive",
			)}
		/>
	);
}

function QuotaWindowRow({
	window,
	nowMs,
	preference,
	service,
	hasProblem,
}: {
	window: TrayQuotaWindow;
	nowMs: number;
	preference: QuotaDisplay;
	service: TrayService;
	hasProblem: boolean;
}) {
	const shown = displayQuota(window.used, preference, service);
	const reset = formatTrayReset(window.resetAt, nowMs);
	const hover = formatHoverQuotaSegment(
		window.hoverLabel ?? window.label,
		shown.value,
		window.resetAt,
		window.includeDateInHover ?? false,
	);
	return (
		<div className="col-span-4 grid">
			<div className="text-2xs col-start-1 row-start-1 flex h-4 items-center gap-1.5 text-muted-foreground transition-opacity group-data-[hovered=true]:invisible group-data-[hovered=true]:opacity-0 group-has-[:focus-visible]:invisible group-has-[:focus-visible]:opacity-0">
				<span className="w-16 shrink-0 truncate font-medium text-muted-foreground/80">
					{window.label}
				</span>
				<QuotaProgressBar
					used={window.used}
					hasProblem={hasProblem}
					service={service}
				/>
				<span
					className="w-9 shrink-0 text-right tabular-nums"
					title={shown.label}
				>
					{formatPercentText(shown.value)}
				</span>
				<span className="w-16 shrink-0 text-right tabular-nums">
					{reset ?? "—"}
				</span>
			</div>
			<span className="text-2xs invisible col-start-1 row-start-1 flex h-4 items-center truncate text-muted-foreground tabular-nums opacity-0 transition-opacity group-data-[hovered=true]:visible group-data-[hovered=true]:opacity-100 group-has-[:focus-visible]:visible group-has-[:focus-visible]:opacity-100">
				{hover}
			</span>
		</div>
	);
}

/** Quota rows of the tray card: compact bars by default, detailed reset clocks on hover. */
export function TrayQuotaWindows({
	windows,
	nowMs,
	preference,
	service,
	hasProblem,
}: {
	windows: TrayQuotaWindow[];
	nowMs: number;
	preference: QuotaDisplay;
	service: TrayService;
	hasProblem: boolean;
}) {
	return (
		<div className="grid w-full gap-y-0.5">
			{windows.map((window) => (
				<QuotaWindowRow
					key={`${window.label}-${window.used ?? "n/a"}`}
					window={window}
					nowMs={nowMs}
					preference={preference}
					service={service}
					hasProblem={hasProblem}
				/>
			))}
		</div>
	);
}
