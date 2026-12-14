import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { i18n } from "@/lib/i18n";
import { errorCode } from "@/lib/ipc/ipc-errors";
import { type Project, projects } from "@/lib/ipc/projects";

/**
 * State and actions for `ProjectsPage`: listing, add (with idempotent
 * duplicate handling), and remove (with idempotent NotFound handling).
 * Extracted from the page component to keep it under the component-size
 * guard; behaviour is unchanged.
 */
export function useProjectsPage(preview: boolean) {
	const [items, setItems] = useState<Project[]>([]);
	const [path, setPath] = useState("");
	const [error, setError] = useState("");
	const [loading, setLoading] = useState(true);
	useEffect(() => {
		if (preview) return;
		let active = true;
		projects
			.list()
			.then((data) => {
				if (active) setItems(data);
			})
			.catch((err) => {
				if (active) setError(projects.message(err));
			})
			.finally(() => {
				if (active) setLoading(false);
			});
		return () => {
			active = false;
		};
	}, [preview]);
	// Synchronous guards: state updates alone cannot stop a double
	// submit/remove fired twice in the same tick, which used to surface
	// as a spurious error after the first (successful) operation.
	const pendingRef = useRef(false);
	const [pending, setPending] = useState(false);
	const [highlightedId, setHighlightedId] = useState<string | null>(null);

	function duplicateRootPathOf(err: unknown): string | null {
		if (typeof err !== "object" || err === null) return null;
		const value = (err as { duplicateRootPath?: unknown }).duplicateRootPath;
		return typeof value === "string" && value.length > 0 ? value : null;
	}

	async function handleDuplicate(err: unknown) {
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
		let current = items;
		try {
			current = await projects.list();
			setItems(current);
		} catch {
			// Fall through with the stale list; highlight by id/path below.
			current = items;
		}
		const existing =
			(duplicateRootPath !== null
				? current.find((project) => project.rootPath === duplicateRootPath)
				: undefined) ??
			current.find(
				(project) =>
					typeof duplicateId === "string" && project.id === duplicateId,
			) ??
			current.find((project) => project.rootPath === path.trim());
		if (existing) {
			setHighlightedId(existing.id);
			setError("");
			toast.success(
				i18n.t("projects.alreadyregistered", { name: existing.name }),
			);
		} else {
			setError(projects.message(err));
		}
	}

	async function add(event: React.FormEvent) {
		event.preventDefault();
		if (pendingRef.current) return;
		pendingRef.current = true;
		setPending(true);
		try {
			const item = await projects.register(path.trim());
			setItems((old) => [
				...old.filter((project) => project.id !== item.id),
				item,
			]);
			setHighlightedId(item.id);
			setPath("");
			setError("");
			toast.success(i18n.t("projects.projectadded"));
		} catch (err) {
			if (errorCode(err) === "DuplicateProject") await handleDuplicate(err);
			else setError(projects.message(err));
		} finally {
			pendingRef.current = false;
			setPending(false);
		}
	}

	async function remove(id: string) {
		if (pendingRef.current) return;
		pendingRef.current = true;
		setPending(true);
		try {
			await projects.remove(id);
			setItems((old) => old.filter((project) => project.id !== id));
			setHighlightedId((current) => (current === id ? null : current));
			setError("");
			toast.success(i18n.t("projects.projectremoved"));
		} catch (err) {
			// Idempotent success: already removed (e.g. a duplicate remove
			// raced the first one) — drop it locally without an error.
			if (errorCode(err) === "NotFound") {
				setItems((old) => old.filter((project) => project.id !== id));
				setHighlightedId((current) => (current === id ? null : current));
				setError("");
				toast.success(i18n.t("projects.projectremoved"));
			} else setError(projects.message(err));
		} finally {
			pendingRef.current = false;
			setPending(false);
		}
	}

	return {
		items,
		path,
		setPath,
		error,
		loading,
		pending,
		highlightedId,
		add,
		remove,
	};
}
