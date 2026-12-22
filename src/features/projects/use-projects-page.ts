import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { i18n } from "@/lib/i18n";
import { errorCode } from "@/lib/ipc/ipc-errors";
import { type Project, projects, projectsQueryKey } from "@/lib/ipc/projects";

/**
 * State and actions for `ProjectsPage`: listing, add (with idempotent
 * duplicate handling), and remove (with idempotent NotFound handling).
 * Extracted from the page component to keep it under the component-size
 * guard; behaviour is unchanged.
 */
export function useProjectsPage(preview: boolean, onRegistered: () => void) {
	const queryClient = useQueryClient();
	const listQuery = useQuery({
		queryKey: projectsQueryKey,
		queryFn: projects.list,
		enabled: !preview,
		staleTime: 30_000,
	});
	const [path, setPath] = useState("");
	const [actionError, setActionError] = useState("");
	const [removeError, setRemoveError] = useState("");
	// Synchronous guards: state updates alone cannot stop a double
	// submit/remove fired twice in the same tick, which used to surface
	// as a spurious error after the first (successful) operation.
	const pendingRef = useRef(false);
	const [highlightedId, setHighlightedId] = useState<string | null>(null);

	function duplicateRootPathOf(err: unknown): string | null {
		if (typeof err !== "object" || err === null) return null;
		const value = (err as { duplicateRootPath?: unknown }).duplicateRootPath;
		return typeof value === "string" && value.length > 0 ? value : null;
	}

	async function handleDuplicate(err: unknown, attemptedPath: string) {
		// Idempotent success: the project is already registered. Point at
		// the existing entry instead of showing an error, preferring the
		// authoritative `duplicateRootPath` carried by the error (set by
		// `formatCoreError`) over the raw typed path, then the duplicate
		// id, then the typed path as a last resort.
		const duplicateId =
			typeof err === "object" && err !== null
				? (err as { duplicateId?: unknown }).duplicateId
				: undefined;
		const duplicateRootPath = duplicateRootPathOf(err);
		await queryClient.invalidateQueries({ queryKey: projectsQueryKey });
		const current = queryClient.getQueryData<Project[]>(projectsQueryKey) ?? [];
		const existing =
			(duplicateRootPath !== null
				? current.find((project) => project.rootPath === duplicateRootPath)
				: undefined) ??
			current.find(
				(project) =>
					typeof duplicateId === "string" && project.id === duplicateId,
			) ??
			current.find((project) => project.rootPath === attemptedPath);
		if (existing) {
			setHighlightedId(existing.id);
			setPath("");
			onRegistered();
			setActionError("");
			toast.success(
				i18n.t("projects.alreadyregistered", { name: existing.name }),
			);
		} else {
			setActionError(projects.message(err));
		}
	}

	const registerMutation = useMutation({
		mutationFn: (rootPath: string) => projects.register(rootPath),
		onMutate: async () => {
			await queryClient.cancelQueries({ queryKey: projectsQueryKey });
		},
		onSuccess: (item) => {
			queryClient.setQueryData<Project[]>(projectsQueryKey, (old = []) => [
				...old.filter((project) => project.id !== item.id),
				item,
			]);
			void queryClient.invalidateQueries({ queryKey: projectsQueryKey });
			setHighlightedId(item.id);
			onRegistered();
			setPath("");
			setActionError("");
			toast.success(i18n.t("projects.projectadded"));
		},
		onError: async (err, attemptedPath) => {
			if (errorCode(err) === "DuplicateProject") {
				await handleDuplicate(err, attemptedPath);
			} else {
				setActionError(projects.message(err));
			}
		},
		onSettled: () => {
			pendingRef.current = false;
		},
	});

	const removeMutation = useMutation({
		mutationFn: (id: string) => projects.remove(id),
		onMutate: async (id: string) => {
			await queryClient.cancelQueries({ queryKey: projectsQueryKey });
			const previous = queryClient.getQueryData<Project[]>(projectsQueryKey);
			queryClient.setQueryData<Project[]>(projectsQueryKey, (old = []) =>
				old.filter((project) => project.id !== id),
			);
			return { previous };
		},
		onSuccess: (_data, id) => {
			setHighlightedId((current) => (current === id ? null : current));
			setActionError("");
			toast.success(i18n.t("projects.projectremoved"));
		},
		onError: (err, id, context) => {
			// Idempotent success: already removed (e.g. a duplicate remove
			// raced the first one) — drop it locally without an error.
			if (errorCode(err) === "NotFound") {
				setHighlightedId((current) => (current === id ? null : current));
				setActionError("");
				toast.success(i18n.t("projects.projectremoved"));
				return;
			}
			if (context?.previous !== undefined) {
				queryClient.setQueryData(projectsQueryKey, context.previous);
			}
			setRemoveError(projects.message(err));
		},
		onSettled: () => {
			pendingRef.current = false;
			void queryClient.invalidateQueries({ queryKey: projectsQueryKey });
		},
	});

	function add(event: React.FormEvent) {
		event.preventDefault();
		if (pendingRef.current || !path.trim()) return;
		setActionError("");
		pendingRef.current = true;
		registerMutation.mutate(path.trim());
	}

	async function remove(id: string) {
		if (pendingRef.current) return false;
		pendingRef.current = true;
		setRemoveError("");
		try {
			await removeMutation.mutateAsync(id);
			return true;
		} catch (err) {
			return errorCode(err) === "NotFound";
		}
	}

	const items = preview ? [] : (listQuery.data ?? []);
	const loading = !preview && listQuery.isPending;
	const pending = registerMutation.isPending || removeMutation.isPending;
	const error =
		actionError ||
		(!preview && listQuery.isError ? projects.message(listQuery.error) : "");

	return {
		items,
		path,
		setPath,
		clearError: () => setActionError(""),
		error,
		retry: () => void listQuery.refetch(),
		loading,
		pending,
		highlightedId,
		add,
		remove,
		removeError,
		clearRemoveError: () => setRemoveError(""),
	};
}
