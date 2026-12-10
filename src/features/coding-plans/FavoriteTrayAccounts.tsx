import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { TrayAccountItem } from "@/components/widgets/TrayAccountItem";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import {
	getCodexAccounts,
	refreshCodexAccountQuotas,
} from "@/lib/ipc/codex-accounts";
import {
	getPlatonAccounts,
	refreshPlatonAccount,
} from "@/lib/ipc/platon-accounts";
import { cn } from "@/lib/utils/utils";
import {
	type FavoriteProvider,
	favoriteCodexEntries,
	favoritePlatonEntries,
} from "./favorite-tray-accounts-utils";

interface FavoriteTrayAccountsProps {
	/** Increment this value from the tray refresh action to refresh both providers. */
	refreshKey?: number;
	/** Current time used for compact reset labels; defaults to mount time. */
	nowMs?: number;
	className?: string;
}

function ProviderSection({
	provider,
	entries,
	isLoading,
	nowMs,
}: {
	provider: FavoriteProvider;
	entries: ReturnType<typeof favoriteCodexEntries>;
	isLoading: boolean;
	nowMs: number;
}) {
	const title = provider === "codex" ? "Codex" : "Platon";
	return (
		<section aria-label={`Favorite ${title} accounts`} className="grid gap-1.5">
			<h2 className="text-2xs font-semibold uppercase tracking-wide text-muted-foreground">
				{title}
			</h2>
			{isLoading ? (
				<p className="text-2xs text-muted-foreground">Loading quotas...</p>
			) : (
				<ul className="grid gap-1.5">
					{entries.map((entry) => (
						<li key={`${provider}:${entry.id}`}>
							<TrayAccountItem
								data={entry}
								service={provider}
								nowMs={nowMs}
								showSwitchAction={false}
							/>
						</li>
					))}
				</ul>
			)}
		</section>
	);
}

/** Compact quota cards for favorite Codex and Platon accounts in the tray menu. */
export function FavoriteTrayAccounts({
	refreshKey = 0,
	nowMs,
	className,
}: FavoriteTrayAccountsProps) {
	const favorites = useFavoriteAccounts();
	const codexFavorites = favorites.filter((id) => id.startsWith("codex:"));
	const platonFavorites = favorites.filter((id) => id.startsWith("platon:"));
	const codex = useQuery({
		queryKey: ["sidebar-codex-favorites", codexFavorites],
		enabled: codexFavorites.length > 0,
		queryFn: async () => {
			const accounts = (await getCodexAccounts()).filter((account) =>
				codexFavorites.includes(`codex:${account.id}`),
			);
			return Promise.all(
				accounts.map(async (account) => {
					try {
						return await refreshCodexAccountQuotas(account.id);
					} catch {
						return { ...account, stale: true };
					}
				}),
			);
		},
		refetchInterval: 300000,
		retry: false,
	});
	const platon = useQuery({
		queryKey: ["sidebar-platon-favorites", platonFavorites],
		enabled: platonFavorites.length > 0,
		queryFn: async () => {
			const accounts = (await getPlatonAccounts()).filter((account) =>
				platonFavorites.includes(`platon:${account.id}`),
			);
			return Promise.all(
				accounts.map(async (account) => {
					try {
						return await refreshPlatonAccount(account.id);
					} catch {
						return { ...account, stale: true };
					}
				}),
			);
		},
		refetchInterval: 300000,
		retry: false,
	});
	const previousRefreshKey = useRef(refreshKey);
	useEffect(() => {
		if (previousRefreshKey.current === refreshKey) return;
		previousRefreshKey.current = refreshKey;
		const refreshes = [
			...(codexFavorites.length > 0 ? [codex.refetch()] : []),
			...(platonFavorites.length > 0 ? [platon.refetch()] : []),
		];
		void Promise.all(refreshes);
	}, [
		codex.refetch,
		codexFavorites.length,
		platon.refetch,
		platonFavorites.length,
		refreshKey,
	]);

	if (codexFavorites.length === 0 && platonFavorites.length === 0) return null;
	const codexEntries = favoriteCodexEntries(codex.data ?? [], favorites);
	const platonEntries = favoritePlatonEntries(platon.data ?? [], favorites);
	const resolvedNowMs = nowMs ?? Date.now();
	return (
		<div className={cn("grid gap-3", className)}>
			{codexFavorites.length > 0 && (
				<ProviderSection
					provider="codex"
					entries={codexEntries}
					isLoading={codex.isPending}
					nowMs={resolvedNowMs}
				/>
			)}
			{platonFavorites.length > 0 && (
				<ProviderSection
					provider="platon"
					entries={platonEntries}
					isLoading={platon.isPending}
					nowMs={resolvedNowMs}
				/>
			)}
		</div>
	);
}
