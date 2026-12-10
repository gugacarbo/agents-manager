import { RefreshCw, Trash2 } from "lucide-react";
import { useState } from "react";
import { ConfirmDialog } from "@/components/patterns/ConfirmDialog";
import { Badge } from "@/components/ui/badge";
import { Spinner } from "@/components/ui/spinner";
import {
	type ProviderAccountAction,
	ProviderAccountCard,
} from "@/components/widgets/ProviderAccountCard";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";
import { PlatonRateLimitsPanel } from "./PlatonRateLimitsPanel";
import { PlatonUsageBudgets } from "./PlatonUsageBudgets";

export function PlatonAccountCard({
	account,
	isBusy,
	isRateTestBusy,
	rateTestError,
	onRefresh,
	onRemove,
	onTestRateLimits,
}: {
	account: PlatonAccount;
	isBusy: boolean;
	isRateTestBusy: boolean;
	rateTestError: string | null;
	onRefresh: (id: string) => void;
	onRemove: (id: string) => void;
	onTestRateLimits: (id: string) => void;
}) {
	const [removeDialogOpen, setRemoveDialogOpen] = useState(false);
	const title =
		account.keyAlias?.trim() || account.name?.trim() || "Platon account";
	const usage = account.usage;

	const actions: ProviderAccountAction[] = [
		{
			id: "refresh",
			label: "Refresh",
			ariaLabel: `Refresh quota for ${title}`,
			icon: <RefreshCw aria-hidden="true" />,
			pendingIcon: <Spinner aria-hidden="true" />,
			isPending: isBusy,
			disabled: isBusy,
			onClick: () => onRefresh(account.id),
		},
		{
			id: "remove",
			label: "Remove",
			ariaLabel: `Remove ${title}`,
			icon: <Trash2 aria-hidden="true" />,
			disabled: isBusy,
			onClick: () => setRemoveDialogOpen(true),
		},
	];

	return (
		<ProviderAccountCard
			service="platon"
			actions={actions}
			data={{
				favoriteId: `platon:${account.id}`,
				title,
				plan: usage?.payg ? "Pay as you go" : usage ? "Plan" : null,
				planStatus: account.status === "ready" ? "Ready" : "Unavailable",
				stale: account.stale,
				badges: usage?.blocked && (
					<Badge variant="muted" className="text-destructive">
						Blocked
					</Badge>
				),
				quotas: <PlatonUsageBudgets account={account} />,
				error: account.error,
				errorTitle: "Platon account needs attention",
				lastCheckedAt: usage
					? new Date(usage.fetchedAt).toLocaleString()
					: null,
				footer: (
					<>
						<PlatonRateLimitsPanel
							account={account}
							isBusy={isRateTestBusy}
							error={rateTestError}
							onTest={onTestRateLimits}
						/>
						<ConfirmDialog
							open={removeDialogOpen}
							onOpenChange={setRemoveDialogOpen}
							title="Remove Platon account?"
							description={`Remove ${title} from this app? This does not revoke the key at Platon.`}
							confirmLabel="Remove account"
							variant="destructive"
							pending={isBusy}
							onConfirm={() => {
								setRemoveDialogOpen(false);
								onRemove(account.id);
							}}
						/>
					</>
				),
			}}
		/>
	);
}
