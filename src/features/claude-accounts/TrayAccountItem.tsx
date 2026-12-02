import { ArrowRightLeft, Loader2, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { SwitcherAccount_Serialize } from "@/lib/claude-accounts";
import { cn } from "@/lib/utils";
import {
	accountLabel,
	formatHoverQuotaSegment,
	formatPercentText,
	formatPlanLabel,
	formatResetCountdown,
	toUsedPercent,
} from "./tray-menu-utils";

function QuotaProgressBar({
	used,
	hasProblem,
}: {
	used: number | null;
	hasProblem: boolean;
}) {
	const pct = used ?? 0;
	return (
		<svg
			viewBox="0 0 100 6"
			preserveAspectRatio="none"
			aria-hidden="true"
			className="h-1.5 flex-1 overflow-hidden rounded-full bg-muted"
		>
			{pct > 0 ? (
				<rect
					x={0}
					y={0}
					width={pct}
					height={6}
					rx={3}
					ry={3}
					className={cn(
						hasProblem || pct >= 85 ? "fill-destructive" : "fill-primary",
					)}
				/>
			) : null}
		</svg>
	);
}

/** Account card inside the tray popover showing progress bars by default and email/reset details on hover. */
export function TrayAccountItem({
	account,
	nowMs,
	isBusy,
	isSwitching,
	isConfirmingSwitch,
	onSwitch,
	onConfirmSwitch,
	onCancelSwitch,
}: {
	account: SwitcherAccount_Serialize;
	nowMs: number;
	isBusy: boolean;
	isSwitching: boolean;
	isConfirmingSwitch: boolean;
	onSwitch: (accountId: string) => void;
	onConfirmSwitch: (accountId: string) => void;
	onCancelSwitch: () => void;
}) {
	const label = accountLabel(account);
	const planLabel = formatPlanLabel(account.plan);
	const email = account.email.trim();
	const fiveHour = toUsedPercent(account.usage?.session);
	const sevenDay = toUsedPercent(account.usage?.weekly);
	const fiveHourReset = formatResetCountdown(
		account.usage?.sessionReset,
		nowMs,
	);
	const sevenDayReset = formatResetCountdown(account.usage?.weeklyReset, nowMs);
	const fiveHourHover = formatHoverQuotaSegment(
		"5h",
		fiveHour,
		account.usage?.sessionReset,
		false,
	);
	const sevenDayHover = formatHoverQuotaSegment(
		"week",
		sevenDay,
		account.usage?.weeklyReset,
		true,
	);
	const hasProblem = Boolean(account.problem);

	return (
		<div
			className={cn(
				"group rounded-lg border transition-colors",
				account.active
					? "border-primary/70 bg-card hover:bg-accent/60"
					: "border-border bg-muted/30 hover:bg-accent/70",
			)}
		>
			{isConfirmingSwitch ? (
				// biome-ignore lint/a11y/useSemanticElements: non-form confirmation prompt group inside tray card.
				<div
					role="group"
					aria-label={`Confirm switch to ${label}`}
					className="flex flex-col justify-between gap-1.5 px-2.5 py-1.5"
				>
					<p className="text-2xs truncate font-medium text-foreground">
						Close Claude Desktop and switch to {label}?
					</p>
					<div className="grid grid-cols-2 gap-1.5">
						<Button
							type="button"
							variant="outline"
							size="sm"
							disabled={isBusy}
							onClick={onCancelSwitch}
							className="text-2xs h-7 gap-1 font-medium"
						>
							<X className="size-3.5 shrink-0" aria-hidden="true" />
							Cancel
						</Button>
						<Button
							type="button"
							variant="default"
							size="sm"
							disabled={isBusy}
							onClick={() => onConfirmSwitch(account.uuid)}
							className="text-2xs h-7 gap-1 font-medium"
						>
							<ArrowRightLeft
								className="size-3.5 shrink-0"
								aria-hidden="true"
							/>
							Close & switch
						</Button>
					</div>
				</div>
			) : (
				<Button
					type="button"
					variant="ghost"
					disabled={isBusy || account.active}
					onClick={() => onSwitch(account.uuid)}
					aria-label={
						account.active ? `${label} (Active)` : `Switch to ${label}`
					}
					className={cn(
						"h-auto w-full flex-col items-stretch rounded-lg px-2.5 py-1.5 text-left font-normal hover:bg-transparent",
						account.active && "disabled:opacity-100",
					)}
				>
					<div className="grid w-full">
						<div className="col-start-1 row-start-1 flex w-full flex-col justify-between gap-0.5 transition-opacity group-hover:invisible group-hover:opacity-0 group-focus-visible:invisible group-focus-visible:opacity-0">
							<div className="flex items-center justify-between gap-2">
								<div className="flex min-w-0 items-center gap-2">
									<span className="truncate text-xs font-semibold text-foreground">
										{label}
									</span>
									{planLabel ? (
										<span className="text-2xs shrink-0 rounded border border-border px-1.5 py-0.5 leading-none text-muted-foreground">
											{planLabel}
										</span>
									) : null}
								</div>
								{isSwitching ? (
									<Loader2
										className="size-3.5 shrink-0 animate-spin text-muted-foreground"
										aria-hidden="true"
									/>
								) : account.active ? (
									<span className="text-2xs flex shrink-0 items-center gap-1.5 font-medium text-primary">
										<span
											aria-hidden="true"
											className="size-2 rounded-full bg-primary"
										/>
										Active
									</span>
								) : hasProblem ? (
									<span className="text-2xs shrink-0 font-medium text-destructive">
										Attention
									</span>
								) : null}
							</div>
							<div className="text-2xs flex items-center gap-2 text-muted-foreground">
								<span className="w-8 shrink-0 tabular-nums">
									{formatPercentText(fiveHour)}
								</span>
								<QuotaProgressBar used={fiveHour} hasProblem={hasProblem} />
								<span className="min-w-14 shrink-0 text-right tabular-nums">
									{fiveHourReset ?? "—"}
								</span>
							</div>
							<div className="text-2xs flex items-center gap-2 text-muted-foreground">
								<span className="w-8 shrink-0 tabular-nums">
									{formatPercentText(sevenDay)}
								</span>
								<QuotaProgressBar used={sevenDay} hasProblem={hasProblem} />
								<span className="min-w-14 shrink-0 text-right tabular-nums">
									{sevenDayReset ?? "—"}
								</span>
							</div>
						</div>

						<div className="invisible col-start-1 row-start-1 flex w-full flex-col justify-between gap-0.5 opacity-0 transition-opacity group-hover:visible group-hover:opacity-100 group-focus-visible:visible group-focus-visible:opacity-100">
							<div className="flex items-center justify-between gap-2">
								<div className="flex min-w-0 items-center gap-2">
									<span className="truncate text-xs font-semibold text-foreground">
										{label}
									</span>
									{planLabel ? (
										<span className="text-2xs shrink-0 text-muted-foreground">
											{planLabel}
										</span>
									) : null}
								</div>
								{account.active ? (
									<span className="text-2xs flex shrink-0 items-center gap-1.5 font-medium text-primary">
										<span
											aria-hidden="true"
											className="size-2 rounded-full bg-primary"
										/>
										Active
									</span>
								) : null}
							</div>
							{email ? (
								<p className="text-2xs truncate text-muted-foreground">
									{email}
								</p>
							) : null}
							<div className="text-2xs flex items-center gap-3 truncate text-muted-foreground tabular-nums">
								<span>{fiveHourHover}</span>
								<span>{sevenDayHover}</span>
							</div>
						</div>
					</div>
				</Button>
			)}
		</div>
	);
}
