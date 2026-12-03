import { ArrowRightLeft, X } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import type { SwitcherAccount_Serialize } from "@/lib/claude-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/quota-display";
import { cn } from "@/lib/utils";
import { toQuotaProgress, toUsedPercent } from "./quota-usage";
import {
	accountLabel,
	formatHoverQuotaSegment,
	formatPercentText,
	formatPlanLabel,
	formatResetCountdown,
} from "./tray-menu-utils";

function QuotaProgressBar({
	used,
	hasProblem,
}: {
	used: number | null;
	hasProblem: boolean;
}) {
	const preference = useQuotaDisplay();
	const pct = toQuotaProgress(displayQuota(used, preference, "claude").value);
	return (
		<Progress
			aria-hidden="true"
			value={pct}
			className={cn(
				"h-1.5 flex-1 bg-foreground/15",
				(hasProblem || (used !== null && used >= 85)) &&
					"*:data-[slot=progress-indicator]:bg-destructive",
			)}
		/>
	);
}

/** Account card inside the tray popover showing progress bars by default and email/reset details on hover. */
export function TrayAccountItem({
	account,
	nowMs,
	isBusy,
	isHovered,
	isSwitching,
	isConfirmingSwitch,
	onSwitch,
	onConfirmSwitch,
	onCancelSwitch,
}: {
	account: SwitcherAccount_Serialize;
	nowMs: number;
	isBusy: boolean;
	isHovered: boolean;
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
	const preference = useQuotaDisplay();
	const shownFive = displayQuota(fiveHour, preference, "claude");
	const shownSeven = displayQuota(sevenDay, preference, "claude");
	const fiveHourReset = formatResetCountdown(
		account.usage?.sessionReset,
		nowMs,
	);
	const sevenDayReset = formatResetCountdown(account.usage?.weeklyReset, nowMs);
	const fiveHourHover = `${shownFive.label} · ${formatHoverQuotaSegment(
		"5h",
		shownFive.value,
		account.usage?.sessionReset,
		false,
	)}`;
	const sevenDayHover = `${shownSeven.label} · ${formatHoverQuotaSegment(
		"week",
		shownSeven.value,
		account.usage?.weeklyReset,
		true,
	)}`;
	const hasProblem = Boolean(account.problem);

	return (
		<div
			data-account-id={account.uuid}
			data-hovered={isHovered ? "true" : undefined}
			className={cn(
				"group relative flex w-full flex-col gap-0.5 rounded-lg border px-2.5 py-1.5 transition-colors",
				account.active
					? "border-primary/70 bg-card has-focus-visible:ring-2 has-focus-visible:ring-ring"
					: isConfirmingSwitch
						? "border-border bg-card"
						: cn(
								"border-border bg-muted/30 has-focus-visible:ring-2 has-focus-visible:ring-ring",
								isHovered && "bg-accent/70",
							),
			)}
		>
			<div className="flex items-center justify-between gap-2">
				<div className="flex min-w-0 items-center gap-2">
					{isConfirmingSwitch ? (
						<span className="truncate text-xs leading-4 font-semibold text-foreground">
							{label}
						</span>
					) : (
						<Button
							type="button"
							variant="ghost"
							disabled={isBusy}
							aria-disabled={isBusy || account.active}
							onClick={() => {
								if (isBusy || account.active) return;
								onSwitch(account.uuid);
							}}
							aria-label={
								account.active ? `${label} (Active)` : `Switch to ${label}`
							}
							className={cn(
								"static h-auto min-w-0 justify-start rounded-none p-0 text-left text-xs leading-4 font-semibold text-foreground hover:bg-transparent focus-visible:ring-0 after:absolute after:inset-0 after:rounded-lg",
								account.active
									? "cursor-default aria-disabled:opacity-100"
									: "cursor-pointer",
							)}
						>
							<span className="truncate">{label}</span>
						</Button>
					)}
					{planLabel ? (
						<Badge
							variant="muted"
							className="text-2xs shrink-0 px-1.5 py-0.5 leading-none"
						>
							{planLabel}
						</Badge>
					) : null}
				</div>
				{isSwitching ? (
					<Spinner
						className="size-3.5 shrink-0 text-muted-foreground"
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

			{isConfirmingSwitch ? (
				// biome-ignore lint/a11y/useSemanticElements: non-form confirmation prompt group inside tray card.
				<div
					role="group"
					aria-label={`Confirm switch to ${label}`}
					className="flex flex-col gap-2"
				>
					<p className="text-2xs h-4 truncate leading-4 font-medium text-foreground">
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
				<div className="flex w-full flex-col gap-0.5">
					{email && email !== label ? (
						<p className="text-2xs h-4 truncate leading-4 text-muted-foreground">
							{email}
						</p>
					) : null}

					<div className="grid w-full">
						<div className="col-start-1 row-start-1 flex w-full flex-col justify-between gap-0.5 transition-opacity group-data-[hovered=true]:invisible group-data-[hovered=true]:opacity-0 group-has-[:focus-visible]:invisible group-has-[:focus-visible]:opacity-0">
							<div className="text-2xs flex h-4 items-center gap-2 text-muted-foreground">
								<span className="w-4 shrink-0 font-medium text-muted-foreground/80">
									5h
								</span>
								<span className="w-20 shrink-0 text-right tabular-nums">
									{formatPercentText(shownFive.value)}
									<span> {shownFive.label}</span>
								</span>
								<QuotaProgressBar used={fiveHour} hasProblem={hasProblem} />
								<span className="min-w-14 shrink-0 text-right tabular-nums">
									{fiveHourReset ?? "—"}
								</span>
							</div>
							<div className="text-2xs flex h-4 items-center gap-2 text-muted-foreground">
								<span className="w-4 shrink-0 font-medium text-muted-foreground/80">
									7d
								</span>
								<span className="w-20 shrink-0 text-right tabular-nums">
									{formatPercentText(shownSeven.value)}
									<span> {shownSeven.label}</span>
								</span>
								<QuotaProgressBar used={sevenDay} hasProblem={hasProblem} />
								<span className="min-w-14 shrink-0 text-right tabular-nums">
									{sevenDayReset ?? "—"}
								</span>
							</div>
						</div>

						<div className="text-2xs invisible col-start-1 row-start-1 flex w-full flex-col justify-between gap-0.5 text-muted-foreground tabular-nums opacity-0 transition-opacity group-data-[hovered=true]:visible group-data-[hovered=true]:opacity-100 group-has-[:focus-visible]:visible group-has-[:focus-visible]:opacity-100">
							<span className="truncate leading-4">{fiveHourHover}</span>
							<span className="truncate leading-4">{sevenDayHover}</span>
						</div>
					</div>
				</div>
			)}
		</div>
	);
}
