import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
	EmptyState,
	ErrorState,
	PageShell,
	SectionCard,
} from "@/components/patterns";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { openAiKeySettings, useAiKeyStatus } from "@/lib/hooks/use-ai-key";
import {
	type AiModelCatalog,
	fetchAiModels,
	parseAiModelCatalog,
} from "@/lib/ipc/ai-models";
import { ModelCatalog } from "./ModelCatalog";
import { ModelLandscape } from "./ModelLandscape";
import { cost, quality, speed } from "./model-metrics";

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
			(!provider || m.model_creator?.name === provider) &&
			`${m.name} ${m.model_creator?.name ?? ""}`
				.toLowerCase()
				.includes(query.toLowerCase()),
	);
	function toggle(id: string) {
		setSelected((old) =>
			old.includes(id)
				? old.filter((x) => x !== id)
				: old.length < 4
					? [...old, id]
					: old,
		);
	}
	const compared = selected.flatMap((id) => models.filter((m) => m.id === id));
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
					<div className="flex flex-wrap gap-3">
						<Input
							className="max-w-xs"
							aria-label={t("aiModels.search")}
							placeholder={t("aiModels.search")}
							value={query}
							onChange={(e) => setQuery(e.target.value)}
						/>
						<select
							className="rounded-md border border-border bg-card px-3 text-sm"
							aria-label={t("aiModels.provider")}
							value={provider}
							onChange={(e) => setProvider(e.target.value)}
						>
							<option value="">{t("aiModels.allProviders")}</option>
							{providers.map((p) => (
								<option key={p}>{p}</option>
							))}
						</select>
					</div>
					<ModelLandscape
						models={filtered}
						selected={selected}
						toggle={toggle}
						num={num}
						usd={usd}
					/>
					<SectionCard
						title={t("aiModels.compare")}
						meta={t("aiModels.limit", { count: selected.length })}
						flush
					>
						<div className="overflow-x-auto">
							<table className="w-full text-left text-sm">
								<thead>
									<tr className="border-b border-border">
										<th className="p-3">{t("aiModels.model")}</th>
										<th>{t("aiModels.quality")}</th>
										<th>{t("aiModels.cost")}</th>
										<th>{t("aiModels.speed")}</th>
										<th>{t("aiModels.input")}</th>
										<th>{t("aiModels.output")}</th>
									</tr>
								</thead>
								<tbody>
									{compared.map((m) => (
										<tr className="border-b border-border" key={m.id}>
											<td className="p-3">
												<Button
													variant="ghost"
													size="sm"
													onClick={() => toggle(m.id)}
												>
													{m.name} ×
												</Button>
											</td>
											<td>{num(quality(m))}</td>
											<td>{usd(cost(m))}</td>
											<td>{num(speed(m))}</td>
											<td>{usd(m.pricing?.price_1m_input_tokens)}</td>
											<td>{usd(m.pricing?.price_1m_output_tokens)}</td>
										</tr>
									))}
								</tbody>
							</table>
						</div>
						{!compared.length && (
							<p className="p-4 text-sm text-muted-foreground">
								{t("aiModels.selectHint")}
							</p>
						)}
					</SectionCard>
					<ModelCatalog
						models={filtered}
						selected={selected}
						toggle={toggle}
						num={num}
					/>
				</>
			) : null}
		</PageShell>
	);
}
