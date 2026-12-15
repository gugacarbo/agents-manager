import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import {
	type EnvironmentDraft,
	environmentInventoryQueryKey,
	environments,
	environmentsQueryKey,
	type SshEnvironment,
	type SshInventory,
	validateEnvironment,
} from "@/lib/ipc/environments";

interface UseConnectionFormOptions {
	initial: SshEnvironment | null;
	onClose: () => void;
	onSaved: (item: SshEnvironment) => void;
	onChange: () => void;
}

/**
 * Form state and save/test mutations for `ConnectionForm`, keeping
 * optimistic cache updates and stale test-result cancellation out of the view.
 */
export function useConnectionForm({
	initial,
	onClose,
	onSaved,
	onChange,
}: UseConnectionFormOptions) {
	const queryClient = useQueryClient();
	const [name, setName] = useState(initial?.name ?? "");
	const [mode, setMode] = useState<"alias" | "manual">(
		initial?.connection.mode ?? "alias",
	);
	const [alias, setAlias] = useState(
		initial?.connection.mode === "alias" ? initial.connection.alias : "",
	);
	const [host, setHost] = useState(
		initial?.connection.mode === "manual" ? initial.connection.host : "",
	);
	const [user, setUser] = useState(
		initial?.connection.mode === "manual" ? initial.connection.user : "",
	);
	const [port, setPort] = useState(
		initial?.connection.mode === "manual"
			? String(initial.connection.port)
			: "22",
	);
	const [error, setError] = useState("");
	const [result, setResult] = useState<SshInventory | null>(null);
	const [testing, setTesting] = useState(false);
	const token = useRef(0);
	const pendingRef = useRef(false);

	useEffect(
		() => () => {
			token.current++;
		},
		[],
	);

	const saveMutation = useMutation({
		mutationFn: (draft: EnvironmentDraft) =>
			environments.save(initial?.id ?? null, draft),
		onMutate: async (draft: EnvironmentDraft) => {
			await queryClient.cancelQueries({ queryKey: environmentsQueryKey });
			const previous =
				queryClient.getQueryData<SshEnvironment[]>(environmentsQueryKey);
			if (initial?.id) {
				const optimistic: SshEnvironment = { ...draft, id: initial.id };
				queryClient.setQueryData<SshEnvironment[]>(
					environmentsQueryKey,
					(old = []) =>
						old.map((item) => (item.id === initial.id ? optimistic : item)),
				);
			}
			return { previous };
		},
		onSuccess: (item) => {
			queryClient.setQueryData<SshEnvironment[]>(
				environmentsQueryKey,
				(old = []) =>
					old.some((value) => value.id === item.id)
						? old.map((value) => (value.id === item.id ? item : value))
						: [...old, item],
			);
			void queryClient.invalidateQueries({
				queryKey: environmentInventoryQueryKey(item.id),
			});
			onSaved(item);
		},
		onError: (err, _draft, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(environmentsQueryKey, context.previous);
			}
			setError(environments.message(err));
		},
		onSettled: () => {
			pendingRef.current = false;
			void queryClient.invalidateQueries({ queryKey: environmentsQueryKey });
		},
	});

	const testMutation = useMutation({
		mutationFn: (draft: EnvironmentDraft) => environments.test(draft),
		onMutate: () => {
			const current = ++token.current;
			setTesting(true);
			setError("");
			return { current };
		},
		onSuccess: (found, _draft, context) => {
			if (context?.current === token.current) {
				setResult(found);
				setTesting(false);
			}
		},
		onError: (err, _draft, context) => {
			if (context?.current === token.current) {
				setError(environments.message(err));
				setTesting(false);
			}
		},
	});

	const busy = saveMutation.isPending || testing;

	function changed() {
		token.current++;
		setResult(null);
		setError("");
		setTesting(false);
		onChange();
	}

	function value(): EnvironmentDraft {
		return {
			name,
			connection:
				mode === "alias"
					? { mode, alias }
					: { mode, host, user, port: Number(port) },
		};
	}

	function requestClose() {
		if (busy || pendingRef.current) return;
		onClose();
	}

	function run(save: boolean) {
		if (busy || pendingRef.current) return;
		const draft = value();
		const invalid = validateEnvironment(draft);
		if (invalid) {
			setError(invalid);
			return;
		}
		setError("");
		if (save) {
			pendingRef.current = true;
			saveMutation.mutate(draft);
		} else {
			testMutation.mutate(draft);
		}
	}

	return {
		name,
		setName,
		mode,
		setMode,
		alias,
		setAlias,
		host,
		setHost,
		user,
		setUser,
		port,
		setPort,
		error,
		result,
		busy,
		changed,
		requestClose,
		run,
	};
}
