import { RefreshCw, Unplug } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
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

function Usage({ usage }: { usage: OpenRouterAccount["usage"] }) {
	const { t, i18n } = useTranslation();
	const usd = new Intl.NumberFormat(i18n.language, {
		style: "currency",
		currency: "USD",
		maximumFractionDigits: 6,
	});
	const date = new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium" });
	if (!usage)
		return (
			<p className="text-sm text-muted-foreground">
				{t("accounts.openrouter.usagenotavailable")}
			</p>
		);
	const expiration = usage.expiresAt ? Date.parse(usage.expiresAt) : Number.NaN;
	return (
		<dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
			<dt>{t("accounts.openrouter.today")}</dt>
			<dd>{usd.format(usage.dailyUsd)}</dd>
			<dt>{t("accounts.openrouter.thisweek")}</dt>
			<dd>{usd.format(usage.weeklyUsd)}</dd>
			<dt>{t("accounts.openrouter.thismonth")}</dt>
			<dd>{usd.format(usage.monthlyUsd)}</dd>
			<dt>{t("accounts.openrouter.limit")}</dt>
			<dd>
				{usage.limitUsd === null
					? t("accounts.openrouter.nolimitset")
					: usd.format(usage.limitUsd)}
			</dd>
			{usage.remainingUsd !== null && (
				<>
					<dt>{t("accounts.openrouter.remaining")}</dt>
					<dd>{usd.format(usage.remainingUsd)}</dd>
				</>
			)}
			{usage.limitReset && (
				<>
					<dt>{t("accounts.openrouter.limitreset")}</dt>
					<dd>{usage.limitReset}</dd>
				</>
			)}
			{Number.isFinite(expiration) && (
				<>
					<dt>{t("accounts.openrouter.expires")}</dt>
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
	const { t, i18n } = useTranslation();
	const [disconnect, setDisconnect] = useState<OpenRouterAccount | null>(null);
	const favorites = useFavoriteAccounts();
	const { accounts, query, busy } = state;
	const visibleAccounts = favoritesOnly
		? accounts.filter((account) =>
				favorites.includes(`openrouter:${account.id}`),
			)
		: accounts;
	if (query.isLoading)
		return (
			<LoadingState
				message={t("accounts.openrouter.loadingopenrouteraccounts")}
			/>
		);
	if (favoritesOnly && !query.isError && visibleAccounts.length === 0)
		return null;
	return (
		<section
			aria-label={t("accounts.openrouter.openrouteraccounts")}
			className="space-y-3"
		>
			<h2 className="text-sm font-semibold">
				{t("accounts.openrouter.openrouter")}
			</h2>
			{query.isError && (
				<ErrorState
					message={t("accounts.openrouter.couldnotloadopenrouteraccounts")}
					action={
						<Button variant="outline" onClick={() => void query.refetch()}>
							{t("accounts.common.retry")}
						</Button>
					}
				/>
			)}
			{!query.isError && visibleAccounts.length === 0 && (
				<EmptyState
					title={t("accounts.openrouter.noopenrouterconnectionsyet")}
				/>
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
									{t("patterns.lastchecked", {
										value: new Date(account.lastCheckedAt).toLocaleString(
											i18n.language,
										),
									})}
								</p>
							) : undefined,
					}}
					actions={[
						{
							id: "refresh",
							label: t("accounts.common.refresh"),
							ariaLabel: t("accounts.common.refreshaccountfor", {
								account: account.name,
							}),
							icon: <RefreshCw />,
							disabled: busy,
							onClick: () => void state.refresh([account.id]),
						},
						{
							id: "disconnect",
							label: t("accounts.openrouter.disconnect"),
							ariaLabel: t("accounts.openrouter.disconnectaccount", {
								account: account.name,
							}),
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
				title={t("accounts.openrouter.disconnectopenrouteraccount")}
				description={t("accounts.openrouter.disconnectdescription")}
				confirmLabel={t("accounts.openrouter.disconnect")}
				variant="destructive"
				onConfirm={() => {
					if (disconnect) void state.disconnect(disconnect.id);
				}}
			/>
		</section>
	);
}
