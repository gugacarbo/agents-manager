import { AlertCircle, RefreshCw } from "lucide-react";
import {
	AccountQuotaHeader,
	AccountQuotaRow,
} from "@/components/patterns/AccountQuotaLayout";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardTitle } from "@/components/ui/card";
import { Spinner } from "@/components/ui/spinner";
import { AccountPlanBadge } from "@/components/widgets/AccountPlanBadge";
import { FavoriteAccountButton } from "@/components/widgets/FavoriteAccountButton";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";
import { formatResetClock } from "@/lib/utils/quota-reset";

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
	return (
		<Card aria-label={title}>
			<AccountQuotaHeader
				aligned
				identity={
					<div className="flex flex-wrap items-center gap-2">
						<AccountPlanBadge
							plan={usage?.payg ? "Pay as you go" : usage ? "Plan" : null}
							status={account.status === "ready" ? "Ready" : "Unavailable"}
						/>
						<CardTitle className="wrap-anywhere text-sm">{title}</CardTitle>
						<FavoriteAccountButton id={`platon:${account.id}`} name={title} />
						{usage?.blocked && (
							<Badge variant="muted" className="text-destructive">
								Blocked
							</Badge>
						)}
						{account.stale && <Badge variant="default">Out of date</Badge>}
					</div>
				}
				quotas={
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
										duration.endsWith("d") ||
											(duration.endsWith("h") &&
												Number.parseInt(duration, 10) >= 24),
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
				}
				actions={
					<Button
						size="sm"
						variant="outline"
						aria-label={`Refresh quota for ${title}`}
						disabled={isBusy}
						onClick={() => onRefresh(account.id)}
					>
						{isBusy ? (
							<Spinner aria-hidden="true" />
						) : (
							<RefreshCw aria-hidden="true" />
						)}
						<span>Refresh</span>
					</Button>
				}
			/>
			{account.error && (
				<CardContent className="px-3 pb-3">
					<Alert variant="destructive">
						<AlertCircle className="size-4" aria-hidden="true" />
						<AlertTitle>Platon account needs attention</AlertTitle>
						<AlertDescription>{account.error}</AlertDescription>
					</Alert>
				</CardContent>
			)}
		</Card>
	);
}
