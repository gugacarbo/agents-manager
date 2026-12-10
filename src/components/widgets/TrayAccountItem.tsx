import { ArrowRightLeft, Pin, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { useQuotaDisplay } from "@/lib/hooks/quota-display";
import { cn } from "@/lib/utils/utils";
import { AccountPlanBadge } from "./AccountPlanBadge";
import { TrayQuotaWindows } from "./TrayQuotaWindows";

/** One quota window of a tray account card, in display-neutral (used percent) terms. */
export interface TrayQuotaWindow {
	/** Short left label, e.g. `5h`, `7d`, `Auto 7d`. */
	label: string;
	/** Full label used on hover when it differs from `label`, e.g. `week`. */
	hoverLabel?: string;
	/** Used percent (0–100), or null when unavailable. */
	used: number | null;
	/** ISO reset timestamp, or null when unknown. */
	resetAt?: string | null;
	/** Include the calendar date in the hover reset clock (weekly windows). */
	includeDateInHover?: boolean;
}

/** Provider-neutral view model rendered by the single tray account card. */
export interface TrayAccountData {
	/** Stable id used for hover tracking (`data-account-id`). */
	id: string;
	/** Account name shown in the header. */
	label: string;
	/** Secondary identity on the right (usually the email), omitted when it repeats the label. */
	email?: string | null;
	/** Plan badge text; omit the badge entirely when null/undefined. */
	plan?: string | null;
	/** Plan badge status; omit when undefined. */
	planStatus?: "Ready" | "Login required" | "Unavailable";
	/** Active account highlight (Claude switcher). */
	active?: boolean;
	hasProblem?: boolean;
	stale?: boolean;
	windows: TrayQuotaWindow[];
}

interface TrayAccountItemSwitchProps {
	isSwitching: boolean;
	isConfirmingSwitch: boolean;
	confirmPrompt: string;
	confirmActionLabel: string;
	onSwitch: (accountId: string) => void;
	onConfirmSwitch: (accountId: string) => void;
	onCancelSwitch: () => void;
}

/** Shared account card used by every provider in the tray popover. */
export function TrayAccountItem({
	data,
	service,
	nowMs,
	isHovered,
	isBusy = false,
	showSwitchAction = true,
	switchProps,
	isPrimaryTray = false,
	isPinnedPrimary = false,
	onSelectPrimaryTray,
}: {
	data: TrayAccountData;
	service: "claude" | "codex" | "platon" | "meta" | "openrouter";
	nowMs: number;
	isHovered?: boolean;
	isBusy?: boolean;
	showSwitchAction?: boolean;
	switchProps?: TrayAccountItemSwitchProps;
	isPrimaryTray?: boolean;
	isPinnedPrimary?: boolean;
	onSelectPrimaryTray?: () => void;
}) {
	const { label, email, windows } = data;
	const hasProblem = Boolean(data.hasProblem);
	const showSwitch = showSwitchAction && switchProps !== undefined;
	const isConfirmingSwitch = switchProps?.isConfirmingSwitch ?? false;
	const preference = useQuotaDisplay();
	const emailText = email?.trim() ?? "";
	const pinLabel = isPinnedPrimary
		? `Unpin ${label} from tray icon`
		: isPrimaryTray
			? `${label} is shown in tray icon (pin to keep)`
			: `Show ${label} in tray icon`;

	return (
		<div
			data-account-id={data.id}
			data-hovered={isHovered ? "true" : undefined}
			className={cn(
				"group relative flex w-full flex-col gap-0.5 rounded-lg border px-2.5 py-1.5 transition-colors",
				data.active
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
					{data.plan !== undefined && (
						<AccountPlanBadge
							plan={data.plan}
							active={data.active}
							status={data.planStatus}
						/>
					)}
					{showSwitch && isConfirmingSwitch ? (
						<span className="truncate text-xs leading-4 font-semibold text-foreground">
							{label}
						</span>
					) : showSwitch ? (
						<Button
							type="button"
							variant="ghost"
							disabled={isBusy}
							aria-disabled={isBusy || data.active}
							onClick={() => {
								if (isBusy || data.active) return;
								switchProps.onSwitch(data.id);
							}}
							aria-label={
								data.active ? `${label} (Active)` : `Switch to ${label}`
							}
							className={cn(
								"static h-auto min-w-0 justify-start rounded-none p-0 text-left text-xs leading-4 font-semibold text-foreground hover:bg-transparent focus-visible:ring-0 after:absolute after:inset-0 after:rounded-lg",
								data.active
									? "cursor-default aria-disabled:opacity-100"
									: "cursor-pointer",
							)}
						>
							<span className="truncate">{label}</span>
						</Button>
					) : (
						<span className="truncate text-xs leading-4 font-semibold text-foreground">
							{label}
						</span>
					)}
				</div>
				<div className="flex min-w-0 max-w-1/2 items-center gap-1.5">
					{emailText && emailText !== label && (
						<span
							className="text-2xs min-w-0 truncate text-muted-foreground"
							title={emailText}
						>
							{emailText}
						</span>
					)}
					{showSwitch && switchProps.isSwitching ? (
						<Spinner
							className="size-3.5 shrink-0 text-muted-foreground"
							aria-hidden="true"
						/>
					) : hasProblem && !data.active ? (
						<span className="text-2xs shrink-0 font-medium text-destructive">
							Attention
						</span>
					) : data.stale ? (
						<span className="text-2xs shrink-0 font-medium text-muted-foreground">
							Out of date
						</span>
					) : null}
					{onSelectPrimaryTray && !isConfirmingSwitch && (
						<Button
							type="button"
							variant="ghost"
							size="sm"
							aria-label={pinLabel}
							aria-pressed={isPrimaryTray}
							title={pinLabel}
							onClick={(event) => {
								event.stopPropagation();
								onSelectPrimaryTray();
							}}
							className={cn(
								"relative z-10 size-5 shrink-0 p-0",
								isPrimaryTray
									? "text-primary hover:bg-primary/10 hover:text-primary"
									: "text-muted-foreground/60 opacity-60 hover:bg-accent hover:text-foreground group-hover:opacity-100 focus-visible:opacity-100",
							)}
						>
							<Pin
								className={cn("size-3", isPinnedPrimary && "fill-current")}
								aria-hidden="true"
							/>
						</Button>
					)}
				</div>
			</div>

			{showSwitch && isConfirmingSwitch ? (
				// biome-ignore lint/a11y/useSemanticElements: non-form confirmation prompt group inside tray card.
				<div
					role="group"
					aria-label={`Confirm switch to ${label}`}
					className="flex flex-col gap-2"
				>
					<p className="text-2xs h-4 truncate leading-4 font-medium text-foreground">
						{switchProps.confirmPrompt}
					</p>
					<div className="grid grid-cols-2 gap-1.5">
						<Button
							type="button"
							variant="outline"
							size="sm"
							disabled={isBusy}
							onClick={switchProps.onCancelSwitch}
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
							onClick={() => switchProps.onConfirmSwitch(data.id)}
							className="text-2xs h-7 gap-1 font-medium"
						>
							<ArrowRightLeft
								className="size-3.5 shrink-0"
								aria-hidden="true"
							/>
							{switchProps.confirmActionLabel}
						</Button>
					</div>
				</div>
			) : windows.length === 0 ? (
				<p className="text-2xs text-muted-foreground">Quota unavailable</p>
			) : (
				<TrayQuotaWindows
					windows={windows}
					nowMs={nowMs}
					preference={preference}
					service={service}
					hasProblem={hasProblem}
				/>
			)}
		</div>
	);
}
