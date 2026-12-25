import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import {
	displayQuota,
	type QuotaDisplay,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";
import { useQuotaGaugeThresholds } from "@/lib/hooks/quota-gauge-thresholds";
import {
	formatHoverQuotaSegment,
	formatPercentText,
	formatTrayReset,
} from "@/lib/utils/quota-reset";
import {
	quotaWindowTone,
	shortWindowLabel,
	type UsageTone,
} from "@/lib/utils/usage-tone";
import { cn } from "@/lib/utils/utils";
import type { TrayQuotaWindow } from "./tray-account-types";

type TrayService = "claude" | "codex" | "platon" | "meta" | "openrouter";

const TONE_TEXT_CLASS: Record<UsageTone, string> = {
	normal: "",
	warning: "font-semibold text-primary",
	critical: "font-semibold text-destructive",
};

function QuotaProgressBar({
	used,
	tone,
	hasProblem,
	service,
}: {
	used: number | null;
	tone: UsageTone;
	hasProblem: boolean;
	service: TrayService;
}) {
	const preference = useQuotaDisplay();
	// Unavailable quota (null) is not 0%: render no progressbar at all so
	// assistive tech never hears "0%" for a value that is unknown.
	if (used === null) return null;
	const pct = Math.max(
		0,
		Math.min(100, displayQuota(used, preference, service).value ?? 0),
	);
	return (
		<Progress
			aria-hidden="true"
			value={pct}
			className={cn(
				"h-1.5 flex-1 bg-foreground/15",
				(hasProblem || tone === "critical") &&
					"*:data-[slot=progress-indicator]:bg-destructive",
			)}
		/>
	);
}

// Tooltip trigger only: focus/hover reveals detail; the button intentionally has no click action.
function UnavailableWindowRow({ window }: { window: TrayQuotaWindow }) {
	const { t } = useTranslation();
	return (
		<Tooltip>
			<TooltipTrigger asChild>
				<Button
					type="button"
					variant="ghost"
					size="xs"
					aria-label={t("accounts.quota.windowUnavailable", {
						label: window.label,
					})}
					className="flex h-auto min-h-8 w-full items-center justify-start gap-2 rounded-sm px-1 py-0.5 text-left font-normal whitespace-normal text-muted-foreground hover:bg-accent hover:text-accent-foreground"
				>
					<span className="w-24 shrink-0 leading-4 font-medium wrap-anywhere text-foreground">
						{window.label}
					</span>
					<span className="min-w-0 flex-1 wrap-anywhere">
						{t("widgets.quotaUnavailableHint")}
					</span>
				</Button>
			</TooltipTrigger>
			<TooltipContent side="top" className="text-xs">
				{t("accounts.quota.windowUnavailable", { label: window.label })}
			</TooltipContent>
		</Tooltip>
	);
}

// Tooltip trigger only: focus/hover reveals detail; the button intentionally has no click action.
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
	const { t } = useTranslation();
	const thresholds = useQuotaGaugeThresholds();
	if (window.used === null) return <UnavailableWindowRow window={window} />;
	const tone = quotaWindowTone(
		shortWindowLabel(window.label),
		window.used,
		thresholds,
	);
	const quota = displayQuota(window.used, preference, service);
	const shown = {
		...quota,
		value: quota.value === null ? null : Math.round(quota.value),
	};
	const reset = formatTrayReset(window.resetAt, nowMs);
	const hover = formatHoverQuotaSegment(
		window.hoverLabel ?? window.label,
		shown.value,
		window.resetAt,
		window.includeDateInHover ?? false,
	);
	return (
		<Tooltip>
			<TooltipTrigger asChild>
				<Button
					type="button"
					variant="ghost"
					size="xs"
					aria-label={t("accounts.quota.windowSummary", {
						label: window.label,
						percent: formatPercentText(shown.value),
						reset: reset ?? t("accounts.quota.notAvailable"),
					})}
					className="flex min-h-8 w-full items-center justify-start gap-2 rounded-sm px-1 py-0.5 font-normal text-muted-foreground hover:bg-accent hover:text-accent-foreground"
				>
					<span className="w-24 shrink-0 leading-4 font-medium wrap-anywhere text-foreground">
						{window.label}
					</span>
					<QuotaProgressBar
						used={window.used}
						tone={tone}
						hasProblem={hasProblem}
						service={service}
					/>
					<span
						className={cn(
							"w-11 shrink-0 text-right text-sm font-semibold tabular-nums",
							TONE_TEXT_CLASS[tone],
						)}
						title={shown.label}
					>
						{formatPercentText(shown.value)}
					</span>
					<span className="w-16 shrink-0 text-right tabular-nums">
						{reset ?? t("accounts.quota.notAvailable")}
					</span>
				</Button>
			</TooltipTrigger>
			<TooltipContent side="top" className="text-xs">
				{hover}
			</TooltipContent>
		</Tooltip>
	);
}

/** Quota rows of the tray card: compact bars with detail on hover/focus. */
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
