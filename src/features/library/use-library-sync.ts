import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { invalidateLibraryLinks } from "@/features/configs";
import { i18n } from "@/lib/i18n";
import {
	environments,
	environmentsQueryKey,
	type SshEnvironment,
} from "@/lib/ipc/environments";
import {
	type LibraryItem,
	library,
	libraryImportCandidatesQueryKey,
	libraryItemContentQueryKey,
	libraryItemsQueryKey,
	type SyncPreview,
	type SyncSelection,
} from "@/lib/ipc/library";
import { projects, projectsQueryKey } from "@/lib/ipc/projects";
import { selectionKey } from "./SyncDestinations";

/**
 * Match preview items to requested selections as a subsequence: the backend
 * dedupes selections resolving to the same destination (e.g. Global + a
 * project rooted at home), so the preview may be shorter than the request
 * but must appear in order, matching agent/scope/projectId/sshEnvId.
 * projectId disambiguates two projects sharing a root (and agent/scope)
 * whose deduped preview would otherwise pair with the wrong selection.
 * Returns the matched (deduped) selections aligned with `preview`, or
 * null on mismatch.
 */
export function matchPreviewToSelections(
	requested: SyncSelection[],
	preview: Pick<SyncPreview, "agent" | "scope" | "projectId" | "sshEnvId">[],
): SyncSelection[] | null {
	if (preview.length === 0 || preview.length > requested.length) {
		return null;
	}
	const matched: SyncSelection[] = [];
	let cursor = 0;
	for (const item of preview) {
		let found: SyncSelection | undefined;
		while (cursor < requested.length) {
			const candidate = requested[cursor];
			cursor += 1;
			if (!candidate) {
				continue;
			}
			if (
				candidate.agent === item.agent &&
				candidate.scope === item.scope &&
				(candidate.projectId ?? null) === (item.projectId ?? null) &&
				(candidate.sshEnvId ?? null) === (item.sshEnvId ?? null)
			) {
				found = candidate;
				break;
			}
		}
		if (!found) {
			return null;
		}
		matched.push(found);
	}
	return matched;
}

interface UseLibrarySyncArgs {
	item: LibraryItem;
	sshEnvs?: SshEnvironment[];
	onRefresh: () => Promise<void>;
	onClose: () => void;
}

interface PreviewVariables {
	itemId: string;
	requestedTargets: SyncSelection[];
	generation: number;
}

interface ApplyVariables {
	itemId: string;
	targets: {
		selection: SyncSelection;
		expectedSha256: string | null | undefined;
	}[];
}

interface UnlinkVariables {
	itemId: string;
	path: string;
	sshEnvId?: string | null;
}

