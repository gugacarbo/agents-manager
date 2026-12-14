import type {
	Category,
	ImportConflictAction,
	ImportSourceKind,
	LibraryImportCandidate,
	LibraryImportSelection,
} from "@/lib/ipc/library";
import { CATEGORY_LABEL_KEYS, type CategoryLabelKey } from "./library-utils";

export type ImportCategoryFilter = "all" | Category;
export type ImportAgentFilter = "all" | LibraryImportCandidate["agent"];
export type ImportSourceFilter = "all" | ImportSourceKind;

export interface ImportFilters {
	category: ImportCategoryFilter;
	agent: ImportAgentFilter;
	source: ImportSourceFilter;
	query: string;
}

export interface CandidateDraft {
	selected: boolean;
	conflictAction: ImportConflictAction;
	customName: string;
}

export const DEFAULT_IMPORT_FILTERS: ImportFilters = {
	category: "all",
	agent: "all",
	source: "all",
	query: "",
};

function slugifyLibraryName(name: string): string {
	return name
		.trim()
		.toLowerCase()
		.replace(/[^a-z0-9_-]/g, "-")
		.replace(/^-+|-+$/g, "");
}

export function createInitialDrafts(
	candidates: LibraryImportCandidate[],
): Record<string, CandidateDraft> {
	const drafts: Record<string, CandidateDraft> = {};
	for (const candidate of candidates) {
		drafts[candidate.candidateId] = {
			selected: false,
			conflictAction:
				candidate.conflictStatus === "existing" ? "skip" : "overwrite",
			customName: candidate.name,
		};
	}
	return drafts;
}

export function getDraft(
	drafts: Record<string, CandidateDraft>,
	candidate: LibraryImportCandidate,
): CandidateDraft {
	return (
		drafts[candidate.candidateId] ?? {
			selected: false,
			conflictAction:
				candidate.conflictStatus === "existing" ? "skip" : "overwrite",
			customName: candidate.name,
		}
	);
}

export function filterCandidates(
	candidates: LibraryImportCandidate[],
	filters: ImportFilters,
): LibraryImportCandidate[] {
	const needle = filters.query.trim().toLowerCase();
	return candidates.filter((candidate) => {
		if (filters.category !== "all" && candidate.category !== filters.category) {
			return false;
		}
		if (filters.agent !== "all" && candidate.agent !== filters.agent) {
			return false;
		}
		if (filters.source !== "all" && candidate.sourceKind !== filters.source) {
			return false;
		}
		if (needle) {
			const haystack = [
				candidate.name,
				candidate.sourceLabel,
				candidate.sourcePath,
				candidate.mcpServerName ?? "",
			]
				.join(" ")
				.toLowerCase();
			if (!haystack.includes(needle)) {
				return false;
			}
		}
		return true;
	});
}

function effectiveCandidateName(
	candidate: LibraryImportCandidate,
	draft: CandidateDraft,
): string {
	return draft.conflictAction === "rename"
		? draft.customName.trim()
		: candidate.name;
}

function effectiveTargetItemId(
	candidate: LibraryImportCandidate,
	draft: CandidateDraft,
): string | null {
	if (draft.conflictAction !== "rename") {
		return candidate.targetItemId;
	}
	const slug = slugifyLibraryName(draft.customName);
	if (!slug) {
		return null;
	}
	return candidate.category === "settings"
		? `settings--${candidate.agent}--${slug}`
		: `${candidate.category}--${slug}`;
}

export function findDuplicateCandidateIds(
	candidates: LibraryImportCandidate[],
	drafts: Record<string, CandidateDraft>,
): Set<string> {
	const groups = new Map<string, string[]>();
	for (const candidate of candidates) {
		const draft = getDraft(drafts, candidate);
		if (!draft.selected || draft.conflictAction === "skip") {
			continue;
		}
		const targetId = effectiveTargetItemId(candidate, draft);
		if (!targetId) {
			continue;
		}
		const existing = groups.get(targetId);
		if (existing) {
			existing.push(candidate.candidateId);
		} else {
			groups.set(targetId, [candidate.candidateId]);
		}
	}
	const duplicates = new Set<string>();
	for (const ids of groups.values()) {
		if (ids.length >= 2) {
			for (const id of ids) {
				duplicates.add(id);
			}
		}
	}
	return duplicates;
}

export function hasInvalidRename(
	candidates: LibraryImportCandidate[],
	drafts: Record<string, CandidateDraft>,
): boolean {
	return candidates.some((candidate) => {
		const draft = getDraft(drafts, candidate);
		if (!draft.selected || draft.conflictAction !== "rename") {
			return false;
		}
		return slugifyLibraryName(draft.customName).length === 0;
	});
}

export function buildImportSelections(
	candidates: LibraryImportCandidate[],
	drafts: Record<string, CandidateDraft>,
	confirmLiteralSecrets: boolean,
): LibraryImportSelection[] {
	const selections: LibraryImportSelection[] = [];
	for (const candidate of candidates) {
		const draft = getDraft(drafts, candidate);
		if (!draft.selected) {
			continue;
		}
		selections.push({
			candidateId: candidate.candidateId,
			category: candidate.category,
			agent: candidate.category === "settings" ? candidate.agent : undefined,
			name: effectiveCandidateName(candidate, draft),
			sourceKind: candidate.sourceKind,
			sourcePath: candidate.sourcePath,
			projectId: candidate.projectId ?? null,
			sshEnvId: candidate.sshEnvId ?? null,
			mcpServerName: candidate.mcpServerName ?? null,
			conflictAction: draft.conflictAction,
			confirmLiteralSecrets: candidate.hasLiteralSecrets
				? confirmLiteralSecrets
				: undefined,
			sourceSha256: candidate.sourceSha256 ?? null,
		});
	}
	return selections;
}

export function formatAgentLabel(
	agent: LibraryImportCandidate["agent"],
): string {
	switch (agent) {
		case "claude-code":
			return "Claude Code";
		case "codex":
			return "Codex";
		case "antigravity":
			return "Antigravity";
	}
}

export function getCategoryLabelKey(category: Category): CategoryLabelKey {
	return CATEGORY_LABEL_KEYS[category];
}

export type ImportSourceLabel =
	| { labelKey: "library.global" }
	| { labelKey: "library.importsourceproject"; name: string }
	| { labelKey: "library.importsourceshh"; name: string };

export function getImportSourceLabel(
	candidate: LibraryImportCandidate,
): ImportSourceLabel {
	switch (candidate.sourceKind) {
		case "global":
			return { labelKey: "library.global" };
		case "project":
			return {
				labelKey: "library.importsourceproject",
				name: candidate.sourceLabel,
			};
		case "ssh":
			return {
				labelKey: "library.importsourceshh",
				name: candidate.sourceLabel,
			};
	}
}
