import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState } from "react";
import {
	forceRefreshAccounts,
	metaAccountsQueryOptions,
	openRouterAccountsQueryOptions,
	platonAccountsQueryOptions,
} from "@/lib/hooks/provider-account-queries";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import {
	codexAccountsQueryKey,
	refreshAllCodexAccountQuotas,
} from "@/lib/ipc/codex-accounts";
import {
	metaAccountsQueryKey,
	refreshAllMetaAccounts,
} from "@/lib/ipc/meta-accounts";
import {
	openRouterAccountsQueryKey,
	refreshAllOpenRouterAccounts,
} from "@/lib/ipc/openrouter-accounts-api";
import {
	platonAccountsQueryKey,
	refreshAllPlatonAccounts,
} from "@/lib/ipc/platon-accounts";
import {
	favoriteCodexEntries,
	favoriteMetaEntries,
	favoriteOpenRouterEntries,
	favoritePlatonEntries,
} from "./favorite-tray-accounts-utils";

function latestTimestamp(
	values: ReadonlyArray<string | null | undefined>,
): string | null {
	let latest: string | null = null;
	for (const value of values) {
		if (!value) continue;
		const timestamp = Date.parse(value);
		if (Number.isNaN(timestamp)) continue;
		if (!latest || timestamp > Date.parse(latest)) latest = value;
	}
	return latest;
}

/**
 * Reads favorite Codex, Platon, Meta, and OpenRouter accounts for the tray,
 * with the same per-provider query keys and options as the main window.
 * Changing `refreshKey` forces a fresh read of every favorite provider.
 */
export function useFavoriteTrayAccounts(
	favorites: string[],
	refreshKey: number,
) {
	const queryClient = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const refetchInterval = quotaRefetchInterval(refreshInterval);
	const [isSyncing, setIsSyncing] = useState(false);

	const has = (provider: string) =>
		favorites.some((id) => id.startsWith(`${provider}:`));
	const hasCodex = has("codex");
	const hasPlaton = has("platon");
	const hasMeta = has("meta");
	const hasOpenRouter = has("openrouter");

	const codex = useQuery({
		queryKey: codexAccountsQueryKey,
		queryFn: () => refreshAllCodexAccountQuotas(),
		enabled: hasCodex,
		staleTime: 30_000,
		refetchInterval,
		refetchOnWindowFocus: true,
		retry: false,
	});
	const platon = useQuery({
		...platonAccountsQueryOptions(refetchInterval),
		enabled: hasPlaton,
	});
	const meta = useQuery({
		...metaAccountsQueryOptions(refetchInterval),
		enabled: hasMeta,
	});
	const openRouter = useQuery({
		...openRouterAccountsQueryOptions(refetchInterval),
		enabled: hasOpenRouter,
	});

	const previousRefreshKey = useRef(refreshKey);
	useEffect(() => {
		if (previousRefreshKey.current === refreshKey) return;
		previousRefreshKey.current = refreshKey;
		const tasks: Promise<void>[] = [];
		if (hasCodex)
			tasks.push(
				forceRefreshAccounts(queryClient, codexAccountsQueryKey, () =>
					refreshAllCodexAccountQuotas(true),
				),
			);
		if (hasPlaton)
			tasks.push(
				forceRefreshAccounts(queryClient, platonAccountsQueryKey, () =>
					refreshAllPlatonAccounts(true),
				),
			);
		if (hasMeta)
			tasks.push(
				forceRefreshAccounts(queryClient, metaAccountsQueryKey, () =>
					refreshAllMetaAccounts(true),
				),
			);
		if (hasOpenRouter)
			tasks.push(
				forceRefreshAccounts(queryClient, openRouterAccountsQueryKey, () =>
					refreshAllOpenRouterAccounts(true),
				),
			);
		if (tasks.length === 0) return;
		let cancelled = false;
		setIsSyncing(true);
		void Promise.allSettled(tasks).finally(() => {
			if (!cancelled) setIsSyncing(false);
		});
		return () => {
			cancelled = true;
		};
	}, [queryClient, refreshKey, hasCodex, hasPlaton, hasMeta, hasOpenRouter]);

	const codexData = codex.data ?? [];
	const platonData = platon.data ?? [];
	const metaData = meta.data ?? [];
	const openRouterData = openRouter.data ?? [];

	const codexEntries = useMemo(
		() => favoriteCodexEntries(codexData, favorites),
		[codexData, favorites],
	);
	const platonEntries = useMemo(
		() => favoritePlatonEntries(platonData, favorites),
		[platonData, favorites],
	);
	const metaEntries = useMemo(
		() => favoriteMetaEntries(metaData, favorites),
		[metaData, favorites],
	);
	const openRouterEntries = useMemo(
		() => favoriteOpenRouterEntries(openRouterData, favorites),
		[openRouterData, favorites],
	);

	return [
		{
			provider: "codex" as const,
			title: "Codex",
			enabled: hasCodex,
			isLoading: codex.isPending,
			isFetching: codex.isFetching || isSyncing,
			isError: codex.isError,
			updatedAt: latestTimestamp(
				codexData
					.filter((account) => favorites.includes(`codex:${account.id}`))
					.map((account) => account.quota?.fetchedAt),
			),
			retry: () => void codex.refetch(),
			entries: codexEntries,
		},
		{
			provider: "platon" as const,
			title: "Platon",
			enabled: hasPlaton,
			isLoading: platon.isPending,
			isFetching: platon.isFetching || isSyncing,
			isError: platon.isError,
			updatedAt: latestTimestamp(
				platonData
					.filter((account) => favorites.includes(`platon:${account.id}`))
					.map((account) => account.usage?.fetchedAt),
			),
			retry: () => void platon.refetch(),
			entries: platonEntries,
		},
		{
			provider: "meta" as const,
			title: "Meta",
			enabled: hasMeta,
			isLoading: meta.isPending,
			isFetching: meta.isFetching || isSyncing,
			isError: meta.isError,
			updatedAt: latestTimestamp(
				metaData
					.filter((account) => favorites.includes(`meta:${account.id}`))
					.map((account) => account.usage?.fetchedAt),
			),
			retry: () => void meta.refetch(),
			entries: metaEntries,
		},
		{
			provider: "openrouter" as const,
			title: "OpenRouter",
			enabled: hasOpenRouter,
			isLoading: openRouter.isPending,
			isFetching: openRouter.isFetching || isSyncing,
			isError: openRouter.isError,
			updatedAt: latestTimestamp(
				openRouterData
					.filter((account) => favorites.includes(`openrouter:${account.id}`))
					.map((account) => account.lastCheckedAt),
			),
			retry: () => void openRouter.refetch(),
			entries: openRouterEntries,
		},
	];
}
