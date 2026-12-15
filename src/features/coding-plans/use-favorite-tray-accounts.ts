import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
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

/**
 * Reads favorite Codex, Platon, Meta, and OpenRouter accounts from the
 * canonical per-provider queries (shared with the Coding Plans page and the
 * sidebar in the main window; the tray window has its own cache seeded by the
 * same refresh functions). Changing `refreshKey` manually re-runs the
 * canonical queries instead of maintaining separate tray-only queries.
 */
export function useFavoriteTrayAccounts(
	favorites: string[],
	refreshKey: number,
) {
	const queryClient = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const refetchInterval = quotaRefetchInterval(refreshInterval);

	const codexFavorites = favorites.filter((id) => id.startsWith("codex:"));
	const platonFavorites = favorites.filter((id) => id.startsWith("platon:"));
	const metaFavorites = favorites.filter((id) => id.startsWith("meta:"));
	const openRouterFavorites = favorites.filter((id) =>
		id.startsWith("openrouter:"),
	);

	const codex = useQuery({
		queryKey: codexAccountsQueryKey,
		queryFn: () => refreshAllCodexAccountQuotas(),
		enabled: codexFavorites.length > 0,
		staleTime: 30_000,
		refetchInterval,
		retry: false,
	});

	const platon = useQuery({
		queryKey: platonAccountsQueryKey,
		queryFn: () => refreshAllPlatonAccounts(),
		enabled: platonFavorites.length > 0,
		staleTime: 30_000,
		refetchInterval,
		retry: false,
	});

	const meta = useQuery({
		queryKey: metaAccountsQueryKey,
		queryFn: () => refreshAllMetaAccounts(),
		enabled: metaFavorites.length > 0,
		staleTime: 30_000,
		refetchInterval,
		retry: false,
	});

	const openRouter = useQuery({
		queryKey: openRouterAccountsQueryKey,
		queryFn: () => refreshAllOpenRouterAccounts(),
		enabled: openRouterFavorites.length > 0,
		staleTime: 30_000,
		refetchInterval,
		retry: false,
	});

	const previousRefreshKey = useRef(refreshKey);
	useEffect(() => {
		if (previousRefreshKey.current === refreshKey) return;
		previousRefreshKey.current = refreshKey;
		void queryClient.invalidateQueries({
			predicate: (query) =>
				query.queryKey[0] === codexAccountsQueryKey[0] ||
				query.queryKey[0] === platonAccountsQueryKey[0] ||
				query.queryKey[0] === metaAccountsQueryKey[0] ||
				query.queryKey[0] === openRouterAccountsQueryKey[0],
		});
	}, [queryClient, refreshKey]);

	return [
		{
			provider: "codex" as const,
			title: "Codex",
			enabled: codexFavorites.length > 0,
			isLoading: codex.isPending,
			isError: codex.isError,
			entries: favoriteCodexEntries(codex.data ?? [], favorites),
		},
		{
			provider: "platon" as const,
			title: "Platon",
			enabled: platonFavorites.length > 0,
			isLoading: platon.isPending,
			isError: platon.isError,
			entries: favoritePlatonEntries(platon.data ?? [], favorites),
		},
		{
			provider: "meta" as const,
			title: "Meta",
			enabled: metaFavorites.length > 0,
			isLoading: meta.isPending,
			isError: meta.isError,
			entries: favoriteMetaEntries(meta.data ?? [], favorites),
		},
		{
			provider: "openrouter" as const,
			title: "OpenRouter",
			enabled: openRouterFavorites.length > 0,
			isLoading: openRouter.isPending,
			isError: openRouter.isError,
			entries: favoriteOpenRouterEntries(openRouter.data ?? [], favorites),
		},
	];
}
