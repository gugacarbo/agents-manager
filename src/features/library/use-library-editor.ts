import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { toast } from "sonner";
import type { LibraryItemContent } from "@/bindings/tauri";
import { i18n } from "@/lib/i18n";
import { errorCode } from "@/lib/ipc/ipc-errors";
import {
	type AgentKind,
	type Category,
	type LibraryItem,
	library,
	libraryImportCandidatesQueryKey,
	libraryItemContentQueryKey,
	libraryItemsQueryKey,
} from "@/lib/ipc/library";

// Stable reference: a fresh [] per render re-creates the editor view on every keystroke.
const EMPTY_SPANS: never[] = [];

interface UseLibraryEditorArgs {
	item: LibraryItem | null;
	onSaved: () => Promise<void>;
}

/**
 * State, content query, and optimistic save mutation for `LibraryEditor`.
 */
export function useLibraryEditor({ item, onSaved }: UseLibraryEditorArgs) {
	const queryClient = useQueryClient();
	const [name, setName] = useState(item?.name ?? "");
	const [category, setCategory] = useState<Category>(item?.category ?? "mcps");
	const [agent, setAgent] = useState<AgentKind | "">(item?.agent ?? "");
	const [draftContent, setDraftContent] = useState<string | null>(null);
	// The stored content the draft started from, even if a refetch replaces it.
	const [draftBase, setDraftBase] = useState<string>();
	const [reveal, setReveal] = useState(false);
	const [confirmed, setConfirmed] = useState(false);
	const [needsConfirmation, setNeedsConfirmation] = useState(false);
	const [error, setError] = useState("");

	const itemQuery = useQuery({
		queryKey: libraryItemContentQueryKey(item?.id ?? ""),
		queryFn: () => library.read(item?.id ?? ""),
		// A refetch also tells the backend this content was seen, which would hide
		// a conflict from a draft that was written over the older content.
		enabled: item !== null && draftContent === null,
		staleTime: 30_000,
		// Saving overwrites the file, so never edit a cached copy.
		refetchOnMount: "always",
	});

	const content = draftContent ?? itemQuery.data?.content ?? "";
	const spans = itemQuery.data?.secretSpans ?? EMPTY_SPANS;
	const displayError =
		error || (itemQuery.error ? library.message(itemQuery.error) : "");

	const saveMutation = useMutation({
		mutationFn: (request: Parameters<typeof library.save>[0]) =>
			library.save(request),
		onMutate: async (variables) => {
			if (!variables.itemId) {
				return { previous: undefined, contentKey: null };
			}
			const contentKey = libraryItemContentQueryKey(variables.itemId);
			await queryClient.cancelQueries({ queryKey: contentKey });
			const previous = queryClient.getQueryData<LibraryItemContent>(contentKey);
			if (previous !== undefined) {
				queryClient.setQueryData<LibraryItemContent>(contentKey, {
					...previous,
					content: variables.content,
				});
			}
			return { previous, contentKey };
		},
		onError: (err, _variables, context) => {
			if (context?.contentKey && context.previous !== undefined) {
				queryClient.setQueryData(context.contentKey, context.previous);
			}
			if (errorCode(err) === "SecretConfirmationRequired") {
				setNeedsConfirmation(true);
				setError("");
			} else {
				setError(library.message(err));
			}
		},
		onSuccess: async () => {
			toast.success(i18n.t("library.libraryitemsaved"));
			await onSaved();
		},
		onSettled: (data, _error, variables) => {
			const itemId = data?.id ?? variables.itemId;
			if (itemId) {
				void queryClient.invalidateQueries({
					queryKey: libraryItemContentQueryKey(itemId),
				});
			}
			void queryClient.invalidateQueries({ queryKey: libraryItemsQueryKey });
			void queryClient.invalidateQueries({
				queryKey: libraryImportCandidatesQueryKey,
			});
		},
	});

	// An existing item is editable only once its current content has arrived.
	const loaded =
		item === null ||
		(itemQuery.isFetchedAfterMount &&
			!itemQuery.isError &&
			itemQuery.data !== undefined);

	const dirty =
		name !== (item?.name ?? "") ||
		(draftContent !== null && draftContent !== (itemQuery.data?.content ?? ""));

	function save() {
		setError("");
		saveMutation.mutate({
			itemId: item?.id,
			category,
			agent: category === "settings" ? agent || undefined : undefined,
			name,
			content,
			confirmLiteralSecrets: confirmed,
			baseContent: item ? (draftBase ?? itemQuery.data?.content) : undefined,
		});
	}

	return {
		loaded,
		dirty,
		name,
		setName,
		category,
		setCategory,
		agent,
		setAgent,
		content,
		spans,
		setDraftContent: (value: string) => {
			setDraftBase((current) => current ?? itemQuery.data?.content);
			setDraftContent(value);
		},
		reveal,
		setReveal,
		confirmed,
		setConfirmed,
		needsConfirmation,
		error: displayError,
		saving: saveMutation.isPending,
		save,
	};
}
