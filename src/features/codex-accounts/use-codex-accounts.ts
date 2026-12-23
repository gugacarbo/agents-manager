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
import { useCodexRemoval } from "./use-codex-removal";

export type CodexPendingAction =
	| { kind: "add" }
	| { kind: "reconnect"; accountId: string }
	| { kind: "refresh-all" }
	| { kind: "refresh"; accountId: string }
	| { kind: "remove"; accountId: string };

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
let backgroundRosterRefresh: Promise<CodexAccountView[]> | null = null;
// Monotonically incremented whenever a user-triggered mutation starts or
// completes so a slower background refresh skips invalidation if superseded.
let userMutationEpoch = 0;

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
		staleTime: 30_000,
		refetchInterval: quotaRefetchInterval(refreshInterval),
		refetchOnWindowFocus: true,
		retry: false,
	});

	// Single guarded background roster refresh, promoted to module scope:
	// concurrent triggers (mount, remount, focus-driven refetches while it
	// runs) share the same in-flight promise instead of spawning untracked
	// refreshes whose setQueryData writes race each other and explicit
	// mutations. On completion the query is invalidated (unless superseded by
	// a user mutation), so TanStack re-reads the persisted roster cleanly.
	const { mutate: startBackgroundRefresh } = useMutation({
		mutationFn: async () => {
			if (!backgroundRosterRefresh) {
				const task = refreshAllCodexAccountQuotas().finally(() => {
					if (backgroundRosterRefresh === task) {
						backgroundRosterRefresh = null;
					}
				});
				backgroundRosterRefresh = task;
			}
			return backgroundRosterRefresh;
		},
		onMutate: () => ({ epoch: userMutationEpoch }),
		onSuccess: async (_data, _vars, context) => {
			if (context?.epoch !== userMutationEpoch) return;
			await queryClient.cancelQueries(query);
			if (context?.epoch !== userMutationEpoch) return;
			await queryClient.invalidateQueries(query);
		},
	});

	useEffect(() => {
		if (enabled) startBackgroundRefresh();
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
	const busyRef = useRef(false);
	const activeLoginAttemptId = useRef<string | null>(null);
	const mounted = useRef(false);
	const busy = pendingAction !== null;

	const { mutate: runCancelLogin, mutateAsync: runCancelLoginAsync } =
		useMutation({
			mutationFn: (attemptId: string) =>
				Promise.resolve(cancelCodexLogin(attemptId)),
		});

	useEffect(() => {
		mounted.current = true;
		return () => {
			mounted.current = false;
			busyRef.current = false;
			const attemptId = activeLoginAttemptId.current;
			activeLoginAttemptId.current = null;
			if (attemptId) runCancelLogin(attemptId);
		};
	}, [runCancelLogin]);

	const writeAccounts = useCallback(
		(
			updater:
				| CodexAccountView[]
				| ((current: CodexAccountView[]) => CodexAccountView[]),
		) => {
			queryClient.setQueryData<CodexAccountView[]>(
				codexAccountsQueryKey,
				(current = []) =>
					typeof updater === "function" ? updater(current) : updater,
			);
		},
		[queryClient],
	);

	const beginUserMutation = useCallback(
		async (action?: CodexPendingAction) => {
			userMutationEpoch += 1;
			if (action) {
				setActionError(null);
				setPendingAction(action);
			}
			await queryClient.cancelQueries({ queryKey: codexAccountsQueryKey });
		},
		[queryClient],
	);

	const clearPending = useCallback(() => {
		busyRef.current = false;
		setPendingAction(null);
	}, []);

	const acquireBusy = useCallback(() => {
		if (busyRef.current || busy) return false;
		busyRef.current = true;
		return true;
	}, [busy]);

	const { mutate: refreshAll } = useMutation({
		mutationFn: () => refreshAllCodexAccountQuotas(true),
		onMutate: () => beginUserMutation({ kind: "refresh-all" }),
		onSuccess: writeAccounts,
		onError: (err) =>
			setActionError(errorMessage(err, t("accounts.codex.errors.refreshAll"))),
		onSettled: clearPending,
	});

	const { mutate: mutateRefreshOne } = useMutation({
		mutationFn: (id: string) => refreshCodexAccountQuotas(id, true),
		onMutate: (accountId) => beginUserMutation({ kind: "refresh", accountId }),
		onSuccess: (next) =>
			writeAccounts((list) =>
				list.map((account) => (account.id === next.id ? next : account)),
			),
		onError: (err) =>
			setActionError(errorMessage(err, t("accounts.codex.errors.refreshOne"))),
		onSettled: clearPending,
	});

	const removeAccount = useCodexRemoval({
		acquireBusy,
		beginRemoval: (accountId) =>
			beginUserMutation({ kind: "remove", accountId }),
		onRemoved: (id) =>
			writeAccounts((list) => list.filter((account) => account.id !== id)),
		onFailed: (error) =>
			setActionError(errorMessage(error, t("accounts.codex.errors.remove"))),
		onSettled: clearPending,
	});

	const runRefreshAll = useCallback(() => {
		if (acquireBusy()) refreshAll();
	}, [acquireBusy, refreshAll]);

	const runRefreshOne = useCallback(
		(accountId: string) => {
			if (acquireBusy()) mutateRefreshOne(accountId);
		},
		[acquireBusy, mutateRefreshOne],
	);

	const resetLoginState = useCallback(() => {
		activeLoginAttemptId.current = null;
		setLoginAttempt(null);
		setLoginConfirmation(null);
		clearPending();
	}, [clearPending]);

	const finishLogin = useCallback(
		(account: CodexAccountView, reconnectId: string | null) => {
			userMutationEpoch += 1;
			writeAccounts((list) =>
				reconnectId
					? list.map((saved) => (saved.id === reconnectId ? account : saved))
					: [...list.filter((saved) => saved.id !== account.id), account],
			);
			resetLoginState();
			toast.success(
				reconnectId
					? t("accounts.codex.toasts.reconnected")
					: t("accounts.codex.toasts.added"),
			);
		},
		[resetLoginState, t, writeAccounts],
	);

	const { mutateAsync: runStartLogin } = useMutation({
		mutationFn: (reconnectId: string | null) => startCodexLogin(reconnectId),
		onMutate: (reconnectId) =>
			beginUserMutation(
				reconnectId
					? { kind: "reconnect", accountId: reconnectId }
					: { kind: "add" },
			),
	});

	const { mutateAsync: runCompleteLogin } = useMutation({
		mutationFn: (params: { attemptId: string; confirmIdentity: boolean }) =>
			completeCodexLogin(params.attemptId, params.confirmIdentity),
		onMutate: () => beginUserMutation(),
	});

	const beginLogin = useCallback(
		async (reconnectAccountId: string | null = null) => {
			if (!acquireBusy()) return;
			try {
				const attempt = await runStartLogin(reconnectAccountId);
				if (!mounted.current) {
					busyRef.current = false;
					await runCancelLoginAsync(attempt.attemptId).catch(() => undefined);
					return;
				}
				activeLoginAttemptId.current = attempt.attemptId;
				setLoginAttempt({ attemptId: attempt.attemptId, reconnectAccountId });
			} catch (error) {
				busyRef.current = false;
				if (!mounted.current) return;
				setPendingAction(null);
				setActionError(
					errorMessage(error, t("accounts.codex.errors.startSignIn")),
				);
			}
		},
		[acquireBusy, runCancelLoginAsync, runStartLogin, t],
	);

	const completeAttempt = useCallback(
		async (
			attempt: LoginAttemptState,
			confirmIdentity: boolean,
			fallback: string,
			isCancelled?: () => boolean,
		) => {
			const isStale = () =>
				Boolean(isCancelled?.()) ||
				!mounted.current ||
				activeLoginAttemptId.current !== attempt.attemptId;
			try {
				const result = await runCompleteLogin({
					attemptId: attempt.attemptId,
					confirmIdentity,
				});
				if (isStale()) return;
				if (result.status === "completed") {
					finishLogin(result.account, attempt.reconnectAccountId);
				} else if (result.status === "confirmationRequired") {
					setLoginConfirmation({ ...attempt, candidate: result.candidate });
				} else if (result.status === "failed") {
					resetLoginState();
					setActionError(result.message);
				}
			} catch (error) {
				if (isStale()) return;
				// Keep the normalized completion error visible if cleanup also fails.
				await runCancelLoginAsync(attempt.attemptId).catch(() => undefined);
				resetLoginState();
				setActionError(errorMessage(error, fallback));
			}
		},
		[finishLogin, resetLoginState, runCancelLoginAsync, runCompleteLogin],
	);

	useEffect(() => {
		if (!loginAttempt || loginConfirmation || polling.current) return;
		let cancelled = false;
		const currentAttempt = loginAttempt;
		const poll = async () => {
			if (cancelled || polling.current) return;
			polling.current = true;
			try {
				await completeAttempt(
					currentAttempt,
					false,
					t("accounts.codex.errors.finishSignIn"),
					() => cancelled,
				);
			} finally {
				polling.current = false;
			}
		};
		const interval = window.setInterval(() => void poll(), 1000);
		return () => {
			cancelled = true;
			window.clearInterval(interval);
		};
	}, [completeAttempt, loginAttempt, loginConfirmation, t]);

	const confirmLoginIdentity = useCallback(async () => {
		if (!loginConfirmation) return;
		setIsConfirmingIdentity(true);
		try {
			await completeAttempt(
				loginConfirmation,
				true,
				t("accounts.codex.errors.confirmAccount"),
			);
		} finally {
			if (mounted.current) setIsConfirmingIdentity(false);
		}
	}, [completeAttempt, loginConfirmation, t]);

	const cancelLogin = useCallback(async () => {
		if (!loginAttempt) return;
		const attemptId = loginAttempt.attemptId;
		activeLoginAttemptId.current = null;
		try {
			await runCancelLoginAsync(attemptId);
		} catch (error) {
			setActionError(
				errorMessage(error, t("accounts.codex.errors.cancelSignIn")),
			);
		}
		resetLoginState();
	}, [loginAttempt, resetLoginState, runCancelLoginAsync, t]);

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
		refreshOne: runRefreshOne,
		removeAccount,
		cancelLogin,
		confirmLoginIdentity,
	};
}
