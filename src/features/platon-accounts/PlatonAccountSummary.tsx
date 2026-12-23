import { RefreshCw } from "lucide-react";
import { useTranslation } from "react-i18next";
import { AccountQuotaRow } from "@/components/patterns/AccountQuotaLayout";
import { Badge } from "@/components/ui/badge";
import { Spinner } from "@/components/ui/spinner";
import {
	type ProviderAccountAction,
	ProviderAccountCard,
} from "@/components/widgets/ProviderAccountCard";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";

function includeDateForDuration(duration: string) {
	return (
		duration.endsWith("d") ||
		(duration.endsWith("h") && Number.parseInt(duration, 10) >= 24)
	);
}

export function PlatonAccountSummary({
	account,
	isBusy,
	onRefresh,
}: {
	account: PlatonAccount;
	isBusy: boolean;
	onRefresh: (id: string) => void;
}) {
	const { t, i18n } = useTranslation();
	const preference = useQuotaDisplay();
	const title =
		account.keyAlias?.trim() ||
		account.name.trim() ||
		t("accounts.platon.platonaccount");
	const usage = account.usage;
	const balance = usage?.payg?.restante;
	const rows = usage?.pools
		? [
				...usage.pools.auto.map((window) => ({
					window,
					group: t("accounts.platon.automaticmodels"),
					prefix: "Auto",
				})),
				...usage.pools.nomeados.map((window) => ({
					window,
					group: t("accounts.platon.namedmodels"),
					prefix: "Named",
				})),
			]
		: (usage?.windows ?? []).map((window) => ({
				window,
				group: null,
				prefix: null,
			}));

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
			service="platon"
			aligned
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
				quotas: (
					<div className="grid gap-2">
						{rows.map(({ window, group, prefix }) => {
							const duration =
								window.duration === "saldo"
									? t("accounts.platon.balance")
									: window.duration || t("accounts.platon.quota");
							const label = group
								? `${group}, ${duration}`
								: t("accounts.quota.windowQuota", { duration });
							const shown = displayQuota(window.pct, preference, "platon");
							return (
								<AccountQuotaRow
									key={`${label}-${window.resetAt}`}
									label={label}
									shortLabel={prefix ? `${prefix} ${duration}` : duration}
									percent={shown.value}
									meaning={shown.meaning}
									reset={formatResetClock(
										window.resetAt,
										includeDateForDuration(duration),
									)}
								/>
							);
						})}
						{balance != null && (
							<p className="text-xs text-muted-foreground">
								{t("accounts.platon.remainingbalance", {
									value: new Intl.NumberFormat(i18n.language, {
										style: "currency",
										currency: "USD",
									}).format(balance),
								})}
							</p>
						)}
						{rows.length === 0 && balance == null && (
							<p className="text-xs text-muted-foreground">
								{usage
									? t("accounts.platon.noquotawindowsavailable")
									: t("accounts.common.quotaNotChecked")}
							</p>
						)}
					</div>
				),
				error: account.error,
				errorTitle: t("accounts.platon.accountneedsattention"),
			}}
		/>
	);
}
