import {
	type QueryClient,
	useMutation,
	useQuery,
	useQueryClient,
} from "@tanstack/react-query";
import {
	type RefObject,
	useCallback,
	useEffect,
	useRef,
	useState,
} from "react";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import { i18n } from "@/lib/i18n";
import {
	addClaudeDesktopAccount,
	claudeSwitcherQueryKey,
	importClaudeDesktopChats,
	listenClaudeSwitcherStateChanged,
	refreshAllClaudeSwitcherQuotas,
	refreshClaudeDesktopQuotas,
	removeClaudeDesktopAccount,
	type SwitcherStateView_Serialize,
	setClaudeSshImport,
	switchClaudeDesktopAccount,
	switcherErrorMessage,
} from "@/lib/ipc/claude-accounts";

/**
 * Canonical switcher-state query: every fetch re-reads quotas for all saved
 * accounts (falling back to the persisted snapshot while another switcher
 * operation holds the lock) and polls on the shared quota-refresh interval,
 * like the other providers. Mutations reconcile via their own results, the
 * `dataUpdateCount` guard in `useSwitcherAction`, and backend state events.
 */
export function useClaudeSwitcherState(enabled = true) {
	const refreshInterval = useQuotaRefreshInterval();
	return useQuery({
		queryKey: claudeSwitcherQueryKey,
		queryFn: () => refreshAllClaudeSwitcherQuotas(),
		enabled,
		staleTime: 30_000,
		refetchInterval: quotaRefetchInterval(refreshInterval),
		refetchOnWindowFocus: true,
		refetchOnReconnect: false,
	});
}

/** Keeps the Claude account cache current in this window. */
export function useClaudeSwitcherSync() {
	const queryClient = useQueryClient();

	useEffect(() => {
		const query = { queryKey: claudeSwitcherQueryKey };
		let disposed = false;
		let unlisten: (() => void) | undefined;
		const refresh = async () => {
			await queryClient.cancelQueries(query);
			if (!disposed) await queryClient.invalidateQueries(query);
		};

		void listenClaudeSwitcherStateChanged(async (state) => {
			if (disposed) return;
			await queryClient.cancelQueries(query);
			if (!disposed) {
				queryClient.setQueryData(claudeSwitcherQueryKey, state);
			}
		})
			.then((stopListening) => {
				if (!stopListening) return;
				if (disposed) {
					stopListening();
				} else {
					unlisten = stopListening;
					// Catch updates that landed before the asynchronous subscription was ready.
					const queryState = queryClient.getQueryState(claudeSwitcherQueryKey);
					if (queryState && queryState.fetchStatus !== "fetching") {
						void refresh();
					}
				}
			})
			.catch(() => {
				// Reads on focus still work if the desktop event listener is unavailable.
			});

		return () => {
			disposed = true;
			unlisten?.();
		};
	}, [queryClient]);
}

export type PendingAction =
	| { kind: "add" }
	| { kind: "refresh-all" }
	| { kind: "import-chats" }
	| { kind: "ssh-import" }
	| { kind: "switch"; accountId: string }
	| { kind: "refresh"; accountId: string }
	| { kind: "remove"; accountId: string };

/** Outcome of a finished action that could not do everything it set out to do. */
export type ActionNotice = Pick<
	SwitcherStateView_Serialize,
	"persistFailed" | "relaunchFailed" | "syncIssues"
> & { action: "add" | "switch" | "import" };

function noticeFor(
	action: ActionNotice["action"],
	{ persistFailed, relaunchFailed, syncIssues }: SwitcherStateView_Serialize,
): ActionNotice | null {
	return persistFailed || relaunchFailed || syncIssues.length > 0
		? { action, persistFailed, relaunchFailed, syncIssues }
		: null;
}

interface SwitcherActionContext {
	dataUpdateCount: number | undefined;
	previous: SwitcherStateView_Serialize | undefined;
}

interface SwitcherActionConfig<TArg> {
	mutationFn: (arg: TArg) => Promise<SwitcherStateView_Serialize>;
	describe: (arg: TArg) => PendingAction;
	fallback: string;
	optimisticUpdate?: (
		prev: SwitcherStateView_Serialize,
		arg: TArg,
	) => SwitcherStateView_Serialize;
	onAfterSuccess?: () => void;
	/** Names the action in the notice about what it could not finish. */
	reports?: ActionNotice["action"];
}

function useSwitcherAction<TArg>(
	queryClient: QueryClient,
	busyRef: RefObject<boolean>,
	setPendingAction: (action: PendingAction | null) => void,
	setActionError: (message: string | null) => void,
	setActionNotice: (notice: ActionNotice | null) => void,
	config: SwitcherActionConfig<TArg>,
) {
	const query = { queryKey: claudeSwitcherQueryKey };
	const { mutate } = useMutation({
		mutationFn: config.mutationFn,
		onMutate: async (arg): Promise<SwitcherActionContext> => {
			setActionError(null);
			setActionNotice(null);
			setPendingAction(config.describe(arg));
			await queryClient.cancelQueries(query);
			const previous =
				config.optimisticUpdate !== undefined
					? queryClient.getQueryData<SwitcherStateView_Serialize>(
							claudeSwitcherQueryKey,
						)
					: undefined;
			if (config.optimisticUpdate && previous !== undefined) {
				queryClient.setQueryData<SwitcherStateView_Serialize>(
					claudeSwitcherQueryKey,
					config.optimisticUpdate(previous, arg),
				);
			}
			const dataUpdateCount = queryClient.getQueryState(
				claudeSwitcherQueryKey,
			)?.dataUpdateCount;
			return { dataUpdateCount, previous };
		},
		onSuccess: (nextState, _arg, context) => {
			setActionError(null);
			// Kept here: later state reads do not repeat what the action reported.
			if (config.reports) {
				setActionNotice(noticeFor(config.reports, nextState));
			}
			const current = queryClient.getQueryState(claudeSwitcherQueryKey);
			if (current?.dataUpdateCount !== context?.dataUpdateCount) {
				// A read completed while this action was pending. Reconcile with the shared state.
				return queryClient.invalidateQueries(query);
			}
			queryClient.setQueryData<SwitcherStateView_Serialize>(
				claudeSwitcherQueryKey,
				nextState,
			);
			config.onAfterSuccess?.();
		},
		onError: (err, _arg, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData<SwitcherStateView_Serialize>(
					claudeSwitcherQueryKey,
					context.previous,
				);
			}
			setActionError(switcherErrorMessage(err, config.fallback));
		},
		onSettled: () => {
			busyRef.current = false;
			setPendingAction(null);
		},
	});

	return useCallback(
		(arg: TArg, onSuccess?: () => void) => {
			if (busyRef.current) return;
			busyRef.current = true;
			mutate(arg, onSuccess ? { onSuccess } : undefined);
		},
		[busyRef, mutate],
	);
}

