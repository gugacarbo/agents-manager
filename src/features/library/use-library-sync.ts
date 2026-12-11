import { useEffect, useState } from "react";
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
	const [targets, setTargets] = useState<SyncSelection[]>([]);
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
		const key = selectionKey(option);
		setTargets((old) =>
			old.some((value) => selectionKey(value) === key)
				? old.filter((value) => selectionKey(value) !== key)
				: [...old, option],
		);
		setPreview(null);
		setResults([]);
	}

	function setCopyForTarget(option: SyncSelection, copy: boolean) {
		const key = selectionKey(option);
		setTargets((old) =>
			old.map((value) =>
				selectionKey(value) === key ? { ...value, copy } : value,
			),
		);
		setPreview(null);
	}

	async function inspect() {
		setBusy(true);
		try {
			const result = await library.preview(item.id, targets);
			if (
				result.length !== targets.length ||
				result.some(
					(value, index) =>
						value.agent !== targets[index]?.agent ||
						value.scope !== targets[index]?.scope ||
						(value.sshEnvId ?? null) !== (targets[index]?.sshEnvId ?? null),
				)
			) {
				throw new Error(
					"The preview did not match the selected destinations. Please try again.",
				);
			}
			setPreview(result);
			setError("");
		} catch (err) {
			setError(library.message(err));
		} finally {
			setBusy(false);
		}
	}

	async function apply() {
		if (!preview) return;
		setBusy(true);
		try {
			const output = await library.apply(
				item.id,
				targets.map((selection, index) => {
					const previewItem = preview[index];
					if (!previewItem) {
						throw new Error("Missing preview for destination.");
					}
					return { selection, expectedSha256: previewItem.expectedSha256 };
				}),
			);
			setResults(
				output.map(
					(result) =>
						`${result.targetPath}: ${result.applied ? `Applied (${result.strategyUsed})` : `Failed: ${library.message(result.error)}`}`,
				),
			);
			const appliedCount = output.filter((result) => result.applied).length;
			const failedCount = output.length - appliedCount;
			if (failedCount > 0) {
				toast.error(`Sync failed for ${failedCount} destination(s).`);
			} else {
				toast.success(`Applied sync to ${appliedCount} destination(s).`);
			}
			setPreview(null);
			await onRefresh();
		} catch (err) {
			const message = library.message(err);
			setError(message);
			toast.error(message);
		} finally {
			setBusy(false);
		}
	}

	async function unlink(path: string) {
		try {
			await library.unlink(item.id, path);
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
		targets,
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
