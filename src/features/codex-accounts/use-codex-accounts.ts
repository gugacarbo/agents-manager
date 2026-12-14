import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import {
	type CodexAccountView,
	type CodexIdentity,
	cancelCodexLogin,
	codexAccountsQueryKey,
	completeCodexLogin,
	getCodexAccounts,
	refreshAllCodexAccountQuotas,
	refreshCodexAccountQuotas,
	startCodexLogin,
} from "@/lib/ipc/codex-accounts";

export type CodexPendingAction =
	| { kind: "add" }
	| { kind: "reconnect"; accountId: string }
	| { kind: "refresh-all" }
	| { kind: "refresh"; accountId: string };

interface LoginAttemptState {
	attemptId: string;
	reconnectAccountId: string | null;
}

interface LoginConfirmationState extends LoginAttemptState {
	candidate: CodexIdentity;
}

function errorMessage(error: unknown, fallback: string): string {
	if (error instanceof Error && error.message) return error.message;
	if (typeof error === "string" && error.trim()) return error;
	return fallback;
}

// Module-level (not per-hook) background roster refresh promise: it
// survives remounts, so unmounting and remounting the page while a
// refresh is in flight shares the same promise instead of spawning a
// second IPC. Cleared when the refresh settles.
let backgroundRosterRefresh: Promise<void> | null = null;

function cancelSilently(attemptId: string): void {
	try {
		void Promise.resolve(cancelCodexLogin(attemptId)).catch(() => undefined);
	} catch {
		// Cleanup must not interrupt navigation or unmounting.
	}
}

