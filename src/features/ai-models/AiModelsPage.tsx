import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { EmptyState, ErrorState, PageShell } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { openAiKeySettings, useAiKeyStatus } from "@/lib/hooks/use-ai-key";
import {
	type AiModelCatalog,
	fetchAiModels,
	parseAiModelCatalog,
} from "@/lib/ipc/ai-models";
import { ModelCatalog } from "./ModelCatalog";
import { ModelComparison } from "./ModelComparison";
import { ModelLandscape } from "./ModelLandscape";
import { ModelToolbar } from "./ModelToolbar";
import { cost, quality, speed } from "./model-metrics";
import { providerSeries } from "./model-providers";

const cacheKey = "ai-models-aa-v1";
function readCache(): AiModelCatalog | null {
	try {
		const raw = localStorage.getItem(cacheKey);
		return raw ? parseAiModelCatalog(JSON.parse(raw)) : null;
	} catch {
		return null;
	}
}
export function AiModelsPage() {
	const { t, i18n } = useTranslation();
	const [catalog, setCatalog] = useState(readCache);
	const keyStatus = useAiKeyStatus();
	const configured = !keyStatus.isError && keyStatus.data === true;
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState(false);
	const [query, setQuery] = useState("");
	const [provider, setProvider] = useState("");
	const [selected, setSelected] = useState<string[]>([]);
	const [completeOnly, setCompleteOnly] = useState(false);
	const [groupEfforts, setGroupEfforts] = useState(false);
	const [view, setView] = useState<"chart" | "table">("chart");
	const locale = i18n.resolvedLanguage;
	const num = (n: number | null | undefined) =>
		n == null
			? "—"
			: new Intl.NumberFormat(locale, { maximumFractionDigits: 2 }).format(n);
	const usd = (n: number | null | undefined) =>
		n == null
			? "—"
			: new Intl.NumberFormat(locale, {
					style: "currency",
					currency: "USD",
					maximumFractionDigits: 4,
				}).format(n);
	async function refresh() {
		if (!configured) {
			setError(true);
			return;
		}
		setBusy(true);
		setError(false);
		try {
			const models = await fetchAiModels();
			const next = { models, updated: new Date().toISOString() };
			setCatalog(next);
			try {
				localStorage.setItem(cacheKey, JSON.stringify(next));
			} catch {}
		} catch {
			setError(true);
		} finally {
			setBusy(false);
		}
	}
	const models = catalog?.models ?? [];
	const providers = [...new Set(models.map((m) => m.model_creator?.name ?? ""))]
		.filter(Boolean)
		.sort();
	const filtered = models.filter(
		(m) =>
			(!completeOnly ||
				(quality(m) != null && cost(m) != null && speed(m) != null)) &&
			(!provider || m.model_creator?.name === provider) &&
			`${m.name} ${m.model_creator?.name ?? ""}`
				.toLowerCase()
				.includes(query.toLowerCase()),
	);
	function toggle(idOrIds: string | string[]) {
		const ids = Array.isArray(idOrIds) ? idOrIds : [idOrIds];
		setSelected((old) =>
			ids.every((id) => old.includes(id))
				? old.filter((id) => !ids.includes(id))
				: [...new Set([...old, ...ids])],
		);
	}
	const compared = selected.flatMap((id) => models.filter((m) => m.id === id));
	const chartModels = selected.length ? compared : filtered;
	return (
		<PageShell
			width="wide"
			title={t("aiModels.title")}
			description={t("aiModels.description")}
			actions={
				<Button disabled={busy || !configured} onClick={() => void refresh()}>
					<RefreshCw className="size-4" />
					{busy ? t("aiModels.loading") : t("aiModels.refresh")}
				</Button>
			}
		>
			{keyStatus.isError && (
				<ErrorState
					title={t("aiModels.keyStatusTitle")}
					message={t("aiModels.keyStatusError")}
					action={
						<Button
							variant="outline"
							size="sm"
							disabled={keyStatus.isFetching}
							onClick={() => void keyStatus.refetch()}
						>
							{t("aiModels.retry")}
						</Button>
					}
				/>
			)}
			{!keyStatus.isLoading && !keyStatus.isError && !configured && (
				<div
					role="status"
					className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border bg-card p-4"
				>
					<div>
						<p className="font-medium">{t("aiModels.unconfigured")}</p>
						<p className="text-sm text-muted-foreground">
							{t("aiModels.emptyHint")}
						</p>
					</div>
					<Button variant="outline" onClick={openAiKeySettings}>
						{t("aiModels.openSettings")}
					</Button>
				</div>
			)}
			{error && (
				<p role="alert" className="text-sm text-destructive">
					{t("aiModels.error")}
				</p>
			)}
			{catalog && (
				<p className="text-xs text-muted-foreground">
					{t("aiModels.updated", {
						date: new Intl.DateTimeFormat(locale, {
							dateStyle: "medium",
							timeStyle: "short",
						}).format(new Date(catalog.updated)),
					})}
				</p>
			)}

			{!catalog && configured ? (
				<EmptyState
					title={t("aiModels.empty")}
					description={t("aiModels.catalogEmptyHint")}
				/>
			) : catalog ? (
				<>
					{view === "chart" ? (
						<div className="grid items-start gap-4 md:grid-cols-3">
							<div className="md:col-span-2">
								<ModelLandscape
									models={chartModels}
									series={providerSeries(chartModels)}
									selected={selected}
									toggle={toggle}
									num={num}
									usd={usd}
								/>
							</div>
							<ModelComparison
								models={compared}
								toggle={toggle}
								num={num}
								usd={usd}
							/>
						</div>
					) : (
						<>
							<ModelToolbar
								query={query}
								setQuery={setQuery}
								providers={providers}
								provider={provider}
								setProvider={setProvider}
								view={view}
								setView={setView}
								completeOnly={completeOnly}
								setCompleteOnly={setCompleteOnly}
								groupEfforts={groupEfforts}
								setGroupEfforts={setGroupEfforts}
							/>
							<ModelCatalog
								key="table"
								models={filtered}
								allModels={models}
								selected={selected}
								toggle={toggle}
								num={num}
								usd={usd}
								groupEfforts={groupEfforts}
								toggleMany={toggle}
							/>
							<ModelComparison
								models={compared}
								toggle={toggle}
								num={num}
								usd={usd}
							/>
						</>
					)}
					{view === "chart" && (
						<>
							<ModelToolbar
								query={query}
								setQuery={setQuery}
								providers={providers}
								provider={provider}
								setProvider={setProvider}
								view={view}
								setView={setView}
								completeOnly={completeOnly}
								setCompleteOnly={setCompleteOnly}
								groupEfforts={groupEfforts}
								setGroupEfforts={setGroupEfforts}
							/>
							<ModelCatalog
								key="catalog"
								models={filtered}
								allModels={models}
								selected={selected}
								toggle={toggle}
								num={num}
								usd={usd}
								groupEfforts={groupEfforts}
								toggleMany={toggle}
							/>
						</>
					)}
				</>
			) : null}
		</PageShell>
	);
}
