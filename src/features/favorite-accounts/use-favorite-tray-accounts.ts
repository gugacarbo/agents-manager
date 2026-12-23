import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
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
		if (hasCodex)
			void forceRefreshAccounts(queryClient, codexAccountsQueryKey, () =>
				refreshAllCodexAccountQuotas(true),
			);
		if (hasPlaton)
			void forceRefreshAccounts(queryClient, platonAccountsQueryKey, () =>
				refreshAllPlatonAccounts(true),
			);
		if (hasMeta)
			void forceRefreshAccounts(queryClient, metaAccountsQueryKey, () =>
				refreshAllMetaAccounts(true),
			);
		if (hasOpenRouter)
			void forceRefreshAccounts(queryClient, openRouterAccountsQueryKey, () =>
				refreshAllOpenRouterAccounts(true),
			);
	}, [queryClient, refreshKey, hasCodex, hasPlaton, hasMeta, hasOpenRouter]);

	return [
		{
			provider: "codex" as const,
			title: "Codex",
			enabled: hasCodex,
			isLoading: codex.isPending,
			isError: codex.isError,
			entries: favoriteCodexEntries(codex.data ?? [], favorites),
		},
		{
			provider: "platon" as const,
			title: "Platon",
			enabled: hasPlaton,
			isLoading: platon.isPending,
			isError: platon.isError,
			entries: favoritePlatonEntries(platon.data ?? [], favorites),
		},
		{
			provider: "meta" as const,
			title: "Meta",
			enabled: hasMeta,
			isLoading: meta.isPending,
			isError: meta.isError,
			entries: favoriteMetaEntries(meta.data ?? [], favorites),
		},
		{
			provider: "openrouter" as const,
			title: "OpenRouter",
			enabled: hasOpenRouter,
			isLoading: openRouter.isPending,
			isError: openRouter.isError,
			entries: favoriteOpenRouterEntries(openRouter.data ?? [], favorites),
		},
	];
}
