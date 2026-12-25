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
	name,
	tone,
	hasProblem,
	service,
}: {
	used: number | null;
	name: string;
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
			role="progressbar"
			aria-label={name}
			value={pct}
			className={cn(
				"h-1.5 flex-1 bg-foreground/15",
				(hasProblem || tone === "critical") &&
					"*:data-[slot=progress-indicator]:bg-destructive",
			)}
		/>
	);
}

function UnavailableWindowRow({ window }: { window: TrayQuotaWindow }) {
	const { t } = useTranslation();
	return (
		<Tooltip>
			<TooltipTrigger asChild>
				<Button
					variant="ghost"
					size="xs"
					className="flex h-auto min-h-6 w-full items-center justify-start gap-2 rounded-sm px-1 py-0.5 text-left font-normal whitespace-normal text-muted-foreground hover:bg-accent hover:text-accent-foreground"
				>
					<span className="w-20 shrink-0 truncate font-medium text-foreground">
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
					variant="ghost"
					size="xs"
					className="flex min-h-6 w-full items-center justify-start gap-2 rounded-sm px-1 py-0.5 font-normal text-muted-foreground hover:bg-accent hover:text-accent-foreground"
				>
					<span className="w-20 shrink-0 truncate font-medium">
						{window.label}
					</span>
					<QuotaProgressBar
						used={window.used}
						name={t("widgets.quotabar", { label: window.label })}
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
