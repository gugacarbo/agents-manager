import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { removeFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import {
	accountRemovalKey,
	openRouterAccountsQueryOptions,
} from "@/lib/hooks/provider-account-queries";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import { i18n } from "@/lib/i18n";
import {
	type OpenRouterAccount,
	openRouterAccountsQueryKey,
	openRouterRefreshError,
	refreshOpenRouterAccount,
	removeOpenRouterAccount,
} from "@/lib/ipc/openrouter-accounts-api";

export function useOpenRouterAccounts(enabled: boolean) {
	const client = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const query = useQuery({
		...openRouterAccountsQueryOptions(quotaRefetchInterval(refreshInterval)),
		enabled,
	});
	const accounts = query.data ?? [];

	function save(account: OpenRouterAccount) {
		client.setQueryData<OpenRouterAccount[]>(
			openRouterAccountsQueryKey,
			(current = []) => {
				if (!current.some((entry) => entry.id === account.id))
					return [...current, account];
				return current.map((entry) =>
					entry.id === account.id ? account : entry,
				);
			},
		);
		void client.invalidateQueries({ queryKey: openRouterAccountsQueryKey });
	}

	const refreshMutation = useMutation({
		mutationFn: async (ids: string[]) => {
			const updates: Array<{
				id: string;
				next?: OpenRouterAccount;
				error?: unknown;
			}> = [];
			for (const id of ids) {
				try {
					updates.push({
						id,
						next: await refreshOpenRouterAccount(id, true),
					});
				} catch (error) {
					updates.push({ id, error });
				}
			}
			return updates;
		},
		onMutate: async () => {
			await client.cancelQueries({ queryKey: openRouterAccountsQueryKey });
		},
		onSuccess: (updates) => {
			client.setQueryData<OpenRouterAccount[]>(
				openRouterAccountsQueryKey,
				(current = []) =>
					current.map((entry) => {
						const match = updates.find((item) => item.id === entry.id);
						if (!match) return entry;
						return match.next ?? openRouterRefreshError(entry, match.error);
					}),
			);
		},
	});

	const disconnectMutation = useMutation({
		mutationKey: accountRemovalKey("openrouter"),
		mutationFn: (id: string) => removeOpenRouterAccount(id),
		onMutate: async (id) => {
			await client.cancelQueries({ queryKey: openRouterAccountsQueryKey });
			const previous = client.getQueryData<OpenRouterAccount[]>(
				openRouterAccountsQueryKey,
			);
			client.setQueryData<OpenRouterAccount[]>(
				openRouterAccountsQueryKey,
				(current = []) => current.filter((entry) => entry.id !== id),
			);
			return { previous };
		},
		onSuccess: (_data, id) => {
			removeFavoriteAccounts([`openrouter:${id}`]);
			toast.success(
				i18n.t("accounts.openrouter.openrouteraccountdisconnected"),
			);
		},
		onError: (error, _id, context) => {
			if (context?.previous !== undefined) {
				client.setQueryData(openRouterAccountsQueryKey, context.previous);
			}
			toast.error(
				error instanceof Error
					? error.message
					: i18n.t("accounts.openrouter.couldnotdisconnecttheaccount"),
			);
		},
		onSettled: () => {
			void client.invalidateQueries({ queryKey: openRouterAccountsQueryKey });
		},
	});

	async function refresh(ids: string[]) {
		try {
			await refreshMutation.mutateAsync(ids);
		} catch {
			// Per-account errors are captured inside mutationFn and stored on each account.
		}
	}

	async function disconnect(id: string) {
		try {
			await disconnectMutation.mutateAsync(id);
		} catch {
			// Error toast and rollback are handled in onError.
		}
	}

	const busy = refreshMutation.isPending || disconnectMutation.isPending;

	return { accounts, query, busy, save, refresh, disconnect };
}
