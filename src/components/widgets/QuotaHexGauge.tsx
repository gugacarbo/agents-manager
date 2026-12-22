import { useId } from "react";
import type { ProviderGaugeColors } from "@/lib/hooks/quota-gauge-colors";
import type {
	QuotaIconPlan,
	QuotaTone,
	QuotaTrackTone,
} from "@/lib/ipc/quota-icon-plan";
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

function toneColor(colors: ProviderGaugeColors, tone: QuotaTone): string {
	return colors[tone];
}

function trackColor(
	colors: ProviderGaugeColors,
	track: QuotaTrackTone,
	kind: "outer" | "inner",
): string {
	switch (track) {
		case "warning":
			return colors.warning;
		case "critical":
		case "bottleneck":
			return colors.critical;
		case "offline":
			return kind === "outer" ? colors.offline : colors.normal;
		default:
			return colors.normal;
	}
}

/** Provider-neutral hexagonal quota gauge driven by Rust's QuotaIconPlan. */
export function QuotaHexGauge({
	plan,
	label,
	hasProblem = false,
	className,
	colors,
}: {
	plan: QuotaIconPlan;
	label: string;
	hasProblem?: boolean;
	className?: string;
	colors?: ProviderGaugeColors;
}) {
	const clipId = useId();

	const outerLevel = plan.offline ? 0 : (plan.outerPct ?? 0);
	const innerLevel = plan.offline ? 0 : (plan.innerPct ?? 0);
	const outerTone: QuotaTone = hasProblem ? "critical" : plan.outerTone;
	const innerTone: QuotaTone = hasProblem ? "critical" : plan.innerTone;

	const useCustom = colors !== undefined;
	const outerColorClass = OUTER_TONE_CLASS[outerTone];
	const innerColorClass = INNER_TONE_CLASS[innerTone];
	const outerTrackClass = hasProblem
		? "stroke-destructive/30"
		: OUTER_TRACK_CLASS[plan.outerTrackTone];
	const innerTrackClass = hasProblem
		? "fill-destructive/25"
		: INNER_TRACK_CLASS[plan.innerTrackTone];

	const outerStroke = useCustom ? toneColor(colors, outerTone) : "currentColor";
	const innerFill = useCustom ? toneColor(colors, innerTone) : "currentColor";
	const outerTrackStroke = useCustom
		? trackColor(colors, plan.outerTrackTone, "outer")
		: undefined;
	const innerTrackFill = useCustom
		? trackColor(colors, plan.innerTrackTone, "inner")
		: undefined;

	const outerTrackOpacity = useCustom
		? plan.outerTrackTone === "neutral"
			? 0.22
			: plan.outerTrackTone === "offline"
				? 0.4
				: 0.3
		: undefined;
	const innerTrackOpacity = useCustom
		? plan.innerTrackTone === "neutral" || plan.innerTrackTone === "offline"
			? 0.2
			: plan.innerTrackTone === "bottleneck"
				? 0.35
				: 0.25
		: undefined;

	return (
		<span
			role="img"
			aria-label={label}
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
					stroke={outerTrackStroke}
					strokeOpacity={outerTrackOpacity}
					className={useCustom ? undefined : outerTrackClass}
				/>
				<path
					data-quota="5h"
					d="M50 9 85.5 29.5 85.5 70.5 50 91 14.5 70.5 14.5 29.5Z"
					fill="none"
					strokeWidth="13"
					strokeLinejoin="round"
					strokeLinecap="round"
					pathLength="100"
					strokeDasharray={outerLevel >= 100 ? undefined : `${outerLevel} 100`}
					visibility={outerLevel > 0 ? undefined : "hidden"}
					stroke={outerStroke}
					className={useCustom ? undefined : outerColorClass}
				/>
				<path
					data-quota="7d-track"
					d="M50 19 76.85 34.5 76.85 65.5 50 81 23.15 65.5 23.15 34.5Z"
					stroke="none"
					fill={innerTrackFill}
					fillOpacity={innerTrackOpacity}
					className={useCustom ? undefined : innerTrackClass}
				/>
				<rect
					data-quota="7d"
					x="0"
					y={81 - innerLevel * 0.62}
					width="100"
					height={innerLevel * 0.62}
					clipPath={`url(#${clipId})`}
					fill={innerFill}
					className={useCustom ? undefined : innerColorClass}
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
