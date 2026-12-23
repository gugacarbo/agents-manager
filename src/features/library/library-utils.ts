import type { TFunction } from "i18next";
import { useEffect, useState } from "react";
import type { SshEnvironment } from "@/lib/ipc/environments";
import type {
	Category,
	LibraryItem,
	LibrarySourceConfig,
} from "@/lib/ipc/library";

export type CategoryFilter = "all" | Category;

export const CATEGORY_LABEL_KEYS = {
	all: "library.all",
	mcps: "library.mcps",
	skills: "library.skills",
	rules: "library.rules",
	settings: "library.settings",
} as const satisfies Record<CategoryFilter, string>;

export type CategoryLabelKey =
	(typeof CATEGORY_LABEL_KEYS)[keyof typeof CATEGORY_LABEL_KEYS];

export const CATEGORY_OPTIONS: {
	value: CategoryFilter;
	labelKey: CategoryLabelKey;
}[] = [
	{ value: "all", labelKey: CATEGORY_LABEL_KEYS.all },
	{ value: "mcps", labelKey: CATEGORY_LABEL_KEYS.mcps },
	{ value: "skills", labelKey: CATEGORY_LABEL_KEYS.skills },
	{ value: "rules", labelKey: CATEGORY_LABEL_KEYS.rules },
	{ value: "settings", labelKey: CATEGORY_LABEL_KEYS.settings },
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

export type SourceBadge =
	| { labelKey: "library.localsourcebadge"; path: string }
	| { labelKey: "library.localsourcebadgedefault" }
	| { labelKey: "library.sshsourcebadge"; name: string; path: string };

export function getSourceBadge(
	source: LibrarySourceConfig | null,
	sshEnvs: SshEnvironment[],
): SourceBadge | null {
	if (!source) {
		return null;
	}
	if (source.kind === "ssh") {
		const envName =
			sshEnvs.find((env) => env.id === source.sshEnvId)?.name ??
			source.sshEnvId ??
			"SSH";
		return {
			labelKey: "library.sshsourcebadge",
			name: envName,
			path: source.remotePath ?? "",
		};
	}
	return source.localPath
		? { labelKey: "library.localsourcebadge", path: source.localPath }
		: { labelKey: "library.localsourcebadgedefault" };
}

export const TARGET_STATUS_KEYS = {
	"in-sync": "library.targetstatusinsync",
	drifted: "library.targetstatusdrifted",
	outdated: "library.targetstatusoutdated",
	"not-linked": "library.targetstatusnotlinked",
	"broken-symlink": "library.targetstatusbrokensymlink",
	unknown: "library.targetstatusnotverified",
} as const satisfies Record<LibraryItem["targets"][number]["status"], string>;

export type TargetStatusKey =
	(typeof TARGET_STATUS_KEYS)[keyof typeof TARGET_STATUS_KEYS];

export function summarizeTargetDrift(targets: LibraryItem["targets"]): {
	labelKey: TargetStatusKey | "library.targetstatusunlinked";
	tone: "muted" | "destructive" | "default" | "success";
} {
	if (targets.length === 0) {
		return { labelKey: "library.targetstatusunlinked", tone: "muted" };
	}
	if (targets.some((target) => target.status === "broken-symlink")) {
		return {
			labelKey: TARGET_STATUS_KEYS["broken-symlink"],
			tone: "destructive",
		};
	}
	if (
		targets.some(
			(target) => target.status === "drifted" || target.status === "not-linked",
		)
	) {
		return { labelKey: TARGET_STATUS_KEYS.drifted, tone: "default" };
	}
	if (targets.some((target) => target.status === "outdated")) {
		return { labelKey: TARGET_STATUS_KEYS.outdated, tone: "default" };
	}
	return { labelKey: TARGET_STATUS_KEYS["in-sync"], tone: "success" };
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

export function formatSourceBadge(
	t: TFunction,
	...args: Parameters<typeof getSourceBadge>
) {
	const data = getSourceBadge(...args);
	if (!data) return null;
	if (data.labelKey === "library.sshsourcebadge") {
		return t(data.labelKey, { name: data.name, path: data.path });
	}
	return data.labelKey === "library.localsourcebadge"
		? t(data.labelKey, { path: data.path })
		: t(data.labelKey);
}

export function getSourceKey(source: Parameters<typeof getSourceBadge>[0]) {
	return source
		? `${source.kind}:${source.localPath ?? ""}:${source.sshEnvId ?? ""}:${source.remotePath ?? ""}`
		: "unknown";
}
