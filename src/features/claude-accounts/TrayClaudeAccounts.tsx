import { memo, useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import {
	type TrayAccountData,
	TrayAccountItem,
} from "@/components/widgets/TrayAccountItem";
import { useQuotaRefreshInterval } from "@/lib/hooks/quota-refresh";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";
import { claudeAccountLabel } from "./claude-format";
import { toUsedPercent } from "./quota-usage";

function isUsageStale(
	checkedAt: string | null | undefined,
	nowMs: number,
	refreshMinutes: number | null,
): boolean {
	if (!checkedAt) return false;
	const checkedMs = Date.parse(checkedAt);
	if (Number.isNaN(checkedMs)) return false;
	const staleAfterMins =
		(refreshMinutes === null ? 10 : Math.max(refreshMinutes, 1)) * 2;
	return nowMs - checkedMs > staleAfterMins * 60_000;
}

interface TrayClaudeAccountsProps {
	accounts: SwitcherAccount_Serialize[];
	nowMs: number;
	isBusy: boolean;
	primaryAccountKey?: string | null;
	effectivePrimaryAccountKey?: string | null;
	onSelectPrimaryAccount?: (accountKey: string) => void;
}

/** Favorite Claude accounts rendered with the shared tray account card. */
export function TrayClaudeAccounts({
	accounts,
	nowMs,
	isBusy,
	primaryAccountKey,
	effectivePrimaryAccountKey,
	onSelectPrimaryAccount,
}: TrayClaudeAccountsProps) {
	const { t } = useTranslation();
	const refreshMinutes = useQuotaRefreshInterval();
	const latestCheckedAt = useMemo(
		() =>
			accounts.reduce<string | null>((latest, account) => {
				const checkedAt = account.usage?.checkedAt;
				if (!checkedAt) return latest;
				if (!latest || Date.parse(checkedAt) > Date.parse(latest))
					return checkedAt;
				return latest;
			}, null),
		[accounts],
	);
	const updatedClock = formatResetClock(latestCheckedAt, false);

	const trayAccounts = useMemo<TrayAccountData[]>(
		() =>
			accounts.map((account) => ({
				id: account.uuid,
				label: claudeAccountLabel(account),
				email: account.email,
				plan: account.plan,
				active: account.active,
				hasProblem: Boolean(account.problem),
				problemLabel: account.problem
					? t(`accounts.claude.problems.${account.problem}`)
					: null,
				stale: isUsageStale(account.usage?.checkedAt, nowMs, refreshMinutes),
				windows: [
					{
						label: t("accounts.quota.fiveHourSession"),
						used: toUsedPercent(account.usage?.session),
						resetAt: account.usage?.sessionReset ?? null,
					},
					{
						label: t("accounts.quota.sevenDayWeek"),
						used: toUsedPercent(account.usage?.weekly),
						resetAt: account.usage?.weeklyReset ?? null,
						includeDateInHover: true,
					},
				],
			})),
		[accounts, nowMs, refreshMinutes, t],
	);

	return (
		<section aria-busy={isBusy} className="grid gap-1.5">
			<div className="flex items-baseline justify-between gap-2 px-2.5">
				<h2 className="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
					{t("accounts.claude.title")}
				</h2>
				{updatedClock && (
					<span className="text-xs text-muted-foreground">
						{t("accounts.quota.updatedAt", { time: updatedClock })}
					</span>
				)}
			</div>
			<ul
				aria-label={t("accounts.claude.tray.accountsLabel")}
				className="space-y-1.5"
			>
				{trayAccounts.map((data) => (
					<ClaudeTrayAccountRow
						key={data.id}
						data={data}
						nowMs={nowMs}
						primaryAccountKey={primaryAccountKey}
						effectivePrimaryAccountKey={effectivePrimaryAccountKey}
						onSelectPrimaryAccount={onSelectPrimaryAccount}
					/>
				))}
			</ul>
		</section>
	);
}

const MemoTrayAccountItem = memo(TrayAccountItem);

interface ClaudeTrayAccountRowProps {
	data: TrayAccountData;
	nowMs: number;
	primaryAccountKey?: string | null;
	effectivePrimaryAccountKey?: string | null;
	onSelectPrimaryAccount?: (accountKey: string) => void;
}

/** One Claude favorite row; stable props keep unchanged cards from re-rendering. */
function ClaudeTrayAccountRow({
	data,
	nowMs,
	primaryAccountKey,
	effectivePrimaryAccountKey,
	onSelectPrimaryAccount,
}: ClaudeTrayAccountRowProps) {
	const accountKey = `claude:${data.id}`;
	const isPinnedPrimary = primaryAccountKey === accountKey;
	const isPrimaryTray =
		effectivePrimaryAccountKey === accountKey ||
		isPinnedPrimary ||
		(!effectivePrimaryAccountKey && !primaryAccountKey && data.active);
	const handleSelectPrimary = useCallback(() => {
		onSelectPrimaryAccount?.(accountKey);
	}, [onSelectPrimaryAccount, accountKey]);
	return (
		<li>
			<MemoTrayAccountItem
				data={data}
				service="claude"
				nowMs={nowMs}
				isPrimaryTray={isPrimaryTray}
				isPinnedPrimary={isPinnedPrimary}
				onSelectPrimaryTray={
					onSelectPrimaryAccount ? handleSelectPrimary : undefined
				}
			/>
		</li>
	);
}
