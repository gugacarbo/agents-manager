import { ArrowRightLeft, RefreshCw, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
	AlertDialog,
	AlertDialogAction,
	AlertDialogCancel,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Spinner } from "@/components/ui/spinner";
import {
	type ProviderAccountAction,
	ProviderAccountCard,
} from "@/components/widgets/ProviderAccountCard";
import type { SwitcherAccount_Serialize } from "@/lib/ipc/claude-accounts";
import { ClaudeAccountQuotas } from "./ClaudeAccountQuotas";
import { formatClaudeQuotaTimestamp } from "./claude-format";
import type { PendingAction } from "./use-claude-accounts";

interface ClaudeAccountCardProps {
	overview?: boolean;
	account: SwitcherAccount_Serialize;
	isBusy: boolean;
	isConfirmingSwitch?: boolean;
	pendingAction: PendingAction | null;
	onSwitch: (accountId: string) => void;
	onConfirmSwitch?: (accountId: string) => void;
	onCancelSwitch?: () => void;
	onRefresh: (accountId: string) => void;
	onRemove: (accountId: string) => void;
}

/** Displays a saved Claude Desktop account, its quota windows, and switcher actions. */
export function ClaudeAccountCard({
	account,
	overview = false,
	isBusy,
	isConfirmingSwitch = false,
	pendingAction,
	onSwitch,
	onConfirmSwitch,
	onCancelSwitch,
	onRefresh,
	onRemove,
}: ClaudeAccountCardProps) {
	const { t, i18n } = useTranslation();
	const title = account.displayName.trim() || account.email || account.uuid;
	const isSwitching =
		pendingAction?.kind === "switch" &&
		pendingAction.accountId === account.uuid;
	const isRefreshing =
		pendingAction?.kind === "refresh" &&
		pendingAction.accountId === account.uuid;
	const isRemoving =
		pendingAction?.kind === "remove" &&
		pendingAction.accountId === account.uuid;

	const actions: ProviderAccountAction[] = [
		{
			id: "switch",
			label: t("accounts.claude.actions.switch"),
			ariaLabel: t("accounts.claude.actions.switchTo", { account: title }),
			icon: <ArrowRightLeft className="size-3.5" aria-hidden="true" />,
			pendingIcon: <Spinner className="size-3.5" aria-hidden="true" />,
			isPending: isSwitching,
			disabled: account.active || isBusy,
			onClick: () => onSwitch(account.uuid),
		},
		{
			id: "refresh",
			label: t("accounts.common.refresh"),
			ariaLabel: t("accounts.common.refreshQuotaFor", { account: title }),
			icon: <RefreshCw className="size-3.5" aria-hidden="true" />,
			pendingIcon: <Spinner className="size-3.5" aria-hidden="true" />,
			isPending: isRefreshing,
			disabled: isBusy,
			onClick: () => onRefresh(account.uuid),
		},
	];
	if (!overview) {
		actions.push({
			id: "remove",
			label: t("accounts.common.remove"),
			ariaLabel: t("accounts.common.removeAccountName", { account: title }),
			icon: <Trash2 className="size-3.5" aria-hidden="true" />,
			pendingIcon: <Spinner className="size-3.5" aria-hidden="true" />,
			isPending: isRemoving,
			disabled: account.active || isBusy,
			onClick: () => onRemove(account.uuid),
		});
	}

	return (
		<ProviderAccountCard
			service="claude"
			aligned={overview}
			actions={actions}
			data={{
				favoriteId: `claude:${account.uuid}`,
				title,
				subtitle: account.email,
				plan: account.plan,
				active: account.active,
				quotas: account.usage ? (
					<ClaudeAccountQuotas usage={account.usage} />
				) : (
					<p className="text-xs text-muted-foreground">
						{t("accounts.common.quotaNotChecked")}
					</p>
				),
				errorTitle: t("accounts.claude.errorTitle"),
				error: account.problem
					? t(`accounts.claude.problems.${account.problem}`)
					: null,
				lastCheckedAt:
					!overview && account.usage
						? formatClaudeQuotaTimestamp(
								account.usage.checkedAt,
								i18n.language,
								t("accounts.common.unavailable"),
							)
						: null,
				footer: (
					<AlertDialog
						open={isConfirmingSwitch}
						onOpenChange={(open) => {
							if (!open) onCancelSwitch?.();
						}}
					>
						<AlertDialogContent>
							<AlertDialogHeader>
								<AlertDialogTitle>
									{t("accounts.claude.switch.title")}
								</AlertDialogTitle>
								<AlertDialogDescription>
									{t("accounts.claude.switch.description", { account: title })}
								</AlertDialogDescription>
							</AlertDialogHeader>
							<AlertDialogFooter>
								<AlertDialogCancel disabled={isBusy}>
									{t("accounts.common.cancel")}
								</AlertDialogCancel>
								<AlertDialogAction
									disabled={isBusy}
									onClick={() => (onConfirmSwitch ?? onSwitch)(account.uuid)}
								>
									{t("accounts.claude.switch.confirm")}
								</AlertDialogAction>
							</AlertDialogFooter>
						</AlertDialogContent>
					</AlertDialog>
				),
			}}
		/>
	);
}