/**
 * Manages Claude Desktop switcher state and serialized account mutations.
 * Quotas poll on the shared interval via `useClaudeSwitcherState`; manual
 * refresh remains available for an on-demand re-read.
 */
export function useClaudeAccounts(enabled = true) {
	const queryClient = useQueryClient();
	const busyRef = useRef(false);
	const [pendingAction, setPendingAction] = useState<PendingAction | null>(
		null,
	);
	const [actionError, setActionError] = useState<string | null>(null);

	const [actionNotice, setActionNotice] = useState<ActionNotice | null>(null);

	const stateQuery = useClaudeSwitcherState(enabled);

	const runAdd = useSwitcherAction<void>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		setActionNotice,
		{
			mutationFn: () => addClaudeDesktopAccount(),
			describe: () => ({ kind: "add" }),
			fallback: i18n.t("accounts.claude.errors.add"),
			reports: "add",
			// Add prepares external sign-in in Claude Desktop; mark stale so returning focus reloads it.
			onAfterSuccess: () => {
				void queryClient.invalidateQueries({
					queryKey: claudeSwitcherQueryKey,
					refetchType: "none",
				});
			},
		},
	);

	const switchAccount = useSwitcherAction<string>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		setActionNotice,
		{
			mutationFn: (accountId) => switchClaudeDesktopAccount(accountId),
			describe: (accountId) => ({ kind: "switch", accountId }),
			fallback: i18n.t("accounts.claude.errors.switch"),
			reports: "switch",
			optimisticUpdate: (prev, accountId) => ({
				...prev,
				activeAccountId: accountId,
				accounts: prev.accounts.map((account) => ({
					...account,
					active: account.uuid === accountId,
				})),
			}),
		},
	);

	const refreshQuotas = useSwitcherAction<string | null>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		setActionNotice,
		{
			mutationFn: (accountId) => refreshClaudeDesktopQuotas(accountId, true),
			describe: (accountId) =>
				accountId === null
					? { kind: "refresh-all" }
					: { kind: "refresh", accountId },
			fallback: i18n.t("accounts.claude.errors.refresh"),
		},
	);

	const runImportChats = useSwitcherAction<void>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		setActionNotice,
		{
			mutationFn: () => importClaudeDesktopChats(),
			describe: () => ({ kind: "import-chats" }),
			fallback: i18n.t("accounts.claude.errors.importChats"),
			reports: "import",
		},
	);

	const setSshImport = useSwitcherAction<boolean>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		setActionNotice,
		{
			mutationFn: (enabled) => setClaudeSshImport(enabled),
			describe: () => ({ kind: "ssh-import" }),
			fallback: i18n.t("accounts.claude.errors.sshImport"),
			optimisticUpdate: (prev, sshImport) => ({
				...prev,
				sshImport,
			}),
		},
	);

	const removeAccount = useSwitcherAction<string>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		setActionNotice,
		{
			mutationFn: (accountId) => removeClaudeDesktopAccount(accountId),
			describe: (accountId) => ({ kind: "remove", accountId }),
			fallback: i18n.t("accounts.claude.errors.remove"),
			optimisticUpdate: (prev, accountId) => ({
				...prev,
				accounts: prev.accounts.filter((account) => account.uuid !== accountId),
				activeAccountId:
					prev.activeAccountId === accountId ? null : prev.activeAccountId,
			}),
		},
	);

	const addAccount = useCallback(() => {
		runAdd(undefined);
	}, [runAdd]);

	const importChats = useCallback(() => {
		runImportChats(undefined);
	}, [runImportChats]);

	const retry = useCallback(() => {
		setActionError(null);
		void stateQuery.refetch({ cancelRefetch: false });
	}, [stateQuery]);

	const errorMessage = actionError
		? actionError
		: stateQuery.isError
			? switcherErrorMessage(
					stateQuery.error,
					i18n.t("accounts.claude.errors.load"),
				)
			: null;

	return {
		state: stateQuery.data,
		isLoading: stateQuery.isPending,
		isRefetching: stateQuery.isFetching && !stateQuery.isPending,
		isError: stateQuery.isError,
		errorMessage,
		actionNotice,
		pendingAction,
		isBusy:
			stateQuery.isPending || stateQuery.isFetching || pendingAction !== null,
		retry,
		addAccount,
		switchAccount,
		refreshQuotas,
		importChats,
		setSshImport,
		removeAccount,
	};
}
