import { RefreshCw, Trash2 } from "lucide-react";
import { useState } from "react";
import { ConfirmDialog } from "@/components/patterns/ConfirmDialog";
import { Badge } from "@/components/ui/badge";
import { Spinner } from "@/components/ui/spinner";
import {
	type ProviderAccountAction,
	ProviderAccountCard,
} from "@/components/widgets/ProviderAccountCard";
import type { MetaAccount } from "@/lib/ipc/meta-accounts";
import { MetaQuotaWindows } from "./MetaQuotaWindows";

export function MetaAccountCard({
	account,
	isBusy,
	onRefresh,
	onRemove,
}: {
	account: MetaAccount;
	isBusy: boolean;
	onRefresh: (id: string) => void;
	onRemove: (id: string) => void;
}) {
	const [removeDialogOpen, setRemoveDialogOpen] = useState(false);
	const title = account.name?.trim() || "Meta account";
	const usage = account.usage;
	const isOAuth = account.credentialSource === "oAuth";
	const plan = usage?.subscriptionActive
		? (usage.plan ?? "Subscription")
		: isOAuth
			? (usage?.plan ?? null)
			: "Pay as you go";
	const planStatus =
		account.status === "ready"
			? "Ready"
			: account.status === "loginRequired"
				? "Login required"
				: "Unavailable";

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
			service="meta"
			actions={actions}
			data={{
				favoriteId: `meta:${account.id}`,
				title,
				subtitle: account.email,
				plan,
				planStatus,
				stale: account.stale,
				badges: !usage?.subscriptionActive && !isOAuth && (
					<Badge variant="muted">API key</Badge>
				),
				quotas: <MetaQuotaWindows account={account} />,
				error: account.error,
				errorTitle: "Meta account needs attention",
				lastCheckedAt: usage
					? new Date(usage.fetchedAt).toLocaleString()
					: null,
				footer: (
					<ConfirmDialog
						open={removeDialogOpen}
						onOpenChange={setRemoveDialogOpen}
						title="Remove Meta account?"
						description={`Remove ${title} from this app? This does not revoke the credential at Meta.`}
						confirmLabel="Remove account"
						variant="destructive"
						pending={isBusy}
						onConfirm={() => {
							setRemoveDialogOpen(false);
							onRemove(account.id);
						}}
					/>
				),
			}}
		/>
	);
}
