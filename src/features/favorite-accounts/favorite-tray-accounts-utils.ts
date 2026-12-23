import type { TrayAccountData } from "@/components/widgets/TrayAccountItem";
import { i18n } from "@/lib/i18n";
import type { CodexAccountView } from "@/lib/ipc/codex-accounts";
import type { MetaAccount } from "@/lib/ipc/meta-accounts";
import type { OpenRouterAccount } from "@/lib/ipc/openrouter-accounts-api";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";
import {
	limitLabel,
	openRouterUsedPct,
	platonPoolLabel,
} from "./favorite-account-labels";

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
			label: account.email?.trim() || i18n.t("accounts.codex.account"),
			plan: account.plan?.trim() || null,
			planStatus:
				account.status === "ready"
					? "ready"
					: account.status === "loginRequired"
						? "loginRequired"
						: "unavailable",
			stale: account.stale,
			hasProblem: account.status !== "ready" || Boolean(account.error),
			windows: (account.quota?.groups ?? []).flatMap((group) =>
				[group.primary, group.secondary]
					.filter((window) => window !== null)
					.map((window) => ({
						label: formatCodexDuration(
							window.windowDurationMins,
							group.name || i18n.t("accounts.quota.generic"),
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
							label: platonPoolLabel("auto", window.duration),
							used: window.pct,
							resetAt: window.resetAt,
							includeDateInHover: true,
						})),
						...account.usage.pools.nomeados.map((window) => ({
							label: platonPoolLabel("named", window.duration),
							used: window.pct,
							resetAt: window.resetAt,
							includeDateInHover: true,
						})),
					]
				: (account.usage?.windows ?? []).map((window) => ({
						label: window.duration || i18n.t("accounts.quota.generic"),
						used: window.pct,
						resetAt: window.resetAt,
						includeDateInHover: true,
					}));
			return {
				id: account.id,
				label:
					account.keyAlias?.trim() ||
					account.name?.trim() ||
					i18n.t("accounts.platon.platonaccount"),
				plan: account.usage?.payg
					? i18n.t("accounts.platon.payasyougo")
					: account.usage
						? i18n.t("accounts.platon.plan")
						: null,
				planStatus: account.status === "ready" ? "ready" : "unavailable",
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
							hoverLabel: i18n.t("accounts.quota.week"),
							used: account.usage.weekly.usedPercent,
							resetAt: account.usage.weekly.resetAt,
							includeDateInHover: true,
						}
					: null,
			].filter((window) => window !== null);
			return {
				id: account.id,
				label:
					account.name.trim() ||
					account.email?.trim() ||
					i18n.t("accounts.meta.metaaccount"),
				email: account.email,
				plan:
					account.usage?.plan?.trim() ||
					(account.credentialSource === "oAuth"
						? "OAuth"
						: i18n.t("accounts.meta.apikey")),
				planStatus:
					account.status === "ready"
						? "ready"
						: account.status === "loginRequired"
							? "loginRequired"
							: "unavailable",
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
			const pct = openRouterUsedPct(usage);
			// The key expiry is not a quota reset, so the row carries no reset time.
			const windows =
				pct === null
					? []
					: [
							{
								label: limitLabel(usage?.limitReset),
								used: pct,
								resetAt: null,
							},
						];
			return {
				id: account.id,
				label: account.name.trim() || "OpenRouter",
				plan:
					account.source === "oauth"
						? "OAuth"
						: i18n.t("accounts.openrouter.apikey"),
				planStatus: account.error ? "unavailable" : "ready",
				stale: Boolean(account.error && account.usage),
				hasProblem: Boolean(account.error),
				windows,
			};
		});
}
