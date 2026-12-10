import {
	type TrayAccountData,
	TrayAccountItem,
} from "@/components/widgets/TrayAccountItem";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { toUsedPercent } from "./quota-usage";

function accountLabel(account: SwitcherAccount_Serialize): string {
	return account.displayName.trim() || account.email.trim() || account.uuid;
}

/** Maps a Claude switcher account onto the shared tray card model. */
function toClaudeTrayAccountData(
	account: SwitcherAccount_Serialize,
): TrayAccountData {
	return {
		id: account.uuid,
		label: accountLabel(account),
		email: account.email,
		plan: account.plan,
		active: account.active,
		hasProblem: Boolean(account.problem),
		windows: [
			{
				label: "5h",
				used: toUsedPercent(account.usage?.session),
				resetAt: account.usage?.sessionReset ?? null,
			},
			{
				label: "7d",
				hoverLabel: "week",
				used: toUsedPercent(account.usage?.weekly),
				resetAt: account.usage?.weeklyReset ?? null,
				includeDateInHover: true,
			},
		],
	};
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
	return (
		<ul aria-label="Claude accounts" className="space-y-1.5">
			{accounts.map((account) => {
				const data = toClaudeTrayAccountData(account);
				const accountKey = `claude:${account.uuid}`;
				const isPinnedPrimary = primaryAccountKey === accountKey;
				const isPrimaryTray =
					effectivePrimaryAccountKey === accountKey ||
					isPinnedPrimary ||
					(!effectivePrimaryAccountKey && !primaryAccountKey && account.active);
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
								confirmPrompt: `Close Claude Desktop and switch to ${data.label}?`,
								confirmActionLabel: "Close & switch",
								onSwitch,
								onConfirmSwitch,
								onCancelSwitch,
							}}
						/>
					</li>
				);
			})}
		</ul>
	);
}
