import type { TrayAccountData } from "@/components/widgets/TrayAccountItem";
import type { CodexAccountView } from "@/lib/ipc/codex-accounts";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";

export type FavoriteProvider = "codex" | "platon";

export type { TrayAccountData };

function formatCodexDuration(minutes: number | null, fallback: string) {
	if (minutes == null || minutes < 1) return fallback;
	if (minutes % 1440 === 0) return `${minutes / 1440}d`;
	if (minutes % 60 === 0) return `${minutes / 60}h`;
	return `${minutes}m`;
}

function codexResetAt(resetsAt: number | null): string | null {
	return resetsAt == null ? null : new Date(resetsAt * 1000).toISOString();
}

export function favoriteCodexEntries(
	accounts: CodexAccountView[],
	favorites: string[],
): TrayAccountData[] {
	return accounts
		.filter((account) => favorites.includes(`codex:${account.id}`))
		.map((account) => ({
			id: account.id,
			label: account.email?.trim() || "Codex account",
			plan: account.plan?.trim() || null,
			planStatus:
				account.status === "ready"
					? "Ready"
					: account.status === "loginRequired"
						? "Login required"
						: "Unavailable",
			stale: account.stale,
			hasProblem: account.status !== "ready" || Boolean(account.error),
			windows: (account.quota?.groups ?? []).flatMap((group) =>
				[group.primary, group.secondary]
					.filter((window) => window !== null)
					.map((window) => ({
						label: formatCodexDuration(
							window.windowDurationMins,
							group.name || "Quota",
						),
						used: window.usedPercent,
						resetAt: codexResetAt(window.resetsAt),
						includeDateInHover: (window.windowDurationMins ?? 0) >= 24 * 60,
					})),
			),
		}));
}

export function favoritePlatonEntries(
	accounts: PlatonAccount[],
	favorites: string[],
): TrayAccountData[] {
	return accounts
		.filter((account) => favorites.includes(`platon:${account.id}`))
		.map((account) => {
			const windows = account.usage?.pools
				? [
						...account.usage.pools.auto.map((window) => ({
							label: `Auto ${window.duration || ""}`.trim(),
							used: window.pct,
							resetAt: window.resetAt,
							includeDateInHover: true,
						})),
						...account.usage.pools.nomeados.map((window) => ({
							label: `Named ${window.duration || ""}`.trim(),
							used: window.pct,
							resetAt: window.resetAt,
							includeDateInHover: true,
						})),
					]
				: (account.usage?.windows ?? []).map((window) => ({
						label: window.duration || "Quota",
						used: window.pct,
						resetAt: window.resetAt,
						includeDateInHover: true,
					}));
			return {
				id: account.id,
				label:
					account.keyAlias?.trim() || account.name?.trim() || "Platon account",
				plan: account.usage?.payg
					? "Pay as you go"
					: account.usage
						? "Plan"
						: null,
				planStatus: account.status === "ready" ? "Ready" : "Unavailable",
				stale: account.stale,
				hasProblem:
					account.status !== "ready" ||
					Boolean(account.error) ||
					Boolean(account.usage?.blocked),
				windows,
			};
		});
}
