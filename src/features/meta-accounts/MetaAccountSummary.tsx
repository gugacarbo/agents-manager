import { RefreshCw } from "lucide-react";
import { Spinner } from "@/components/ui/spinner";
import {
	type ProviderAccountAction,
	ProviderAccountCard,
} from "@/components/widgets/ProviderAccountCard";
import type { MetaAccount } from "@/lib/ipc/meta-accounts";
import { MetaQuotaWindows } from "./MetaQuotaWindows";

export function MetaAccountSummary({
	account,
	isBusy,
	onRefresh,
}: {
	account: MetaAccount;
	isBusy: boolean;
	onRefresh: (id: string) => void;
}) {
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
	];

	return (
		<ProviderAccountCard
			service="meta"
			aligned
			actions={actions}
			data={{
				favoriteId: `meta:${account.id}`,
				title,
				subtitle: account.email,
				plan,
				planStatus,
				stale: account.stale,
				quotas: <MetaQuotaWindows account={account} />,
				error: account.error,
				errorTitle: "Meta account needs attention",
			}}
		/>
	);
}