export function useLibrarySync({
	item,
	sshEnvs,
	onRefresh,
	onClose,
}: UseLibrarySyncArgs) {
	const queryClient = useQueryClient();
	const [targetsState, setTargetsState] = useState<SyncSelection[]>([]);
	const inspectGeneration = useRef(0);
	function setTargets(next: SyncSelection[]) {
		inspectGeneration.current += 1;
		setTargetsState(next);
	}
	const [preview, setPreview] = useState<SyncPreview[] | null>(null);
	const [error, setError] = useState("");
	const [results, setResults] = useState<string[]>([]);
	const [deleting, setDeleting] = useState(false);

	const projectsQuery = useQuery({
		queryKey: projectsQueryKey,
		queryFn: projects.list,
		staleTime: 30_000,
	});
	const envsQuery = useQuery({
		queryKey: environmentsQueryKey,
		queryFn: environments.list,
		enabled: sshEnvs === undefined,
		staleTime: 30_000,
	});

	// What the user is looking at: deleting or restoring over a newer content
	// is refused.
	const contentQuery = useQuery({
		queryKey: libraryItemContentQueryKey(item.id),
		queryFn: () => library.read(item.id),
		enabled: !item.sourceMissing,
		refetchOnMount: "always",
		refetchOnWindowFocus: false,
	});
	const current = contentQuery.isError ? undefined : contentQuery.data;

	/** Undefined when the item cannot be read, so it can still be deleted. */
	async function shownContent(itemId: string) {
		// Content cached from before the file vanished would refuse every delete.
		if (item.sourceMissing) return undefined;
		if (current) return current.content;
		try {
			return (await library.read(itemId)).content;
		} catch {
			return undefined;
		}
	}

	const projectList = projectsQuery.data ?? [];
	const resolvedSshEnvs = sshEnvs ?? envsQuery.data ?? [];

	function toggle(option: SyncSelection) {
		inspectGeneration.current += 1;
		const key = selectionKey(option);
		setTargetsState((old) =>
			old.some((value) => selectionKey(value) === key)
				? old.filter((value) => selectionKey(value) !== key)
				: [...old, option],
		);
		setPreview(null);
		setResults([]);
	}

	function setCopyForTarget(option: SyncSelection, copy: boolean) {
		inspectGeneration.current += 1;
		const key = selectionKey(option);
		setTargetsState((old) =>
			old.map((value) =>
				selectionKey(value) === key ? { ...value, copy } : value,
			),
		);
		setPreview(null);
	}

	const previewMutation = useMutation({
		mutationFn: ({ itemId, requestedTargets }: PreviewVariables) =>
			library.preview(itemId, requestedTargets),
		onSuccess: (result, variables) => {
			if (variables.generation !== inspectGeneration.current) {
				return;
			}
			if (!matchPreviewToSelections(variables.requestedTargets, result)) {
				setError(i18n.t("library.previewmismatch"));
				return;
			}
			setPreview(result);
			setError("");
		},
		onError: (err, variables) => {
			if (variables.generation === inspectGeneration.current) {
				setError(library.message(err));
			}
		},
	});

	const applyMutation = useMutation({
		mutationFn: ({ itemId, targets }: ApplyVariables) =>
			library.apply(itemId, targets),
		onSuccess: async (output) => {
			setResults(
				output.map((result) =>
					result.applied
						? i18n.t("library.syncresultapplied", {
								path: result.targetPath,
								strategy: result.strategyUsed,
							})
						: i18n.t("library.syncresultfailed", {
								path: result.targetPath,
								error: library.message(result.error),
							}),
				),
			);
			const appliedCount = output.filter((result) => result.applied).length;
			const failedCount = output.length - appliedCount;
			if (failedCount > 0) {
				toast.error(i18n.t("library.syncfailed", { count: failedCount }));
			} else {
				toast.success(i18n.t("library.syncapplied", { count: appliedCount }));
			}
			setPreview(null);
			await onRefresh();
		},
		onError: (err) => {
			const message = library.message(err);
			setError(message);
			toast.error(message);
			setPreview(null);
			void onRefresh();
		},
		onSettled: () => {
			void invalidateLibraryLinks(queryClient);
		},
	});

	const unlinkMutation = useMutation({
		mutationFn: ({ itemId, path, sshEnvId }: UnlinkVariables) =>
			library.unlink(itemId, path, sshEnvId),
		onMutate: async (variables) => {
			await queryClient.cancelQueries({ queryKey: libraryItemsQueryKey });
			const previous =
				queryClient.getQueryData<LibraryItem[]>(libraryItemsQueryKey);
			if (previous !== undefined) {
				queryClient.setQueryData<LibraryItem[]>(
					libraryItemsQueryKey,
					previous.map((entry) =>
						entry.id === variables.itemId
							? {
									...entry,
									targets: entry.targets.filter(
										(target) =>
											!(
												target.path === variables.path &&
												(target.sshEnvId ?? null) ===
													(variables.sshEnvId ?? null)
											),
									),
								}
							: entry,
					),
				);
			}
			return { previous };
		},
		onError: (err, _variables, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(libraryItemsQueryKey, context.previous);
			}
			const message = library.message(err);
			setError(message);
			toast.error(message);
		},
		onSuccess: async () => {
			toast.success(i18n.t("library.targetunlinked"));
			await onRefresh();
		},
		onSettled: () => {
			void invalidateLibraryLinks(queryClient);
		},
	});

	const deleteMutation = useMutation({
		mutationFn: async (itemId: string) =>
			library.delete(itemId, await shownContent(itemId)),
		onMutate: async (itemId) => {
			await queryClient.cancelQueries({ queryKey: libraryItemsQueryKey });
			const previous =
				queryClient.getQueryData<LibraryItem[]>(libraryItemsQueryKey);
			if (previous !== undefined) {
				queryClient.setQueryData<LibraryItem[]>(
					libraryItemsQueryKey,
					previous.filter((entry) => entry.id !== itemId),
				);
			}
			return { previous };
		},
		onError: (err, _itemId, context) => {
			if (context?.previous !== undefined) {
				queryClient.setQueryData(libraryItemsQueryKey, context.previous);
			}
			const message = library.message(err);
			setError(message);
			toast.error(message);
		},
		onSuccess: async () => {
			toast.success(i18n.t("library.libraryitemdeleted"));
			await onRefresh();
			onClose();
		},
		onSettled: (_data, error, itemId) => {
			const queryKey = libraryItemContentQueryKey(itemId);
			if (error) {
				void queryClient.invalidateQueries({ queryKey });
			} else {
				queryClient.removeQueries({ queryKey });
			}
			void queryClient.invalidateQueries({ queryKey: libraryItemsQueryKey });
			void queryClient.invalidateQueries({
				queryKey: libraryImportCandidatesQueryKey,
			});
		},
	});

	function inspect() {
		const generation = ++inspectGeneration.current;
		previewMutation.mutate({
			itemId: item.id,
			requestedTargets: targetsState,
			generation,
		});
	}

	function apply() {
		if (!preview) return;
		const matched = matchPreviewToSelections(targetsState, preview);
		if (!matched) {
			const message = i18n.t("library.previewmismatch");
			setError(message);
			toast.error(message);
			setPreview(null);
			void onRefresh();
			return;
		}
		applyMutation.mutate({
			itemId: item.id,
			targets: matched.map((selection, index) => ({
				selection,
				expectedSha256: preview[index]?.expectedSha256,
			})),
		});
	}

	function unlink(path: string, sshEnvId?: string | null) {
		unlinkMutation.mutate({ itemId: item.id, path, sshEnvId });
	}

	function remove() {
		deleteMutation.mutate(item.id);
	}

	const busy = previewMutation.isPending || applyMutation.isPending;

	return {
		projectList,
		resolvedSshEnvs,
		targets: targetsState,
		setTargets,
		preview,
		setPreview,
		error,
		results,
		deleting,
		setDeleting,
		busy,
		toggle,
		setCopyForTarget,
		inspect,
		apply,
		unlink,
		remove,
		current,
	};
}
