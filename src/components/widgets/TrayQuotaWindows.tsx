import { useTranslation } from "react-i18next";
import { Progress } from "@/components/ui/progress";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { displayQuota, type QuotaDisplay } from "@/lib/hooks/quota-display";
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
	normal: "text-foreground",
	warning: "text-primary",
	critical: "text-destructive",
};

// Normal stays neutral so amber only appears once a window nears its limit.
const TONE_BAR_CLASS: Record<UsageTone, string> = {
	normal: "*:data-[slot=progress-indicator]:bg-muted-foreground",
	warning: "*:data-[slot=progress-indicator]:bg-primary",
	critical: "*:data-[slot=progress-indicator]:bg-destructive",
};

// Enlarged text leaves no room for one line: the label and bar take their own.
const ROW_CLASS =
	"flex min-h-5 w-full flex-wrap items-center gap-x-2 gap-y-1 text-left text-xs text-muted-foreground @3xs:flex-nowrap";
const NAME_COLUMN_CLASS =
	"w-full shrink-0 leading-4 font-medium wrap-anywhere text-foreground @3xs:w-24";

interface QuotaRow {
	window: TrayQuotaWindow;
	/** Displayed percentage (used or remaining), or null when unavailable. */
	value: number | null;
	reset: string | null;
	tone: UsageTone;
	/** Full sentence for assistive tech. */
	summary: string;
	/** Tooltip line with the exact reset time. */
	detail: string;
}

function QuotaWindowRow({ row }: { row: QuotaRow }) {
	const { t } = useTranslation();
	const { window, value, reset, tone } = row;
	// Unavailable quota is not 0%: show no bar for a value that is unknown.
	if (value === null) {
		return (
			<div className={ROW_CLASS}>
				<span className={NAME_COLUMN_CLASS}>{window.label}</span>
				<span className="min-w-0 flex-1 wrap-anywhere">
					{t("widgets.quotaUnavailableHint")}
				</span>
			</div>
		);
	}
	return (
		<div className={ROW_CLASS}>
			<span className={NAME_COLUMN_CLASS}>{window.label}</span>
			<Progress
				aria-hidden="true"
				data-tone={tone}
				value={value}
				className={cn(
					"h-1.5 w-full bg-foreground/15 @3xs:w-auto @3xs:flex-1",
					TONE_BAR_CLASS[tone],
				)}
			/>
			<span
				className={cn(
					"min-w-11 shrink-0 text-sm font-semibold tabular-nums @3xs:text-right",
					TONE_TEXT_CLASS[tone],
				)}
			>
				{formatPercentText(value)}
			</span>
			<span className="ml-auto min-w-16 shrink-0 text-right tabular-nums">
				{reset ?? t("accounts.quota.notAvailable")}
			</span>
		</div>
	);
}

/** Quota rows of the tray card: compact bars with exact reset times on hover/focus. */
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
	const { t } = useTranslation();
	const thresholds = useQuotaGaugeThresholds();
	const rows = windows.map((window): QuotaRow => {
		const quota = displayQuota(window.used, preference, service);
		if (quota.value === null) {
			const unavailable = t("accounts.quota.windowUnavailable", {
				label: window.label,
			});
			return {
				window,
				value: null,
				reset: null,
				tone: "normal",
				summary: unavailable,
				detail: unavailable,
			};
		}
		const value = Math.round(quota.value);
		const reset = formatTrayReset(window.resetAt, nowMs);
		const reading = {
			label: window.label,
			percent: formatPercentText(value),
			meaning: quota.label,
		};
		return {
			window,
			value,
			reset,
			tone: hasProblem
				? "critical"
				: quotaWindowTone(
						shortWindowLabel(window.label),
						window.used,
						thresholds,
					),
			summary: reset
				? t("accounts.quota.windowSummary", { ...reading, reset })
				: t("accounts.quota.windowSummaryNoReset", reading),
			detail: formatHoverQuotaSegment(
				window.hoverLabel ?? window.label,
				value,
				window.resetAt,
				window.includeDateInHover ?? false,
			),
		};
	});

	return (
		<Tooltip>
			<TooltipTrigger asChild>
				{/* biome-ignore lint/a11y/useSemanticElements: A fieldset is for form controls; these are readings. */}
				<div
					role="group"
					// biome-ignore lint/a11y/noNoninteractiveTabindex: One tab stop per account lets keyboard users reach the exact reset times.
					tabIndex={0}
					aria-label={rows.map((row) => row.summary).join("; ")}
					className="@container grid w-full gap-y-0.5 rounded-sm"
				>
					{rows.map((row) => (
						<QuotaWindowRow
							key={`${row.window.label}-${row.window.used ?? "n/a"}`}
							row={row}
						/>
					))}
				</div>
			</TooltipTrigger>
			<TooltipContent side="top" className="text-xs">
				{rows.map((row) => (
					<p key={`${row.window.label}-${row.window.used ?? "n/a"}`}>
						{row.detail}
					</p>
				))}
			</TooltipContent>
		</Tooltip>
	);
}
