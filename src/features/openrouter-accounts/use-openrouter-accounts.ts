import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import { i18n } from "@/lib/i18n";
import {
	type OpenRouterAccount,
	openRouterAccountsQueryKey,
	openRouterRefreshError,
	refreshAllOpenRouterAccounts,
	refreshOpenRouterAccount,
	removeOpenRouterAccount,
} from "@/lib/ipc/openrouter-accounts-api";

export function useOpenRouterAccounts(enabled: boolean) {
	const client = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const query = useQuery({
		queryKey: openRouterAccountsQueryKey,
		queryFn: () => refreshAllOpenRouterAccounts(),
		refetchInterval: quotaRefetchInterval(refreshInterval),
		enabled,
		retry: false,
	});
	const [busy, setBusy] = useState(false);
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
	async function refresh(ids: string[]) {
		setBusy(true);
		try {
			for (const id of ids) {
				try {
					const next = await refreshOpenRouterAccount(id, true);
					client.setQueryData<OpenRouterAccount[]>(
						openRouterAccountsQueryKey,
						(current = []) =>
							current.map((entry) => (entry.id === id ? next : entry)),
					);
				} catch (error) {
					client.setQueryData<OpenRouterAccount[]>(
						openRouterAccountsQueryKey,
						(current = []) =>
							current.map((entry) =>
								entry.id === id ? openRouterRefreshError(entry, error) : entry,
							),
					);
				}
			}
		} finally {
			setBusy(false);
		}
	}
	async function disconnect(id: string) {
		setBusy(true);
		try {
			await removeOpenRouterAccount(id);
			await client.cancelQueries({ queryKey: openRouterAccountsQueryKey });
			client.setQueryData<OpenRouterAccount[]>(
				openRouterAccountsQueryKey,
				(current = []) => current.filter((entry) => entry.id !== id),
			);
			toast.success(
				i18n.t("accounts.openrouter.openrouteraccountdisconnected"),
			);
		} catch (error) {
			toast.error(
				error instanceof Error
					? error.message
					: i18n.t("accounts.openrouter.couldnotdisconnecttheaccount"),
			);
		} finally {
			setBusy(false);
		}
	}
	return { accounts, query, busy, save, refresh, disconnect };
}
