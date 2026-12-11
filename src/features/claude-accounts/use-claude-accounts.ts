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
	getClaudeSwitcherState,
	importClaudeDesktopChats,
	listenClaudeSwitcherStateChanged,
	refreshClaudeDesktopQuotas,
	removeClaudeDesktopAccount,
	type SwitcherStateView_Serialize,
	setClaudeSshImport,
	switchClaudeDesktopAccount,
	switcherErrorMessage,
} from "@/lib/ipc/claude-accounts";

const CLAUDE_SWITCHER_QUERY_KEY = claudeSwitcherQueryKey;

/**
 * Reads the switcher state without fetching quotas. Pass `polling: true`
 * (only from the Coding Plans page, via `useClaudeAccounts`) to also re-read
 * quotas on the configured interval; the tray and sidebar stay manual/event
 * driven so automatic refreshes never race switcher mutations.
 */
export function useClaudeSwitcherState(options?: { polling?: boolean }) {
	const refreshInterval = useQuotaRefreshInterval();
	return useQuery({
		queryKey: CLAUDE_SWITCHER_QUERY_KEY,
		queryFn: getClaudeSwitcherState,
		refetchInterval: options?.polling
			? quotaRefetchInterval(refreshInterval)
			: false,
		refetchOnWindowFocus: true,
		refetchOnReconnect: false,
	});
}

/** Keeps the Claude account cache current in this window. */
export function useClaudeSwitcherSync() {
	const queryClient = useQueryClient();

	useEffect(() => {
		const query = { queryKey: CLAUDE_SWITCHER_QUERY_KEY };
		let disposed = false;
		let unlisten: (() => void) | undefined;
		const refresh = async () => {
			await queryClient.cancelQueries(query);
			if (!disposed) await queryClient.invalidateQueries(query);
		};

		void listenClaudeSwitcherStateChanged((state) => {
			if (!disposed) {
				void queryClient.cancelQueries(query);
				queryClient.setQueryData(CLAUDE_SWITCHER_QUERY_KEY, state);
			}
		})
			.then((stopListening) => {
				if (!stopListening) return;
				if (disposed) {
					stopListening();
				} else {
					unlisten = stopListening;
					// Catch updates that landed before the asynchronous subscription was ready.
					if (queryClient.getQueryState(CLAUDE_SWITCHER_QUERY_KEY))
						void refresh();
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
	const query = { queryKey: CLAUDE_SWITCHER_QUERY_KEY };
	const { mutate } = useMutation({
		mutationFn: config.mutationFn,
		onMutate: async (arg) => {
			setActionError(null);
			setPendingAction(config.describe(arg));
			await queryClient.cancelQueries(query);
			return queryClient.getQueryState(CLAUDE_SWITCHER_QUERY_KEY)
				?.dataUpdateCount;
		},
		onSuccess: (nextState, _arg, dataUpdateCount) => {
			setActionError(null);
			const current = queryClient.getQueryState(CLAUDE_SWITCHER_QUERY_KEY);
			if (current?.dataUpdateCount !== dataUpdateCount) {
				// A read completed while this action was pending. Reconcile with the shared state.
				return queryClient.invalidateQueries(query);
			}
			queryClient.setQueryData<SwitcherStateView_Serialize>(
				CLAUDE_SWITCHER_QUERY_KEY,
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
 * `polling: true` (Coding Plans page only) re-reads quotas on the configured
 * interval; the tray keeps manual refresh to avoid racing mutations.
 */
export function useClaudeAccounts(options?: { polling?: boolean }) {
	const queryClient = useQueryClient();
	const busyRef = useRef(false);
	const [pendingAction, setPendingAction] = useState<PendingAction | null>(
		null,
	);
	const [actionError, setActionError] = useState<string | null>(null);

	const stateQuery = useClaudeSwitcherState({ polling: options?.polling });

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
			mutationFn: (accountId) => refreshClaudeDesktopQuotas(accountId),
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
