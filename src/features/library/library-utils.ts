import { useEffect, useState } from "react";
import type { SshEnvironment } from "@/lib/ipc/environments";
import type {
	Category,
	LibraryItem,
	LibrarySourceConfig,
} from "@/lib/ipc/library";

export type CategoryFilter = "all" | Category;

export const CATEGORY_OPTIONS: { value: CategoryFilter; label: string }[] = [
	{ value: "all", label: "All" },
	{ value: "mcps", label: "MCPs" },
	{ value: "skills", label: "Skills" },
	{ value: "rules", label: "Rules" },
	{ value: "settings", label: "Settings" },
];

export function filterLibraryItems(
	items: LibraryItem[],
	categoryFilter: CategoryFilter,
	searchQuery: string,
): LibraryItem[] {
	const needle = searchQuery.trim().toLowerCase();
	return items.filter((item) => {
		if (categoryFilter !== "all" && item.category !== categoryFilter) {
			return false;
		}
		if (!needle) {
			return true;
		}
		return (
			item.name.toLowerCase().includes(needle) ||
			item.sourcePath.toLowerCase().includes(needle) ||
			(item.agent ?? "").toLowerCase().includes(needle)
		);
	});
}

export function formatSourceBadge(
	source: LibrarySourceConfig | null,
	sshEnvs: SshEnvironment[],
): string | null {
	if (!source) {
		return null;
	}
	if (source.kind === "ssh") {
		const envName =
			sshEnvs.find((env) => env.id === source.sshEnvId)?.name ??
			source.sshEnvId ??
			"SSH";
		return `SSH: ${envName}:${source.remotePath ?? ""}`;
	}
	return `Local: ${source.localPath || "default"}`;
}

export function summarizeTargetDrift(targets: LibraryItem["targets"]): {
	label: string;
	tone: "muted" | "destructive" | "default" | "success";
} {
	if (targets.length === 0) {
		return { label: "Unlinked", tone: "muted" };
	}
	if (targets.some((target) => target.status === "broken-symlink")) {
		return { label: "Broken symlink", tone: "destructive" };
	}
	if (
		targets.some(
			(target) => target.status === "drifted" || target.status === "not-linked",
		)
	) {
		return { label: "Drifted", tone: "default" };
	}
	return { label: "In sync", tone: "success" };
}

export function useIsDesktopWorkspace(): boolean {
	const [isDesktop, setIsDesktop] = useState(() => {
		if (typeof window === "undefined") {
			return true;
		}
		if (typeof window.matchMedia === "function") {
			return window.matchMedia("(min-width: 900px)")?.matches ?? true;
		}
		return window.innerWidth >= 900;
	});

	useEffect(() => {
		if (
			typeof window === "undefined" ||
			typeof window.matchMedia !== "function"
		) {
			return;
		}
		const query = window.matchMedia("(min-width: 900px)");
		if (!query) {
			return;
		}
		setIsDesktop(query.matches);
		const onChange = (event: MediaQueryListEvent) => {
			setIsDesktop(event.matches);
		};
		if (typeof query.addEventListener === "function") {
			query.addEventListener("change", onChange);
			return () => query.removeEventListener("change", onChange);
		}
		return undefined;
	}, []);

	return isDesktop;
}
