import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef, useState } from "react";
import { toast } from "sonner";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import { i18n } from "@/lib/i18n";
import {
	addMetaAccount,
	cancelMetaLogin,
	completeMetaLogin,
	type MetaAccount,
	type MetaCredentialInput,
	type MetaLoginAttempt,
	mergeMetaRefresh,
	metaAccountsQueryKey,
	metaRefreshError,
	refreshAllMetaAccounts,
	refreshMetaAccount,
	removeMetaAccount,
	startMetaLogin,
} from "@/lib/ipc/meta-accounts";

function toMessage(error: unknown, fallback: string) {
	if (error instanceof Error && error.message) return error.message;
	if (typeof error === "string" && error.trim()) return error;
	return fallback;
}

/** Loads local Meta accounts and keeps successful readings during failed refreshes. */
export function useMetaAccounts(enabled = true) {
	const queryClient = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const accountsQuery = useQuery({
		queryKey: metaAccountsQueryKey,
		queryFn: () => refreshAllMetaAccounts(),
		enabled,
		staleTime: 30_000,
		refetchInterval: quotaRefetchInterval(refreshInterval),
		retry: false,
	});
	const [busyIds, setBusyIds] = useState<Set<string>>(() => new Set());
	const [actionError, setActionError] = useState<string | null>(null);
	const pollingRef = useRef(false);
	const activeAttemptIdRef = useRef<string | null>(null);
	const [activeAttempt, setActiveAttempt] = useState<MetaLoginAttempt | null>(
		null,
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
		(id: string, update: (account: MetaAccount) => MetaAccount) => {
			queryClient.setQueryData<MetaAccount[]>(
				metaAccountsQueryKey,
				(current = []) =>
					current.map((account) =>
						account.id === id ? update(account) : account,
					),
			);
		},
		[queryClient],
	);

	const upsertAccount = useCallback(
		(account: MetaAccount) => {
			queryClient.setQueryData<MetaAccount[]>(
				metaAccountsQueryKey,
				(current = []) => [
					...current.filter((item) => item.id !== account.id),
					account,
				],
			);
		},
		[queryClient],
	);

	const { mutateAsync: refreshOneAsync } = useMutation({
		mutationFn: (accountId: string) => refreshMetaAccount(accountId, true),
		onMutate: async (accountId) => {
			addBusyId(accountId);
			setActionError(null);
			await queryClient.cancelQueries({ queryKey: metaAccountsQueryKey });
		},
		onSuccess: (nextAccount, accountId) => {
			updateAccount(accountId, (previous) =>
				mergeMetaRefresh(previous, nextAccount),
			);
			if (!nextAccount.error) {
				toast.success(i18n.t("accounts.meta.metausagerefreshed"));
			}
		},
		onError: (error, accountId) => {
			updateAccount(accountId, (account) =>
				metaRefreshError(
					account,
					"Could not refresh this Meta account.",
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
		mutationFn: (credential: MetaCredentialInput) =>
			addMetaAccount(null, credential),
		onMutate: async () => {
			addBusyId("add");
			setActionError(null);
			await queryClient.cancelQueries({ queryKey: metaAccountsQueryKey });
		},
		onSuccess: (account) => {
			upsertAccount(account);
			toast.success(i18n.t("accounts.meta.metaaccountadded"));
		},
		onError: (error) => {
			setActionError(toMessage(error, "Could not add this Meta account."));
		},
		onSettled: () => {
			removeBusyId("add");
		},
	});

	const addAccount = useCallback(
		async (credential: MetaCredentialInput) => {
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
		mutationFn: (accountId: string) => removeMetaAccount(accountId),
		onMutate: async (accountId) => {
			addBusyId(accountId);
			setActionError(null);
			await queryClient.cancelQueries({ queryKey: metaAccountsQueryKey });
			const previous =
				queryClient.getQueryData<MetaAccount[]>(metaAccountsQueryKey);
			queryClient.setQueryData<MetaAccount[]>(
				metaAccountsQueryKey,
				(current = []) => current.filter((account) => account.id !== accountId),
			);
			return { previous };
		},
		onSuccess: () => {
			toast.success(i18n.t("accounts.meta.metaaccountremoved"));
		},
		onError: (error, _accountId, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(metaAccountsQueryKey, context.previous);
			}
			setActionError(toMessage(error, "Could not remove this Meta account."));
		},
		onSettled: (_data, _error, accountId) => {
			removeBusyId(accountId);
			void queryClient.invalidateQueries({ queryKey: metaAccountsQueryKey });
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

	const { mutateAsync: beginLoginAsync } = useMutation({
		mutationFn: () => startMetaLogin(),
		onMutate: () => {
			addBusyId("login");
			setActionError(null);
		},
		onSuccess: (attempt) => {
			activeAttemptIdRef.current = attempt.attemptId;
			setActiveAttempt(attempt);
		},
		onError: (error) => {
			setActionError(toMessage(error, "Could not start Meta sign-in."));
		},
		onSettled: () => {
			removeBusyId("login");
		},
	});

	const beginLogin = useCallback(async () => {
		try {
			return await beginLoginAsync();
		} catch {
			return null;
		}
	}, [beginLoginAsync]);

	const { mutateAsync: pollLoginAsync } = useMutation({
		mutationFn: (attemptId: string) => completeMetaLogin(attemptId),
		onMutate: async () => {
			addBusyId("login");
			setActionError(null);
			await queryClient.cancelQueries({ queryKey: metaAccountsQueryKey });
		},
		onSuccess: (result, attemptId) => {
			if (activeAttemptIdRef.current !== attemptId) return;
			if (result.status === "completed") {
				activeAttemptIdRef.current = null;
				upsertAccount(result.account);
				setActiveAttempt(null);
				toast.success(i18n.t("accounts.meta.metaaccountadded"));
			} else if (result.status === "failed") {
				activeAttemptIdRef.current = null;
				setActiveAttempt(null);
				setActionError(result.message);
			}
		},
		onError: (error, attemptId) => {
			if (activeAttemptIdRef.current !== attemptId) return;
			setActionError(toMessage(error, "Meta sign-in could not be checked."));
		},
		onSettled: () => {
			removeBusyId("login");
		},
	});

	const pollLogin = useCallback(async () => {
		if (
			!activeAttempt ||
			pollingRef.current ||
			activeAttemptIdRef.current !== activeAttempt.attemptId
		) {
			return;
		}
		pollingRef.current = true;
		try {
			await pollLoginAsync(activeAttempt.attemptId);
		} catch {
			// Error state is handled in onError.
		} finally {
			pollingRef.current = false;
		}
	}, [activeAttempt, pollLoginAsync]);

	const { mutateAsync: cancelLoginAsync } = useMutation({
		mutationFn: (attemptId: string) => cancelMetaLogin(attemptId),
	});

	const cancelLogin = useCallback(async () => {
		const attempt = activeAttempt;
		activeAttemptIdRef.current = null;
		setActiveAttempt(null);
		setActionError(null);
		if (attempt) {
			await cancelLoginAsync(attempt.attemptId).catch(() => undefined);
		}
	}, [activeAttempt, cancelLoginAsync]);

	const clearActiveAttempt = useCallback(() => {
		activeAttemptIdRef.current = null;
		setActiveAttempt(null);
	}, []);

	return {
		accounts,
		isLoading: accountsQuery.isPending,
		isError: accountsQuery.isError,
		errorMessage: accountsQuery.error
			? toMessage(accountsQuery.error, "Could not load Meta accounts.")
			: null,
		actionError,
		busyIds,
		isBusy: busyIds.size > 0,
		retry: accountsQuery.refetch,
		activeAttempt,
		addAccount,
		refreshOne,
		refreshAll,
		removeAccount,
		beginLogin,
		pollLogin,
		cancelLogin,
		clearActiveAttempt,
	};
}