/** Loads saved Codex accounts and coordinates login, refresh, and reconnect actions. */
export function useCodexAccounts(enabled = true) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const refreshInterval = useQuotaRefreshInterval();
	const query = { queryKey: codexAccountsQueryKey };
	const accountsQuery = useQuery({
		...query,
		// Open with the persisted snapshot (instant disk read). The slow
		// sequential per-account refresh runs once in the background (see
		// below) instead of blocking the screen or racing every refetch.
		queryFn: getCodexAccounts,
		enabled,
		refetchInterval: quotaRefetchInterval(refreshInterval),
		refetchOnWindowFocus: true,
		retry: false,
	});

	// Single guarded background roster refresh, promoted to module scope:
	// concurrent triggers (mount, remount, focus-driven refetches while it
	// runs) share the same in-flight promise instead of spawning untracked
	// refreshes whose setQueryData writes race each other and explicit
	// mutations. On completion the query is invalidated, so TanStack
	// re-reads the persisted roster through the normal fetch path.
	const startBackgroundRefresh = useCallback(() => {
		if (backgroundRosterRefresh) return backgroundRosterRefresh;
		const task = refreshAllCodexAccountQuotas()
			.then(() =>
				queryClient.invalidateQueries({
					queryKey: codexAccountsQueryKey,
				}),
			)
			.catch(() => undefined);
		backgroundRosterRefresh = task;
		void task.then(() => {
			if (backgroundRosterRefresh === task) {
				backgroundRosterRefresh = null;
			}
		});
		return task;
	}, [queryClient]);

	useEffect(() => {
		if (enabled) void startBackgroundRefresh();
	}, [enabled, startBackgroundRefresh]);
	const [pendingAction, setPendingAction] = useState<CodexPendingAction | null>(
		null,
	);
	const [actionError, setActionError] = useState<string | null>(null);
	const [loginAttempt, setLoginAttempt] = useState<LoginAttemptState | null>(
		null,
	);
	const [loginConfirmation, setLoginConfirmation] =
		useState<LoginConfirmationState | null>(null);
	const [isConfirmingIdentity, setIsConfirmingIdentity] = useState(false);
	const polling = useRef(false);
	const activeLoginAttemptId = useRef<string | null>(null);
	const mounted = useRef(false);
	const busy = pendingAction !== null;

	useEffect(() => {
		mounted.current = true;
		return () => {
			mounted.current = false;
			const attemptId = activeLoginAttemptId.current;
			activeLoginAttemptId.current = null;
			if (attemptId) cancelSilently(attemptId);
		};
	}, []);

	const writeAccounts = useCallback(
		(next: CodexAccountView[]) => {
			queryClient.setQueryData<CodexAccountView[]>(codexAccountsQueryKey, next);
		},
		[queryClient],
	);

	const refreshAllMutation = useMutation({
		mutationFn: () => refreshAllCodexAccountQuotas(true),
		onMutate: () => {
			setActionError(null);
			setPendingAction({ kind: "refresh-all" });
		},
		onSuccess: writeAccounts,
		onError: (error) =>
			setActionError(
				errorMessage(error, t("accounts.codex.errors.refreshAll")),
			),
		onSettled: () => setPendingAction(null),
	});
	const refreshAll = refreshAllMutation.mutate;

	const refreshOneMutation = useMutation({
		mutationFn: (accountId: string) =>
			refreshCodexAccountQuotas(accountId, true),
		onMutate: (accountId) => {
			setActionError(null);
			setPendingAction({ kind: "refresh", accountId });
		},
		onSuccess: (nextAccount) => {
			const current =
				queryClient.getQueryData<CodexAccountView[]>(codexAccountsQueryKey) ??
				[];
			writeAccounts(
				current.map((account) =>
					account.id === nextAccount.id ? nextAccount : account,
				),
			);
		},
		onError: (error) =>
			setActionError(
				errorMessage(error, t("accounts.codex.errors.refreshOne")),
			),
		onSettled: () => setPendingAction(null),
	});

	const runRefreshAll = useCallback(() => {
		if (busy) return;
		refreshAll();
	}, [busy, refreshAll]);

	const finishLogin = useCallback(
		(account: CodexAccountView, reconnectAccountId: string | null) => {
			const current =
				queryClient.getQueryData<CodexAccountView[]>(codexAccountsQueryKey) ??
				[];
			writeAccounts(
				reconnectAccountId
					? current.map((saved) =>
							saved.id === reconnectAccountId ? account : saved,
						)
					: [...current.filter((saved) => saved.id !== account.id), account],
			);
			setLoginAttempt(null);
			setLoginConfirmation(null);
			setPendingAction(null);
			activeLoginAttemptId.current = null;
			toast.success(
				reconnectAccountId
					? t("accounts.codex.toasts.reconnected")
					: t("accounts.codex.toasts.added"),
			);
		},
		[queryClient, t, writeAccounts],
	);

	const beginLogin = useCallback(
		async (reconnectAccountId: string | null = null) => {
			if (busy) return;
			setActionError(null);
			setPendingAction(
				reconnectAccountId
					? { kind: "reconnect", accountId: reconnectAccountId }
					: { kind: "add" },
			);
			try {
				const attempt = await startCodexLogin(reconnectAccountId);
				if (!mounted.current) {
					await Promise.resolve(cancelCodexLogin(attempt.attemptId)).catch(
						() => undefined,
					);
					return;
				}
				activeLoginAttemptId.current = attempt.attemptId;
				setLoginAttempt({ attemptId: attempt.attemptId, reconnectAccountId });
			} catch (error) {
				setPendingAction(null);
				setActionError(
					errorMessage(error, t("accounts.codex.errors.startSignIn")),
				);
			}
		},
		[busy, t],
	);

	const handleCompletion = useCallback(
		(
			result: Awaited<ReturnType<typeof completeCodexLogin>>,
			attempt: LoginAttemptState,
		) => {
			if (result.status === "completed") {
				finishLogin(result.account, attempt.reconnectAccountId);
			} else if (result.status === "confirmationRequired") {
				setLoginConfirmation({ ...attempt, candidate: result.candidate });
			} else if (result.status === "failed") {
				activeLoginAttemptId.current = null;
				setActionError(result.message);
				setLoginAttempt(null);
				setLoginConfirmation(null);
				setPendingAction(null);
			}
		},
		[finishLogin],
	);

	useEffect(() => {
		if (!loginAttempt || loginConfirmation || polling.current) return;
		const poll = async () => {
			if (polling.current) return;
			polling.current = true;
			try {
				const result = await completeCodexLogin(loginAttempt.attemptId, false);
				handleCompletion(result, loginAttempt);
			} catch (error) {
				try {
					await cancelCodexLogin(loginAttempt.attemptId);
				} catch {
					// Keep the normalized polling error visible if cleanup also fails.
				}
				activeLoginAttemptId.current = null;
				setActionError(
					errorMessage(error, t("accounts.codex.errors.finishSignIn")),
				);
				setLoginAttempt(null);
				setPendingAction(null);
			} finally {
				polling.current = false;
			}
		};
		const interval = window.setInterval(() => void poll(), 1000);
		return () => window.clearInterval(interval);
	}, [handleCompletion, loginAttempt, loginConfirmation, t]);

	const confirmLoginIdentity = useCallback(async () => {
		if (!loginConfirmation) return;
		setIsConfirmingIdentity(true);
		try {
			const result = await completeCodexLogin(
				loginConfirmation.attemptId,
				true,
			);
			handleCompletion(result, loginConfirmation);
		} catch (error) {
			try {
				await cancelCodexLogin(loginConfirmation.attemptId);
			} catch {
				// Keep the normalized confirmation error visible if cleanup also fails.
			}
			activeLoginAttemptId.current = null;
			setActionError(
				errorMessage(error, t("accounts.codex.errors.confirmAccount")),
			);
			setLoginConfirmation(null);
			setLoginAttempt(null);
			setPendingAction(null);
		} finally {
			setIsConfirmingIdentity(false);
		}
	}, [handleCompletion, loginConfirmation, t]);

	const cancelLogin = useCallback(async () => {
		if (!loginAttempt) return;
		try {
			await cancelCodexLogin(loginAttempt.attemptId);
		} catch (error) {
			setActionError(
				errorMessage(error, t("accounts.codex.errors.cancelSignIn")),
			);
		}
		activeLoginAttemptId.current = null;
		setLoginAttempt(null);
		setLoginConfirmation(null);
		setPendingAction(null);
	}, [loginAttempt, t]);

	const retry = useCallback(() => {
		setActionError(null);
		void accountsQuery.refetch({ cancelRefetch: false });
	}, [accountsQuery]);

	return {
		accounts: accountsQuery.data ?? [],
		isLoading: accountsQuery.isPending,
		isError: accountsQuery.isError,
		errorMessage:
			actionError ??
			(accountsQuery.isError
				? errorMessage(accountsQuery.error, t("accounts.codex.errors.load"))
				: null),
		pendingAction,
		isBusy: busy,
		loginAttempt,
		loginConfirmation,
		isConfirmingIdentity,
		retry,
		beginLogin,
		refreshAll: runRefreshAll,
		refreshOne: (accountId: string) => refreshOneMutation.mutate(accountId),
		cancelLogin,
		confirmLoginIdentity,
	};
}
