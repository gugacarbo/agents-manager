import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useCallback, useState } from "react";
import { toast } from "sonner";
import { platonAccountsQueryOptions } from "@/lib/hooks/provider-account-queries";
import {
	type ProviderAccountsDescriptor,
	toErrorMessage,
	useProviderAccounts,
} from "@/lib/hooks/use-provider-accounts";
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

const platonDescriptor: ProviderAccountsDescriptor<
	PlatonAccount,
	PlatonCredentialInput
> = {
	provider: "platon",
	queryKey: platonAccountsQueryKey,
	queryOptions: platonAccountsQueryOptions,
	refreshAll: (force) => refreshAllPlatonAccounts(force),
	refreshOne: (id, force) => refreshPlatonAccount(id, force),
	add: {
		run: (credential) => addPlatonAccount(null, credential),
		added: () => i18n.t("accounts.platon.platonaccountadded"),
		failed: () => i18n.t("accounts.platon.errors.add"),
	},
	remove: (id) => removePlatonAccount(id),
	merge: mergePlatonRefresh,
	refreshError: (account, error) =>
		platonRefreshError(
			account,
			i18n.t("accounts.platon.errors.refresh"),
			error,
		),
	messages: {
		refreshed: () => i18n.t("accounts.platon.platonusagerefreshed"),
		removed: () => i18n.t("accounts.platon.platonaccountremoved"),
		loadFailed: () => i18n.t("accounts.platon.errors.load"),
		removeFailed: () => i18n.t("accounts.platon.errors.remove"),
	},
};

/** Loads local Platon accounts and keeps successful readings during failed refreshes. */
export function usePlatonAccounts(enabled = true) {
	const queryClient = useQueryClient();
	const base = useProviderAccounts(platonDescriptor, enabled);
	const { addBusyId, removeBusyId, updateAccount } = base;
	const [rateTestErrors, setRateTestErrors] = useState<Record<string, string>>(
		{},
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
			const message = toErrorMessage(
				error,
				i18n.t("accounts.platon.errors.testRateLimits"),
			);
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

	return { ...base, rateTestErrors, testRateLimits };
}
