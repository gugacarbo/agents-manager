import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { i18n } from "@/lib/i18n";
import { environments, type SshEnvironment } from "@/lib/ipc/environments";
import {
	type LibraryItem,
	library,
	type SyncPreview,
	type SyncSelection,
} from "@/lib/ipc/library";
import { type Project, projects } from "@/lib/ipc/projects";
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

export function useLibrarySync({
	item,
	sshEnvs,
	onRefresh,
	onClose,
}: UseLibrarySyncArgs) {
	const [projectList, setProjectList] = useState<Project[]>([]);
	const [loadedSshEnvs, setLoadedSshEnvs] = useState<SshEnvironment[]>([]);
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
	const [busy, setBusy] = useState(false);

	const resolvedSshEnvs = sshEnvs ?? loadedSshEnvs;

	useEffect(() => {
		let active = true;
		Promise.all([
			projects.list().catch(() => [] as Project[]),
			sshEnvs !== undefined
				? Promise.resolve(sshEnvs)
				: environments.list().catch(() => [] as SshEnvironment[]),
		]).then(([nextProjects, nextEnvs]) => {
			if (!active) return;
			setProjectList(nextProjects);
			if (sshEnvs === undefined) {
				setLoadedSshEnvs(nextEnvs);
			}
		});
		return () => {
			active = false;
		};
	}, [sshEnvs]);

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

	async function inspect() {
		const generation = ++inspectGeneration.current;
		const requestedTargets = targetsState;
		setBusy(true);
		try {
			const result = await library.preview(item.id, requestedTargets);
			if (generation !== inspectGeneration.current) {
				return;
			}
			if (!matchPreviewToSelections(requestedTargets, result)) {
				throw new Error(i18n.t("library.previewmismatch"));
			}
			setPreview(result);
			setError("");
		} catch (err) {
			if (generation === inspectGeneration.current) {
				setError(library.message(err));
			}
		} finally {
			if (generation === inspectGeneration.current) {
				setBusy(false);
			}
		}
	}

	async function apply() {
		if (!preview) return;
		setBusy(true);
		try {
			const matched = matchPreviewToSelections(targetsState, preview);
			if (!matched) {
				throw new Error(i18n.t("library.previewmismatch"));
			}
			const output = await library.apply(
				item.id,
				matched.map((selection, index) => ({
					selection,
					expectedSha256: preview[index]?.expectedSha256,
				})),
			);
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
		} catch (err) {
			const message = library.message(err);
			setError(message);
			toast.error(message);
			setPreview(null);
			void onRefresh();
		} finally {
			setBusy(false);
		}
	}

	async function unlink(path: string, sshEnvId?: string | null) {
		try {
			await library.unlink(item.id, path, sshEnvId);
			toast.success(i18n.t("library.targetunlinked"));
			await onRefresh();
		} catch (err) {
			const message = library.message(err);
			setError(message);
			toast.error(message);
		}
	}

	async function remove() {
		try {
			await library.delete(item.id);
			toast.success(i18n.t("library.libraryitemdeleted"));
			await onRefresh();
			onClose();
		} catch (err) {
			const message = library.message(err);
			setError(message);
			toast.error(message);
		}
	}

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
	};
}
