import { useQuery, useQueryClient } from "@tanstack/react-query";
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
	metaAccountsQueryKey,
	refreshAllMetaAccounts,
	refreshMetaAccount,
	removeMetaAccount,
	startMetaLogin,
} from "@/lib/ipc/meta-accounts";

const META_ACCOUNTS_QUERY_KEY = metaAccountsQueryKey;

function toMessage(error: unknown, fallback: string) {
	if (error instanceof Error && error.message) return error.message;
	if (typeof error === "string" && error.trim()) return error;
	return fallback;
}

/** Loads local Meta accounts and keeps successful readings during failed refreshes. */
export function useMetaAccounts() {
	const queryClient = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const accountsQuery = useQuery({
		queryKey: META_ACCOUNTS_QUERY_KEY,
		queryFn: refreshAllMetaAccounts,
		refetchInterval: quotaRefetchInterval(refreshInterval),
		retry: false,
	});
	const [busyIds, setBusyIds] = useState<Set<string>>(() => new Set());
	const [actionError, setActionError] = useState<string | null>(null);
	const pollingRef = useRef(false);
	const [activeAttempt, setActiveAttempt] = useState<MetaLoginAttempt | null>(
		null,
	);
	const accounts = accountsQuery.data ?? [];

	const updateAccount = useCallback(
		(id: string, update: (account: MetaAccount) => MetaAccount) => {
			queryClient.setQueryData<MetaAccount[]>(
				META_ACCOUNTS_QUERY_KEY,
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
				META_ACCOUNTS_QUERY_KEY,
				(current = []) => [
					...current.filter((item) => item.id !== account.id),
					account,
				],
			);
		},
		[queryClient],
	);

	const refreshOne = useCallback(
		async (accountId: string) => {
			setBusyIds((current) => new Set(current).add(accountId));
			setActionError(null);
			try {
				const nextAccount = await refreshMetaAccount(accountId);
				updateAccount(accountId, (previous) => ({
					...nextAccount,
					usage: nextAccount.usage ?? previous.usage,
					stale: nextAccount.stale,
				}));
				if (!nextAccount.error) {
					toast.success(i18n.t("accounts.meta.metausagerefreshed"));
				}
			} catch (error) {
				const message = toMessage(
					error,
					"Could not refresh this Meta account.",
				);
				updateAccount(accountId, (account) => ({
					...account,
					stale: account.usage !== null,
					error: message,
				}));
			} finally {
				setBusyIds((current) => {
					const next = new Set(current);
					next.delete(accountId);
					return next;
				});
			}
		},
		[updateAccount],
	);

	// Manual entry point: re-runs the canonical query (refresh-all).
	const refreshAll = useCallback(async () => {
		setActionError(null);
		await accountsQuery.refetch();
	}, [accountsQuery.refetch]);

	const addAccount = useCallback(
		async (credential: MetaCredentialInput) => {
			setBusyIds((current) => new Set(current).add("add"));
			setActionError(null);
			try {
				const account = await addMetaAccount(null, credential);
				upsertAccount(account);
				toast.success(i18n.t("accounts.meta.metaaccountadded"));
				return true;
			} catch (error) {
				setActionError(toMessage(error, "Could not add this Meta account."));
				return false;
			} finally {
				setBusyIds((current) => {
					const next = new Set(current);
					next.delete("add");
					return next;
				});
			}
		},
		[upsertAccount],
	);

	const removeAccount = useCallback(
		async (accountId: string) => {
			setBusyIds((current) => new Set(current).add(accountId));
			try {
				await removeMetaAccount(accountId);
				queryClient.setQueryData<MetaAccount[]>(
					META_ACCOUNTS_QUERY_KEY,
					(current = []) =>
						current.filter((account) => account.id !== accountId),
				);
				toast.success(i18n.t("accounts.meta.metaaccountremoved"));
			} catch (error) {
				setActionError(toMessage(error, "Could not remove this Meta account."));
			} finally {
				setBusyIds((current) => {
					const next = new Set(current);
					next.delete(accountId);
					return next;
				});
			}
		},
		[queryClient],
	);

	const beginLogin = useCallback(async () => {
		setBusyIds((current) => new Set(current).add("login"));
		setActionError(null);
		try {
			const attempt = await startMetaLogin();
			setActiveAttempt(attempt);
			return attempt;
		} catch (error) {
			setActionError(toMessage(error, "Could not start Meta sign-in."));
			return null;
		} finally {
			setBusyIds((current) => {
				const next = new Set(current);
				next.delete("login");
				return next;
			});
		}
	}, []);

	const pollLogin = useCallback(async () => {
		if (!activeAttempt || pollingRef.current) return;
		pollingRef.current = true;
		setBusyIds((current) => new Set(current).add("login"));
		setActionError(null);
		try {
			const result = await completeMetaLogin(activeAttempt.attemptId);
			if (result.status === "completed") {
				upsertAccount(result.account);
				setActiveAttempt(null);
				toast.success(i18n.t("accounts.meta.metaaccountadded"));
			} else if (result.status === "failed") {
				setActiveAttempt(null);
				setActionError(result.message);
			}
		} catch (error) {
			setActionError(toMessage(error, "Meta sign-in could not be checked."));
		} finally {
			pollingRef.current = false;
			setBusyIds((current) => {
				const next = new Set(current);
				next.delete("login");
				return next;
			});
		}
	}, [activeAttempt, upsertAccount]);

	const cancelLogin = useCallback(async () => {
		const attempt = activeAttempt;
		setActiveAttempt(null);
		setActionError(null);
		if (attempt) {
			await cancelMetaLogin(attempt.attemptId).catch(() => undefined);
		}
	}, [activeAttempt]);

	const clearActiveAttempt = useCallback(() => {
		setActiveAttempt(null);
	}, []);

	return {
		accounts,
		isLoading: accountsQuery.isLoading,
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
