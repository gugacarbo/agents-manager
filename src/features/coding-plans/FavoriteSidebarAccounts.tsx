import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { SidebarGroupLabel } from "@/components/ui/sidebar";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { NestedLimitRings } from "@/features/claude-accounts";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import type { QuotaIconPlan } from "@/lib/ipc/claude-accounts";
import {
	getCodexAccounts,
	refreshCodexAccountQuotas,
} from "@/lib/ipc/codex-accounts";
import {
	getPlatonAccounts,
	refreshPlatonAccount,
} from "@/lib/ipc/platon-accounts";
import { cn } from "@/lib/utils/utils";

function iconPlan(values: (number | null)[]): QuotaIconPlan {
	const outer = values[0];
	const inner = values[1];
	const level = (value: number | null | undefined) =>
		value == null || !Number.isFinite(value)
			? 0
			: Math.max(0, Math.min(100, value));
	const max = Math.max(level(outer), level(inner));
	return {
		outerPct: level(outer),
		innerPct: level(inner),
		outerTone:
			level(outer) >= 90
				? "critical"
				: level(outer) >= 75
					? "warning"
					: "normal",
		innerTone:
			level(inner) >= 90
				? "critical"
				: level(inner) >= 75
					? "warning"
					: "normal",
		outerTrackTone: level(outer) >= 90 ? "critical" : "neutral",
		innerTrackTone: level(inner) >= 90 ? "critical" : "neutral",
		showExclamation: max >= 90,
		offline: outer == null && inner == null,
	};
}

export function FavoriteSidebarAccounts({
	compact = false,
}: {
	compact?: boolean;
}) {
	const { t } = useTranslation();
	const favorites = useFavoriteAccounts();
	const preference = useQuotaDisplay();
	const codex = useQuery({
		queryKey: [
			"sidebar-codex-favorites",
			favorites.filter((id) => id.startsWith("codex:")),
		],
		enabled: favorites.some((id) => id.startsWith("codex:")),
		queryFn: async () => {
			const accounts = (await getCodexAccounts()).filter((account) =>
				favorites.includes(`codex:${account.id}`),
			);
			return Promise.all(
				accounts.map(async (account) => {
					try {
						return await refreshCodexAccountQuotas(account.id);
					} catch {
						return { ...account, stale: true };
					}
				}),
			);
		},
		refetchInterval: 300000,
		retry: false,
	});
	const platon = useQuery({
		queryKey: [
			"sidebar-platon-favorites",
			favorites.filter((id) => id.startsWith("platon:")),
		],
		enabled: favorites.some((id) => id.startsWith("platon:")),
		queryFn: async () => {
			const accounts = (await getPlatonAccounts()).filter((account) =>
				favorites.includes(`platon:${account.id}`),
			);
			return Promise.all(
				accounts.map(async (account) => {
					try {
						return await refreshPlatonAccount(account.id);
					} catch {
						return { ...account, stale: true };
					}
				}),
			);
		},
		refetchInterval: 300000,
		retry: false,
	});
	const entries = [
		...(codex.data ?? [])
			.filter((a) => favorites.includes(`codex:${a.id}`))
			.map((account) => ({
				id: account.id,
				name: account.email || "Codex",
				provider: "codex" as const,
				stale: account.stale,
				windows: (account.quota?.groups ?? []).flatMap((group) =>
					[group.primary, group.secondary]
						.filter((w) => w !== null)
						.map((w) => ({
							label: w.windowDurationMins
								? `${w.windowDurationMins}m`
								: group.name || "Quota",
							value: w.usedPercent,
						})),
				),
			})),
		...(platon.data ?? [])
			.filter((a) => favorites.includes(`platon:${a.id}`))
			.map((account) => ({
				id: account.id,
				name: account.keyAlias || account.name,
				provider: "platon" as const,
				stale: account.stale,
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
	if (!entries.length) return null;
	return (
		<>
			{(["codex", "platon"] as const).map((provider) => {
				const providerEntries = entries.filter(
					(entry) => entry.provider === provider,
				);
				if (!providerEntries.length) return null;
				const title = provider === "codex" ? "Codex" : "Platon";
				return (
					<section
						key={provider}
						aria-label={`${title} account limits`}
						className={cn(
							"hidden shrink-0 px-2 py-1 md:block",
							compact && "px-1 py-0",
						)}
					>
						<SidebarGroupLabel
							className={cn(
								"mb-0.5 h-auto whitespace-nowrap px-2 py-0",
								compact && "sr-only",
							)}
						>
							{title} limits
						</SidebarGroupLabel>
						<div className="max-h-44 overflow-y-auto">
							<ul className={cn(compact && "flex flex-wrap gap-0.5")}>
								{providerEntries.map((entry) => {
									const descriptions = entry.windows.map((window) => {
										const shown = displayQuota(
											window.value,
											preference,
											entry.provider,
										);
										return `${window.label}: ${shown.value === null ? "Unavailable" : `${shown.value}% ${shown.label}`}`;
									});
									const summary = descriptions.length
										? descriptions.join(" · ")
										: "Quota unavailable";
									return (
										<li key={`${entry.provider}:${entry.id}`}>
											<Tooltip>
												<TooltipTrigger asChild>
													<Link
														to="/accounts"
														aria-label={`${entry.name}: ${summary}${entry.stale ? " · Out of date" : ""}`}
														className={cn(
															"flex items-center justify-between gap-2 rounded-md px-2 py-1 text-xs text-foreground transition-colors hover:bg-accent group-data-[state=collapsed]/sidebar:md:justify-center group-data-[state=collapsed]/sidebar:md:px-1",
															compact && "justify-center p-0.5",
														)}
													>
														<div
															className={cn(
																"flex min-w-0 items-center gap-1.5 group-data-[state=collapsed]/sidebar:md:hidden",
																compact && "hidden",
															)}
														>
															<span
																aria-hidden="true"
																className="size-1.5 shrink-0 rounded-full bg-muted-foreground/40"
															/>
															<span className="min-w-0 truncate font-medium">
																{entry.name}
															</span>
														</div>
														<NestedLimitRings
															className={compact ? "size-4.5" : undefined}
															plan={iconPlan(
																entry.windows.map((window) => window.value),
															)}
															fiveHour={null}
															sevenDay={null}
															label={summary}
															hasProblem={entry.stale}
														/>
													</Link>
												</TooltipTrigger>
												<TooltipContent side="right" className="space-y-0.5">
													<p className="font-medium">{entry.name}</p>
													{descriptions.length ? (
														<p>{summary}</p>
													) : (
														<p>{t("codingPlans.quotaunavailable")}</p>
													)}
													{entry.stale && <p>{t("codingPlans.outofdate")}</p>}
												</TooltipContent>
											</Tooltip>
										</li>
									);
								})}
							</ul>
						</div>
					</section>
				);
			})}
		</>
	);
}
