import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/patterns/ConfirmDialog";
import { EmptyState } from "@/components/patterns/EmptyState";
import { PageShell } from "@/components/patterns/PageShell";
import { SectionCard } from "@/components/patterns/SectionCard";
import { Button } from "@/components/ui/button";
import {
	toggleFavoriteAccount,
	useFavoriteAccounts,
} from "@/lib/hooks/favorite-accounts";

type Connection = {
	id: string;
	provider: string;
	title: string;
	status: string;
	favorite: boolean;
};

const CONNECTIONS: Connection[] = [
	{
		id: "runzivo:acme",
		provider: "runzivo",
		title: "Acme Labs",
		status: "Perto do limite",
		favorite: true,
	},
	{
		id: "runzivo:beta",
		provider: "runzivo",
		title: "Cliente Beta",
		status: "Chave de API",
		favorite: false,
	},
	{
		id: "runners:pessoal",
		provider: "runners",
		title: "Pessoal",
		status: "OAuth",
		favorite: false,
	},
];

type Filter = "all" | "favorites" | "runzivo" | "runners" | "sengi";

const FILTERS: { value: Filter; labelKey: string }[] = [
	{ value: "all", labelKey: "service-usage.toolbar.all" },
	{ value: "favorites", labelKey: "service-usage.toolbar.favorites" },
	{ value: "runzivo", labelKey: "service-usage.toolbar.runzivo" },
	{ value: "runners", labelKey: "service-usage.toolbar.runners" },
	{ value: "sengi", labelKey: "service-usage.toolbar.sengi" },
];

export function ServiceUsagePage() {
	const { t } = useTranslation();
	const [filter, setFilter] = useState<Filter>("all");
	const [removeTarget, setRemoveTarget] = useState<string | null>(null);
	const favorites = useFavoriteAccounts();

	const visible =
		filter === "all"
			? CONNECTIONS
			: filter === "favorites"
				? CONNECTIONS.filter((c) => favorites.includes(c.id))
				: CONNECTIONS.filter((c) => c.provider === filter);

	const nearLimitConnection = CONNECTIONS.find(
		(c) => c.status === "Perto do limite",
	);

	const handleRemove = (id: string) => {
		setRemoveTarget(id);
	};

	const confirmRemove = () => {
		const index = CONNECTIONS.findIndex((c) => c.id === removeTarget);
		if (index >= 0) {
			CONNECTIONS.splice(index, 1);
		}
		setRemoveTarget(null);
	};

	const handleToggleFavorite = (id: string) => {
		toggleFavoriteAccount(id);
	};

	return (
		<PageShell
			title={t("service-usage.title")}
			description={t("service-usage.pageDescription")}
			actions={
				<Button
					size="sm"
					onClick={() => toast.info(t("service-usage.addConnection"))}
				>
					{t("service-usage.addConnection")}
				</Button>
			}
			className="space-y-4"
			toolbar={
				<div className="flex min-w-0 items-center gap-2 overflow-hidden whitespace-nowrap text-xs text-muted-foreground sm:text-sm">
					{FILTERS.map(({ value, labelKey }) => (
						<Button
							key={value}
							size="sm"
							variant={filter === value ? "secondary" : "ghost"}
							onClick={() => setFilter(value)}
							aria-pressed={filter === value}
						>
							{t(labelKey as never)}
						</Button>
					))}
					<Button size="sm" variant="outline" onClick={() => {}}>
						{t("service-usage.toolbar.refresh")}
					</Button>
				</div>
			}
		>
			{nearLimitConnection && (
				<div className="attention-strip p-3 border border-destructive/20 bg-destructive/5 rounded-lg">
					<strong>{t("service-usage.nearLimit")}</strong>{" "}
					{t("service-usage.attention.strip")}
				</div>
			)}
			<SectionCard title={t("service-usage.quotas")}>
				<div className="space-y-2">
					<div className="border border-border rounded-lg p-3 text-xs text-muted-foreground">
						<div className="flex justify-between">
							{nearLimitConnection?.title} (Runzivo)
							{t("service-usage.refresh")}
						</div>
						<div className="font-semibold text-destructive">8%</div>
						<div>
							{t("service-usage.quotasUsed", {
								used: "US$ 12,40",
								total: "US$ 150,00",
							})}
						</div>
						<div>{t("service-usage.resetAt", { reset: "6 dias" })}</div>
						<div className="text-xs">
							{t("service-usage.updatedAgo", { ago: "4 min" })}
						</div>
					</div>
					<div className="border border-border rounded-lg p-3 text-xs text-muted-foreground">
						<div className="flex justify-between">
							{t("service-usage.provider", { name: "Pessoal" })} (runners.io)
							{t("service-usage.refresh")}
						</div>
						<div className="font-semibold text-primary">58%</div>
						<div>
							{t("service-usage.quotasUsed", {
								used: "US$ 58,00",
								total: "US$ 100,00",
							})}
						</div>
						<div>{t("service-usage.resetAt", { reset: "6 dias" })}</div>
						<div className="text-xs">
							{t("service-usage.readAgo", { ago: "38 min" })}
						</div>
					</div>
				</div>
			</SectionCard>
			<SectionCard title={t("service-usage.connections")} flush>
				{visible.length === 0 && (
					<EmptyState
						title={t("service-usage.empty.noData")}
						description={t("service-usage.empty.noFavorites")}
					/>
				)}
				{visible.map((c) => (
					<div
						key={c.id}
						className="flex items-center gap-2 border-b border-border px-4 py-3 last:border-b-0"
					>
						<span>{c.title}</span>
						<span className="text-xs text-muted-foreground">{c.status}</span>
						<span className="flex-1" />
						<Button size="sm" variant="outline" onClick={() => {}}>
							{t("service-usage.refresh")}
						</Button>
						<Button
							size="sm"
							variant="outline"
							onClick={() => handleRemove(c.id)}
						>
							{t("service-usage.remove")}
						</Button>
						<Button
							size="sm"
							variant="outline"
							onClick={() => handleToggleFavorite(c.id)}
							aria-pressed={favorites.includes(c.id)}
							aria-label={t("service-usage.addConnection")}
						>
							{favorites.includes(c.id) ? "★" : "☆"}
						</Button>
					</div>
				))}
				{filter === "sengi" && (
					<SectionCard
						title={t("service-usage.sengi.title")}
						meta={t("service-usage.sengi.noOfficialApi")}
					>
						<p>{t("service-usage.sengi.noOfficialApi")}</p>
						<a
							href="https://app.sengi.run/"
							target="_blank"
							rel="noreferrer"
							className="btn btn-sm btn-outline inline-block"
						>
							{t("service-usage.sengi.openPanel")}
						</a>
					</SectionCard>
				)}
			</SectionCard>
			<ConfirmDialog
				open={removeTarget !== null}
				onOpenChange={(open) => {
					if (!open) setRemoveTarget(null);
				}}
				title={t("service-usage.remove")}
				description={t("service-usage.removeDescription")}
				confirmLabel={t("service-usage.remove")}
				variant="destructive"
				onConfirm={confirmRemove}
			/>
		</PageShell>
	);
}
