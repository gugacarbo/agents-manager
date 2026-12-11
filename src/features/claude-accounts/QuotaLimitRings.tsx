import { useId } from "react";
import { useTranslation } from "react-i18next";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type {
	QuotaIconPlan,
	QuotaTone,
	QuotaTrackTone,
} from "@/lib/ipc/claude-accounts";
import { cn } from "@/lib/utils/utils";

const OUTER_TONE_CLASS: Record<QuotaTone, string> = {
	normal: "text-success-foreground",
	warning: "text-primary",
	critical: "text-destructive",
	offline: "text-primary/40",
};

const OUTER_TRACK_CLASS: Record<QuotaTrackTone, string> = {
	neutral: "stroke-border",
	warning: "stroke-primary/30",
	critical: "stroke-destructive/30",
	bottleneck: "stroke-destructive/30",
	offline: "stroke-primary/40",
};

const INNER_TONE_CLASS: Record<QuotaTone, string> = {
	normal: "text-primary",
	warning: "text-primary",
	critical: "text-destructive",
	offline: "text-transparent",
};

const INNER_TRACK_CLASS: Record<QuotaTrackTone, string> = {
	neutral: "fill-muted-foreground/20",
	warning: "fill-primary/25",
	critical: "fill-destructive/25",
	bottleneck: "fill-destructive/35",
	offline: "fill-muted-foreground/20",
};

/** Tray-style quota indicator: outer 5h ring and vertically filled 7d center driven by Rust's QuotaIconPlan. */
export function NestedLimitRings({
	plan,
	fiveHour,
	sevenDay,
	hasProblem = false,
	className,
	label,
}: {
	plan: QuotaIconPlan;
	fiveHour: number | null;
	sevenDay: number | null;
	hasProblem?: boolean;
	className?: string;
	label?: string;
}) {
	const { t } = useTranslation();
	const clipId = useId();
	const preference = useQuotaDisplay();
	const five = displayQuota(fiveHour, preference, "claude");
	const seven = displayQuota(sevenDay, preference, "claude");
	const fiveHourLabel =
		five.value === null
			? t("accounts.claude.rings.fiveHourUnavailable")
			: t("accounts.claude.rings.fiveHourValue", {
					percent: five.value,
					meaning: five.label,
				});
	const sevenDayLabel =
		seven.value === null
			? t("accounts.claude.rings.sevenDayUnavailable")
			: t("accounts.claude.rings.sevenDayValue", {
					percent: seven.value,
					meaning: seven.label,
				});

	const outerLevel = plan.offline ? 0 : (plan.outerPct ?? 0);
	const innerLevel = plan.offline ? 0 : (plan.innerPct ?? 0);
	const outerColor = hasProblem
		? "text-destructive"
		: OUTER_TONE_CLASS[plan.outerTone];
	const outerTrackClass = hasProblem
		? "stroke-destructive/30"
		: OUTER_TRACK_CLASS[plan.outerTrackTone];
	const innerColor = hasProblem
		? "text-destructive"
		: INNER_TONE_CLASS[plan.innerTone];
	const innerTrackClass = hasProblem
		? "fill-destructive/25"
		: INNER_TRACK_CLASS[plan.innerTrackTone];

	return (
		<span
			role="img"
			aria-label={
				label ??
				t("accounts.claude.rings.summary", {
					fiveHour: fiveHourLabel,
					sevenDay: sevenDayLabel,
				})
			}
			className={cn(
				"inline-flex size-6 shrink-0 items-center justify-center",
				className,
			)}
		>
			<svg viewBox="0 0 100 100" className="size-full" aria-hidden="true">
				<defs>
					<clipPath id={clipId}>
						<path d="M50 19 76.85 34.5 76.85 65.5 50 81 23.15 65.5 23.15 34.5Z" />
					</clipPath>
				</defs>
				<path
					data-quota="5h-track"
					d="M50 9 85.5 29.5 85.5 70.5 50 91 14.5 70.5 14.5 29.5Z"
					fill="none"
					strokeWidth="13"
					strokeLinejoin="round"
					strokeDasharray={plan.offline ? "10 8" : undefined}
					className={outerTrackClass}
				/>
				<path
					data-quota="5h"
					d="M50 9 85.5 29.5 85.5 70.5 50 91 14.5 70.5 14.5 29.5Z"
					fill="none"
					stroke="currentColor"
					strokeWidth="13"
					strokeLinejoin="round"
					pathLength="100"
					strokeDasharray={`${outerLevel} 100`}
					className={outerColor}
				/>
				<path
					data-quota="7d-track"
					d="M50 19 76.85 34.5 76.85 65.5 50 81 23.15 65.5 23.15 34.5Z"
					className={innerTrackClass}
				/>
				<rect
					data-quota="7d"
					x="0"
					y={81 - innerLevel * 0.62}
					width="100"
					height={innerLevel * 0.62}
					clipPath={`url(#${clipId})`}
					fill="currentColor"
					className={innerColor}
				/>
				{plan.showExclamation && (
					<text
						x="50"
						y="66"
						textAnchor="middle"
						className="fill-foreground text-5xl font-bold"
					>
						!
					</text>
				)}
			</svg>
		</span>
	);
}
