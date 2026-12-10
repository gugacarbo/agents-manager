import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import {
	getCodexAccounts,
	refreshCodexAccountQuotas,
} from "@/lib/ipc/codex-accounts";
import { getMetaAccounts, refreshMetaAccount } from "@/lib/ipc/meta-accounts";
import {
	getOpenRouterAccounts,
	refreshOpenRouterAccount,
} from "@/lib/ipc/openrouter-accounts-api";
import {
	getPlatonAccounts,
	refreshPlatonAccount,
} from "@/lib/ipc/platon-accounts";
import {
	favoriteCodexEntries,
	favoriteMetaEntries,
	favoriteOpenRouterEntries,
	favoritePlatonEntries,
} from "./favorite-tray-accounts-utils";

/** Fetches and refreshes favorite Codex, Platon, Meta, and OpenRouter accounts for the tray popover. */
export function useFavoriteTrayAccounts(
	favorites: string[],
	refreshKey: number,
) {
	const codexFavorites = favorites.filter((id) => id.startsWith("codex:"));
	const platonFavorites = favorites.filter((id) => id.startsWith("platon:"));
	const metaFavorites = favorites.filter((id) => id.startsWith("meta:"));
	const openRouterFavorites = favorites.filter((id) =>
		id.startsWith("openrouter:"),
	);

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

	const meta = useQuery({
		queryKey: ["sidebar-meta-favorites", metaFavorites],
		enabled: metaFavorites.length > 0,
		queryFn: async () => {
			const accounts = (await getMetaAccounts()).filter((account) =>
				metaFavorites.includes(`meta:${account.id}`),
			);
			return Promise.all(
				accounts.map(async (account) => {
					try {
						return await refreshMetaAccount(account.id);
					} catch {
						return { ...account, stale: true };
					}
				}),
			);
		},
		refetchInterval: 300000,
		retry: false,
	});

	const openRouter = useQuery({
		queryKey: ["sidebar-openrouter-favorites", openRouterFavorites],
		enabled: openRouterFavorites.length > 0,
		queryFn: async () => {
			const accounts = (await getOpenRouterAccounts()).filter((account) =>
				openRouterFavorites.includes(`openrouter:${account.id}`),
			);
			return Promise.all(
				accounts.map(async (account) => {
					try {
						return await refreshOpenRouterAccount(account.id);
					} catch {
						return { ...account, error: account.error ?? "Refresh failed" };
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
			...(metaFavorites.length > 0 ? [meta.refetch()] : []),
			...(openRouterFavorites.length > 0 ? [openRouter.refetch()] : []),
		];
		void Promise.all(refreshes);
	}, [
		codex.refetch,
		codexFavorites.length,
		meta.refetch,
		metaFavorites.length,
		openRouter.refetch,
		openRouterFavorites.length,
		platon.refetch,
		platonFavorites.length,
		refreshKey,
	]);

	return [
		{
			provider: "codex" as const,
			title: "Codex",
			enabled: codexFavorites.length > 0,
			isLoading: codex.isPending,
			entries: favoriteCodexEntries(codex.data ?? [], favorites),
		},
		{
			provider: "platon" as const,
			title: "Platon",
			enabled: platonFavorites.length > 0,
			isLoading: platon.isPending,
			entries: favoritePlatonEntries(platon.data ?? [], favorites),
		},
		{
			provider: "meta" as const,
			title: "Meta",
			enabled: metaFavorites.length > 0,
			isLoading: meta.isPending,
			entries: favoriteMetaEntries(meta.data ?? [], favorites),
		},
		{
			provider: "openrouter" as const,
			title: "OpenRouter",
			enabled: openRouterFavorites.length > 0,
			isLoading: openRouter.isPending,
			entries: favoriteOpenRouterEntries(openRouter.data ?? [], favorites),
		},
	];
}
