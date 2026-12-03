import { displayQuota, useQuotaDisplay } from "@/lib/quota-display";
import { cn } from "@/lib/utils";
import { toQuotaProgress } from "./quota-usage";

const RING_RADIUS = 9;
const COLLAPSED_OUTER_RADIUS = 11.5;
const COLLAPSED_INNER_RADIUS = 6.5;

function ringStrokeClass(used: number | null, hasProblem: boolean): string {
	if (hasProblem) return "stroke-destructive";
	if (used === null) return "stroke-muted-foreground/30";
	if (used >= 85) return "stroke-destructive";
	if (used >= 70) return "stroke-primary";
	return "stroke-success-foreground";
}

function RingArc({
	cx,
	cy,
	radius,
	strokeWidth,
	used,
	hasProblem,
}: {
	cx: number;
	cy: number;
	radius: number;
	strokeWidth: number;
	used: number | null;
	hasProblem: boolean;
}) {
	const circumference = 2 * Math.PI * radius;
	const preference = useQuotaDisplay();
	const ratio =
		toQuotaProgress(displayQuota(used, preference, "claude").value) / 100;
	const dashOffset = circumference * (1 - ratio);

	return (
		<>
			<circle
				cx={cx}
				cy={cy}
				r={radius}
				fill="none"
				strokeWidth={strokeWidth}
				className="stroke-border"
			/>
			<circle
				cx={cx}
				cy={cy}
				r={radius}
				fill="none"
				strokeWidth={strokeWidth}
				strokeLinecap="round"
				strokeDasharray={circumference}
				strokeDashoffset={dashOffset}
				className={cn(
					"transition-all duration-300",
					ringStrokeClass(used, hasProblem),
				)}
			/>
		</>
	);
}

/** Single circular quota-usage indicator with a centered label. */
export function CircularLimitRing({
	used,
	label,
	hasProblem = false,
	className,
}: {
	used: number | null;
	label: string;
	hasProblem?: boolean;
	className?: string;
}) {
	const shown = displayQuota(used, useQuotaDisplay(), "claude");
	return (
		<span
			role="img"
			aria-label={
				shown.value === null
					? `${label} unavailable`
					: `${label} ${shown.value}% ${shown.label}`
			}
			className={cn(
				"relative inline-flex size-6 shrink-0 items-center justify-center",
				className,
			)}
		>
			<svg viewBox="0 0 24 24" className="size-6 -rotate-90" aria-hidden="true">
				<RingArc
					cx={12}
					cy={12}
					radius={RING_RADIUS}
					strokeWidth={2.5}
					used={used}
					hasProblem={hasProblem}
				/>
			</svg>
			<span
				aria-hidden="true"
				className="absolute text-xs font-medium leading-none text-muted-foreground scale-75"
			>
				{label}
			</span>
		</span>
	);
}

/** Concentric dual-ring quota indicator (outer: 5h, inner: 7d) for the collapsed sidebar. */
export function NestedLimitRings({
	fiveHour,
	sevenDay,
	hasProblem = false,
	className,
}: {
	fiveHour: number | null;
	sevenDay: number | null;
	hasProblem?: boolean;
	className?: string;
}) {
	const preference = useQuotaDisplay();
	const five = displayQuota(fiveHour, preference, "claude");
	const seven = displayQuota(sevenDay, preference, "claude");
	const fiveHourLabel =
		five.value === null ? "5h unavailable" : `5h ${five.value}% ${five.label}`;
	const sevenDayLabel =
		seven.value === null
			? "7d unavailable"
			: `7d ${seven.value}% ${seven.label}`;

	return (
		<span
			role="img"
			aria-label={`${fiveHourLabel}, ${sevenDayLabel}`}
			className={cn(
				"relative inline-flex size-7 shrink-0 items-center justify-center",
				className,
			)}
		>
			<svg viewBox="0 0 28 28" className="size-7 -rotate-90" aria-hidden="true">
				<RingArc
					cx={14}
					cy={14}
					radius={COLLAPSED_OUTER_RADIUS}
					strokeWidth={2.5}
					used={fiveHour}
					hasProblem={hasProblem}
				/>
				<RingArc
					cx={14}
					cy={14}
					radius={COLLAPSED_INNER_RADIUS}
					strokeWidth={2.5}
					used={sevenDay}
					hasProblem={hasProblem}
				/>
			</svg>
		</span>
	);
}
