import { KeyRound, RefreshCw, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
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
	onSignInAgain,
}: {
	account: MetaAccount;
	isBusy: boolean;
	onRefresh: (id: string) => void;
	onRemove: (id: string) => void;
	onSignInAgain?: (id: string) => void;
}) {
	const { t, i18n } = useTranslation();
	const [removeDialogOpen, setRemoveDialogOpen] = useState(false);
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
		...(account.status === "loginRequired" && onSignInAgain
			? [
					{
						id: "sign-in-again",
						label: t("accounts.meta.signinwithmeta"),
						ariaLabel: t("accounts.meta.signinwithmeta"),
						icon: <KeyRound aria-hidden="true" />,
						disabled: isBusy,
						onClick: () => onSignInAgain(account.id),
					} satisfies ProviderAccountAction,
				]
			: []),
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
		{
			id: "remove",
			label: t("accounts.common.remove"),
			ariaLabel: t("accounts.common.removeAccountName", { account: title }),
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
				planStatusReady: account.status === "ready",
				stale: account.stale,
				badges: !usage?.subscriptionActive && !isOAuth && (
					<Badge variant="muted">{t("accounts.meta.apikey")}</Badge>
				),
				quotas: <MetaQuotaWindows account={account} />,
				error: account.error,
				errorTitle: t("accounts.meta.accountneedsattention"),
				lastCheckedAt: usage
					? new Date(usage.fetchedAt).toLocaleString(i18n.language)
					: null,
				footer: (
					<ConfirmDialog
						open={removeDialogOpen}
						onOpenChange={setRemoveDialogOpen}
						title={t("accounts.meta.removemetaaccount")}
						description={t("accounts.meta.removeaccountdescription", {
							name: title,
						})}
						confirmLabel={t("accounts.meta.removeaccount")}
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
