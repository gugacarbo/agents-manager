import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Separator } from "@/components/ui/separator";
import { SidebarGroupLabel } from "@/components/ui/sidebar";
import {
	getCodexAccounts,
	refreshCodexAccountQuotas,
} from "@/lib/codex-accounts";
import { useFavoriteAccounts } from "@/lib/favorite-accounts";
import { getPlatonAccounts, refreshPlatonAccount } from "@/lib/platon-accounts";
import { displayQuota, useQuotaDisplay } from "@/lib/quota-display";

export function FavoriteSidebarAccounts() {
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
		<section
			aria-label="Favorite account limits"
			className="hidden shrink-0 px-2 py-2.5 md:block"
		>
			<Separator className="-mx-2 mb-2.5 data-[orientation=horizontal]:w-auto" />
			<SidebarGroupLabel className="mb-1.5 h-auto whitespace-nowrap px-2 py-0">
				Favorite limits
			</SidebarGroupLabel>
			<ScrollArea className="max-h-44">
				<ul className="space-y-1">
					{entries.map((entry) => (
						<li key={`${entry.provider}:${entry.id}`}>
							<Link
								to="/accounts"
								className="block overflow-hidden rounded-md px-2 py-1.5 text-xs hover:bg-accent"
							>
								<span className="block truncate font-medium">{entry.name}</span>
								<span className="block text-muted-foreground">
									{entry.windows.length
										? entry.windows
												.map((w) => {
													const shown = displayQuota(
														w.value,
														preference,
														entry.provider,
													);
													return `${w.label}: ${shown.value === null ? "Unavailable" : `${shown.value}% ${shown.label}`}`;
												})
												.join(" · ")
										: "Quota unavailable"}
									{entry.stale ? " · Out of date" : ""}
								</span>
							</Link>
						</li>
					))}
				</ul>
			</ScrollArea>
		</section>
	);
}
