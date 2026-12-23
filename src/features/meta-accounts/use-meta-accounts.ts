import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { metaAccountsQueryOptions } from "@/lib/hooks/provider-account-queries";
import {
	type ProviderAccountsDescriptor,
	toErrorMessage,
	useProviderAccounts,
} from "@/lib/hooks/use-provider-accounts";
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

const metaDescriptor: ProviderAccountsDescriptor<
	MetaAccount,
	MetaCredentialInput
> = {
	provider: "meta",
	queryKey: metaAccountsQueryKey,
	queryOptions: metaAccountsQueryOptions,
	refreshAll: (force) => refreshAllMetaAccounts(force),
	refreshOne: (id, force) => refreshMetaAccount(id, force),
	add: {
		run: (credential) => addMetaAccount(null, credential),
		added: () => i18n.t("accounts.meta.metaaccountadded"),
		failed: () => i18n.t("accounts.meta.errors.add"),
	},
	remove: (id) => removeMetaAccount(id),
	merge: mergeMetaRefresh,
	refreshError: (account, error) =>
		metaRefreshError(account, i18n.t("accounts.meta.errors.refresh"), error),
	messages: {
		refreshed: () => i18n.t("accounts.meta.metausagerefreshed"),
		removed: () => i18n.t("accounts.meta.metaaccountremoved"),
		loadFailed: () => i18n.t("accounts.meta.errors.load"),
		removeFailed: () => i18n.t("accounts.meta.errors.remove"),
	},
};

/** Loads local Meta accounts and coordinates the subscription sign-in. */
export function useMetaAccounts(enabled = true) {
	const queryClient = useQueryClient();
	const base = useProviderAccounts(metaDescriptor, enabled);
	const { addBusyId, removeBusyId, setActionError, upsertAccount } = base;
	const pollingRef = useRef(false);
	const mountedRef = useRef(false);
	const activeAttemptIdRef = useRef<string | null>(null);
	const [activeAttempt, setActiveAttempt] = useState<MetaLoginAttempt | null>(
		null,
	);

	// Leaving the page abandons the sign-in, so stop it in the backend too.
	useEffect(() => {
		mountedRef.current = true;
		return () => {
			mountedRef.current = false;
			const attemptId = activeAttemptIdRef.current;
			activeAttemptIdRef.current = null;
			if (attemptId) void cancelMetaLogin(attemptId).catch(() => undefined);
		};
	}, []);

	const { mutateAsync: beginLoginAsync } = useMutation({
		mutationFn: () => startMetaLogin(),
		onMutate: () => {
			addBusyId("login");
			setActionError(null);
		},
		onSuccess: (attempt) => {
			if (!mountedRef.current) {
				void cancelMetaLogin(attempt.attemptId).catch(() => undefined);
				return;
			}
			activeAttemptIdRef.current = attempt.attemptId;
			setActiveAttempt(attempt);
		},
		onError: (error) => {
			setActionError(
				toErrorMessage(error, i18n.t("accounts.meta.errors.startSignIn")),
			);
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
		// Polls every few seconds: keep the shown error and the accounts read.
		onMutate: () => addBusyId("login"),
		onSuccess: async (result, attemptId) => {
			if (activeAttemptIdRef.current !== attemptId) return;
			if (result.status === "completed") {
				activeAttemptIdRef.current = null;
				await queryClient.cancelQueries({ queryKey: metaAccountsQueryKey });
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
			setActionError(
				toErrorMessage(error, i18n.t("accounts.meta.errors.checkSignIn")),
			);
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
	}, [activeAttempt, cancelLoginAsync, setActionError]);

	const clearActiveAttempt = useCallback(() => {
		activeAttemptIdRef.current = null;
		setActiveAttempt(null);
	}, []);

	return {
		...base,
		activeAttempt,
		beginLogin,
		pollLogin,
		cancelLogin,
		clearActiveAttempt,
	};
}
