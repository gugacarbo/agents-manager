import { RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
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
	const { t } = useTranslation();
	const title = account.name?.trim() || t("accounts.meta.metaaccount");
	const usage = account.usage;
	const isOAuth = account.credentialSource === "oAuth";
	const plan = usage?.subscriptionActive
		? (usage.plan ?? t("accounts.meta.subscription"))
		: isOAuth
			? (usage?.plan ?? null)
			: t("accounts.meta.payasyougo");
	const planStatus =
		account.status === "ready"
			? t("accounts.status.ready")
			: account.status === "loginRequired"
				? t("accounts.status.loginRequired")
				: t("accounts.status.unavailable");

	const actions: ProviderAccountAction[] = [
		{
			id: "refresh",
			label: t("accounts.common.refresh"),
			ariaLabel: t("accounts.common.refreshQuotaFor", { account: title }),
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
				planStatusReady: account.status === "ready",
				stale: account.stale,
				quotas: <MetaQuotaWindows account={account} />,
				error: account.error,
				errorTitle: t("accounts.meta.accountneedsattention"),
			}}
		/>
	);
}
