import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	type LibraryImportCandidate,
	type LibraryImportResult,
	type LibraryImportWarning,
	library,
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
	const [candidates, setCandidates] = useState<LibraryImportCandidate[]>([]);
	const [warnings, setWarnings] = useState<LibraryImportWarning[]>([]);
	const [drafts, setDrafts] = useState<Record<string, CandidateDraft>>({});
	const [filters, setFilters] = useState<ImportFilters>(DEFAULT_IMPORT_FILTERS);
	const [loading, setLoading] = useState(true);
	const [importing, setImporting] = useState(false);
	const [error, setError] = useState("");
	const [confirmSecrets, setConfirmSecrets] = useState(false);
	const [result, setResult] = useState<LibraryImportResult | null>(null);

	const scan = useCallback(async () => {
		setLoading(true);
		setWarnings([]);
		setError("");
		setResult(null);
		setConfirmSecrets(false);
		try {
			const discovered = await library.discoverImportCandidates();
			setCandidates(discovered.candidates);
			setWarnings(discovered.warnings);
			setDrafts(createInitialDrafts(discovered.candidates));
		} catch (err) {
			setError(library.message(err));
		} finally {
			setLoading(false);
		}
	}, []);

	useEffect(() => {
		void scan();
	}, [scan]);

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

	async function runImport() {
		setImporting(true);
		setError("");
		try {
			const selections = buildImportSelections(
				candidates,
				drafts,
				confirmSecrets,
			);
			const summary = await library.importItems(selections);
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
		} catch (err) {
			setError(library.message(err));
		} finally {
			setImporting(false);
		}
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
		error,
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
