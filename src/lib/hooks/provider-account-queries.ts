import { type QueryClient, queryOptions } from "@tanstack/react-query";
import { codexAccountsQueryKey } from "@/lib/ipc/codex-accounts";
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
import type { ProviderAccountsId } from "@/lib/ipc/provider-accounts";

export const providerAccountsQueryKeys = {
	codex: codexAccountsQueryKey,
	platon: platonAccountsQueryKey,
	meta: metaAccountsQueryKey,
	openrouter: openRouterAccountsQueryKey,
} as const satisfies Record<ProviderAccountsId, readonly string[]>;

/** Mutation key of account removals; favorites are not pruned while one runs. */
export function accountRemovalKey(provider: ProviderAccountsId) {
	return ["remove-account", provider] as const;
}

const shared = {
	staleTime: 30_000,
	// Hidden windows do not poll, so re-read as soon as one is shown again.
	refetchOnWindowFocus: true,
	retry: false,
} as const;

// One definition per provider for the page, the sidebar and the tray.
export function platonAccountsQueryOptions(refetchInterval: number | false) {
	return queryOptions({
		...shared,
		queryKey: platonAccountsQueryKey as readonly string[],
		queryFn: () => refreshAllPlatonAccounts(),
		refetchInterval,
	});
}

export function metaAccountsQueryOptions(refetchInterval: number | false) {
	return queryOptions({
		...shared,
		queryKey: metaAccountsQueryKey as readonly string[],
		queryFn: () => refreshAllMetaAccounts(),
		refetchInterval,
	});
}

export function openRouterAccountsQueryOptions(
	refetchInterval: number | false,
) {
	return queryOptions({
		...shared,
		queryKey: openRouterAccountsQueryKey as readonly string[],
		queryFn: () => refreshAllOpenRouterAccounts(),
		refetchInterval,
	});
}

/**
 * Manual refresh: replaces any in-flight automatic read with one that asks the
 * backend to skip its freshness cache. Failures land in the query state.
 */
export async function forceRefreshAccounts<T>(
	queryClient: QueryClient,
	queryKey: readonly string[],
	refresh: () => Promise<T>,
): Promise<void> {
	await queryClient.cancelQueries({ queryKey });
	await queryClient
		.fetchQuery({ queryKey, queryFn: refresh, staleTime: 0, retry: false })
		.catch(() => undefined);
}
