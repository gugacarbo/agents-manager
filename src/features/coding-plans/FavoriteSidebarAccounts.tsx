import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { SidebarAccountUsage } from "@/components/widgets/SidebarAccountUsage";
import { useCodexAccounts } from "@/features/codex-accounts";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import {
	getCustomGaugeColors,
	useQuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import { useQuotaGaugeThresholds } from "@/lib/hooks/quota-gauge-thresholds";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import {
	metaAccountsQueryKey,
	refreshAllMetaAccounts,
} from "@/lib/ipc/meta-accounts";
import {
	openRouterAccountsQueryKey,
	refreshAllOpenRouterAccounts,
} from "@/lib/ipc/openrouter-accounts-api";
import {
	platonAccountsQueryKey,
	refreshAllPlatonAccounts,
} from "@/lib/ipc/platon-accounts";
import { quotaWindowTone, summarizeQuotaWindows } from "@/lib/utils/usage-tone";
import { cn } from "@/lib/utils/utils";
import { favoriteSidebarEntries } from "./favorite-tray-accounts-utils";

export function FavoriteSidebarAccounts({
	compact = false,
}: {
	compact?: boolean;
}) {
	const { t } = useTranslation();
	const favorites = useFavoriteAccounts();
	const preference = useQuotaDisplay();
	const gaugeColors = useQuotaGaugeColors();
	const thresholds = useQuotaGaugeThresholds();
	const refreshInterval = useQuotaRefreshInterval();
	const refetchInterval = quotaRefetchInterval(refreshInterval);
	// Canonical queries shared with the Coding Plans page: mounting the
	// sidebar keeps Codex/Platon quotas fresh even outside the page.
	const codex = useCodexAccounts(
		favorites.some((id) => id.startsWith("codex:")),
	);
	const platon = useQuery({
		queryKey: platonAccountsQueryKey,
		queryFn: () => refreshAllPlatonAccounts(),
		enabled: favorites.some((id) => id.startsWith("platon:")),
		staleTime: 30_000,
		refetchInterval,
		retry: false,
	});
	const meta = useQuery({
		queryKey: metaAccountsQueryKey,
		queryFn: () => refreshAllMetaAccounts(),
		enabled: favorites.some((id) => id.startsWith("meta:")),
		staleTime: 30_000,
		refetchInterval,
		retry: false,
	});
	const openRouter = useQuery({
		queryKey: openRouterAccountsQueryKey,
		queryFn: () => refreshAllOpenRouterAccounts(),
		enabled: favorites.some((id) => id.startsWith("openrouter:")),
		staleTime: 30_000,
		refetchInterval,
		retry: false,
	});
	const entries = favoriteSidebarEntries(
		codex.accounts,
		platon.data ?? [],
		favorites,
		meta.data ?? [],
		openRouter.data ?? [],
	);
	const errorByProvider = {
		codex: codex.isError,
		platon: platon.isError,
		meta: meta.isError,
		openrouter: openRouter.isError,
	} as const;
	if (
		!entries.length &&
		!(["codex", "platon", "meta", "openrouter"] as const).some(
			(provider) => errorByProvider[provider],
		)
	)
		return null;
	return (
		<>
			{(["codex", "platon", "meta", "openrouter"] as const).map((provider) => {
				const providerEntries = entries.filter(
					(entry) => entry.provider === provider,
				);
				const title =
					provider === "codex"
						? "Codex"
						: provider === "platon"
							? "Platon"
							: provider === "meta"
								? "Meta"
								: "OpenRouter";
				if (!providerEntries.length && !errorByProvider[provider]) return null;
				return (
					<section
						key={provider}
						aria-label={t("codingPlans.provideraccountlimits", {
							provider: title,
						})}
						className="hidden shrink-0 md:block"
					>
						{!providerEntries.length && !compact ? (
							<p className="px-2 py-1 text-xs text-muted-foreground group-data-[state=collapsed]/sidebar:md:hidden">
								<span className="font-medium text-foreground">{title}</span>{" "}
								{t("codingPlans.quotaunavailable")}
							</p>
						) : null}
						<ul className={cn(compact && "flex flex-wrap gap-0.5")}>
							{providerEntries.map((entry) => {
								const descriptions = entry.windows.map((window) => {
									const shown = displayQuota(
										window.value,
										preference,
										entry.provider,
									);
									return `${window.label}: ${shown.value === null ? t("accounts.status.unavailable") : `${shown.value}% ${shown.label}`}`;
								});
								const windows = summarizeQuotaWindows(entry.windows).map(
									({ label, used }) => ({
										label,
										value: displayQuota(used, preference, entry.provider).value,
										tone: quotaWindowTone(label, used, thresholds),
									}),
								);
								const showsRemaining =
									windows.length > 0 &&
									displayQuota(null, preference, entry.provider).label ===
										"remaining";
								const summary = descriptions.length
									? descriptions.join(" · ")
									: t("codingPlans.quotaunavailable");
								return (
									<li key={`${entry.provider}:${entry.id}`}>
										<Tooltip>
											<TooltipTrigger asChild>
												<Link
													to="/accounts"
													aria-label={t(
														entry.stale
															? "codingPlans.favoriteaccountsummarystale"
															: "codingPlans.favoriteaccountsummary",
														{ name: entry.name, summary },
													)}
													className="block rounded-md px-2 py-1 transition-colors hover:bg-accent group-data-[state=collapsed]/sidebar:md:px-1"
												>
													<SidebarAccountUsage
														name={entry.name}
														detail={
															showsRemaining
																? t("codingPlans.providerremaining", {
																		provider: title,
																	})
																: title
														}
														status={entry.hasProblem ? "problem" : undefined}
														windows={windows}
														gauge={{
															plan: entry.quotaIcon,
															label: summary,
															hasProblem: entry.hasProblem,
															colors: getCustomGaugeColors(
																entry.provider,
																gaugeColors,
															),
														}}
														compact={compact}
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
												<p>
													{entry.status === "ready"
														? t("accounts.status.ready")
														: entry.status === "loginRequired"
															? t("accounts.status.loginRequired")
															: t("accounts.status.unavailable")}
												</p>
												{entry.stale && <p>{t("codingPlans.outofdate")}</p>}
											</TooltipContent>
										</Tooltip>
									</li>
								);
							})}
						</ul>
					</section>
				);
			})}
		</>
	);
}
