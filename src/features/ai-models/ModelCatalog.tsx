import { useState } from "react";
import { useTranslation } from "react-i18next";
import { SectionCard } from "@/components/patterns";
import { Button } from "@/components/ui/button";
import type { AiModel } from "@/lib/ipc/ai-models";
import type { MetricFormat } from "./ModelComparison";
import { cost, quality, speed } from "./model-metrics";

export function ModelCatalog({
	models,
	selected,
	toggle,
	num,
	usd,
	table,
}: {
	models: AiModel[];
	selected: string[];
	toggle: (id: string) => void;
	num: MetricFormat;
	usd: MetricFormat;
	table: boolean;
}) {
	const { t } = useTranslation();
	const [limit, setLimit] = useState(40);
	const selectionButton = (model: AiModel) => (
		<Button
			size="sm"
			variant={selected.includes(model.id) ? "secondary" : "outline"}
			aria-pressed={selected.includes(model.id)}
			aria-label={t(
				selected.includes(model.id)
					? "aiModels.removeModel"
					: "aiModels.selectModel",
				{ name: model.name },
			)}
			disabled={selected.length >= 4 && !selected.includes(model.id)}
			onClick={() => toggle(model.id)}
		>
			{t(selected.includes(model.id) ? "aiModels.remove" : "aiModels.select")}
		</Button>
	);
	return (
		<SectionCard
			title={t(table ? "aiModels.table" : "aiModels.catalog")}
			meta={t("aiModels.resultCount", { count: models.length })}
			flush
		>
			{models.length === 0 ? (
				<p className="p-4 text-sm text-muted-foreground">
					{t("aiModels.noMetrics")}
				</p>
			) : table ? (
				<div className="overflow-x-auto">
					<table className="w-full text-left text-sm">
						<thead>
							<tr className="border-y border-border bg-muted">
								{(
									["model", "provider", "quality", "cost", "speed"] as const
								).map((key) => (
									<th key={key} scope="col" className="p-3">
										{t(`aiModels.${key}`)}
									</th>
								))}
								<th scope="col" className="p-3">
									<span className="sr-only">{t("aiModels.select")}</span>
								</th>
							</tr>
						</thead>
						<tbody>
							{models.slice(0, limit).map((m) => (
								<tr key={m.id} className="border-b border-border">
									<th scope="row" className="min-w-40 p-3 font-medium">
										{m.name}
									</th>
									<td className="p-3">{m.model_creator?.name ?? "—"}</td>
									<td className="p-3 tabular-nums">{num(quality(m))}</td>
									<td className="p-3 tabular-nums">{usd(cost(m))}</td>
									<td className="p-3 tabular-nums">{num(speed(m))}</td>
									<td className="p-3">{selectionButton(m)}</td>
								</tr>
							))}
						</tbody>
					</table>
				</div>
			) : (
				<div>
					{models.slice(0, limit).map((m) => (
						<div
							key={m.id}
							className="flex items-center justify-between gap-3 border-t border-border px-4 py-2 sm:px-6"
						>
							<div className="min-w-0">
								<div className="font-medium">{m.name}</div>
								<div className="text-xs text-muted-foreground">
									{m.model_creator?.name ?? "—"} · {t("aiModels.quality")}:{" "}
									{num(quality(m))}
								</div>
							</div>
							{selectionButton(m)}
						</div>
					))}
				</div>
			)}
			{models.length > limit && (
				<div className="border-t border-border p-3 text-center">
					<Button
						variant="outline"
						size="sm"
						onClick={() => setLimit((n) => n + 40)}
					>
						{t("aiModels.showMore")}
					</Button>
				</div>
			)}
		</SectionCard>
	);
}
