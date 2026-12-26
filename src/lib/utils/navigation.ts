import {
	BrainCircuit,
	FileCode2,
	FolderOpen,
	Gauge,
	LayoutGrid,
	Library,
	type LucideIcon,
	Plug,
	Users,
} from "lucide-react";

type RouteLabelKey =
	| "routes.aiModels"
	| "routes.agents"
	| "routes.projects"
	| "routes.library"
	| "routes.mcps"
	| "routes.codingplans"
	| "routes.serviceUsage"
	| "routes.diffdemo";

export interface NavigationLink {
	to: string;
	labelKey: RouteLabelKey;
	icon: LucideIcon;
}

const baseNavigation: NavigationLink[] = [
	{ to: "/", labelKey: "routes.agents", icon: LayoutGrid },
	{ to: "/ai-models", labelKey: "routes.aiModels", icon: BrainCircuit },
	{ to: "/projects", labelKey: "routes.projects", icon: FolderOpen },
	{ to: "/library", labelKey: "routes.library", icon: Library },
	{ to: "/mcps", labelKey: "routes.mcps", icon: Plug },
];

/** Sidebar links (labels resolved by the caller via i18n). */
export function getNavigationLinks(desktop: boolean): NavigationLink[] {
	return desktop
		? [
				...baseNavigation,
				{ to: "/accounts", labelKey: "routes.codingplans", icon: Users },
				{
					to: "/service-usage",
					labelKey: "routes.serviceUsage",
					icon: Gauge,
				},
			]
		: [
				...baseNavigation,
				{ to: "/demo", labelKey: "routes.diffdemo", icon: FileCode2 },
			];
}

export const DISMISSED_UPDATE_KEY = "dismissed-update-version";

export function readDismissedUpdateVersion(): string | null {
	try {
		return localStorage.getItem(DISMISSED_UPDATE_KEY);
	} catch {
		return null;
	}
}

export function dismissUpdateVersion(version: string | null): void {
	try {
		if (version) localStorage.setItem(DISMISSED_UPDATE_KEY, version);
	} catch {
		/* Session dismissal still applies in memory. */
	}
}

/** Numeric dotted-version compare (e.g. "0.10.0" vs "0.9.9"); suffixes ignored. */
export function compareVersions(a: string, b: string): number {
	const parse = (v: string) =>
		v.split(".").map((part) => {
			const n = Number.parseInt(part, 10);
			return Number.isNaN(n) ? 0 : n;
		});
	const pa = parse(a);
	const pb = parse(b);
	for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
		const diff = (pa[i] ?? 0) - (pb[i] ?? 0);
		if (diff !== 0) return diff;
	}
	return 0;
}

/**
 * Clear the persisted dismissal once the running app reaches/passes the
 * dismissed version (e.g. after installing it), so a later distinct
 * version is not suppressed by a stale key. Returns the value to keep
 * in memory (`null` when cleared or absent).
 */
export function clearDismissedUpdateIfObsolete(
	currentVersion: string | null,
	dismissedVersion: string | null,
): string | null {
	if (!currentVersion || !dismissedVersion) return dismissedVersion;
	if (compareVersions(currentVersion, dismissedVersion) < 0) {
		return dismissedVersion;
	}
	try {
		localStorage.removeItem(DISMISSED_UPDATE_KEY);
	} catch {
		/* In-memory state is still cleared by the caller. */
	}
	return null;
}
