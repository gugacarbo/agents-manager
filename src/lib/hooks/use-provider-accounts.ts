import {
	type UseQueryOptions,
	useMutation,
	useQuery,
	useQueryClient,
} from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { toast } from "sonner";
import { removeFavoriteAccounts } from "./favorite-accounts";
import {
	accountRemovalKey,
	forceRefreshAccounts,
} from "./provider-account-queries";
import { quotaRefetchInterval, useQuotaRefreshInterval } from "./quota-refresh";

export function toErrorMessage(error: unknown, fallback: string) {
	if (error instanceof Error && error.message) return error.message;
	if (typeof error === "string" && error.trim()) return error;
	return fallback;
}

export interface ProviderAccountsDescriptor<
	TAccount extends { id: string; error: string | null },
	TCredential = never,
> {
	provider: "platon" | "meta" | "openrouter";
	queryKey: readonly string[];
	queryOptions: (
		refetchInterval: number | false,
	) => UseQueryOptions<TAccount[], Error, TAccount[], readonly string[]>;
	refreshAll: (force: boolean) => Promise<TAccount[]>;
	refreshOne: (id: string, force: boolean) => Promise<TAccount>;
	/** Omitted when accounts are added outside this hook. */
	add?: {
		run: (credential: TCredential) => Promise<TAccount>;
		added: () => string;
		failed: () => string;
	};
	remove: (id: string) => Promise<void>;
	merge: (previous: TAccount, next: TAccount) => TAccount;
	refreshError: (account: TAccount, error: unknown) => TAccount;
	/** Replaces the default `actionError` for a failed removal. */
	onRemoveError?: (message: string) => void;
	// Functions so each message is translated in the current language.
	messages: {
		/** Omitted when a successful refresh is not announced. */
		refreshed?: () => string;
		removed: () => string;
		loadFailed: () => string;
		removeFailed: () => string;
	};
}

/**
 * Query, busy state, refresh, add and optimistic removal shared by the
 * key-based providers. Sign-in flows stay in each provider's own hook.
 */
export function useProviderAccounts<
	TAccount extends { id: string; error: string | null },
	TCredential,
>(
	descriptor: ProviderAccountsDescriptor<TAccount, TCredential>,
	enabled: boolean,
) {
	const { provider, queryKey, messages } = descriptor;
	const queryClient = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const accountsQuery = useQuery({
		...descriptor.queryOptions(quotaRefetchInterval(refreshInterval)),
		enabled,
	});
	const [busyIds, setBusyIds] = useState<Set<string>>(() => new Set());
	const [actionError, setActionError] = useState<string | null>(null);

	const addBusyId = useCallback((id: string) => {
		setBusyIds((current) => new Set(current).add(id));
	}, []);

	const removeBusyId = useCallback((id: string) => {
		setBusyIds((current) => {
			const next = new Set(current);
			next.delete(id);
			return next;
		});
	}, []);

	const updateAccount = useCallback(
		(id: string, update: (account: TAccount) => TAccount) => {
			queryClient.setQueryData<TAccount[]>(queryKey, (current = []) =>
				current.map((account) =>
					account.id === id ? update(account) : account,
				),
			);
		},
		[queryClient, queryKey],
	);

	const upsertAccount = useCallback(
		(account: TAccount) => {
			queryClient.setQueryData<TAccount[]>(queryKey, (current = []) => [
				...current.filter((item) => item.id !== account.id),
				account,
			]);
		},
		[queryClient, queryKey],
	);

	const { mutateAsync: refreshOneAsync } = useMutation({
		mutationFn: (id: string) => descriptor.refreshOne(id, true),
		onMutate: async (id) => {
			addBusyId(id);
			setActionError(null);
			await queryClient.cancelQueries({ queryKey });
		},
		onSuccess: (next, id) => {
			updateAccount(id, (previous) => descriptor.merge(previous, next));
			// Quota failures stay with their account, without a success toast.
			if (!next.error && messages.refreshed)
				toast.success(messages.refreshed());
		},
		onError: (error, id) => {
			updateAccount(id, (account) => descriptor.refreshError(account, error));
		},
		onSettled: (_data, _error, id) => removeBusyId(id),
	});

	const refreshOne = useCallback(
		async (id: string) => {
			try {
				await refreshOneAsync(id);
			} catch {
				// Error state is attached to the account in onError.
			}
		},
		[refreshOneAsync],
	);

	async function refreshAll() {
		setActionError(null);
		await forceRefreshAccounts(queryClient, queryKey, () =>
			descriptor.refreshAll(true),
		);
	}

	// The credential is in the mutation variables: drop them as soon as it ends.
	const { mutateAsync: addAccountAsync, reset: resetAdd } = useMutation({
		gcTime: 0,
		mutationFn: async (credential: TCredential) => {
			if (!descriptor.add) throw new Error(`${provider} has no add action`);
			return descriptor.add.run(credential);
		},
		onMutate: async () => {
			addBusyId("add");
			setActionError(null);
			await queryClient.cancelQueries({ queryKey });
		},
		onSuccess: (account) => {
			upsertAccount(account);
			if (descriptor.add) toast.success(descriptor.add.added());
		},
		onError: (error) => {
			setActionError(toErrorMessage(error, descriptor.add?.failed() ?? ""));
		},
		onSettled: () => removeBusyId("add"),
	});

	const addAccount = useCallback(
		async (credential: TCredential) => {
			try {
				await addAccountAsync(credential);
				return true;
			} catch {
				return false;
			} finally {
				resetAdd();
			}
		},
		[addAccountAsync, resetAdd],
	);

	const { mutateAsync: removeAccountAsync } = useMutation({
		mutationKey: accountRemovalKey(provider),
		mutationFn: (id: string) => descriptor.remove(id),
		onMutate: async (id) => {
			addBusyId(id);
			setActionError(null);
			await queryClient.cancelQueries({ queryKey });
			const previous = queryClient.getQueryData<TAccount[]>(queryKey);
			queryClient.setQueryData<TAccount[]>(queryKey, (current = []) =>
				current.filter((account) => account.id !== id),
			);
			return { previous };
		},
		onSuccess: (_data, id) => {
			removeFavoriteAccounts([`${provider}:${id}`]);
			toast.success(messages.removed());
		},
		onError: (error, _id, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(queryKey, context.previous);
			}
			const message = toErrorMessage(error, messages.removeFailed());
			(descriptor.onRemoveError ?? setActionError)(message);
		},
		onSettled: (_data, _error, id) => {
			removeBusyId(id);
			void queryClient.invalidateQueries({ queryKey });
		},
	});

	const removeAccount = useCallback(
		async (id: string) => {
			try {
				await removeAccountAsync(id);
			} catch {
				// Error state and rollback are handled in onError.
			}
		},
		[removeAccountAsync],
	);

	return {
		query: accountsQuery,
		accounts: accountsQuery.data ?? [],
		isLoading: accountsQuery.isPending,
		isError: accountsQuery.isError,
		errorMessage: accountsQuery.error
			? toErrorMessage(accountsQuery.error, messages.loadFailed())
			: null,
		actionError,
		setActionError,
		busyIds,
		addBusyId,
		removeBusyId,
		isBusy: busyIds.size > 0,
		retry: accountsQuery.refetch,
		updateAccount,
		upsertAccount,
		addAccount,
		refreshOne,
		refreshAll,
		removeAccount,
	};
}
