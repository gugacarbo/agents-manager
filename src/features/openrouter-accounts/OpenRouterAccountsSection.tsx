import { RefreshCw, Unplug } from "lucide-react";
import { useState } from "react";
import {
	ConfirmDialog,
	EmptyState,
	ErrorState,
	LoadingState,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { ProviderAccountCard } from "@/components/widgets/ProviderAccountCard";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import type { OpenRouterAccount } from "@/lib/ipc/openrouter-accounts-api";
import type { useOpenRouterAccounts } from "./use-openrouter-accounts";

const usd = new Intl.NumberFormat(undefined, {
	style: "currency",
	currency: "USD",
	maximumFractionDigits: 6,
});
const date = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

function Usage({ usage }: { usage: OpenRouterAccount["usage"] }) {
	if (!usage)
		return (
			<p className="text-sm text-muted-foreground">Usage not available.</p>
		);
	const expiration = usage.expiresAt ? Date.parse(usage.expiresAt) : Number.NaN;
	return (
		<dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
			<dt>Today</dt>
			<dd>{usd.format(usage.dailyUsd)}</dd>
			<dt>This week</dt>
			<dd>{usd.format(usage.weeklyUsd)}</dd>
			<dt>This month</dt>
			<dd>{usd.format(usage.monthlyUsd)}</dd>
			<dt>Limit</dt>
			<dd>
				{usage.limitUsd === null ? "No limit set" : usd.format(usage.limitUsd)}
			</dd>
			{usage.remainingUsd !== null && (
				<>
					<dt>Remaining</dt>
					<dd>{usd.format(usage.remainingUsd)}</dd>
				</>
			)}
			{usage.limitReset && (
				<>
					<dt>Limit reset</dt>
					<dd>{usage.limitReset}</dd>
				</>
			)}
			{Number.isFinite(expiration) && (
				<>
					<dt>Expires</dt>
					<dd>{date.format(expiration)}</dd>
				</>
			)}
		</dl>
	);
}

export function OpenRouterAccountsSection({
	state,
	overview,
	favoritesOnly = false,
}: {
	state: ReturnType<typeof useOpenRouterAccounts>;
	overview: boolean;
	favoritesOnly?: boolean;
}) {
	const [disconnect, setDisconnect] = useState<OpenRouterAccount | null>(null);
	const favorites = useFavoriteAccounts();
	const { accounts, query, busy } = state;
	const visibleAccounts = favoritesOnly
		? accounts.filter((account) =>
				favorites.includes(`openrouter:${account.id}`),
			)
		: accounts;
	if (query.isLoading)
		return <LoadingState message="Loading OpenRouter accounts…" />;
	if (favoritesOnly && !query.isError && visibleAccounts.length === 0)
		return null;
	return (
		<section aria-label="OpenRouter accounts" className="space-y-3">
			<h2 className="text-sm font-semibold">OpenRouter</h2>
			{query.isError && (
				<ErrorState
					message="Could not load OpenRouter accounts."
					action={
						<Button variant="outline" onClick={() => void query.refetch()}>
							Retry
						</Button>
					}
				/>
			)}
			{!query.isError && visibleAccounts.length === 0 && (
				<EmptyState title="No OpenRouter connections yet" />
			)}
			{visibleAccounts.map((account) => (
				<ProviderAccountCard
					key={account.id}
					service="openrouter"
					aligned={overview}
					data={{
						title: account.name,
						favoriteId: `openrouter:${account.id}`,
						plan: account.source === "oauth" ? "OAuth" : "API key",
						quotas: <Usage usage={account.usage} />,
						error: account.error,
						stale: account.error !== null && account.usage !== null,
						lastCheckedAt: account.lastCheckedAt,
						footer:
							overview && account.lastCheckedAt ? (
								<p className="text-xs text-muted-foreground">
									Last checked:{" "}
									{new Date(account.lastCheckedAt).toLocaleString()}
								</p>
							) : undefined,
					}}
					actions={[
						{
							id: "refresh",
							label: "Refresh",
							ariaLabel: `Refresh ${account.name}`,
							icon: <RefreshCw />,
							disabled: busy,
							onClick: () => void state.refresh([account.id]),
						},
						{
							id: "disconnect",
							label: "Disconnect",
							ariaLabel: `Disconnect ${account.name}`,
							icon: <Unplug />,
							disabled: busy,
							onClick: () => setDisconnect(account),
						},
					]}
				/>
			))}
			<ConfirmDialog
				open={disconnect !== null}
				onOpenChange={(open) => {
					if (!open) setDisconnect(null);
				}}
				title="Disconnect OpenRouter account?"
				description="Removes the key from this app. It does not revoke the key on OpenRouter."
				confirmLabel="Disconnect"
				variant="destructive"
				onConfirm={() => {
					if (disconnect) void state.disconnect(disconnect.id);
				}}
			/>
		</section>
	);
}
