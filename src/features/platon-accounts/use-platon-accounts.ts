import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { toast } from "sonner";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import { i18n } from "@/lib/i18n";
import {
	addPlatonAccount,
	mergePlatonRefresh,
	type PlatonAccount,
	type PlatonCredentialInput,
	platonAccountsQueryKey,
	platonRefreshError,
	refreshAllPlatonAccounts,
	refreshPlatonAccount,
	removePlatonAccount,
	testPlatonRateLimits,
} from "@/lib/ipc/platon-accounts";

function toMessage(error: unknown, fallback: string) {
	if (error instanceof Error && error.message) return error.message;
	if (typeof error === "string" && error.trim()) return error;
	return fallback;
}

/** Loads local Platon accounts and keeps successful readings during failed refreshes. */
export function usePlatonAccounts(enabled = true) {
	const queryClient = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const accountsQuery = useQuery({
		queryKey: platonAccountsQueryKey,
		queryFn: () => refreshAllPlatonAccounts(),
		enabled,
		staleTime: 30_000,
		refetchInterval: quotaRefetchInterval(refreshInterval),
		retry: false,
	});
	const [busyIds, setBusyIds] = useState<Set<string>>(() => new Set());
	const [actionError, setActionError] = useState<string | null>(null);
	const [rateTestErrors, setRateTestErrors] = useState<Record<string, string>>(
		{},
	);
	const accounts = accountsQuery.data ?? [];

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
		(id: string, update: (account: PlatonAccount) => PlatonAccount) => {
			queryClient.setQueryData<PlatonAccount[]>(
				platonAccountsQueryKey,
				(current = []) =>
					current.map((account) =>
						account.id === id ? update(account) : account,
					),
			);
		},
		[queryClient],
	);

	const { mutateAsync: refreshOneAsync } = useMutation({
		mutationFn: (accountId: string) => refreshPlatonAccount(accountId, true),
		onMutate: async (accountId) => {
			addBusyId(accountId);
			setActionError(null);
			await queryClient.cancelQueries({ queryKey: platonAccountsQueryKey });
		},
		onSuccess: (nextAccount, accountId) => {
			updateAccount(accountId, (previous) =>
				mergePlatonRefresh(previous, nextAccount),
			);
			if (nextAccount.error) {
				// Keep quota failures with their account so other provider cards stay independent.
			} else {
				toast.success(i18n.t("accounts.platon.platonusagerefreshed"));
			}
		},
		onError: (error, accountId) => {
			updateAccount(accountId, (account) =>
				platonRefreshError(
					account,
					"Could not refresh this Platon account.",
					error,
				),
			);
		},
		onSettled: (_data, _error, accountId) => {
			removeBusyId(accountId);
		},
	});

	const refreshOne = useCallback(
		async (accountId: string) => {
			try {
				await refreshOneAsync(accountId);
			} catch {
				// Error state is attached to the account in onError.
			}
		},
		[refreshOneAsync],
	);

	// Manual entry point: re-runs the canonical query (refresh-all).
	const { refetch } = accountsQuery;
	const refreshAll = useCallback(async () => {
		setActionError(null);
		await refetch();
	}, [refetch]);

	const { mutateAsync: addAccountAsync } = useMutation({
		mutationFn: (credential: PlatonCredentialInput) =>
			addPlatonAccount(null, credential),
		onMutate: async () => {
			addBusyId("add");
			setActionError(null);
			await queryClient.cancelQueries({ queryKey: platonAccountsQueryKey });
		},
		onSuccess: (account) => {
			queryClient.setQueryData<PlatonAccount[]>(
				platonAccountsQueryKey,
				(current = []) => [
					...current.filter((item) => item.id !== account.id),
					account,
				],
			);
			toast.success(i18n.t("accounts.platon.platonaccountadded"));
		},
		onError: (error) => {
			setActionError(toMessage(error, "Could not add this Platon account."));
		},
		onSettled: () => {
			removeBusyId("add");
		},
	});

	const addAccount = useCallback(
		async (credential: PlatonCredentialInput) => {
			try {
				await addAccountAsync(credential);
				return true;
			} catch {
				return false;
			}
		},
		[addAccountAsync],
	);

	const { mutateAsync: removeAccountAsync } = useMutation({
		mutationFn: (accountId: string) => removePlatonAccount(accountId),
		onMutate: async (accountId) => {
			addBusyId(accountId);
			setActionError(null);
			await queryClient.cancelQueries({ queryKey: platonAccountsQueryKey });
			const previous = queryClient.getQueryData<PlatonAccount[]>(
				platonAccountsQueryKey,
			);
			queryClient.setQueryData<PlatonAccount[]>(
				platonAccountsQueryKey,
				(current = []) => current.filter((account) => account.id !== accountId),
			);
			return { previous };
		},
		onSuccess: () => {
			toast.success(i18n.t("accounts.platon.platonaccountremoved"));
		},
		onError: (error, _accountId, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(platonAccountsQueryKey, context.previous);
			}
			setActionError(toMessage(error, "Could not remove this Platon account."));
		},
		onSettled: (_data, _error, accountId) => {
			removeBusyId(accountId);
			void queryClient.invalidateQueries({ queryKey: platonAccountsQueryKey });
		},
	});

	const removeAccount = useCallback(
		async (accountId: string) => {
			try {
				await removeAccountAsync(accountId);
			} catch {
				// Error state and rollback are handled in onError.
			}
		},
		[removeAccountAsync],
	);

	const { mutateAsync: testRateLimitsAsync } = useMutation({
		mutationFn: (accountId: string) => testPlatonRateLimits(accountId),
		onMutate: async (accountId) => {
			addBusyId(`test:${accountId}`);
			setRateTestErrors((current) => ({ ...current, [accountId]: "" }));
			await queryClient.cancelQueries({ queryKey: platonAccountsQueryKey });
		},
		onSuccess: (rateLimits, accountId) => {
			updateAccount(accountId, (account) => ({ ...account, rateLimits }));
			if (rateLimits.inferenceAttempted && rateLimits.inferenceSucceeded) {
				toast.success(i18n.t("accounts.platon.ratelimitschecked"));
			} else if (!rateLimits.inferenceAttempted) {
				setRateTestErrors((current) => ({
					...current,
					[accountId]: i18n.t("accounts.platon.unavailableuntilyouruna"),
				}));
			}
		},
		onError: (error, accountId) => {
			const message = toMessage(error, "Could not test rate limits.");
			setRateTestErrors((current) => ({ ...current, [accountId]: message }));
		},
		onSettled: (_data, _error, accountId) => {
			removeBusyId(`test:${accountId}`);
		},
	});

	const testRateLimits = useCallback(
		async (accountId: string) => {
			try {
				await testRateLimitsAsync(accountId);
			} catch {
				// Error state is stored in rateTestErrors by onError.
			}
		},
		[testRateLimitsAsync],
	);

	return {
		accounts,
		isLoading: accountsQuery.isPending,
		isError: accountsQuery.isError,
		errorMessage: accountsQuery.error
			? toMessage(accountsQuery.error, "Could not load Platon accounts.")
			: null,
		actionError,
		busyIds,
		isBusy: busyIds.size > 0,
		retry: accountsQuery.refetch,
		rateTestErrors,
		addAccount,
		refreshOne,
		refreshAll,
		removeAccount,
		testRateLimits,
	};
}
