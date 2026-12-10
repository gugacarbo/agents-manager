import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { Badge } from "@/components/ui/badge";
import { Progress } from "@/components/ui/progress";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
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
	type FavoriteEntry,
	type FavoriteProvider,
	favoriteCodexEntries,
	favoritePlatonEntries,
} from "./favorite-tray-accounts-utils";

interface FavoriteTrayAccountsProps {
	/** Increment this value from the tray refresh action to refresh both providers. */
	refreshKey?: number;
	className?: string;
}

function QuotaBars({ entry }: { entry: FavoriteEntry }) {
	const preference = useQuotaDisplay();
	if (entry.windows.length === 0) {
		return <p className="text-2xs text-muted-foreground">Quota unavailable</p>;
	}
	return (
		<div className="grid gap-1.5">
			{entry.windows.map((window) => {
				const shown = displayQuota(window.value, preference, entry.provider);
				const value =
					shown.value === null ? null : Math.max(0, Math.min(100, shown.value));
				const text =
					value === null ? "Unavailable" : `${value}% ${shown.label}`;
				return (
					<div
						key={`${window.label}-${window.value ?? "unavailable"}`}
						className="grid gap-0.5"
					>
						<div className="flex items-center justify-between gap-2 text-2xs tabular-nums">
							<span className="truncate text-muted-foreground">
								{window.label}
							</span>
							<span>{text}</span>
						</div>
						<Progress
							value={value ?? 0}
							aria-label={`${window.label}: ${text}`}
							className="h-1"
						/>
					</div>
				);
			})}
		</div>
	);
}

function ProviderSection({
	provider,
	entries,
	isLoading,
}: {
	provider: FavoriteProvider;
	entries: FavoriteEntry[];
	isLoading: boolean;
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
						<li
							key={`${entry.provider}:${entry.id}`}
							className="grid gap-1 rounded-md border border-border/70 px-2 py-1.5"
						>
							<div className="flex items-center justify-between gap-2">
								<span className="min-w-0 truncate text-xs font-medium">
									{entry.name}
								</span>
								{entry.stale && <Badge variant="muted">Out of date</Badge>}
							</div>
							<QuotaBars entry={entry} />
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
	const entries = [
		...favoriteCodexEntries(codex.data ?? [], favorites),
		...favoritePlatonEntries(platon.data ?? [], favorites),
	];
	return (
		<div className={cn("grid gap-3", className)}>
			{codexFavorites.length > 0 && (
				<ProviderSection
					provider="codex"
					entries={entries.filter((entry) => entry.provider === "codex")}
					isLoading={codex.isPending}
				/>
			)}
			{platonFavorites.length > 0 && (
				<ProviderSection
					provider="platon"
					entries={entries.filter((entry) => entry.provider === "platon")}
					isLoading={platon.isPending}
				/>
			)}
		</div>
	);
}
