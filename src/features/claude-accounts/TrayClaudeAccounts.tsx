import { useTranslation } from "react-i18next";
import {
	type TrayAccountData,
	TrayAccountItem,
} from "@/components/widgets/TrayAccountItem";
import {
	quotaMeaning,
	quotaMeaningLabel,
	useQuotaDisplay,
} from "@/lib/hooks/quota-display";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { toUsedPercent } from "./quota-usage";

function accountLabel(account: SwitcherAccount_Serialize): string {
	return account.displayName.trim() || account.email.trim() || account.uuid;
}

interface TrayClaudeAccountsProps {
	accounts: SwitcherAccount_Serialize[];
	nowMs: number;
	isBusy: boolean;
	isPointerInside: boolean;
	hoveredAccountId: string | null;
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
	isPointerInside,
	hoveredAccountId,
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
	const preference = useQuotaDisplay();

	/** Maps a Claude switcher account onto the shared tray card model. */
	const toClaudeTrayAccountData = (
		account: SwitcherAccount_Serialize,
	): TrayAccountData => {
		return {
			id: account.uuid,
			label: accountLabel(account),
			email: account.email,
			plan: account.plan,
			active: account.active,
			hasProblem: Boolean(account.problem),
			windows: [
				{
					label: t("accounts.quota.shortFiveHour"),
					used: toUsedPercent(account.usage?.session),
					resetAt: account.usage?.sessionReset ?? null,
				},
				{
					label: t("accounts.quota.shortSevenDay"),
					hoverLabel: t("accounts.quota.week"),
					used: toUsedPercent(account.usage?.weekly),
					resetAt: account.usage?.weeklyReset ?? null,
					includeDateInHover: true,
				},
			],
		};
	};

	return (
		<div className="grid gap-1.5">
			{accounts.length > 0 && (
				<p className="text-2xs text-muted-foreground">
					{t("accounts.quota.shown", {
						meaning: quotaMeaningLabel(quotaMeaning(preference, "claude")),
					})}
				</p>
			)}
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
								isHovered={isPointerInside && hoveredAccountId === account.uuid}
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
									confirmPrompt: t("accounts.claude.tray.confirmPrompt", {
										account: data.label,
									}),
									confirmActionLabel: t("accounts.claude.switch.confirm"),
									onSwitch,
									onConfirmSwitch,
									onCancelSwitch,
								}}
							/>
						</li>
					);
				})}
			</ul>
		</div>
	);
}
