import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	type LibraryImportResult,
	library,
	libraryImportCandidatesQueryKey,
	libraryItemsQueryKey,
} from "@/lib/ipc/library";
import {
	buildImportSelections,
	type CandidateDraft,
	createInitialDrafts,
	DEFAULT_IMPORT_FILTERS,
	filterCandidates,
	findDuplicateCandidateIds,
	getDraft,
	hasInvalidRename,
	type ImportFilters,
} from "./library-import-utils";

/**
 * State and actions for `LibraryImportPanel`: candidate scan, draft
 * selection/editing, derived filtering/validation and the import run.
 * Extracted from the panel component to keep it under the component-size
 * guard; behaviour is unchanged.
 */
export function useLibraryImportPanel(onImported: () => Promise<void>) {
	const { t } = useTranslation();
	const queryClient = useQueryClient();
	const [drafts, setDrafts] = useState<Record<string, CandidateDraft>>({});
	const [filters, setFilters] = useState<ImportFilters>(DEFAULT_IMPORT_FILTERS);
	const [manualScanning, setManualScanning] = useState(false);
	const [error, setError] = useState("");
	const [confirmSecrets, setConfirmSecrets] = useState(false);
	const [result, setResult] = useState<LibraryImportResult | null>(null);

	const discoverQuery = useQuery({
		queryKey: libraryImportCandidatesQueryKey,
		queryFn: library.discoverImportCandidates,
		staleTime: 30_000,
	});

	const candidates = discoverQuery.data?.candidates ?? [];
	const warnings = discoverQuery.data?.warnings ?? [];
	const loading = discoverQuery.isPending || manualScanning;
	const displayError =
		error || (discoverQuery.error ? library.message(discoverQuery.error) : "");

	useEffect(() => {
		if (discoverQuery.data) {
			setDrafts(createInitialDrafts(discoverQuery.data.candidates));
		}
	}, [discoverQuery.data]);

	const { refetch } = discoverQuery;

	const scan = useCallback(async () => {
		setManualScanning(true);
		setError("");
		setResult(null);
		setConfirmSecrets(false);
		try {
			await refetch();
		} finally {
			setManualScanning(false);
		}
	}, [refetch]);

	const importMutation = useMutation({
		mutationFn: (selections: Parameters<typeof library.importItems>[0]) =>
			library.importItems(selections),
		onSuccess: async (summary) => {
			setResult(summary);
			const savedCount = summary.importedCount + summary.overwrittenCount;
			if (savedCount > 0) {
				toast.success(t("library.importpulled", { count: savedCount }));
				await onImported();
			} else if (summary.failedCount > 0) {
				toast.error(
					t("library.importpullfailed", { count: summary.failedCount }),
				);
			}
		},
		onError: (err) => {
			setError(library.message(err));
		},
		onSettled: () => {
			void queryClient.invalidateQueries({ queryKey: libraryItemsQueryKey });
			void queryClient.invalidateQueries({
				queryKey: libraryImportCandidatesQueryKey,
			});
		},
	});

	const importing = importMutation.isPending;

	const visibleCandidates = useMemo(
		() => filterCandidates(candidates, filters),
		[candidates, filters],
	);

	const selectedCandidates = useMemo(
		() => candidates.filter((c) => getDraft(drafts, c).selected),
		[candidates, drafts],
	);

	const duplicateIds = useMemo(
		() => findDuplicateCandidateIds(candidates, drafts),
		[candidates, drafts],
	);

	const invalidRename = useMemo(
		() => hasInvalidRename(candidates, drafts),
		[candidates, drafts],
	);

	const hasSelectedSecrets = useMemo(
		() =>
			selectedCandidates.some((c) => {
				const draft = getDraft(drafts, c);
				return draft.conflictAction !== "skip" && c.hasLiteralSecrets;
			}),
		[selectedCandidates, drafts],
	);

	function updateDraft(candidateId: string, next: CandidateDraft) {
		setDrafts((prev) => ({ ...prev, [candidateId]: next }));
	}

	function selectAllVisible() {
		setDrafts((prev) => {
			const next = { ...prev };
			for (const candidate of visibleCandidates) {
				next[candidate.candidateId] = {
					...getDraft(prev, candidate),
					selected: true,
				};
			}
			return next;
		});
	}

	function clearSelection() {
		setDrafts((prev) => {
			const next = { ...prev };
			for (const candidate of candidates) {
				next[candidate.candidateId] = {
					...getDraft(prev, candidate),
					selected: false,
				};
			}
			return next;
		});
		setConfirmSecrets(false);
	}

	function runImport() {
		setError("");
		const selections = buildImportSelections(
			candidates,
			drafts,
			confirmSecrets,
		);
		importMutation.mutate(selections);
	}

	const canSubmit =
		!loading &&
		!importing &&
		selectedCandidates.length > 0 &&
		duplicateIds.size === 0 &&
		!invalidRename &&
		(!hasSelectedSecrets || confirmSecrets);

	return {
		candidates,
		warnings,
		drafts,
		filters,
		setFilters,
		loading,
		importing,
		error: displayError,
		confirmSecrets,
		setConfirmSecrets,
		result,
		scan,
		visibleCandidates,
		selectedCandidates,
		duplicateIds,
		invalidRename,
		hasSelectedSecrets,
		updateDraft,
		selectAllVisible,
		clearSelection,
		runImport,
		canSubmit,
	};
}
