import { ArrowRightLeft, RefreshCw, Trash2 } from "lucide-react";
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
import {
	ClaudeAccountQuotas,
	formatClaudeQuotaTimestamp,
} from "./ClaudeAccountQuotas";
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
			label: "Switch",
			ariaLabel: `Switch to ${title}`,
			icon: <ArrowRightLeft className="size-3.5" aria-hidden="true" />,
			pendingIcon: <Spinner className="size-3.5" aria-hidden="true" />,
			isPending: isSwitching,
			disabled: account.active || isBusy,
			onClick: () => onSwitch(account.uuid),
		},
		{
			id: "refresh",
			label: "Refresh",
			ariaLabel: `Refresh quota for ${title}`,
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
			label: "Remove",
			ariaLabel: `Remove ${title}`,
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
						Quota has not been checked yet.
					</p>
				),
				errorTitle: "Account attention needed",
				error: account.problem,
				lastCheckedAt:
					!overview && account.usage
						? formatClaudeQuotaTimestamp(account.usage.checkedAt)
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
									Switch Claude Desktop account?
								</AlertDialogTitle>
								<AlertDialogDescription>
									Claude Desktop is open. Close it and switch to {title}?
								</AlertDialogDescription>
							</AlertDialogHeader>
							<AlertDialogFooter>
								<AlertDialogCancel disabled={isBusy}>Cancel</AlertDialogCancel>
								<AlertDialogAction
									disabled={isBusy}
									onClick={() => (onConfirmSwitch ?? onSwitch)(account.uuid)}
								>
									Close & switch
								</AlertDialogAction>
							</AlertDialogFooter>
						</AlertDialogContent>
					</AlertDialog>
				),
			}}
		/>
	);
}
