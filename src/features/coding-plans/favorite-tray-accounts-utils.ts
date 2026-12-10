import type { CodexAccountView } from "@/lib/ipc/codex-accounts";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";

export type FavoriteProvider = "codex" | "platon";

interface FavoriteQuotaWindow {
	label: string;
	value: number | null;
}

export interface FavoriteEntry {
	id: string;
	name: string;
	provider: FavoriteProvider;
	stale: boolean;
	windows: FavoriteQuotaWindow[];
}

function formatCodexDuration(minutes: number | null, fallback: string) {
	if (minutes == null || minutes < 1) return fallback;
	if (minutes % 1440 === 0) return `${minutes / 1440}d`;
	if (minutes % 60 === 0) return `${minutes / 60}h`;
	return `${minutes}m`;
}

export function favoriteCodexEntries(
	accounts: CodexAccountView[],
	favorites: string[],
): FavoriteEntry[] {
	return accounts
		.filter((account) => favorites.includes(`codex:${account.id}`))
		.map((account) => ({
			id: account.id,
			name: account.email?.trim() || "Codex account",
			provider: "codex",
			stale: account.stale,
			windows: (account.quota?.groups ?? []).flatMap((group) =>
				[group.primary, group.secondary]
					.filter((window) => window !== null)
					.map((window) => ({
						label: formatCodexDuration(
							window.windowDurationMins,
							group.name || "Quota",
						),
						value: window.usedPercent,
					})),
			),
		}));
}

export function favoritePlatonEntries(
	accounts: PlatonAccount[],
	favorites: string[],
): FavoriteEntry[] {
	return accounts
		.filter((account) => favorites.includes(`platon:${account.id}`))
		.map((account) => {
			const windows = account.usage?.pools
				? [
						...account.usage.pools.auto.map((window) => ({
							label: `Auto ${window.duration || ""}`.trim(),
							value: window.pct,
						})),
						...account.usage.pools.nomeados.map((window) => ({
							label: `Named ${window.duration || ""}`.trim(),
							value: window.pct,
						})),
					]
				: (account.usage?.windows ?? []).map((window) => ({
						label: window.duration || "Quota",
						value: window.pct,
					}));
			return {
				id: account.id,
				name:
					account.keyAlias?.trim() || account.name?.trim() || "Platon account",
				provider: "platon",
				stale: account.stale,
				windows,
			};
		});
}
