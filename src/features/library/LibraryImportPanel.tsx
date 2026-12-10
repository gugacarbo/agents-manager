import { useCallback, useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { EmptyState, LoadingState } from "@/components/patterns";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import {
	type LibraryImportCandidate,
	type LibraryImportResult,
	library,
} from "@/lib/ipc/library";
import { LibraryImportFilters } from "./LibraryImportFilters";
import { LibraryImportRow } from "./LibraryImportRow";
import { LibraryImportSummary } from "./LibraryImportSummary";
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

interface LibraryImportPanelProps {
	onClose: () => void;
	onImported: () => Promise<void>;
}

export function LibraryImportPanel({
	onClose,
	onImported,
}: LibraryImportPanelProps) {
	const [candidates, setCandidates] = useState<LibraryImportCandidate[]>([]);
	const [drafts, setDrafts] = useState<Record<string, CandidateDraft>>({});
	const [filters, setFilters] = useState<ImportFilters>(DEFAULT_IMPORT_FILTERS);
	const [loading, setLoading] = useState(true);
	const [importing, setImporting] = useState(false);
	const [error, setError] = useState("");
	const [confirmSecrets, setConfirmSecrets] = useState(false);
	const [result, setResult] = useState<LibraryImportResult | null>(null);

	const scan = useCallback(async () => {
		setLoading(true);
		setError("");
		setResult(null);
		setConfirmSecrets(false);
		try {
			const discovered = await library.discoverImportCandidates();
			setCandidates(discovered);
			setDrafts(createInitialDrafts(discovered));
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
				toast.success(`Pulled ${savedCount} item(s) into library.`);
				await onImported();
			} else if (summary.failedCount > 0) {
				toast.error(`Failed to pull ${summary.failedCount} item(s).`);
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

	return (
		<section
			aria-label="Import from agents"
			className="space-y-4 rounded-lg border border-border bg-card p-4"
		>
			<div className="flex flex-wrap items-center justify-between gap-2">
				<div>
					<h2 className="font-semibold text-foreground">Import from agents</h2>
					<p className="text-xs text-muted-foreground">
						Copy configurations from local agents, registered projects, and
						connected SSH environments into your shared library without linking
						source files.
					</p>
				</div>
				<Button variant="outline" size="sm" onClick={onClose}>
					Close
				</Button>
			</div>

			<LibraryImportFilters
				filters={filters}
				onChange={setFilters}
				visibleCount={visibleCandidates.length}
				selectedCount={selectedCandidates.length}
				loading={loading}
				onSelectAllVisible={selectAllVisible}
				onClearSelection={clearSelection}
				onRefresh={() => void scan()}
			/>

			{error && (
				<Alert variant="destructive">
					<AlertDescription>{error}</AlertDescription>
				</Alert>
			)}

			{loading ? (
				<LoadingState message="Scanning agent configurations…" />
			) : candidates.length === 0 ? (
				<EmptyState
					title="No configurations discovered"
					description="No importable agent configurations were found across global scopes, registered projects, or connected SSH environments."
				/>
			) : visibleCandidates.length === 0 ? (
				<EmptyState
					title="No matching configurations"
					description="Try adjusting the category, agent, source, or search filters to see available items."
				/>
			) : (
				<ul className="divide-y divide-border rounded-lg border border-border bg-card">
					{visibleCandidates.map((candidate) => (
						<LibraryImportRow
							key={candidate.candidateId}
							candidate={candidate}
							draft={getDraft(drafts, candidate)}
							isDuplicate={duplicateIds.has(candidate.candidateId)}
							onChange={(next) => updateDraft(candidate.candidateId, next)}
						/>
					))}
				</ul>
			)}

			<LibraryImportSummary
				hasDuplicates={duplicateIds.size > 0}
				invalidRename={invalidRename}
				hasSelectedSecrets={hasSelectedSecrets}
				confirmSecrets={confirmSecrets}
				onConfirmSecretsChange={setConfirmSecrets}
				result={result}
			/>

			<div className="flex flex-wrap items-center justify-between gap-2">
				<p className="text-xs text-muted-foreground">
					{selectedCandidates.length} selected · {visibleCandidates.length}{" "}
					shown
				</p>
				<div className="flex gap-2">
					<Button
						variant="outline"
						disabled={!canSubmit}
						onClick={() => void runImport()}
					>
						{importing ? <Spinner aria-hidden="true" /> : null}
						{importing ? "Importing…" : "Import selected"}
					</Button>
					<Button variant="outline" onClick={onClose}>
						Cancel
					</Button>
				</div>
			</div>
		</section>
	);
}
