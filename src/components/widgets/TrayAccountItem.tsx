import { Clock, Pin, TriangleAlert } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { useQuotaDisplay } from "@/lib/hooks/quota-display";
import { cn } from "@/lib/utils/utils";
import { AccountPlanBadge } from "./AccountPlanBadge";
import { TrayQuotaWindows } from "./TrayQuotaWindows";
import type { TrayAccountData } from "./tray-account-types";

export type { TrayAccountData } from "./tray-account-types";

/** Shared account card used by every provider in the tray popover. */
export function TrayAccountItem({
	data,
	service,
	nowMs,
	isPrimaryTray = false,
	isPinnedPrimary = false,
	onSelectPrimaryTray,
}: {
	data: TrayAccountData;
	service: "claude" | "codex" | "platon" | "meta" | "openrouter";
	nowMs: number;
	isPrimaryTray?: boolean;
	isPinnedPrimary?: boolean;
	onSelectPrimaryTray?: () => void;
}) {
	const { t } = useTranslation();
	const { label, email, windows } = data;
	const hasProblem = Boolean(data.hasProblem);
	const preference = useQuotaDisplay();
	const emailText = email?.trim() ?? "";
	const pinLabel = isPinnedPrimary
		? t("widgets.unpinfromtray", { label })
		: isPrimaryTray
			? t("widgets.shownintray", { label })
			: t("widgets.showintray", { label });
	const pinStateLabel = isPinnedPrimary
		? t("widgets.pinStatePinned")
		: isPrimaryTray
			? t("widgets.pinStateInTray")
			: t("widgets.pinStatePin");
	const badgeStatus =
		data.planStatus && data.planStatus !== "ready"
			? t(`accounts.status.${data.planStatus}`)
			: undefined;
	const statusText = hasProblem
		? (data.problemLabel ?? badgeStatus ?? t("widgets.attention"))
		: null;
	const hasEmail = emailText !== "" && emailText !== label;

	return (
		<div
			data-account-id={data.id}
			className={cn(
				"flex w-full flex-col gap-1.5 rounded-lg border px-2.5 py-2 transition-colors",
				data.active ? "border-primary/70 bg-card" : "border-border bg-muted/30",
			)}
		>
			<div className="flex items-start justify-between gap-2">
				<div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
					{data.plan !== undefined && (
						<AccountPlanBadge
							plan={data.plan}
							status={
								data.planStatus
									? t(`accounts.status.${data.planStatus}`)
									: undefined
							}
							statusReady={
								data.planStatus ? data.planStatus === "ready" : undefined
							}
							showStatusDot={false}
						/>
					)}
					<span
						className="min-w-0 text-sm leading-5 font-semibold text-foreground wrap-anywhere"
						title={label}
					>
						{label}
					</span>
					{data.active && (
						<span className="shrink-0 rounded-full bg-primary/10 px-1.5 py-0.5 text-xs leading-none font-medium text-primary">
							{t("widgets.activeTag")}
						</span>
					)}
				</div>
				{onSelectPrimaryTray && (
					<Button
						type="button"
						variant="ghost"
						size="sm"
						aria-label={pinLabel}
						aria-pressed={isPinnedPrimary}
						title={pinLabel}
						onClick={onSelectPrimaryTray}
						className={cn(
							"shrink-0 gap-1 px-2 font-medium",
							isPrimaryTray
								? "text-primary hover:bg-primary/10 hover:text-primary"
								: "text-muted-foreground hover:bg-accent hover:text-foreground",
						)}
					>
						<Pin
							className={cn("size-3.5", isPinnedPrimary && "fill-current")}
							aria-hidden="true"
						/>
						<span>{pinStateLabel}</span>
					</Button>
				)}
			</div>

			{hasEmail && (
				<span
					className="block min-w-0 text-xs leading-4 text-muted-foreground wrap-anywhere"
					title={emailText}
				>
					{emailText}
				</span>
			)}

			{hasProblem && statusText ? (
				<p className="flex items-start gap-1.5 text-xs font-medium text-destructive">
					<TriangleAlert
						className="mt-0.5 size-3.5 shrink-0"
						aria-hidden="true"
					/>
					<span className="min-w-0 flex-1 wrap-anywhere">{statusText}</span>
				</p>
			) : data.stale ? (
				<p className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground">
					<Clock className="size-3.5 shrink-0" aria-hidden="true" />
					{t("widgets.outofdate")}
				</p>
			) : null}

			{windows.length === 0 ? (
				<p className="text-xs text-muted-foreground">
					{t("widgets.quotaUnavailableHint")}
				</p>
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
