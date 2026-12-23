import type { WeeklyBottleneckProviders } from "@/lib/hooks/quota-weekly-bottleneck";
import { getWeeklyBottleneckProviders } from "@/lib/hooks/quota-weekly-bottleneck";
import { i18n } from "@/lib/i18n";
import type { CodexAccountView } from "@/lib/ipc/codex-accounts";
import type { MetaAccount } from "@/lib/ipc/meta-accounts";
import type { OpenRouterAccount } from "@/lib/ipc/openrouter-accounts-api";
import type { PlatonAccount } from "@/lib/ipc/platon-accounts";
import type { QuotaIconPlan } from "@/lib/ipc/quota-icon-plan";
import {
	DEFAULT_QUOTA_THRESHOLDS,
	type QuotaThresholds,
	quotaIconPlanFromUsage,
	shouldShowWeeklyBottleneck,
} from "@/lib/ipc/quota-icon-plan-from-usage";
import {
	limitLabel,
	openRouterUsedPct,
	platonPoolLabel,
} from "./favorite-account-labels";
import type { FavoriteProvider } from "./favorite-tray-accounts-utils";

export interface FavoriteSidebarEntry {
	id: string;
	name: string;
	provider: FavoriteProvider;
	stale: boolean;
	status: string;
	hasProblem: boolean;
	quotaIcon: QuotaIconPlan;
	windows: { label: string; value: number | null }[];
}

function offlinePlan(pct: number | null): QuotaIconPlan {
	return {
		outerPct: pct,
		outerTone: "offline",
		outerTrackTone: "offline",
		innerPct: null,
		innerTone: "offline",
		innerTrackTone: "offline",
		showExclamation: true,
		offline: true,
	};
}

export interface SidebarGaugeOptions {
	thresholds?: QuotaThresholds;
	weeklyBottleneck?: WeeklyBottleneckProviders;
}

function metaGaugePlan(
	account: MetaAccount,
	hasProblem: boolean,
	thresholds: QuotaThresholds,
	bottleneckEnabled: boolean,
): QuotaIconPlan {
	const fiveHour = account.usage?.fiveHour?.usedPercent ?? null;
	const weekly = account.usage?.weekly?.usedPercent ?? null;
	if (hasProblem) return offlinePlan(fiveHour);
	return quotaIconPlanFromUsage(
		fiveHour,
		weekly,
		bottleneckEnabled && shouldShowWeeklyBottleneck(fiveHour, weekly),
		thresholds,
	);
}

/**
 * Compact sidebar entries for favorite Codex/Platon accounts, derived from
 * the canonical accounts query (same source as the Coding Plans page).
 */
export function favoriteSidebarEntries(
	codexAccounts: CodexAccountView[],
	platonAccounts: PlatonAccount[],
	favorites: string[],
	metaAccounts: MetaAccount[] = [],
	openRouterAccounts: OpenRouterAccount[] = [],
	{
		thresholds = DEFAULT_QUOTA_THRESHOLDS,
		weeklyBottleneck = getWeeklyBottleneckProviders(),
	}: SidebarGaugeOptions = {},
): FavoriteSidebarEntry[] {
	return [
		...codexAccounts
			.filter((account) => favorites.includes(`codex:${account.id}`))
			.map((account) => ({
				id: account.id,
				name: account.email || "Codex",
				provider: "codex" as const,
				stale: account.stale,
				status: account.status,
				hasProblem:
					account.status !== "ready" || Boolean(account.error) || account.stale,
				quotaIcon: account.quotaIcon,
				windows: (account.quota?.groups ?? []).flatMap((group) =>
					[group.primary, group.secondary]
						.filter((w) => w !== null)
						.map((w) => ({
							label: w.windowDurationMins
								? `${w.windowDurationMins}m`
								: (group.name ?? i18n.t("accounts.quota.generic")),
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
				status: account.status,
				hasProblem:
					account.status !== "ready" ||
					Boolean(account.error) ||
					Boolean(account.usage?.blocked),
				quotaIcon: account.quotaIcon,
				windows: account.usage?.pools
					? [
							...account.usage.pools.auto.map((w) => ({
								label: platonPoolLabel("auto", w.duration),
								value: w.pct,
							})),
							...account.usage.pools.nomeados.map((w) => ({
								label: platonPoolLabel("named", w.duration),
								value: w.pct,
							})),
						]
					: (account.usage?.windows ?? []).map((w) => ({
							label: w.duration || i18n.t("accounts.quota.generic"),
							value: w.pct,
						})),
			})),
		...metaAccounts
			.filter((account) => favorites.includes(`meta:${account.id}`))
			.map((account) => {
				const hasProblem =
					account.status !== "ready" || Boolean(account.error) || account.stale;
				const windows = [
					account.usage?.fiveHour
						? { label: "5h", value: account.usage.fiveHour.usedPercent }
						: null,
					account.usage?.weekly
						? { label: "7d", value: account.usage.weekly.usedPercent }
						: null,
				].filter((w) => w !== null);
				return {
					id: account.id,
					name: account.name.trim() || account.email?.trim() || "Meta",
					provider: "meta" as const,
					stale: account.stale,
					status: account.status,
					hasProblem,
					quotaIcon:
						account.quotaIcon ??
						metaGaugePlan(
							account,
							hasProblem,
							thresholds,
							weeklyBottleneck.meta,
						),
					windows,
				};
			}),
		...openRouterAccounts
			.filter((account) => favorites.includes(`openrouter:${account.id}`))
			.map((account) => {
				const hasProblem = Boolean(account.error);
				const usage = account.usage;
				const pct = openRouterUsedPct(usage);
				return {
					id: account.id,
					name: account.name.trim() || "OpenRouter",
					provider: "openrouter" as const,
					stale: hasProblem && usage !== null,
					status: account.error ? "unavailable" : "ready",
					hasProblem,
					quotaIcon:
						account.quotaIcon ??
						(hasProblem || pct === null
							? offlinePlan(pct)
							: quotaIconPlanFromUsage(pct, null, false, thresholds)),
					windows:
						pct === null
							? []
							: [
									{
										label: limitLabel(usage?.limitReset),
										value: pct,
									},
								],
				};
			}),
	];
}
