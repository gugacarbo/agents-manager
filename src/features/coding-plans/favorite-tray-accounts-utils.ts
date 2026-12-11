import type { TrayAccountData } from "@/components/widgets/TrayAccountItem";
import type { CodexAccountView } from "@/lib/ipc/codex-accounts";
import type { MetaAccount } from "@/lib/ipc/meta-accounts";
import type { OpenRouterAccount } from "@/lib/ipc/openrouter-accounts-api";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";

export type FavoriteProvider = "codex" | "platon" | "meta" | "openrouter";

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

export interface FavoriteSidebarEntry {
	id: string;
	name: string;
	provider: "codex" | "platon";
	stale: boolean;
	quotaIcon: CodexAccountView["quotaIcon"] | PlatonAccount["quotaIcon"];
	windows: { label: string; value: number | null }[];
}

/**
 * Compact sidebar entries for favorite Codex/Platon accounts, derived from
 * the canonical accounts query (same source as the Coding Plans page).
 */
export function favoriteSidebarEntries(
	codexAccounts: CodexAccountView[],
	platonAccounts: PlatonAccount[],
	favorites: string[],
): FavoriteSidebarEntry[] {
	return [
		...codexAccounts
			.filter((account) => favorites.includes(`codex:${account.id}`))
			.map((account) => ({
				id: account.id,
				name: account.email || "Codex",
				provider: "codex" as const,
				stale: account.stale,
				quotaIcon: account.quotaIcon,
				windows: (account.quota?.groups ?? []).flatMap((group) =>
					[group.primary, group.secondary]
						.filter((w) => w !== null)
						.map((w) => ({
							label: w.windowDurationMins
								? `${w.windowDurationMins}m`
								: (group.name ?? "Quota"),
							value: w.usedPercent,
						})),
				),
			})),
		...platonAccounts
			.filter((account) => favorites.includes(`platon:${account.id}`))
			.map((account) => ({
				id: account.id,
				name: account.keyAlias || account.name,
				provider: "platon" as const,
				stale: account.stale,
				quotaIcon: account.quotaIcon,
				windows: account.usage?.pools
					? [
							...account.usage.pools.auto.map((w) => ({
								label: `Auto ${w.duration || ""}`,
								value: w.pct,
							})),
							...account.usage.pools.nomeados.map((w) => ({
								label: `Named ${w.duration || ""}`,
								value: w.pct,
							})),
						]
					: (account.usage?.windows ?? []).map((w) => ({
							label: w.duration || "Quota",
							value: w.pct,
						})),
			})),
	];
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

export function favoriteMetaEntries(
	accounts: MetaAccount[],
	favorites: string[],
): TrayAccountData[] {
	return accounts
		.filter((account) => favorites.includes(`meta:${account.id}`))
		.map((account) => {
			const windows = [
				account.usage?.fiveHour
					? {
							label: "5h",
							used: account.usage.fiveHour.usedPercent,
							resetAt: account.usage.fiveHour.resetAt,
						}
					: null,
				account.usage?.weekly
					? {
							label: "7d",
							hoverLabel: "week",
							used: account.usage.weekly.usedPercent,
							resetAt: account.usage.weekly.resetAt,
							includeDateInHover: true,
						}
					: null,
			].filter((window) => window !== null);
			return {
				id: account.id,
				label: account.name.trim() || account.email?.trim() || "Meta account",
				email: account.email,
				plan:
					account.usage?.plan?.trim() ||
					(account.credentialSource === "oAuth" ? "OAuth" : "API key"),
				planStatus:
					account.status === "ready"
						? "Ready"
						: account.status === "loginRequired"
							? "Login required"
							: "Unavailable",
				stale: account.stale,
				hasProblem: account.status !== "ready" || Boolean(account.error),
				windows,
			};
		});
}

export function favoriteOpenRouterEntries(
	accounts: OpenRouterAccount[],
	favorites: string[],
): TrayAccountData[] {
	return accounts
		.filter((account) => favorites.includes(`openrouter:${account.id}`))
		.map((account) => {
			const usage = account.usage;
			const limit = usage?.limitUsd ?? null;
			const windows =
				usage && limit !== null && Number.isFinite(limit) && limit > 0
					? [
							{
								label: usage.limitReset
									? `Limit (${usage.limitReset})`
									: "Limit",
								used: Math.max(
									0,
									Math.min(
										100,
										((usage.remainingUsd !== null &&
										Number.isFinite(usage.remainingUsd)
											? Math.max(0, limit - usage.remainingUsd)
											: usage.monthlyUsd) /
											limit) *
											100,
									),
								),
								resetAt: usage.expiresAt,
								includeDateInHover: true,
							},
						]
					: [];
			return {
				id: account.id,
				label: account.name.trim() || "OpenRouter",
				plan: account.source === "oauth" ? "OAuth" : "API key",
				planStatus: account.error ? "Unavailable" : "Ready",
				stale: Boolean(account.error && account.usage),
				hasProblem: Boolean(account.error),
				windows,
			};
		});
}
