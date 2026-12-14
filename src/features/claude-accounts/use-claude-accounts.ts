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

		void listenClaudeSwitcherStateChanged((state) => {
			if (!disposed) {
				void queryClient.cancelQueries(query);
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
					if (queryClient.getQueryState(claudeSwitcherQueryKey)) void refresh();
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

interface SwitcherActionConfig<TArg> {
	mutationFn: (arg: TArg) => Promise<SwitcherStateView_Serialize>;
	describe: (arg: TArg) => PendingAction;
	fallback: string;
}

function useSwitcherAction<TArg>(
	queryClient: QueryClient,
	busyRef: RefObject<boolean>,
	setPendingAction: (action: PendingAction | null) => void,
	setActionError: (message: string | null) => void,
	config: SwitcherActionConfig<TArg>,
) {
	const query = { queryKey: claudeSwitcherQueryKey };
	const { mutate } = useMutation({
		mutationFn: config.mutationFn,
		onMutate: async (arg) => {
			setActionError(null);
			setPendingAction(config.describe(arg));
			await queryClient.cancelQueries(query);
			return queryClient.getQueryState(claudeSwitcherQueryKey)?.dataUpdateCount;
		},
		onSuccess: (nextState, _arg, dataUpdateCount) => {
			setActionError(null);
			const current = queryClient.getQueryState(claudeSwitcherQueryKey);
			if (current?.dataUpdateCount !== dataUpdateCount) {
				// A read completed while this action was pending. Reconcile with the shared state.
				return queryClient.invalidateQueries(query);
			}
			queryClient.setQueryData<SwitcherStateView_Serialize>(
				claudeSwitcherQueryKey,
				nextState,
			);
		},
		onError: (err) => {
			setActionError(switcherErrorMessage(err, config.fallback));
		},
		onSettled: () => {
			busyRef.current = false;
			setPendingAction(null);
		},
	});

	return useCallback(
		(arg: TArg) => {
			if (busyRef.current) return;
			busyRef.current = true;
			mutate(arg);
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

	const stateQuery = useClaudeSwitcherState(enabled);

	const runAdd = useSwitcherAction<void>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		{
			mutationFn: () => addClaudeDesktopAccount(),
			describe: () => ({ kind: "add" }),
			fallback: "Could not add a Claude Desktop account.",
		},
	);

	const switchAccount = useSwitcherAction<string>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		{
			mutationFn: (accountId) => switchClaudeDesktopAccount(accountId),
			describe: (accountId) => ({ kind: "switch", accountId }),
			fallback: "Could not switch Claude Desktop account.",
		},
	);

	const refreshQuotas = useSwitcherAction<string | null>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		{
			mutationFn: (accountId) => refreshClaudeDesktopQuotas(accountId, true),
			describe: (accountId) =>
				accountId === null
					? { kind: "refresh-all" }
					: { kind: "refresh", accountId },
			fallback: "Could not refresh Claude Desktop quotas.",
		},
	);

	const runImportChats = useSwitcherAction<void>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		{
			mutationFn: () => importClaudeDesktopChats(),
			describe: () => ({ kind: "import-chats" }),
			fallback: "Could not import Claude Desktop chats.",
		},
	);

	const setSshImport = useSwitcherAction<boolean>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		{
			mutationFn: (enabled) => setClaudeSshImport(enabled),
			describe: () => ({ kind: "ssh-import" }),
			fallback: "Could not update SSH chat import preference.",
		},
	);

	const removeAccount = useSwitcherAction<string>(
		queryClient,
		busyRef,
		setPendingAction,
		setActionError,
		{
			mutationFn: (accountId) => removeClaudeDesktopAccount(accountId),
			describe: (accountId) => ({ kind: "remove", accountId }),
			fallback: "Could not remove Claude Desktop account.",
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
					"Could not load Claude Desktop accounts.",
				)
			: null;

	return {
		state: stateQuery.data,
		isLoading: stateQuery.isPending,
		isRefetching: stateQuery.isFetching && !stateQuery.isPending,
		isError: stateQuery.isError,
		errorMessage,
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
