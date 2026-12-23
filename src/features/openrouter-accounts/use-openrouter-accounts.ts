import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { openRouterAccountsQueryOptions } from "@/lib/hooks/provider-account-queries";
import {
	type ProviderAccountsDescriptor,
	useProviderAccounts,
} from "@/lib/hooks/use-provider-accounts";
import { i18n } from "@/lib/i18n";
import {
	addOpenRouterAccount,
	type OpenRouterAccount,
	openRouterAccountsQueryKey,
	openRouterRefreshError,
	refreshAllOpenRouterAccounts,
	refreshOpenRouterAccount,
	removeOpenRouterAccount,
} from "@/lib/ipc/openrouter-accounts-api";

const openRouterDescriptor: ProviderAccountsDescriptor<
	OpenRouterAccount,
	{ name: string; key: string }
> = {
	provider: "openrouter",
	queryKey: openRouterAccountsQueryKey,
	queryOptions: openRouterAccountsQueryOptions,
	refreshAll: (force) => refreshAllOpenRouterAccounts(force),
	refreshOne: (id, force) => refreshOpenRouterAccount(id, force),
	add: ({ name, key }) => addOpenRouterAccount(name, key),
	remove: (id) => removeOpenRouterAccount(id),
	merge: (_previous, next) => next,
	refreshError: openRouterRefreshError,
	onRemoveError: (message) => toast.error(message),
	messages: {
		added: () => i18n.t("accounts.openrouter.openrouteraccountadded"),
		removed: () => i18n.t("accounts.openrouter.openrouteraccountdisconnected"),
		loadFailed: () =>
			i18n.t("accounts.openrouter.couldnotloadopenrouteraccounts"),
		addFailed: () => i18n.t("accounts.openrouter.errors.add"),
		removeFailed: () =>
			i18n.t("accounts.openrouter.couldnotdisconnecttheaccount"),
	},
};

export function useOpenRouterAccounts(enabled: boolean) {
	const client = useQueryClient();
	const { accounts, query, isBusy, upsertAccount, refreshOne, removeAccount } =
		useProviderAccounts(openRouterDescriptor, enabled);

	// Connecting happens in the add dialog, which hands the account over here.
	function save(account: OpenRouterAccount) {
		upsertAccount(account);
		void client.invalidateQueries({ queryKey: openRouterAccountsQueryKey });
	}

	async function refresh(ids: string[]) {
		for (const id of ids) await refreshOne(id);
	}

	return {
		accounts,
		query,
		busy: isBusy,
		save,
		refresh,
		disconnect: removeAccount,
	};
}
