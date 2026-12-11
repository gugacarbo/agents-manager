import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useTranslation } from "react-i18next";
import { SidebarGroupLabel } from "@/components/ui/sidebar";
import {
	Tooltip,
	TooltipContent,
	TooltipTrigger,
} from "@/components/ui/tooltip";
import { QuotaHexGauge } from "@/components/widgets/QuotaHexGauge";
import { useFavoriteAccounts } from "@/lib/hooks/favorite-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/hooks/quota-display";
import {
	getCustomGaugeColors,
	useQuotaGaugeColors,
} from "@/lib/hooks/quota-gauge-colors";
import {
	quotaRefetchInterval,
	useQuotaRefreshInterval,
} from "@/lib/hooks/quota-refresh";
import {
	codexAccountsQueryKey,
	refreshAllCodexAccountQuotas,
} from "@/lib/ipc/codex-accounts";
import {
	platonAccountsQueryKey,
	refreshAllPlatonAccounts,
} from "@/lib/ipc/platon-accounts";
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
	const refreshInterval = useQuotaRefreshInterval();
	const refetchInterval = quotaRefetchInterval(refreshInterval);
	// Canonical queries shared with the Coding Plans page: mounting the
	// sidebar keeps Codex/Platon quotas fresh even outside the page.
	const codex = useQuery({
		queryKey: codexAccountsQueryKey,
		queryFn: () => refreshAllCodexAccountQuotas(),
		enabled: favorites.some((id) => id.startsWith("codex:")),
		refetchInterval,
		retry: false,
	});
	const platon = useQuery({
		queryKey: platonAccountsQueryKey,
		queryFn: () => refreshAllPlatonAccounts(),
		enabled: favorites.some((id) => id.startsWith("platon:")),
		refetchInterval,
		retry: false,
	});
	const entries = favoriteSidebarEntries(
		codex.data ?? [],
		platon.data ?? [],
		favorites,
	);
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
														<QuotaHexGauge
															className={compact ? "size-4.5" : undefined}
															plan={entry.quotaIcon}
															label={summary}
															hasProblem={entry.stale}
															colors={getCustomGaugeColors(
																entry.provider,
																gaugeColors,
															)}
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
