import { RefreshCw } from "lucide-react";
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
	const preference = useQuotaDisplay();
	const title =
		account.keyAlias?.trim() || account.name.trim() || "Platon account";
	const usage = account.usage;
	const balance = usage?.payg?.restante;
	const rows = usage?.pools
		? [
				...usage.pools.auto.map((window) => ({
					window,
					group: "Automatic models",
					prefix: "Auto",
				})),
				...usage.pools.nomeados.map((window) => ({
					window,
					group: "Named models",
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
			service="platon"
			aligned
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
				quotas: (
					<div className="grid gap-2">
						{rows.map(({ window, group, prefix }) => {
							const duration =
								window.duration === "saldo"
									? "Balance"
									: window.duration || "Quota";
							const label = group
								? `${group}, ${duration}`
								: `${duration} quota`;
							const shown = displayQuota(window.pct, preference, "platon");
							return (
								<AccountQuotaRow
									key={`${label}-${window.resetAt}`}
									label={label}
									shortLabel={prefix ? `${prefix} ${duration}` : duration}
									percent={shown.value}
									meaning={shown.label}
									reset={formatResetClock(
										window.resetAt,
										includeDateForDuration(duration),
									)}
								/>
							);
						})}
						{balance != null && (
							<p className="text-xs text-muted-foreground">
								{new Intl.NumberFormat(undefined, {
									style: "currency",
									currency: "USD",
								}).format(balance)}{" "}
								remaining
							</p>
						)}
						{rows.length === 0 && balance == null && (
							<p className="text-xs text-muted-foreground">
								{usage
									? "No quota windows are available."
									: "Quota has not been checked yet."}
							</p>
						)}
					</div>
				),
				error: account.error,
				errorTitle: "Platon account needs attention",
			}}
		/>
	);
}
