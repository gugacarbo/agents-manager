import { Star } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
	ActionToolbar,
	ConfirmDialog,
	EmptyState,
	ListRow,
	PageShell,
	SectionCard,
} from "@/components/patterns";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	type Connection,
	isNearLimit,
	MOCK_CONNECTIONS,
	PROVIDER_NAMES,
	SENGI_PANEL_URL,
} from "./mock-data";
import { QuotaCard } from "./QuotaCard";
import { useUsageFormat } from "./use-usage-format";

const FILTERS = ["all", "favorites", "runzivo", "runners", "sengi"] as const;
type Filter = (typeof FILTERS)[number];

export function ServiceUsagePage() {
	const { t } = useTranslation();
	const format = useUsageFormat();
	const [connections, setConnections] = useState(MOCK_CONNECTIONS);
	// Isolated on purpose: mock ids must never reach the shared favorites store,
	// which drives the real tray.
	const [favorites, setFavorites] = useState<ReadonlySet<string>>(
		() => new Set(MOCK_CONNECTIONS.filter((c) => c.favorite).map((c) => c.id)),
	);
	const [filter, setFilter] = useState<Filter>("all");
	const [removeTarget, setRemoveTarget] = useState<Connection | null>(null);
	const [removeOpen, setRemoveOpen] = useState(false);

	const visible = connections.filter((c) => {
		if (filter === "all") return true;
		if (filter === "favorites") return favorites.has(c.id);
		return c.provider === filter;
	});
	const nearLimit = visible.filter(isNearLimit);

	const filterLabel = (value: Filter) => {
		if (value === "all") return t("service-usage.toolbar.all");
		if (value === "favorites") return t("service-usage.toolbar.favorites");
		return PROVIDER_NAMES[value];
	};

	const toggleFavorite = (id: string) => {
		setFavorites((previous) => {
			const next = new Set(previous);
			if (!next.delete(id)) next.add(id);
			return next;
		});
	};

	const confirmRemove = () => {
		if (!removeTarget) return;
		setConnections((previous) =>
			previous.filter((c) => c.id !== removeTarget.id),
		);
		toast.success(t("service-usage.removed", { name: removeTarget.name }));
	};

	return (
		<PageShell
			title={t("service-usage.title")}
			description={t("service-usage.pageDescription")}
			toolbar={
				<ActionToolbar
					ariaLabel={t("service-usage.toolbar.label")}
					start={FILTERS.map((value) => (
						<Button
							key={value}
							size="sm"
							variant={filter === value ? "secondary" : "ghost"}
							aria-pressed={filter === value}
							onClick={() => setFilter(value)}
						>
							{filterLabel(value)}
						</Button>
					))}
				/>
			}
		>
			<Alert role="note">
				<AlertTitle>{t("service-usage.demo.title")}</AlertTitle>
				<AlertDescription>
					{t("service-usage.demo.description")}
				</AlertDescription>
			</Alert>
			{nearLimit.length > 0 && (
				<Alert variant="destructive">
					<AlertTitle>
						{t("service-usage.attention.title", { count: nearLimit.length })}
					</AlertTitle>
					<AlertDescription>
						{nearLimit.map((c) => (
							<p key={c.id}>
								{t("service-usage.attention.item", {
									name: c.name,
									provider: PROVIDER_NAMES[c.provider],
									percent: format.remaining(c),
									when: format.renewal(c),
								})}
							</p>
						))}
					</AlertDescription>
				</Alert>
			)}
			{visible.length > 0 && (
				<SectionCard title={t("service-usage.quotas")}>
					<ul aria-label={t("service-usage.quotas")} className="space-y-2">
						{visible.map((c) => (
							<QuotaCard key={c.id} connection={c} />
						))}
					</ul>
				</SectionCard>
			)}
			{filter !== "sengi" && (
				<SectionCard title={t("service-usage.connections")} flush>
					{visible.length === 0 ? (
						<EmptyState
							className="mx-4 mb-4 border-dashed bg-background sm:mx-6 sm:mb-6"
							title={
								filter === "favorites"
									? t("service-usage.empty.noFavorites")
									: t("service-usage.empty.noConnections")
							}
						/>
					) : (
						<ul
							aria-label={t("service-usage.connections")}
							className="divide-y divide-border"
						>
							{visible.map((c) => {
								const favorite = favorites.has(c.id);
								return (
									<li key={c.id}>
										<ListRow
											title={c.name}
											description={PROVIDER_NAMES[c.provider]}
											meta={
												<span className="flex flex-wrap items-center gap-2">
													{t(`service-usage.auth.${c.authKind}`)}
													{isNearLimit(c) && (
														<Badge variant="muted" className="text-destructive">
															{t("service-usage.nearLimit")}
														</Badge>
													)}
												</span>
											}
											actions={
												<>
													<Button
														size="sm"
														variant="outline"
														aria-label={t("service-usage.removeLabel", {
															name: c.name,
														})}
														onClick={() => {
															setRemoveTarget(c);
															setRemoveOpen(true);
														}}
													>
														{t("service-usage.remove")}
													</Button>
													<Button
														size="icon-sm"
														variant="ghost"
														aria-label={
															favorite
																? t("widgets.removefavoriteaccount", {
																		name: c.name,
																	})
																: t("widgets.addfavoriteaccount", {
																		name: c.name,
																	})
														}
														aria-pressed={favorite}
														onClick={() => toggleFavorite(c.id)}
													>
														<Star
															aria-hidden="true"
															className={favorite ? "fill-current" : undefined}
														/>
													</Button>
												</>
											}
										/>
									</li>
								);
							})}
						</ul>
					)}
				</SectionCard>
			)}
			{(filter === "all" || filter === "sengi") && (
				<SectionCard title={PROVIDER_NAMES.sengi}>
					<div className="space-y-2 text-sm">
						<p>{t("service-usage.sengi.noOfficialApi")}</p>
						<p className="select-text wrap-anywhere">
							{t("service-usage.sengi.panelAddress", { url: SENGI_PANEL_URL })}
						</p>
					</div>
				</SectionCard>
			)}
			<ConfirmDialog
				open={removeOpen}
				onOpenChange={setRemoveOpen}
				title={t("service-usage.removeTitle")}
				description={t("service-usage.removeDescription", {
					name: removeTarget?.name ?? "",
				})}
				confirmLabel={t("service-usage.remove")}
				variant="destructive"
				onConfirm={confirmRemove}
			/>
		</PageShell>
	);
}
