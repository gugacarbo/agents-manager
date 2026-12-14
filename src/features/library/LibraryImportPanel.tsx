import { useTranslation } from "react-i18next";
import { EmptyState, LoadingState } from "@/components/patterns";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { LibraryImportFilters } from "./LibraryImportFilters";
import { LibraryImportFooter } from "./LibraryImportFooter";
import { LibraryImportRow } from "./LibraryImportRow";
import { LibraryImportSummary } from "./LibraryImportSummary";
import { getDraft } from "./library-import-utils";
import { useLibraryImportPanel } from "./use-library-import-panel";

interface LibraryImportPanelProps {
	onClose: () => void;
	onImported: () => Promise<void>;
}

export function LibraryImportPanel({
	onClose,
	onImported,
}: LibraryImportPanelProps) {
	const { t } = useTranslation();
	const {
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
	} = useLibraryImportPanel(onImported);

	return (
		<section
			aria-label={t("library.importfromagents")}
			className="space-y-4 rounded-lg border border-border bg-card p-4"
		>
			<div className="flex flex-wrap items-center justify-between gap-2">
				<div>
					<h2 className="font-semibold text-foreground">
						{t("library.importfromagents")}
					</h2>
					<p className="text-xs text-muted-foreground">
						{t("library.copyconfigurationsfromlocalagents")}
					</p>
				</div>
				<Button variant="outline" size="sm" onClick={onClose}>
					{t("library.close")}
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

			{warnings.length > 0 ? (
				<Alert>
					<AlertDescription>
						<p className="font-medium">{t("library.discoverywarnings")}</p>
						<ul className="list-disc space-y-1 pl-4">
							{warnings.map((warning) => (
								<li
									key={`${warning.sourceLabel}:${warning.sourcePath}:${warning.message}`}
								>
									{warning.sourceLabel}
									{warning.sourcePath ? ` (${warning.sourcePath})` : ""}:{" "}
									{warning.message}
								</li>
							))}
						</ul>
					</AlertDescription>
				</Alert>
			) : null}

			{loading ? (
				<LoadingState message={t("library.scanningagents")} />
			) : candidates.length === 0 ? (
				<EmptyState
					title={t("library.noconfigurationsdiscovered")}
					description={t("library.noimportableconfigurationsdescription")}
				/>
			) : visibleCandidates.length === 0 ? (
				<EmptyState
					title={t("library.nomatchingconfigurations")}
					description={t("library.nomatchingconfigurationsdescription")}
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

			<LibraryImportFooter
				selectedCount={selectedCandidates.length}
				visibleCount={visibleCandidates.length}
				canSubmit={canSubmit}
				importing={importing}
				onRunImport={() => void runImport()}
				onClose={onClose}
			/>
		</section>
	);
}
