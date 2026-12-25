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
	desktopRunning: boolean;
	confirmingSwitchId: string | null;
	primaryAccountKey?: string | null;
	effectivePrimaryAccountKey?: string | null;
	onSelectPrimaryAccount?: (accountKey: string) => void;
	isSwitchingAccount: (accountId: string) => boolean;
	onSwitch: (accountId: string) => void;
	onConfirmSwitch: (accountId: string) => void;
	onCancelSwitch: () => void;
}

/** Favorite Claude accounts rendered with the shared tray account card. */
export function TrayClaudeAccounts({
	accounts,
	nowMs,
	isBusy,
	desktopRunning,
	confirmingSwitchId,
	primaryAccountKey,
	effectivePrimaryAccountKey,
	onSelectPrimaryAccount,
	isSwitchingAccount,
	onSwitch,
	onConfirmSwitch,
	onCancelSwitch,
}: TrayClaudeAccountsProps) {
	const { t } = useTranslation();
	const refreshMinutes = useQuotaRefreshInterval();
	const latestCheckedAt = accounts.reduce<string | null>((latest, account) => {
		const checkedAt = account.usage?.checkedAt;
		if (!checkedAt) return latest;
		if (!latest || Date.parse(checkedAt) > Date.parse(latest)) return checkedAt;
		return latest;
	}, null);
	const updatedClock = formatResetClock(latestCheckedAt, false);

	/** Maps a Claude switcher account onto the shared tray card model. */
	const toClaudeTrayAccountData = (
		account: SwitcherAccount_Serialize,
	): TrayAccountData => {
		return {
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
		};
	};

	return (
		<section aria-busy={isBusy} className="grid gap-1.5">
			<div className="flex items-baseline justify-between gap-2 px-1">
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
				{accounts.map((account) => {
					const data = toClaudeTrayAccountData(account);
					const accountKey = `claude:${account.uuid}`;
					const isPinnedPrimary = primaryAccountKey === accountKey;
					const isPrimaryTray =
						effectivePrimaryAccountKey === accountKey ||
						isPinnedPrimary ||
						(!effectivePrimaryAccountKey &&
							!primaryAccountKey &&
							account.active);
					return (
						<li key={account.uuid}>
							<TrayAccountItem
								data={data}
								service="claude"
								nowMs={nowMs}
								isBusy={isBusy}
								isPrimaryTray={isPrimaryTray}
								isPinnedPrimary={isPinnedPrimary}
								onSelectPrimaryTray={
									onSelectPrimaryAccount
										? () => onSelectPrimaryAccount(accountKey)
										: undefined
								}
								showSwitchAction
								switchProps={{
									isSwitching: isSwitchingAccount(account.uuid),
									isConfirmingSwitch: confirmingSwitchId === account.uuid,
									confirmPrompt: desktopRunning
										? t("accounts.claude.tray.confirmPrompt", {
												account: data.label,
											})
										: t("accounts.claude.tray.confirmPromptClosed", {
												account: data.label,
											}),
									confirmActionLabel: desktopRunning
										? t("accounts.claude.switch.confirm")
										: t("accounts.claude.switch.confirmClosed"),
									onSwitch,
									onConfirmSwitch,
									onCancelSwitch,
								}}
							/>
						</li>
					);
				})}
			</ul>
		</section>
	);
}
