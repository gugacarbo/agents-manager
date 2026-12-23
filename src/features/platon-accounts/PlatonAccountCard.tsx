import { RefreshCw, Trash2 } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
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
	const { t, i18n } = useTranslation();
	const [removeDialogOpen, setRemoveDialogOpen] = useState(false);
	const title =
		account.keyAlias?.trim() ||
		account.name?.trim() ||
		t("accounts.platon.platonaccount");
	const usage = account.usage;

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
			service="platon"
			actions={actions}
			data={{
				favoriteId: `platon:${account.id}`,
				title,
				plan: usage?.payg
					? t("accounts.platon.payasyougo")
					: usage
						? t("accounts.platon.plan")
						: null,
				planStatus:
					account.status === "ready"
						? t("accounts.status.ready")
						: t("accounts.status.unavailable"),
				planStatusReady: account.status === "ready",
				stale: account.stale,
				badges: usage?.blocked && (
					<Badge variant="muted" className="text-destructive">
						{t("accounts.platon.blocked")}
					</Badge>
				),
				quotas: <PlatonUsageBudgets account={account} />,
				error: account.error,
				errorTitle: t("accounts.platon.accountneedsattention"),
				lastCheckedAt: usage
					? new Date(usage.fetchedAt).toLocaleString(i18n.language)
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
							title={t("accounts.platon.removeplatonaccount")}
							description={t("accounts.platon.removeaccountdescription", {
								name: title,
							})}
							confirmLabel={t("accounts.platon.removeaccount")}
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
