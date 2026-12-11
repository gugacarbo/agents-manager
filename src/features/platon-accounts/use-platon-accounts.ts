import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { i18n } from "@/lib/i18n";
import {
	addPlatonAccount,
	getPlatonAccounts,
	type PlatonAccount,
	type PlatonCredentialInput,
	refreshPlatonAccount,
	removePlatonAccount,
	testPlatonRateLimits,
} from "@/lib/ipc/platon-accounts";

const PLATON_ACCOUNTS_QUERY_KEY = ["platon-accounts"] as const;

function toMessage(error: unknown, fallback: string) {
	if (error instanceof Error && error.message) return error.message;
	if (typeof error === "string" && error.trim()) return error;
	return fallback;
}

/** Loads local Platon accounts and keeps successful readings during failed refreshes. */
export function usePlatonAccounts() {
	const queryClient = useQueryClient();
	const accountsQuery = useQuery({
		queryKey: PLATON_ACCOUNTS_QUERY_KEY,
		queryFn: getPlatonAccounts,
		retry: false,
	});
	const [busyIds, setBusyIds] = useState<Set<string>>(() => new Set());
	const [actionError, setActionError] = useState<string | null>(null);
	const [rateTestErrors, setRateTestErrors] = useState<Record<string, string>>(
		{},
	);
	const accounts = accountsQuery.data ?? [];

	const updateAccount = useCallback(
		(id: string, update: (account: PlatonAccount) => PlatonAccount) => {
			queryClient.setQueryData<PlatonAccount[]>(
				PLATON_ACCOUNTS_QUERY_KEY,
				(current = []) =>
					current.map((account) =>
						account.id === id ? update(account) : account,
					),
			);
		},
		[queryClient],
	);

	const refreshOne = useCallback(
		async (accountId: string) => {
			setBusyIds((current) => new Set(current).add(accountId));
			setActionError(null);
			try {
				const nextAccount = await refreshPlatonAccount(accountId);
				updateAccount(accountId, (previous) => ({
					...nextAccount,
					usage: nextAccount.usage ?? previous.usage,
					stale: nextAccount.stale,
				}));
				if (nextAccount.error) {
					// Keep quota failures with their account so other provider cards stay independent.
				} else {
					toast.success(i18n.t("accounts.platon.platonusagerefreshed"));
				}
			} catch (error) {
				const message = toMessage(
					error,
					"Could not refresh this Platon account.",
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

	const refreshAll = useCallback(async () => {
		setActionError(null);
		await Promise.all(accounts.map((account) => refreshOne(account.id)));
	}, [accounts, refreshOne]);
	const initialRefreshStarted = useRef(false);
	useEffect(() => {
		if (!accountsQuery.isSuccess || initialRefreshStarted.current) return;
		initialRefreshStarted.current = true;
		void refreshAll();
	}, [accountsQuery.isSuccess, refreshAll]);

	const addAccount = useCallback(
		async (credential: PlatonCredentialInput) => {
			setBusyIds((current) => new Set(current).add("add"));
			setActionError(null);
			try {
				const account = await addPlatonAccount(null, credential);
				queryClient.setQueryData<PlatonAccount[]>(
					PLATON_ACCOUNTS_QUERY_KEY,
					(current = []) => [
						...current.filter((item) => item.id !== account.id),
						account,
					],
				);
				toast.success(i18n.t("accounts.platon.platonaccountadded"));
				return true;
			} catch (error) {
				setActionError(toMessage(error, "Could not add this Platon account."));
				return false;
			} finally {
				setBusyIds((current) => {
					const next = new Set(current);
					next.delete("add");
					return next;
				});
			}
		},
		[queryClient],
	);

	const removeAccount = useCallback(
		async (accountId: string) => {
			setBusyIds((current) => new Set(current).add(accountId));
			try {
				await removePlatonAccount(accountId);
				queryClient.setQueryData<PlatonAccount[]>(
					PLATON_ACCOUNTS_QUERY_KEY,
					(current = []) =>
						current.filter((account) => account.id !== accountId),
				);
				toast.success(i18n.t("accounts.platon.platonaccountremoved"));
			} catch (error) {
				setActionError(
					toMessage(error, "Could not remove this Platon account."),
				);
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

	const testRateLimits = useCallback(
		async (accountId: string) => {
			setBusyIds((current) => new Set(current).add(`test:${accountId}`));
			setRateTestErrors((current) => ({ ...current, [accountId]: "" }));
			try {
				const rateLimits = await testPlatonRateLimits(accountId);
				updateAccount(accountId, (account) => ({ ...account, rateLimits }));
				toast.success(i18n.t("accounts.platon.ratelimitschecked"));
			} catch (error) {
				const message = toMessage(error, "Could not test rate limits.");
				setRateTestErrors((current) => ({ ...current, [accountId]: message }));
			} finally {
				setBusyIds((current) => {
					const next = new Set(current);
					next.delete(`test:${accountId}`);
					return next;
				});
			}
		},
		[updateAccount],
	);

	return {
		accounts,
		isLoading: accountsQuery.isLoading,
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
