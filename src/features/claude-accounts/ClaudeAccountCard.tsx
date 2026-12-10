import { AlertCircle, ArrowRightLeft, RefreshCw, Trash2 } from "lucide-react";
import { AccountQuotaHeader } from "@/components/patterns/AccountQuotaLayout";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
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
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardTitle } from "@/components/ui/card";
import { Spinner } from "@/components/ui/spinner";
import { AccountPlanBadge } from "@/components/widgets/AccountPlanBadge";
import { FavoriteAccountButton } from "@/components/widgets/FavoriteAccountButton";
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
	const showEmailSubtitle =
		account.email.trim().length > 0 && account.email !== title;
	const isSwitching =
		pendingAction?.kind === "switch" &&
		pendingAction.accountId === account.uuid;
	const isRefreshing =
		pendingAction?.kind === "refresh" &&
		pendingAction.accountId === account.uuid;
	const isRemoving =
		pendingAction?.kind === "remove" &&
		pendingAction.accountId === account.uuid;

	const quotas = account.usage ? (
		<ClaudeAccountQuotas usage={account.usage} />
	) : (
		<p className="text-xs text-muted-foreground">
			Quota has not been checked yet.
		</p>
	);

	return (
		<Card aria-label={title}>
			<AccountQuotaHeader
				aligned={overview}
				quotas={quotas}
				identity={
					<>
						<div className="flex flex-wrap items-center gap-2">
							<AccountPlanBadge plan={account.plan} active={account.active} />
							<CardTitle className="wrap-anywhere text-sm">{title}</CardTitle>
							<FavoriteAccountButton
								id={`claude:${account.uuid}`}
								name={title}
							/>
						</div>
						{showEmailSubtitle ? (
							<p className="wrap-anywhere text-xs text-muted-foreground">
								{account.email}
							</p>
						) : null}
					</>
				}
				actions={
					<>
						<Button
							size="sm"
							variant="outline"
							aria-label={`Switch to ${title}`}
							disabled={account.active || isBusy}
							onClick={() => onSwitch(account.uuid)}
						>
							{isSwitching ? (
								<Spinner className="size-3.5" aria-hidden="true" />
							) : (
								<ArrowRightLeft className="size-3.5" aria-hidden="true" />
							)}
							<span>Switch</span>
						</Button>
						<Button
							size="sm"
							variant="outline"
							aria-label={`Refresh quota for ${title}`}
							disabled={isBusy}
							onClick={() => onRefresh(account.uuid)}
						>
							{isRefreshing ? (
								<Spinner className="size-3.5" aria-hidden="true" />
							) : (
								<RefreshCw className="size-3.5" aria-hidden="true" />
							)}
							<span>Refresh</span>
						</Button>
						{!overview && (
							<Button
								size="sm"
								variant="outline"
								aria-label={`Remove ${title}`}
								disabled={account.active || isBusy}
								onClick={() => onRemove(account.uuid)}
							>
								{isRemoving ? (
									<Spinner className="size-3.5" aria-hidden="true" />
								) : (
									<Trash2 className="size-3.5" aria-hidden="true" />
								)}
								<span>Remove</span>
							</Button>
						)}
					</>
				}
			/>
			<CardContent
				className={
					!account.problem && (overview || !account.usage)
						? "p-0"
						: "space-y-2 px-3 pb-3"
				}
			>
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
				{account.problem ? (
					<Alert variant="destructive">
						<AlertCircle className="size-4" aria-hidden="true" />
						<AlertTitle>Account attention needed</AlertTitle>
						<AlertDescription>{account.problem}</AlertDescription>
					</Alert>
				) : null}
				{!overview && account.usage && (
					<p className="text-xs text-muted-foreground">
						Last checked: {formatClaudeQuotaTimestamp(account.usage.checkedAt)}
					</p>
				)}
			</CardContent>
		</Card>
	);
}
